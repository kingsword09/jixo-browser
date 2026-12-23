//! A floating Windows switcher drawn by the shared NSH taskbar root.

use super::{Action, Shell, windows::Surface};
use fde2e_browser::{
    modules::{BROWSER, DESK, JMM},
    taskbar::{Frame, GRIP, WIDTH, stack_height},
    ui::{
        model::{
            CMD_TASKBAR_ACTION, CMD_TASKBAR_LAYOUT, EVENT_TASKBAR_STATE, RectSnapshot,
            TaskbarCommand, TaskbarItem, TaskbarLayout, TaskbarSnapshot,
        },
        taskbar::taskbar_root,
    },
};
use nsh_platform_windows::{AppOptions, AppView};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
        Gdi::{
            ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromWindow,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetDoubleClickTime, GetFocus, SetFocus, VK_LBUTTON,
        },
        WindowsAndMessaging::{
            CS_DROPSHADOW, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            GWL_EXSTYLE, GWLP_WNDPROC, GetClientRect, GetCursorPos, GetForegroundWindow,
            GetMessageTime, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST,
            IsChild, IsWindow, IsWindowVisible, KillTimer, MA_NOACTIVATE, MoveWindow,
            RegisterClassW, SM_CXDOUBLECLK, SM_CYDOUBLECLK, SW_HIDE, SW_SHOWNOACTIVATE,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetTimer,
            SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_DPICHANGED, WM_LBUTTONDBLCLK,
            WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
            WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_SIZE, WM_TIMER, WM_XBUTTONDOWN, WNDCLASSW,
            WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
};

const HOST_CLASS: &str = "Fde2eNshTaskbarWindow";
const TITLE: &str = "Dweb 任务栏";
const DRAG_TIMER: usize = 1;
const DRAG_POLL_MS: u32 = 16;

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> isize;

thread_local! {
    /// The live bar, for the two window procedures that serve it: neither
    /// window keeps a raw pointer into it.
    static BAR: RefCell<Weak<Taskbar>> = const { RefCell::new(Weak::new()) };
    /// The procedure NSH had on its view before the host subclassed it.
    static VIEW_PROC: Cell<isize> = const { Cell::new(0) };
}

fn bar() -> Option<Rc<Taskbar>> {
    BAR.with_borrow(Weak::upgrade)
}

struct State {
    /// Applications in the order they first ran, oldest first as on macOS.
    order: RefCell<Vec<String>>,
    items: RefCell<Vec<TaskbarItem>>,
    hidden: RefCell<Vec<Weak<Surface>>>,
    restore_key: RefCell<Option<String>>,
}

pub(super) struct Taskbar {
    hwnd: HWND,
    app_view: Rc<AppView>,
    state: Rc<State>,
    last_sent: RefCell<Option<TaskbarSnapshot>>,
    /// The controls the shared root last reported, in its own points.
    reported: RefCell<Option<TaskbarLayout>>,
    desk: Cell<HWND>,
    /// The cursor's offset from the window's origin while the grip is held.
    drag: Cell<Option<POINT>>,
    /// The last press on the grip: its point in view pixels and its time.
    press: Cell<Option<(i32, i32, i32)>>,
    /// A press on the grip is down and its release has not arrived yet.
    down: Cell<bool>,
    folded: Cell<bool>,
    laid_out: Cell<bool>,
}

pub(super) struct Status {
    pub visible: bool,
    pub active: bool,
    pub topmost: bool,
    pub no_activate: bool,
    pub tool_window: bool,
    /// Whether the bar's window holds the keyboard focus.
    pub keyboard: bool,
    pub bounds: cef::Rect,
    /// Pixels per point of the bar's monitor.
    pub scale: f64,
    pub items: Vec<String>,
    pub hidden: usize,
    pub nsh_views: usize,
}

/// The work area of the monitor nearest `anchor`, in pixels.
fn work_area(anchor: HWND) -> Option<RECT> {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let monitor = unsafe { MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    Some(info.rcWork)
}

fn frame(rect: RECT, scale: f64) -> Frame {
    Frame {
        x: f64::from(rect.left) / scale,
        y: f64::from(rect.top) / scale,
        width: f64::from(rect.right - rect.left) / scale,
        height: f64::from(rect.bottom - rect.top) / scale,
    }
}

fn centre(rect: RectSnapshot) -> (f64, f64) {
    (
        f64::from(rect.x) + f64::from(rect.width) / 2.,
        f64::from(rect.y) + f64::from(rect.height) / 2.,
    )
}

impl Taskbar {
    fn new(initial: TaskbarSnapshot) -> Option<Rc<Self>> {
        register_host_class();
        let height = stack_height(initial.items.len()) as i32;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                wide(HOST_CLASS).as_ptr(),
                wide(TITLE).as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                WIDTH as i32,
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
        // A window without a frame is rounded by Windows 11 only when it asks.
        unsafe {
            let preference = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                std::ptr::from_ref(&preference).cast(),
                std::mem::size_of_val(&preference) as u32,
            );
        }

        let app_view = match AppView::new(
            Some(nsh_platform_windows::windows::Win32::Foundation::HWND(hwnd)),
            AppOptions {
                app_id: "ai.jixo.browser.taskbar".to_owned(),
                title: TITLE.to_owned(),
                size: (WIDTH as i32, height),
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
        host.handle(CMD_TASKBAR_LAYOUT, |call| {
            if let Ok(layout) = serde_json::from_value::<TaskbarLayout>(call.data().clone()) {
                Action::TaskbarLayout(layout).later();
            }
            call.resolve(serde_json::json!(true));
        });
        // The root paints a solid appearance-following background: an
        // embedded view cannot show what is behind its host window.
        app_view.load(taskbar_root(initial.clone(), false));
        let view = app_view.hwnd().0;
        unsafe {
            VIEW_PROC.set(SetWindowLongPtrW(
                view,
                GWLP_WNDPROC,
                view_proc as *const () as usize as isize,
            ));
            MoveWindow(view, 0, 0, WIDTH as i32, height, 1);
        }

        Some(Rc::new(Self {
            hwnd,
            app_view,
            state: Rc::new(State {
                order: RefCell::default(),
                items: RefCell::new(initial.items.clone()),
                hidden: RefCell::default(),
                restore_key: RefCell::default(),
            }),
            last_sent: RefCell::new(Some(initial)),
            reported: RefCell::new(None),
            desk: Cell::new(std::ptr::null_mut()),
            drag: Cell::new(None),
            press: Cell::new(None),
            down: Cell::new(false),
            folded: Cell::new(false),
            laid_out: Cell::new(false),
        }))
    }

    fn scale(&self) -> f64 {
        if self.hwnd.is_null() || unsafe { IsWindow(self.hwnd) == 0 } {
            return 1.0;
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 }
    }

    fn rect(&self) -> RECT {
        if self.hwnd.is_null() || unsafe { IsWindow(self.hwnd) == 0 } {
            return RECT::default();
        }
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(self.hwnd, &mut rect) };
        rect
    }

    fn apply_layout(&self, layout: TaskbarLayout) {
        self.reported.replace(Some(layout));
    }

    fn update(&self, mut snapshot: TaskbarSnapshot, desk: HWND) {
        self.desk.set(desk);
        {
            let mut order = self.state.order.borrow_mut();
            for item in &snapshot.items {
                if !order.contains(&item.key) {
                    order.push(item.key.clone());
                }
            }
            order.retain(|key| snapshot.items.iter().any(|item| &item.key == key));
            snapshot
                .items
                .sort_by_key(|item| order.iter().position(|key| key == &item.key));
        }
        self.state.items.replace(snapshot.items.clone());
        if self.last_sent.borrow().as_ref() != Some(&snapshot) {
            self.last_sent.replace(Some(snapshot.clone()));
            let _ = self
                .app_view
                .host()
                .send(EVENT_TASKBAR_STATE, serde_json::json!(snapshot));
        }
        self.layout();
        if unsafe { IsWindowVisible(self.hwnd) } == 0 {
            unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        }
    }

    /// Docks the bar through `Frame::dock`: on the edge its centre is nearest
    /// and as high as the user left it. The bar opens on the monitor of the
    /// Desk window and follows itself from then on.
    fn layout(&self) {
        // A bar under the pointer stays there until the grip is released.
        if self.drag.get().is_some() {
            return;
        }
        let scale = self.scale();
        let anchor = if self.laid_out.get() {
            self.hwnd
        } else {
            self.desk.get()
        };
        let Some(work) = work_area(if anchor.is_null() { self.hwnd } else { anchor }) else {
            return;
        };
        let rows = if self.folded.get() {
            0
        } else {
            self.state.items.borrow().len()
        };
        let current = self.rect();
        let target =
            frame(work, scale).dock(self.laid_out.get().then(|| frame(current, scale)), rows);
        let native = |value: f64| (value * scale).round() as i32;
        let (x, y, width, height) = (
            native(target.x),
            native(target.y),
            native(target.width),
            native(target.height),
        );
        if (
            current.left,
            current.top,
            current.right - current.left,
            current.bottom - current.top,
        ) != (x, y, width, height)
        {
            unsafe {
                SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
                MoveWindow(self.app_view.hwnd().0, 0, 0, width, height, 1);
            }
        }
        // Browser windows may enter the topmost band during restore and
        // native-window acceptance. Reassert the switcher's position even
        // when its geometry did not change.
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        self.laid_out.set(true);
    }

    fn hide(&self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    fn current_layout(&self) -> Option<TaskbarLayout> {
        if self.app_view.hwnd().0.is_null() || unsafe { IsWindow(self.app_view.hwnd().0) == 0 } {
            return None;
        }
        let mut client: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetClientRect(self.app_view.hwnd().0, &mut client) } == 0 {
            return None;
        }
        let scale = self.scale();
        let width = (f64::from(client.right - client.left) / scale).round() as i32;
        let height = (f64::from(client.bottom - client.top) / scale).round() as i32;
        self.reported
            .borrow()
            .as_ref()
            .filter(|layout| layout.matches_viewport(width, height))
            .cloned()
    }

    /// Where a native press selects `key`, or the Desk button, on screen: the
    /// centre of a laid-out control the root reported.
    fn press_point(&self, key: &str) -> Option<(i32, i32)> {
        let (x, y) = {
            let layout = self.current_layout()?;
            let control = if key == DESK {
                Some(layout.desk)
            } else {
                layout
                    .rows
                    .iter()
                    .find(|row| row.key == key)
                    .map(|row| row.rect)
            };
            control
                .filter(|rect| {
                    rect.width > 0
                        && rect.height > 0
                        && rect.x >= 0
                        && rect.y >= 0
                        && rect.x + rect.width <= layout.width
                        && rect.y + rect.height <= layout.height
                })
                .map(centre)?
        };
        self.to_screen(x, y)
    }

    /// The centre of a control of the root, in screen pixels.
    fn to_screen(&self, x: f64, y: f64) -> Option<(i32, i32)> {
        let view = self.app_view.hwnd().0;
        if view.is_null() || unsafe { IsWindow(view) } == 0 {
            return None;
        }
        let scale = self.scale();
        let mut point = POINT {
            x: (x * scale).round() as i32,
            y: (y * scale).round() as i32,
        };
        (unsafe { ClientToScreen(view, &mut point) } != 0).then_some((point.x, point.y))
    }

    /// The grip in points: what the root reported, or the top of the bar
    /// until its first report.
    fn grip_rect(&self) -> (f64, f64, f64, f64) {
        let reported = self.reported.borrow();
        reported
            .as_ref()
            .filter(|layout| layout.grip.height > 0)
            .map_or((0., 0., WIDTH, GRIP), |layout| {
                (
                    f64::from(layout.grip.x),
                    f64::from(layout.grip.y),
                    f64::from(layout.grip.width),
                    f64::from(layout.grip.height),
                )
            })
    }

    /// Presses on the grip stay with the host and never reach the root: a
    /// press drags, and a second press within the double-click time folds.
    /// Returns whether the message was consumed; `lparam` is a view point.
    fn grip_press(&self, message: u32, lparam: isize) -> bool {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (x, y) = (
                    f64::from(lparam as u16 as i16),
                    f64::from((lparam >> 16) as u16 as i16),
                );
                let (gx, gy, width, height) = self.grip_rect();
                let scale = self.scale();
                let inside = !(x < gx * scale
                    || x >= (gx + width) * scale
                    || y < gy * scale
                    || y >= (gy + height) * scale);
                if !inside {
                    return false;
                }
                self.down.set(true);
                self.pressed(x as i32, y as i32);
                true
            }
            // A `WS_EX_NOACTIVATE` window is never the foreground window, so
            // it holds no capture beyond itself: the drag follows the timer.
            WM_MOUSEMOVE if self.drag.get().is_some() => {
                self.follow();
                true
            }
            WM_LBUTTONUP if self.down.replace(false) => {
                self.end_drag();
                true
            }
            _ => false,
        }
    }

    fn pressed(&self, x: i32, y: i32) {
        let now = unsafe { GetMessageTime() };
        let previous = self.press.get();
        let double = previous.is_some_and(|(px, py, time)| {
            (now.wrapping_sub(time) as u32) <= unsafe { GetDoubleClickTime() }
                && (x - px).abs() <= unsafe { GetSystemMetrics(SM_CXDOUBLECLK) / 2 }
                && (y - py).abs() <= unsafe { GetSystemMetrics(SM_CYDOUBLECLK) / 2 }
        });
        if double {
            self.press.set(None);
            if self.drag.take().is_some() {
                unsafe { KillTimer(self.hwnd, DRAG_TIMER) };
            }
            self.folded.set(!self.folded.get());
            self.layout();
        } else {
            self.press.set(Some((x, y, now)));
            if self.drag.take().is_some() {
                unsafe { KillTimer(self.hwnd, DRAG_TIMER) };
            }
            let mut cursor = POINT { x: 0, y: 0 };
            let rect = self.rect();
            if unsafe { GetCursorPos(&mut cursor) } != 0 {
                self.drag.set(Some(POINT {
                    x: cursor.x - rect.left,
                    y: cursor.y - rect.top,
                }));
                unsafe { SetTimer(self.hwnd, DRAG_TIMER, DRAG_POLL_MS, None) };
            }
        }
    }

    fn follow(&self) {
        let Some(offset) = self.drag.get() else {
            return;
        };
        let mut cursor = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut cursor) } == 0 {
            return;
        }
        let (x, y) = (cursor.x - offset.x, cursor.y - offset.y);
        let current = self.rect();
        // A held grip that did not move leaves the window alone.
        if (current.left, current.top) == (x, y) {
            return;
        }
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// Each timer tick while the grip is held: follow the cursor, and dock
    /// once the button is up.
    fn drag_tick(&self) {
        if self.drag.get().is_none()
            || (unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } as u16 & 0x8000) == 0
        {
            self.end_drag();
        } else {
            self.follow();
        }
    }

    /// Ends a drag, if any, and docks the bar.
    fn end_drag(&self) {
        self.down.set(false);
        if self.drag.take().is_some() {
            unsafe { KillTimer(self.hwnd, DRAG_TIMER) };
            self.layout();
        }
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        BAR.with_borrow_mut(|slot| *slot = Weak::new());
        let view = self.app_view.hwnd().0;
        let previous = VIEW_PROC.replace(0);
        if previous != 0 && unsafe { IsWindow(view) } != 0 {
            unsafe { SetWindowLongPtrW(view, GWLP_WNDPROC, previous) };
        }
        self.app_view.stop();
        if unsafe { IsWindow(self.hwnd) } != 0 {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }
}

/// The NSH view of the bar with the host's grip handling in front of it.
unsafe extern "system" fn view_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    // The shared root gives its view the keyboard on a press. A
    // non-activating panel on macOS never becomes key; here the press hands
    // the keyboard back to the window that had it.
    let press = matches!(
        message,
        WM_LBUTTONDOWN
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDOWN
            | WM_RBUTTONDBLCLK
            | WM_MBUTTONDOWN
            | WM_XBUTTONDOWN
    );
    let (focused, foreground) = if press {
        unsafe { (GetFocus(), GetForegroundWindow()) }
    } else {
        (std::ptr::null_mut(), std::ptr::null_mut())
    };
    let bar_hwnd = bar().map_or(std::ptr::null_mut(), |bar| bar.hwnd);
    let result = if matches!(
        message,
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_LBUTTONUP
    ) && let Some(bar) = bar()
        && bar.grip_press(message, lparam)
    {
        0
    } else {
        let previous = VIEW_PROC.get();
        if previous == 0 {
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        } else {
            unsafe {
                CallWindowProcW(
                    Some(std::mem::transmute::<isize, WindowProc>(previous)),
                    hwnd,
                    message,
                    wparam,
                    lparam,
                )
            }
        }
    };
    if press {
        if focused != hwnd && unsafe { GetFocus() } == hwnd {
            if !focused.is_null() && unsafe { IsWindow(focused) } != 0 {
                unsafe { SetFocus(focused) };
            } else {
                unsafe { SetFocus(std::ptr::null_mut()) };
            }
        }
        if !bar_hwnd.is_null()
            && foreground != bar_hwnd
            && !foreground.is_null()
            && unsafe { GetForegroundWindow() == bar_hwnd && IsWindow(foreground) != 0 }
        {
            unsafe { SetForegroundWindow(foreground) };
        }
    }
    result
}

unsafe extern "system" fn host_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_SIZE => {
            if let Some(bar) = bar() {
                if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
                    return 0;
                }
                let mut client: RECT = unsafe { std::mem::zeroed() };
                unsafe {
                    GetClientRect(hwnd, &mut client);
                    MoveWindow(
                        bar.app_view.hwnd().0,
                        0,
                        0,
                        client.right - client.left,
                        client.bottom - client.top,
                        1,
                    );
                }
            }
            0
        }
        WM_TIMER if wparam == DRAG_TIMER => {
            if let Some(bar) = bar() {
                bar.drag_tick();
            }
            0
        }
        // The bar keeps its place and its size in points at the new scale.
        WM_DPICHANGED => {
            if let Some(bar) = bar() {
                bar.layout();
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn register_host_class() {
    let class_name = wide(HOST_CLASS);
    let class = WNDCLASSW {
        // A frameless window has no system shadow of its own.
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(host_window_proc),
        hInstance: unsafe { GetModuleHandleW(std::ptr::null()) },
        lpszClassName: class_name.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&class) };
}

/// The screen point of a control the root reported, for native presses.
pub(super) fn press_point(shell: &Shell, key: &str) -> Option<(i32, i32)> {
    shell
        .taskbar
        .borrow()
        .as_ref()
        .map(Rc::clone)?
        .press_point(key)
}

/// The work area of the bar's monitor, in points.
pub(super) fn work_area_of(shell: &Shell) -> Option<cef::Rect> {
    let taskbar = shell.taskbar.borrow();
    let bar = taskbar.as_ref().map(Rc::clone)?;
    let work = work_area(bar.hwnd)?;
    let scale = bar.scale();
    let logical = |value: i32| (f64::from(value) / scale).round() as i32;
    Some(cef::Rect {
        x: logical(work.left),
        y: logical(work.top),
        width: logical(work.right - work.left),
        height: logical(work.bottom - work.top),
    })
}

pub(super) fn status(shell: &Shell) -> Option<Status> {
    let bar = shell.taskbar.borrow().as_ref().map(Rc::clone)?;
    let ex_style = unsafe { GetWindowLongPtrW(bar.hwnd, GWL_EXSTYLE) } as u32;
    let r = bar.rect();
    let scale = bar.scale();
    let logical = |value: i32| (f64::from(value) / scale).round() as i32;
    Some(Status {
        visible: unsafe { IsWindowVisible(bar.hwnd) } != 0,
        active: unsafe { GetForegroundWindow() } == bar.hwnd,
        topmost: ex_style & WS_EX_TOPMOST != 0,
        no_activate: ex_style & WS_EX_NOACTIVATE != 0,
        tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
        keyboard: {
            let focus = unsafe { GetFocus() };
            !focus.is_null() && (focus == bar.hwnd || unsafe { IsChild(bar.hwnd, focus) } != 0)
        },
        bounds: cef::Rect {
            x: logical(r.left),
            y: logical(r.top),
            width: logical(r.right - r.left),
            height: logical(r.bottom - r.top),
        },
        scale,
        items: bar
            .state
            .items
            .borrow()
            .iter()
            .map(|item| item.key.clone())
            .collect(),
        hidden: bar.state.hidden.borrow().len(),
        nsh_views: usize::from(unsafe { IsWindow(bar.app_view.hwnd().0) } != 0),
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
    let items = windows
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
    let fullscreen = windows.values().any(|surface| surface.fullscreen());
    let desk = windows
        .get(DESK)
        .map(|surface| surface.window.window_handle().0);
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
    if shell.taskbar.borrow().is_none()
        && let Some(bar) = Taskbar::new(snapshot.clone())
    {
        BAR.with_borrow_mut(|slot| *slot = Rc::downgrade(&bar));
        shell.taskbar.replace(Some(bar));
    }
    if let Some(taskbar) = shell.taskbar.borrow().as_ref().map(Rc::clone) {
        taskbar.update(snapshot, desk.unwrap_or(std::ptr::null_mut()));
    }
}

/// Keeps the bounds the root reported, for native presses and the grip.
pub(super) fn apply_layout(shell: &Shell, layout: TaskbarLayout) {
    if let Some(bar) = shell.taskbar.borrow().as_ref().map(Rc::clone) {
        bar.apply_layout(layout);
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
        .map(|bar| Rc::clone(&bar.state))
    {
        state
            .hidden
            .replace(visible.iter().map(Rc::downgrade).collect());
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
        .map(|bar| Rc::clone(&bar.state))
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
        .map(|bar| Rc::clone(&bar.state))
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
        .map(|bar| Rc::clone(&bar.state))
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
