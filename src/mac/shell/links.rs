//! Host entry points for web.browser.dweb and dns.std.dweb.
use super::{Action, Shell, current};
use cef::*;
use fde2e_browser::{
    apps::Entry, browser_link::Target, bundle::Bundle, library::PROVIDERS, modules::Link,
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::sync::Arc;

impl Shell {
    pub(super) fn dispatch_link(&self, link: &Link) -> bool {
        let Some(tab) = self.active() else {
            return false;
        };
        if let Link::OpenApp(id) = link {
            if !tab.session.registry().contains(id) {
                return false;
            }
            return self.activate_app(id, false);
        }
        let provider = PROVIDERS[tab.session.library.provider_index().unwrap_or_default()];
        let Some(address) = link.destination(provider) else {
            return false;
        };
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

    pub(super) fn clicked_link(&self, id: i32, raw: &str) {
        if self.tabs.borrow().active() != Some(id) {
            return;
        }
        if let Some(tab) = self.active()
            && let Some(link) = tab.session.parse_link(raw)
            && let Some(document) = tab.scripts.document()
        {
            post_task(ThreadId::UI, Some(&mut Dispatch::new(id, document, link)));
        }
    }
}

wrap_task! {
    struct Dispatch { id:i32, document:u64, link: Link }
    impl Task {
        fn execute(&self) {
            if let Some(shell)=current()
                && shell.tabs.borrow().active()==Some(self.id)
                && shell.active().and_then(|t| t.scripts.document())==Some(self.document) {
                shell.dispatch_link(&self.link);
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
