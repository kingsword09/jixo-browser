//! Application-owned Win32 windows hosting NSH chrome and CEF child browsers.
#![allow(dead_code)]

use super::{Action, Controls, Shell, current};
use cef::*;
use fde2e_browser::{
    modules,
    ui::{
        chrome::shell_root,
        model::{CEF_NATIVE_COMPONENT, ChromeSnapshot},
    },
};
use nsh_platform_windows::{AppOptions, AppView, NativeComponent, WindowPlacement};
use serde_json::Value as JsonValue;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    rc::{Rc, Weak},
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetForegroundWindow,
        GetParent, GetWindowRect, HWND_TOP, IsIconic, IsWindow, IsWindowVisible, KillTimer,
        MoveWindow, PostMessageW, RegisterClassW, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetParent,
        SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_ACTIVATE,
        WM_CLOSE, WM_DESTROY, WM_NCCREATE, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
        WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    },
};

thread_local! {
    static HOSTS: RefCell<std::collections::HashMap<isize, Weak<Surface>>> = RefCell::default();
}

const HOST_CLASS: &str = "Fde2eNshHostWindow";
const ACTIVATE_TIMER: usize = 1;

fn activation_debug(message: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::temp_dir().join("jixo-win-act.log"))
    {
        let _ = writeln!(f, "{message}");
    }
}
const WM_NSH_ACTIVATE: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 41;

#[derive(Clone, Copy)]
pub struct NativeWindowHandle(pub *mut c_void);

struct CefViewComponent {
    container: HWND,
    surface_key: String,
}

impl NativeComponent for CefViewComponent {
    fn window(&self) -> Option<nsh_platform_windows::windows::Win32::Foundation::HWND> {
        Some(nsh_platform_windows::windows::Win32::Foundation::HWND(
            self.container,
        ))
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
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
        let Some(surface) = current().and_then(|shell| shell.surface_for(&self.surface_key)) else {
            return;
        };
        if let Some(placement) = at {
            let bounds = placement.bounds;
            unsafe {
                MoveWindow(
                    self.container,
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    1,
                );
            }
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

unsafe extern "system" fn host_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let surface = HOSTS.with_borrow(|hosts| hosts.get(&(hwnd as isize)).and_then(Weak::upgrade));
    match message {
        WM_CLOSE => {
            if let Some(surface) = surface
                && let Some(shell) = current()
                && shell.can_close_in(&surface.key) == 0
            {
                return 0;
            }
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_SIZE => {
            if let Some(surface) = surface {
                let size = surface.window.client_size();
                unsafe {
                    MoveWindow(surface.app_view.hwnd().0, 0, 0, size.width, size.height, 1);
                }
                surface.sync_browser_views();
            }
            0
        }
        WM_ACTIVATE => {
            activation_debug(&format!(
                "activate msg key={:?} code={} selected={:?}",
                surface.as_ref().map(|s| s.key.as_str()),
                wparam & 0xffff,
                surface.as_ref().and_then(|s| s.selected.get())
            ));
            if wparam & 0xffff != 0
                && let Some(surface) = surface
                && let Some(shell) = current()
                && let Some(id) = surface.selected.get()
                && shell.tabs.borrow_mut().select(id)
            {
                Action::SyncBar.later();
            }
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_NSH_ACTIVATE => {
            activation_debug(&format!(
                "deferred activate key={:?} selected={:?}",
                surface.as_ref().map(|s| s.key.as_str()),
                surface.as_ref().and_then(|s| s.selected.get())
            ));
            if let Some(surface) = surface
                && let Some(shell) = current()
            {
                if let Some(id) = surface.selected.get() {
                    shell.tabs.borrow_mut().select(id);
                    if let Some(tab) = shell.tab(id)
                        && let Some(host) = tab.browser.host()
                    {
                        host.set_focus(1);
                    }
                    Action::SyncBar.later();
                }
                unsafe {
                    SetForegroundWindow(hwnd);
                }
            }
            0
        }
        WM_TIMER if wparam == ACTIVATE_TIMER => {
            unsafe {
                KillTimer(hwnd, ACTIVATE_TIMER);
                PostMessageW(hwnd, WM_NSH_ACTIVATE, 0, 0);
            }
            0
        }
        WM_DESTROY => {
            if let Some(surface) = surface
                && let Some(shell) = current()
            {
                shell.window_gone(&surface.key);
            }
            0
        }
        WM_NCCREATE => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn register_host_class() {
    let class_name = wide(HOST_CLASS);
    let class = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(host_window_proc),
        hInstance: unsafe { GetModuleHandleW(std::ptr::null()) },
        lpszClassName: class_name.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe {
        RegisterClassW(&class);
    }
}

pub struct HostWindow {
    pub(super) hwnd: HWND,
    closed: Cell<bool>,
    fullscreen: Cell<bool>,
    restore_bounds: Cell<Option<Rect>>,
}

impl HostWindow {
    pub fn window_handle(&self) -> NativeWindowHandle {
        NativeWindowHandle(self.hwnd)
    }
    pub fn size(&self) -> Size {
        self.client_size()
    }
    pub fn client_size(&self) -> Size {
        let mut r = unsafe { std::mem::zeroed::<RECT>() };
        unsafe { GetClientRect(self.hwnd, &mut r) };
        Size {
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }
    pub fn bounds(&self) -> Rect {
        let mut r = unsafe { std::mem::zeroed::<RECT>() };
        unsafe { GetWindowRect(self.hwnd, &mut r) };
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
    pub fn set_bounds(&self, bounds: Option<&Rect>) {
        if let Some(r) = bounds {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    std::ptr::null_mut(),
                    r.x,
                    r.y,
                    r.width,
                    r.height,
                    SWP_NOACTIVATE,
                );
            }
        }
    }
    pub fn set_position(&self, p: Option<&Point>) {
        if let Some(p) = p {
            let b = self.bounds();
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    std::ptr::null_mut(),
                    p.x,
                    p.y,
                    b.width,
                    b.height,
                    SWP_NOACTIVATE,
                );
            }
        }
    }
    pub fn is_closed(&self) -> i32 {
        i32::from(self.closed.get() || unsafe { IsWindow(self.hwnd) } == 0)
    }
    pub fn is_visible(&self) -> i32 {
        unsafe { IsWindowVisible(self.hwnd) }
    }
    pub fn is_minimized(&self) -> i32 {
        unsafe { IsIconic(self.hwnd) }
    }
    pub fn is_fullscreen(&self) -> i32 {
        i32::from(self.fullscreen.get())
    }
    pub fn is_active(&self) -> i32 {
        i32::from(unsafe { GetForegroundWindow() } == self.hwnd)
    }
    pub fn show(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            SetTimer(self.hwnd, ACTIVATE_TIMER, 80, None);
        }
    }
    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }
    pub fn restore(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_RESTORE);
        }
    }
    pub fn minimize(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_MINIMIZE);
        }
    }
    pub fn activate(&self) {
        activation_debug(&format!(
            "post activate key={}",
            HOSTS.with_borrow(|h| h
                .get(&(self.hwnd as isize))
                .and_then(Weak::upgrade)
                .map_or("?".to_owned(), |s| s.key.clone()))
        ));
        unsafe {
            SetTimer(self.hwnd, ACTIVATE_TIMER, 80, None);
        }
    }
    pub fn bring_to_top(&self) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
    pub fn close(&self) {
        unsafe {
            PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
        }
    }
    pub fn layout(&self) {
        self.sync_children();
    }
    fn sync_children(&self) {
        if let Some(surface) =
            HOSTS.with_borrow(|hosts| hosts.get(&(self.hwnd as isize)).and_then(Weak::upgrade))
        {
            surface.sync_app_view();
        }
    }
    pub fn set_title(&self, title: Option<&CefString>) {
        if let Some(title) = title {
            unsafe {
                SetWindowTextW(self.hwnd, wide(&title.to_string()).as_ptr());
            }
        }
    }
    pub fn set_fullscreen(&self, fullscreen: i32) {
        if (fullscreen != 0) == self.fullscreen.get() {
            return;
        }
        if fullscreen != 0 {
            let b = self.bounds();
            self.restore_bounds.set(Some(b));
            let mut info = unsafe { std::mem::zeroed::<MONITORINFO>() };
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let monitor = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
            unsafe {
                windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(monitor, &mut info);
                SetWindowLongPtrW(
                    self.hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
                    windows_sys::Win32::UI::WindowsAndMessaging::WS_POPUP as isize,
                );
                SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    info.rcMonitor.left,
                    info.rcMonitor.top,
                    info.rcMonitor.right - info.rcMonitor.left,
                    info.rcMonitor.bottom - info.rcMonitor.top,
                    SWP_FRAMECHANGED,
                );
            }
            self.fullscreen.set(true);
        } else {
            unsafe {
                SetWindowLongPtrW(
                    self.hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
                    (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN) as isize,
                );
                if let Some(b) = self.restore_bounds.take() {
                    SetWindowPos(
                        self.hwnd,
                        HWND_TOP,
                        b.x,
                        b.y,
                        b.width,
                        b.height,
                        SWP_FRAMECHANGED,
                    );
                }
            }
            self.fullscreen.set(false);
        }
    }
    pub fn display(&self) -> Option<HostDisplay> {
        Some(HostDisplay(self.hwnd))
    }
}

pub struct HostDisplay(HWND);
impl HostDisplay {
    pub fn work_area(&self) -> Rect {
        let mut info = unsafe { std::mem::zeroed::<MONITORINFO>() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let monitor = unsafe { MonitorFromWindow(self.0, MONITOR_DEFAULTTONEAREST) };
        unsafe {
            windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(monitor, &mut info);
        }
        let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.0) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let logical = |value: i32| (value as f32 / scale).round() as i32;
        Rect {
            x: logical(info.rcWork.left),
            y: logical(info.rcWork.top),
            width: logical(info.rcWork.right - info.rcWork.left),
            height: logical(info.rcWork.bottom - info.rcWork.top),
        }
    }
    pub fn device_scale_factor(&self) -> f32 {
        1.0
    }
}

pub struct Surface {
    pub key: String,
    pub window: HostWindow,
    pub app_view: Rc<AppView>,
    container: HWND,
    pub(crate) controls: Controls,
    pub selected: Cell<Option<i32>>,
    pub mounted: RefCell<Weak<super::profiles::Session>>,
    pub closing: Cell<Option<i32>>,
    pub previous: Cell<Option<i32>>,
    pub(super) title: RefCell<String>,
}

impl Surface {
    pub fn new(key: &str) -> Option<Rc<Self>> {
        register_host_class();
        let (width, height) = preferred_size(key);
        let title = wide(key);
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                wide(HOST_CLASS).as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
                windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
                width,
                height,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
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
                hwnd,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if container.is_null() {
            return None;
        }
        let app_view = AppView::new(
            Some(nsh_platform_windows::windows::Win32::Foundation::HWND(hwnd)),
            AppOptions {
                app_id: format!("ai.jixo.browser.{key}"),
                size: (width, height),
                title: key.to_owned(),
                ..AppOptions::default()
            },
        )
        .ok()?;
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
        app_view.load(shell_root(ChromeSnapshot {
            surface_key: key.to_owned(),
            show_chrome: key == modules::BROWSER,
            tab_width: 220,
            ..Default::default()
        }));
        let controls = Controls::new(key, app_view.host(), width);
        let surface = Rc::new(Self {
            key: key.to_owned(),
            window: HostWindow {
                hwnd,
                closed: Cell::new(false),
                fullscreen: Cell::new(false),
                restore_bounds: Cell::new(None),
            },
            app_view,
            container,
            controls,
            selected: Cell::new(None),
            mounted: RefCell::new(Weak::new()),
            closing: Cell::new(None),
            previous: Cell::new(None),
            title: RefCell::new(String::new()),
        });
        HOSTS.with_borrow_mut(|hosts| {
            hosts.insert(hwnd as isize, Rc::downgrade(&surface));
        });
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
        }
        surface.sync_app_view();
        Some(surface)
    }
    pub fn container_handle(&self) -> cef::sys::HWND {
        cef::sys::HWND(self.container as *mut _)
    }
    pub fn sync_app_view(&self) {
        let s = self.window.size();
        unsafe {
            MoveWindow(self.app_view.hwnd().0, 0, 0, s.width, s.height, 1);
        }
        self.sync_browser_views();
    }
    pub fn sync_browser_view(&self, browser: &Browser, visible: bool) {
        if let Some(host) = browser.host() {
            let h = host.window_handle().0 as *mut c_void;
            unsafe {
                SetParent(h, self.container);
                let mut r = std::mem::zeroed::<RECT>();
                windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(self.container, &mut r);
                MoveWindow(h, 0, 0, r.right - r.left, r.bottom - r.top, 1);
                ShowWindow(h, if visible { SW_SHOW } else { SW_HIDE });
            }
            host.was_hidden(i32::from(!visible));
        }
    }
    pub fn sync_browser_views(&self) {
        if let Some(shell) = current() {
            for (id, t) in shell
                .tabs
                .borrow()
                .entries()
                .iter()
                .filter(|(_, t)| t.surface.key == self.key)
            {
                if let Some(b) = t.view.browser() {
                    self.sync_browser_view(&b, Some(*id) == self.selected.get());
                }
            }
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
    pub fn browser_is_drawn(&self, b: &Browser) -> bool {
        self.window.is_visible() != 0 && Self::browser_is_visible(b)
    }
    pub fn content_size(&self) -> (i32, i32) {
        let s = self.window.size();
        (s.width, s.height)
    }
    pub fn size(&self) -> Size {
        self.window.size()
    }
    pub fn bounds(&self) -> Rect {
        self.window.bounds()
    }
    pub fn is_closed(&self) -> bool {
        self.window.is_closed() != 0
    }
    pub fn fullscreen(&self) -> bool {
        self.window.is_fullscreen() != 0
    }
    pub fn minimized(&self) -> bool {
        self.window.is_minimized() != 0
    }
    pub fn set_size(&self, w: i32, h: i32) {
        let b = self.bounds();
        self.window.set_bounds(Some(&Rect {
            x: b.x,
            y: b.y,
            width: w,
            height: h,
        }));
    }
    pub fn set_bounds(&self, r: Rect) {
        self.window.set_bounds(Some(&r));
        self.sync_app_view();
    }
    pub fn set_position(&self, x: i32, y: i32) {
        self.window.set_position(Some(&Point { x, y }));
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
    pub fn close(&self) {
        self.window.close();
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
    pub fn stop_nsh(&self) {
        self.app_view.stop();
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
        let s = Surface::new(key)?;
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
        for s in self.windows.borrow().values() {
            s.close();
        }
    }
    pub fn window_gone(&self, key: &str) {
        let s = self.windows.borrow_mut().remove(key);
        let Some(s) = s else { return };
        super::taskbar::window_gone(self, key);
        s.stop_nsh();
        let ids: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, &s))
            .map(|(id, _)| *id)
            .collect();
        let active = self
            .tabs
            .borrow()
            .active()
            .is_some_and(|id| ids.contains(&id));
        for id in &ids {
            if let Some(t) = self.tabs.borrow_mut().remove(*id) {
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
            if let Some(h) = b.host()
                && h.is_ready_to_be_closed() == 0
            {
                s.closing.set(Some(b.identifier()));
                if h.try_close_browser() == 0 {
                    return 0;
                }
            }
        }
        1
    }
}
