use super::{Action, Controls, Session, Shell, current};
use cef::*;
use jixo_browser::{
    bundle::AppIcon,
    modules,
    motion::Motion,
    ui::{
        chrome::shell_root,
        model::{CEF_NATIVE_COMPONENT, ChromeSnapshot, split_layout},
    },
};
use nsh_platform_macos::{AppOptions, AppView, NativeComponent};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, ProtocolObject},
};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBackingStoreType, NSButton, NSColor, NSImage,
    NSLayoutAttribute, NSScreen, NSTitlebarAccessoryViewController, NSView, NSViewController,
    NSWindow, NSWindowAnimationBehavior as Behavior, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace,
};
use objc2_foundation::{
    NSData, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use serde_json::Value as JsonValue;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    rc::{Rc, Weak},
};

#[derive(Default)]
struct CefContainerIvars {}

define_class! {
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CefContainerIvars]
    struct CefContainerView;

    impl CefContainerView {
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, new_size: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: new_size] };
            sync_subviews_to_bounds(self);
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            let _: () = unsafe { msg_send![super(self), layout] };
            sync_subviews_to_bounds(self);
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> Bool {
            Bool::NO
        }
    }
}

impl CefContainerView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(CefContainerIvars::default());
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setWantsLayer(true);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view
    }
}

fn sync_subviews_to_bounds(container: &NSView) {
    let bounds = container.bounds();
    if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
        return;
    }
    let subviews = container.subviews();
    for i in 0..subviews.count() {
        let child = subviews.objectAtIndex(i);
        child.setFrame(bounds);
    }
}

struct CefViewComponent {
    container: Retained<NSView>,
    surface_key: String,
    mounted: Rc<Cell<bool>>,
}

impl NativeComponent for CefViewComponent {
    fn view(&self) -> Retained<NSView> {
        self.mounted.set(true);
        self.container.clone()
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        if name == "surfaceKey"
            && let Some(key) = value.and_then(|v| v.as_str())
        {
            self.surface_key = key.to_owned();
        }
        sync_subviews_to_bounds(&self.container);
        if name == "activeTab" && !self.surface_key.is_empty() {
            Action::SyncChrome(self.surface_key.clone()).later();
        }
    }

    fn focus(&mut self, _direction: nsh_platform_macos::FocusDirection) -> bool {
        if let Some(shell) = current()
            && let Some(surface) = shell.surface_for(&self.surface_key)
            && let Some(id) = surface.selected.get()
            && let Some(tab) = shell.tab(id)
            && let Some(host) = tab.browser.host()
        {
            host.set_focus(1);
            return true;
        }
        false
    }
}

struct WindowDelegateIvars {
    key: String,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = WindowDelegateIvars]
    struct HostWindowDelegate;

    unsafe impl NSObjectProtocol for HostWindowDelegate {}

    unsafe impl NSWindowDelegate for HostWindowDelegate {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> Bool {
            let key = &self.ivars().key;
            if let Some(shell) = current() {
                let allow = shell.can_close_in(key);
                return Bool::new(allow);
            }
            Bool::YES
        }

        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            let key = self.ivars().key.clone();
            if let Some(shell) = current() {
                shell.window_gone(&key);
            }
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            let key = &self.ivars().key;
            if let Some(shell) = current()
                && let Some(surface) = shell.surface_for(key)
                && let Some(id) = surface.selected.get()
                && shell.tabs.borrow_mut().select(id)
            {
                surface.motion.borrow_mut().restore();
                Action::SyncBar.later();
            }
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            let key = &self.ivars().key;
            if let Some(shell) = current()
                && let Some(surface) = shell.surface_for(key)
            {
                surface.sync_container_frame();
                if key == modules::BROWSER {
                    surface.controls.queue_resize(surface.content_size().0);
                }
            }
        }

        #[unsafe(method(windowWillEnterFullScreen:))]
        fn window_will_enter_fullscreen(&self, _notification: &NSNotification) {
            notify_fullscreen(&self.ivars().key, false, true);
        }

        #[unsafe(method(windowDidEnterFullScreen:))]
        fn window_did_enter_fullscreen(&self, _notification: &NSNotification) {
            notify_fullscreen(&self.ivars().key, true, true);
        }

        #[unsafe(method(windowWillExitFullScreen:))]
        fn window_will_exit_fullscreen(&self, _notification: &NSNotification) {
            notify_fullscreen(&self.ivars().key, false, false);
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn window_did_exit_fullscreen(&self, _notification: &NSNotification) {
            notify_fullscreen(&self.ivars().key, true, false);
        }

        #[unsafe(method(windowDidMiniaturize:))]
        fn window_did_miniaturize(&self, _notification: &NSNotification) {
            Action::SyncBar.later();
        }

        #[unsafe(method(windowDidDeminiaturize:))]
        fn window_did_deminiaturize(&self, _notification: &NSNotification) {
            if let Some(shell) = current()
                && let Some(surface) = shell.surface_for(&self.ivars().key)
            {
                surface.motion.borrow_mut().restore();
                surface.hidden.set(false);
                Action::SyncBar.later();
            }
        }
    }
}

impl HostWindowDelegate {
    fn new(mtm: MainThreadMarker, key: String) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(WindowDelegateIvars { key });
        unsafe { msg_send![super(this), init] }
    }
}

fn notify_fullscreen(key: &str, completed: bool, target: bool) {
    let Some(shell) = current() else { return };
    let Some(surface) = shell.surface_for(key) else {
        return;
    };
    let fullscreen = surface.fullscreen();
    if shell.options.windows_test {
        if !completed {
            surface
                .transition_started
                .set(Some(std::time::Instant::now()));
        } else if let Some(started) = surface.transition_started.take() {
            #[repr(C)]
            struct MachTimebaseInfo {
                numer: u32,
                denom: u32,
            }
            unsafe extern "C" {
                fn mach_absolute_time() -> u64;
                fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
            }
            let mut info = MachTimebaseInfo { numer: 1, denom: 1 };
            unsafe {
                mach_timebase_info(&mut info);
            }
            let ticks = unsafe { mach_absolute_time() };
            let end =
                (u128::from(ticks) * u128::from(info.numer) / u128::from(info.denom.max(1))) as u64;
            println!(
                "Native transition {key} fullscreen={fullscreen} elapsed_ms={:.1} end_ns={end}",
                started.elapsed().as_secs_f64() * 1000.
            );
        }
    }
    if !completed {
        surface.motion.borrow_mut().native_start(target);
        Action::SyncBar.later();
    } else {
        post_task(
            ThreadId::UI,
            Some(&mut FinishFullscreen::new(Rc::downgrade(&surface))),
        );
    }
}

pub(super) fn preferred_size(key: &str) -> (i32, i32) {
    match key {
        modules::DESK => (1152, 760),
        modules::BROWSER => (1100, 740),
        modules::JMM => (790, 610),
        _ => (860, 620),
    }
}

pub(super) struct Surface {
    pub key: String,
    window: Retained<NSWindow>,
    _delegate: Retained<HostWindowDelegate>,
    app_view: Rc<AppView>,
    container: Retained<NSView>,
    pub(super) component_mounted: Rc<Cell<bool>>,
    closed: Cell<bool>,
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
    pub(super) packaged_icon: Cell<bool>,
    titlebar: RefCell<Option<Retained<NSTitlebarAccessoryViewController>>>,
}

impl Surface {
    pub fn new(key: &str, icon: Option<&AppIcon>) -> Option<Rc<Self>> {
        let mtm = MainThreadMarker::new()?;
        let (width, height) = preferred_size(key);
        let content_rect = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(width as f64, height as f64),
        );
        let mask = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                content_rect,
                mask,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            window.setReleasedWhenClosed(false);
        }
        window.setMinSize(NSSize::new(430.0, 300.0));
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setBackgroundColor(Some(&NSColor::whiteColor()));
        window.setCollectionBehavior(
            window.collectionBehavior() | NSWindowCollectionBehavior::FullScreenPrimary,
        );
        window.center();

        let delegate = HostWindowDelegate::new(mtm, key.to_owned());
        window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

        let initial_layout = split_layout(width, height, key == modules::BROWSER);
        let container_rect = NSRect::new(
            NSPoint::new(0.0, (height - initial_layout.viewport.height) as f64),
            NSSize::new(
                initial_layout.viewport.width.max(1) as f64,
                initial_layout.viewport.height.max(1) as f64,
            ),
        );
        let container: Retained<NSView> =
            Retained::into_super(CefContainerView::new(mtm, container_rect));
        let component_mounted = Rc::new(Cell::new(false));

        let options = AppOptions {
            app_id: format!("ai.jixo.browser.{key}"),
            size: (width, height),
            title: key.to_owned(),
            ..AppOptions::default()
        };
        let app_view = AppView::new(mtm, options);

        let factory_container = container.clone();
        let factory_mounted = Rc::clone(&component_mounted);
        let factory_key = key.to_owned();
        app_view.register_component(
            CEF_NATIVE_COMPONENT,
            Rc::new(move |_ctx| {
                Box::new(CefViewComponent {
                    container: factory_container.clone(),
                    surface_key: factory_key.clone(),
                    mounted: Rc::clone(&factory_mounted),
                })
            }),
        );

        let controls = Controls::new(key, app_view.host(), width, 0);
        let initial_snapshot = ChromeSnapshot {
            surface_key: key.to_owned(),
            show_chrome: key == modules::BROWSER,
            tab_width: 220,
            ..Default::default()
        };
        app_view.load(shell_root(&app_view.host(), initial_snapshot));

        let host_view = app_view.view();
        host_view.setFrame(content_rect);
        host_view.addSubview(&container);
        window.setContentView(Some(&host_view));

        let surface = Rc::new(Self {
            key: key.to_owned(),
            window,
            _delegate: delegate,
            app_view,
            container,
            component_mounted,
            closed: Cell::new(false),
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
            packaged_icon: Cell::default(),
            titlebar: RefCell::default(),
        });
        surface.install_titlebar(icon);
        surface.apply_motion_preference();
        if let Some(button) = surface
            .window
            .standardWindowButton(NSWindowButton::MiniaturizeButton)
        {
            let app = crate::mac::DesktopApplication::shared_application();
            unsafe {
                button.setTarget(Some(&app));
                button.setAction(Some(objc2::sel!(jixoMinimize:)));
            }
        }
        Some(surface)
    }

    fn install_titlebar(&self, icon: Option<&AppIcon>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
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
            modules::BROWSER => Some("globe"),
            modules::JMM => Some("shippingbox.fill"),
            modules::DESK => Some("rectangle.grid.2x2.fill"),
            _ => None,
        };
        let text = NSString::from_str(label);
        let target = crate::mac::DesktopApplication::shared_application();
        let packaged_image = icon.and_then(|icon| {
            let data = unsafe {
                NSData::dataWithBytes_length(icon.bytes.as_ptr().cast(), icon.bytes.len())
            };
            NSImage::initWithData(NSImage::alloc(), &data)
        });
        self.packaged_icon.set(packaged_image.is_some());
        let image = packaged_image.or_else(|| {
            symbol.and_then(|symbol| {
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    Some(&text),
                )
            })
        });
        if let Some(image) = &image {
            image.setSize(NSSize::new(16.0, 16.0));
        }
        let button = unsafe {
            if let Some(image) = image {
                NSButton::buttonWithImage_target_action(
                    &image,
                    Some(&target),
                    Some(objc2::sel!(jixoSettings:)),
                    mtm,
                )
            } else {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(&label.chars().next().unwrap_or('A').to_string()),
                    Some(&target),
                    Some(objc2::sel!(jixoSettings:)),
                    mtm,
                )
            }
        };
        button.setBordered(false);
        button.setToolTip(Some(&NSString::from_str("应用设置")));
        button.setAccessibilityLabel(Some(&NSString::from_str(&format!("{label} 设置"))));
        button.setTag(self.window.windowNumber());
        button.setFrame(NSRect::new(NSPoint::new(4.0, 4.0), NSSize::new(26.0, 22.0)));
        let holder = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(34.0, 28.0)),
        );
        holder.addSubview(&button);
        let accessory = NSTitlebarAccessoryViewController::new(mtm);
        accessory.setLayoutAttribute(NSLayoutAttribute::Trailing);
        let controller: &NSViewController = &accessory;
        controller.setView(&holder);
        self.window.addTitlebarAccessoryViewController(&accessory);
        self.titlebar.replace(Some(accessory));
    }

    pub fn container_handle(&self) -> *mut c_void {
        Retained::as_ptr(&self.container) as *mut c_void
    }

    pub fn sync_container_frame(&self) {
        if self.closed.get() {
            return;
        }
        let (w, h) = self.content_size();
        if !self.component_mounted.get() {
            let layout = split_layout(w, h, self.key == modules::BROWSER);
            let rect = NSRect::new(
                NSPoint::new(0.0, (h - layout.viewport.height) as f64),
                NSSize::new(
                    layout.viewport.width.max(1) as f64,
                    layout.viewport.height.max(1) as f64,
                ),
            );
            self.container.setFrame(rect);
        }
        sync_subviews_to_bounds(&self.container);
    }

    pub fn sync_browser_view(&self, browser: &Browser, visible: bool) {
        let Some(host) = browser.host() else { return };
        let handle = host.window_handle();
        if handle.is_null() {
            return;
        }
        let Some(view) = (unsafe { handle.cast::<NSView>().as_ref() }) else {
            return;
        };
        let bounds = self.container.bounds();
        if bounds.size.width > 0.0 && bounds.size.height > 0.0 {
            view.setFrame(bounds);
        }
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.setHidden(!visible);
        host.was_hidden(i32::from(!visible));
    }

    pub fn detach_browser_view(browser: &Browser) {
        let Some(host) = browser.host() else { return };
        let handle = host.window_handle();
        if !handle.is_null()
            && let Some(view) = unsafe { handle.cast::<NSView>().as_ref() }
        {
            view.setHidden(true);
        }
        host.was_hidden(1);
    }

    pub fn browser_is_visible(browser: &Browser) -> bool {
        let Some(host) = browser.host() else {
            return false;
        };
        let handle = host.window_handle();
        if handle.is_null() {
            return false;
        }
        unsafe { handle.cast::<NSView>().as_ref() }.is_some_and(|v| !v.isHidden())
    }

    pub fn browser_is_attached(browser: &Browser) -> bool {
        let Some(host) = browser.host() else {
            return false;
        };
        let handle = host.window_handle();
        if handle.is_null() {
            return false;
        }
        unsafe { handle.cast::<NSView>().as_ref() }
            .is_some_and(|v| unsafe { v.superview() }.is_some())
    }

    pub fn browser_is_drawn(&self, browser: &Browser) -> bool {
        !self.closed.get()
            && self.window.isVisible()
            && Self::browser_is_attached(browser)
            && Self::browser_is_visible(browser)
    }

    pub fn content_size(&self) -> (i32, i32) {
        let rect = self.window.contentLayoutRect();
        let frame = self.window.contentView().map_or(rect, |v| v.bounds());
        (
            frame.size.width.round() as i32,
            frame.size.height.round() as i32,
        )
    }

    pub fn bounds(&self) -> Rect {
        let f = self.window.frame();
        Rect {
            x: f.origin.x.round() as i32,
            y: f.origin.y.round() as i32,
            width: f.size.width.round() as i32,
            height: f.size.height.round() as i32,
        }
    }

    pub fn size(&self) -> Size {
        let (w, h) = self.content_size();
        Size {
            width: w,
            height: h,
        }
    }

    pub fn set_size(&self, width: i32, height: i32) {
        if self.closed.get() {
            return;
        }
        self.window
            .setContentSize(NSSize::new(width.max(430) as f64, height.max(300) as f64));
        self.sync_container_frame();
        if self.key == modules::BROWSER {
            self.controls.queue_resize(width.max(430));
        }
    }

    pub fn set_bounds(&self, rect: Rect) {
        if self.closed.get() {
            return;
        }
        self.window.setFrame_display(
            NSRect::new(
                NSPoint::new(rect.x as f64, rect.y as f64),
                NSSize::new(rect.width.max(430) as f64, rect.height.max(300) as f64),
            ),
            true,
        );
        self.sync_container_frame();
    }

    pub fn set_position(&self, x: i32, y: i32) {
        if self.closed.get() {
            return;
        }
        self.window.setFrameOrigin(NSPoint::new(x as f64, y as f64));
    }

    pub fn is_closed(&self) -> bool {
        self.closed.get()
    }

    pub fn mark_closed_and_stop(&self) {
        if !self.closed.replace(true) {
            self.window.setDelegate(None);
            self.app_view.stop();
        }
    }

    pub fn finish_close(&self) {
        self.mark_closed_and_stop();
        let subviews = self.container.subviews();
        for index in (0..subviews.count()).rev() {
            subviews.objectAtIndex(index).removeFromSuperview();
        }
        self.container.removeFromSuperview();
        self.window.setContentView(None);
    }

    pub fn close(&self) {
        if self.closed.get() {
            return;
        }
        if let Some(shell) = current() {
            let allow = shell.can_close_in(&self.key);
            if allow {
                self.window.close();
            }
        } else {
            self.window.close();
        }
    }

    pub fn native(&self) -> Option<Retained<NSWindow>> {
        if self.closed.get() {
            return None;
        }
        Some(self.window.clone())
    }

    pub fn set_title(&self, title: String) {
        if *self.title.borrow() != title {
            self.window.setTitle(&NSString::from_str(&title));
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
        self.native()
            .is_some_and(|w| w.isMiniaturized() || (self.hidden.get() && !w.isVisible()))
    }

    pub fn fullscreen(&self) -> bool {
        self.native()
            .is_some_and(|w| w.styleMask().contains(NSWindowStyleMask::FullScreen))
    }

    pub fn minimize(self: &Rc<Self>) {
        if self.fullscreen() || self.minimized() {
            return;
        }
        let Some(ticket) = self.motion.borrow_mut().begin_minimize() else {
            return;
        };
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
        }
        post_delayed_task(
            ThreadId::UI,
            Some(&mut Minimize::new(Rc::downgrade(self), ticket, true)),
            300,
        );
    }

    fn finish_minimize(&self, ticket: u64) {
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

    fn set_fullscreen(&self, _target: bool) {
        self.apply_motion_preference();
        if let Some(window) = self.native() {
            window.toggleFullScreen(None);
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
        if self.closed.get() {
            return;
        }
        let interrupted = self.motion.borrow_mut().restore();
        let hidden = self.hidden.replace(false);
        if interrupted || self.minimized() || hidden || !self.window.isVisible() {
            self.apply_motion_preference();
            if self.window.isMiniaturized() {
                self.window.deminiaturize(None);
            } else {
                self.window.makeKeyAndOrderFront(None);
            }
        } else if !self.window.isKeyWindow() {
            self.window.makeKeyAndOrderFront(None);
        }
        #[allow(deprecated)]
        crate::mac::DesktopApplication::shared_application().activateIgnoringOtherApps(true);
    }

    pub fn finish_edit(&self) {
        if self.key == modules::BROWSER {
            self.controls.set_editing(false);
        } else {
            self.controls.hide();
        }
    }

    pub fn send_key_press(&self, key_code: i32) {
        match key_code {
            13 => Action::Submit.later(),
            27 => Action::Cancel.later(),
            _ => {}
        }
    }

    pub fn stop_nsh(&self) {
        self.app_view.stop();
    }
}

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
                && !surface.transitioning()
                && !surface.minimized()
                && let Some(window) = surface.native()
                && window.isVisible()
                && window.isOnActiveSpace()
                && crate::mac::DesktopApplication::shared_application().isActive()
            {
                if !window.isKeyWindow() {
                    window.makeKeyAndOrderFront(None);
                }
                if window.isKeyWindow()
                    && let Some(shell) = current()
                    && let Some(id) = surface.selected.get()
                {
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
        if let Some(existing) = self.surface_for(key)
            && !existing.is_closed()
        {
            return Some(existing);
        }
        let icon = self.app_icons.borrow();
        let surface = Surface::new(key, icon.get(key))?;
        surface.previous.set(self.tabs.borrow().active());
        let cascade = (self.windows.borrow().len() % 6) as i32;
        if let Some(tab) = self.active() {
            let b = tab.surface.bounds();
            let shift = if cascade == 0 { 24 } else { 32 };
            let f = surface.window.frame();
            let mut x = b.x + shift;
            let mut y = b.y - shift;
            if let Some(mtm) = MainThreadMarker::new()
                && let Some(screen) = NSScreen::mainScreen(mtm)
            {
                let area = screen.visibleFrame();
                x = x
                    .min((area.origin.x + area.size.width - f.size.width) as i32)
                    .max(area.origin.x as i32);
                y = y
                    .min((area.origin.y + area.size.height - f.size.height) as i32)
                    .max(area.origin.y as i32);
            }
            surface.set_position(x, y);
        }
        self.windows
            .borrow_mut()
            .insert(key.to_owned(), Rc::clone(&surface));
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
        let surfaces: Vec<_> = self.windows.borrow().values().cloned().collect();
        for surface in surfaces {
            if !surface.is_closed() {
                surface.close();
            }
        }
        if crate::mac::BROWSERS.get() == 0 {
            crate::mac::stop_message_loop();
        }
    }

    pub(super) fn window_gone(&self, key: &str) {
        let surface = self.windows.borrow_mut().remove(key);
        let Some(surface) = surface else {
            return;
        };
        let tabs: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &surface))
            .map(|(id, t)| (*id, t.browser.clone()))
            .collect();
        let ids: Vec<_> = tabs.iter().map(|(id, _)| *id).collect();
        let active = self
            .tabs
            .borrow()
            .active()
            .is_some_and(|id| ids.contains(&id));
        for (id, browser) in &tabs {
            self.closing.borrow_mut().insert(*id, browser.clone());
            if let Some(tab) = self.tabs.borrow().get(*id) {
                tab.scripts.close();
            }
        }
        surface.finish_close();
        let browsers: Vec<_> = tabs.into_iter().map(|(_, browser)| browser).collect();
        for browser in &browsers {
            let id = browser.identifier();
            let accounted = crate::mac::ACCOUNTED_BROWSERS
                .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&id);
            if accounted {
                crate::mac::BROWSERS.with(|count| count.set(count.get().saturating_sub(1)));
            }
            if let Some(host) = browser.host() {
                host.close_browser(1);
            }
        }
        if crate::mac::BROWSERS.get() == 0 {
            crate::mac::stop_message_loop();
        }
        for id in &ids {
            if let Some(tab) = self.tabs.borrow_mut().remove(*id) {
                tab.scripts.close();
            }
        }
        if active {
            let directory =
                if key != modules::BROWSER && key != modules::DESK && key != modules::JMM {
                    self.tabs
                        .borrow()
                        .entries()
                        .iter()
                        .find(|(_, tab)| {
                            tab.surface.key == modules::BROWSER
                                && tab.address == modules::DIRECTORY
                                && !tab.session.profile.is_private()
                        })
                        .map(|(id, _)| *id)
                } else {
                    None
                };
            let target = directory
                .or_else(|| {
                    surface
                        .previous
                        .get()
                        .filter(|id| self.tabs.borrow().get(*id).is_some())
                })
                .or_else(|| self.active().and_then(|t| t.surface.selected.get()));
            if let Some(id) = target {
                self.tabs.borrow_mut().select(id);
            }
        }
        self.workspace_gone(key);
        Action::SyncBar.later();
    }

    pub(super) fn can_close_in(&self, key: &str) -> bool {
        let Some(surface) = self.surface_for(key) else {
            return true;
        };
        surface.apply_motion_preference();
        let browsers: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &surface))
            .map(|(_, t)| t.browser.clone())
            .collect();
        if browsers.is_empty() {
            return true;
        }
        let mut all_ready = true;
        for browser in browsers {
            let id = browser.identifier();
            surface.closing.set(Some(id));
            if let Some(host) = browser.host()
                && host.is_ready_to_be_closed() == 0
                && host.try_close_browser() == 0
            {
                all_ready = false;
            }
        }
        all_ready
    }
}
