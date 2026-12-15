//! Host entry points for the web.browser.dweb module.
use super::{Action, Shell, current};
use cef::*;
use fde2e_browser::{
    browser_link::{BrowserLink, Target},
    library::PROVIDERS,
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

impl Shell {
    pub(super) fn dispatch_link(&self, link: &BrowserLink) -> bool {
        let Some(tab) = self.active() else {
            return false;
        };
        let provider = PROVIDERS[tab.session.library.provider_index().unwrap_or_default()];
        let Some(address) = link.destination(provider) else {
            return false;
        };
        match link.target {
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

    pub(super) fn clicked_link(&self, id: i32, raw: &str) {
        if self.tabs.borrow().active() != Some(id) {
            return;
        }
        if let Some(link) = BrowserLink::parse(raw)
            && let Some(document) = self.active().and_then(|t| t.scripts.document())
        {
            post_task(ThreadId::UI, Some(&mut Dispatch::new(id, document, link)));
        }
    }
}

wrap_task! {
    struct Dispatch { id:i32, document:u64, link: BrowserLink }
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
