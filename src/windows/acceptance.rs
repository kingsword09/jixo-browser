//! Drives the real Windows CEF windows for the isolated desktop acceptance.
use super::{Action, HOME, Shell, current};
use crate::windows::SMOKE_PASSED;
use cef::*;
use jixo_browser::{
    javascript::Outcome,
    modules::{BROWSER, DESK},
};
use std::{
    cell::{Cell, RefCell},
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    },
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
            MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
            MOUSEINPUT, SendInput, VK_LEFT, VK_LWIN, VK_SPACE,
        },
        WindowsAndMessaging::{
            EnumThreadWindows, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW,
            GetClientRect, GetForegroundWindow, GetPhysicalCursorPos, GetWindowLongPtrW,
            GetWindowRect, HTCAPTION, HTRIGHT, HWND_TOPMOST, IsChild, IsIconic, IsWindow,
            IsWindowVisible, IsZoomed, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW,
            SetCursorPos, SetWindowPos, WM_NCHITTEST, WS_MAXIMIZEBOX, WS_THICKFRAME,
            WindowFromPoint,
        },
    },
};

const ALPHA: &str = "alpha.demo.dweb";
const BETA: &str = "beta.demo.dweb";
const GAMMA: &str = "gamma.demo.dweb";
const DELTA: &str = "delta.demo.dweb";

fn native_click(x: i32, y: i32) -> bool {
    unsafe {
        if SetCursorPos(x, y) == 0 {
            return false;
        }
        let event = |flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let click = [
            event(MOUSEEVENTF_LEFTUP),
            event(MOUSEEVENTF_LEFTDOWN),
            event(MOUSEEVENTF_LEFTUP),
        ];
        let size = std::mem::size_of::<INPUT>() as i32;
        SendInput(click.len() as u32, click.as_ptr(), size) == click.len() as u32
    }
}

fn native_right_click(x: i32, y: i32) -> bool {
    unsafe {
        if SetCursorPos(x, y) == 0 {
            return false;
        }
        let event = |flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let click = [
            event(MOUSEEVENTF_RIGHTUP),
            event(MOUSEEVENTF_RIGHTDOWN),
            event(MOUSEEVENTF_RIGHTUP),
        ];
        let size = std::mem::size_of::<INPUT>() as i32;
        SendInput(click.len() as u32, click.as_ptr(), size) == click.len() as u32
    }
}

fn native_key(key: u16) -> bool {
    unsafe {
        let event = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let events = [event(0), event(KEYEVENTF_KEYUP)];
        let size = std::mem::size_of::<INPUT>() as i32;
        SendInput(events.len() as u32, events.as_ptr(), size) == events.len() as u32
    }
}

fn native_key_chord(modifier: u16, key: u16) -> u32 {
    unsafe {
        let event = |key, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let events = [
            event(modifier, 0),
            event(key, 0),
            event(key, KEYEVENTF_KEYUP),
            event(modifier, KEYEVENTF_KEYUP),
        ];
        let size = std::mem::size_of::<INPUT>() as i32;
        SendInput(events.len() as u32, events.as_ptr(), size)
    }
}

fn native_drag(x: i32, y: i32, target_x: i32, target_y: i32) -> bool {
    unsafe {
        if SetCursorPos(x, y) == 0 {
            return false;
        }
        let down = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: MOUSEEVENTF_LEFTDOWN,
                    ..Default::default()
                },
            },
        };
        if SendInput(1, &down, std::mem::size_of::<INPUT>() as i32) != 1 {
            return false;
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            for step in 1..=8 {
                let x = x + (target_x - x) * step / 8;
                let y = y + (target_y - y) * step / 8;
                SetCursorPos(x, y);
                std::thread::sleep(Duration::from_millis(20));
            }
            let up = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: MOUSEEVENTF_LEFTUP,
                        ..Default::default()
                    },
                },
            };
            SendInput(1, &up, std::mem::size_of::<INPUT>() as i32);
        });
        true
    }
}

fn frame_hit_test(hwnd: HWND, x: i32, y: i32) -> u32 {
    let point = ((y as u16 as u32) << 16) | x as u16 as u32;
    unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, point as i32 as isize) as u32 }
}

#[derive(Clone, Copy, Debug)]
struct SurfaceGeometry {
    window_x: i32,
    window_y: i32,
    window_width: i32,
    window_height: i32,
    view_x: i32,
    view_y: i32,
    view_width: i32,
    view_height: i32,
}

fn surface_geometry(shell: &Shell, key: &str) -> Option<SurfaceGeometry> {
    let surface = shell.surface_for(key)?;
    let window = surface.window.bounds_in_screen();
    let id = surface.selected.get()?;
    let view = shell.tab(id)?.view.bounds_in_screen();
    Some(SurfaceGeometry {
        window_x: window.x,
        window_y: window.y,
        window_width: window.width,
        window_height: window.height,
        view_x: view.x,
        view_y: view.y,
        view_width: view.width,
        view_height: view.height,
    })
}

fn monitor_work_area(hwnd: HWND) -> Option<RECT> {
    if hwnd.is_null() {
        return None;
    }
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info.rcWork)
    }
}

fn rect_matches_left_half_snap(rect: RECT, work_area: RECT) -> bool {
    const FRAME_TOLERANCE: u32 = 32;

    let midpoint = work_area.left + (work_area.right - work_area.left) / 2;
    rect.left.abs_diff(work_area.left) <= FRAME_TOLERANCE
        && rect.right.abs_diff(midpoint) <= FRAME_TOLERANCE
        && rect.top.abs_diff(work_area.top) <= FRAME_TOLERANCE
        && rect.bottom.abs_diff(work_area.bottom) <= FRAME_TOLERANCE
}

fn native_window_is_left_snapped(shell: &Shell, key: &str) -> bool {
    let Some(surface) = shell.surface_for(key) else {
        return false;
    };
    let hwnd: HWND = surface.window.window_handle().0.cast();
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    let has_rect = unsafe { GetWindowRect(hwnd, &mut rect) != 0 };
    has_rect
        && monitor_work_area(hwnd)
            .is_some_and(|work_area| rect_matches_left_half_snap(rect, work_area))
}

fn native_window_diagnostic(shell: &Shell, key: &str) -> String {
    let Some(surface) = shell.surface_for(key) else {
        return format!("surface={key:?} missing");
    };
    let hwnd: HWND = surface.window.window_handle().0.cast();
    if hwnd.is_null() {
        return format!(
            "surface={key:?} hwnd=null geometry={:?}",
            surface_geometry(shell, key)
        );
    }

    unsafe {
        let foreground = GetForegroundWindow();
        let foreground_root = if foreground.is_null() {
            std::ptr::null_mut()
        } else {
            GetAncestor(foreground, GA_ROOT)
        };
        let mut rect: RECT = std::mem::zeroed();
        let has_rect = GetWindowRect(hwnd, &mut rect) != 0;
        let work_area = monitor_work_area(hwnd);
        let left_half_snap = has_rect
            && work_area.is_some_and(|work_area| rect_matches_left_half_snap(rect, work_area));
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;

        format!(
            "surface={key:?} hwnd=0x{:X} foreground=0x{:X} foreground_root=0x{:X} target_foreground={} visible={} iconic={} zoomed={} rect={:?} rect_valid={} work_area={:?} left_half_snap={} style=0x{style:08X} ex_style=0x{ex_style:08X} thick_frame={} maximize_box={} geometry={:?}",
            hwnd as usize,
            foreground as usize,
            foreground_root as usize,
            foreground == hwnd || foreground_root == hwnd,
            IsWindowVisible(hwnd) != 0,
            IsIconic(hwnd) != 0,
            IsZoomed(hwnd) != 0,
            (rect.left, rect.top, rect.right, rect.bottom),
            has_rect,
            work_area.map(|area| (area.left, area.top, area.right, area.bottom)),
            left_half_snap,
            style & WS_THICKFRAME != 0,
            style & WS_MAXIMIZEBOX != 0,
            surface_geometry(shell, key),
        )
    }
}

fn native_window_is_foreground(shell: &Shell, key: &str) -> bool {
    let Some(surface) = shell.surface_for(key) else {
        return false;
    };
    let hwnd: HWND = surface.window.window_handle().0.cast();
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        let foreground = GetForegroundWindow();
        foreground == hwnd || (!foreground.is_null() && GetAncestor(foreground, GA_ROOT) == hwnd)
    }
}

fn titlebar_airspace_is_clear(shell: &Shell, key: &str) -> bool {
    let Some(surface) = shell.surface_for(key) else {
        return false;
    };
    let Some(geometry) = surface_geometry(shell, key) else {
        return false;
    };
    let titlebar_height = (jixo_browser::ui::model::WINDOWS_TITLEBAR_HEIGHT as f32
        * surface.window.scale())
    .round() as i32;
    geometry.view_x >= geometry.window_x
        && geometry.view_y >= geometry.window_y + titlebar_height
        && geometry.view_width > 0
        && geometry.view_height > 0
        && geometry.window_width > 0
        && geometry.window_height > titlebar_height
}

unsafe extern "system" fn find_popup_menu(hwnd: HWND, lparam: LPARAM) -> i32 {
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let mut class = [0u16; 32];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if len <= 0 {
        return 1;
    }
    let name = String::from_utf16_lossy(&class[..len as usize]);
    if name != "#32768" {
        return 1;
    }
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(hwnd, &mut rect) } != 0
        && rect.right > rect.left
        && rect.bottom > rect.top
    {
        unsafe {
            *(lparam as *mut Option<RECT>) = Some(rect);
        }
        return 0;
    }
    1
}

// `TrackPopupMenuEx` runs a modal loop on the UI thread, so a short-lived
// worker thread finds the `#32768` menu window owned by that thread and clicks
// its single close item with real pointer input.
fn click_open_popup_menu(ui_thread: u32) {
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let mut found: Option<RECT> = None;
            unsafe {
                EnumThreadWindows(
                    ui_thread,
                    Some(find_popup_menu),
                    std::ptr::from_mut(&mut found) as LPARAM,
                );
            }
            if let Some(rect) = found {
                std::thread::sleep(Duration::from_millis(30));
                let x = (rect.left + rect.right) / 2;
                let y = (rect.top + rect.bottom) / 2;
                let _ = native_click(x, y);
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    });
}

fn raise_test_window(shell: &Shell, key: &str) -> bool {
    let Some(surface) = shell.surface_for(key) else {
        return false;
    };
    unsafe {
        SetWindowPos(
            surface.window.window_handle().0.cast(),
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        ) != 0
    }
}

#[derive(Default)]
pub(super) struct Driver {
    stage: Cell<u8>,
    polls: Cell<u16>,
    pending: Cell<bool>,
    titlebar_icon_checked: Cell<bool>,
    titlebar_control_stage: Cell<u8>,
    titlebar_geometry: Cell<Option<SurfaceGeometry>>,
    snap_activation_requested_at: Cell<Option<Instant>>,
    snap_started_at: Cell<Option<Instant>>,
    snap_diagnostic_at: Cell<Option<Instant>>,
    pointer_settled_at: Cell<Option<Instant>>,
    reply: RefCell<Option<Outcome>>,
    log_path: RefCell<Option<PathBuf>>,
}

impl Driver {
    pub(super) fn report(&self, message: &str) {
        println!("{message}");
        if let Some(path) = self.log_path.borrow().as_ref()
            && let Ok(mut log) = OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = writeln!(log, "{message}");
        }
    }

    fn advance(&self) {
        self.stage.set(self.stage.get() + 1);
        self.polls.set(0);
        self.pending.set(false);
        self.reply.take();
    }

    fn evaluate(&self, shell: &Shell, key: &str, script: &str) -> Option<Outcome> {
        if let Some(result) = self.reply.take() {
            self.pending.set(false);
            return Some(result);
        }
        if self.pending.replace(true) {
            return None;
        }
        let Some(tab) = shell
            .surface_for(key)
            .and_then(|surface| surface.selected.get())
            .and_then(|id| shell.tab(id))
        else {
            self.pending.set(false);
            return None;
        };
        let Some(browser) = tab.view.browser() else {
            self.pending.set(false);
            return None;
        };
        self.report(&format!(
            "Windows acceptance submitted script evaluation for {key}"
        ));
        let key = key.to_owned();
        tab.scripts
            .evaluate(&browser, script, 5_000, move |result| {
                if let Some(shell) = current() {
                    shell.test.report(&format!(
                        "Windows acceptance script result for {key}: {result:?}"
                    ));
                    shell.test.reply.replace(Some(result));
                }
            });
        None
    }

    fn click_desktop_app(&self, shell: &Shell, id: &str) -> bool {
        let Some(result) = self.evaluate(
            shell,
            DESK,
            &format!(
                r##"(()=>{{
                    const item=document.querySelector('.grid a[data-app="{id}"]');
                    if(!item || item.hidden || !item.getClientRects().length) throw Error("Missing app");
                    const r=item.querySelector(".tile").getBoundingClientRect();
                    return [Math.floor(r.x+r.width/2),Math.floor(r.y+r.height/2),innerWidth,innerHeight];
                }})()"##
            ),
        ) else {
            return false;
        };
        match result {
            Ok(coords) => {
                let Some([x, y, width, height]) = serde_json::from_str::<[i32; 4]>(&coords).ok()
                else {
                    self.report(&format!(
                        "Windows acceptance could not resolve Desk app coordinates: {coords}"
                    ));
                    return false;
                };
                let Some(tab) = shell
                    .surface_for(DESK)
                    .and_then(|surface| surface.selected.get())
                    .and_then(|id| shell.tab(id))
                else {
                    self.report("Windows acceptance could not resolve the Desk browser view");
                    return false;
                };
                let Some(host) = tab.browser.host() else {
                    return false;
                };
                let hwnd: HWND = host.window_handle().0.cast();
                let mut client: RECT = unsafe { std::mem::zeroed() };
                if width <= 0
                    || height <= 0
                    || hwnd.is_null()
                    || unsafe { IsWindow(hwnd) == 0 }
                    || unsafe { GetClientRect(hwnd, &mut client) } == 0
                {
                    return false;
                }
                let mut point = POINT {
                    x: (f64::from(x) * f64::from(client.right - client.left) / f64::from(width))
                        .round() as i32,
                    y: (f64::from(y) * f64::from(client.bottom - client.top) / f64::from(height))
                        .round() as i32,
                };
                if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
                    return false;
                }
                let (screen_x, screen_y) = (point.x, point.y);
                let hit = unsafe { WindowFromPoint(point) };
                let hit_root = unsafe { GetAncestor(hit, GA_ROOT) };
                let mut hit_class = [0u16; 128];
                let hit_length =
                    unsafe { GetClassNameW(hit, hit_class.as_mut_ptr(), hit_class.len() as i32) };
                self.report(&format!(
                    "Windows Desk click geometry css={width}x{height} client={}x{} point={screen_x},{screen_y} window={:?} view={:?} expected={:?} hit_root={hit_root:?} hit={} foreground={:?}",
                    client.right - client.left, client.bottom - client.top,
                    tab.surface.window.bounds_in_screen(), tab.view.bounds_in_screen(),
                    tab.surface.window.window_handle().0, String::from_utf16_lossy(&hit_class[..hit_length.max(0) as usize]), unsafe { GetForegroundWindow() },
                ));
                if hit_root != tab.surface.window.window_handle().0
                    || (hit != hwnd && unsafe { IsChild(hwnd, hit) } == 0)
                    || unsafe { GetForegroundWindow() } != hit_root
                {
                    return false;
                }
                let native_clicked = native_click(screen_x, screen_y);
                if native_clicked {
                    // A foreground transition and the first web-renderer child
                    // placement can consume the initial click on remote desktops.
                    // A second real press keeps the test deterministic and the
                    // application-open route coalesces repeated requests.
                    std::thread::sleep(Duration::from_millis(100));
                    let _ = native_click(screen_x, screen_y);
                }
                let mut physical = POINT { x: 0, y: 0 };
                unsafe { GetPhysicalCursorPos(&mut physical) };
                self.report(&format!(
                    "Windows Desk physical cursor={},{}",
                    physical.x, physical.y
                ));
                if native_clicked {
                    self.report(&format!(
                        "Windows acceptance clicked the Desk app tile at {screen_x},{screen_y}"
                    ));
                } else {
                    self.report("Windows acceptance could not inject a Desk pointer click");
                }
                native_clicked
            }
            Err(error) => {
                self.report(&format!(
                    "Windows acceptance Desk evaluation failed: {error}"
                ));
                false
            }
        }
    }

    fn press_taskbar(&self, shell: &Shell, key: &str, close: bool) -> Option<bool> {
        self.press_taskbar_at(shell, key, close, super::taskbar::press_point(shell, key)?)
    }

    fn press_taskbar_at(
        &self,
        _shell: &Shell,
        key: &str,
        close: bool,
        (x, y): (i32, i32),
    ) -> Option<bool> {
        let ok = if close {
            let ui_thread = unsafe { GetCurrentThreadId() };
            if !native_right_click(x, y) {
                false
            } else {
                click_open_popup_menu(ui_thread);
                true
            }
        } else {
            native_click(x, y)
        };
        if ok {
            self.report(&format!(
                "Windows acceptance sent a native pointer click to the taskbar {key} {} control at ({x}, {y})",
                if close { "close" } else { "switch" }
            ));
        }
        Some(ok)
    }

    fn click_titlebar_icon(&self, shell: &Shell, key: &str) -> Option<bool> {
        let surface = shell.surface_for(key)?;
        let hwnd: HWND = surface.window.window_handle().0.cast();
        if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
            return Some(false);
        }
        let scale = surface.window.scale();
        let mut client: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
            return Some(false);
        }
        let mut point = POINT {
            x: (20.0 * scale).round() as i32,
            y: (20.0 * scale).round() as i32,
        };
        if point.x >= client.right || point.y >= client.bottom {
            return Some(false);
        }
        if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
            return Some(false);
        }
        if unsafe { WindowFromPoint(point) } != hwnd {
            return None;
        }
        let clicked = native_click(point.x, point.y);
        if clicked {
            self.report(&format!(
                "Windows acceptance sent a native pointer click to the {key} titlebar icon at ({}, {})",
                point.x, point.y
            ));
        }
        Some(clicked)
    }

    fn click_titlebar_control(&self, shell: &Shell, key: &str, from_right: f32) -> Option<bool> {
        let surface = shell.surface_for(key)?;
        let hwnd: HWND = surface.window.window_handle().0.cast();
        if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
            return Some(false);
        }
        let scale = surface.window.scale();
        let client = surface.window.client_size();
        if client.width <= 0 || client.height <= 0 {
            return Some(false);
        }
        let mut point = POINT {
            x: client.width - (from_right * scale).round() as i32,
            y: (20.0 * scale).round() as i32,
        };
        if unsafe { ClientToScreen(hwnd, &mut point) } == 0
            || unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) } != hwnd
        {
            return None;
        }
        Some(native_click(point.x, point.y))
    }

    fn ready(shell: &Shell, key: &str, title: &str) -> bool {
        shell
            .surface_for(key)
            .and_then(|surface| surface.selected.get().map(|id| (surface, id)))
            .and_then(|(surface, id)| shell.tab(id).map(|tab| (surface, tab)))
            .is_some_and(|(surface, tab)| {
                tab.title == title
                    && tab.view.is_visible() != 0
                    && tab
                        .view
                        .browser()
                        .is_some_and(|browser| browser.is_loading() == 0)
                    && surface.window.is_closed() == 0
            })
    }

    fn front(shell: &Shell, key: &str) -> bool {
        shell.active().is_some_and(|tab| tab.surface.key == key)
    }

    pub(super) fn step(&self, shell: &Shell) {
        if !shell.options.windows_test {
            return;
        }
        if self.stage.get() == u8::MAX {
            return;
        }
        if self.log_path.borrow().is_none() {
            let path = shell.options.data_dir.join("windows-acceptance.log");
            let _ = std::fs::write(&path, "Windows acceptance started\n");
            self.log_path.replace(Some(path));
        }
        let stage = self.stage.get();
        let mut advanced = false;
        match stage {
            0 if Self::ready(shell, DESK, "Jixo 桌面")
                && Self::front(shell, DESK)
                && shell.windows.borrow().len() == 1
                && shell.surface_for(DESK).is_some()
                && shell.taskbar.borrow().is_none() =>
            {
                if !raise_test_window(shell, DESK) {
                    self.fail("Could not raise the isolated Desk window for pointer testing");
                    return;
                }
                let result = self.evaluate(
                    shell,
                    DESK,
                    r##"(() => {
                        if(!isSecureContext || "updateTasks" in window ||
                           location.origin!=="https://desk.browser.dweb" ||
                           document.querySelectorAll(".grid a").length<4 ||
                           document.querySelector("nav,footer") ||
                           !Array.from(document.images).every(i=>i.complete && i.naturalWidth>0)) return false;
                        const field=document.querySelector("#filter");
                        const find=word=>{
                            field.value=word;
                            field.dispatchEvent(new Event("input"));
                            return [...document.querySelectorAll(".grid a:not([hidden])")].map(a=>a.dataset.app).join(",");
                        };
                        const result=find("笔记")==="alpha.demo.dweb" &&
                            find("BETA.DEMO")==="beta.demo.dweb" &&
                            !find("absent") && !document.querySelector("#empty").hidden;
                        find("");return result;
                    })()"##,
                );
                if let Some(Ok(value)) = result {
                    if value != "true" {
                        self.fail("Desk rendering or local search did not match the fixture");
                        return;
                    }
                    self.report(
                        "Windows Desk grid, bundled icons, search and one-window startup confirmed",
                    );
                    if shell.open(HOME).is_none() {
                        self.fail("Could not open the browser window");
                        return;
                    }
                    advanced = true;
                } else if result.is_some() {
                    self.fail("Desk renderer evaluation failed");
                    return;
                }
            }
            1 if Self::ready(shell, BROWSER, "Jixo Browser") && Self::front(shell, BROWSER) => {
                if !raise_test_window(shell, BROWSER) {
                    self.fail("Could not raise the isolated browser window for pointer testing");
                    return;
                }
                let Some(status) = super::taskbar::status(shell) else {
                    self.fail("The floating taskbar was not created");
                    return;
                };
                if !status.visible
                    || status.active
                    || status.keyboard
                    || !status.topmost
                    || !status.no_activate
                    || !status.tool_window
                    || status.items != [BROWSER]
                    || status.nsh_views != 1
                    || !(60..=72).contains(&status.bounds.width)
                    || status.bounds.height < 75
                {
                    self.fail(&format!("Unexpected Windows taskbar state: {}x{} (scale {:.2}), visible {}, active {}, keyboard {}, topmost {}, no-activate {}, items {:?}, views {}",
                        status.bounds.width, status.bounds.height, status.scale, status.visible, status.active,
                        status.keyboard, status.topmost, status.no_activate, status.items, status.nsh_views));
                    return;
                }
                self.report(
                    "Windows floating taskbar is topmost, non-activating and linked to the browser",
                );
                shell.navigate(&shell.options.url);
                advanced = true;
            }
            2 if Self::ready(shell, BROWSER, "Window fixture") && Self::front(shell, BROWSER) => {
                if !shell.focus_surface(DESK) {
                    self.fail("Could not return to Desk");
                    return;
                }
                advanced = true;
            }
            3 if Self::ready(shell, DESK, "Jixo 桌面") && Self::front(shell, DESK) => {
                if !raise_test_window(shell, DESK) {
                    self.fail("Could not raise Desk before opening its app tile");
                    return;
                }
                let desk = shell.surface_for(DESK).unwrap();
                let hwnd = desk.window.window_handle().0;
                // A background launch can leave the terminal in front even
                // after a focus request. Activate Desk with an actual press
                // on its empty titlebar before clicking into the renderer.
                if unsafe { GetForegroundWindow() } == hwnd {
                    advanced = self.click_desktop_app(shell, ALPHA);
                } else if self.polls.get().is_multiple_of(15) {
                    let mut point = POINT {
                        x: desk.window.client_size().width / 2,
                        y: (20.0 * desk.window.scale()).round() as i32,
                    };
                    if unsafe { ClientToScreen(hwnd, &mut point) } != 0
                        && unsafe { WindowFromPoint(point) } == hwnd
                        && native_click(point.x, point.y)
                    {
                        self.report("Windows acceptance pressed Desk titlebar to request focus");
                    }
                }
            }
            4 if Self::ready(shell, ALPHA, "拾光笔记")
                && Self::front(shell, ALPHA)
                && shell.windows.borrow().len() == 3 =>
            {
                if !raise_test_window(shell, ALPHA) {
                    self.fail("Could not raise the isolated app window");
                    return;
                }
                let Some(status) = super::taskbar::status(shell) else {
                    self.fail("The taskbar disappeared after opening an app");
                    return;
                };
                if status.items.len() != 2
                    || !status.items.iter().any(|key| key == BROWSER)
                    || !status.items.iter().any(|key| key == ALPHA)
                {
                    self.fail(&format!(
                        "The second app was not registered with the taskbar: {:?}",
                        status.items
                    ));
                    return;
                }
                self.report(
                    "Secondary app window registered with an independent live browser view",
                );
                if !shell.activate_app(BETA, false) {
                    self.fail("Could not open the second installed app");
                    return;
                }
                advanced = true;
            }
            5 if Self::ready(shell, BETA, "晴雨")
                && shell.windows.borrow().len() == 4
                && (self.titlebar_icon_checked.get() || Self::front(shell, BETA)) =>
            {
                if !self.titlebar_icon_checked.get() {
                    // Capture the Shell activity state before the native
                    // pointer click. The click may focus ALPHA afterwards.
                    if !raise_test_window(shell, ALPHA) {
                        self.fail("Could not raise ALPHA before titlebar icon testing");
                        return;
                    }
                    self.report(
                        "Windows acceptance BETA was the active shell surface before clicking the ALPHA titlebar icon",
                    );
                    match self.click_titlebar_icon(shell, ALPHA) {
                        Some(true) => {
                            self.titlebar_icon_checked.set(true);
                            self.titlebar_control_stage.set(1);
                        }
                        Some(false) => {
                            self.fail(
                                "Could not send a native click to the installed app titlebar icon",
                            );
                            return;
                        }
                        None => {}
                    }
                } else if self.titlebar_control_stage.get() == 1
                    && shell
                        .surface_for(ALPHA)
                        .is_some_and(|surface| surface.controls.settings_open())
                {
                    let Some(alpha) = shell.surface_for(ALPHA) else {
                        self.fail("ALPHA disappeared during keyboard settings activation");
                        return;
                    };
                    self.report(
                        "Windows acceptance titlebar icon opened settings only for its owning installed app surface",
                    );
                    let owner_open = alpha.controls.settings_open();
                    let beta_open = shell
                        .surface_for(BETA)
                        .is_some_and(|surface| surface.controls.settings_open());
                    if !owner_open || beta_open {
                        self.fail("Titlebar icon settings opened on the wrong surface");
                        return;
                    }
                    alpha.controls.toggle_settings(false);
                    alpha.controls.push_snapshot(shell, &alpha);
                    self.titlebar_control_stage.set(2);
                } else {
                    let Some(alpha) = shell.surface_for(ALPHA) else {
                        self.fail("ALPHA disappeared during titlebar keyboard testing");
                        return;
                    };
                    match self.titlebar_control_stage.get() {
                        0 => {}
                        1 => {}
                        2 if !alpha.controls.settings_open() => {
                            alpha.window.activate();
                            if native_key(VK_SPACE) {
                                self.report(
                                    "Windows acceptance sent a native Space key to the focused ALPHA titlebar icon",
                                );
                                self.titlebar_control_stage.set(3);
                            } else {
                                self.fail(
                                    "Could not inject keyboard activation for the titlebar icon",
                                );
                                return;
                            }
                        }
                        3 if alpha.controls.settings_open() => {
                            self.report(
                                "Windows acceptance keyboard-opened settings for the titlebar's owning app",
                            );
                            alpha.controls.toggle_settings(false);
                            alpha.controls.push_snapshot(shell, &alpha);
                            self.titlebar_control_stage.set(4);
                        }
                        4 if !alpha.controls.settings_open() => {
                            let hwnd: HWND = alpha.window.window_handle().0.cast();
                            let client = alpha.window.client_size();
                            let scale = alpha.window.scale();
                            let mut point = POINT {
                                x: client.width / 2,
                                y: (20.0 * scale).round() as i32,
                            };
                            if hwnd.is_null()
                                || client.width <= 0
                                || unsafe { ClientToScreen(hwnd, &mut point) } == 0
                            {
                                self.fail("Could not resolve the NSH titlebar drag point");
                                return;
                            }
                            let hit = frame_hit_test(hwnd, point.x, point.y);
                            if hit != HTCAPTION {
                                self.fail(&format!(
                                    "The NSH titlebar drag region returned hit-test code {hit}"
                                ));
                                return;
                            }
                            if !titlebar_airspace_is_clear(shell, ALPHA) {
                                self.fail("CEF viewport overlaps the NSH titlebar before drag");
                                return;
                            }
                            self.titlebar_geometry.set(surface_geometry(shell, ALPHA));
                            if native_drag(point.x, point.y, point.x - 128, point.y + 24) {
                                self.report(
                                    "Windows acceptance sent native pointer drag through the NSH titlebar drag region",
                                );
                                self.pointer_settled_at.set(Some(Instant::now()));
                                self.titlebar_control_stage.set(5);
                            } else {
                                self.fail("Could not start the native NSH titlebar drag");
                                return;
                            }
                        }
                        5 if self
                            .pointer_settled_at
                            .get()
                            .is_some_and(|at| at.elapsed() >= Duration::from_millis(500))
                            && self.titlebar_geometry.get().is_some_and(|before| {
                                surface_geometry(shell, ALPHA).is_some_and(|after| {
                                    (after.window_x != before.window_x
                                        || after.window_y != before.window_y)
                                        && titlebar_airspace_is_clear(shell, ALPHA)
                                })
                            }) =>
                        {
                            self.report(
                                "NSH titlebar drag moved the window and kept CEF below the titlebar",
                            );
                            let hwnd: HWND = alpha.window.window_handle().0.cast();
                            let bounds = alpha.window.bounds_in_screen();
                            let center_y = bounds.y + bounds.height / 2;
                            let edge = (bounds.x + bounds.width - 16..=bounds.x + bounds.width + 4)
                                .find(|x| frame_hit_test(hwnd, *x, center_y) == HTRIGHT);
                            let Some(edge_x) = edge else {
                                self.fail("Could not locate the NSH right resize border");
                                return;
                            };
                            self.titlebar_geometry.set(surface_geometry(shell, ALPHA));
                            if native_drag(edge_x, center_y, edge_x + 48, center_y) {
                                self.report(
                                    "Windows acceptance sent native pointer drag to the NSH right resize border",
                                );
                                self.pointer_settled_at.set(Some(Instant::now()));
                                self.titlebar_control_stage.set(6);
                            } else {
                                self.fail("Could not start the native NSH resize drag");
                                return;
                            }
                        }
                        6 if self
                            .pointer_settled_at
                            .get()
                            .is_some_and(|at| at.elapsed() >= Duration::from_millis(500))
                            && self.titlebar_geometry.get().is_some_and(|before| {
                                surface_geometry(shell, ALPHA).is_some_and(|after| {
                                    after.window_width > before.window_width
                                        && after.view_width > before.view_width
                                        && titlebar_airspace_is_clear(shell, ALPHA)
                                })
                            }) =>
                        {
                            self.report(
                                "NSH resize border changed the window and CEF viewport while preserving titlebar airspace",
                            );
                            let Some(before) = surface_geometry(shell, ALPHA) else {
                                self.fail("Could not capture ALPHA before the Windows snap test");
                                return;
                            };
                            self.titlebar_geometry.set(Some(before));
                            alpha.window.activate();
                            self.snap_activation_requested_at.set(Some(Instant::now()));
                            self.titlebar_control_stage.set(7);
                            self.report(
                                "Windows acceptance requested ALPHA activation before the native snap chord",
                            );
                        }
                        7 if native_window_is_foreground(shell, ALPHA) => {
                            self.report(&format!(
                                "Windows snap target became foreground before input: {}",
                                native_window_diagnostic(shell, ALPHA)
                            ));
                            let inserted_events = native_key_chord(VK_LWIN, VK_LEFT);
                            if inserted_events == 4 {
                                self.report(&format!(
                                    "Windows acceptance sent the native Win+Left snap chord (SendInput accepted {inserted_events}/4 events)"
                                ));
                                self.snap_started_at.set(Some(Instant::now()));
                                self.snap_diagnostic_at.set(None);
                                self.titlebar_control_stage.set(8);
                            } else {
                                self.fail(&format!(
                                    "Could not inject the Windows snap keyboard chord (SendInput accepted {inserted_events}/4 events); {}",
                                    native_window_diagnostic(shell, ALPHA)
                                ));
                                return;
                            }
                        }
                        7 if self
                            .snap_activation_requested_at
                            .get()
                            .is_some_and(|at| at.elapsed() >= Duration::from_secs(2)) =>
                        {
                            self.fail(&format!(
                                "ALPHA did not become the foreground window before snap input: {}",
                                native_window_diagnostic(shell, ALPHA)
                            ));
                            return;
                        }
                        6 if self.polls.get() == 60 => {
                            self.report(&format!(
                                "Windows resize diagnostic before={:?} after={:?} airspace={}",
                                self.titlebar_geometry.get(),
                                surface_geometry(shell, ALPHA),
                                titlebar_airspace_is_clear(shell, ALPHA)
                            ));
                        }
                        8 if self.titlebar_geometry.get().is_some()
                            && native_window_is_left_snapped(shell, ALPHA)
                            && titlebar_airspace_is_clear(shell, ALPHA) =>
                        {
                            self.report(&format!(
                                "Windows snap changed the native window and retained the CEF viewport below the titlebar: before={:?}, after={:?}, {}",
                                self.titlebar_geometry.get(),
                                surface_geometry(shell, ALPHA),
                                native_window_diagnostic(shell, ALPHA),
                            ));
                            self.report(
                                "NSH entered fullscreen from snapped ALPHA and retained CEF viewport geometry",
                            );
                            alpha.toggle_fullscreen();
                            self.titlebar_control_stage.set(9);
                        }
                        8 if self
                            .snap_diagnostic_at
                            .get()
                            .is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) =>
                        {
                            self.report(&format!(
                                "Windows snap still pending after {:?}: before={:?}, current={:?}, {}",
                                self.snap_started_at.get().map(|at| at.elapsed()),
                                self.titlebar_geometry.get(),
                                surface_geometry(shell, ALPHA),
                                native_window_diagnostic(shell, ALPHA),
                            ));
                            self.snap_diagnostic_at.set(Some(Instant::now()));
                        }
                        9 if alpha.window.is_fullscreen() != 0 => {
                            self.report("NSH entered fullscreen for the owning ALPHA window");
                            alpha.toggle_fullscreen();
                            self.titlebar_control_stage.set(10);
                        }
                        10 if alpha.window.is_fullscreen() == 0
                            && titlebar_airspace_is_clear(shell, ALPHA) =>
                        {
                            self.report(
                                "NSH exited fullscreen and restored the titlebar and CEF viewport",
                            );
                            match self.click_titlebar_control(shell, ALPHA, 69.0) {
                                Some(true) => {
                                    self.report(
                                        "Windows acceptance clicked the NSH maximize caption control",
                                    );
                                    self.titlebar_control_stage.set(11);
                                }
                                Some(false) => {
                                    self.fail("Could not click the NSH maximize caption control");
                                    return;
                                }
                                None => {}
                            }
                        }
                        11 if alpha.window.is_maximized() != 0 => {
                            self.report(
                                "Windows NSH maximize caption control maximized the owning window",
                            );
                            match self.click_titlebar_control(shell, ALPHA, 69.0) {
                                Some(true) => self.titlebar_control_stage.set(12),
                                Some(false) => {
                                    self.fail("Could not click the NSH restore caption control");
                                    return;
                                }
                                None => {}
                            }
                        }
                        12 if alpha.window.is_maximized() == 0 => {
                            match self.click_titlebar_control(shell, ALPHA, 115.0) {
                                Some(true) => {
                                    self.report(
                                        "Windows acceptance clicked the NSH minimize caption control",
                                    );
                                    self.titlebar_control_stage.set(13);
                                }
                                Some(false) => {
                                    self.fail("Could not click the NSH minimize caption control");
                                    return;
                                }
                                None => {}
                            }
                        }
                        13 if alpha.window.is_minimized() != 0 => {
                            self.report(
                                "Windows NSH minimize caption control minimized the owning window",
                            );
                            match self.press_taskbar(shell, ALPHA, false) {
                                Some(true) => self.titlebar_control_stage.set(14),
                                Some(false) => {
                                    self.fail(
                                        "Could not restore ALPHA after the titlebar minimize test",
                                    );
                                    return;
                                }
                                None => {}
                            }
                        }
                        14 if alpha.window.is_minimized() == 0 && Self::front(shell, ALPHA) => {
                            self.report(
                                "Windows acceptance restored the titlebar-minimized window through its native taskbar entry",
                            );
                            if !shell.activate_app(GAMMA, false) {
                                self.fail("Could not open the third installed app");
                                return;
                            }
                            advanced = true;
                        }
                        _ => {}
                    }
                }
            }
            6 if Self::ready(shell, GAMMA, "蒲公英")
                && Self::front(shell, GAMMA)
                && shell.windows.borrow().len() == 5 =>
            {
                if !shell.activate_app(DELTA, false) {
                    self.fail("Could not open the fourth installed app");
                    return;
                }
                advanced = true;
            }
            7 if Self::ready(shell, DELTA, "远山")
                && Self::front(shell, DELTA)
                && shell.windows.borrow().len() == 6 =>
            {
                if let Some(point) = super::taskbar::press_point(shell, BROWSER) {
                    let Some(status) = super::taskbar::status(shell) else {
                        self.fail("The taskbar disappeared while opening app windows");
                        return;
                    };
                    let work = super::taskbar::work_area_of(shell);
                    self.report(&format!(
                        "Taskbar bounds={:?}, work_area={:?}, scale={:.2}, app entries={}",
                        status.bounds,
                        work,
                        status.scale,
                        status.items.len()
                    ));
                    let inside_work = work.as_ref().is_some_and(|area| {
                        status.bounds.x >= area.x
                            && status.bounds.y >= area.y
                            && status.bounds.x + status.bounds.width <= area.x + area.width
                            && status.bounds.y + status.bounds.height <= area.y + area.height
                    });
                    if status.items != [BROWSER, ALPHA, BETA, GAMMA, DELTA]
                        || !(60..=72).contains(&status.bounds.width)
                        || !inside_work
                        || status.active
                        || status.keyboard
                    {
                        self.fail(&format!(
                            "Five taskbar entries did not fit within the work area: items {:?}, bounds {:?}, work {:?}",
                            status.items, status.bounds, work
                        ));
                        return;
                    }
                    self.report(
                        "Taskbar showed five independent app windows within a bounded native switcher",
                    );
                    self.report("WINDOW_TEST_SINGLE_INSTANCE");
                    if !native_click(point.0, point.1) {
                        self.fail("Could not send a native click to the browser taskbar entry");
                        return;
                    }
                    self.report(&format!(
                        "Windows acceptance sent a native pointer click to the taskbar {BROWSER} switch control at ({}, {})",
                        point.0, point.1
                    ));
                    advanced = true;
                }
            }
            8 if Self::ready(shell, BROWSER, "Window fixture")
                && Self::front(shell, BROWSER)
                && shell
                    .surface_for(ALPHA)
                    .is_some_and(|surface| surface.window.is_visible() != 0) =>
            {
                match self.press_taskbar(shell, DESK, false) {
                    Some(true) => advanced = true,
                    Some(false) => {
                        self.fail("Could not send a native click to the Desk taskbar control");
                        return;
                    }
                    None => {}
                }
            }
            9 if Self::front(shell, DESK)
                && shell
                    .surface_for(BROWSER)
                    .is_some_and(|surface| surface.window.is_visible() == 0)
                && [ALPHA, BETA, GAMMA, DELTA].iter().all(|key| {
                    shell
                        .surface_for(key)
                        .is_some_and(|surface| surface.window.is_visible() == 0)
                }) =>
            {
                let Some(status) = super::taskbar::status(shell) else {
                    self.fail("The taskbar disappeared while Desk was showing");
                    return;
                };
                if status.hidden != 5 || !status.visible {
                    self.fail(&format!(
                        "Workspace hide state was incomplete, hidden {}",
                        status.hidden
                    ));
                    return;
                }
                self.report("Taskbar Desk control hid all five app windows without closing them");
                match self.press_taskbar(shell, DESK, false) {
                    Some(true) => advanced = true,
                    Some(false) => {
                        self.fail("Could not send a native click to the Desk restore control");
                        return;
                    }
                    None => {}
                }
            }
            10 if Self::front(shell, BROWSER)
                && [BROWSER, ALPHA, BETA, GAMMA, DELTA].iter().all(|key| {
                    shell
                        .surface_for(key)
                        .is_some_and(|surface| surface.window.is_visible() != 0)
                }) =>
            {
                self.report(
                    "Taskbar restored the original browser workspace and retained all five app windows",
                );
                if !shell.focus_surface(ALPHA) {
                    self.fail("Could not focus the installed app window");
                    return;
                }
                shell.perform(Action::Minimize);
                advanced = true;
            }
            11 if shell
                .surface_for(ALPHA)
                .is_some_and(|surface| surface.window.is_minimized() != 0) =>
            {
                match self.press_taskbar(shell, ALPHA, false) {
                    Some(true) => advanced = true,
                    Some(false) => {
                        self.fail("Could not click the taskbar entry to restore the minimized app");
                        return;
                    }
                    None => {}
                }
            }
            12 if Self::front(shell, ALPHA)
                && shell.surface_for(ALPHA).is_some_and(|surface| {
                    surface.window.is_visible() != 0 && surface.window.is_minimized() == 0
                }) =>
            {
                match self.press_taskbar(shell, ALPHA, true) {
                    Some(true) => {
                        self.report("Taskbar restored a minimized application window");
                        advanced = true;
                    }
                    Some(false) => {
                        self.fail("Could not open the taskbar close menu for the app window");
                        return;
                    }
                    None => {}
                }
            }
            13 if shell.surface_for(ALPHA).is_none()
                && shell
                    .surface_for(DELTA)
                    .is_some_and(|surface| surface.window.is_visible() != 0) =>
            {
                self.report(
                    "Closing the app retired its taskbar entry and preserved the other windows",
                );
                if !raise_test_window(shell, DELTA) {
                    self.fail("Could not raise DELTA before native close-button testing");
                    return;
                }
                match self.click_titlebar_control(shell, DELTA, 23.0) {
                    Some(true) => {
                        self.report(
                            "Windows acceptance clicked the NSH close caption control for DELTA",
                        );
                        advanced = true;
                    }
                    Some(false) => {
                        self.fail("Could not click the NSH close caption control for DELTA");
                        return;
                    }
                    None => {}
                }
            }
            14 if shell.surface_for(DELTA).is_none()
                && shell
                    .surface_for(GAMMA)
                    .is_some_and(|surface| surface.window.is_visible() != 0) =>
            {
                self.report("Windows NSH close caption request completed CEF lifecycle approval");
                if !raise_test_window(shell, GAMMA) {
                    self.fail("Could not raise GAMMA before native close-button testing");
                    return;
                }
                match self.click_titlebar_control(shell, GAMMA, 23.0) {
                    Some(true) => {
                        self.report(
                            "Windows acceptance clicked the NSH close caption control for GAMMA",
                        );
                        advanced = true;
                    }
                    Some(false) => {
                        self.fail("Could not click the NSH close caption control for GAMMA");
                        return;
                    }
                    None => {}
                }
            }
            15 if shell.surface_for(GAMMA).is_none() => {
                self.report("Windows NSH close caption request completed CEF lifecycle approval");
                if Self::front(shell, DESK) {
                    advanced = true;
                } else if !shell.focus_surface(DESK) {
                    self.fail("Could not focus Desk before its native close-button test");
                    return;
                }
            }
            16 if shell.surface_for(DESK).is_some_and(|desk| {
                desk.window.is_closed() == 0 && desk.window.is_visible() != 0
            }) =>
            {
                if !Self::front(shell, DESK) {
                    if !shell.focus_surface(DESK) || !raise_test_window(shell, DESK) {
                        self.fail("Could not activate Desk before native close-button testing");
                        return;
                    }
                    return;
                }
                if !raise_test_window(shell, DESK) {
                    self.fail("Could not raise Desk before native close-button testing");
                    return;
                }
                match self.click_titlebar_control(shell, DESK, 23.0) {
                    Some(true) => {
                        self.report(
                            "Windows acceptance clicked the NSH close caption control for Desk",
                        );
                        advanced = true;
                    }
                    Some(false) => {
                        self.fail("Could not click the NSH close caption control for Desk");
                        return;
                    }
                    None => {}
                }
            }
            17 if shell.surface_for(DESK).is_none() => {
                self.report(
                    "Closing Desk restored the remaining browser workspace and removed the taskbar",
                );
                advanced = true;
            }
            18 if super::taskbar::status(shell).is_none()
                && Self::ready(shell, BROWSER, "Window fixture")
                && Self::front(shell, BROWSER) =>
            {
                self.report(
                    "Closing Desk restored the remaining browser workspace and removed the taskbar",
                );
                self.report("Windows acceptance passed");
                self.stage.set(u8::MAX);
                SMOKE_PASSED.set(true);
                Action::Quit.later();
                return;
            }
            _ => {}
        }
        if advanced {
            self.advance();
        } else {
            let polls = self.polls.get() + 1;
            self.polls.set(polls);
            if polls > 120 {
                if stage == 5 && self.titlebar_control_stage.get() == 8 {
                    self.report(&format!(
                        "Windows snap final failure state after {:?}: before={:?}, current={:?}, {}",
                        self.snap_started_at.get().map(|at| at.elapsed()),
                        self.titlebar_geometry.get(),
                        surface_geometry(shell, ALPHA),
                        native_window_diagnostic(shell, ALPHA),
                    ));
                }
                let active = shell
                    .active()
                    .map(|tab| (tab.surface.key.clone(), tab.title));
                self.fail(&format!(
                    "Windows acceptance stage {stage} timed out, active {active:?}, windows {:?}",
                    shell.windows.borrow().keys().collect::<Vec<_>>()
                ));
                self.report(&format!(
                    "Windows tabs {:?}",
                    shell
                        .tabs
                        .borrow()
                        .entries()
                        .iter()
                        .map(|(id, tab)| (
                            *id,
                            tab.surface.key.clone(),
                            tab.address.clone(),
                            tab.title.clone(),
                            tab.view.is_visible()
                        ))
                        .collect::<Vec<_>>()
                ));
                return;
            }
        }
        post_delayed_task(
            ThreadId::UI,
            Some(&mut super::command_task(Action::Test)),
            75,
        );
    }

    fn fail(&self, message: &str) {
        self.report(&format!("Windows acceptance failed: {message}"));
        Action::Quit.later();
    }
}

pub(super) fn shutdown_complete(options: &super::LaunchOptions) {
    if options.windows_test {
        let path = options.data_dir.join("windows-acceptance.log");
        if let Ok(mut log) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(log, "CEF shutdown completed");
        }
    }
}

#[cfg(test)]
mod snap_geometry_tests {
    use super::{RECT, rect_matches_left_half_snap};

    fn work_area() -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: 2880,
            bottom: 1746,
        }
    }

    #[test]
    fn accepts_left_half_snap_with_invisible_resize_frame() {
        let snapped = RECT {
            left: -8,
            top: 0,
            right: 1448,
            bottom: 1754,
        };
        assert!(rect_matches_left_half_snap(snapped, work_area()));
    }

    #[test]
    fn rejects_an_unsnapped_narrow_window() {
        let unsnapped = RECT {
            left: 64,
            top: 216,
            right: 1205,
            bottom: 1001,
        };
        assert!(!rect_matches_left_half_snap(unsnapped, work_area()));
    }

    #[test]
    fn rejects_a_right_half_snap() {
        let right_half = RECT {
            left: 1432,
            top: 0,
            right: 2888,
            bottom: 1754,
        };
        assert!(!rect_matches_left_half_snap(right_half, work_area()));
    }

    #[test]
    fn rejects_a_window_that_does_not_cover_the_work_area_height() {
        let short = RECT {
            left: -8,
            top: 80,
            right: 1448,
            bottom: 1674,
        };
        assert!(!rect_matches_left_half_snap(short, work_area()));
    }
}
