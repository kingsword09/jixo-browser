//! Desk renders the searchable catalogue. AppKit owns the running taskbar.
use super::{HOME, Shell};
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
        let browser = tab.browser.clone();
        let frame = browser.main_frame()?;
        (CefString::from(&frame.url()).to_string() == DESKTOP).then_some(browser)
    }

    pub(super) fn reload_desk(&self) {
        if let Some(browser) = self.desk_browser() {
            browser.reload_ignore_cache();
        }
    }
}
