//! Exercise real CEF top-level windows on the macOS UI loop.
use super::{Action, Command, Driver, SMOKE_PASSED, Shell, click};
use crate::mac::shell::current;
use cef::*;
use fde2e_browser::modules::{BROWSER, DESK, JMM};

const A: &str = "alpha.demo.dweb";
const B: &str = "beta.demo.dweb";

fn bounds(window: &Window) -> [i32; 4] {
    let r = window.bounds();
    [r.x, r.y, r.width, r.height]
}

// Only the isolated Desk renderer receives this temporary preference.
fn emulate_motion(browser: &Browser, reduce: bool) -> bool {
    let json = if reduce {
        r#"{"features":[{"name":"prefers-reduced-motion","value":"reduce"}]}"#
    } else {
        r#"{"features":[]}"#
    };
    let Some(mut params) = parse_json_buffer(Some(json.as_bytes()), JsonParserOptions::RFC)
        .and_then(|v| v.dictionary())
    else {
        return false;
    };
    browser.host().is_some_and(|host| {
        host.execute_dev_tools_method(
            0,
            Some(&CefString::from("Emulation.setEmulatedMedia")),
            Some(&mut params),
        ) != 0
    })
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
        let desktop = front(DESK) && ready(DESK, "Dweb 桌面");
        let launch = |target: &str, task: bool, expected: usize| -> bool {
            if !desktop {
                return false;
            }
            if !self.resolving_link.replace(true) {
                let script = format!(
                    r##"(async()=>{{
                  await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)));
                  const running=document.querySelectorAll("nav a.running").length;
                  if(running!=={expected})throw Error("Unexpected task count "+running);
                  const item=document.querySelector('{container} a[data-app="{target}"]');
                  if(!item || item.hidden || !item.getClientRects().length) throw Error("Missing app {target}");
                  const r=item.querySelector(".tile").getBoundingClientRect();
                  return [Math.floor(r.x+r.width/2),Math.floor(r.y+r.height/2)];
                }})()"##,
                    container = if task { "nav" } else { ".grid" }
                );
                evaluate(DESK, &script);
                return false;
            }
            let Some((_, value)) = self.replies.borrow_mut().pop() else {
                return false;
            };
            self.resolving_link.set(false);
            if let Some([x, y]) = value
                .as_ref()
                .ok()
                .and_then(|s| serde_json::from_str::<[i32; 2]>(s).ok())
                && let Some(browser) = tab(DESK).and_then(|t| t.view.browser())
            {
                click(&browser, x, y);
                return true;
            }
            eprintln!("Desktop click failed at {stage} {value:?}");
            Action::Quit.later();
            false
        };
        let mut advanced = true;
        match stage {
            0 if desktop && count == 1 && polls >= 9 => {
                advanced = evaluate(
                    DESK,
                    r##"(() => {
                    if(!isSecureContext || !window.updateTasks || location.origin!=="https://desk.browser.dweb" ||
                       document.querySelectorAll(".grid a").length!==4 ||
                       document.querySelectorAll("nav a:not([hidden])").length!==2 ||
                       !Array.from(document.images).every(i=>i.complete && i.naturalWidth>0)) return false;
                    const field=document.querySelector("#filter");
                    const find=word=>{
                        field.value=word;
                        field.dispatchEvent(new Event("input"));
                        return [...document.querySelectorAll(".grid a:not([hidden])")].map(a=>a.dataset.app).join(",");
                    };
                    const result=find("笔记")==="alpha.demo.dweb" && find("BETA.DEMO")==="beta.demo.dweb" &&
                        !find("absent") && !document.querySelector("#empty").hidden;
                    find("");return result;
                })()"##,
                );
            }
            1 if ok() => println!("Desktop grid, bundled icons and local search confirmed"),
            2 => advanced = launch(BROWSER, false, 0),
            3 if ready(BROWSER, "Dweb Browser") && front(BROWSER) => {
                shell.navigate(&shell.options.url)
            }
            4 if ready(BROWSER, "Window fixture") => shell.perform(Action::Desk),
            5 => advanced = launch(A, false, 1),
            6 if ready(A, "拾光笔记") && front(A) => {
                self.original
                    .set(a.as_ref().unwrap().selected.get().unwrap());
                advanced = evaluate(
                    A,
                    "(window.live=42,document.querySelector('textarea').value='未保存的草稿',true)",
                );
            }
            7 if ok() => shell.perform(Action::Desk),
            8 => advanced = launch(B, false, 2),
            9 if ready(B, "晴雨") && front(B) => shell.perform(Action::Desk),
            10 => advanced = launch(JMM, false, 3),
            11 if ready(JMM, "安装管理") && count == 5 && front(JMM) => {
                let handles: std::collections::HashSet<_> = shell
                    .windows
                    .borrow()
                    .values()
                    .map(|s| s.native().map(|w| w.windowNumber()))
                    .collect();
                if handles.len() != 5
                    || handles.contains(&None)
                    || !a
                        .as_ref()
                        .is_some_and(|s| s.native().is_some_and(|w| w.isMovable()))
                    || ![A, B, BROWSER, JMM, DESK].iter().all(|k| {
                        tab(k)
                            .is_some_and(|t| t.view.is_attached() != 0 && t.view.is_visible() != 0)
                    })
                {
                    eprintln!("Invalid window handles or missing live content");
                    Action::Quit.later();
                    return;
                }
                println!("Five distinct live native windows confirmed");
                self.other_bounds
                    .set(Some(bounds(&b.as_ref().unwrap().window)));
                advanced = shell.activate_app(A, false);
            }
            12 if front(A) && count == 5 => {
                let window = &a.as_ref().unwrap().window;
                self.strip_rebuilds
                    .set(surface(BROWSER).unwrap().controls.rebuilds.get());
                println!("Initial application bounds {:?}", bounds(window));
                window.set_bounds(Some(&Rect {
                    x: 104,
                    y: 116,
                    width: 696,
                    height: 490,
                }));
            }
            13 if a
                .as_ref()
                .is_some_and(|s| bounds(&s.window) == [104, 116, 696, 490])
                && b.as_ref()
                    .is_some_and(|s| Some(bounds(&s.window)) == self.other_bounds.get()) =>
            {
                if surface(BROWSER).unwrap().controls.rebuilds.get() != self.strip_rebuilds.get() {
                    eprintln!("Moving another window rebuilt the browser controls");
                    Action::Quit.later();
                    return;
                }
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
            14 if a.as_ref().is_some_and(|s| {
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
                shell.perform(Action::Desk);
            }
            15 if desktop && polls >= 5 => advanced = launch(A, true, 4),
            16 if front(A)
                && count == 5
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
            17 if a
                .as_ref()
                .is_some_and(|s| s.fullscreen() && !s.transitioning())
                && polls >= 2
                && front(A) =>
            {
                println!("Native fullscreen entry confirmed");
                shell.perform(Action::Fullscreen);
            }
            18 if a
                .as_ref()
                .is_some_and(|s| !s.fullscreen() && !s.transitioning())
                && polls >= 2
                && front(A) =>
            {
                println!("Native fullscreen exit confirmed");
                advanced = evaluate(
                    A,
                    "window.live===42 && document.querySelector('textarea').value==='未保存的草稿'",
                );
            }
            19 if ok() && front(A) => {
                println!("Live document and unsaved draft retained");
                shell.perform(Action::CloseWindow);
            }
            20 if a.is_none() && count == 4 && ready(B, "晴雨") && ready(JMM, "安装管理") => {
                advanced = shell.focus_surface(BROWSER)
            }
            21 if front(BROWSER) && ready(BROWSER, "Window fixture") => {
                shell.perform(Action::CloseWindow)
            }
            22 if surface(BROWSER).is_none() && count == 3 && ready(B, "晴雨") => {
                advanced = shell.focus_surface(B)
            }
            23 if front(B) && ready(B, "晴雨") => {
                advanced = evaluate(
                    B,
                    "document.querySelector('main').textContent.includes('26°')",
                )
            }
            24 if ok() && ready(JMM, "安装管理") => {
                println!("Closing app and browser preserved the other live windows");
                shell.perform(Action::Desk);
            }
            25 if desktop && polls >= 4 => {
                advanced = evaluate(
                    DESK,
                    r##"(() => {
                const tasks=[...document.querySelectorAll('nav .running')].map(a=>a.dataset.app).sort();
                return tasks.join(',')==="beta.demo.dweb,jmm.browser.dweb" &&
                    document.querySelector('nav [data-app="alpha.demo.dweb"]').hidden &&
                    !document.querySelector('nav [data-app="web.browser.dweb"]').hidden;
            })()"##,
                )
            }
            26 if ok() => {
                println!("Taskbar restored the app and retired both closed windows");
                shell.perform(Action::CloseWindow);
            }
            27 if surface(DESK).is_none() && count == 2 => shell.perform(Action::Desk),
            28 if desktop && count == 3 && polls >= 4 => advanced = launch(BROWSER, true, 2),
            29 if ready(BROWSER, "Dweb Browser") && front(BROWSER) => {
                self.original
                    .set(surface(BROWSER).unwrap().selected.get().unwrap());
                shell.navigate(&shell.options.url);
            }
            30 if ready(BROWSER, "Window fixture") && front(BROWSER) => shell.perform(Action::Desk),
            31 if desktop => advanced = launch(BROWSER, false, 3),
            32 if count == 4
                && front(BROWSER)
                && ready(BROWSER, "Window fixture")
                && surface(BROWSER)
                    .is_some_and(|s| s.selected.get() == Some(self.original.get()))
                && shell.tabs.borrow().entries().len() == 4 =>
            {
                println!("Desk reopened and reused the existing browser tab");
                let browser = surface(BROWSER).unwrap();
                let window = browser.native().unwrap();
                browser.configure_motion(true);
                let reduced =
                    window.animationBehavior() == objc2_app_kit::NSWindowAnimationBehavior::None;
                browser.apply_motion_preference();
                let expected = if objc2_app_kit::NSWorkspace::sharedWorkspace()
                    .accessibilityDisplayShouldReduceMotion()
                {
                    objc2_app_kit::NSWindowAnimationBehavior::None
                } else {
                    objc2_app_kit::NSWindowAnimationBehavior::DocumentWindow
                };
                if !reduced || window.animationBehavior() != expected {
                    eprintln!("Window animation preference mismatch");
                    Action::Quit.later();
                    return;
                }
                println!("Reduced ordering motion verified and live preference restored");
                self.strip_rebuilds.set(browser.controls.rebuilds.get());
                browser.window.set_size(Some(&Size {
                    width: 1132,
                    height: 710,
                }));
            }
            33 if polls >= 2
                && surface(BROWSER).is_some_and(|s| {
                    s.window.size().width == 1132
                        && s.controls.rebuilds.get() == self.strip_rebuilds.get()
                }) =>
            {
                println!("Width change reused the browser controls");
                shell.perform(Action::Minimize);
                advanced = shell.focus_surface(BROWSER);
            }
            34 if polls >= 7
                && front(BROWSER)
                && surface(BROWSER).is_some_and(|s| {
                    !s.minimized() && s.native().is_some_and(|w| w.isVisible() && w.isKeyWindow())
                }) =>
            {
                println!("Immediate restore survived deferred minimize");
                shell.perform(Action::Minimize);
            }
            35 => advanced = shell.focus_surface(BROWSER),
            36 if polls >= 7
                && front(BROWSER)
                && surface(BROWSER).is_some_and(|s| {
                    !s.minimized() && s.native().is_some_and(|w| w.isVisible() && w.isKeyWindow())
                }) =>
            {
                println!("In-flight restore survived deferred minimize");
                shell.perform(Action::Fullscreen);
                shell.perform(Action::Fullscreen);
            }
            37 if polls >= 15
                && front(BROWSER)
                && surface(BROWSER).is_some_and(|s| {
                    !s.fullscreen()
                        && !s.transitioning()
                        && s.fullscreen_completions.get() == 2
                        && s.native().is_some_and(|w| w.isKeyWindow())
                        && s.selected.get() == Some(self.original.get())
                })
                && ready(BROWSER, "Window fixture") =>
            {
                println!("Rapid fullscreen reversal completed twice with the original tab");
                shell.perform(Action::Desk);
            }
            38 if desktop && polls >= 3 => {
                advanced = evaluate(
                    DESK,
                    r##"(async()=>{
                    const show=ids=>window.updateTasks(["web.browser.dweb","jmm.browser.dweb",...ids]);
                    const motion=()=>[...document.querySelectorAll("nav a")].some(a=>a.getAnimations().length>0);
                    const initial=matchMedia("(prefers-reduced-motion: reduce)").matches;
                    show(["alpha.demo.dweb","beta.demo.dweb"]);
                    const started=motion();
                    await new Promise(f=>requestAnimationFrame(f));
                    show([]);
                    show(["beta.demo.dweb"]);
                    await new Promise(f=>setTimeout(f,350));
                    return started!==initial && !motion() && document.querySelectorAll("nav a.running").length===3;
                })()"##,
                );
            }
            39 if ok() => {
                println!("Interrupted taskbar motion settled on the live entries");
                advanced = tab(DESK)
                    .and_then(|t| t.view.browser())
                    .is_some_and(|b| emulate_motion(&b, true));
            }
            40 if desktop => {
                advanced = evaluate(
                    DESK,
                    r##"(() => {
                    const nav=document.querySelector("nav");
                    const tile=nav.querySelector(".tile");
                    const running=[...nav.querySelectorAll(".running")].map(a=>a.dataset.app);
                    window.updateTasks([...running,"alpha.demo.dweb"]);
                    const valid=matchMedia("(prefers-reduced-motion: reduce)").matches &&
                        getComputedStyle(tile).transitionDuration==="0s" &&
                        nav.getAnimations({subtree:true}).length===0;
                    window.updateTasks(running);
                    return valid && nav.getAnimations({subtree:true}).length===0;
                })()"##,
                );
            }
            41 if ok()
                && tab(DESK)
                    .and_then(|t| t.view.browser())
                    .is_some_and(|b| emulate_motion(&b, false)) =>
            {
                println!("Reduced motion suppressed all Desk taskbar animations");
                SMOKE_PASSED.set(true);
                Action::Quit.later();
                return;
            }
            _ => advanced = false,
        }
        let mut delay = 100;
        if advanced {
            if shell.options.benchmark_windows
                && let Some(label) = match stage {
                    1 => Some("desk"),
                    4 => Some("browser"),
                    11 => Some("all"),
                    14 => Some("minimized"),
                    24 => Some("closed"),
                    _ => None,
                }
            {
                // Hold only the next automation action. CEF and the macOS
                // run loop continue to process input and paint normally.
                println!("WINDOW_SAMPLE {label} {count}");
                delay = 5000;
            }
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
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), delay);
    }
}
