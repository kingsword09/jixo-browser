//! Internal browser pages use CEF's resource pipeline. The IO-thread factory
//! holds only a synchronized database and immutable configuration.
use super::{Action, current};
use cef::*;
use fde2e_browser::{
    bundle::{Asset, Bundle},
    library::{DOMAIN, Library, ORIGIN},
    modules,
};
use std::sync::{Arc, Mutex};

pub(super) fn register(
    context: &RequestContext,
    library: Arc<Library>,
    registry: Arc<Mutex<modules::Registry>>,
) -> bool {
    context.register_scheme_handler_factory(
        Some(&CefString::from("https")),
        Some(&CefString::from(DOMAIN)),
        Some(&mut LocalPages::new(library)),
    ) != 0
        && [modules::DNS, modules::JMM, modules::DESK]
            .iter()
            .all(|host| {
                context.register_scheme_handler_factory(
                    Some(&CefString::from("https")),
                    Some(&CefString::from(*host)),
                    Some(&mut ModulePages::new(Arc::clone(&registry))),
                ) != 0
            })
}

pub(super) fn register_bundle(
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
    struct BundleAssets { bundle:Option<Arc<Bundle>> }
    impl SchemeHandlerFactory {
        fn create(&self,_browser:Option<&mut Browser>,_frame:Option<&mut Frame>,
            _scheme:Option<&CefString>,request:Option<&mut Request>) -> Option<ResourceHandler> {
            let request=request?;
            // Reserve the selected application origin in every context. A
            // browser tab has no asset handle and must never fall back to DNS.
            let Some(bundle)=&self.bundle else {
                let denial=Asset::document(404,"text/html",b"<!doctype html><title>DWeb 404</title><p>Application unavailable in this profile.</p>".to_vec());
                return Some(document(denial,LIBRARY_POLICY));
            };
            Some(bundle_document(bundle, request, ""))
        }
    }
}

fn bundle_document(bundle: &Bundle, request: &Request, range: &str) -> ResourceHandler {
    let asset = bundle.ranged_resource(
        &CefString::from(&request.method()).to_string(),
        &CefString::from(&request.url()).to_string(),
        range,
    );
    document(asset, "frame-ancestors 'self'; object-src 'none'")
}

// CEF's stream loader seeks and fixes the length to the requested interval
// before consulting response_headers. Only for this context's verified www
// host, capture Range per request and let Rust resolve it against the real size.
pub(super) fn range_request(
    bundle: &Arc<Bundle>,
    request: &Request,
) -> Option<ResourceRequestHandler> {
    let header = |name: &str| {
        CefString::from(&request.header_by_name(Some(&CefString::from(name)))).to_string()
    };
    let range = header("Range");
    if range.is_empty() || !bundle.owns_origin(&CefString::from(&request.url()).to_string()) {
        return None;
    }
    // We do not publish validators, so If-Range always selects the full asset.
    let range = if header("If-Range").is_empty() {
        range
    } else {
        String::new()
    };
    Some(RangeRequest::new(Arc::clone(bundle), range))
}

wrap_resource_request_handler! {
    struct RangeRequest { bundle: Arc<Bundle>, range: String }
    impl ResourceRequestHandler {
        fn on_before_resource_load(&self,_browser:Option<&mut Browser>,_frame:Option<&mut Frame>,
            request:Option<&mut Request>,_callback:Option<&mut Callback>) -> ReturnValue {
            let Some(request)=request else { return ReturnValue::CANCEL; };
            let mut original=CefStringMultimap::new();
            request.header_map(Some(&mut original));
            let mut filtered=CefStringMultimap::new();
            for (name,values) in original {
                if !name.eq_ignore_ascii_case("Range") {
                    for value in values {
                        if !filtered.append(&name,&value) { return ReturnValue::CANCEL; }
                    }
                }
            }
            request.set_header_map(Some(&mut filtered));
            ReturnValue::CONTINUE
        }

        fn resource_handler(&self,_browser:Option<&mut Browser>,_frame:Option<&mut Frame>,
            request:Option<&mut Request>) -> Option<ResourceHandler> {
            Some(bundle_document(&self.bundle, request?, &self.range))
        }
    }
}

const LIBRARY_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
const DESK_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
const MODULE_POLICY: &str = "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

wrap_scheme_handler_factory! {
    struct ModulePages { registry:Arc<Mutex<modules::Registry>> }
    impl SchemeHandlerFactory {
        fn create(&self,_browser:Option<&mut Browser>,_frame:Option<&mut Frame>,
            _scheme:Option<&CefString>,request:Option<&mut Request>) -> Option<ResourceHandler> {
            let request=request?;
            let url=CefString::from(&request.url()).to_string();
            let policy=if url.starts_with(modules::DESKTOP) {DESK_POLICY} else {MODULE_POLICY};
            let reply=self.registry.lock().unwrap_or_else(|e|e.into_inner()).respond(
                &CefString::from(&request.method()).to_string(),&url);
            Some(document(Asset::document(reply.status,reply.mime,reply.body.into_bytes()),policy))
        }
    }
}

wrap_scheme_handler_factory! {
    struct LocalPages { library: Arc<Library> }
    impl SchemeHandlerFactory {
        fn create(&self,_browser:Option<&mut Browser>, _frame:Option<&mut Frame>,
            _scheme:Option<&CefString>, request:Option<&mut Request>) -> Option<ResourceHandler> {
            let result=if let Some(request)=request
                && request.resource_type()==ResourceType::MAIN_FRAME
                && CefString::from(&request.method()).to_string()=="GET" {
                    self.library.render(&CefString::from(&request.url()).to_string())
                } else { Ok(None) };
            let (status,body)=match result {
                Ok(Some(body))=>(200,body),
                Ok(None)=>(404,String::new()),
                Err(error)=>{eprintln!("Cannot render library page: {error}"); (500,"本地页面读取失败".to_owned())}
            };
            Some(document(Asset::document(status,"text/html",body.into_bytes()),LIBRARY_POLICY))
        }
    }
}

fn document(asset: Asset, policy: &'static str) -> ResourceHandler {
    Document::new(asset, policy, Arc::new(Mutex::new(0)))
}

wrap_resource_handler! {
    struct Document { asset:Asset,policy:&'static str,position:Arc<Mutex<usize>> }
    impl ResourceHandler {
        fn open(&self,_request: Option<&mut Request>,handle_request: Option<&mut i32>,_callback: Option<&mut Callback>) -> i32 {
            if let Some(handle)=handle_request { *handle=1; }
            1
        }
        fn response_headers(&self,response:Option<&mut Response>,length:Option<&mut i64>,_redirect:Option<&mut CefString>) {
            if let Some(length)=length { *length=self.asset.length as i64; }
            if let Some(response)=response {
                response.set_status(self.asset.status);
                if self.asset.accepts_ranges {
                    response.set_header_by_name(Some(&CefString::from("Accept-Ranges")),Some(&CefString::from("bytes")),1);
                    response.set_header_by_name(Some(&CefString::from("Content-Length")),Some(&CefString::from(self.asset.length.to_string().as_str())),1);
                    if let Some(value)=self.asset.content_range.as_deref() {
                        response.set_header_by_name(Some(&CefString::from("Content-Range")),Some(&CefString::from(value)),1);
                    }
                }
                response.set_mime_type(Some(&CefString::from(self.asset.mime)));
                // The CEF MIME metadata alone is not exposed in Fetch.headers.
                let content_type=if self.asset.mime.starts_with("text/") || self.asset.mime=="application/json" {
                    response.set_charset(Some(&CefString::from("utf-8")));
                    format!("{}; charset=utf-8",self.asset.mime)
                } else {self.asset.mime.to_owned()};
                for (name,value) in [
                    ("Content-Type",content_type.as_str()),
                    ("Cache-Control","no-store"),("Referrer-Policy","no-referrer"),
                    ("X-Content-Type-Options","nosniff"), ("Cross-Origin-Resource-Policy","same-origin"),
                    ("Content-Security-Policy",self.policy)
                ] {
                    response.set_header_by_name(Some(&CefString::from(name)),Some(&CefString::from(value)),1);
                }
            }
        }
        fn read(&self,output:*mut u8,capacity:i32,read:Option<&mut i32>,_callback:Option<&mut ResourceReadCallback>) -> i32 {
            let Some(read)=read else {return 0};
            *read=0;
            if output.is_null() || capacity<=0 {return 0;}
            let mut offset=self.position.lock().unwrap_or_else(|e|e.into_inner());
            let bytes=&self.asset.body()[*offset..];
            let length=bytes.len().min(capacity as usize);
            if length==0 {return 0;}
            // CEF provides a writable buffer of capacity bytes for this callback.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(),output,length); }
            *offset+=length;
            *read=length as i32;
            1
        }
    }
}

wrap_request_handler! {
    pub(in crate::windows) struct LocalNavigation { library: Arc<Library> }
    impl RequestHandler {
        fn on_open_urlfrom_tab(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,
            url:Option<&CefString>,_disposition:WindowOpenDisposition,gesture:i32)->i32 {
            let (Some(shell), Some(browser), Some(url))=(current(),browser,url) else { return 0; };
            i32::from(shell.intercept_app(browser.identifier(), &url.to_string(),
                gesture!=0 && frame.is_some_and(|f|f.is_main()!=0)))
        }
        fn on_before_browse(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,request:Option<&mut Request>,gesture:i32,redirect:i32) -> i32 {
            let Some(request)=request else {return 0};
            let target=CefString::from(&request.url()).to_string();
            if target.starts_with(modules::MANAGER_ACTIONS) {
                if let (Some(shell),Some(browser),Some(frame))=(current(),browser,frame)
                    && frame.is_main()!=0 && gesture!=0 && redirect==0 {
                    shell.manager_click(browser.identifier(),&CefString::from(&frame.url()).to_string(),&target);
                }
                return 1;
            }
            if target.starts_with("dweb:") {
                if let Some(shell) = current()
                    && shell.options.windows_test
                {
                    shell.test.report(&format!(
                        "Windows acceptance observed DWeb navigation gesture={gesture} redirect={redirect} url={target}"
                    ));
                }
                if let (Some(shell),Some(browser),Some(frame))=(current(),browser,frame)
                    && frame.is_main()!=0 && gesture!=0 && redirect==0 {
                    shell.clicked_link(browser.identifier(), &target);
                }
                return 1;
            }
            if let (Some(shell), Some(browser), Some(frame))=(current(),browser.as_deref(),frame.as_deref())
                && frame.is_main()!=0
                && shell.intercept_app(browser.identifier(),&target,gesture!=0 && redirect==0
                    && CefString::from(&request.method()).to_string()=="GET") {
                return 1;
            }
            if !target.starts_with(ORIGIN) {return 0;}
            let (Some(shell),Some(browser),Some(frame))=(current(),browser,frame) else {return 1;};
            if frame.is_main()==0 || redirect!=0 {return 1;}
            let id=browser.identifier();
            if self.library.page(&target).is_some() {return 0;}
            let source=CefString::from(&frame.url()).to_string();
            if shell.tabs.borrow().active()==Some(id)
                && let Some(change)=self.library.action(&source,&target,gesture!=0) {
                Action::ChangeLibrary(id,change).later();
            }
            1
        }
    }
}

wrap_load_handler! {
    pub(in crate::windows) struct Visits;
    impl LoadHandler {
        fn on_load_start(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,_transition:TransitionType) {
            if let (Some(shell),Some(browser),Some(frame))=(current(),browser,frame)
                && frame.is_main()!=0
                && let Some(tab)=shell.tabs.borrow().get(browser.identifier()) {
                tab.scripts.new_document();
            }
        }
        fn on_load_end(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,status:i32) {
            if !(200..300).contains(&status) {return;}
            if let (Some(shell),Some(browser),Some(frame))=(current(),browser,frame)
                && frame.is_main()!=0
                && let Some(tab)=shell.tabs.borrow().get(browser.identifier())
                && !tab.session.profile.is_private() {
                let url=CefString::from(&frame.url()).to_string();
                if let Err(e)=tab.session.library.visit(&url,&tab.title) {eprintln!("Cannot save history: {e}");}
            }
        }
    }
}
