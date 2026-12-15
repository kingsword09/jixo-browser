use super::{Action, Command, Driver, SMOKE_PASSED, Shell};
use crate::mac::shell::current;
use cef::*;
use std::path::Path;

impl Driver {
    pub(super) fn bundle_step(&self, shell: &Shell) {
        let Some(bundle) = &shell.options.bundle else {
            return;
        };
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let stage = self.stage.get();
        let ready = browser.is_loading() == 0;
        let profile = bundle.profile(&shell.normal.profile);
        let mut progress = true;
        match stage {
            0 if ready
                && tab.address == bundle.origin()
                && tab.session.profile == profile
                && tab.title == "bundle-ready" =>
            {
                let Some(context) = browser.host().and_then(|host| host.request_context()) else {
                    return;
                };
                let cache = CefString::from(&context.cache_path()).to_string();
                let expected = profile
                    .cache_dir(&shell.options.data_dir)
                    .and_then(|p| p.canonicalize().ok());
                if expected.is_none()
                    || Path::new(&cache).canonicalize().ok() != expected
                    || context.is_sharing_with(Some(&mut shell.normal.context.clone())) != 0
                {
                    eprintln!("Unexpected web bundle context");
                    Action::Quit.later();
                    return;
                }
                self.original.set(browser.identifier());
                tab.scripts
                    .evaluate(&browser, "window.bundleReport", 5000, |result| {
                        if let Some(shell) = current() {
                            shell.test.replies.borrow_mut().push(("bundle", result));
                        }
                    });
            }
            1 if !self.replies.borrow().is_empty() => {
                let Some((_, Ok(report))) = self.replies.take().pop() else {
                    Action::Quit.later();
                    return;
                };
                println!("Bundle report {report}");
                shell.perform(Action::New);
            }
            2 if ready && tab.title == "Dweb Browser" && tab.session.profile == profile => {
                shell.navigate(&(bundle.origin() + "second.html"));
            }
            3 if ready
                && tab.title == "bundle-shared"
                && browser.identifier() != self.original.get()
                && tab.session.profile == profile =>
            {
                println!("CEF application cache path and cross-tab web storage confirmed");
                shell.perform(Action::NewNormal);
            }
            4 if ready
                && tab.title == "Dweb Browser"
                && tab.session.profile == shell.normal.profile =>
            {
                // Navigate the same URL in the ordinary browser, which has
                // only a local denial handler for this application host.
                shell.navigate(&(bundle.origin() + "second.html"));
            }
            5 if ready
                && tab.address == bundle.origin() + "second.html"
                && tab.title == "DWeb 404"
                && tab.session.profile == shell.normal.profile =>
            {
                tab.scripts.evaluate(&browser,
                    "[performance.getEntriesByType('navigation')[0].responseStatus,location.origin,document.getElementById('app-marker') !== null,document.cookie,localStorage.getItem('test')]",
                    5000,
                    |result| {
                        if let Some(shell) = current() {
                            shell.test.replies.borrow_mut().push(("isolation",result));
                        }
                    });
            }
            6 if !self.replies.borrow().is_empty() => {
                let values = self.replies.take();
                let isolated = values
                    .first()
                    .and_then(|(_, r)| r.as_ref().ok())
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                    .is_some_and(|v| {
                        v == serde_json::json!([
                            404,
                            bundle.origin().trim_end_matches('/'),
                            false,
                            "",
                            null
                        ])
                    });
                if !isolated {
                    eprintln!("Ordinary browser received a module asset: {values:?}");
                    Action::Quit.later();
                    return;
                }
                println!("CEF application assets unavailable in the ordinary browser");
                SMOKE_PASSED.set(true);
                Action::Quit.later();
                return;
            }
            _ => progress = false,
        }
        if progress {
            self.advance();
        } else {
            self.polls.set(self.polls.get() + 1);
            if self.polls.get() > 185 || tab.title.starts_with("bundle-error") {
                eprintln!(
                    "Bundle stage {stage} failed, title {}, address {}",
                    tab.title, tab.address
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 75);
    }
}
