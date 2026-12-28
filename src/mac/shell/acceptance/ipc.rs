use super::{Action, Driver, SMOKE_PASSED, Shell, command_task};
use cef::*;

impl Driver {
    pub(super) fn ipc_step(&self, shell: &Shell) {
        let titles: Vec<_> = shell
            .tabs
            .borrow()
            .entries()
            .iter()
            .map(|(_, t)| t.title.clone())
            .collect();
        let has = |title: &str| titles.iter().any(|s| s == title);
        if self.polls.get() > 1000 || titles.iter().any(|s| s.starts_with("ipc-error")) {
            eprintln!("IPC acceptance failed at {} {titles:?}", self.stage.get());
            Action::Quit.later();
            return;
        }
        match self.stage.get() {
            0 if has("ordinary-isolated") => {
                shell.activate_app("photos.demo.dweb", true);
                self.advance();
            }
            1 if has("service-ready") => {
                shell.activate_app("editor.demo.dweb", true);
                self.advance();
            }
            2 if has("service-reloaded")
                && let Some(title) = titles.iter().find(|s| s.starts_with("ipc-done ")) =>
            {
                println!("{title}");
                SMOKE_PASSED.set(true);
                Action::Quit.later();
                return;
            }
            _ => self.polls.set(self.polls.get() + 1),
        }
        post_delayed_task(ThreadId::UI, Some(&mut command_task(Action::Test)), 50);
    }
}
