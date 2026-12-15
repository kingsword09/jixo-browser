//! The fixture checks both DOM storage and cookies on a single loopback origin.
use super::{Action, Command, Driver, SMOKE_PASSED, Shell, click};
use cef::*;
use fde2e_browser::profile::ProfileName;
use std::path::Path;

impl Driver {
    pub(super) fn profile_step(&self, shell: &Shell) {
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let Some(context) = browser.host().and_then(|host| host.request_context()) else {
            return;
        };
        let profile = &tab.session.profile;
        let cache = CefString::from(&context.cache_path()).to_string();
        let cache_ok = match profile.cache_dir(&shell.options.data_dir) {
            Some(dir) => {
                !cache.is_empty()
                    && Path::new(&cache).canonicalize().ok() == dir.canonicalize().ok()
            }
            None => cache.is_empty(),
        };
        if !cache_ok || context.is_sharing_with(Some(&mut tab.session.context.clone())) == 0 {
            eprintln!(
                "Unexpected cache path or web storage context for tab {}",
                browser.identifier()
            );
            Action::Quit.later();
            return;
        }
        let count = shell.tabs.borrow().entries().len();
        let stage = self.stage.get();
        let title = tab.title.as_str();
        let normal = &shell.normal.profile;
        let named = ProfileName::browser("工作 / Mac").unwrap();
        let private = normal.private("session-A").unwrap();
        let url = |suffix: &str| {
            format!(
                "{}/{}",
                shell.options.url.trim_end_matches("/normal"),
                suffix
            )
        };
        let saved = || tab.session.library.bookmarked(&url("a")).ok();
        let loaded = browser.is_loading() == 0;
        if self.polls.get() == 0 {
            println!(
                "Profile stage {stage}, {count} tabs, private {}, title {title}",
                profile.is_private()
            );
        }
        let mut progress = true;
        match stage {
            1 if loaded && title == "scope-normal" && profile == normal => {
                shell.perform(Action::Bookmark);
                shell.open_profile(named.clone(), &url("named"));
            }
            2 if loaded && title == "scope-named" && *profile == named => {
                self.original.set(browser.identifier());
                if let Some(frame) = browser.main_frame() {
                    frame.execute_java_script(
                        Some(&CefString::from("window.liveTabToken = 42")),
                        None,
                        1,
                    );
                }
                shell.perform(Action::Bookmark);
                shell.open_profile(private.clone(), &url("a"));
            }
            3 if loaded && title == "scope-a" && *profile == private && saved() == Some(false) => {
                shell.perform(Action::Bookmark);
                shell.perform(Action::New);
            }
            4 if loaded
                && title == "Dweb Browser"
                && count == 4
                && *profile == private
                && saved() == Some(true) =>
            {
                shell.navigate(&url("read-a"));
            }
            5 if loaded && title == "scope-read-a" && *profile == private => {
                click(&browser, 32, 32);
            }
            6 if loaded
                && title == "scope-popup"
                && count == 5
                && *profile == private
                && saved() == Some(true) =>
            {
                shell.perform(Action::NewPrivate);
            }
            7 if loaded
                && title == "Dweb Browser"
                && count == 6
                && profile.is_private()
                && *profile != private
                && saved() == Some(false) =>
            {
                shell.navigate(&url("b"));
            }
            8 if loaded && title == "scope-b" => {
                let ids: Vec<_> = shell
                    .tabs
                    .borrow()
                    .entries()
                    .iter()
                    .filter(|(_, t)| t.session.profile == private)
                    .map(|(id, _)| *id)
                    .collect();
                if ids.len() != 3 {
                    eprintln!("Incorrect session A membership");
                    Action::Quit.later();
                    return;
                }
                for id in ids {
                    shell.perform(Action::Close(id));
                }
            }
            9 if count == 3 && title == "scope-b" && shell.closing.borrow().is_empty() => {
                shell.open_profile(private.clone(), &url("reset"));
            }
            10 if loaded
                && title == "scope-reset"
                && *profile == private
                && saved() == Some(false) =>
            {
                shell.open_profile(named.clone(), &url("read-named"));
            }
            11 if loaded && title == "scope-read-named" && *profile == named => {
                shell.perform(Action::NewNormal);
            }
            12 if loaded && title == "Dweb Browser" && profile == normal => {
                shell.navigate(&url("read-normal"));
            }
            13 if loaded && title == "scope-read-normal" && profile == normal && count == 6 => {
                shell.perform(Action::Select(self.original.get()));
            }
            14 if loaded
                && browser.identifier() == self.original.get()
                && *profile == named
                && title == "scope-named"
                && tab.view.is_drawn() != 0 =>
            {
                if let Some(frame) = browser.main_frame() {
                    frame.execute_java_script(
                        Some(&CefString::from(
                            "if (window.liveTabToken === 42) document.title='scope-retained'",
                        )),
                        None,
                        1,
                    );
                }
            }
            15 if title == "scope-retained" && browser.identifier() == self.original.get() => {
                SMOKE_PASSED.set(true);
                println!(
                    "CEF profile contexts, private session reset and popup inheritance confirmed"
                );
                Action::Quit.later();
                return;
            }
            _ => progress = false,
        }
        if progress {
            self.advance();
        } else {
            self.polls.set(self.polls.get() + 1);
            if self.polls.get() > 120 || title.starts_with("storage-failed") {
                eprintln!("Profile stage {stage} failed ({count} tabs, title {title})");
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 80);
    }
}
