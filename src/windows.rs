//! Initial Windows host. CEF owns the top-level HWND and view hierarchy while
//! Windows-specific shell integrations are added behind this module.
use cef::*;
use fde2e_browser::{LaunchOptions, SMOKE_TITLE, modules};
use std::{cell::Cell, ffi::OsStr, os::windows::ffi::OsStrExt, rc::Rc};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HWND, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0},
    System::Threading::{
        CreateMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        ReleaseMutex, WaitForSingleObject,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW, SW_RESTORE, SetForegroundWindow, ShowWindow,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    },
};

#[path = "windows/shell.rs"]
mod shell;

thread_local! {
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static BROWSERS: Cell<usize> = const { Cell::new(0) };
    static SMOKE_PASSED: Cell<bool> = const { Cell::new(false) };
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
    // CEF re-launches this executable for renderer and utility processes.
    // They must be dispatched before taking the browser's single-instance lock.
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

    let api_hash = unsafe { cef::sys::cef_api_hash(cef::sys::CEF_API_VERSION_LAST, 0) };
    if api_hash.is_null() {
        return Err("The Windows CEF runtime did not provide an API hash.".into());
    }
    let hash = unsafe { std::ffi::CStr::from_ptr(api_hash) }.to_bytes();
    if hash != fde2e_browser::WINDOWS_CEF_API_HASH {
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
        resources_dir_path: CefString::from(resources.to_string_lossy().as_ref()),
        locales_dir_path: CefString::from(locales.to_string_lossy().as_ref()),
        root_cache_path: CefString::from(options.data_dir.to_string_lossy().as_ref()),
        cache_path: CefString::from(cache_dir.to_string_lossy().as_ref()),
        ..Settings::default()
    };
    let mut app = DesktopApp::new(Rc::clone(&options));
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
        eprintln!("CEF initialization requested process exit {code}");
        return Ok(code);
    }

    cef::run_message_loop();
    shell::release();
    cef::shutdown();
    if FAILED.get() || shell::failed() || (options.smoke && !SMOKE_PASSED.get()) {
        return Err("The browser window failed during startup.".into());
    }
    shell::acceptance_shutdown_complete(&options);
    println!("CEF shutdown completed");
    Ok(0)
}

const INSTANCE_MUTEX: &str = "Local\\Fde2eBrowser.Windows.x64.SingleInstance";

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
    if ex_style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 {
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
            eprintln!("Fde2e Browser: {error}");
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
                if std::env::var_os("FDE2E_CEF_DISABLE_GPU").is_some() {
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
            if !shell::create(Rc::clone(&self.options)) {
                FAILED.set(true);
                cef::quit_message_loop();
            }
        }
    }
}

wrap_client! {
    struct DesktopClient { library: std::sync::Arc<fde2e_browser::library::Library> }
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

wrap_browser_view_delegate! {
    struct HostBrowserViewDelegate {}
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
        fn delegate_for_popup_browser_view(
            &self,
            _view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            _is_devtools: i32,
        ) -> Option<BrowserViewDelegate> { Some(HostBrowserViewDelegate::new()) }
        fn on_popup_browser_view_created(
            &self,
            parent: Option<&mut BrowserView>,
            popup: Option<&mut BrowserView>,
            is_devtools: i32,
        ) -> i32 {
            if is_devtools == 0
                && let (Some(shell), Some(view)) = (shell::current(), popup)
                && let Some(opener) = parent.and_then(|view| view.browser())
                && let Some(tab) = shell.tab(opener.identifier())
            {
                return i32::from(shell.attach(view, "", tab.session, tab.surface).is_some());
            }
            0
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
            _features: Option<&PopupFeatures>, _window: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>,
            _extra: Option<&mut Option<DictionaryValue>>, _access: Option<&mut i32>,
        ) -> i32 {
            let (Some(shell), Some(browser)) = (shell::current(), browser) else { return 0 };
            let url = target.map(ToString::to_string).unwrap_or_default();
            i32::from(shell.intercept_app(
                browser.identifier(), &url, gesture != 0 && frame.is_some_and(|f| f.is_main() != 0),
            ))
        }
        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            BROWSERS.set(BROWSERS.get().saturating_add(1));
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
            if count == 0 { quit_message_loop(); }
        }
    }
}

wrap_display_handler! {
    struct PageDisplay;
    impl DisplayHandler {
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

wrap_window_delegate! {
    struct DesktopWindow { key: String, options: Option<Rc<LaunchOptions>> }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1100, height: 740 }
        }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 430, height: 300 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let mut window = window;
            if let Some(options) = &self.options
                && window.as_deref_mut().and_then(|window| shell::Shell::setup(window, Rc::clone(options))).is_none()
            {
                FAILED.set(true);
                quit_message_loop();
            } else if let Some(window) = window
                && let Some(shell) = shell::current()
                && let Some(surface) = shell::Surface::new(&self.key, window)
            {
                surface.previous.set(shell.tabs.borrow().active());
                shell.windows.borrow_mut().insert(self.key.clone(), surface);
            }
        }

        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            shell::current().map_or(1, |shell| shell.can_close_in(&self.key))
        }
        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            if let Some(shell) = shell::current() { shell.window_gone(&self.key); }
        }
        fn on_accelerator(&self, _window: Option<&mut Window>, command_id: i32) -> i32 {
            if let Some(shell) = shell::current() {
                shell.accelerator(command_id);
                1
            } else { 0 }
        }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
    }
}
