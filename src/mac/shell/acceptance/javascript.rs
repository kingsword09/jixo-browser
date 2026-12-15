use super::{Action, Command, Driver, SMOKE_PASSED, Shell};
use crate::mac::shell::current;
use cef::*;
use fde2e_browser::javascript::Outcome;

pub(in crate::mac::shell) const INITIALIZER: &str =
    "window.initCount = (window.initCount || 0) + 1; window.hostSeed = 40;";

fn record(name: &'static str, outcome: Outcome) {
    if let Some(shell) = current() {
        shell.test.replies.borrow_mut().push((name, outcome));
    }
}

impl Driver {
    pub(super) fn javascript_step(&self, shell: &Shell) {
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let ready = browser.is_loading() == 0;
        let title = tab.title.as_str();
        let stage = self.stage.get();
        let mut progress = true;
        match stage {
            0 if ready && title == "init-first" => {
                self.original.set(browser.identifier());
                for (name, expr, timeout) in [
                    (
                        "slow",
                        "new Promise(resolve => setTimeout(() => resolve({value:hostSeed+2,tag:'测试'}),250))",
                        5000,
                    ),
                    ("fast", "await Promise.resolve('ok')", 5000),
                    (
                        "reject",
                        "Promise.reject(new Error('expected rejection'))",
                        5000,
                    ),
                    ("undefined", "void 0", 5000),
                    ("syntax", "1 +", 5000),
                    (
                        "timeout",
                        "new Promise(resolve => setTimeout(() => resolve('late'),180))",
                        100,
                    ),
                ] {
                    tab.scripts
                        .evaluate(&browser, expr, timeout, move |result| record(name, result));
                }
            }
            1 if self.replies.borrow().len() >= 6 => {
                let results = self.replies.take();
                let get = |key| {
                    results
                        .iter()
                        .find(|(name, _)| *name == key)
                        .map(|(_, r)| r.as_deref().map_err(String::as_str))
                };
                let pos = |key| results.iter().position(|(name, _)| *name == key);
                if results.len() != 6
                    || get("slow") != Some(Ok(r#"{"value":42,"tag":"测试"}"#))
                    || get("fast") != Some(Ok(r#""ok""#))
                    || pos("fast") >= pos("slow")
                    || get("reject") != Some(Err("Error: expected rejection"))
                    || get("undefined") != Some(Ok("undefined"))
                    || !matches!(get("syntax"),Some(Err(message)) if message.contains("SyntaxError"))
                    || get("timeout") != Some(Err("JavaScript evaluation timed out"))
                {
                    eprintln!("Unexpected JavaScript replies {results:?}");
                    Action::Quit.later();
                    return;
                }
                println!(
                    "CEF awaited JS values, out-of-order completion, rejection, syntax and timeout confirmed"
                );
                let prefix = shell.options.url.trim_end_matches("/first");
                shell.navigate(&format!("{prefix}/second"));
            }
            2 if ready && title == "init-second" && browser.identifier() == self.original.get() => {
                tab.scripts.evaluate(
                    &browser,
                    "[window.initCount, window.hostSeed, window.frames[0].initCount ?? null]",
                    5000,
                    |result| record("frames", result),
                );
            }
            3 if !self.replies.borrow().is_empty() => {
                let values = self.replies.take();
                if values != vec![("frames", Ok("[1,40,null]".into()))] {
                    eprintln!("Unexpected script exposure {values:?}");
                    Action::Quit.later();
                    return;
                }
                println!("CEF initialization before both documents, main-frame scope confirmed");
                tab.scripts
                    .evaluate(&browser, "new Promise(() => {})", 5000, |result| {
                        record("close", result)
                    });
                shell.perform(Action::Close(browser.identifier()));
            }
            4 if ready
                && title == "Dweb Browser"
                && browser.identifier() != self.original.get()
                && !self.replies.borrow().is_empty() =>
            {
                let values = self.replies.take();
                if values != vec![("close", Err("View closed".into()))] {
                    eprintln!("Unexpected close results {values:?}");
                    Action::Quit.later();
                    return;
                }
                println!("CEF pending expression canceled on view closure");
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
            if self.polls.get() > 145 || title.starts_with("init-failed") {
                eprintln!(
                    "JavaScript stage {stage} failed, page {title}, replies {:?}",
                    self.replies.borrow()
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 75);
    }
}
