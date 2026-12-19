//! A floating Windows switcher drawn by the shared NSH taskbar root.

use super::{Action, Shell, windows::Surface};
use fde2e_browser::{
    modules::{BROWSER, DESK, JMM},
    ui::model::{
        CMD_TASKBAR_ACTION, EVENT_TASKBAR_STATE, TaskbarCommand, TaskbarItem, TaskbarSnapshot,
    },
};
use nsh_platform_windows::{AppOptions, AppView};
use std::{cell::RefCell, rc::Weak};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GetForegroundWindow,
        GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IsWindow, IsWindowVisible, MA_NOACTIVATE,
        RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos,
        ShowWindow, WM_MOUSEACTIVATE, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    },
};

const HOST_CLASS: &str = "Fde2eNshTaskbarWindow";
const BAR_WIDTH: i32 = 64;
const GRIP_HEIGHT: i32 = 23;
const FOOT_HEIGHT: i32 = 52;
const ROW_HEIGHT: i32 = 51;

struct State {
    items: RefCell<Vec<TaskbarItem>>,
    hidden: RefCell<Vec<Weak<Surface>>>,
    restore_key: RefCell<Option<String>>,
}

pub(super) struct Taskbar {
    hwnd: HWND,
    app_view: std::rc::Rc<AppView>,
    state: std::rc::Rc<State>,
    last_sent: RefCell<Option<TaskbarSnapshot>>,
}

pub(super) struct Status {
    pub visible: bool,
    pub active: bool,
    pub topmost: bool,
    pub no_activate: bool,
    pub tool_window: bool,
    pub bounds: cef::Rect,
    pub items: Vec<String>,
    pub hidden: usize,
    pub nsh_views: usize,
}

impl Taskbar {
    fn new(initial: TaskbarSnapshot) -> Option<Self> {
        register_host_class();
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                wide(HOST_CLASS).as_ptr(),
                wide("DWeb 应用").as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                BAR_WIDTH,
                GRIP_HEIGHT + FOOT_HEIGHT,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }

        let app_view = match AppView::new(
            Some(nsh_platform_windows::windows::Win32::Foundation::HWND(hwnd)),
            AppOptions {
                app_id: "ai.jixo.browser.taskbar".to_owned(),
                title: "DWeb 应用".to_owned(),
                size: (BAR_WIDTH, GRIP_HEIGHT + FOOT_HEIGHT),
                ..AppOptions::default()
            },
        ) {
            Ok(view) => view,
            Err(error) => {
                eprintln!("Unable to create the NSH taskbar view: {error}");
                unsafe { DestroyWindow(hwnd) };
                return None;
            }
        };
        let host = app_view.host();
        host.handle(CMD_TASKBAR_ACTION, |call| {
            if let Ok(command) = serde_json::from_value::<TaskbarCommand>(call.data().clone()) {
                Action::Taskbar(command).later();
            }
            call.resolve(serde_json::json!(true));
        });
        app_view.load(fde2e_browser::ui::taskbar::taskbar_root(initial.clone()));
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                BAR_WIDTH,
                GRIP_HEIGHT + FOOT_HEIGHT,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        let _ = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MoveWindow(
                app_view.hwnd().0,
                0,
                0,
                BAR_WIDTH,
                GRIP_HEIGHT + FOOT_HEIGHT,
                1,
            )
        };

        Some(Self {
            hwnd,
            app_view,
            state: std::rc::Rc::new(State {
                items: RefCell::new(initial.items.clone()),
                hidden: RefCell::default(),
                restore_key: RefCell::default(),
            }),
            last_sent: RefCell::new(Some(initial)),
        })
    }

    fn update(&self, snapshot: TaskbarSnapshot, work_area: cef::Rect) {
        let changed = self.state.items.borrow().as_slice() != snapshot.items.as_slice();
        if changed {
            self.state.items.replace(snapshot.items.clone());
        }
        if self.last_sent.borrow().as_ref() != Some(&snapshot) {
            self.last_sent.replace(Some(snapshot.clone()));
            let _ = self
                .app_view
                .host()
                .send(EVENT_TASKBAR_STATE, serde_json::json!(snapshot));
        }

        let width = BAR_WIDTH.min(work_area.width.saturating_sub(24).max(BAR_WIDTH));
        let preferred_height = GRIP_HEIGHT
            .saturating_add(FOOT_HEIGHT)
            .saturating_add(snapshot.items.len() as i32 * ROW_HEIGHT);
        let height = preferred_height.min(work_area.height.saturating_sub(24).max(FOOT_HEIGHT));
        let bounds = cef::Rect {
            x: work_area.x + work_area.width - width - 12,
            y: work_area.y + (work_area.height - height) / 2,
            width,
            height,
        };
        let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.hwnd) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let native = |value: i32| (value as f32 * scale).round() as i32;
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                native(bounds.x),
                native(bounds.y),
                native(bounds.width),
                native(bounds.height),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            windows_sys::Win32::UI::WindowsAndMessaging::MoveWindow(
                self.app_view.hwnd().0,
                0,
                0,
                native(width),
                native(height),
                1,
            );
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    fn hide(&self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    fn click_point(&self, key: &str, _close: bool) -> Option<(i32, i32)> {
        let mut bounds = unsafe { std::mem::zeroed::<RECT>() };
        if unsafe { GetWindowRect(self.hwnd, &mut bounds) } == 0 {
            return None;
        }
        let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.hwnd) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let native = |value: i32| (value as f32 * scale).round() as i32;
        let point = if key == DESK {
            (
                bounds.left + native(BAR_WIDTH / 2),
                bounds.top + native(GRIP_HEIGHT + FOOT_HEIGHT / 2),
            )
        } else {
            let index = self
                .state
                .items
                .borrow()
                .iter()
                .position(|item| item.key == key)? as i32;
            (
                bounds.left + native(BAR_WIDTH / 2),
                bounds.top + native(GRIP_HEIGHT + index * ROW_HEIGHT + ROW_HEIGHT / 2),
            )
        };
        Some(point)
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        self.app_view.stop();
        if unsafe { IsWindow(self.hwnd) } != 0 {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }
}

unsafe extern "system" fn host_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as isize;
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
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
    unsafe { RegisterClassW(&class) };
}

fn work_area(shell: &Shell) -> cef::Rect {
    shell
        .surface_for(DESK)
        .and_then(|surface| surface.window.display())
        .map(|display| display.work_area())
        .unwrap_or(cef::Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        })
}

pub(super) fn click_point(shell: &Shell, key: &str, close: bool) -> Option<(i32, i32)> {
    shell.taskbar.borrow().as_ref()?.click_point(key, close)
}

pub(super) fn status(shell: &Shell) -> Option<Status> {
    let taskbar = shell.taskbar.borrow();
    let bar = taskbar.as_ref()?;
    let ex_style = unsafe { GetWindowLongPtrW(bar.hwnd, GWL_EXSTYLE) as u32 };
    let mut r = unsafe { std::mem::zeroed::<RECT>() };
    unsafe { GetWindowRect(bar.hwnd, &mut r) };
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(bar.hwnd) };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let logical = |value: i32| (value as f32 / scale).round() as i32;
    Some(Status {
        visible: unsafe { IsWindowVisible(bar.hwnd) != 0 },
        active: unsafe { GetForegroundWindow() == bar.hwnd },
        topmost: ex_style & WS_EX_TOPMOST != 0,
        no_activate: ex_style & WS_EX_NOACTIVATE != 0,
        tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
        bounds: cef::Rect {
            x: logical(r.left),
            y: logical(r.top),
            width: logical(r.right - r.left),
            height: logical(r.bottom - r.top),
        },
        items: bar
            .state
            .items
            .borrow()
            .iter()
            .map(|item| item.key.clone())
            .collect(),
        hidden: bar.state.hidden.borrow().len(),
        nsh_views: usize::from(unsafe { IsWindow(bar.app_view.hwnd().0) != 0 }),
    })
}

pub(super) fn sync(shell: &Shell) {
    if shell.quitting.get() {
        shell.taskbar.replace(None);
        return;
    }
    let windows = shell.windows.borrow();
    let desk_open = windows
        .get(DESK)
        .is_some_and(|surface| surface.window.is_closed() == 0);
    let active = shell.active().map(|tab| tab.surface.key.clone());
    let mut items = windows
        .values()
        .filter(|surface| surface.key != DESK && surface.window.is_closed() == 0)
        .map(|surface| {
            let label = match surface.key.as_str() {
                BROWSER => "浏览器".to_owned(),
                JMM => "安装管理".to_owned(),
                key => shell
                    .apps
                    .borrow()
                    .get(key)
                    .map(|app| app.app().short_name.clone())
                    .unwrap_or_else(|| key.to_owned()),
            };
            TaskbarItem {
                key: surface.key.clone(),
                label,
                active: active.as_deref() == Some(surface.key.as_str()),
                minimized: surface.window.is_minimized() != 0,
            }
        })
        .collect::<Vec<_>>();
    items.sort_by(|left, right| {
        right
            .active
            .cmp(&left.active)
            .then_with(|| left.key.cmp(&right.key))
    });
    let fullscreen = windows.values().any(|surface| surface.fullscreen());
    drop(windows);

    if !desk_open || items.is_empty() {
        shell.taskbar.replace(None);
        return;
    }
    if fullscreen {
        if let Some(taskbar) = shell.taskbar.borrow().as_ref() {
            taskbar.hide();
        }
        return;
    }

    let snapshot = TaskbarSnapshot {
        visible: true,
        desk_active: active.as_deref() == Some(DESK),
        workspace_hidden: shell
            .taskbar
            .borrow()
            .as_ref()
            .is_some_and(|bar| !bar.state.hidden.borrow().is_empty()),
        items,
    };
    if shell.taskbar.borrow().is_none() {
        shell.taskbar.replace(Taskbar::new(snapshot.clone()));
    }
    if let Some(taskbar) = shell.taskbar.borrow().as_ref() {
        taskbar.update(snapshot, work_area(shell));
    }
}

pub(super) fn command(shell: &Shell, command: TaskbarCommand) {
    match command {
        TaskbarCommand::Desk => toggle_workspace(shell),
        TaskbarCommand::Select { key } => {
            shell.focus_surface(&key);
        }
        TaskbarCommand::Close { key } => {
            if let Some(surface) = shell.surface_for(&key) {
                surface.window.close();
            }
        }
    }
}

pub(super) fn toggle_workspace(shell: &Shell) {
    if restore_workspace(shell) {
        return;
    }
    let Some(desk) = shell.surface_for(DESK) else {
        return;
    };
    let windows = shell.windows.borrow().values().cloned().collect::<Vec<_>>();
    let visible = windows
        .iter()
        .filter(|surface| {
            surface.key != DESK
                && surface.window.is_closed() == 0
                && surface.window.is_visible() != 0
                && surface.window.is_minimized() == 0
                && !surface.fullscreen()
        })
        .cloned()
        .collect::<Vec<_>>();
    if visible.is_empty() {
        shell.focus_surface(&desk.key);
        return;
    }
    let restore_key = shell.active().map(|tab| tab.surface.key.clone());
    if let Some(state) = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| std::rc::Rc::clone(&bar.state))
    {
        state
            .hidden
            .replace(visible.iter().map(std::rc::Rc::downgrade).collect());
        state.restore_key.replace(restore_key);
    }
    shell.focus_surface(DESK);
    for surface in visible {
        surface.window.hide();
    }
    Action::SyncBar.later();
}

pub(super) fn restore_workspace(shell: &Shell) -> bool {
    let Some(state) = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| std::rc::Rc::clone(&bar.state))
    else {
        return false;
    };
    let hidden = state.hidden.take();
    if hidden.is_empty() {
        return false;
    }
    let restore_key = state.restore_key.take();
    let windows = hidden
        .into_iter()
        .filter_map(|surface| surface.upgrade())
        .filter(|surface| surface.window.is_closed() == 0)
        .collect::<Vec<_>>();
    for surface in &windows {
        if surface.window.is_minimized() != 0 {
            surface.window.restore();
        } else {
            surface.window.show();
        }
    }
    let target = restore_key
        .as_deref()
        .and_then(|key| windows.iter().find(|surface| surface.key == key))
        .or_else(|| windows.last());
    if let Some(surface) = target {
        shell.focus_surface(&surface.key);
    }
    Action::SyncBar.later();
    true
}

pub(super) fn window_gone(shell: &Shell, key: &str) {
    let Some(state) = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| std::rc::Rc::clone(&bar.state))
    else {
        return;
    };
    if key == DESK {
        if !shell.quitting.get() {
            restore_workspace(shell);
        }
    } else {
        state
            .hidden
            .borrow_mut()
            .retain(|surface| surface.upgrade().is_some_and(|surface| surface.key != key));
        if state.hidden.borrow().is_empty() {
            state.restore_key.take();
        }
    }
}

pub(super) fn selected_task(shell: &Shell, surface: &Surface) {
    if surface.key == DESK {
        return;
    }
    let Some(state) = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| std::rc::Rc::clone(&bar.state))
    else {
        return;
    };
    state
        .hidden
        .borrow_mut()
        .retain(|item| item.upgrade().is_some_and(|item| item.key != surface.key));
    if state.hidden.borrow().is_empty() {
        state.restore_key.take();
    }
}

pub(super) fn quitting(shell: &Shell) {
    shell.quitting.set(true);
    if let Some(taskbar) = shell.taskbar.borrow().as_ref() {
        taskbar.state.hidden.take();
        taskbar.state.restore_key.take();
    }
    shell.taskbar.replace(None);
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
