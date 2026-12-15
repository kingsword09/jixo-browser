use super::{Action, Command, Driver, SMOKE_PASSED, Shell, click};
use cef::*;
use url::Url;

fn submit(shell: &Shell, link: &str) {
    shell.perform(Action::Edit);
    shell
        .surface()
        .controls
        .address
        .set_text(Some(&CefString::from(link)));
    shell.surface().window.send_key_press(13, 0);
}

impl Driver {
    pub(super) fn routes_step(&self, shell: &Shell) {
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let stage = self.stage.get();
        let count = shell.tabs.borrow().entries().len();
        let id = browser.identifier();
        let title = tab.title.as_str();
        let ready = browser.is_loading() == 0;
        let base = shell.options.url.trim_end_matches("/start");
        let mut progress = true;
        match stage {
            1 if ready && title == "route-start" && count == 1 && self.polls.get() >= 3 => {
                self.original.set(id);
                click(&browser, 35, 35);
            }
            2 if ready
                && title == "route-second"
                && id != self.original.get()
                && count == 2
                && tab.address == format!("{base}/second?arg=a%2Bb&value=42#keep") =>
            {
                self.original.set(id);
                let mut url = Url::parse("dweb://search").unwrap();
                url.query_pairs_mut()
                    .append_pair("q", &format!("{base}/third"));
                submit(shell, url.as_str());
            }
            3 if ready && title == "route-third" && id == self.original.get() && count == 2 => {
                let mut url = Url::parse("file://web.browser.dweb/openinbrowser").unwrap();
                url.query_pairs_mut()
                    .append_pair("target", "_self")
                    .append_pair("url", &format!("{base}/fourth"));
                submit(shell, url.as_str());
            }
            4 if ready && title == "route-fourth" && id == self.original.get() && count == 2 => {
                submit(
                    shell,
                    "dweb://openinbrowser?url=file%3A%2F%2F%2Ftmp%2Fforbidden",
                );
            }
            5 if self.polls.get() >= 2
                && title == "route-fourth"
                && shell.surface().controls.address.has_focus() != 0 =>
            {
                let mut url = Url::parse("dweb://openinbrowser").unwrap();
                url.query_pairs_mut()
                    .append_pair("target", "_system")
                    .append_pair("url", &format!("{base}/external"));
                submit(shell, url.as_str());
            }
            6 if self.system_handler.get() && title == "route-fourth" && count == 2 => {
                shell.perform(Action::Back);
            }
            7 if ready && title == "route-third" && count == 2 && id == self.original.get() => {
                println!(
                    "CEF DWeb link launch, click, search, module alias and tab targets confirmed"
                );
                shell.perform(Action::NewPrivate);
            }
            8 if ready
                && count == 3
                && tab.session.profile.is_private()
                && title == "Dweb Browser" =>
            {
                shell.navigate(&format!("{base}/private"));
            }
            9 if ready && title == "route-private" && self.polls.get() >= 2 => {
                self.original.set(id);
                click(&browser, 35, 35);
            }
            10 if ready
                && count == 4
                && title == "route-inherited"
                && tab.session.profile.is_private()
                && shell
                    .session_for(self.original.get())
                    .is_some_and(|session| std::rc::Rc::ptr_eq(&session, &tab.session)) =>
            {
                println!("DWeb link inherited the private session and its same-origin marker");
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
            if self.polls.get() > 95 {
                eprintln!(
                    "Browser route stage {stage} failed, title {title}, {} tabs, address {}",
                    count, tab.address
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 75);
    }
}
