//! Shared CEF resource pipeline adapter backed by `engine::local`.
use super::diagnostics;
use crate::{
    bundle::Bundle,
    engine::local::{
        LIBRARY_HOST, LocalResourceResponse, MODULE_HOSTS, normalize_bundle_range, respond_bundle,
        respond_library, respond_module,
    },
    library::Library,
    modules,
};
use cef::*;
use serde_json::json;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

static RESOURCE_ID: AtomicU64 = AtomicU64::new(0);

pub fn register_local_schemes(
    context: &RequestContext,
    library: Arc<Library>,
    registry: Arc<Mutex<modules::Registry>>,
) -> bool {
    let registered = context.register_scheme_handler_factory(
        Some(&CefString::from("https")),
        Some(&CefString::from(LIBRARY_HOST)),
        Some(&mut LocalPages::new(library)),
    ) != 0
        && MODULE_HOSTS.iter().all(|host| {
            context.register_scheme_handler_factory(
                Some(&CefString::from("https")),
                Some(&CefString::from(*host)),
                Some(&mut ModulePages::new(Arc::clone(&registry))),
            ) != 0
        });
    diagnostics::record(
        "resource.schemes.registered",
        json!({"success": registered}),
    );
    registered
}

pub fn register_bundle_origin(
    context: &RequestContext,
    host: &str,
    bundle: Option<Arc<Bundle>>,
) -> bool {
    context.register_scheme_handler_factory(
        Some(&CefString::from("https")),
        Some(&CefString::from(host)),
        Some(&mut BundleAssets::new(bundle)),
    ) != 0
}

wrap_scheme_handler_factory! {
    struct BundleAssets { bundle: Option<Arc<Bundle>> }
    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            // Reserve the selected application origin in every context. A
            // browser tab has no asset handle and must never fall back to DNS.
            Some(document(respond_bundle(
                self.bundle.as_deref(),
                &CefString::from(&request.method()).to_string(),
                &CefString::from(&request.url()).to_string(),
                "",
            )))
        }
    }
}

// CEF's stream loader seeks and fixes the length to the requested interval
// before consulting response_headers. Only for this context's verified www
// host, capture Range per request and let Rust resolve it against the real size.
pub fn range_request(bundle: &Arc<Bundle>, request: &Request) -> Option<ResourceRequestHandler> {
    let header = |name: &str| {
        CefString::from(&request.header_by_name(Some(&CefString::from(name)))).to_string()
    };
    let range = normalize_bundle_range(
        bundle,
        &CefString::from(&request.url()).to_string(),
        &header("Range"),
        &header("If-Range"),
    )?;
    Some(RangeRequest::new(Arc::clone(bundle), range))
}

wrap_resource_request_handler! {
    struct RangeRequest { bundle: Arc<Bundle>, range: String }
    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return ReturnValue::CANCEL;
            };
            let mut original = CefStringMultimap::new();
            request.header_map(Some(&mut original));
            let mut filtered = CefStringMultimap::new();
            for (name, values) in original {
                if !name.eq_ignore_ascii_case("Range") {
                    for value in values {
                        if !filtered.append(&name, &value) {
                            return ReturnValue::CANCEL;
                        }
                    }
                }
            }
            request.set_header_map(Some(&mut filtered));
            ReturnValue::CONTINUE
        }

        fn resource_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            Some(document(respond_bundle(
                Some(&self.bundle),
                &CefString::from(&request.method()).to_string(),
                &CefString::from(&request.url()).to_string(),
                &self.range,
            )))
        }
    }
}

wrap_scheme_handler_factory! {
    struct ModulePages { registry: Arc<Mutex<modules::Registry>> }
    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            diagnostics::record("resource.module.request", json!({"method": CefString::from(&request.method()).to_string(), "url": diagnostics::safe_url(&CefString::from(&request.url()).to_string())}));
            Some(document(respond_module(
                &self.registry,
                &CefString::from(&request.method()).to_string(),
                &CefString::from(&request.url()).to_string(),
            )))
        }
    }
}

wrap_scheme_handler_factory! {
    struct LocalPages { library: Arc<Library> }
    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let Some(request) = request else {
                return Some(document(respond_library(&self.library, false, "", "")));
            };
            Some(document(respond_library(
                &self.library,
                request.resource_type() == ResourceType::MAIN_FRAME,
                &CefString::from(&request.method()).to_string(),
                &CefString::from(&request.url()).to_string(),
            )))
        }
    }
}

fn document(response: LocalResourceResponse) -> ResourceHandler {
    let resource_id = RESOURCE_ID.fetch_add(1, Ordering::Relaxed);
    diagnostics::record(
        "resource.prepared",
        json!({"id": resource_id, "status": response.asset.status, "mime": response.asset.mime, "length": response.asset.length}),
    );
    Document::new(response, Arc::new(Mutex::new(0)), resource_id)
}

wrap_resource_handler! {
    struct Document {
        response: LocalResourceResponse,
        position: Arc<Mutex<usize>>,
        resource_id: u64,
    }
    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            _callback: Option<&mut Callback>,
        ) -> i32 {
            diagnostics::record("resource.open", json!({"id": self.resource_id}));
            if let Some(handle) = handle_request {
                *handle = 1;
            }
            1
        }
        fn response_headers(
            &self,
            response: Option<&mut Response>,
            length: Option<&mut i64>,
            _redirect: Option<&mut CefString>,
        ) {
            diagnostics::record("resource.headers", json!({"id": self.resource_id, "status": self.response.asset.status, "length": self.response.asset.length}));
            if let Some(length) = length {
                *length = self.response.asset.length as i64;
            }
            if let Some(response) = response {
                response.set_status(self.response.asset.status);
                response.set_mime_type(Some(&CefString::from(self.response.asset.mime)));
                if let Some(charset) = self.response.charset() {
                    response.set_charset(Some(&CefString::from(charset)));
                }
                // The CEF MIME metadata alone is not exposed in Fetch.headers.
                for (name, value) in self.response.headers() {
                    response.set_header_by_name(
                        Some(&CefString::from(name)),
                        Some(&CefString::from(value.as_str())),
                        1,
                    );
                }
            }
        }
        fn read(
            &self,
            output: *mut u8,
            capacity: i32,
            read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let Some(read) = read else { return 0 };
            *read = 0;
            if output.is_null() || capacity <= 0 {
                return 0;
            }
            let mut offset = self.position.lock().unwrap_or_else(|e| e.into_inner());
            let bytes = &self.response.asset.body()[*offset..];
            let length = bytes.len().min(capacity as usize);
            if length == 0 {
                return 0;
            }
            // CEF provides a writable buffer of capacity bytes for this callback.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), output, length);
            }
            *offset += length;
            *read = length as i32;
            if *offset == self.response.asset.body().len() {
                diagnostics::record("resource.read.complete", json!({"id": self.resource_id, "bytes": *offset}));
            }
            1
        }
        fn cancel(&self) {
            diagnostics::record("resource.cancel", json!({"id": self.resource_id}));
        }
    }
}
