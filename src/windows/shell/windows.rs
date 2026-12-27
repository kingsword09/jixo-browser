use super::{Action, Controls, Shell, current};
use crate::engine::cef::diagnostics;
use cef::*;
use jixo_browser::{
    bundle::AppIcon,
    modules,
    ui::{
        chrome::shell_root_with_mode,
        model::{
            CEF_NATIVE_COMPONENT, ChromeSnapshot, EVENT_WINDOW_ACTION, RectSnapshot, ShellHostMode,
            physical_to_logical_rect,
        },
    },
};
use nsh_platform_windows::{AppOptions, AppView, NativeComponent, WindowPlacement};
use serde_json::Value as JsonValue;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    rc::{Rc, Weak},
    sync::atomic::AtomicU64,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT},
        WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GA_ROOT, GetAncestor, GetClientRect, GetParent,
            GetWindowRect, IsIconic, IsWindow, IsWindowVisible, IsZoomed, MSG, MoveWindow, SW_HIDE,
            SW_MINIMIZE, SW_RESTORE, SW_SHOW, SetParent, SetWindowTextW, ShowWindow, WM_KEYDOWN,
            WM_SYSKEYDOWN, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
        },
    },
};

thread_local! {
    static HOSTS: RefCell<std::collections::HashMap<isize, Weak<Surface>>> = RefCell::default();
}

fn weak_points_to<T>(mapped: &Weak<T>, target: &Rc<T>) -> bool {
    mapped
        .upgrade()
        .is_some_and(|candidate| Rc::ptr_eq(&candidate, target))
}

fn retain_host_mapping<T>(
    mapped_hwnd: isize,
    target_hwnd: isize,
    mapped: &Weak<T>,
    target: &Rc<T>,
) -> bool {
    mapped.upgrade().is_some() && (mapped_hwnd != target_hwnd || !weak_points_to(mapped, target))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HiddenHostDisposal {
    ScheduleAfterStop,
    DeferUntilCefExit,
    Skip,
}

fn hidden_host_disposal(
    already_disposed: bool,
    hwnd_live: bool,
    remaining_surfaces: usize,
) -> HiddenHostDisposal {
    if already_disposed || !hwnd_live {
        HiddenHostDisposal::Skip
    } else if remaining_surfaces == 0 {
        HiddenHostDisposal::DeferUntilCefExit
    } else {
        HiddenHostDisposal::ScheduleAfterStop
    }
}

static VIEW_SYNC_COUNT: AtomicU64 = AtomicU64::new(0);
const KEY_1: u16 = b'1' as u16;
const KEY_9: u16 = b'9' as u16;
const KEY_T: u16 = b'T' as u16;
const KEY_N: u16 = b'N' as u16;
const KEY_W: u16 = b'W' as u16;
const KEY_M: u16 = b'M' as u16;
const KEY_Q: u16 = b'Q' as u16;
const KEY_D: u16 = b'D' as u16;
const KEY_Y: u16 = b'Y' as u16;
const KEY_J: u16 = b'J' as u16;
const KEY_B: u16 = b'B' as u16;
const KEY_L: u16 = b'L' as u16;
const KEY_R: u16 = b'R' as u16;

pub(super) fn translate_accelerator(message: &MSG) -> bool {
    if message.hwnd.is_null() {
        return false;
    }
    let root = unsafe { GetAncestor(message.hwnd, GA_ROOT) };
    if root.is_null() {
        return false;
    }
    let is_host = HOSTS.with_borrow(|hosts| {
        hosts
            .get(&(root as isize))
            .and_then(Weak::upgrade)
            .is_some()
    });
    if !is_host {
        return false;
    }
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
    if !message_may_accelerate(message.message, alt) {
        return false;
    }
    let Some(command) = accelerator_command(message.wParam as u16, ctrl, shift, alt) else {
        return false;
    };
    current().is_some_and(|shell| {
        shell.accelerator(command);
        true
    })
}

fn accelerator_command(key: u16, ctrl: bool, shift: bool, alt: bool) -> Option<i32> {
    if !ctrl || alt {
        return None;
    }
    let command = match (key, shift) {
        (KEY_T, false) => super::ACCELERATOR_NEW,
        (KEY_N, false) => super::ACCELERATOR_NEW_NORMAL,
        (KEY_N, true) => super::ACCELERATOR_NEW_PRIVATE,
        (KEY_W, false) => super::ACCELERATOR_CLOSE,
        (KEY_W, true) => super::ACCELERATOR_CLOSE_WINDOW,
        (KEY_M, false) => super::ACCELERATOR_MINIMIZE,
        (KEY_Q, false) => super::ACCELERATOR_QUIT,
        (KEY_D, false) => super::ACCELERATOR_BOOKMARK,
        (KEY_Y, false) => super::ACCELERATOR_HISTORY,
        (KEY_J, false) => super::ACCELERATOR_DOWNLOADS,
        (KEY_B, true) => super::ACCELERATOR_BOOKMARKS,
        (KEY_L, false) => super::ACCELERATOR_EDIT,
        (KEY_R, false) => super::ACCELERATOR_RELOAD,
        (0xDB, false) => super::ACCELERATOR_BACK,
        (0xDD, false) => super::ACCELERATOR_FORWARD,
        (KEY_D, true) => super::ACCELERATOR_DESK,
        (0x0D, true) => super::ACCELERATOR_FULLSCREEN,
        (key @ KEY_1..=KEY_9, false) => super::ACCELERATOR_TAB_BASE + i32::from(key - KEY_1),
        _ => return None,
    };
    Some(command)
}

fn message_may_accelerate(message: u32, alt: bool) -> bool {
    matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN) && !alt
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CloseAction {
    Request,
    MarkClosed,
    Noop,
}

fn close_action(
    managed: bool,
    closed: bool,
    close_request_sent: bool,
    close_approval_sent: bool,
) -> CloseAction {
    if !managed {
        CloseAction::MarkClosed
    } else if !closed && !close_request_sent && !close_approval_sent {
        CloseAction::Request
    } else {
        CloseAction::Noop
    }
}

#[derive(Clone, Copy)]
pub struct NativeWindowHandle(pub *mut c_void);

struct CefViewComponent {
    container: HWND,
    surface_key: String,
}

impl Drop for CefViewComponent {
    fn drop(&mut self) {
        let destroyed = unsafe { DestroyWindow(self.container) } != 0;
        diagnostics::record(
            "native.container.disposed",
            json!({"surface": self.surface_key, "container": self.container as usize, "destroyed": destroyed}),
        );
    }
}

impl NativeComponent for CefViewComponent {
    fn window(&self) -> Option<nsh_platform_windows::windows::Win32::Foundation::HWND> {
        diagnostics::record(
            "nsh.component.window",
            json!({"surface": self.surface_key, "container": self.container as usize}),
        );
        Some(nsh_platform_windows::windows::Win32::Foundation::HWND(
            self.container,
        ))
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        diagnostics::record(
            "nsh.component.prop",
            json!({"surface": self.surface_key, "name": name, "has_value": value.is_some()}),
        );
        if name == "surfaceKey"
            && let Some(key) = value.and_then(JsonValue::as_str)
        {
            self.surface_key = key.to_owned();
        }
        if name == "activeTab"
            && let Some(surface) = current().and_then(|shell| shell.surface_for(&self.surface_key))
        {
            surface.sync_browser_views();
        }
    }

    fn window_placed(&mut self, at: Option<WindowPlacement>) {
        diagnostics::record(
            "nsh.viewport.placed",
            json!({"surface": self.surface_key, "placement": format!("{at:?}"), "container": self.container as usize}),
        );
        let Some(surface) = current().and_then(|shell| shell.surface_for(&self.surface_key)) else {
            return;
        };
        if let Some(placement) = at {
            surface.window.set_placement_scale(placement.scale);
            let client = surface.window.client_size();
            let owner = unsafe { GetParent(self.container) };
            if !owner.is_null() {
                surface.window.attach_nsh_window(owner);
            }
            diagnostics::record(
                "nsh.viewport.scale",
                json!({
                    "surface": self.surface_key,
                    "scale": placement.scale,
                    "host_client_width": client.width,
                    "host_client_height": client.height,
                }),
            );
            surface.sync_browser_views();
        } else {
            let browsers: Vec<_> = current()
                .map(|shell| {
                    shell
                        .tabs
                        .borrow()
                        .entries()
                        .iter()
                        .filter(|(_, tab)| tab.surface.key == self.surface_key)
                        .filter_map(|(_, tab)| tab.view.browser())
                        .collect()
                })
                .unwrap_or_default();
            for browser in browsers {
                if let Some(host) = browser.host() {
                    unsafe {
                        ShowWindow(host.window_handle().0 as *mut c_void, SW_HIDE);
                    }
                }
            }
        }
    }
}

pub struct HostWindow {
    hwnd: Cell<HWND>,
    closed: Cell<bool>,
    fullscreen: Cell<bool>,
    visible: Cell<bool>,
    minimized: Cell<bool>,
    focused: Cell<bool>,
    close_request_sent: Cell<bool>,
    close_approval_sent: Cell<bool>,
    placement_scale: Cell<Option<f32>>,
    managed: bool,
    host: nsh_engine::HostChannel,
}

impl HostWindow {
    fn post_action(&self, action: &str) -> bool {
        if self.managed {
            self.host
                .send(EVENT_WINDOW_ACTION, json!({"action": action}))
                .is_ok()
        } else {
            false
        }
    }

    pub fn attach_nsh_window(&self, hwnd: HWND) {
        if hwnd.is_null() {
            return;
        }
        self.hwnd.set(hwnd);
    }

    pub fn approve_close(&self) {
        if self.closed.get() || self.close_approval_sent.replace(true) {
            return;
        }
        if !self.post_action("close_approved") {
            self.close_approval_sent.set(false);
        }
    }

    pub fn mark_closed(&self) {
        self.closed.set(true);
        self.close_request_sent.set(false);
        self.close_approval_sent.set(false);
        self.visible.set(false);
    }

    pub fn retry_close_after_deferred_cef_close(&self) {
        if !self.closed.get() && !self.close_approval_sent.get() {
            self.close_request_sent.set(false);
        }
    }

    pub fn update_state(&self, focused: bool, visible: bool, minimized: bool, fullscreen: bool) {
        self.focused.set(focused);
        self.visible.set(visible);
        self.minimized.set(minimized);
        self.fullscreen.set(fullscreen);
    }

    fn set_placement_scale(&self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.placement_scale.set(Some(scale));
        }
    }

    pub fn window_handle(&self) -> NativeWindowHandle {
        NativeWindowHandle(self.hwnd.get())
    }
    pub fn scale(&self) -> f32 {
        if let Some(scale) = self.placement_scale.get() {
            return scale;
        }
        if !self.is_live_hwnd() {
            return 1.0;
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd.get()) };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }
    pub fn size(&self) -> Size {
        self.client_size()
    }
    pub fn client_size(&self) -> Size {
        if !self.is_live_hwnd() {
            return Size {
                width: 0,
                height: 0,
            };
        }
        let mut r = unsafe { std::mem::zeroed::<RECT>() };
        unsafe { GetClientRect(self.hwnd.get(), &mut r) };
        Size {
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }
    pub fn bounds(&self) -> Rect {
        if !self.is_live_hwnd() {
            return Rect::default();
        }
        let mut r = unsafe { std::mem::zeroed::<RECT>() };
        unsafe { GetWindowRect(self.hwnd.get(), &mut r) };
        Rect {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }
    pub fn bounds_in_screen(&self) -> Rect {
        self.bounds()
    }
    pub fn is_closed(&self) -> i32 {
        i32::from(self.closed.get() || unsafe { IsWindow(self.hwnd.get()) } == 0)
    }
    pub fn is_visible(&self) -> i32 {
        if self.managed {
            i32::from(self.visible.get())
        } else if self.is_live_hwnd() {
            unsafe { IsWindowVisible(self.hwnd.get()) }
        } else {
            0
        }
    }
    pub fn is_minimized(&self) -> i32 {
        if self.managed {
            i32::from(self.minimized.get())
        } else if self.is_live_hwnd() {
            unsafe { IsIconic(self.hwnd.get()) }
        } else {
            0
        }
    }
    pub fn is_maximized(&self) -> i32 {
        if self.is_live_hwnd() {
            unsafe { IsZoomed(self.hwnd.get()) }
        } else {
            0
        }
    }
    pub fn is_fullscreen(&self) -> i32 {
        i32::from(self.fullscreen.get())
    }
    pub fn show(&self) {
        if self.managed {
            self.post_action("show");
        } else {
            unsafe {
                ShowWindow(self.hwnd.get(), SW_SHOW);
            }
        }
    }
    pub fn hide(&self) {
        if self.managed {
            self.post_action("hide");
        } else {
            unsafe {
                ShowWindow(self.hwnd.get(), SW_HIDE);
            }
        }
    }
    pub fn restore(&self) {
        if self.managed {
            self.post_action("restore");
        } else {
            unsafe {
                ShowWindow(self.hwnd.get(), SW_RESTORE);
            }
        }
    }
    pub fn minimize(&self) {
        if self.managed {
            self.post_action("minimize");
        } else {
            unsafe {
                ShowWindow(self.hwnd.get(), SW_MINIMIZE);
            }
        }
    }
    pub fn activate(&self) {
        self.post_action("focus");
    }
    pub fn close(&self) {
        let state = close_action(
            self.managed,
            self.closed.get(),
            self.close_request_sent.get(),
            self.close_approval_sent.get(),
        );
        let posted = state == CloseAction::Request && self.post_action("close_requested");
        diagnostics::record(
            "native.window.close_request",
            json!({
                "managed": self.managed,
                "closed": self.closed.get(),
                "already_requested": self.close_request_sent.get(),
                "already_approved": self.close_approval_sent.get(),
                "posted": posted,
            }),
        );
        match state {
            CloseAction::Request if posted => {
                self.close_request_sent.set(true);
            }
            CloseAction::MarkClosed => self.closed.set(true),
            CloseAction::Request | CloseAction::Noop => {}
        }
    }
    pub fn layout(&self) {
        if let Some(surface) = HOSTS.with_borrow(|hosts| {
            hosts
                .get(&(self.hwnd.get() as isize))
                .and_then(Weak::upgrade)
        }) {
            surface.sync_browser_views();
        }
    }
    pub fn set_title(&self, title: Option<&CefString>) {
        if let Some(title) = title {
            if self.managed {
                let _ = self.host.send(
                    EVENT_WINDOW_ACTION,
                    json!({"action": "title", "title": title.to_string()}),
                );
            } else {
                unsafe {
                    SetWindowTextW(self.hwnd.get(), wide(&title.to_string()).as_ptr());
                }
            }
        }
    }
    pub fn set_fullscreen(&self, fullscreen: i32) {
        if self.managed {
            self.post_action(if fullscreen != 0 {
                "fullscreen"
            } else {
                "windowed"
            });
            return;
        }
        self.fullscreen.set(fullscreen != 0);
    }

    fn is_live_hwnd(&self) -> bool {
        let hwnd = self.hwnd.get();
        !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 }
    }
}

pub struct Surface {
    pub key: String,
    pub packaged_icon: bool,
    pub window: HostWindow,
    pub app_view: Rc<AppView>,
    container: HWND,
    pub(crate) controls: Controls,
    pub selected: Cell<Option<i32>>,
    pub mounted: RefCell<Weak<super::profiles::Session>>,
    pub closing: Cell<Option<i32>>,
    pub previous: Cell<Option<i32>>,
    pub(super) title: RefCell<String>,
    self_ref: RefCell<Weak<Self>>,
    hidden_host_disposed: Cell<bool>,
}

impl Surface {
    pub fn new(key: &str, icon: Option<&AppIcon>) -> Option<Rc<Self>> {
        let (width, height) = preferred_size(key);
        let app_view = AppView::new(
            None,
            AppOptions {
                app_id: format!("ai.jixo.browser.{key}"),
                size: (width, height),
                title: key.to_owned(),
                skip_taskbar: true,
                ..AppOptions::default()
            },
        )
        .ok()?;
        let container = unsafe {
            CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VISIBLE,
                0,
                0,
                width,
                height,
                app_view.hwnd().0,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if container.is_null() {
            return None;
        }
        diagnostics::record(
            "native.surface.created",
            json!({"surface": key, "nsh_host": app_view.hwnd().0 as usize, "container": container as usize}),
        );
        let component_key = key.to_owned();
        app_view.register_component(
            CEF_NATIVE_COMPONENT,
            Rc::new(move |_| {
                Box::new(CefViewComponent {
                    container,
                    surface_key: component_key.clone(),
                })
            }),
        );
        let controls = Controls::new(
            key,
            app_view.host(),
            width,
            jixo_browser::ui::model::WINDOWS_TITLEBAR_HEIGHT,
        );
        let packaged_icon = icon.is_some();
        app_view.load(shell_root_with_mode(
            &app_view.host(),
            ChromeSnapshot {
                surface_key: key.to_owned(),
                show_chrome: key == modules::BROWSER,
                tab_width: 220,
                ..Default::default()
            },
            ShellHostMode::WindowsDesktopWindow,
            key.to_owned(),
            (width, height),
            icon,
        ));
        let surface = Rc::new(Self {
            key: key.to_owned(),
            packaged_icon,
            window: HostWindow {
                hwnd: Cell::new(app_view.hwnd().0),
                closed: Cell::new(false),
                managed: true,
                host: app_view.host(),
                fullscreen: Cell::new(false),
                visible: Cell::new(true),
                minimized: Cell::new(false),
                focused: Cell::new(false),
                close_request_sent: Cell::new(false),
                close_approval_sent: Cell::new(false),
                placement_scale: Cell::new(None),
            },
            app_view,
            container,
            controls,
            selected: Cell::new(None),
            mounted: RefCell::new(Weak::new()),
            closing: Cell::new(None),
            previous: Cell::new(None),
            title: RefCell::new(String::new()),
            self_ref: RefCell::new(Weak::new()),
            hidden_host_disposed: Cell::new(false),
        });
        surface.self_ref.replace(Rc::downgrade(&surface));
        diagnostics::record("nsh.app.loaded", json!({"surface": key}));
        Some(surface)
    }
    pub fn container_handle(&self) -> cef::sys::HWND {
        cef::sys::HWND(self.container as *mut _)
    }
    pub fn sync_app_view(&self) {
        self.sync_browser_views();
    }
    pub fn sync_browser_view(&self, browser: &Browser, visible: bool) {
        let traced = diagnostics::sample(&VIEW_SYNC_COUNT);
        let owner = unsafe { GetParent(self.container) };
        if !owner.is_null() {
            self.window.attach_nsh_window(owner);
            HOSTS.with_borrow_mut(|hosts| {
                hosts.insert(owner as isize, self.self_ref.borrow().clone());
            });
        }
        if let Some(host) = browser.host() {
            let h = host.window_handle().0 as *mut c_void;
            if h.is_null()
                || unsafe { IsWindow(h) == 0 }
                || unsafe { IsWindow(self.container) == 0 }
            {
                return;
            }
            unsafe {
                SetParent(h, self.container);
                let mut r = std::mem::zeroed::<RECT>();
                GetClientRect(self.container, &mut r);
                let moved = MoveWindow(h, 0, 0, r.right - r.left, r.bottom - r.top, 1);
                ShowWindow(h, if visible { SW_SHOW } else { SW_HIDE });
                if traced {
                    let scale = self.window.scale();
                    let host_client = self.window.client_size();
                    diagnostics::record(
                        "native.browser.placed",
                        json!({
                            "browser": browser.identifier(),
                            "surface": self.key,
                            "hwnd": h as usize,
                            "container": self.container as usize,
                            "width": r.right-r.left,
                            "height": r.bottom-r.top,
                            "scale": scale,
                            "host_client_width": host_client.width,
                            "host_client_height": host_client.height,
                            "visible": visible,
                            "container_parent": GetParent(self.container) as usize,
                            "container_visible": IsWindowVisible(self.container) != 0,
                            "window_visible": IsWindowVisible(owner) != 0,
                            "moved": moved != 0,
                        }),
                    );
                }
            }
            host.was_hidden(i32::from(!visible));
        }
    }
    pub fn sync_browser_views(&self) {
        let views: Vec<(Browser, bool)> = current()
            .map(|shell| {
                let tabs = shell.tabs.borrow();
                tabs.entries()
                    .iter()
                    .filter(|(_, tab)| tab.surface.key == self.key)
                    .filter_map(|(id, tab)| {
                        tab.view
                            .browser()
                            .map(|browser| (browser, Some(*id) == self.selected.get()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (browser, visible) in views {
            self.sync_browser_view(&browser, visible);
        }
    }
    pub fn detach_browser_view(b: &Browser) {
        if let Some(h) = b.host() {
            let hwnd = h.window_handle().0 as *mut c_void;
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
                SetParent(hwnd, std::ptr::null_mut());
            }
            h.was_hidden(1);
        }
    }
    pub fn browser_is_visible(b: &Browser) -> bool {
        b.host()
            .is_some_and(|h| unsafe { IsWindowVisible(h.window_handle().0 as *mut c_void) != 0 })
    }
    pub fn browser_is_attached(b: &Browser) -> bool {
        b.host().is_some_and(|h| unsafe {
            IsWindow(h.window_handle().0 as *mut c_void) != 0
                && !GetParent(h.window_handle().0 as *mut c_void).is_null()
        })
    }
    pub fn content_size(&self) -> (i32, i32) {
        let s = self.window.size();
        let scale = self.window.scale();
        let logical = physical_to_logical_rect(
            RectSnapshot {
                x: 0,
                y: 0,
                width: s.width,
                height: s.height,
            },
            scale,
        );
        (logical.width, logical.height)
    }
    pub fn fullscreen(&self) -> bool {
        self.window.is_fullscreen() != 0
    }
    pub fn set_title(&self, t: String) {
        if *self.title.borrow() != t {
            self.window.set_title(Some(&CefString::from(t.as_str())));
            self.title.replace(t);
        }
    }
    pub fn front(&self) {
        self.window.restore();
        self.window.show();
        self.window.activate();
    }
    pub fn minimize(&self) {
        if !self.fullscreen() {
            self.window.minimize();
        }
    }
    pub fn toggle_fullscreen(&self) {
        self.window.set_fullscreen(i32::from(!self.fullscreen()));
    }
    pub fn finish_edit(&self) {
        if self.key == modules::BROWSER {
            self.controls.set_editing(false)
        } else {
            self.controls.hide()
        }
    }
    pub fn stop_nsh(&self, remaining_surfaces: usize) {
        self.app_view.stop();
        let already_disposed = self.hidden_host_disposed.replace(true);
        let hwnd = self.app_view.hwnd().0;
        let hwnd_live = !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 };
        match hidden_host_disposal(already_disposed, hwnd_live, remaining_surfaces) {
            HiddenHostDisposal::ScheduleAfterStop => {
                super::super::schedule_nsh_host_destruction(hwnd);
            }
            HiddenHostDisposal::DeferUntilCefExit => {
                super::super::defer_nsh_host_destruction(hwnd);
            }
            HiddenHostDisposal::Skip => {}
        }
    }

    fn remove_host_mappings(&self) {
        let Some(target) = self.self_ref.borrow().upgrade() else {
            return;
        };
        HOSTS.with_borrow_mut(|hosts| {
            let target_hwnd = self.window.window_handle().0 as isize;
            hosts.retain(|mapped_hwnd, mapped| {
                retain_host_mapping(*mapped_hwnd, target_hwnd, mapped, &target)
            });
        });
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::{
        CloseAction, HiddenHostDisposal, close_action, hidden_host_disposal, retain_host_mapping,
        weak_points_to,
    };
    use std::rc::{Rc, Weak};

    #[test]
    fn host_cleanup_matches_identity_and_keeps_a_reused_hwnd_mapping() {
        let old = Rc::new("old");
        let new = Rc::new("new");
        let old_weak = Rc::downgrade(&old);
        let new_weak = Rc::downgrade(&new);
        assert!(weak_points_to(&old_weak, &old));
        assert!(!weak_points_to(&new_weak, &old));
        let dead: Weak<&str> = Weak::new();
        assert!(!weak_points_to(&dead, &old));
        assert!(!retain_host_mapping(17, 17, &old_weak, &old));
        assert!(retain_host_mapping(17, 17, &new_weak, &old));
        assert!(retain_host_mapping(18, 17, &old_weak, &old));
        assert!(!retain_host_mapping(17, 17, &dead, &old));
    }

    #[test]
    fn managed_close_request_is_idempotent_until_approval_or_close() {
        let mut request_sent = false;
        assert_eq!(
            close_action(true, false, request_sent, false),
            CloseAction::Request
        );
        request_sent = true;
        assert_eq!(
            close_action(true, false, request_sent, false),
            CloseAction::Noop
        );
        request_sent = false;
        assert_eq!(
            close_action(true, false, request_sent, false),
            CloseAction::Request
        );
        assert_eq!(close_action(true, false, false, true), CloseAction::Noop);
        assert_eq!(close_action(true, true, false, false), CloseAction::Noop);
        assert_eq!(
            close_action(false, false, false, false),
            CloseAction::MarkClosed
        );
    }

    #[test]
    fn hidden_host_disposal_waits_for_cef_only_after_the_last_surface() {
        assert_eq!(
            hidden_host_disposal(false, true, 1),
            HiddenHostDisposal::ScheduleAfterStop
        );
        assert_eq!(
            hidden_host_disposal(false, true, 0),
            HiddenHostDisposal::DeferUntilCefExit
        );
        assert_eq!(
            hidden_host_disposal(true, true, 2),
            HiddenHostDisposal::Skip
        );
        assert_eq!(
            hidden_host_disposal(false, false, 2),
            HiddenHostDisposal::Skip
        );
        assert_eq!(
            hidden_host_disposal(true, false, 0),
            HiddenHostDisposal::Skip
        );
    }
}

#[cfg(test)]
mod accelerator_tests {
    use super::accelerator_command;

    #[test]
    fn ctrl_shortcuts_are_dispatched_before_nsh_window_command_handling() {
        assert_eq!(
            accelerator_command(b'W' as u16, true, false, false),
            Some(super::super::ACCELERATOR_CLOSE)
        );
        assert_eq!(
            accelerator_command(b'W' as u16, true, true, false),
            Some(super::super::ACCELERATOR_CLOSE_WINDOW)
        );
        assert_eq!(
            accelerator_command(0x0D, true, true, false),
            Some(super::super::ACCELERATOR_FULLSCREEN)
        );
        assert_eq!(accelerator_command(b'W' as u16, false, false, false), None);
        for (index, key) in (b'1'..=b'9').enumerate() {
            assert_eq!(
                accelerator_command(u16::from(key), true, false, false),
                Some(super::super::ACCELERATOR_TAB_BASE + index as i32)
            );
        }
        assert_eq!(
            accelerator_command(b'D' as u16, true, true, false),
            Some(super::super::ACCELERATOR_DESK)
        );
        assert_eq!(
            accelerator_command(b'B' as u16, true, true, false),
            Some(super::super::ACCELERATOR_BOOKMARKS)
        );
        assert_eq!(
            accelerator_command(b'T' as u16, true, false, false),
            Some(super::super::ACCELERATOR_NEW)
        );
        assert_eq!(accelerator_command(b'T' as u16, true, false, true), None);
        assert!(!super::message_may_accelerate(super::WM_KEYDOWN, true));
        assert!(!super::message_may_accelerate(super::WM_SYSKEYDOWN, true));
        assert!(super::message_may_accelerate(super::WM_SYSKEYDOWN, false));
    }
}

fn preferred_size(key: &str) -> (i32, i32) {
    match key {
        modules::DESK => (1152, 760),
        modules::BROWSER => (1100, 740),
        modules::JMM => (790, 610),
        _ => (860, 620),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

impl Shell {
    pub(super) fn surface_for(&self, key: &str) -> Option<Rc<Surface>> {
        self.windows.borrow().get(key).cloned()
    }
    pub(super) fn surface(&self) -> Rc<Surface> {
        self.active().map(|t| t.surface).expect("selected surface")
    }
    pub(super) fn ensure_surface(&self, key: &str) -> Option<Rc<Surface>> {
        if let Some(s) = self.surface_for(key) {
            return Some(s);
        }
        let icon = self.app_icons.borrow();
        let s = Surface::new(key, icon.get(key))?;
        s.previous.set(self.tabs.borrow().active());
        self.windows
            .borrow_mut()
            .insert(key.to_owned(), Rc::clone(&s));
        Some(s)
    }
    pub(super) fn focus_surface(&self, key: &str) -> bool {
        let Some(s) = self.surface_for(key) else {
            return false;
        };
        let Some(id) = s.selected.get() else {
            return false;
        };
        if !self.tabs.borrow_mut().select(id) {
            return false;
        }
        self.activate();
        true
    }
    pub(super) fn close_all(&self) {
        super::taskbar::quitting(self);
        let browsers = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter_map(|(_, tab)| tab.view.browser())
            .collect::<Vec<_>>();
        diagnostics::record(
            "native.close_all.requested",
            json!({"browsers": browsers.len(), "surfaces": self.windows.borrow().len()}),
        );
        for browser in browsers {
            if let Some(host) = browser.host() {
                host.close_browser(1);
            }
        }
    }

    pub(super) fn stop_nsh_for_exit(&self) {
        let surfaces = self.windows.borrow().values().cloned().collect::<Vec<_>>();
        for surface in surfaces {
            surface.stop_nsh(0);
        }
    }

    pub(super) fn stop_closed_surface(&self, surface: &Rc<Surface>) {
        if !surface.window.closed.get()
            || self
                .browser_surfaces
                .borrow()
                .values()
                .any(|owner| Rc::ptr_eq(owner, surface))
        {
            return;
        }
        let remaining = self.windows.borrow().len();
        diagnostics::record(
            "native.surface.cef_closed",
            json!({"surface": surface.key, "remaining_surfaces": remaining}),
        );
        surface.stop_nsh(remaining);
    }

    pub fn window_gone(&self, key: &str) {
        let s = self.windows.borrow_mut().remove(key);
        let Some(s) = s else { return };
        diagnostics::record(
            "native.surface.closed",
            json!({"surface": key, "remaining": self.windows.borrow().len()}),
        );
        s.remove_host_mappings();
        super::taskbar::window_gone(self, key);
        let ids: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &s))
            .map(|(id, _)| *id)
            .collect();
        self.stop_closed_surface(&s);
        let active = self
            .tabs
            .borrow()
            .active()
            .is_some_and(|id| ids.contains(&id));
        for id in &ids {
            let removed = self.tabs.borrow_mut().remove(*id);
            if let Some(t) = removed {
                t.scripts.close();
            }
        }
        if active
            && let Some(id) = s
                .previous
                .get()
                .filter(|id| self.tabs.borrow().get(*id).is_some())
                .or_else(|| self.active().and_then(|t| t.surface.selected.get()))
        {
            self.tabs.borrow_mut().select(id);
        }
        Action::SyncBar.later();
    }
    pub(crate) fn can_close_in(&self, key: &str) -> i32 {
        let Some(s) = self.surface_for(key) else {
            return 1;
        };
        let bs: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &s))
            .filter_map(|(_, t)| t.view.browser())
            .collect();
        for b in bs {
            if let Some(h) = b.host() {
                let ready = h.is_ready_to_be_closed() != 0;
                diagnostics::record(
                    "native.surface.close_readiness",
                    json!({"surface": key, "browser": b.identifier(), "ready": ready}),
                );
                if ready {
                    h.close_browser(1);
                } else {
                    s.closing.set(Some(b.identifier()));
                    let accepted = h.try_close_browser() != 0;
                    diagnostics::record(
                        "native.surface.close_attempt",
                        json!({"surface": key, "browser": b.identifier(), "accepted": accepted}),
                    );
                    if !accepted {
                        return 0;
                    }
                }
            }
        }
        1
    }
}
