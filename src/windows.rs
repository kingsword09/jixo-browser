//! NSH owns the visible desktop windows. The Windows host pumps CEF on the
//! same UI thread and presents each browser in its native viewport.
use crate::engine::cef::diagnostics;
use cef::*;
use jixo_browser::{
    LaunchOptions, SMOKE_TITLE,
    engine::cef::pump::{ExternalMessagePump, PumpAction},
    modules,
};
use serde_json::json;
use std::{
    cell::Cell,
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    ptr,
    rc::Rc,
    sync::{
        OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HWND, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0},
    System::LibraryLoader::GetModuleHandleW,
    System::Threading::{
        CreateMutexW, GetCurrentProcess, GetCurrentThreadId, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, ReleaseMutex,
        WaitForSingleObject,
    },
    UI::HiDpi::{
        AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        GetAwarenessFromDpiAwarenessContext, GetDpiAwarenessContextForProcess,
        GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext, SetThreadDpiAwarenessContext,
    },
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GWL_EXSTYLE,
        GetMessageW, GetWindowLongPtrW, HWND_MESSAGE, IsWindowVisible, KillTimer, MSG,
        PostMessageW, PostQuitMessage, RegisterClassW, SW_RESTORE, SetForegroundWindow, SetTimer,
        ShowWindow, TranslateMessage, WM_APP, WM_QUIT, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW,
    },
};

#[path = "windows/shell.rs"]
mod shell;

thread_local! {
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static BROWSERS: Cell<usize> = const { Cell::new(0) };
    static SMOKE_PASSED: Cell<bool> = const { Cell::new(false) };
    static RETIRED_NSH_HOSTS: std::cell::RefCell<Vec<HWND>> = const { std::cell::RefCell::new(Vec::new()) };
    static DEFERRED_NSH_HOSTS: std::cell::RefCell<Vec<HWND>> = const { std::cell::RefCell::new(Vec::new()) };
    static LOOP_STOP_SCHEDULED: Cell<bool> = const { Cell::new(false) };
}

const PUMP_CLASS: &str = "JixoCefPumpWindow";
const WM_CEF_PUMP: u32 = WM_APP + 1;
const WM_CEF_SCHEDULE: u32 = WM_APP + 2;
const WM_CEF_CANCEL: u32 = WM_APP + 3;
const WM_CEF_FINALIZE: u32 = WM_APP + 4;
const WM_CEF_DISPOSE_NSH_HOST: u32 = WM_APP + 5;
const PUMP_TIMER_ID: usize = 1;

static PUMP: OnceLock<ExternalMessagePump> = OnceLock::new();
static PUMP_THREAD: OnceLock<u32> = OnceLock::new();
static PUMP_HWND: AtomicUsize = AtomicUsize::new(0);
static PUMP_WORK_COUNT: AtomicU64 = AtomicU64::new(0);
static PUMP_SCHEDULE_COUNT: AtomicU64 = AtomicU64::new(0);
static PAINT_COUNT: AtomicU64 = AtomicU64::new(0);

fn pump() -> &'static ExternalMessagePump {
    PUMP.get_or_init(ExternalMessagePump::new)
}

fn run_pump_work(from_timer: bool) {
    let traced = diagnostics::sample(&PUMP_WORK_COUNT);
    if pump().begin_work(from_timer) {
        if traced {
            diagnostics::record("pump.work.begin", json!({"timer": from_timer}));
        }
        do_message_loop_work();
        let action = pump().end_work();
        if traced {
            diagnostics::record("pump.work.end", json!({"next": format!("{action:?}")}));
        }
        apply_pump_action(action);
        if action == PumpAction::Noop {
            let heartbeat = pump().schedule_heartbeat();
            if traced {
                diagnostics::record(
                    "pump.heartbeat",
                    json!({"action": format!("{heartbeat:?}")}),
                );
            }
            apply_pump_action(heartbeat);
        }
    } else if traced {
        diagnostics::record("pump.work.skipped", json!({"timer": from_timer}));
    }
}

unsafe extern "system" fn pump_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_CEF_PUMP => {
            unsafe { KillTimer(hwnd, PUMP_TIMER_ID) };
            run_pump_work(false);
            0
        }
        WM_TIMER if wparam == PUMP_TIMER_ID => {
            unsafe { KillTimer(hwnd, PUMP_TIMER_ID) };
            run_pump_work(true);
            0
        }
        WM_CEF_SCHEDULE => {
            if pump().is_active() {
                let delay_ms = (wparam.clamp(1, u32::MAX as usize)) as u32;
                unsafe { SetTimer(hwnd, PUMP_TIMER_ID, delay_ms, None) };
            }
            0
        }
        WM_CEF_CANCEL => {
            unsafe { KillTimer(hwnd, PUMP_TIMER_ID) };
            0
        }
        WM_CEF_FINALIZE => {
            finalize_message_loop_shutdown();
            0
        }
        WM_CEF_DISPOSE_NSH_HOST => {
            let hosts = RETIRED_NSH_HOSTS.with_borrow_mut(std::mem::take);
            let disposed = destroy_nsh_hosts(hosts);
            diagnostics::record(
                "native.nsh_hidden_host.disposed_immediate",
                json!({"count": disposed}),
            );
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn initialize_pump_window() -> Result<(), String> {
    let thread_id = unsafe { GetCurrentThreadId() };
    let _ = PUMP_THREAD.set(thread_id);
    let class_name = wide_null(PUMP_CLASS);
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(pump_window_proc),
        hInstance: instance,
        lpszClassName: class_name.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassW(&class) };
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return Err(format!(
            "Cannot create the Windows CEF message-pump window, error {}.",
            unsafe { GetLastError() }
        ));
    }
    PUMP_HWND.store(hwnd as usize, Ordering::Release);
    Ok(())
}

fn shutdown_pump_window() {
    let raw = PUMP_HWND.swap(0, Ordering::AcqRel);
    if raw != 0 {
        let hwnd = raw as HWND;
        unsafe {
            KillTimer(hwnd, PUMP_TIMER_ID);
            DestroyWindow(hwnd);
        }
    }
}

fn apply_pump_action(action: PumpAction) {
    let raw = PUMP_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    let hwnd = raw as HWND;
    let on_main_thread = PUMP_THREAD
        .get()
        .is_some_and(|&tid| tid == unsafe { GetCurrentThreadId() });
    match action {
        PumpAction::Noop => {}
        PumpAction::CancelAll => {
            if on_main_thread {
                unsafe { KillTimer(hwnd, PUMP_TIMER_ID) };
            } else {
                unsafe { PostMessageW(hwnd, WM_CEF_CANCEL, 0, 0) };
            }
        }
        PumpAction::DispatchImmediate => unsafe {
            PostMessageW(hwnd, WM_CEF_PUMP, 0, 0);
        },
        PumpAction::ScheduleTimer(delay) => {
            let delay_ms = delay.as_millis().clamp(1, u32::MAX as u128) as u32;
            if on_main_thread {
                unsafe { SetTimer(hwnd, PUMP_TIMER_ID, delay_ms, None) };
            } else {
                unsafe { PostMessageW(hwnd, WM_CEF_SCHEDULE, delay_ms as usize, 0) };
            }
        }
    }
}

fn schedule_pump_work(delay_ms: i64) {
    let action = pump().schedule(delay_ms);
    if diagnostics::sample(&PUMP_SCHEDULE_COUNT) {
        diagnostics::record(
            "pump.schedule",
            json!({"delay_ms": delay_ms, "action": format!("{action:?}"), "hwnd": PUMP_HWND.load(Ordering::Acquire)}),
        );
    }
    apply_pump_action(action);
}

pub(crate) fn stop_message_loop() {
    if LOOP_STOP_SCHEDULED.replace(true) {
        return;
    }
    shell::stop_nsh_for_exit();
    let _ = pump().stop();
    apply_pump_action(PumpAction::CancelAll);
    let raw = PUMP_HWND.load(Ordering::Acquire);
    if raw != 0 && unsafe { PostMessageW(raw as HWND, WM_CEF_FINALIZE, 0, 0) } != 0 {
        return;
    }
    finalize_message_loop_shutdown();
}

fn finalize_message_loop_shutdown() {
    let retired = RETIRED_NSH_HOSTS.with_borrow_mut(std::mem::take);
    let deferred = DEFERRED_NSH_HOSTS.with_borrow_mut(std::mem::take);
    let destroyed_nsh_hosts = destroy_nsh_hosts(retired) + destroy_nsh_hosts(deferred);
    diagnostics::record(
        "native.nsh_hidden_hosts.disposed",
        json!({"count": destroyed_nsh_hosts}),
    );
    unsafe { PostQuitMessage(0) };
}

pub(crate) fn schedule_nsh_host_destruction(hwnd: HWND) {
    if !hwnd.is_null() {
        RETIRED_NSH_HOSTS.with_borrow_mut(|hosts| hosts.push(hwnd));
        let raw = PUMP_HWND.load(Ordering::Acquire);
        if raw != 0 {
            unsafe { PostMessageW(raw as HWND, WM_CEF_DISPOSE_NSH_HOST, 0, 0) };
        }
        diagnostics::record("native.nsh_hidden_host.retired", json!({}));
    }
}

pub(crate) fn defer_nsh_host_destruction(hwnd: HWND) {
    if !hwnd.is_null() {
        DEFERRED_NSH_HOSTS.with_borrow_mut(|hosts| hosts.push(hwnd));
        diagnostics::record("native.nsh_hidden_host.deferred", json!({}));
    }
}

fn destroy_nsh_hosts(hosts: Vec<HWND>) -> usize {
    let mut destroyed = 0;
    for hwnd in hosts {
        if !hwnd.is_null()
            && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) } != 0
            && unsafe { DestroyWindow(hwnd) } != 0
        {
            destroyed += 1;
        }
    }
    destroyed
}

fn run_message_loop() {
    diagnostics::record("native.loop.begin", json!({}));
    let mut message = unsafe { std::mem::zeroed::<MSG>() };
    loop {
        let result = unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) };
        if result <= 0 || message.message == WM_QUIT {
            break;
        }
        if shell::translate_accelerator(&message) {
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            let traced =
                matches!(message.message, 0x000F | 0x800B) && diagnostics::sample(&PAINT_COUNT);
            if traced {
                diagnostics::record(
                    "native.paint.dispatch.begin",
                    json!({"hwnd": message.hwnd as usize, "message": message.message}),
                );
            }
            DispatchMessageW(&message);
            if traced {
                diagnostics::record(
                    "native.paint.dispatch.end",
                    json!({"hwnd": message.hwnd as usize, "message": message.message}),
                );
            }
        }
    }
    diagnostics::record("native.loop.end", json!({}));
}

pub fn run() -> Result<std::process::ExitCode, String> {
    let args = cef::args::Args::new();
    let arguments = std::env::args().skip(1).collect();
    run_with_arguments(args, std::ptr::null_mut(), arguments)
        .map(|code| std::process::ExitCode::from(code as u8))
}

fn run_with_arguments(
    args: cef::args::Args,
    sandbox_info: *mut std::ffi::c_void,
    arguments: Vec<String>,
) -> Result<i32, String> {
    let (
        process_dpi_request_succeeded,
        process_dpi_last_error,
        process_dpi_level,
        process_is_per_monitor_v2,
        thread_dpi_request_succeeded,
        thread_dpi_last_error,
        thread_dpi_level,
        thread_is_per_monitor_v2,
    ) = unsafe {
        let process_enabled =
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0;
        let process_last_error = if process_enabled { 0 } else { GetLastError() };
        let process_context = GetDpiAwarenessContextForProcess(GetCurrentProcess());
        let process_awareness = GetAwarenessFromDpiAwarenessContext(process_context);
        let process_per_monitor_v2 = AreDpiAwarenessContextsEqual(
            process_context,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ) != 0;
        let previous_thread_context =
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let thread_enabled = !previous_thread_context.is_null();
        let thread_last_error = if thread_enabled { 0 } else { GetLastError() };
        let thread_context = GetThreadDpiAwarenessContext();
        let thread_awareness = GetAwarenessFromDpiAwarenessContext(thread_context);
        let thread_per_monitor_v2 = AreDpiAwarenessContextsEqual(
            thread_context,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ) != 0;
        (
            process_enabled,
            process_last_error,
            process_awareness,
            process_per_monitor_v2,
            thread_enabled,
            thread_last_error,
            thread_awareness,
            thread_per_monitor_v2,
        )
    };
    // CEF re-launches this executable for renderer and utility processes.
    // Establish DPI awareness before dispatch because CEF may set its own
    // awareness context while initializing a browser or subprocess process.
    // Subprocesses must still be dispatched before taking the instance lock.
    let subprocess = arguments
        .iter()
        .any(|argument| argument.starts_with("--type="));
    if subprocess {
        let process_code =
            cef::execute_process(Some(args.as_main_args()), None, sandbox_info.cast());
        if process_code >= 0 {
            let code = u8::try_from(process_code).unwrap_or(1);
            return Ok(i32::from(code));
        }
    }
    let auto_deelevated = arguments
        .iter()
        .any(|argument| argument == "--do-not-de-elevate");

    if subprocess {
        return Err(format!(
            "CEF subprocess dispatch failed for arguments {arguments:?}."
        ));
    }
    let mut options = LaunchOptions::parse(user_arguments(arguments.clone()))?;
    if let Some(command) = &options.management {
        println!("{}", command.run(&options.catalog_dir())?);
        return Ok(0);
    }
    let Some(_instance_guard) = SingleInstance::acquire(&arguments)? else {
        return Ok(0);
    };
    // A second ordinary launch must reach the application mutex before CEF
    // initializes. CEF can otherwise fail its own process startup first and
    // prevent us from activating the already-running browser window.
    let process_code = cef::execute_process(Some(args.as_main_args()), None, sandbox_info.cast());
    if process_code >= 0 {
        let code = u8::try_from(process_code).unwrap_or(1);
        return Ok(i32::from(code));
    }
    if options.smoke {
        let create = if auto_deelevated {
            std::fs::create_dir_all(&options.data_dir)
        } else {
            std::fs::create_dir(&options.data_dir)
        };
        create
            .map_err(|error| format!("Acceptance requires a fresh profile directory: {error}"))?;
    }
    options.discover_apps()?;
    let options = Rc::new(options);
    let cache_dir = options
        .profile
        .cache_dir(&options.data_dir)
        .ok_or("A persistent launch profile is required.")?;
    std::fs::create_dir_all(&cache_dir)
        .map_err(|error| format!("Cannot create the profile directory: {error}"))?;
    diagnostics::initialize(&options.data_dir);
    diagnostics::record(
        "windows.dpi.awareness",
        json!({
            "process_request_succeeded": process_dpi_request_succeeded,
            "process_effective_awareness": process_dpi_level,
            "process_effective_per_monitor_v2": process_is_per_monitor_v2,
            "process_last_error": process_dpi_last_error,
            "thread_request_succeeded": thread_dpi_request_succeeded,
            "thread_effective_awareness": thread_dpi_level,
            "thread_effective_per_monitor_v2": thread_is_per_monitor_v2,
            "thread_last_error": thread_dpi_last_error,
        }),
    );
    diagnostics::record(
        "startup.options",
        json!({"url": diagnostics::safe_url(options.start_url()), "smoke": options.smoke, "windows_test": options.windows_test, "auto_deelevated": auto_deelevated}),
    );

    let api_hash = unsafe { cef::sys::cef_api_hash(cef::sys::CEF_API_VERSION_LAST, 0) };
    if api_hash.is_null() {
        return Err("The Windows CEF runtime did not provide an API hash.".into());
    }
    let hash = unsafe { std::ffi::CStr::from_ptr(api_hash) }.to_bytes();
    if hash != jixo_browser::WINDOWS_CEF_API_HASH {
        return Err("The bundled CEF runtime has an incompatible Windows ABI.".into());
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let application_dir = executable
        .parent()
        .ok_or("Windows executable has no parent directory.")?;
    let resources = application_dir;
    let locales = application_dir.join("locales");
    let settings = Settings {
        no_sandbox: i32::from(sandbox_info.is_null()),
        external_message_pump: 1,
        resources_dir_path: CefString::from(resources.to_string_lossy().as_ref()),
        locales_dir_path: CefString::from(locales.to_string_lossy().as_ref()),
        root_cache_path: CefString::from(options.data_dir.to_string_lossy().as_ref()),
        cache_path: CefString::from(cache_dir.to_string_lossy().as_ref()),
        ..Settings::default()
    };
    let ole = unsafe { windows_sys::Win32::System::Ole::OleInitialize(ptr::null()) };
    if ole < 0 {
        return Err(format!("OleInitialize failed with HRESULT 0x{ole:08x}."));
    }
    if let Err(error) = initialize_pump_window() {
        unsafe { windows_sys::Win32::System::Ole::OleUninitialize() };
        return Err(error);
    }
    let mut app = DesktopApp::new(Rc::clone(&options));
    diagnostics::record(
        "cef.initialize.begin",
        json!({"external_pump": settings.external_message_pump, "sandbox": !sandbox_info.is_null()}),
    );
    if cef::initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        sandbox_info.cast(),
    ) == 0
    {
        // CEF may request a browser-process restart while acquiring the
        // profile lock. Match the native CEF entry-point contract and return
        // its requested exit code to the process that launched this copy.
        let code = cef::get_exit_code();
        diagnostics::record("cef.initialize.exit", json!({"code": code}));
        eprintln!("CEF initialization requested process exit {code}");
        shutdown_pump_window();
        unsafe { windows_sys::Win32::System::Ole::OleUninitialize() };
        return Ok(code);
    }

    diagnostics::record("cef.initialize.end", json!({}));
    schedule_pump_work(0);
    run_message_loop();
    shell::release();
    do_message_loop_work();
    cef::shutdown();
    shutdown_pump_window();
    unsafe { windows_sys::Win32::System::Ole::OleUninitialize() };
    if FAILED.get() || shell::failed() || (options.smoke && !SMOKE_PASSED.get()) {
        return Err("The browser window failed during startup.".into());
    }
    shell::acceptance_shutdown_complete(&options);
    println!("CEF shutdown completed");
    Ok(0)
}

const INSTANCE_MUTEX: &str = "Local\\JixoBrowser.Windows.x64.SingleInstance";

struct SingleInstance {
    handle: windows_sys::Win32::Foundation::HANDLE,
    owns_mutex: bool,
}

impl SingleInstance {
    fn acquire(arguments: &[String]) -> Result<Option<Self>, String> {
        let wide_name = wide_null(INSTANCE_MUTEX);
        let handle = unsafe { CreateMutexW(std::ptr::null(), 1, wide_name.as_ptr()) };
        if handle.is_null() {
            return Err(format!(
                "Cannot create the browser instance mutex, Windows error {}.",
                unsafe { GetLastError() }
            ));
        }
        if unsafe { GetLastError() } != windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS {
            return Ok(Some(Self {
                handle,
                owns_mutex: true,
            }));
        }

        // CEF's first GUI process may return an auto-deelevation exit code and
        // immediately relaunch this entry point with this switch. Give its
        // parent a brief handoff window to release the mutex before treating
        // the relaunch as a second user launch.
        let relaunch = arguments
            .iter()
            .any(|argument| argument == "--do-not-de-elevate");
        if relaunch {
            let result = unsafe { WaitForSingleObject(handle, 10_000) };
            if result == WAIT_OBJECT_0 || result == WAIT_ABANDONED {
                return Ok(Some(Self {
                    handle,
                    owns_mutex: true,
                }));
            }
        }

        unsafe { CloseHandle(handle) };
        activate_running_instance();
        Ok(None)
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            if self.owns_mutex {
                ReleaseMutex(self.handle);
            }
            CloseHandle(self.handle);
        }
    }
}

fn wide_null(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(Some(0)).collect()
}

struct ExistingWindowSearch {
    executable: Vec<u16>,
}

unsafe extern "system" fn find_running_browser_window(hwnd: HWND, parameter: LPARAM) -> i32 {
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    if unsafe { IsWindowVisible(hwnd) } == 0
        || ex_style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
    {
        return 1;
    }
    let search = unsafe { &*(parameter as *const ExistingWindowSearch) };
    let mut process_id = 0;
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            hwnd,
            &mut process_id,
        );
    }
    if process_id == 0 {
        return 1;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return 1;
    }
    let mut image = vec![0u16; 32_768];
    let mut length = image.len() as u32;
    let success =
        unsafe { QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut length) };
    unsafe { CloseHandle(process) };
    let matches_executable = success != 0
        && String::from_utf16_lossy(&image[..length as usize])
            .eq_ignore_ascii_case(&String::from_utf16_lossy(&search.executable));
    if !matches_executable {
        return 1;
    }
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
    0
}

fn activate_running_instance() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let search = ExistingWindowSearch {
        executable: executable.as_os_str().encode_wide().collect(),
    };
    unsafe {
        EnumWindows(
            Some(find_running_browser_window),
            &search as *const ExistingWindowSearch as LPARAM,
        );
    }
}

/// Called by CEF's official Windows GUI bootstrap after it has prepared the
/// sandbox and loaded the matching CEF runtime.
///
/// # Safety
///
/// The official CEF bootstrap must provide the process instance and a null or
/// valid sandbox-info pointer that remains alive for this process.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunWinMain(
    _instance: windows_sys::Win32::Foundation::HINSTANCE,
    _command_line: *mut u16,
    _show_command: i32,
    sandbox_info: *mut std::ffi::c_void,
    _version_info: *const std::ffi::c_void,
) -> i32 {
    // The GUI bootstrap invokes this function from the application's own
    // process, so Rust's Windows argument decoder sees the complete command
    // line, including arguments preserved across CEF elevation restarts.
    let arguments = std::env::args().skip(1).collect();
    let args = cef::args::Args::new();
    match run_with_arguments(args, sandbox_info, arguments) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Jixo Browser: {error}");
            1
        }
    }
}

fn user_arguments(arguments: Vec<String>) -> impl Iterator<Item = String> {
    arguments.into_iter().filter(|argument| {
        !matches!(
            argument.as_str(),
            "--no-sandbox"
                | "--disable-gpu"
                // The official bootstrap adds this Chromium process switch
                // while preparing a sandboxed browser process.
                | "--disable-background-networking"
                | "--host-resolver-rules"
                | "--do-not-de-elevate"
                | "--disable-signin-promo-on-avatar-pill-for-testing"
        ) && !argument.starts_with("--lang=")
            && !argument.starts_with("--browser-subprocess-path=")
            && !argument.starts_with("--host-resolver-rules=")
            && !argument.starts_with("--resources-dir-path=")
            && !argument.starts_with("--locales-dir-path=")
            && !argument.starts_with("--disable-features=")
    })
}

#[cfg(test)]
mod tests {
    use super::user_arguments;

    #[test]
    fn strips_bootstrap_switches_and_preserves_browser_arguments() {
        let arguments = user_arguments(vec![
            "--disable-background-networking".into(),
            "--lang=en-US".into(),
            "--url=https://example.org/".into(),
            "--profile=work".into(),
        ])
        .collect::<Vec<_>>();
        assert_eq!(arguments, ["--url=https://example.org/", "--profile=work"]);
    }
}

wrap_app! {
    struct DesktopApp { options: Rc<LaunchOptions> }
    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            if let Some(command_line) = command_line {
                if self.options.smoke {
                    command_line
                        .append_switch(Some(&CefString::from("disable-background-networking")));
                    command_line.append_switch_with_value(
                        Some(&CefString::from("host-resolver-rules")),
                        Some(&CefString::from("MAP * ~NOTFOUND, EXCLUDE 127.0.0.1")),
                    );
                }
                if std::env::var_os("JIXO_CEF_DISABLE_GPU").is_some() {
                    command_line.append_switch(Some(&CefString::from("disable-gpu")));
                }
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(DesktopProcess::new(Rc::clone(&self.options)))
        }
    }
}

wrap_browser_process_handler! {
    struct DesktopProcess { options: Rc<LaunchOptions> }
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            diagnostics::record("cef.context.initialized", json!({}));
            let created = shell::create(Rc::clone(&self.options));
            diagnostics::record("shell.create.result", json!({"created": created}));
            if !created {
                FAILED.set(true);
                stop_message_loop();
            }
        }

        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            schedule_pump_work(delay_ms);
        }
    }
}

wrap_client! {
    struct DesktopClient { library: std::sync::Arc<jixo_browser::library::Library> }
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(WindowLifetime::new()) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(PageDisplay::new()) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(shell::Visits::new()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(shell::WebDownloads::new()) }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(shell::LocalNavigation::new(std::sync::Arc::clone(&self.library)))
        }
    }
}

wrap_life_span_handler! {
    struct WindowLifetime;
    impl LifeSpanHandler {
        fn on_before_popup(
            &self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _popup_id: i32,
            target: Option<&CefString>, _name: Option<&CefString>,
            _disposition: WindowOpenDisposition, gesture: i32,
            _features: Option<&PopupFeatures>, window: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>,
            _extra: Option<&mut Option<DictionaryValue>>, _access: Option<&mut i32>,
        ) -> i32 {
            let (Some(shell), Some(browser)) = (shell::current(), browser) else { return 0 };
            let url = target.map(ToString::to_string).unwrap_or_default();
            if shell.intercept_app(
                browser.identifier(), &url, gesture != 0 && frame.is_some_and(|f| f.is_main() != 0),
            ) { return 1; }
            if let (Some(tab),Some(info))=(shell.tab(browser.identifier()),window) {
                let viewport=tab.surface.controls.viewport_bounds(&tab.surface);
                *info=WindowInfo::default().set_as_child(tab.surface.container_handle(),&Rect{x:0,y:0,width:viewport.width.max(1),height:viewport.height.max(1)});
                info.runtime_style=RuntimeStyle::ALLOY;
                if let Some(client)=client { *client=Some(DesktopClient::new(std::sync::Arc::clone(&tab.session.library))); }
                shell.pending_popups.borrow_mut().push_back(shell::PendingPopup{surface_key:tab.surface.key.clone(),session:std::rc::Rc::clone(&tab.session),address:url});
            }
            0
        }
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let count = BROWSERS.get().saturating_add(1);
            BROWSERS.set(count);
            diagnostics::load(
                "browser.created",
                browser.as_deref(),
                None,
                json!({"open_browser_count": count}),
            );
            if let (Some(shell),Some(browser))=(shell::current(),browser)
                && !shell.creating_sync.get()
                && shell.tab(browser.identifier()).is_none()
                && let Some(popup)=shell.pending_popups.borrow_mut().pop_front() {
                shell::Action::AttachPopup{browser:browser.clone(),surface_key:popup.surface_key,session:popup.session,address:popup.address}.later();
            }
        }
        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            if let (Some(shell), Some(browser)) = (shell::current(), browser) {
                let id = browser.identifier();
                if shell.tab(id).is_some_and(|tab| tab.surface.closing.get() == Some(id)) {
                    if shell.tab(id).is_some_and(|tab| tab.view.is_attached() == 0) {
                        shell::Action::CloseDetached(id).later();
                        return 1;
                    }
                } else if shell.tab(id).is_some() {
                    shell::Action::Detach(id).later();
                    return 1;
                }
            }
            0
        }
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            let count = BROWSERS.get().saturating_sub(1);
            BROWSERS.set(count);
            diagnostics::load(
                "browser.before_close",
                _browser.as_deref(),
                None,
                json!({"open_browser_count": count}),
            );
            if count == 0 { stop_message_loop(); }
        }
    }
}

wrap_display_handler! {
    struct PageDisplay;
    impl DisplayHandler {
        fn on_console_message(&self, browser: Option<&mut Browser>, level: LogSeverity, message: Option<&CefString>, source: Option<&CefString>, line: i32) -> i32 {
            diagnostics::load("page.console", browser.as_deref(), None, json!({"level": format!("{level:?}"), "source": source.map(|source| diagnostics::safe_url(&source.to_string())), "line": line, "message_chars": message.map(|message| message.to_string().chars().count())}));
            0
        }
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_none_or(|f| f.is_main() == 0) { return; }
            if let (Some(shell), Some(browser), Some(url)) = (shell::current(), browser, url)
                && let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                let url = url.to_string();
                let address = tab.session.library.page(&url).map_or(url, |p| p.address().to_owned());
                if tab.address != address {
                    tab.address = address;
                    tab.bookmarked = tab.surface.key == modules::BROWSER
                        && tab.session.library.bookmarked(&tab.address).unwrap_or(false);
                    tab.scripts.new_document();
                    shell::Action::Refresh(browser.identifier()).later();
                }
            }
        }
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            diagnostics::load("page.title", browser.as_deref(), None, json!({"has_title": title.is_some()}));
            let (Some(shell), Some(browser), Some(title)) = (shell::current(), browser, title) else { return };
            let title = title.to_string();
            if let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                tab.title = title.clone();
                if !tab.session.profile.is_private()
                    && let Err(error) = tab.session.library.update_title(&tab.address, &title) {
                    eprintln!("Cannot update history title: {error}");
                }
                shell::Action::Refresh(browser.identifier()).later();
            }
            if shell.options.smoke && title == SMOKE_TITLE {
                SMOKE_PASSED.set(true);
                shell::Action::Quit.later();
            }
        }
    }
}
