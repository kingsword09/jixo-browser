use super::{Action, Driver, SMOKE_PASSED, Shell, command_task};
use cef::*;

const EDITOR: &str = "editor.demo.dweb";

fn editor_id(shell: &Shell) -> Option<i32> {
    shell
        .tabs
        .borrow()
        .entries()
        .iter()
        .find_map(|(id, tab)| (tab.session.module() == Some(EDITOR)).then_some(*id))
}

fn terminate_editor(shell: &Shell) -> Option<()> {
    let id = editor_id(shell)?;
    let manager = task_manager_get()?;
    let task = manager.task_id_for_browser_id(id);
    (task >= 0 && manager.kill_task(task) != 0).then_some(())
}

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
            let _ = std::fs::write(
                shell.options.data_dir.join("ipc-result.txt"),
                format!("IPC acceptance failed at {} {titles:?}", self.stage.get()),
            );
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
                shell.activate_app(EDITOR, true);
                self.advance();
            }
            2 if has("service-waiting") && terminate_editor(shell).is_some() => {
                self.advance();
            }
            3 if has("consumer-gone")
                && let Some(id) = editor_id(shell)
                && let Some(browser) = browser_host_get_browser_by_identifier(id)
                && let Some(frame) = browser.main_frame() =>
            {
                self.advance();
                frame.load_url(Some(&CefString::from(
                    "https://www.editor.demo.dweb/?restart",
                )));
            }
            4 if has("service-reloaded")
                && let Some(title) = titles.iter().find(|s| s.starts_with("ipc-done ")) =>
            {
                let _ = std::fs::write(shell.options.data_dir.join("ipc-result.txt"), title);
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
