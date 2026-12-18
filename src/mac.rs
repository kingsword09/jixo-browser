mod shell;

use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use cef::*;
use dispatch2::DispatchQueue;
use fde2e_browser::{
    LaunchOptions, MAC_CEF_API_HASH,
    engine::cef::pump::{ExternalMessagePump, PumpAction},
};
use objc2::{
    DefinedClass, MainThreadMarker, define_class, extern_methods, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType,
};
use objc2_foundation::{NSPoint, NSRunLoop, NSRunLoopCommonModes, NSTimer};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    ptr,
    rc::Rc,
    sync::OnceLock,
    time::Duration,
};

static PUMP: OnceLock<ExternalMessagePump> = OnceLock::new();

fn pump() -> &'static ExternalMessagePump {
    PUMP.get_or_init(ExternalMessagePump::new)
}

thread_local! {
    static BROWSERS: Cell<usize> = const { Cell::new(0) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static SMOKE_PASSED: Cell<bool> = const { Cell::new(false) };
    static PUMP_TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    static PUMP_HEARTBEAT: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    static LOOP_STOPPED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) static ACCOUNTED_BROWSERS: OnceLock<std::sync::Mutex<std::collections::HashSet<i32>>> =
    OnceLock::new();

pub(crate) fn stop_message_loop() {
    if LOOP_STOPPED.replace(true) {
        return;
    }
    apply_pump_action_main(pump().stop());
    stop_pump_heartbeat();
    let app = DesktopApplication::shared_application();
    app.stop(None);
    // Post a benign application-defined event so `NSApplication::run` wakes
    // immediately from its event wait instead of stalling until the next input.
    if let Some(event) = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        0,
        0,
        0,
    ) {
        app.postEvent_atStart(&event, true);
    }
}

pub(crate) fn schedule_pump_work(delay_ms: i64) {
    if MainThreadMarker::new().is_some() {
        apply_pump_action_main(pump().schedule(delay_ms));
    } else {
        DispatchQueue::main().exec_async(move || {
            apply_pump_action_main(pump().schedule(delay_ms));
        });
    }
}

fn cancel_timer() {
    if let Some(timer) = PUMP_TIMER.take() {
        timer.invalidate();
    }
}

fn start_pump_heartbeat() {
    let app = DesktopApplication::shared_application();
    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            1.0 / 30.0,
            &app,
            objc2::sel!(fde2ePumpHeartbeat:),
            None,
            true,
        )
    };
    unsafe {
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
    PUMP_HEARTBEAT.replace(Some(timer));
}

fn stop_pump_heartbeat() {
    if let Some(timer) = PUMP_HEARTBEAT.take() {
        timer.invalidate();
    }
}

fn apply_pump_action_main(action: PumpAction) {
    match action {
        PumpAction::Noop => {}
        PumpAction::CancelAll => cancel_timer(),
        PumpAction::DispatchImmediate => {
            cancel_timer();
            DispatchQueue::main().exec_async(|| perform_pump_work(false));
        }
        PumpAction::ScheduleTimer(duration) => {
            cancel_timer();
            arm_timer(duration, true);
        }
    }
}

fn arm_timer(duration: Duration, from_timer: bool) {
    if !pump().is_active() {
        return;
    }
    let app = DesktopApplication::shared_application();
    let sel = if from_timer {
        objc2::sel!(fde2ePumpTimer:)
    } else {
        objc2::sel!(fde2ePumpImmediate:)
    };
    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            duration.as_secs_f64(),
            &app,
            sel,
            None,
            false,
        )
    };
    unsafe {
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
    PUMP_TIMER.replace(Some(timer));
}

fn perform_pump_work(from_timer: bool) {
    if !pump().begin_work(from_timer) {
        return;
    }
    do_message_loop_work();
    let next = pump().end_work();
    apply_pump_action_main(next);
}

#[derive(Default)]
pub(crate) struct ApplicationState {
    sending_event: Cell<Bool>,
}

define_class! {
    #[unsafe(super(NSApplication))]
    #[ivars = ApplicationState]
    pub(crate) struct DesktopApplication;

    impl DesktopApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            let previous = self.ivars().sending_event.replace(Bool::YES);
            if !shell::handle_shortcut(event) {
                let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            }
            self.ivars().sending_event.set(previous);
        }

        #[unsafe(method(fde2ePumpImmediate:))]
        fn pump_immediate(&self, _timer: &NSTimer) {
            PUMP_TIMER.replace(None);
            perform_pump_work(false);
        }

        #[unsafe(method(fde2ePumpTimer:))]
        fn pump_timer(&self, _timer: &NSTimer) {
            PUMP_TIMER.replace(None);
            perform_pump_work(true);
        }

        #[unsafe(method(fde2ePumpHeartbeat:))]
        fn pump_heartbeat(&self, _timer: &NSTimer) {
            perform_pump_work(false);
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
            if let Some(window) = sender.window() {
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
        pub(crate) fn shared_application() -> Retained<Self>;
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
                command_line.append_switch_with_value(
                    Some(&CefString::from("host-resolver-rules")),
                    Some(&CefString::from("MAP * ~NOTFOUND, EXCLUDE 127.0.0.1")),
                );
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
                stop_message_loop();
            }
        }

        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            schedule_pump_work(delay_ms);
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
    let _mtm = MainThreadMarker::new().ok_or("macOS UI must start on the main thread.")?;
    let application = DesktopApplication::shared_application();
    application.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let args = cef::args::Args::new();
    let settings = Settings {
        command_line_args_disabled: 1,
        external_message_pump: 1,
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

    if !LOOP_STOPPED.get() {
        start_pump_heartbeat();
        schedule_pump_work(0);
        application.run();
    }
    cancel_timer();
    stop_pump_heartbeat();
    let _ = pump().stop();
    shell::release();
    // Drain any final CEF tasks before calling shutdown.
    do_message_loop_work();
    drop(app);
    shutdown();
    if FAILED.get() || (options.smoke && !SMOKE_PASSED.get()) {
        return Err("The browser closed before completing acceptance.".into());
    }
    println!("CEF shutdown completed");
    Ok(())
}
