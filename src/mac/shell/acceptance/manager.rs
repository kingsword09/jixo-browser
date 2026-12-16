//! Run only in a newly-created, test-only profile. The first chooser is a
//! real AppKit panel. Subsequent selections originate from the local fixture.
use super::{Action, Command, Driver, SMOKE_PASSED, Shell, click};
use crate::mac::shell::current;
use cef::*;
use fde2e_browser::modules::{DESK, DIRECTORY, MANAGER};
use objc2_app_kit::{NSApplication, NSSavePanel};

const ID: &str = "window.demo.dweb";

fn drive_picker(root: Option<&std::path::Path>) -> bool {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return false;
    };
    let windows = NSApplication::sharedApplication(mtm).windows();
    for i in 0..windows.count() {
        let window = windows.objectAtIndex(i);
        if let Some(panel) = window.downcast_ref::<NSSavePanel>()
            && panel.isVisible()
            && (panel.title().to_string().contains("metadata.json")
                || panel.message().to_string().contains("metadata.json"))
        {
            if let Some(root) = root {
                use objc2_foundation::{NSString, NSURL};
                panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(
                    &NSString::from_str(&root.to_string_lossy()),
                    true,
                )));
                println!("Native fixture directory requested");
                return true;
            }
            // This is the package chooser owned by this temporary process.
            unsafe {
                panel.cancel(None);
            }
            println!("Native macOS application manifest picker cancelled");
            return true;
        }
    }
    false
}

impl Driver {
    pub(super) fn manager_step(&self, shell: &Shell) {
        let Some(tab) = shell.active() else {
            return;
        };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let ready = browser.is_loading() == 0;
        let home = ready && tab.address == MANAGER && tab.title == "安装管理";
        let normal = tab.session.profile == shell.normal.profile;
        let detail = ready && tab.title == "应用详情";
        let count = shell.tabs.borrow().entries().len();
        let stage = self.stage.get();
        let check = |selector: &str, text: &str| -> bool {
            if !self.resolving_link.replace(true) {
                let script = format!(
                    r##"(async()=>{{
                    await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
                    const body=document.body.innerText;
                    if (!body.includes({expected})) throw Error("Wrong content " + body);
                    const key={selector};
                    if (!key) return !document.querySelector("#choose,#remove,#confirm") && !!document.querySelector(".empty");
                    const item=document.querySelector(key);
                    if (!item) throw Error("Missing link " + key + " in " + body);
                    item.scrollIntoView({{block:"center"}});
                    const r=item.getBoundingClientRect();
                    return [Math.floor(r.x+r.width/2),Math.floor(r.y+r.height/2)];
                }})()"##,
                    expected = serde_json::json!(text),
                    selector = serde_json::json!(selector)
                );
                tab.scripts.evaluate(&browser, &script, 5000, |result| {
                    if let Some(shell) = current() {
                        shell.test.replies.borrow_mut().push(("manager", result));
                    }
                });
                return false;
            }
            let Some((_, value)) = self.replies.borrow_mut().pop() else {
                return false;
            };
            self.resolving_link.set(false);
            if selector.is_empty() && matches!(&value,Ok(s) if s=="true") {
                return true;
            }
            if let Some([x, y]) = value
                .as_ref()
                .ok()
                .and_then(|s| serde_json::from_str::<[i32; 2]>(s).ok())
            {
                click(&browser, x, y);
                return true;
            }
            eprintln!("Manager stage {stage} renderer check failed {value:?}");
            Action::Quit.later();
            false
        };
        let desktop_has = |label: &str| -> bool {
            let Some(desk) = shell
                .surface_for(DESK)
                .and_then(|s| s.selected.get())
                .and_then(|id| shell.tab(id))
            else {
                return false;
            };
            let Some(view) = desk.view.browser() else {
                return false;
            };
            if view.is_loading() != 0 || desk.title != "Dweb 桌面" {
                return false;
            }
            if !self.resolving_link.replace(true) {
                let script = format!(
                    r##"(() => {{
                    const selector='a[data-app="window.demo.dweb"]';
                    const tile=document.querySelector('.grid '+selector+' .label');
                    return document.querySelectorAll(selector).length===({name} ? 1 : 0) &&
                        ({name} ? tile?.textContent==={name} : !tile);
                }})()"##,
                    name = serde_json::json!(label)
                );
                desk.scripts.evaluate(&view, &script, 5000, |result| {
                    if let Some(shell) = current() {
                        shell
                            .test
                            .replies
                            .borrow_mut()
                            .push(("desktop-catalogue", result));
                    }
                });
                return false;
            }
            let Some((_, value)) = self.replies.borrow_mut().pop() else {
                return false;
            };
            self.resolving_link.set(false);
            matches!(value,Ok(ref s) if s=="true")
        };
        if shell.options.native_picker_test
            && matches!(stage, 5 | 7 | 13)
            && home
            && self.polls.get() == 5
        {
            drive_picker(shell.options.manager_test.as_deref());
        }
        let mut advanced = true;
        match stage {
            0 if ready && tab.title == "Ordinary profile" => shell.perform(Action::Desk),
            1 if ready && tab.title == "Dweb 桌面" && desktop_has("") => {
                shell.perform(Action::Manager)
            }
            2 if home && normal => advanced = check("#choose", "没有已安装"),
            3 if shell.manager.picker_calls.get() == 1 => advanced = drive_picker(None),
            4 if home && shell.manager.dismissed.get() => advanced = check("#choose", "没有已安装"),
            5 if ready && tab.title == "确认安装" => advanced = check("#cancel", "1.0.0"),
            6 if home && !shell.apps.borrow().contains_key(ID) => {
                advanced = check("#choose", "已取消操作")
            }
            7 if ready && tab.title == "确认安装" => advanced = check("#confirm", ID),
            8 if home
                && shell.apps.borrow().contains_key(ID)
                && desktop_has("Window demo 1.0.0") =>
            {
                println!("Desktop received the new application");
                shell.perform(Action::Modules);
            }
            9 if ready && tab.address == DIRECTORY && tab.title == "DWeb 模块" => {
                advanced = check("a[href='dweb://open?app_id=window.demo.dweb']", ID)
            }
            10 if ready && tab.title == "installed-1" && count == 4 => {
                println!("In-window install and DNS launch confirmed");
                shell.perform(Action::Close(browser.identifier()));
            }
            11 if ready
                && tab.address == DIRECTORY
                && count == 3
                && shell.closing.borrow().is_empty() =>
            {
                shell.perform(Action::Manager)
            }
            12 if home => advanced = check("#choose", "1.0.0"),
            13 if ready && tab.title == "确认更新" => {
                advanced = check("#confirm", "1.0.0 → 1.1.0")
            }
            14 if home && desktop_has("Window demo 1.1.0") => {
                println!("Desktop received the updated application name")
            }
            15 if home => advanced = check("a[href='/detail?app_id=window.demo.dweb']", "已更新"),
            16 if detail => advanced = check("a.open", "1.1.0"),
            17 if ready && tab.title == "installed-2" && count == 4 => {
                println!("In-window update and replacement frontend confirmed");
                shell.perform(Action::Close(browser.identifier()));
            }
            18 if detail && count == 3 && shell.closing.borrow().is_empty() => {
                advanced = check("#remove", ID)
            }
            19 if ready && tab.title == "确认卸载" => advanced = check("#confirm", "1.1.0"),
            20 if home
                && !shell.apps.borrow().contains_key(ID)
                && !shell.normal.registry().contains(ID)
                && desktop_has("") =>
            {
                println!("Desktop reflected update and removal");
                shell.perform(Action::NewPrivate);
            }
            21 if ready && tab.title == "Dweb Browser" && tab.session.profile.is_private() => {
                shell.perform(Action::Manager)
            }
            22 if home && tab.session.profile.is_private() => {
                if check("", "没有已安装") {
                    println!("In-window removal and private manager restrictions confirmed");
                    SMOKE_PASSED.set(true);
                    Action::Quit.later();
                    return;
                }
                advanced = false;
            }
            _ => advanced = false,
        }
        if advanced {
            println!("Manager stage {stage} completed");
            self.advance();
        } else {
            self.polls.set(self.polls.get() + 1);
            if self.polls.get() > 140 {
                eprintln!(
                    "Manager stage {stage} timeout, title {}, address {}, views {count}",
                    tab.title, tab.address
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 85);
    }
}
