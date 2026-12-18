//! Native window ownership stays on the CEF UI thread. Never hold a RefCell
//! borrow while AppKit or CEF may synchronously dispatch another callback.
use super::{Action, Controls, Session, Shell, current};
use cef::*;
use fde2e_browser::{LaunchOptions, modules, motion::Motion};
use objc2::{Message, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSImage, NSLayoutAttribute, NSTitlebarAccessoryViewController,
    NSView, NSWindow, NSWindowAnimationBehavior as Behavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

pub(super) struct Surface {
    pub key: String,
    pub window: Window,
    pub content: Panel,
    pub controls: Controls,
    pub selected: Cell<Option<i32>>,
    pub mounted: RefCell<Weak<Session>>,
    pub closing: Cell<Option<i32>>,
    pub previous: Cell<Option<i32>>,
    motion: RefCell<Motion>,
    pub fullscreen_completions: Cell<u32>,
    transition_started: Cell<Option<std::time::Instant>>,
    reverse_focus: Cell<Option<u64>>,
    pub(super) title: RefCell<String>,
    hidden: Cell<bool>,
    titlebar: RefCell<Option<Retained<NSTitlebarAccessoryViewController>>>,
}

impl Surface {
    pub fn new(key: &str, window: &Window) -> Option<Rc<Self>> {
        let layout = window.set_to_box_layout(Some(&BoxLayoutSettings {
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        let content = panel_create(None)?;
        content.set_to_fill_layout()?;
        window.add_child_view(Some(&mut View::from(&content)));
        layout.set_flex_for_view(Some(&mut View::from(&content)), 1);
        let controls = Controls::install(window)?;
        if key != modules::BROWSER {
            controls.hide();
        }
        let surface = Rc::new(Self {
            key: key.into(),
            window: window.clone(),
            content,
            controls,
            selected: Cell::default(),
            mounted: RefCell::default(),
            closing: Cell::default(),
            previous: Cell::default(),
            motion: RefCell::default(),
            fullscreen_completions: Cell::default(),
            transition_started: Cell::default(),
            reverse_focus: Cell::default(),
            title: RefCell::default(),
            hidden: Cell::default(),
            titlebar: RefCell::default(),
        });
        surface.install_titlebar();
        surface.apply_motion_preference();
        if let Some(window) = surface.native()
            && let Some(button) =
                window.standardWindowButton(objc2_app_kit::NSWindowButton::MiniaturizeButton)
        {
            let app = crate::mac::DesktopApplication::shared_application();
            // DesktopApplication owns this selector for its entire lifetime.
            unsafe {
                button.setTarget(Some(&app));
                button.setAction(Some(objc2::sel!(fde2eMinimize:)));
            }
        }
        Some(surface)
    }

    fn install_titlebar(&self) {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let Some(window) = self.native() else {
            return;
        };
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::FullSizeContentView);
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(objc2_app_kit::NSWindowTitleVisibility::Hidden);
        if self.key == modules::DESK {
            return;
        }
        let label = match self.key.as_str() {
            modules::BROWSER => "浏览器",
            modules::JMM => "安装管理",
            modules::DESK => "桌面",
            _ => self.key.as_str(),
        };
        let symbol = match self.key.as_str() {
            modules::BROWSER => "globe",
            modules::JMM => "shippingbox.fill",
            modules::DESK => "rectangle.grid.2x2.fill",
            _ => "app.fill",
        };
        let text = NSString::from_str(label);
        let target = crate::mac::DesktopApplication::shared_application();
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol),
            Some(&text),
        );
        let button = unsafe {
            if let Some(image) = image {
                NSButton::buttonWithImage_target_action(
                    &image,
                    Some(&target),
                    Some(objc2::sel!(fde2eSettings:)),
                    mtm,
                )
            } else {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(&label.chars().next().unwrap_or('A').to_string()),
                    Some(&target),
                    Some(objc2::sel!(fde2eSettings:)),
                    mtm,
                )
            }
        };
        button.setBordered(false);
        button.setToolTip(Some(&NSString::from_str("打开应用设置")));
        button.setAccessibilityLabel(Some(&NSString::from_str(&format!("{}设置", label))));
        button.setTag(window.windowNumber());
        button.setFrame(NSRect::new(NSPoint::new(0., 0.), NSSize::new(30., 30.)));
        let accessory = NSTitlebarAccessoryViewController::new(mtm);
        accessory.setView(&button);
        accessory.setLayoutAttribute(NSLayoutAttribute::Left);
        window.addTitlebarAccessoryViewController(&accessory);
        self.titlebar.replace(Some(accessory));
    }

    pub fn native(&self) -> Option<Retained<NSWindow>> {
        objc2::MainThreadMarker::new()?;
        if self.window.is_closed() != 0 {
            return None;
        }
        // The macOS CEF window handle is a borrowed AppKit object. Resolve
        // the owning NSWindow on the UI thread before dispatching any events.
        let object = unsafe { self.window.window_handle().cast::<AnyObject>().as_ref() }?;
        if let Some(view) = object.downcast_ref::<NSView>() {
            return view.window();
        }
        object
            .downcast_ref::<NSWindow>()
            .map(|window| window.retain())
    }

    pub fn set_title(&self, title: String) {
        if *self.title.borrow() != title {
            self.window
                .set_title(Some(&CefString::from(title.as_str())));
            self.title.replace(title);
        }
    }

    pub fn configure_motion(&self, reduce: bool) {
        if let Some(window) = self.native() {
            let behavior = if reduce {
                Behavior::None
            } else if self.key == modules::JMM {
                Behavior::UtilityWindow
            } else {
                Behavior::DocumentWindow
            };
            if window.animationBehavior() != behavior {
                window.setAnimationBehavior(behavior);
            }
        }
    }

    pub fn apply_motion_preference(&self) {
        self.configure_motion(
            NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        );
    }

    pub fn minimized(&self) -> bool {
        self.native().map_or_else(
            || self.window.is_minimized() != 0,
            |w| w.isMiniaturized() || (self.hidden.get() && !w.isVisible()),
        )
    }

    pub fn fullscreen(&self) -> bool {
        self.native().map_or_else(
            || self.window.is_fullscreen() != 0,
            |w| w.styleMask().contains(NSWindowStyleMask::FullScreen),
        )
    }

    pub fn minimize(self: &Rc<Self>) {
        if self.fullscreen() || self.minimized() {
            return;
        }
        let Some(ticket) = self.motion.borrow_mut().begin_minimize() else {
            return;
        };
        // Coalesce a restore issued during the same dispatch turn before
        // AppKit moves focus to a different Stage Manager group.
        post_task(
            ThreadId::UI,
            Some(&mut Minimize::new(Rc::downgrade(self), ticket, false)),
        );
    }

    fn start_minimize(self: &Rc<Self>, ticket: u64) {
        if !self.motion.borrow().pending_minimize(ticket) {
            return;
        }
        self.apply_motion_preference();
        if let Some(window) = self.native() {
            window.miniaturize(None);
        } else {
            self.window.minimize();
        }
        post_delayed_task(
            ThreadId::UI,
            Some(&mut Minimize::new(Rc::downgrade(self), ticket, true)),
            300,
        );
    }

    fn finish_minimize(&self, ticket: u64) {
        // Stage Manager can keep this window visible without marking it
        // miniaturized. Only put it away if a sibling remains accessible.
        let pending = self.motion.borrow_mut().finish_minimize(ticket);
        if pending
            && let Some(window) = self.native()
            && !window.isMiniaturized()
            && window.isVisible()
            && !self.fullscreen()
            && current().is_some_and(|shell| {
                let windows: Vec<_> = shell.windows.borrow().values().cloned().collect();
                windows.iter().any(|s| {
                    s.key != self.key
                        && s.native()
                            .is_some_and(|w| w.isVisible() && !w.isMiniaturized())
                })
            })
        {
            self.hidden.set(true);
            self.apply_motion_preference();
            window.orderOut(None);
        }
    }

    pub fn transitioning(&self) -> bool {
        self.motion.borrow().transitioning()
    }

    pub fn toggle_fullscreen(&self) {
        let current = self.fullscreen();
        if self.transitioning() {
            self.reverse_focus.set(Some(super::FOCUS_INTENT.get()));
        }
        let next = self.motion.borrow_mut().toggle(current);
        if let Some(target) = next {
            self.set_fullscreen(target);
        }
    }

    fn set_fullscreen(&self, target: bool) {
        self.apply_motion_preference();
        if let Some(window) = self.native() {
            window.toggleFullScreen(None);
        } else {
            self.window.set_fullscreen(i32::from(target));
        }
    }

    fn fullscreen_ended(self: &Rc<Self>) {
        let current = self.fullscreen();
        let next = self.motion.borrow_mut().native_end(current);
        self.fullscreen_completions
            .set(self.fullscreen_completions.get() + 1);
        if let Some(target) = next {
            self.set_fullscreen(target);
        } else if let Some(intent) = self.reverse_focus.take() {
            post_task(
                ThreadId::UI,
                Some(&mut ReconcileFocus::new(Rc::downgrade(self), intent)),
            );
        }
    }

    pub fn hide_for_desk(&self) {
        if let Some(window) = self.native() {
            self.apply_motion_preference();
            self.motion.borrow_mut().restore();
            self.hidden.set(true);
            window.orderOut(None);
        }
    }

    pub fn show_from_desk(&self) -> bool {
        if let Some(window) = self.native()
            && self.hidden.replace(false)
            && !window.isMiniaturized()
        {
            self.apply_motion_preference();
            window.orderFront(None);
            return true;
        }
        false
    }

    pub fn front(&self) {
        if self.window.is_closed() != 0 {
            return;
        }
        let interrupted = self.motion.borrow_mut().restore();
        let hidden = self.hidden.replace(false);
        if interrupted || self.minimized() || hidden || self.window.is_visible() == 0 {
            self.apply_motion_preference();
            if let Some(window) = self.native() {
                if window.isMiniaturized() {
                    window.deminiaturize(None);
                } else if interrupted || hidden {
                    window.makeKeyAndOrderFront(None);
                } else {
                    self.window.show();
                }
            } else if self.window.is_minimized() != 0 {
                self.window.restore();
            } else {
                self.window.show();
            }
        }
        if self.window.is_active() == 0 {
            self.window.bring_to_top();
            self.window.activate();
        }
    }

    pub fn finish_edit(&self) {
        if self.key == modules::BROWSER {
            self.controls.set_editing(false);
        } else {
            self.controls.hide();
        }
    }
}

// Delayed work belongs to the original window, even if a tab is closed
// or a new window later opens under the same module identifier.
wrap_task! {
    struct Minimize { surface: Weak<Surface>, ticket: u64, finish: bool }
    impl Task {
        fn execute(&self) {
            if let Some(surface) = self.surface.upgrade() {
                if self.finish {
                    surface.finish_minimize(self.ticket);
                } else {
                    surface.start_minimize(self.ticket);
                }
            }
        }
    }
}

wrap_task! {
    struct FinishFullscreen { surface: Weak<Surface> }
    impl Task {
        fn execute(&self) {
            if let Some(surface) = self.surface.upgrade() {
                surface.fullscreen_ended();
                Action::SyncBar.later();
            }
        }
    }
}

wrap_task! {
    struct ReconcileFocus { surface: Weak<Surface>, intent: u64 }
    impl Task {
        fn execute(&self) {
            if self.intent == super::FOCUS_INTENT.get()
                && let Some(surface) = self.surface.upgrade()
                && !surface.transitioning() && !surface.minimized()
                && let Some(window) = surface.native()
                && window.isVisible() && window.isOnActiveSpace()
                && crate::mac::DesktopApplication::shared_application().isActive() {
                if !window.isKeyWindow() {
                    window.makeKeyAndOrderFront(None);
                }
                if window.isKeyWindow() && let Some(shell) = current()
                    && let Some(id) = surface.selected.get() {
                    shell.tabs.borrow_mut().select(id);
                }
            }
        }
    }
}

impl Shell {
    pub(super) fn surface_for(&self, key: &str) -> Option<Rc<Surface>> {
        self.windows.borrow().get(key).cloned()
    }

    pub(super) fn surface(&self) -> Rc<Surface> {
        self.active()
            .map(|t| t.surface)
            .expect("a selected window for an active command")
    }

    pub(super) fn ensure_surface(&self, key: &str) -> Option<Rc<Surface>> {
        if let Some(existing) = self.surface_for(key) {
            return Some(existing);
        }
        let window = window_create_top_level(Some(&mut DesktopWindow::new(key.to_owned(), None)))?;
        let surface = Surface::new(key, &window)?;
        surface.previous.set(self.tabs.borrow().active());
        let cascade = (self.windows.borrow().len() % 6) as i32;
        if let Some(tab) = self.active() {
            let b = tab.surface.window.bounds();
            let shift = if cascade == 0 { 24 } else { 32 };
            let size = window.size();
            let area = window.display().map(|d| d.work_area());
            let mut pos = Point {
                x: b.x + shift,
                y: b.y + shift,
            };
            if let Some(area) = area {
                pos.x = pos.x.min(area.x + area.width - size.width).max(area.x);
                pos.y = pos.y.min(area.y + area.height - size.height).max(area.y);
            }
            window.set_position(Some(&pos));
        }
        self.windows
            .borrow_mut()
            .insert(key.into(), Rc::clone(&surface));
        Some(surface)
    }

    pub(super) fn focus_surface(&self, key: &str) -> bool {
        let Some(surface) = self.surface_for(key) else {
            return false;
        };
        let Some(id) = surface.selected.get() else {
            return false;
        };
        if !self.tabs.borrow_mut().select(id) {
            return false;
        }
        self.activate();
        true
    }

    pub(super) fn close_all(&self) {
        self.quitting();
        let windows: Vec<_> = self
            .windows
            .borrow()
            .values()
            .map(|s| s.window.clone())
            .collect();
        for window in windows {
            if window.is_closed() == 0 {
                window.close();
            }
        }
    }

    fn window_gone(&self, key: &str) {
        let surface = self.windows.borrow_mut().remove(key);
        let Some(surface) = surface else {
            return;
        };
        let ids: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &surface))
            .map(|(id, _)| *id)
            .collect();
        let active = self
            .tabs
            .borrow()
            .active()
            .is_some_and(|id| ids.contains(&id));
        for id in ids {
            let removed = self.tabs.borrow_mut().remove(id);
            if let Some(tab) = removed {
                tab.scripts.close();
            }
        }
        if active {
            let target = surface
                .previous
                .get()
                .filter(|id| self.tabs.borrow().get(*id).is_some())
                .or_else(|| self.active().and_then(|t| t.surface.selected.get()));
            if let Some(id) = target {
                self.tabs.borrow_mut().select(id);
            }
        }
        self.workspace_gone(key);
        Action::SyncBar.later();
    }

    fn can_close_in(&self, key: &str) -> i32 {
        let Some(surface) = self.surface_for(key) else {
            return 1;
        };
        surface.apply_motion_preference();
        let views: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &surface))
            .map(|(_, t)| t.view.clone())
            .collect();
        for view in views {
            if let Some(browser) = view.browser()
                && let Some(host) = browser.host()
                && host.is_ready_to_be_closed() == 0
            {
                surface.closing.set(Some(browser.identifier()));
                if host.try_close_browser() == 0 {
                    return 0;
                }
            }
        }
        1
    }
}

wrap_window_delegate! {
    pub(super) struct DesktopWindow { key:String, options:Option<Rc<LaunchOptions>> }
    impl ViewDelegate {
        fn preferred_size(&self,_view:Option<&mut View>)->Size {
            match self.key.as_str(){
                modules::DESK=>Size{width:1152,height:760},
                modules::BROWSER=>Size{width:1100,height:740},
                modules::JMM=>Size{width:790,height:610},
                _=>Size{width:860,height:620},
            }
        }
        fn minimum_size(&self,_view:Option<&mut View>)->Size { Size{width:430,height:300} }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self,window:Option<&mut Window>){
            if let Some(options)=&self.options
                && window.and_then(|w|Shell::setup(w,Rc::clone(options))).is_none(){
                super::FAILED.set(true);
                quit_message_loop();
            }
        }
        fn on_window_activation_changed(&self,_window:Option<&mut Window>,active:i32) {
            if active!=0 && let Some(shell)=current() && let Some(surface)=shell.surface_for(&self.key)
                && let Some(id)=surface.selected.get() && shell.tabs.borrow_mut().select(id) {
                surface.motion.borrow_mut().restore();
                Action::SyncBar.later();
            }
        }
        fn on_window_fullscreen_transition(&self,_window:Option<&mut Window>,is_completed:i32) {
            if let Some(shell)=current() && let Some(surface)=shell.surface_for(&self.key) {
                let fullscreen = surface.fullscreen();
                if shell.options.windows_test {
                    if is_completed == 0 {
                        surface.transition_started.set(Some(std::time::Instant::now()));
                    } else if let Some(started) = surface.transition_started.take() {
                        // Convert Mach ticks to nanoseconds (1:1 on Intel, 125/3 on Apple Silicon)
                        // so `end_ns` matches SCStreamFrameInfoDisplayTime on both architectures.
                        #[repr(C)]
                        struct MachTimebaseInfo { numer: u32, denom: u32 }
                        unsafe extern "C" {
                            fn mach_absolute_time() -> u64;
                            fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
                        }
                        let mut info = MachTimebaseInfo { numer: 1, denom: 1 };
                        unsafe { mach_timebase_info(&mut info); }
                        let ticks = unsafe { mach_absolute_time() };
                        let end = (u128::from(ticks) * u128::from(info.numer) / u128::from(info.denom.max(1))) as u64;
                        println!("Native transition {} fullscreen={fullscreen} elapsed_ms={:.1} end_ns={end}",self.key, started.elapsed().as_secs_f64()*1000.);
                    }
                }
                if is_completed == 0 {
                    surface.motion.borrow_mut().native_start(!fullscreen);
                    Action::SyncBar.later();
                } else {
                    // Leave the native notification stack before reversing.
                    post_task(ThreadId::UI,Some(&mut FinishFullscreen::new(Rc::downgrade(&surface))));
                }
            }
        }
        fn on_window_bounds_changed(&self,_window:Option<&mut Window>,bounds:Option<&Rect>){
            if self.key == modules::BROWSER && let Some(bounds)=bounds
                && let Some(surface)=current().and_then(|shell|shell.surface_for(&self.key)) {
                surface.controls.queue_resize(bounds.width);
            }
        }
        fn with_standard_window_buttons(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_resize(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_maximize(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_minimize(&self,_window:Option<&mut Window>)->i32 {1}
        fn can_close(&self,_window:Option<&mut Window>)->i32 {
            current().map_or(1,|shell|shell.can_close_in(&self.key))
        }
        fn on_window_destroyed(&self,_window:Option<&mut Window>) {
            if let Some(shell)=current(){shell.window_gone(&self.key);}
        }
        fn window_runtime_style(&self)->RuntimeStyle {RuntimeStyle::ALLOY}
    }
}
