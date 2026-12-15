use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use cef::*;
use fde2e_browser::{LaunchOptions, MAC_CEF_API_HASH, SMOKE_TITLE};
use objc2::{
    DefinedClass, define_class, extern_methods, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::{NSApplication, NSEvent};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    ptr,
    rc::Rc,
};

thread_local! {
    static BROWSERS: RefCell<Vec<Browser>> = const { RefCell::new(Vec::new()) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static SMOKE_PASSED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
struct ApplicationState {
    sending_event: Cell<Bool>,
}

define_class! {
    #[unsafe(super(NSApplication))]
    #[ivars = ApplicationState]
    struct DesktopApplication;

    impl DesktopApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            let previous = self.ivars().sending_event.replace(Bool::YES);
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            self.ivars().sending_event.set(previous);
        }

        #[unsafe(method(terminate:))]
        fn terminate(&self, _sender: &AnyObject) {
            let browsers = BROWSERS.with(|active| active.borrow().clone());
            for browser in browsers {
                if let Some(host) = browser.host() {
                    host.close_browser(0);
                }
            }
        }
    }

    unsafe impl CrAppControlProtocol for DesktopApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        fn _set_handling_send_event(&self, active: Bool) {
            self.ivars().sending_event.set(active);
        }
    }

    unsafe impl CrAppProtocol for DesktopApplication {
        #[unsafe(method(isHandlingSendEvent))]
        fn _is_handling_send_event(&self) -> Bool {
            self.ivars().sending_event.get()
        }
    }

    unsafe impl CefAppProtocol for DesktopApplication {}
}

impl DesktopApplication {
    extern_methods! {
        #[unsafe(method(sharedApplication))]
        fn shared_application() -> Retained<Self>;
    }
}

wrap_app! {
    struct DesktopApp {
        options: Rc<LaunchOptions>,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            if self.options.smoke && let Some(command_line) = command_line {
                // The local acceptance profile must never request access to a user's keychain.
                command_line.append_switch(Some(&CefString::from("use-mock-keychain")));
                command_line.append_switch(Some(&CefString::from("disable-background-networking")));
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(DesktopProcess::new(Rc::clone(&self.options)))
        }
    }
}

wrap_browser_process_handler! {
    struct DesktopProcess {
        options: Rc<LaunchOptions>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let mut client = DesktopClient::new(self.options.smoke);
            let mut view_delegate = ContentView::new();
            let Some(view) = browser_view_create(
                Some(&mut client),
                Some(&CefString::from(self.options.url.as_str())),
                Some(&BrowserSettings::default()),
                None,
                None,
                Some(&mut view_delegate),
            ) else {
                FAILED.set(true);
                quit_message_loop();
                return;
            };

            if window_create_top_level(Some(&mut DesktopWindow::new(view))).is_none() {
                FAILED.set(true);
                close_browsers();
            }
        }
    }
}

wrap_browser_view_delegate! {
    struct ContentView {}

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_window_delegate! {
    struct DesktopWindow {
        content: BrowserView,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1100, height: 740 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(window) = window {
                window.add_child_view(Some(&mut View::from(&self.content)));
                window.set_title(Some(&CefString::from("Fde2e Browser")));
                window.show();
                self.content.request_focus();
            }
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            self.content.browser().and_then(|browser| browser.host())
                .map_or(1, |host| host.try_close_browser())
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_client! {
    struct DesktopClient {
        smoke: bool,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(WindowLifetime::new())
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(PageDisplay::new(self.smoke))
        }
    }
}

wrap_life_span_handler! {
    struct WindowLifetime;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                BROWSERS.with(|active| active.borrow_mut().push(browser.clone()));
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                BROWSERS.with(|active| {
                    active.borrow_mut().retain(|item| item.identifier() != browser.identifier());
                });
                if BROWSERS.with(|active| active.borrow().is_empty()) {
                    quit_message_loop();
                }
            }
        }
    }
}

wrap_display_handler! {
    struct PageDisplay {
        smoke: bool,
    }

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let Some(browser) = browser else { return };
            if let Some(view) = browser_view_get_for_browser(Some(browser))
                && let Some(window) = view.window()
            {
                window.set_title(title);
            }
            if self.smoke && title.is_some_and(|title| title.to_string() == SMOKE_TITLE) {
                SMOKE_PASSED.set(true);
                if let Some(host) = browser.host() {
                    println!("CEF renderer confirmed JavaScript and animation frames");
                    host.close_browser(0);
                }
            }
        }
    }
}

fn close_browsers() {
    let browsers = BROWSERS.with(|active| active.borrow().clone());
    if browsers.is_empty() {
        quit_message_loop();
    }
    for browser in browsers {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    }
}

pub fn run() -> Result<(), String> {
    let options = Rc::new(LaunchOptions::parse(std::env::args().skip(1))?);
    if options.smoke {
        std::fs::create_dir(&options.data_dir)
            .map_err(|e| format!("Acceptance requires a fresh profile directory: {e}"))?;
    }
    std::fs::create_dir_all(options.data_dir.join("Default"))
        .map_err(|error| format!("Cannot create the profile directory: {error}"))?;
    let api = unsafe { sys::cef_api_hash(sys::CEF_API_VERSION_LAST, 0) };
    if api.is_null() || unsafe { CStr::from_ptr(api) }.to_bytes() != MAC_CEF_API_HASH {
        return Err("The bundled CEF framework has an incompatible macOS ABI.".into());
    }
    let _application = DesktopApplication::shared_application();
    let args = cef::args::Args::new();
    let settings = Settings {
        command_line_args_disabled: 1,
        root_cache_path: CefString::from(options.data_dir.to_string_lossy().as_ref()),
        cache_path: CefString::from(options.data_dir.join("Default").to_string_lossy().as_ref()),
        ..Settings::default()
    };
    let mut app = DesktopApp::new(Rc::clone(&options));

    if initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        ptr::null_mut(),
    ) == 0
    {
        return Err("CEF initialization failed.".into());
    }

    run_message_loop();
    drop(app);
    shutdown();
    if FAILED.get() || (options.smoke && !SMOKE_PASSED.get()) {
        return Err("The browser closed before completing acceptance.".into());
    }
    println!("CEF shutdown completed");
    Ok(())
}
