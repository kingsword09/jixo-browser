mod acceptance;
mod controls;
mod desk;
mod downloads;
mod javascript;
mod links;
mod local;
mod manager;
mod ports;
mod profiles;
mod taskbar;
mod windows;

use super::{BROWSERS, FAILED, SMOKE_PASSED, stop_message_loop};
use cef::*;
use controls::Controls;
use dispatch2::DispatchQueue;
use jixo_browser::engine::cef::ipc;
use jixo_browser::{
    LaunchOptions, SMOKE_TITLE,
    library::{Change, Library, PROVIDERS, Page},
    modules,
    navigation::{self, HOME, TabSet},
    ui::model::{
        LayoutReport, MenuKind, TaskbarCommand, TaskbarLayout, UiCommand, settings_surface_key,
    },
};
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSEventType};
use profiles::Session;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::Arc,
};
use windows::Surface;

thread_local! {
    static SHELL: RefCell<Option<Rc<Shell>>> = const { RefCell::new(None) };
    static FOCUS_INTENT: Cell<u64> = const { Cell::new(0) };
    static DEFERRED_ACTIONS: RefCell<VecDeque<Action>> = const { RefCell::new(VecDeque::new()) };
}

fn current() -> Option<Rc<Shell>> {
    SHELL.with_borrow(Clone::clone)
}

pub(super) fn create(options: Rc<LaunchOptions>) -> bool {
    Shell::setup(options).is_some()
}

pub(super) fn release() {
    ipc::clear();
    if let Some(shell) = SHELL.take() {
        for (_, tab) in shell.tabs.borrow().entries() {
            tab.scripts.close();
        }
        let surfaces: Vec<_> = shell.windows.borrow().values().cloned().collect();
        for surface in surfaces {
            surface.stop_nsh();
        }
        shell.closing.borrow_mut().clear();
    }
}

pub(super) fn minimize_window(number: isize) {
    if let Some(shell) = current() {
        let surface = shell
            .windows
            .borrow()
            .values()
            .find(|s| s.native().is_some_and(|w| w.windowNumber() == number))
            .cloned();
        if let Some(surface) = surface {
            surface.minimize();
        }
    }
}

pub(super) fn app_settings(number: isize) {
    if let Some(shell) = current() {
        shell.app_settings(number);
    }
}

pub(super) fn close_window() {
    if let Some(shell) = current() {
        shell.close_all();
    }
}

#[derive(Clone)]
enum Action {
    New,
    NewPrivate,
    NewNormal,
    Select(i32),
    Close(i32),
    Detach(i32),
    CloseDetached(i32),
    AttachPopup {
        browser: Browser,
        surface_key: String,
        session: Rc<Session>,
        address: String,
    },
    Back,
    Forward,
    Reload,
    Edit,
    Submit,
    Cancel,
    Home,
    Modules,
    Desk,
    SyncBar,
    Taskbar(TaskbarCommand),
    TaskbarLayout(TaskbarLayout),
    Manager,
    Bookmark,
    Library(Page),
    ChangeLibrary(i32, Change),
    Overview,
    Menu,
    Refresh(i32),
    SyncChrome(String),
    Ui(String, UiCommand),
    UiLayout(String, LayoutReport),
    ResizeBrowser,
    RefreshDownloads,
    CloseWindow,
    Minimize,
    Fullscreen,
    Quit,
    Test,
}

impl Action {
    fn later(self) {
        if objc2::MainThreadMarker::new().is_some() {
            DEFERRED_ACTIONS.with_borrow_mut(|actions| actions.push_back(self));
            DispatchQueue::main().exec_async(|| {
                while let Some(action) = DEFERRED_ACTIONS.with_borrow_mut(VecDeque::pop_front) {
                    if let Some(shell) = current() {
                        shell.perform(action);
                    }
                }
            });
        } else {
            let result = post_task(ThreadId::UI, Some(&mut command_task(self)));
            if result != 0 {
                crate::mac::schedule_pump_work(0);
            }
        }
    }
}

fn command_task(action: Action) -> Task {
    Command::new(RefCell::new(Some(action)))
}

wrap_task! {
    struct Command { action: RefCell<Option<Action>> }
    impl Task {
        fn execute(&self) {
            let Some(action) = self.action.borrow_mut().take() else {
                return;
            };
            if let Some(shell) = current() {
                shell.perform(action);
            }
        }
    }
}

pub(super) fn handle_shortcut(event: &NSEvent) -> bool {
    if matches!(
        event.r#type(),
        NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown
    ) {
        FOCUS_INTENT.set(FOCUS_INTENT.get().wrapping_add(1));
    }
    if taskbar::pointer(event) {
        return true;
    }
    if event.r#type() != NSEventType::KeyDown {
        return false;
    }
    let flags = event.modifierFlags();
    if !flags.contains(Flags::Command) || flags.contains(Flags::Option) {
        return false;
    }
    let Some(shell) = current() else { return false };
    let mut key = event
        .charactersIgnoringModifiers()
        .map(|s| s.to_string().to_ascii_lowercase())
        .unwrap_or_default();
    if key.is_empty() {
        key = match event.keyCode() {
            17 => "t",
            45 => "n",
            13 => "w",
            12 => "q",
            37 => "l",
            15 => "r",
            33 => "[",
            30 => "]",
            _ => return false,
        }
        .into();
    }
    if flags.contains(Flags::Control) {
        if key == "f" && !flags.contains(Flags::Shift) {
            Action::Fullscreen.later();
            return true;
        }
        return false;
    }
    if shell
        .active()
        .is_some_and(|tab| tab.surface.key == modules::DESK)
        && !matches!(key.as_str(), "t" | "n" | "m" | "w" | "q" | "r" | "d" | "l")
    {
        return false;
    }
    let action = match key.as_str() {
        "t" => Action::New,
        "n" if flags.contains(Flags::Shift) => Action::NewPrivate,
        "n" => Action::NewNormal,
        "w" if flags.contains(Flags::Shift) => Action::CloseWindow,
        "m" => Action::Minimize,
        "w" => match shell.tabs.borrow().active() {
            Some(id) => Action::Close(id),
            None => return false,
        },
        "q" => Action::Quit,
        "d" if flags.contains(Flags::Shift) => Action::Desk,
        "d" => Action::Bookmark,
        "y" => Action::Library(Page::History),
        "j" => Action::Library(Page::Downloads),
        "b" if flags.contains(Flags::Shift) => Action::Library(Page::Bookmarks),
        "l" => Action::Edit,
        "r" => Action::Reload,
        "[" => Action::Back,
        "]" => Action::Forward,
        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
            let index = usize::from(key.as_bytes()[0] - b'1');
            let tabs = shell.tabs.borrow();
            let Some(active) = tabs.active().and_then(|id| tabs.get(id)) else {
                return false;
            };
            let mut local = tabs
                .entries()
                .iter()
                .filter(|(_, tab)| Rc::ptr_eq(&tab.surface, &active.surface));
            let entry = if index == 8 {
                local.next_back()
            } else {
                local.nth(index)
            };
            let Some((id, _)) = entry else { return false };
            if tabs.active() == Some(*id) {
                return true;
            }
            Action::Select(*id)
        }
        _ => return false,
    };
    action.later();
    true
}

#[derive(Clone)]
struct Tab {
    surface: Rc<Surface>,
    return_to: Option<i32>,
    scripts: javascript::Scripts,
    session: Rc<Session>,
    browser: Browser,
    address: String,
    title: String,
    bookmarked: bool,
}

impl Tab {
    fn label(&self) -> String {
        let label = self.page_title();
        if self.session.profile.is_private() {
            format!("无痕 · {label}")
        } else {
            label.to_owned()
        }
    }

    fn page_title(&self) -> &str {
        if self.address == HOME {
            "首页"
        } else if !self.title.is_empty() {
            &self.title
        } else if self.address.starts_with("data:") {
            "网页"
        } else {
            &self.address
        }
    }
}

struct PendingPopup {
    surface_key: String,
    session: Rc<Session>,
    address: String,
}

struct Shell {
    taskbar: taskbar::State,
    windows: RefCell<HashMap<String, Rc<Surface>>>,
    options: Rc<LaunchOptions>,
    tabs: RefCell<TabSet<Tab>>,
    closing: RefCell<HashMap<i32, Browser>>,
    pending_popups: RefCell<VecDeque<PendingPopup>>,
    creating_sync: Cell<bool>,
    test: acceptance::Driver,
    normal: Rc<Session>,
    apps: RefCell<jixo_browser::apps::Catalog>,
    manager: manager::State,
    opening: RefCell<profiles::Opening>,
    loading_apps: RefCell<HashSet<String>>,
    app_icons: RefCell<HashMap<String, jixo_browser::bundle::AppIcon>>,
    transfers: downloads::Transfers,
}

impl Shell {
    fn setup(options: Rc<LaunchOptions>) -> Option<Rc<Self>> {
        let first = desk::surface_key(options.start_url());
        let surface = Surface::new(first, None)?;
        let normal = Session::bind(
            options.profile.clone(),
            request_context_get_global_context()?,
            &options,
            &options.apps,
            None,
        )?;
        let shell = Rc::new(Shell {
            taskbar: taskbar::State::default(),
            windows: RefCell::new(HashMap::from([(first.to_string(), surface)])),
            apps: RefCell::new(options.apps.clone()),
            manager: manager::State::default(),
            options,
            tabs: RefCell::default(),
            closing: RefCell::default(),
            pending_popups: RefCell::default(),
            creating_sync: Cell::new(false),
            test: acceptance::Driver::default(),
            transfers: downloads::Transfers::default(),
            normal,
            opening: RefCell::default(),
            loading_apps: RefCell::default(),
            app_icons: RefCell::default(),
        });
        SHELL.set(Some(Rc::clone(&shell)));
        if let Some(id) = &shell.options.selected_app {
            shell.open(shell.options.start_url())?;
            shell.activate_app(id, true).then_some(())?;
            if shell.options.bundle_test {
                Action::Test.later();
            }
        } else if shell.options.manager_test.is_some()
            || shell.options.windows_test
            || shell.options.ipc_test
        {
            shell.open(shell.options.start_url())?;
            Action::Test.later();
        } else if shell.options.javascript_test {
            shell.open_scripted(&shell.options.url, acceptance::javascript::INITIALIZER)?;
            Action::Test.later();
        } else if let Some(count) = shell.options.benchmark_tabs {
            for index in 1..=count {
                let mut url = url::Url::parse(&shell.options.url).ok()?;
                url.query_pairs_mut().append_pair("tab", &index.to_string());
                shell.open(url.as_str())?;
            }
        } else if let Some(link) = &shell.options.initial_link {
            let provider = PROVIDERS[shell.normal.library.provider_index().unwrap_or_default()];
            shell.open(&link.destination(provider)?)?;
        } else {
            shell.open(shell.options.start_url())?;
        }
        Some(shell)
    }

    fn open_scripted(&self, address: &str, initializer: &str) -> Option<()> {
        self.open("about:blank")?;
        let tab = self.active()?;
        let browser = tab.browser.clone();
        let id = browser.identifier();
        let target = tab.session.library.document(address);
        tab.scripts.install(&browser, initializer, move |result| {
            let Some(shell) = current() else { return };
            let tab = shell.tabs.borrow().get(id).cloned();
            let Some(tab) = tab else { return };
            if let Err(error) = result {
                eprintln!("Unable to initialize the web view: {error}");
                if shell.options.smoke {
                    Action::Quit.later();
                }
                return;
            }
            if tab.address == "about:blank"
                && let Some(frame) = tab.browser.main_frame()
            {
                frame.load_url(Some(&CefString::from(target.as_str())));
            }
        });
        Some(())
    }

    fn open(&self, address: &str) -> Option<()> {
        let session = self
            .active()
            .map_or_else(|| Rc::clone(&self.normal), |t| t.session);
        self.open_in(session, address)
    }

    fn open_in(&self, session: Rc<Session>, address: &str) -> Option<()> {
        let key = session.module().unwrap_or_else(|| {
            if Rc::ptr_eq(&self.normal, &session) {
                desk::surface_key(address)
            } else {
                modules::BROWSER
            }
        });
        let surface = self.ensure_surface(key)?;
        if let Some(previous) = self.active()
            && previous.surface.key != surface.key
        {
            surface.previous.set(self.tabs.borrow().active());
        }
        surface.sync_container_frame();
        let vp = surface.controls.viewport_bounds(&surface);
        let bounds = Rect {
            x: 0,
            y: 0,
            width: vp.width.max(1),
            height: vp.height.max(1),
        };
        let mut window_info =
            WindowInfo::default().set_as_child(surface.container_handle(), &bounds);
        window_info.runtime_style = RuntimeStyle::ALLOY;
        self.creating_sync.set(true);
        let browser = browser_host_create_browser_sync(
            Some(&window_info),
            Some(&mut DesktopClient::new(Arc::clone(&session.library))),
            Some(&CefString::from(session.library.document(address).as_str())),
            Some(&BrowserSettings::default()),
            ipc::extra_info(session.ipc.as_ref()).as_mut(),
            Some(&mut session.context.clone()),
        );
        self.creating_sync.set(false);
        let browser = browser?;
        self.attach(browser, address, session, surface)
    }

    fn attach(
        &self,
        browser: Browser,
        address: &str,
        session: Rc<Session>,
        surface: Rc<Surface>,
    ) -> Option<()> {
        surface.mounted.replace(Rc::downgrade(&session));
        let previous = self.tabs.borrow().active();
        let return_to =
            previous.filter(|_| self.active().is_some_and(|t| t.surface.key != surface.key));
        if return_to.is_some() {
            surface.previous.set(return_to);
        }
        let id = browser.identifier();
        self.tabs.borrow_mut().insert(
            id,
            Tab {
                bookmarked: surface.key == modules::BROWSER
                    && session.library.bookmarked(address).unwrap_or(false),
                surface,
                return_to,
                scripts: javascript::Scripts::default(),
                session,
                browser,
                address: address.into(),
                title: String::new(),
            },
        );
        self.activate();
        Action::SyncBar.later();
        Some(())
    }

    fn tab(&self, id: i32) -> Option<Tab> {
        self.tabs.borrow().get(id).cloned()
    }

    fn active(&self) -> Option<Tab> {
        let tabs = self.tabs.borrow();
        tabs.get(tabs.active()?).cloned()
    }

    fn focus_content(&self) {
        if let Some(tab) = self.active()
            && let Some(host) = tab.browser.host()
        {
            host.set_focus(1);
        }
    }

    fn activate(&self) {
        let Some(tab) = self.active() else { return };
        let surface = &tab.surface;
        FOCUS_INTENT.set(FOCUS_INTENT.get().wrapping_add(1));
        surface.selected.set(self.tabs.borrow().active());
        surface.finish_edit();
        surface.mounted.replace(Rc::downgrade(&tab.session));
        surface.sync_container_frame();
        let browsers: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, surface))
            .map(|(id, t)| (t.browser.clone(), Some(*id) == surface.selected.get()))
            .collect();
        for (browser, selected) in browsers {
            surface.sync_browser_view(&browser, selected);
        }
        self.refresh_surface(surface);
        self.selected_task(surface);
        surface.front();
        self.focus_content();
    }

    fn bookmarks_changed(&self, session: &Rc<Session>) {
        let mut tabs = self.tabs.borrow_mut();
        let changes: Vec<_> = tabs
            .entries()
            .iter()
            .filter(|(_, t)| t.surface.key == modules::BROWSER && Rc::ptr_eq(&t.session, session))
            .map(|(id, t)| (*id, session.library.bookmarked(&t.address).unwrap_or(false)))
            .collect();
        for (id, saved) in changes {
            if let Some(tab) = tabs.get_mut(id) {
                tab.bookmarked = saved;
            }
        }
        drop(tabs);
        if let Some(surface) = self.surface_for(modules::BROWSER) {
            self.refresh_surface(&surface);
        }
    }

    fn refresh_surface(&self, surface: &Surface) {
        if surface.is_closed() {
            return;
        }
        if let Some(tab) = surface.selected.get().and_then(|id| self.tab(id)) {
            surface.set_title(tab.label());
            surface.controls.refresh(self, surface);
        } else {
            surface.controls.push_snapshot(self, surface);
        }
    }

    fn detach(&self, id: i32) {
        ipc::revoke(id);
        let was_active = self.tabs.borrow().active() == Some(id);
        let removed = self.tabs.borrow_mut().remove(id);
        let Some(tab) = removed else { return };
        let surface = tab.surface;
        tab.scripts.close();
        self.closing.borrow_mut().insert(id, tab.browser.clone());
        Surface::detach_browser_view(&tab.browser);
        let sibling = {
            let tabs = self.tabs.borrow();
            let local = |t: &Tab| Rc::ptr_eq(&surface, &t.surface);
            tabs.active()
                .filter(|id| tabs.get(*id).is_some_and(local))
                .or_else(|| {
                    tabs.entries()
                        .iter()
                        .rev()
                        .find(|(_, t)| local(t))
                        .map(|(id, _)| *id)
                })
        };
        if surface.selected.get() == Some(id) {
            surface.selected.set(sibling);
        }
        if was_active {
            let previous = surface
                .previous
                .get()
                .filter(|prior| self.tabs.borrow().get(*prior).is_some());
            let next = if surface.key == modules::BROWSER {
                tab.return_to
                    .filter(|id| self.tab(*id).is_some())
                    .or(sibling)
                    .or(previous)
            } else {
                sibling.or(previous)
            };
            if let Some(next) = next {
                self.tabs.borrow_mut().select(next);
            }
        }
        let closing_surface = surface.closing.get() == Some(id) || sibling.is_none();
        if sibling.is_none() {
            if surface.key == modules::BROWSER && surface.closing.get().is_none() {
                if self.open_in(Rc::clone(&self.normal), HOME).is_none() {
                    FAILED.set(true);
                    self.close_all();
                    return;
                }
            } else if closing_surface && !surface.is_closed() {
                surface.closing.set(Some(id));
                surface.close();
            }
        }
        if was_active {
            self.activate();
        }
        if !was_active
            || self
                .active()
                .is_some_and(|t| !Rc::ptr_eq(&t.surface, &surface))
        {
            self.refresh_surface(&surface);
        }
        self.release_view(id);
    }

    fn release_view(&self, id: i32) {
        let browser = { self.closing.borrow_mut().remove(&id) };
        if let Some(browser) = browser {
            let accounted = crate::mac::ACCOUNTED_BROWSERS
                .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&id);
            if accounted {
                BROWSERS.set(BROWSERS.get().saturating_sub(1));
            }
            if let Some(host) = browser.host() {
                host.close_browser(0);
            }
            Surface::detach_browser_view(&browser);
        }
    }

    fn close_detached(&self, id: i32) {
        let _ = self.closing.borrow_mut().remove(&id);
    }

    fn handle_ui_command(&self, surface_key: &str, cmd: UiCommand) {
        let Some(surface) = self.surface_for(surface_key) else {
            return;
        };
        match cmd {
            UiCommand::NewTab => self.perform(Action::New),
            UiCommand::NewPrivateTab => self.perform(Action::NewPrivate),
            UiCommand::NewNormalTab => self.perform(Action::NewNormal),
            UiCommand::SelectTab { id } => self.perform(Action::Select(id)),
            UiCommand::CloseTab { id } => self.perform(Action::Close(id)),
            UiCommand::Back => self.perform(Action::Back),
            UiCommand::Forward => self.perform(Action::Forward),
            UiCommand::Reload => self.perform(Action::Reload),
            UiCommand::EditAddress => self.perform(Action::Edit),
            UiCommand::AddressDraft { text } => surface.controls.set_draft(&text),
            UiCommand::SubmitAddress { text } => {
                surface.controls.set_draft(&text);
                self.perform(Action::Submit);
            }
            UiCommand::CancelAddress => self.perform(Action::Cancel),
            UiCommand::AddressFocusChanged { focused } => {
                surface.controls.set_focused(focused);
            }
            UiCommand::Home => self.perform(Action::Home),
            UiCommand::Desk => self.perform(Action::Desk),
            UiCommand::Modules => self.perform(Action::Modules),
            UiCommand::Manager => self.perform(Action::Manager),
            UiCommand::ToggleBookmark => self.perform(Action::Bookmark),
            UiCommand::OpenLibrary { page } => {
                if let Some(page) = UiCommand::parse_library_page(&page) {
                    self.perform(Action::Library(page));
                }
            }
            UiCommand::OpenSettings {
                surface_key: command_key,
            } => {
                let Some(target_key) = settings_surface_key(&command_key, surface_key) else {
                    return;
                };
                let Some(target) = self.surface_for(target_key) else {
                    return;
                };
                target.controls.toggle_settings(true);
                target.controls.push_snapshot(self, &target);
            }
            UiCommand::CloseSurface { .. } => {}
            UiCommand::SurfaceClosed { .. } => {}
            UiCommand::SurfaceFocused { .. } => {}
            UiCommand::SurfaceState { .. } => {}
            UiCommand::CloseSettings => {
                surface.controls.toggle_settings(false);
                surface.controls.push_snapshot(self, &surface);
            }
            UiCommand::OpenOverviewMenu => self.perform(Action::Overview),
            UiCommand::OpenOverflowMenu => self.perform(Action::Menu),
        }
    }

    fn perform(&self, action: Action) {
        if self.windows.borrow().is_empty() {
            return;
        }
        match action {
            Action::New => {
                if self.open(HOME).is_none() {
                    eprintln!("Unable to create a tab");
                }
            }
            Action::NewPrivate => {
                if self.open_private().is_none() {
                    eprintln!("Unable to create a private tab");
                }
            }
            Action::NewNormal => {
                if self.open_in(Rc::clone(&self.normal), HOME).is_none() {
                    eprintln!("Unable to create an ordinary tab");
                }
            }
            Action::Select(id) => {
                if self.tabs.borrow().active() == Some(id) {
                    self.perform(Action::Edit);
                } else if self.tabs.borrow_mut().select(id) {
                    self.activate();
                }
            }
            Action::Close(id) => {
                let tab = self.tabs.borrow().get(id).cloned();
                if let Some(tab) = tab
                    && let Some(host) = tab.browser.host()
                {
                    tab.surface.closing.set(None);
                    host.close_browser(0);
                }
            }
            Action::Detach(id) => self.detach(id),
            Action::CloseDetached(id) => self.close_detached(id),
            Action::AttachPopup {
                browser,
                surface_key,
                session,
                address,
            } => {
                if self.tab(browser.identifier()).is_none()
                    && let Some(surface) = self.ensure_surface(&surface_key)
                {
                    let _ = self.attach(browser, &address, session, surface);
                }
            }
            Action::Edit => {
                if self
                    .active()
                    .is_some_and(|t| matches!(t.surface.key.as_str(), modules::DESK | modules::JMM))
                    && !self.show_browser()
                {
                    return;
                }
                if let Some(tab) = self.active() {
                    tab.surface.controls.edit(&tab.address);
                    tab.surface.controls.push_snapshot(self, &tab.surface);
                }
            }
            Action::Cancel => {
                let Some(tab) = self.active() else {
                    return;
                };
                tab.surface.finish_edit();
                tab.surface.controls.push_snapshot(self, &tab.surface);
                self.focus_content();
            }
            Action::Submit => {
                let Some(tab) = self.active() else { return };
                let input = tab.surface.controls.address.text();
                let provider = PROVIDERS[tab.session.library.provider_index().unwrap_or_default()];
                if let Some(link) = tab.session.parse_link(&input) {
                    if !self.dispatch_link(&link) {
                        tab.surface.controls.address.select_all();
                        tab.surface.controls.push_snapshot(self, &tab.surface);
                    }
                } else if let Some(address) = navigation::resolve_with(&input, provider) {
                    self.navigate(&address);
                } else {
                    tab.surface.controls.address.select_all();
                    tab.surface.controls.push_snapshot(self, &tab.surface);
                }
            }
            Action::Desk => {
                self.show_desk();
            }
            Action::SyncBar => self.sync_bar(),
            Action::TaskbarLayout(layout) => self.apply_taskbar_layout(layout),
            Action::Taskbar(command) => match command {
                TaskbarCommand::Desk => self.toggle_workspace(),
                TaskbarCommand::Select { key } => {
                    self.focus_surface(&key);
                }
                TaskbarCommand::Close { key } => {
                    if let Some(surface) = self.surface_for(&key) {
                        surface.close();
                    }
                }
            },
            Action::Home => self.navigate(HOME),
            Action::Modules => self.navigate(modules::DIRECTORY),
            Action::Manager => {
                if self
                    .active()
                    .is_some_and(|t| t.session.profile.is_private())
                {
                    self.navigate(modules::MANAGER);
                } else {
                    self.open_manager(modules::MANAGER);
                }
            }
            Action::Bookmark => {
                if let Some(tab) = self.active() {
                    if let Err(e) = tab
                        .session
                        .library
                        .toggle_bookmark(&tab.address, &tab.title)
                    {
                        eprintln!("Cannot save bookmark: {e}");
                    }
                    self.bookmarks_changed(&tab.session);
                }
            }
            Action::Library(page) => self.navigate(page.address()),
            Action::ChangeLibrary(id, change) => {
                if self.tabs.borrow().active() == Some(id)
                    && let Some(tab) = self.active()
                    && Page::parse(&tab.address).is_some()
                {
                    if let Change::Transfer(row, operation) = change {
                        if tab.address == Page::Downloads.address() {
                            self.transfers.control(&tab.session.library, row, operation);
                        }
                    } else if let Err(e) = tab.session.library.apply(change) {
                        eprintln!("Cannot update the browser library: {e}");
                    } else {
                        if matches!(change, Change::RemoveBookmark(_)) {
                            self.bookmarks_changed(&tab.session);
                        }
                        tab.browser.reload_ignore_cache();
                    }
                }
            }
            Action::Back | Action::Forward | Action::Reload => {
                if let Some(tab) = self.active() {
                    let browser = tab.browser;
                    self.perform(Action::Cancel);
                    match action {
                        Action::Back if browser.can_go_back() != 0 => browser.go_back(),
                        Action::Forward if browser.can_go_forward() != 0 => browser.go_forward(),
                        Action::Reload => browser.reload(),
                        _ => {}
                    }
                }
            }
            Action::Overview => {
                let surface = self.surface();
                surface
                    .controls
                    .open_menu(self, &surface, MenuKind::Overview);
            }
            Action::Menu => {
                let surface = self.surface();
                surface
                    .controls
                    .open_menu(self, &surface, MenuKind::Overflow);
            }
            Action::CloseWindow | Action::Minimize | Action::Fullscreen => {
                if let Some(tab) = self.active() {
                    match action {
                        Action::CloseWindow => tab.surface.close(),
                        Action::Minimize => tab.surface.minimize(),
                        _ => tab.surface.toggle_fullscreen(),
                    }
                }
            }
            Action::Quit => self.close_all(),
            Action::Refresh(id) => {
                if let Some(tab) = self.tab(id) {
                    self.refresh_surface(&tab.surface);
                }
            }
            Action::SyncChrome(key) => {
                if let Some(surface) = self.surface_for(&key) {
                    surface.controls.push_snapshot(self, &surface);
                }
            }
            Action::Ui(key, cmd) => self.handle_ui_command(&key, cmd),
            Action::UiLayout(key, report) => {
                if let Some(surface) = self.surface_for(&key) {
                    surface.controls.apply_layout_report(report);
                    surface.sync_container_frame();
                }
            }
            Action::ResizeBrowser => {
                if let Some(surface) = self.surface_for(modules::BROWSER)
                    && !surface.is_closed()
                {
                    let width = surface.content_size().0;
                    surface.controls.resize(self, &surface, width);
                }
            }
            Action::RefreshDownloads => self.transfers.refresh(self),
            Action::Test => self.test.step(self),
        }
    }

    fn open_manager(&self, address: &str) -> bool {
        if self.focus_surface(modules::JMM) {
            if self.active().is_some_and(|t| t.address != address) {
                self.navigate(address);
            }
            true
        } else {
            self.open_in(Rc::clone(&self.normal), address).is_some()
        }
    }

    fn app_settings(&self, number: isize) {
        let surface = self
            .windows
            .borrow()
            .values()
            .find(|surface| {
                surface
                    .native()
                    .is_some_and(|window| window.windowNumber() == number)
            })
            .cloned();
        let Some(surface) = surface else { return };
        surface.front();
        let open = !surface.controls.settings_open();
        surface.controls.toggle_settings(open);
        surface.controls.push_snapshot(self, &surface);
    }

    fn navigate(&self, address: &str) {
        if let Some(tab) = self.active()
            && let Some(frame) = tab.browser.main_frame()
        {
            if Rc::ptr_eq(&tab.session, &self.normal) {
                if address == modules::DESKTOP {
                    self.show_desk();
                    return;
                }
                if address.starts_with(modules::MANAGER) && tab.surface.key != modules::JMM {
                    self.open_manager(address);
                    return;
                }
            }
            if tab.surface.key == modules::DESK {
                return;
            }
            match tab.session.app_target(address) {
                Some(navigation::AppTarget::Deny) => return,
                Some(navigation::AppTarget::Browser) => {
                    self.open_web(address);
                    return;
                }
                _ => {}
            }
            self.perform(Action::Cancel);
            frame.load_url(Some(&CefString::from(
                tab.session.library.document(address).as_str(),
            )));
        }
    }
}

wrap_client! {
    struct DesktopClient { library: Arc<Library> }
    impl Client {
        fn on_process_message_received(&self,browser:Option<&mut Browser>,frame:Option<&mut Frame>,source:ProcessId,message:Option<&mut ProcessMessage>)->i32{
            ipc::receive(browser,frame,source,message)
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(WindowLifetime::new()) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(PageDisplay::new()) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(local::Visits::new()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(downloads::WebDownloads::new()) }
        fn request_handler(&self) -> Option<RequestHandler> { Some(local::LocalNavigation::new(Arc::clone(&self.library))) }
    }
}

wrap_life_span_handler! {
    struct WindowLifetime;
    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _popup_id: i32,
            target: Option<&CefString>,
            _name: Option<&CefString>,
            _disposition: WindowOpenDisposition,
            gesture: i32,
            _features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra: Option<&mut Option<DictionaryValue>>,
            _access: Option<&mut i32>,
        ) -> i32 {
            let (Some(shell), Some(browser)) = (current(), browser) else {
                return 0;
            };
            let url = target.map(|s| s.to_string()).unwrap_or_default();
            if shell.intercept_app(
                browser.identifier(),
                &url,
                gesture != 0 && frame.is_some_and(|f| f.is_main() != 0),
            ) {
                return 1;
            }
            if let Some(tab) = shell.tab(browser.identifier())
                && let Some(info) = window_info
            {
                let vp = tab.surface.controls.viewport_bounds(&tab.surface);
                let bounds = Rect {
                    x: 0,
                    y: 0,
                    width: vp.width.max(1),
                    height: vp.height.max(1),
                };
                *info = WindowInfo::default()
                    .set_as_child(tab.surface.container_handle(), &bounds);
                info.runtime_style = RuntimeStyle::ALLOY;
                if let Some(slot) = client {
                    *slot = Some(DesktopClient::new(Arc::clone(&tab.session.library)));
                }
                shell.pending_popups.borrow_mut().push_back(PendingPopup {
                    surface_key: tab.surface.key.clone(),
                    session: Rc::clone(&tab.session),
                    address: url,
                });
            }
            0
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            BROWSERS.set(BROWSERS.get() + 1);
            if let Some(browser) = browser.as_ref() {
                crate::mac::ACCOUNTED_BROWSERS
                    .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .insert(browser.identifier());
            }
            if let (Some(shell), Some(browser)) = (current(), browser)
                && !shell.creating_sync.get()
                && shell.tab(browser.identifier()).is_none()
                && let Some(popup) = shell.pending_popups.borrow_mut().pop_front()
            {
                Action::AttachPopup {
                    browser: browser.clone(),
                    surface_key: popup.surface_key,
                    session: popup.session,
                    address: popup.address,
                }
                .later();
            }
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            if let (Some(shell), Some(browser)) = (current(), browser) {
                let id = browser.identifier();
                if shell.closing.borrow().contains_key(&id) {
                    if !Surface::browser_is_attached(browser) {
                        Action::CloseDetached(id).later();
                        return 1;
                    }
                    return 0;
                }
                if let Some(tab) = shell.tab(id) {
                    if tab.surface.closing.get().is_some() {
                        return 0;
                    }
                    Action::Detach(id).later();
                    return 1;
                }
            }
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(b)=browser.as_deref(){ipc::revoke(b.identifier());}
            let Some(browser) = browser else { return };
            let accounted = crate::mac::ACCOUNTED_BROWSERS
                .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&browser.identifier());
            if !accounted {
                return;
            }
            if let Some(shell) = current() {
                let id = browser.identifier();
                let _ = shell.closing.borrow_mut().remove(&id);
                if let Some(tab) = shell.tabs.borrow_mut().remove(id) {
                    tab.scripts.close();
                }
            }
            BROWSERS.set(BROWSERS.get().saturating_sub(1));
            if BROWSERS.get() == 0 {
                stop_message_loop();
            }
        }
    }
}

wrap_display_handler! {
    struct PageDisplay;
    impl DisplayHandler {
        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            if let (Some(shell), Some(browser), Some(url)) = (current(), browser, url)
                && let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier())
            {
                let url = url.to_string();
                let address = tab
                    .session
                    .library
                    .page(&url)
                    .map_or(url, |p| p.address().to_owned());
                if tab.address != address {
                    tab.address = address;
                    tab.bookmarked = tab.surface.key == modules::BROWSER
                        && tab
                            .session
                            .library
                            .bookmarked(&tab.address)
                            .unwrap_or(false);
                    Action::Refresh(browser.identifier()).later();
                }
            }
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let (Some(shell), Some(browser), Some(title)) = (current(), browser, title) else {
                return;
            };
            let title = title.to_string();
            if let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                tab.title = title.clone();
                if !tab.session.profile.is_private()
                    && let Err(e) = tab.session.library.update_title(&tab.address, &title)
                {
                    eprintln!("Cannot update history title: {e}");
                }
                Action::Refresh(browser.identifier()).later();
            }
            if shell.options.modules_test {
                shell.test.on_title(&title, "module-origin-blocked");
            } else if shell.options.routes_test {
                shell.test.on_title(&title, "route-start");
            } else if shell.options.navigation_test {
                shell.test.on_title(&title, "nav-first");
            } else if shell.options.profiles_test {
                shell.test.on_title(&title, "scope-normal");
            } else if shell.options.smoke
                && !shell.options.ipc_test
                && !shell.options.windows_test
                && !shell.options.bundle_test
                && shell.options.manager_test.is_none()
                && title == SMOKE_TITLE
            {
                if shell.options.benchmark_tabs.is_some()
                    && let Some(surface) = shell.surface_for(modules::BROWSER)
                {
                    println!(
                        "Browser resize rebuilds={} visible_tabs={}",
                        surface.controls.resize_rebuilds.get(),
                        surface.controls.visible_tab_count()
                    );
                }
                SMOKE_PASSED.set(true);
                println!("CEF renderer confirmed JavaScript and animation frames");
                Action::Quit.later();
            }
        }
    }
}
