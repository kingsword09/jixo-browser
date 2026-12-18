//! Host entry points for web.browser.dweb and dns.std.dweb.
use super::{Action, Shell, current};
use cef::*;
use fde2e_browser::{
    apps::Entry,
    browser_link::Target,
    bundle::Bundle,
    library::PROVIDERS,
    modules::{self, Link},
    navigation::AppTarget,
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::sync::Arc;

impl Shell {
    pub(super) fn dispatch_link(&self, link: &Link) -> bool {
        let Some(tab) = self.active() else {
            return false;
        };
        if let Link::Open(module) = link {
            if module.id == modules::DESK {
                return std::rc::Rc::ptr_eq(&tab.session, &self.normal) && self.show_desk();
            }
            if tab.surface.key == modules::DESK {
                return match module.id {
                    modules::BROWSER => self.show_browser(),
                    modules::JMM => {
                        self.focus_surface(modules::JMM) || self.open_manager(modules::MANAGER)
                    }
                    _ => false,
                };
            }
        }
        if let Link::OpenApp(id) = link {
            if !tab.session.registry().contains(id) {
                return false;
            }
            if tab.surface.key == modules::DESK && self.focus_surface(id) {
                return true;
            }
            return self.activate_app(id, false);
        }
        let provider = PROVIDERS[tab.session.library.provider_index().unwrap_or_default()];
        let Some(address) = link.destination(provider) else {
            return false;
        };
        if address.starts_with(fde2e_browser::modules::MANAGER)
            && std::rc::Rc::ptr_eq(&tab.session, &self.normal)
        {
            return self.open_manager(&address);
        }
        if let Some(target) = tab.session.app_target(&address) {
            match target {
                AppTarget::Deny => return false,
                AppTarget::Browser if link.target() != Target::System => {
                    return self.open_web(&address);
                }
                AppTarget::Internal if link.target() == Target::System => return false,
                _ => {}
            }
        }
        match link.target() {
            Target::Current => self.navigate(&address),
            Target::New => return self.open_in(tab.session, &address).is_some(),
            Target::System => {
                let Some(url) = NSURL::URLWithString(&NSString::from_str(&address)) else {
                    return false;
                };
                let workspace = NSWorkspace::sharedWorkspace();
                if self.options.smoke {
                    if !self.options.routes_test
                        || workspace.URLForApplicationToOpenURL(&url).is_none()
                    {
                        return false;
                    }
                    self.test.system_handler.set(true);
                    println!("NSWorkspace found a browser for the system target");
                } else if !workspace.openURL(&url) {
                    return false;
                }
                self.perform(Action::Cancel);
            }
        }
        true
    }

    pub(super) fn activate_app(&self, id: &str, launching: bool) -> bool {
        if self.manager.writing.get() {
            return false;
        }
        let Some(bundle) = self.apps.borrow().get(id).cloned() else {
            return false;
        };
        let profile = bundle.profile(&self.normal.profile);
        let origin = bundle.origin();
        let existing = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, tab)| tab.session.profile == profile && tab.address.starts_with(&origin))
            .min_by_key(|(_, tab)| tab.address != origin)
            .map(|(id, _)| *id);
        if let Some(id) = existing {
            self.tabs.borrow_mut().select(id);
            self.activate();
            return true;
        }
        // Multiple open requests during asynchronous CEF context creation
        // correspond to a single pending instance.
        if self.opening.borrow().contains_key(&profile) {
            return true;
        }
        if !self.loading_apps.borrow_mut().insert(id.to_owned()) {
            return true;
        }
        if post_task(
            ThreadId::FILE_USER_BLOCKING,
            Some(&mut LoadApp::new(bundle.clone(), launching)),
        ) == 0
        {
            self.loading_apps.borrow_mut().remove(id);
            return false;
        }
        true
    }

    pub(super) fn open_web(&self, address: &str) -> bool {
        if let Some(tab) = self.active() {
            tab.surface.finish_edit();
            tab.surface.controls.push_snapshot(self, &tab.surface);
        }
        self.open_in(std::rc::Rc::clone(&self.normal), address)
            .is_some()
    }

    /// Intercept only top-level loads from a verified application profile.
    /// Returning true cancels CEF's inherited-context navigation or popup.
    pub(super) fn intercept_app(&self, id: i32, raw: &str, interactive: bool) -> bool {
        let Some(session) = self.session_for(id) else {
            return false;
        };
        match session.app_target(raw) {
            None | Some(AppTarget::Internal) => false,
            Some(AppTarget::Browser) => {
                if interactive {
                    self.queue_route(id, Route::Web(raw.to_owned()));
                }
                true
            }
            Some(AppTarget::Deny) => {
                // A new-window DWeb link can reach the popup callback without
                // going through on_before_browse on its opener.
                if interactive && raw.starts_with("dweb:") {
                    self.clicked_link(id, raw);
                }
                true
            }
        }
    }

    pub(super) fn clicked_link(&self, id: i32, raw: &str) {
        if let Some(link) = self.session_for(id).and_then(|s| s.parse_link(raw)) {
            self.queue_route(id, Route::Dweb(link));
        }
    }

    fn queue_route(&self, id: i32, route: Route) {
        if self.tabs.borrow().active() == Some(id)
            && let Some(document) = self.active().and_then(|t| t.scripts.document())
        {
            post_task(ThreadId::UI, Some(&mut Dispatch::new(id, document, route)));
        }
    }
}

#[derive(Clone)]
enum Route {
    Dweb(Link),
    Web(String),
}

wrap_task! {
    struct Dispatch { id:i32, document:u64, route: Route }
    impl Task {
        fn execute(&self) {
            if let Some(shell)=current()
                && shell.tabs.borrow().active()==Some(self.id)
                && shell.active().and_then(|t| t.scripts.document())==Some(self.document) {
                match &self.route {
                    Route::Dweb(link)=>{ shell.dispatch_link(link); }
                    Route::Web(address)=>{ shell.open_web(address); }
                }
            }
        }
    }
}

// No CEF views or UI-owned state cross the thread boundary. Each activation
// loads the pinned revision, rechecks its digest and inflates only that ZIP.
wrap_task! {
    struct LoadApp { entry: Entry, launching:bool }
    impl Task {
        fn execute(&self) {
            let result=self.entry.load();
            post_task(ThreadId::UI,Some(&mut ShowApp::new(self.entry.app().id.clone(),result,self.launching)));
        }
    }
}

wrap_task! {
    struct ShowApp { id:String, result:Result<Arc<Bundle>,String>, launching:bool }
    impl Task {
        fn execute(&self) {
            let Some(shell)=current() else {return;};
            shell.loading_apps.borrow_mut().remove(&self.id);
            let Some(entry)=shell.apps.borrow().get(&self.id).cloned() else {return;};
            let opened=match &self.result {
                Ok(assets)=>shell.open_with_assets(entry.profile(&shell.normal.profile),&entry.origin(),Some(Arc::clone(assets))).is_some(),
                Err(e)=>{eprintln!("Cannot open {}: {e}",self.id);false}
            };
            if !opened && self.launching {
                super::FAILED.set(true);
                Action::Quit.later();
            }
        }
    }
}
