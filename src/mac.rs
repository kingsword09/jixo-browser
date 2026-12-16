mod shell;

use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use cef::*;
use fde2e_browser::{LaunchOptions, MAC_CEF_API_HASH};
use objc2::{
    DefinedClass, define_class, extern_methods, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::{NSApplication, NSEvent};
use std::{cell::Cell, ffi::CStr, ptr, rc::Rc};

thread_local! {
    static BROWSERS: Cell<usize> = const { Cell::new(0) };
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
            if !shell::handle_shortcut(event) {
                let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            }
            self.ivars().sending_event.set(previous);
        }

        #[unsafe(method(fde2eTask:))]
        fn task(&self, sender: &objc2_app_kit::NSButton) {
            shell::taskbar_button(sender.tag(), false);
        }

        #[unsafe(method(fde2eCloseTask:))]
        fn close_task(&self, sender: &objc2_app_kit::NSMenuItem) {
            shell::taskbar_button(sender.tag(), true);
        }

        #[unsafe(method(fde2eSettings:))]
        fn settings(&self, sender: &objc2_app_kit::NSButton) {
            shell::app_settings(sender.tag());
        }

        #[unsafe(method(fde2eMinimize:))]
        fn minimize(&self, sender: &objc2_app_kit::NSButton) {
            if let Some(window)=sender.window(){
                shell::minimize_window(window.windowNumber());
            }
        }

        #[unsafe(method(terminate:))]
        fn terminate(&self, _sender: Option<&AnyObject>) {
            shell::close_window();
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
                command_line.append_switch_with_value(Some(&CefString::from("host-resolver-rules")),Some(&CefString::from("MAP * ~NOTFOUND, EXCLUDE 127.0.0.1")));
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
            if !shell::create(Rc::clone(&self.options)) {
                FAILED.set(true);
                quit_message_loop();
            }
        }
    }
}

pub fn run() -> Result<(), String> {
    let mut options = LaunchOptions::parse(std::env::args().skip(1))?;
    if let Some(command) = &options.management {
        println!("{}", command.run(&options.catalog_dir())?);
        return Ok(());
    }
    if options.smoke {
        std::fs::create_dir(&options.data_dir)
            .map_err(|e| format!("Acceptance requires a fresh profile directory: {e}"))?;
    }
    options.discover_apps()?;
    let options = Rc::new(options);
    let cache_dir = options
        .profile
        .cache_dir(&options.data_dir)
        .ok_or("A persistent launch profile is required.")?;
    std::fs::create_dir_all(&cache_dir)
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
        cache_path: CefString::from(cache_dir.to_string_lossy().as_ref()),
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
    shell::release();
    drop(app);
    shutdown();
    if FAILED.get() || (options.smoke && !SMOKE_PASSED.get()) {
        return Err("The browser closed before completing acceptance.".into());
    }
    println!("CEF shutdown completed");
    Ok(())
}
