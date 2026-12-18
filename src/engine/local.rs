//! Engine-neutral local resource response planning, HTTP header synthesis,
//! Range/If-Range normalization, and top-level navigation interception rules.
use crate::{
    bundle::{Asset, Bundle},
    library::{Change, DOMAIN, Library, ORIGIN},
    modules::{self, Registry},
};
use std::sync::{Arc, Mutex};

pub const LIBRARY_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
pub const DESK_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
pub const MODULE_POLICY: &str = "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
pub const BUNDLE_POLICY: &str = "frame-ancestors 'self'; object-src 'none'";

pub const MODULE_HOSTS: [&str; 3] = [modules::DNS, modules::JMM, modules::DESK];
pub const LIBRARY_HOST: &str = DOMAIN;

const BUNDLE_DENIAL_HTML: &[u8] =
    b"<!doctype html><title>DWeb 404</title><p>Application unavailable in this profile.</p>";

/// Prepared local HTTP response ready for any WebView engine adapter
/// (CEF ResourceHandler, WebView2 WebResourceResponse, WKURLSchemeTask,
/// Android WebResourceResponse).
#[derive(Clone)]
pub struct LocalResourceResponse {
    pub asset: Asset,
    pub policy: &'static str,
}

impl LocalResourceResponse {
    pub fn new(asset: Asset, policy: &'static str) -> Self {
        Self { asset, policy }
    }

    pub fn charset(&self) -> Option<&'static str> {
        (self.asset.mime.starts_with("text/") || self.asset.mime == "application/json")
            .then_some("utf-8")
    }

    pub fn content_type(&self) -> String {
        if let Some(charset) = self.charset() {
            format!("{}; charset={charset}", self.asset.mime)
        } else {
            self.asset.mime.to_owned()
        }
    }

    /// Synthesize all response headers required by the local resource contract.
    pub fn headers(&self) -> Vec<(&'static str, String)> {
        let mut headers = Vec::with_capacity(9);
        if self.asset.accepts_ranges {
            headers.push(("Accept-Ranges", "bytes".to_owned()));
            headers.push(("Content-Length", self.asset.length.to_string()));
            if let Some(value) = self.asset.content_range.as_deref() {
                headers.push(("Content-Range", value.to_owned()));
            }
        }
        headers.push(("Content-Type", self.content_type()));
        headers.push(("Cache-Control", "no-store".to_owned()));
        headers.push(("Referrer-Policy", "no-referrer".to_owned()));
        headers.push(("X-Content-Type-Options", "nosniff".to_owned()));
        headers.push(("Cross-Origin-Resource-Policy", "same-origin".to_owned()));
        headers.push(("Content-Security-Policy", self.policy.to_owned()));
        headers
    }
}

/// Resolve an application origin request against an optional verified bundle.
/// Missing bundles return a local 404 denial so the origin never falls back to DNS.
pub fn respond_bundle(
    bundle: Option<&Bundle>,
    method: &str,
    url: &str,
    range: &str,
) -> LocalResourceResponse {
    let Some(bundle) = bundle else {
        let denial = Asset::document(404, "text/html", BUNDLE_DENIAL_HTML.to_vec());
        return LocalResourceResponse::new(denial, LIBRARY_POLICY);
    };
    let asset = bundle.ranged_resource(method, url, range);
    LocalResourceResponse::new(asset, BUNDLE_POLICY)
}

/// Determine whether a request for a verified bundle carries an explicit `Range`
/// header that must be normalized by the host. Because we do not publish ETag or
/// Last-Modified validators, any non-empty `If-Range` selects the full asset.
pub fn normalize_bundle_range(
    bundle: &Bundle,
    url: &str,
    range: &str,
    if_range: &str,
) -> Option<String> {
    if range.is_empty() || !bundle.owns_origin(url) {
        return None;
    }
    Some(if if_range.is_empty() {
        range.to_owned()
    } else {
        String::new()
    })
}

/// Resolve a request targeting `https://dns.std.dweb/`, `https://jmm.browser.dweb/`,
/// or `https://desk.browser.dweb/`.
pub fn respond_module(
    registry: &Arc<Mutex<Registry>>,
    method: &str,
    url: &str,
) -> LocalResourceResponse {
    let policy = if url.starts_with(modules::DESKTOP) {
        DESK_POLICY
    } else {
        MODULE_POLICY
    };
    let reply = registry
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .respond(method, url);
    LocalResourceResponse::new(
        Asset::document(reply.status, reply.mime, reply.body.into_bytes()),
        policy,
    )
}

/// Resolve a request targeting the internal browser library origin (`https://browser.fde2e.invalid/`).
pub fn respond_library(
    library: &Library,
    is_main_frame: bool,
    method: &str,
    url: &str,
) -> LocalResourceResponse {
    let result = if is_main_frame && method == "GET" {
        library.render(url)
    } else {
        Ok(None)
    };
    let (status, body) = match result {
        Ok(Some(body)) => (200, body),
        Ok(None) => (404, String::new()),
        Err(error) => {
            eprintln!("Cannot render library page: {error}");
            (500, "本地页面读取失败".to_owned())
        }
    };
    LocalResourceResponse::new(
        Asset::document(status, "text/html", body.into_bytes()),
        LIBRARY_POLICY,
    )
}

/// Engine-neutral classification of a top-level browse request (`on_before_browse`
/// or equivalent WebView navigation policy delegate).
#[derive(Debug, PartialEq, Eq)]
pub enum NavigationDecision {
    /// Allow the engine to proceed with loading the target URL.
    Allow,
    /// Cancel the load with no additional host action.
    Cancel,
    /// Cancel the load and dispatch a trusted JMM manager click.
    ManagerClick { source: String, target: String },
    /// Cancel the load and dispatch a trusted `dweb:` link.
    DwebLink { target: String },
    /// Cancel the load and ask the host to apply a library state change.
    ChangeLibrary(Change),
}

pub struct BrowseContext<'a> {
    pub target: &'a str,
    pub source: &'a str,
    pub method: &'a str,
    pub is_main_frame: bool,
    pub has_gesture: bool,
    pub is_redirect: bool,
    pub is_active_tab: bool,
}

/// Classify a navigation request using the shared manager, `dweb:`, application
/// isolation, and browser-library rules. `intercept_app` reports whether the
/// active application profile intercepted (cancelled) the navigation.
pub fn classify_navigation(
    library: &Library,
    context: &BrowseContext<'_>,
    mut intercept_app: impl FnMut(&str, bool) -> bool,
) -> NavigationDecision {
    let trusted_main_click = context.is_main_frame && context.has_gesture && !context.is_redirect;
    if context.target.starts_with(modules::MANAGER_ACTIONS) {
        return if trusted_main_click {
            NavigationDecision::ManagerClick {
                source: context.source.to_owned(),
                target: context.target.to_owned(),
            }
        } else {
            NavigationDecision::Cancel
        };
    }
    if context.target.starts_with("dweb:") {
        return if trusted_main_click {
            NavigationDecision::DwebLink {
                target: context.target.to_owned(),
            }
        } else {
            NavigationDecision::Cancel
        };
    }
    if context.is_main_frame
        && intercept_app(
            context.target,
            trusted_main_click && context.method == "GET",
        )
    {
        return NavigationDecision::Cancel;
    }
    if !context.target.starts_with(ORIGIN) {
        return NavigationDecision::Allow;
    }
    if !context.is_main_frame || context.is_redirect {
        return NavigationDecision::Cancel;
    }
    if library.page(context.target).is_some() {
        return NavigationDecision::Allow;
    }
    if context.is_active_tab
        && let Some(change) = library.action(context.source, context.target, context.has_gesture)
    {
        return NavigationDecision::ChangeLibrary(change);
    }
    NavigationDecision::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Page;

    #[test]
    fn synthesizes_security_charset_and_range_headers() {
        let html = LocalResourceResponse::new(
            Asset::document(200, "text/html", b"<h1>ok</h1>".to_vec()),
            LIBRARY_POLICY,
        );
        assert_eq!(html.charset(), Some("utf-8"));
        assert_eq!(html.content_type(), "text/html; charset=utf-8");
        let headers = html.headers();
        assert!(headers.contains(&("Content-Type", "text/html; charset=utf-8".into())));
        assert!(headers.contains(&("Content-Security-Policy", LIBRARY_POLICY.into())));
        assert!(headers.contains(&("X-Content-Type-Options", "nosniff".into())));
        assert!(headers.contains(&("Cross-Origin-Resource-Policy", "same-origin".into())));
        assert!(!headers.iter().any(|(name, _)| *name == "Accept-Ranges"));

        let denial = respond_bundle(None, "GET", "https://www.demo.dweb/", "");
        assert_eq!(denial.asset.status, 404);
        assert_eq!(denial.policy, LIBRARY_POLICY);
        assert!(
            std::str::from_utf8(denial.asset.body())
                .unwrap()
                .contains("DWeb 404")
        );
    }

    #[test]
    fn responds_to_library_and_module_requests_with_matching_policies() {
        let library = Library::in_memory().unwrap();
        let ok = respond_library(
            &library,
            true,
            "GET",
            &library.document(Page::Home.address()),
        );
        assert_eq!(ok.asset.status, 200);
        assert_eq!(ok.policy, LIBRARY_POLICY);

        let subresource = respond_library(
            &library,
            false,
            "GET",
            &library.document(Page::Home.address()),
        );
        assert_eq!(subresource.asset.status, 404);

        let post = respond_library(
            &library,
            true,
            "POST",
            &library.document(Page::Home.address()),
        );
        assert_eq!(post.asset.status, 404);

        let mut registry = Registry::default();
        registry.enable_desktop();
        let registry = Arc::new(Mutex::new(registry));
        let desk = respond_module(&registry, "GET", modules::DESKTOP);
        assert_eq!(desk.asset.status, 200);
        assert_eq!(desk.policy, DESK_POLICY);

        let dns = respond_module(&registry, "GET", modules::DIRECTORY);
        assert_eq!(dns.asset.status, 200);
        assert_eq!(dns.policy, MODULE_POLICY);
    }

    #[test]
    fn classifies_navigation_for_manager_dweb_apps_and_library() {
        let library = Library::in_memory().unwrap();
        let home_doc = library.document(Page::Home.address());

        // Manager action requires main frame + gesture + no redirect.
        let action_url = format!("{}choose", modules::MANAGER_ACTIONS);
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: &action_url,
                    source: modules::MANAGER,
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: true,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::ManagerClick {
                source: modules::MANAGER.into(),
                target: action_url.clone(),
            }
        );
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: &action_url,
                    source: modules::MANAGER,
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: false,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::Cancel
        );

        // DWeb links require trusted main-frame click.
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: "dweb://open?id=demo.dweb",
                    source: modules::DESKTOP,
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: true,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::DwebLink {
                target: "dweb://open?id=demo.dweb".into(),
            }
        );
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: "dweb://open?id=demo.dweb",
                    source: modules::DESKTOP,
                    method: "GET",
                    is_main_frame: false,
                    has_gesture: true,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::Cancel
        );

        // App interception cancels ordinary external web loads.
        let mut saw_interactive = None;
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: "https://example.com/",
                    source: "https://www.demo.dweb/",
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: true,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, interactive| {
                    saw_interactive = Some(interactive);
                    true
                },
            ),
            NavigationDecision::Cancel
        );
        assert_eq!(saw_interactive, Some(true));

        // Library page loads are allowed on main non-redirect frames, blocked on redirects/subframes.
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: &home_doc,
                    source: "",
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: false,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::Allow
        );
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: &home_doc,
                    source: "",
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: false,
                    is_redirect: true,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::Cancel
        );

        // Ordinary web URL passes through when not intercepted.
        assert_eq!(
            classify_navigation(
                &library,
                &BrowseContext {
                    target: "https://example.com/",
                    source: &home_doc,
                    method: "GET",
                    is_main_frame: true,
                    has_gesture: true,
                    is_redirect: false,
                    is_active_tab: true,
                },
                |_, _| false,
            ),
            NavigationDecision::Allow
        );
    }
}

#[cfg(test)]
mod bundle_range_tests {
    use super::*;
    use crate::apps::Entry;
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    fn sample_bundle(id: &str) -> Arc<Bundle> {
        let nonce = getrandom::u64().unwrap();
        let root = std::env::temp_dir().join(format!("fde2e-local-bundle-{nonce:016x}"));
        std::fs::create_dir(&root).unwrap();
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(
            "usr/www/index.html",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"0123456789").unwrap();
        let data = zip.finish().unwrap().into_inner();
        std::fs::write(root.join("app.zip"), &data).unwrap();
        let meta = json!({
            "id": id,
            "name": "Range Demo",
            "version": "1.0",
            "bundle_url": "./app.zip",
            "bundle_size": data.len(),
            "bundle_hash": format!("sha256:{:x}", Sha256::digest(&data))
        });
        let manifest = root.join("metadata.json");
        std::fs::write(&manifest, meta.to_string()).unwrap();
        let bundle = Entry::preview(&manifest).unwrap().load().unwrap();
        let _ = std::fs::remove_dir_all(root);
        bundle
    }

    #[test]
    fn normalizes_bundle_range_and_synthesizes_partial_headers() {
        let bundle = sample_bundle("range.demo.dweb");
        let url = "https://www.range.demo.dweb/index.html";
        assert_eq!(normalize_bundle_range(&bundle, url, "", ""), None);
        assert_eq!(
            normalize_bundle_range(&bundle, "https://other.example/", "bytes=0-3", ""),
            None
        );
        assert_eq!(
            normalize_bundle_range(&bundle, url, "bytes=2-5", ""),
            Some("bytes=2-5".into())
        );
        assert_eq!(
            normalize_bundle_range(&bundle, url, "bytes=2-5", "W/\"etag\""),
            Some(String::new())
        );

        let partial = respond_bundle(Some(&bundle), "GET", url, "bytes=2-5");
        assert_eq!(partial.asset.status, 206);
        assert_eq!(partial.asset.body(), b"2345");
        assert_eq!(partial.policy, BUNDLE_POLICY);
        let headers = partial.headers();
        assert!(headers.contains(&("Accept-Ranges", "bytes".into())));
        assert!(headers.contains(&("Content-Length", "4".into())));
        assert!(headers.contains(&("Content-Range", "bytes 2-5/10".into())));
        assert!(headers.contains(&("Content-Security-Policy", BUNDLE_POLICY.into())));
    }
}
