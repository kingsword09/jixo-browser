use super::{Action, current};
use crate::engine::cef::diagnostics;
use crate::{
    engine::local::{BrowseContext, NavigationDecision, classify_navigation},
    library::Library,
};
use cef::*;
use jixo_browser::engine::cef::ipc;
use serde_json::json;
use std::sync::Arc;

pub(super) use crate::engine::cef::local::range_request;

wrap_request_handler! {
    pub(in crate::windows) struct LocalNavigation { library: Arc<Library> }
    impl RequestHandler {
        fn on_render_process_terminated(&self, browser: Option<&mut Browser>, status: TerminationStatus, error_code: i32, _error_string: Option<&CefString>) {
            if let Some(b)=browser.as_deref(){ipc::revoke(b.identifier());}
            diagnostics::load("renderer.terminated", browser.as_deref(), None, json!({"status": format!("{status:?}"), "error_code": error_code}));
        }
        fn on_document_available_in_main_frame(&self, browser: Option<&mut Browser>) {
            diagnostics::load("page.document.available", browser.as_deref(), None, json!({}));
        }
        fn on_open_urlfrom_tab(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>,
            url: Option<&CefString>, _disposition: WindowOpenDisposition, gesture: i32) -> i32 {
            let (Some(shell), Some(browser), Some(url)) = (current(), browser, url) else {
                return 0;
            };
            i32::from(shell.intercept_app(
                browser.identifier(),
                &url.to_string(),
                gesture != 0 && frame.is_some_and(|f| f.is_main() != 0),
            ))
        }
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>,
            request: Option<&mut Request>, gesture: i32, redirect: i32) -> i32 {
            let Some(request) = request else { return 0; };
            let target = CefString::from(&request.url()).to_string();
            let method = CefString::from(&request.method()).to_string();
            let shell = current();
            if target.starts_with("dweb:")
                && let Some(shell) = shell.as_deref()
                && shell.options.windows_test
            {
                shell.test.report(&format!(
                    "Windows acceptance observed DWeb navigation gesture={gesture} redirect={redirect} url={target}"
                ));
            }
            let id = browser.as_deref().map(Browser::identifier);
            let is_main_frame = frame.as_deref().is_some_and(|f| f.is_main() != 0);
            let source = frame
                .as_deref()
                .map(|f| CefString::from(&f.url()).to_string())
                .unwrap_or_default();
            let has_view = shell.is_some() && id.is_some() && frame.is_some();
            let is_active_tab = matches!((shell.as_deref(), id), (Some(shell), Some(id)) if shell.tabs.borrow().active() == Some(id));
            let decision = classify_navigation(
                &self.library,
                &BrowseContext {
                    target: &target,
                    source: &source,
                    method: &method,
                    is_main_frame: has_view && is_main_frame,
                    has_gesture: gesture != 0,
                    is_redirect: redirect != 0,
                    is_active_tab,
                },
                |url, interactive| match (shell.as_deref(), id) {
                    (Some(shell), Some(id)) => shell.intercept_app(id, url, interactive),
                    _ => false,
                },
            );
            match decision {
                NavigationDecision::Allow => 0,
                NavigationDecision::Cancel => 1,
                NavigationDecision::ManagerClick { source, target } => {
                    if let (Some(shell), Some(id)) = (shell, id) {
                        shell.manager_click(id, &source, &target);
                    }
                    1
                }
                NavigationDecision::DwebLink { target } => {
                    if let (Some(shell), Some(id)) = (shell, id) {
                        shell.clicked_link(id, &target);
                    }
                    1
                }
                NavigationDecision::ChangeLibrary(change) => {
                    if let Some(id) = id {
                        Action::ChangeLibrary(id, change).later();
                    }
                    1
                }
            }
        }
    }
}

wrap_load_handler! {
    pub(in crate::windows) struct Visits;
    impl LoadHandler {
        fn on_loading_state_change(&self, browser: Option<&mut Browser>, loading: i32, _back: i32, _forward: i32) {
            diagnostics::load("page.loading", browser.as_deref(), None, json!({"loading": loading != 0}));
        }
        fn on_load_error(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, code: Errorcode, _text: Option<&CefString>, failed_url: Option<&CefString>) {
            diagnostics::load("page.load.error", browser.as_deref(), frame.as_deref(), json!({"code": format!("{code:?}"), "url": failed_url.map(|url| diagnostics::safe_url(&url.to_string()))}));
        }
        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition: TransitionType) {
            diagnostics::load("page.load.start", browser.as_deref(), frame.as_deref(), json!({}));
            if let (Some(shell), Some(browser), Some(frame)) = (current(), browser, frame)
                && frame.is_main() != 0
                && let Some(tab) = shell.tab(browser.identifier())
            {
                tab.scripts.new_document();
                ipc::navigate(browser.identifier(),frame,tab.session.ipc.clone(),tab.scripts.document().unwrap_or_default());
            }
        }
        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, status: i32) {
            diagnostics::load("page.load.end", browser.as_deref(), frame.as_deref(), json!({"status": status}));
            if !(200..300).contains(&status) {
                return;
            }
            if let (Some(shell), Some(browser), Some(frame)) = (current(), browser, frame)
                && frame.is_main() != 0
                && let Some(tab) = shell.tabs.borrow().get(browser.identifier())
                && !tab.session.profile.is_private()
            {
                let url = CefString::from(&frame.url()).to_string();
                if let Err(e) = tab.session.library.visit(&url, &tab.title) {
                    eprintln!("Cannot save history: {e}");
                }
            }
        }
    }
}
