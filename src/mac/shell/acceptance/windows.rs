//! Exercise real CEF top-level windows on the macOS UI loop.
use super::{Action, Command, Driver, SMOKE_PASSED, Shell};
use crate::mac::shell::current;
use cef::*;
use fde2e_browser::modules::{BROWSER, JMM};

const A: &str = "alpha.demo.dweb";
const B: &str = "beta.demo.dweb";

fn bounds(window: &Window) -> [i32; 4] {
    let r = window.bounds();
    [r.x, r.y, r.width, r.height]
}

impl Driver {
    pub(super) fn windows_step(&self, shell: &Shell) {
        let stage = self.stage.get();
        let polls = self.polls.get();
        let surface = |key: &str| shell.surface_for(key);
        let tab = |key: &str| {
            surface(key)
                .and_then(|s| s.selected.get())
                .and_then(|id| shell.tab(id))
        };
        let ready = |key: &str, title: &str| {
            tab(key).is_some_and(|t| {
                t.title == title
                    && t.view.is_visible() != 0
                    && t.view.browser().is_some_and(|b| b.is_loading() == 0)
            })
        };
        let front = |key: &str| shell.active().is_some_and(|t| t.surface.key == key);
        let a = surface(A);
        let b = surface(B);
        let count = shell.windows.borrow().len();
        let evaluate = |key: &str, script: &str| {
            let Some(tab) = tab(key) else { return false };
            let Some(browser) = tab.view.browser() else {
                return false;
            };
            tab.scripts.evaluate(&browser, script, 5000, |result| {
                if let Some(shell) = current() {
                    shell.test.replies.borrow_mut().push(("window", result));
                }
            });
            true
        };
        let ok = || matches!(self.replies.take().pop(),Some((_,Ok(result))) if result=="true");
        let mut advanced = true;
        match stage {
            0 if ready(BROWSER, "Window fixture") => advanced = shell.activate_app(A, false),
            1 if ready(A, "拾光笔记") && front(A) => {
                self.original
                    .set(a.as_ref().unwrap().selected.get().unwrap());
                advanced = evaluate(
                    A,
                    "(window.live=42,document.querySelector('textarea').value='未保存的草稿',true)",
                );
            }
            2 if ok() => advanced = shell.activate_app(B, false),
            3 if ready(B, "晴雨") && front(B) => shell.perform(Action::Manager),
            4 if ready(JMM, "安装管理") && count == 4 && front(JMM) => {
                let handles: std::collections::HashSet<_> = shell
                    .windows
                    .borrow()
                    .values()
                    .map(|s| s.native().map(|w| w.windowNumber()))
                    .collect();
                if handles.len() != 4
                    || handles.contains(&None)
                    || !a
                        .as_ref()
                        .is_some_and(|s| s.native().is_some_and(|w| w.isMovable()))
                    || ![A, B, BROWSER, JMM].iter().all(|k| {
                        tab(k)
                            .is_some_and(|t| t.view.is_attached() != 0 && t.view.is_visible() != 0)
                    })
                {
                    eprintln!("Invalid window handles or missing live content");
                    Action::Quit.later();
                    return;
                }
                println!("Four distinct live native windows confirmed");
                self.other_bounds
                    .set(Some(bounds(&b.as_ref().unwrap().window)));
                advanced = shell.activate_app(A, false);
            }
            5 if front(A) && count == 4 => {
                let window = &a.as_ref().unwrap().window;
                println!("Initial application bounds {:?}", bounds(window));
                window.set_bounds(Some(&Rect {
                    x: 104,
                    y: 116,
                    width: 696,
                    height: 490,
                }));
            }
            6 if a
                .as_ref()
                .is_some_and(|s| bounds(&s.window) == [104, 116, 696, 490])
                && b.as_ref()
                    .is_some_and(|s| Some(bounds(&s.window)) == self.other_bounds.get()) =>
            {
                println!("Native move and resize isolated to the first app");
                let window = a.as_ref().unwrap().native().unwrap();
                let button = window
                    .standardWindowButton(objc2_app_kit::NSWindowButton::MiniaturizeButton)
                    .unwrap();
                // Only the temporary process's own standard titlebar control.
                unsafe {
                    button.performClick(None);
                }
            }
            7 if a.as_ref().is_some_and(|s| {
                s.native()
                    .is_some_and(|w| w.isMiniaturized() || !w.isVisible())
            }) && polls >= 6
                && ready(B, "晴雨") =>
            {
                let w = a.as_ref().unwrap().native().unwrap();
                println!(
                    "Native minimize confirmed, Dock minimized={} window visible={}",
                    w.isMiniaturized(),
                    w.isVisible()
                );
                advanced = shell.activate_app(A, false);
            }
            8 if front(A)
                && count == 4
                && polls >= 6
                && a.as_ref().is_some_and(|s| {
                    s.native()
                        .is_some_and(|w| w.isVisible() && !w.isMiniaturized() && w.isKeyWindow())
                        && s.selected.get() == Some(self.original.get())
                }) =>
            {
                println!("Restored the existing window");
                shell.perform(Action::Fullscreen);
            }
            9 if a.as_ref().is_some_and(|s| s.fullscreen()) && polls >= 15 && front(A) => {
                println!("Native fullscreen entry confirmed");
                shell.perform(Action::Fullscreen);
            }
            10 if a.as_ref().is_some_and(|s| !s.fullscreen()) && polls >= 15 && front(A) => {
                println!("Native fullscreen exit confirmed");
                advanced = evaluate(
                    A,
                    "window.live===42 && document.querySelector('textarea').value==='未保存的草稿'",
                );
            }
            11 if ok() && front(A) => {
                println!("Live document and unsaved draft retained");
                shell.perform(Action::CloseWindow);
            }
            12 if a.is_none() && count == 3 && ready(B, "晴雨") && ready(JMM, "安装管理") => {
                advanced = shell.focus_surface(BROWSER)
            }
            13 if front(BROWSER) && ready(BROWSER, "Window fixture") => {
                shell.perform(Action::CloseWindow)
            }
            14 if surface(BROWSER).is_none() && count == 2 && ready(B, "晴雨") => {
                advanced = shell.focus_surface(B)
            }
            15 if front(B) && ready(B, "晴雨") => {
                advanced = evaluate(
                    B,
                    "document.querySelector('main').textContent.includes('26°')",
                )
            }
            16 if ok() && ready(JMM, "安装管理") => {
                println!("Closing app and browser preserved the other live windows");
                SMOKE_PASSED.set(true);
                Action::Quit.later();
                return;
            }
            _ => advanced = false,
        }
        if advanced {
            println!("Window stage {stage} completed");
            self.advance();
        } else {
            self.polls.set(polls + 1);
            if polls > 100 {
                for (key, s) in shell.windows.borrow().iter() {
                    eprintln!(
                        "Window {key} {:?} {:?}, minimized {}, fullscreen {}",
                        tab(key).map(|t| t.title),
                        bounds(&s.window),
                        s.minimized(),
                        s.fullscreen()
                    );
                }
                eprintln!(
                    "Window stage {stage} timed out, active {:?}",
                    shell.active().map(|t| t.title)
                );
                Action::Quit.later();
                return;
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 100);
    }
}
