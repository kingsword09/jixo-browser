use super::{Action, Driver, SMOKE_PASSED, Shell, click, command_task};
use crate::mac::shell::{Surface, current};
use cef::*;
use jixo_browser::modules::{BROWSER, DESK, JMM};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_app_kit::{
    NSButton, NSEvent, NSEventModifierFlags, NSEventType, NSImageScaling, NSLayoutAttribute,
    NSMenu, NSMenuDidBeginTrackingNotification, NSPanel, NSWindow, NSWindowButton,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObject, NSPoint, NSRunLoop, NSRunLoopCommonModes,
    NSString, NSTimer,
};
use std::cell::RefCell;

fn mouse(window: &NSWindow, kind: NSEventType, point: NSPoint, clicks: isize) -> bool {
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        point,
        NSEventModifierFlags::empty(),
        0.,
        window.windowNumber(),
        None,
        0,
        clicks,
        1.,
    );
    let Some(event) = event else {
        return false;
    };
    crate::mac::DesktopApplication::shared_application().sendEvent(&event);
    true
}

pub(super) fn press(window: &NSWindow, point: NSPoint) -> bool {
    mouse(window, NSEventType::LeftMouseDown, point, 1)
        && mouse(window, NSEventType::LeftMouseUp, point, 1)
}

fn secondary_press(window: &NSWindow, point: NSPoint) -> bool {
    mouse(window, NSEventType::RightMouseDown, point, 1)
        && mouse(window, NSEventType::RightMouseUp, point, 1)
}

#[derive(Default)]
struct MenuChooserIvars {
    title: RefCell<Option<String>>,
    menu: RefCell<Option<Retained<NSMenu>>>,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = MenuChooserIvars]
    struct MenuChooser;

    impl MenuChooser {
        #[unsafe(method(menuDidBeginTracking:))]
        fn menu_did_begin_tracking(&self, notification: &NSNotification) {
            if self.ivars().title.borrow().is_none() {
                return;
            };
            let Some(menu) = notification
                .object()
                .and_then(|object| object.downcast::<NSMenu>().ok())
            else {
                return;
            };
            self.ivars().menu.replace(Some(menu));
            let timer = unsafe {
                NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                    0.02,
                    self,
                    sel!(chooseMenuItem:),
                    None,
                    false,
                )
            };
            unsafe {
                NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            }
        }

        #[unsafe(method(chooseMenuItem:))]
        fn choose_menu_item(&self, _timer: &NSTimer) {
            let Some(expected) = self.ivars().title.take() else {
                self.ivars().menu.take();
                return;
            };
            let Some(menu) = self.ivars().menu.take() else {
                return;
            };
            let index = menu.indexOfItemWithTitle(&NSString::from_str(&expected));
            if index >= 0 {
                menu.performActionForItemAtIndex(index);
                menu.cancelTracking();
            }
        }
    }
}

thread_local! {
    static MENU_CHOOSER: RefCell<Option<Retained<MenuChooser>>> = const { RefCell::new(None) };
}

fn arm_menu_choice(mtm: MainThreadMarker, title: &str) {
    MENU_CHOOSER.with(|slot| {
        let chooser = slot
            .borrow_mut()
            .get_or_insert_with(|| {
                let allocated = mtm
                    .alloc::<MenuChooser>()
                    .set_ivars(MenuChooserIvars::default());
                let observer: Retained<MenuChooser> = unsafe { msg_send![super(allocated), init] };
                let center = NSNotificationCenter::defaultCenter();
                unsafe {
                    center.addObserver_selector_name_object(
                        &observer,
                        sel!(menuDidBeginTracking:),
                        Some(NSMenuDidBeginTrackingNotification),
                        None,
                    );
                }
                observer
            })
            .clone();
        chooser.ivars().title.replace(Some(title.to_owned()));
    });
}

fn grip(panel: &NSPanel) -> NSPoint {
    NSPoint::new(
        panel.frame().size.width / 2.,
        panel.frame().size.height - 12.,
    )
}

fn double_click(panel: &NSPanel) -> bool {
    let point = grip(panel);
    mouse(panel, NSEventType::LeftMouseDown, point, 2)
        && mouse(panel, NSEventType::LeftMouseUp, point, 2)
}

const A: &str = "alpha.demo.dweb";
const B: &str = "beta.demo.dweb";

fn bounds(surface: &Surface) -> [i32; 4] {
    let r = surface.bounds();
    [r.x, r.y, r.width, r.height]
}

fn native_titlebar_controls_valid(window: &NSWindow, desk: bool) -> bool {
    let controls = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ]
    .map(|kind| {
        let button = window.standardWindowButton(kind)?;
        (button.isEnabled() && !button.isHiddenOrHasHiddenAncestor())
            .then(|| button.convertRect_toView(button.bounds(), None))
    });
    let [Some(close), Some(minimize), Some(zoom)] = controls else {
        return false;
    };
    let step = minimize.mid().x - close.mid().x;
    if ![close, minimize, zoom].iter().all(|rect| {
        !rect.is_empty()
            && (rect.size.width - rect.size.height).abs() <= 1.
            && (rect.size.width - close.size.width).abs() <= 1.
            && (rect.mid().y - close.mid().y).abs() <= 1.
    }) || close.max().x >= minimize.min().x
        || minimize.max().x >= zoom.min().x
        || (zoom.mid().x - minimize.mid().x - step).abs() > 2.
    {
        eprintln!("Unexpected native titlebar geometry {controls:?}");
        return false;
    }
    if desk {
        return true;
    }
    let Some(accessory) = window.titlebarAccessoryViewControllers().firstObject() else {
        return false;
    };
    let holder = accessory.view();
    let Some(settings) = holder
        .subviews()
        .firstObject()
        .and_then(|view| view.downcast::<NSButton>().ok())
    else {
        return false;
    };
    let frame = holder.convertRect_toView(holder.bounds(), None);
    accessory.layoutAttribute() == NSLayoutAttribute::Trailing
        && frame.min().x > zoom.max().x
        && !settings.isHiddenOrHasHiddenAncestor()
        && settings.isEnabled()
        && settings.imageScaling() == NSImageScaling::ScaleProportionallyUpOrDown
        && settings.image().is_some_and(|image| {
            let size = image.size();
            image.isValid() && !image.isTemplate() && size.width > 0. && size.height > 0.
        })
        && settings.action() == Some(sel!(jixoSettings:))
        && settings.tag() == window.windowNumber()
}

fn click_window_button(surface: &Surface, kind: NSWindowButton) {
    let Some(button) = surface
        .native()
        .filter(|window| native_titlebar_controls_valid(window, surface.key == DESK))
        .and_then(|window| window.standardWindowButton(kind))
    else {
        eprintln!(
            "Invalid titlebar on {} before clicking {kind:?}",
            surface.key
        );
        Action::Quit.later();
        return;
    };
    unsafe {
        button.performClick(None);
    }
}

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
                    && t.surface.component_mounted.get()
                    && Surface::browser_is_visible(&t.browser)
                    && t.browser.is_loading() == 0
            })
        };
        let front = |key: &str| shell.active().is_some_and(|t| t.surface.key == key);
        let bar = shell.taskbar.panel.borrow().clone();
        let bar_visible = bar
            .as_ref()
            .is_some_and(|bar| bar.window.isVisible() && !bar.window.isKeyWindow());
        let click_bar = |key: &str| {
            bar.as_ref().is_some_and(|bar| {
                if key == DESK {
                    bar.desk_point()
                } else {
                    bar.row_point(key)
                }
                .is_some_and(|point| press(&bar.window, point))
            })
        };
        let visible = |key: &str| {
            surface(key).is_some_and(|s| {
                s.native()
                    .is_some_and(|w| w.isVisible() && !w.isMiniaturized())
            })
        };
        let key_window =
            |key: &str| surface(key).is_some_and(|s| s.native().is_some_and(|w| w.isKeyWindow()));
        let a = surface(A);
        let b = surface(B);
        let count = shell.windows.borrow().len();
        let evaluate = |key: &str, script: &str| {
            let Some(tab) = tab(key) else { return false };
            let browser = tab.browser.clone();
            tab.scripts.evaluate(&browser, script, 5000, |result| {
                if let Some(shell) = current() {
                    shell.test.replies.borrow_mut().push(("window", result));
                }
            });
            true
        };
        let ok = || matches!(self.replies.take().pop(),Some((_,Ok(result))) if result=="true");
        let desktop = front(DESK) && ready(DESK, "Jixo 桌面");
        let launch = |target: &str| -> bool {
            if !desktop {
                return false;
            }
            if !self.resolving_link.replace(true) {
                let script = format!(
                    r##"(async()=>{{
                  await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)));
                  const item=document.querySelector('.grid a[data-app="{target}"]');
                  if(!item || item.hidden || !item.getClientRects().length) throw Error("Missing app {target}");
                  const r=item.querySelector(".tile").getBoundingClientRect();
                  return [Math.floor(r.x+r.width/2),Math.floor(r.y+r.height/2)];
                }})()"##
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
                && let Some(browser) = tab(DESK).map(|t| t.browser)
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
            0 if desktop && count == 1 && bar.is_none() && polls >= 9 => {
                advanced = evaluate(
                    DESK,
                    r##"(() => {
                    if(!isSecureContext || "updateTasks" in window || location.origin!=="https://desk.browser.dweb" ||
                       document.querySelectorAll(".grid a").length!==4 ||
                       document.querySelector("nav,footer") || document.querySelectorAll("a[data-app]").length!==4 ||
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
            2 => advanced = launch(BROWSER),
            3 if ready(BROWSER, "Jixo Browser") && front(BROWSER) => {
                shell.navigate(&shell.options.url)
            }
            4 if ready(BROWSER, "Window fixture") => shell.perform(Action::Desk),
            5 => advanced = launch(A),
            6 if ready(A, "拾光笔记") && front(A) => {
                self.original
                    .set(a.as_ref().unwrap().selected.get().unwrap());
                advanced = evaluate(
                    A,
                    "(window.live=42,document.querySelector('textarea').value='未保存的草稿',true)",
                );
            }
            7 if ok() => shell.perform(Action::Desk),
            8 => advanced = launch(B),
            9 if ready(B, "晴雨") && front(B) => shell.perform(Action::Desk),
            10 => advanced = launch(JMM),
            11 if ready(JMM, "安装管理") && count == 5 && front(JMM) => {
                let titlebars_ok = [A, B, BROWSER, JMM, DESK].iter().all(|key| {
                    surface(key).is_some_and(|surface| {
                        surface.native().is_some_and(|window| {
                            window.titlebarAppearsTransparent()
                                && window
                                    .styleMask()
                                    .contains(NSWindowStyleMask::FullSizeContentView)
                                && native_titlebar_controls_valid(&window, key == &DESK)
                        })
                    })
                });
                let handles: std::collections::HashSet<_> = shell
                    .windows
                    .borrow()
                    .values()
                    .map(|s| s.native().map(|w| w.windowNumber()))
                    .collect();
                if !titlebars_ok {
                    eprintln!("Native titlebar controls or application icons are invalid");
                    Action::Quit.later();
                    return;
                }
                if handles.len() != 5
                    || handles.contains(&None)
                    || !a
                        .as_ref()
                        .is_some_and(|s| s.native().is_some_and(|w| w.isMovable()))
                    || ![A, B, BROWSER, JMM, DESK].iter().all(|k| {
                        tab(k).is_some_and(|t| {
                            Surface::browser_is_attached(&t.browser)
                                && Surface::browser_is_visible(&t.browser)
                        })
                    })
                {
                    eprintln!("Invalid window handles or missing live content");
                    Action::Quit.later();
                    return;
                }
                if !bar_visible
                    || !bar.as_ref().is_some_and(|bar| {
                        bar.window.isFloatingPanel()
                            && bar.window.hidesOnDeactivate()
                            && [BROWSER, JMM, A, B].iter().all(|key| bar.has_key(key))
                    })
                {
                    eprintln!("Native taskbar missing, key, or incomplete");
                    Action::Quit.later();
                    return;
                }
                println!(
                    "Floating taskbar linked four independent applications without taking focus"
                );
                println!(
                    "Native titlebar geometry, spacing, order, and trailing settings accessories confirmed"
                );
                println!(
                    "Full-color built-in and packaged settings images confirmed on transparent titlebars"
                );
                println!("Five distinct live native windows confirmed");
                self.other_bounds.set(Some(bounds(b.as_ref().unwrap())));
                advanced = shell.activate_app(A, false);
            }
            12 if front(A) && count == 5 => {
                let target_surface = a.as_ref().unwrap();
                self.strip_rebuilds
                    .set(surface(BROWSER).unwrap().controls.rebuilds.get());
                println!("Initial application bounds {:?}", bounds(target_surface));
                target_surface.set_bounds(Rect {
                    x: 104,
                    y: 116,
                    width: 696,
                    height: 490,
                });
            }
            13 if a
                .as_ref()
                .is_some_and(|s| bounds(s) == [104, 116, 696, 490])
                && b.as_ref()
                    .is_some_and(|s| Some(bounds(s)) == self.other_bounds.get()) =>
            {
                if surface(BROWSER).unwrap().controls.rebuilds.get() != self.strip_rebuilds.get() {
                    eprintln!("Moving another window rebuilt the browser controls");
                    Action::Quit.later();
                    return;
                }
                println!("Native move and resize isolated to the first app");
                click_window_button(a.as_ref().unwrap(), NSWindowButton::MiniaturizeButton);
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
            15 if desktop && bar_visible && polls >= 5 => advanced = click_bar(A),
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
                click_window_button(a.as_ref().unwrap(), NSWindowButton::ZoomButton);
            }
            17 if a
                .as_ref()
                .is_some_and(|s| s.fullscreen() && !s.transitioning())
                && polls >= 2
                && front(A)
                && !bar_visible =>
            {
                println!("Native fullscreen entry confirmed via green titlebar button");
                shell.perform(Action::Fullscreen);
            }
            18 if a
                .as_ref()
                .is_some_and(|s| !s.fullscreen() && !s.transitioning())
                && polls >= 2
                && front(A)
                && bar_visible =>
            {
                println!("Native fullscreen exit confirmed");
                advanced = evaluate(
                    A,
                    "window.live===42 && document.querySelector('textarea').value==='未保存的草稿'",
                );
            }
            19 if ok() && front(A) => {
                println!("Live document and unsaved draft retained");
                click_window_button(a.as_ref().unwrap(), NSWindowButton::CloseButton);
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
            25 if desktop
                && polls >= 4
                && bar_visible
                && bar.as_ref().is_some_and(|bar| {
                    bar.has_key(B) && bar.has_key(JMM) && !bar.has_key(A) && !bar.has_key(BROWSER)
                }) =>
            {
                advanced = evaluate(
                    DESK,
                    r#"document.querySelectorAll(".grid a").length===4 &&
                       !document.querySelector("nav,footer") && !("updateTasks" in window)"#,
                )
            }
            26 if ok() => {
                println!("Taskbar restored the app and retired both closed windows");
                shell.perform(Action::CloseWindow);
            }
            27 if surface(DESK).is_none() && count == 2 && bar.is_none() => {
                shell.perform(Action::Desk)
            }
            28 if desktop && count == 3 && polls >= 4 => advanced = launch(BROWSER),
            29 if ready(BROWSER, "Jixo Browser") && front(BROWSER) => {
                self.original
                    .set(surface(BROWSER).unwrap().selected.get().unwrap());
                shell.navigate(&shell.options.url);
            }
            30 if ready(BROWSER, "Window fixture") && front(BROWSER) => shell.perform(Action::Desk),
            31 if desktop => advanced = launch(BROWSER),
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
                browser.set_size(1132, 710);
            }
            33 if polls >= 2
                && surface(BROWSER).is_some_and(|s| {
                    s.size().width == 1132 && s.controls.rebuilds.get() == self.strip_rebuilds.get()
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
                advanced = tab(DESK)
                    .map(|t| t.browser)
                    .is_some_and(|b| emulate_motion(&b, true));
            }
            39 if desktop => {
                advanced = evaluate(
                    DESK,
                    r#"matchMedia("(prefers-reduced-motion: reduce)").matches &&
                        getComputedStyle(document.querySelector(".grid .tile")).transitionDuration==="0s" &&
                        !document.querySelector("footer,nav") && !("updateTasks" in window)"#,
                );
            }
            40 if ok() => {
                advanced = tab(DESK)
                    .map(|t| t.browser)
                    .is_some_and(|b| emulate_motion(&b, false));
            }
            41 if desktop && bar_visible => {
                println!("Reduced motion suppressed Desk icon animations");
                advanced = click_bar(B);
            }
            42 if front(B) && key_window(B) && bar_visible && count == 4 => {
                advanced = evaluate(B, "(window.taskbarDraft='窗口切换草稿',true)");
            }
            43 if ok() => {
                shell.perform(Action::Minimize);
            }
            44 if !visible(B) && polls >= 5 && bar_visible => {
                advanced = click_bar(BROWSER);
            }
            45 if front(BROWSER) && key_window(BROWSER) && bar_visible && visible(JMM) => {
                advanced = click_bar(DESK);
            }
            46 if desktop
                && key_window(DESK)
                && !visible(BROWSER)
                && !visible(JMM)
                && !visible(B)
                && count == 4
                && bar_visible
                && polls >= 3 =>
            {
                println!("Show desktop kept four live windows and an earlier minimization");
                advanced = click_bar(DESK);
            }
            47 if front(BROWSER)
                && key_window(BROWSER)
                && visible(JMM)
                && !visible(B)
                && polls >= 3
                && count == 4
                && shell.tabs.borrow().entries().len() == 4
                && surface(BROWSER)
                    .is_some_and(|s| s.selected.get() == Some(self.original.get())) =>
            {
                println!("Workspace restored the front browser and excluded the minimized app");
                advanced = click_bar(B);
            }
            48 if front(B) && key_window(B) && visible(B) && bar_visible => {
                advanced = evaluate(B, "window.taskbarDraft==='窗口切换草稿'");
            }
            49 if ok() => {
                println!("Native taskbar restored the earlier minimized document");
                advanced = click_bar(DESK);
            }
            50 if desktop && !visible(B) && !visible(JMM) && !visible(BROWSER) && polls >= 3 => {
                advanced = MainThreadMarker::new().is_some_and(|mtm| {
                    bar.as_ref().is_some_and(|bar| {
                        let Some(point) = bar.row_point(JMM) else {
                            return false;
                        };
                        arm_menu_choice(mtm, "关闭安装管理");
                        secondary_press(&bar.window, point)
                    })
                });
            }
            51 if count == 3
                && surface(JMM).is_none()
                && bar.as_ref().is_some_and(|b| !b.has_key(JMM)) =>
            {
                advanced = click_bar(DESK);
            }
            52 if count == 3
                && visible(B)
                && visible(BROWSER)
                && front(B)
                && key_window(B)
                && surface(JMM).is_none()
                && polls >= 3 =>
            {
                println!("Taskbar close retired the hidden window from restoration");
                let window = &bar.as_ref().unwrap().window;
                let area = window.screen().unwrap().visibleFrame();
                let start = grip(window);
                let end = window.convertPointFromScreen(NSPoint::new(
                    area.origin.x + area.size.width * 0.3,
                    area.origin.y + area.size.height * 0.6,
                ));
                advanced = mouse(window, NSEventType::LeftMouseDown, start, 1)
                    && mouse(window, NSEventType::LeftMouseDragged, end, 1)
                    && (window.frame().origin.x
                        - (area.origin.x + area.size.width * 0.3 - start.x))
                        .abs()
                        < 2.
                    && mouse(window, NSEventType::LeftMouseUp, start, 1);
            }
            53 if polls >= 4
                && bar_visible
                && bar.as_ref().is_some_and(|b| {
                    let Some(screen) = b.window.screen() else {
                        return false;
                    };
                    let area = screen.visibleFrame();
                    let actual = b.window.frame();
                    let mut left = actual;
                    left.origin.x = area.origin.x + 12.;
                    let expected = b.window.constrainFrameRect_toScreen(left, Some(&screen));
                    actual.origin.x < area.origin.x + area.size.width * 0.3
                        && (actual.origin.x - expected.origin.x).abs() < 1.
                }) =>
            {
                println!(
                    "Native grip dragged and snapped to the left work area at x={}",
                    bar.as_ref().unwrap().window.frame().origin.x
                );
                advanced = double_click(&bar.as_ref().unwrap().window);
            }
            54 if polls >= 4
                && bar_visible
                && bar
                    .as_ref()
                    .is_some_and(|b| b.window.frame().size.height <= 76.) =>
            {
                advanced = double_click(&bar.as_ref().unwrap().window);
            }
            55 if polls >= 4
                && bar_visible
                && key_window(B)
                && bar
                    .as_ref()
                    .is_some_and(|b| b.window.frame().size.height >= 176.) =>
            {
                println!("Taskbar folded and expanded without taking keyboard focus");
                advanced = click_bar(DESK);
            }
            56 if desktop && !visible(B) && !visible(BROWSER) && polls >= 3 => {
                shell.perform(Action::CloseWindow);
            }
            57 if count == 2
                && surface(DESK).is_none()
                && bar.is_none()
                && visible(B)
                && visible(BROWSER)
                && key_window(B)
                && front(B) =>
            {
                advanced = evaluate(B, "window.taskbarDraft==='窗口切换草稿'");
            }
            58 if ok() => {
                println!("Closing Desk restored the remaining workspace and its draft");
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
                println!("WINDOW_SAMPLE {label} {count}");
                delay = 5000;
            }
            println!("Window stage {stage} completed");
            self.advance();
        } else {
            self.polls.set(polls + 1);
            if polls > 100 {
                if let Some(bar) = bar {
                    let area = bar.window.screen().map(|screen| screen.visibleFrame());
                    eprintln!(
                        "Panel bounds {:?}, visible area {:?}",
                        bar.window.frame(),
                        area
                    );
                }
                eprintln!(
                    "Taskbar visible {bar_visible}, active key window {:?}",
                    [DESK, BROWSER, JMM, B, A]
                        .iter()
                        .find(|key| key_window(key))
                );
                for (key, s) in shell.windows.borrow().iter() {
                    eprintln!(
                        "Window {key} {:?} {:?}, minimized {}, fullscreen {}",
                        tab(key).map(|t| t.title),
                        bounds(s),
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
        post_delayed_task(ThreadId::UI, Some(&mut command_task(Action::Test)), delay);
    }
}
