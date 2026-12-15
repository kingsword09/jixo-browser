//! The desktop is a separate, trusted local document. Keep the window map
//! in Rust. Publish only the module identifiers needed for its running dots.
use super::{Action, HOME, Shell};
use cef::*;
use fde2e_browser::modules::{BROWSER, DESK, DESKTOP, JMM, MANAGER};
use std::rc::Rc;

pub(super) fn surface_key(address: &str) -> &'static str {
    if address == DESKTOP {
        DESK
    } else if address.starts_with(MANAGER) {
        JMM
    } else {
        BROWSER
    }
}

impl Shell {
    pub(super) fn show_desk(&self) -> bool {
        self.focus_surface(DESK) || self.open_in(Rc::clone(&self.normal), DESKTOP).is_some()
    }

    pub(super) fn show_browser(&self) -> bool {
        self.focus_surface(BROWSER) || self.open_in(Rc::clone(&self.normal), HOME).is_some()
    }

    fn desk_browser(&self) -> Option<Browser> {
        let surface = self.surface_for(DESK)?;
        let tab = self.tab(surface.selected.get()?)?;
        if !Rc::ptr_eq(&tab.session, &self.normal) || tab.address != DESKTOP {
            return None;
        }
        let browser = tab.view.browser()?;
        let frame = browser.main_frame()?;
        (CefString::from(&frame.url()).to_string() == DESKTOP).then_some(browser)
    }

    pub(super) fn reload_desk(&self) {
        if let Some(browser) = self.desk_browser() {
            browser.reload_ignore_cache();
        }
    }

    pub(super) fn sync_tasks(&self) {
        let Some(browser) = self.desk_browser() else {
            return;
        };
        let Some(frame) = browser.main_frame() else {
            return;
        };
        let mut ids: Vec<_> = self
            .windows
            .borrow()
            .keys()
            .filter(|key| key.as_str() != DESK)
            .cloned()
            .collect();
        ids.sort_unstable();
        let script = format!(
            "if(location.href==='{}')window.updateTasks?.({})",
            DESKTOP,
            serde_json::json!(ids)
        );
        frame.execute_java_script(Some(&CefString::from(script.as_str())), None, 1);
    }

    pub(super) fn desk_loaded(&self, id: i32) {
        if self
            .surface_for(DESK)
            .is_some_and(|s| s.selected.get() == Some(id))
        {
            Action::SyncTasks.later();
        }
    }
}
