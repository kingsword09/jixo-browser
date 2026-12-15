//! Host entry points for web.browser.dweb and dns.std.dweb.
use super::{Action, Shell, current};
use cef::*;
use fde2e_browser::{browser_link::Target, library::PROVIDERS, modules::Link};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

impl Shell {
    pub(super) fn dispatch_link(&self, link: &Link) -> bool {
        let Some(tab) = self.active() else {
            return false;
        };
        if let Link::OpenApp(id) = link {
            if !tab.session.registry.contains(id) {
                return false;
            }
            return self.activate_app(id);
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

    fn activate_app(&self, id: &str) -> bool {
        let Some(bundle) = self.options.bundle.as_ref().filter(|b| b.app.id == id) else {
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
        self.open_profile(profile, &origin).is_some()
    }

    pub(super) fn clicked_link(&self, id: i32, raw: &str) {
        if self.tabs.borrow().active() != Some(id) {
            return;
        }
        if let Some(tab) = self.active()
            && let Some(link) = Link::parse_in(raw, &tab.session.registry)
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
