#[path = "acceptance.rs"]
mod acceptance;
#[path = "../mac/shell/controls.rs"]
mod controls;
#[path = "desk.rs"]
mod desk;
#[path = "downloads.rs"]
pub(super) mod downloads;
#[path = "javascript.rs"]
mod javascript;
#[path = "links.rs"]
mod links;
#[path = "local.rs"]
pub(super) mod local;
#[path = "manager.rs"]
mod manager;
#[path = "ports.rs"]
mod ports;
#[path = "profiles.rs"]
mod profiles;
#[path = "taskbar.rs"]
mod taskbar;
#[path = "shell/windows.rs"]
pub(super) mod windows;
pub(super) use downloads::WebDownloads;
pub(super) use local::{LocalNavigation, Visits};
use profiles::Session;
pub(super) use windows::Surface;

use super::{BROWSERS, FAILED, SMOKE_PASSED};
use crate::engine::cef::diagnostics;
use cef::*;
use controls::Controls;
use jixo_browser::engine::cef::ipc;
use jixo_browser::library::Library;
use jixo_browser::{
    LaunchOptions, SMOKE_TITLE,
    library::{Change, PROVIDERS, Page},
    modules,
    navigation::{self, HOME, TabSet},
    ui::model::{LayoutReport, MenuKind, UiCommand, settings_surface_key},
};
use serde_json::json;
use std::sync::Arc;
use std::{cell::RefCell, rc::Rc};

thread_local! {
    static SHELL: RefCell<Option<Rc<Shell>>> = const { RefCell::new(None) };
}

#[derive(Clone)]
pub(super) struct BrowserView {
    browser: Browser,
}

impl BrowserView {
    fn new(browser: Browser) -> Self {
        Self { browser }
    }
    pub(super) fn browser(&self) -> Option<Browser> {
        Some(self.browser.clone())
    }
    pub(super) fn is_attached(&self) -> i32 {
        i32::from(Surface::browser_is_attached(&self.browser))
    }
    pub(super) fn is_visible(&self) -> i32 {
        i32::from(Surface::browser_is_visible(&self.browser))
    }
    fn set_visible(&self, visible: i32) {
        if let Some(tab) = current().and_then(|shell| shell.tab(self.browser.identifier())) {
            tab.surface.sync_browser_view(&self.browser, visible != 0);
        }
    }
    fn detach(&self) {
        Surface::detach_browser_view(&self.browser);
    }
    fn request_focus(&self) {
        if let Some(host) = self.browser.host() {
            host.set_focus(1);
        }
    }
    pub(super) fn bounds(&self) -> Rect {
        let Some(host) = self.browser.host() else {
            return Rect::default();
        };
        let hwnd = host.window_handle().0 as *mut std::ffi::c_void;
        if hwnd.is_null()
            || unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) == 0 }
        {
            return Rect::default();
        }
        let mut bounds = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::RECT>() };
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut bounds) };
        Rect {
            x: bounds.left,
            y: bounds.top,
            width: bounds.right - bounds.left,
            height: bounds.bottom - bounds.top,
        }
    }
    pub(super) fn bounds_in_screen(&self) -> Rect {
        self.bounds()
    }
}

pub(super) fn current() -> Option<Rc<Shell>> {
    SHELL.with_borrow(Clone::clone)
}

pub(super) fn create(options: Rc<LaunchOptions>) -> bool {
    Shell::setup(options).is_some()
}

pub(super) fn failed() -> bool {
    FAILED.get()
}

pub(super) fn acceptance_shutdown_complete(options: &LaunchOptions) {
    acceptance::shutdown_complete(options);
}

pub(super) fn release() {
    ipc::clear();
    if let Some(shell) = SHELL.take() {
        for (_, tab) in shell.tabs.borrow().entries() {
            tab.scripts.close();
        }
    }
}

pub(super) fn stop_nsh_for_exit() {
    if let Some(shell) = current() {
        shell.stop_nsh_for_exit();
    }
}

pub(super) fn translate_accelerator(
    message: &windows_sys::Win32::UI::WindowsAndMessaging::MSG,
) -> bool {
    windows::translate_accelerator(message)
}

#[derive(Clone)]
pub(super) enum Action {
    New,
    NewPrivate,
    NewNormal,
    Select(i32),
    Close(i32),
    Detach(i32),
    CloseDetached(i32),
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
    Manager,
    Bookmark,
    Library(Page),
    ChangeLibrary(i32, Change),
    Overview,
    Menu,
    Refresh(i32),
    RefreshDownloads,
    CloseWindow,
    Minimize,
    Fullscreen,
    Test,
    Quit,
    SyncChrome(String),
    Ui(String, UiCommand),
    UiLayout(String, LayoutReport),
    Taskbar(jixo_browser::ui::model::TaskbarCommand),
    TaskbarLayout(jixo_browser::ui::model::TaskbarLayout),
    AttachPopup {
        browser: Browser,
        surface_key: String,
        session: Rc<Session>,
        address: String,
    },
    ResizeBrowser,
}

pub(super) const ACCELERATOR_NEW: i32 = 25_000;
pub(super) const ACCELERATOR_NEW_PRIVATE: i32 = 25_001;
pub(super) const ACCELERATOR_NEW_NORMAL: i32 = 25_002;
pub(super) const ACCELERATOR_CLOSE: i32 = 25_003;
pub(super) const ACCELERATOR_CLOSE_WINDOW: i32 = 25_004;
pub(super) const ACCELERATOR_MINIMIZE: i32 = 25_005;
pub(super) const ACCELERATOR_QUIT: i32 = 25_006;
pub(super) const ACCELERATOR_BOOKMARK: i32 = 25_007;
pub(super) const ACCELERATOR_HISTORY: i32 = 25_008;
pub(super) const ACCELERATOR_DOWNLOADS: i32 = 25_009;
pub(super) const ACCELERATOR_BOOKMARKS: i32 = 25_010;
pub(super) const ACCELERATOR_EDIT: i32 = 25_011;
pub(super) const ACCELERATOR_RELOAD: i32 = 25_012;
pub(super) const ACCELERATOR_BACK: i32 = 25_013;
pub(super) const ACCELERATOR_FORWARD: i32 = 25_014;
pub(super) const ACCELERATOR_DESK: i32 = 25_015;
pub(super) const ACCELERATOR_FULLSCREEN: i32 = 25_016;
pub(super) const ACCELERATOR_TAB_BASE: i32 = 25_020;

impl Action {
    pub(super) fn later(self) {
        let name = std::mem::discriminant(&self);
        let result = post_task(ThreadId::UI, Some(&mut command_task(self)));
        diagnostics::record(
            "task.posted",
            json!({"action": format!("{name:?}"), "accepted": result != 0}),
        );
        if result != 0 {
            super::schedule_pump_work(0);
        }
    }
}

pub(super) fn command_task(action: Action) -> Task {
    Command::new(RefCell::new(Some(action)))
}

wrap_task! {
    struct Command { action: RefCell<Option<Action>> }
    impl Task {
        fn execute(&self) {
            let Some(action) = self.action.borrow_mut().take() else { return };
            diagnostics::record("task.execute", json!({"action": format!("{:?}", std::mem::discriminant(&action))}));
            if let Some(shell) = current() {
                shell.perform(action);
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct Tab {
    pub(super) surface: Rc<Surface>,
    pub(super) return_to: Option<i32>,
    pub(super) scripts: javascript::Scripts,
    pub(super) session: Rc<Session>,
    pub(super) view: BrowserView,
    pub(super) browser: Browser,
    pub(super) address: String,
    pub(super) title: String,
    pub(super) bookmarked: bool,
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

pub(super) struct Shell {
    pub(super) windows: RefCell<std::collections::HashMap<String, Rc<Surface>>>,
    browser_surfaces: RefCell<std::collections::HashMap<i32, Rc<Surface>>>,
    pub(super) options: Rc<LaunchOptions>,
    pub(super) tabs: RefCell<TabSet<Tab>>,
    closing: RefCell<std::collections::HashMap<i32, BrowserView>>,
    pub(super) pending_popups: RefCell<std::collections::VecDeque<PendingPopup>>,
    pub(super) creating_sync: std::cell::Cell<bool>,
    normal: Rc<Session>,
    apps: RefCell<jixo_browser::apps::Catalog>,
    manager: manager::State,
    opening: RefCell<profiles::Opening>,
    loading_apps: RefCell<std::collections::HashSet<String>>,
    app_icons: RefCell<std::collections::HashMap<String, jixo_browser::bundle::AppIcon>>,
    transfers: downloads::Transfers,
    taskbar: RefCell<Option<Rc<taskbar::Taskbar>>>,
    quitting: std::cell::Cell<bool>,
    test: acceptance::Driver,
}

pub(super) struct PendingPopup {
    pub(super) surface_key: String,
    pub(super) session: Rc<Session>,
    pub(super) address: String,
}

impl Shell {
    pub(super) fn accelerator(&self, command: i32) {
        if command == ACCELERATOR_CLOSE {
            if let Some(id) = self.tabs.borrow().active() {
                self.perform(Action::Close(id));
            }
            return;
        }
        let action = match command {
            ACCELERATOR_NEW => Action::New,
            ACCELERATOR_NEW_PRIVATE => Action::NewPrivate,
            ACCELERATOR_NEW_NORMAL => Action::NewNormal,
            ACCELERATOR_CLOSE_WINDOW => Action::CloseWindow,
            ACCELERATOR_MINIMIZE => Action::Minimize,
            ACCELERATOR_QUIT => Action::Quit,
            ACCELERATOR_BOOKMARK => Action::Bookmark,
            ACCELERATOR_HISTORY => Action::Library(Page::History),
            ACCELERATOR_DOWNLOADS => Action::Library(Page::Downloads),
            ACCELERATOR_BOOKMARKS => Action::Library(Page::Bookmarks),
            ACCELERATOR_EDIT => Action::Edit,
            ACCELERATOR_RELOAD => Action::Reload,
            ACCELERATOR_BACK => Action::Back,
            ACCELERATOR_FORWARD => Action::Forward,
            ACCELERATOR_DESK => Action::Desk,
            ACCELERATOR_FULLSCREEN => Action::Fullscreen,
            id if (ACCELERATOR_TAB_BASE..ACCELERATOR_TAB_BASE + 9).contains(&id) => {
                let index = (id - ACCELERATOR_TAB_BASE) as usize;
                let tabs = self.tabs.borrow();
                let Some(active) = tabs.active().and_then(|id| tabs.get(id)) else {
                    return;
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
                let Some((id, _)) = entry else { return };
                Action::Select(*id)
            }
            _ => return,
        };
        self.perform(action);
    }

    pub(super) fn setup(options: Rc<LaunchOptions>) -> Option<Rc<Self>> {
        diagnostics::record("shell.setup.begin", json!({}));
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
            windows: RefCell::new(std::collections::HashMap::from([(
                first.to_string(),
                surface,
            )])),
            browser_surfaces: RefCell::default(),
            apps: RefCell::new(options.apps.clone()),
            manager: manager::State::default(),
            options,
            tabs: RefCell::default(),
            closing: RefCell::default(),
            pending_popups: RefCell::default(),
            creating_sync: std::cell::Cell::new(false),
            transfers: downloads::Transfers::default(),
            taskbar: RefCell::default(),
            quitting: std::cell::Cell::default(),
            test: acceptance::Driver::default(),
            normal,
            opening: RefCell::default(),
            loading_apps: RefCell::default(),
            app_icons: RefCell::default(),
        });
        SHELL.set(Some(Rc::clone(&shell)));
        diagnostics::record("shell.published", json!({}));
        if shell.options.windows_test || shell.options.ipc_test {
            shell.open(shell.options.start_url())?;
            Action::Test.later();
        } else if let Some(id) = &shell.options.selected_app {
            shell.open(shell.options.start_url())?;
            shell.activate_app(id, true).then_some(())?;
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
        diagnostics::record("shell.setup.end", json!({}));
        Some(shell)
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
        let viewport = surface.controls.viewport_bounds(&surface);
        let bounds = Rect {
            x: 0,
            y: 0,
            width: viewport.width.max(1),
            height: viewport.height.max(1),
        };
        let mut info = WindowInfo::default().set_as_child(surface.container_handle(), &bounds);
        info.runtime_style = RuntimeStyle::ALLOY;
        self.creating_sync.set(true);
        diagnostics::record(
            "browser.create.begin",
            json!({"surface": key, "url": diagnostics::safe_url(address), "width": bounds.width, "height": bounds.height}),
        );
        let browser = browser_host_create_browser_sync(
            Some(&info),
            Some(&mut DesktopClient::new(Arc::clone(&session.library))),
            Some(&CefString::from(session.library.document(address).as_str())),
            Some(&BrowserSettings::default()),
            ipc::extra_info(session.ipc.as_ref()).as_mut(),
            Some(&mut session.context.clone()),
        );
        self.creating_sync.set(false);
        diagnostics::record(
            "browser.create.end",
            json!({"id": browser.as_ref().map(|browser| browser.identifier())}),
        );
        self.attach(&BrowserView::new(browser?), address, session, surface)
    }

    fn mount_session(&self, surface: &Surface, session: &Rc<Session>) {
        surface.mounted.replace(Rc::downgrade(session));
        surface.sync_browser_views();
    }

    pub(super) fn attach(
        &self,
        view: &BrowserView,
        address: &str,
        session: Rc<Session>,
        surface: Rc<Surface>,
    ) -> Option<()> {
        self.mount_session(&surface, &session);
        let previous = self.tabs.borrow().active();
        let return_to =
            previous.filter(|_| self.active().is_some_and(|t| t.surface.key != surface.key));
        if return_to.is_some() {
            surface.previous.set(return_to);
        }
        let Some(browser) = view.browser() else {
            self.activate();
            return None;
        };
        surface.sync_browser_view(&browser, true);
        let browser_id = browser.identifier();
        self.browser_surfaces
            .borrow_mut()
            .insert(browser_id, Rc::clone(&surface));
        self.tabs.borrow_mut().insert(
            browser_id,
            Tab {
                bookmarked: surface.key == modules::BROWSER
                    && session.library.bookmarked(address).unwrap_or(false),
                surface: Rc::clone(&surface),
                return_to,
                scripts: javascript::Scripts::default(),
                session,
                view: view.clone(),
                browser: browser.clone(),
                address: address.into(),
                title: String::new(),
            },
        );
        surface.sync_browser_views();
        self.activate();
        Action::SyncBar.later();
        diagnostics::record("browser.attached", json!({"id": browser_id}));
        Some(())
    }

    pub(super) fn tab(&self, id: i32) -> Option<Tab> {
        self.tabs.borrow().get(id).cloned()
    }

    pub(super) fn active(&self) -> Option<Tab> {
        let tabs = self.tabs.borrow();
        tabs.get(tabs.active()?).cloned()
    }

    fn focus_content(&self) {
        if let Some(tab) = self.active() {
            tab.view.request_focus();
        }
    }

    fn activate(&self) {
        let Some(tab) = self.active() else { return };
        let surface = &tab.surface;
        surface.selected.set(self.tabs.borrow().active());
        surface.finish_edit();
        self.mount_session(surface, &tab.session);
        let views: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| Rc::ptr_eq(&t.surface, surface))
            .map(|(id, t)| (t.view.clone(), Some(*id) == surface.selected.get()))
            .collect();
        for (view, selected) in views {
            view.set_visible(i32::from(selected));
        }
        surface.sync_browser_views();
        self.refresh_surface(surface);
        surface.window.layout();
        taskbar::selected_task(self, surface);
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
        if surface.window.is_closed() != 0 {
            return;
        }
        if let Some(tab) = surface.selected.get().and_then(|id| self.tab(id)) {
            surface.set_title(tab.label());
            if surface.key == modules::BROWSER {
                surface.controls.refresh(self, surface);
            }
        }
    }

    fn detach(&self, id: i32) {
        ipc::revoke(id);
        let was_active = self.tabs.borrow().active() == Some(id);
        let removed = self.tabs.borrow_mut().remove(id);
        let Some(tab) = removed else { return };
        let surface = tab.surface;
        tab.scripts.close();
        tab.view.set_visible(0);
        self.closing.borrow_mut().insert(id, tab.view.clone());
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
        if sibling.is_none() {
            if surface.key == modules::BROWSER && !self.quitting.get() {
                if self.open_in(Rc::clone(&self.normal), HOME).is_none() {
                    FAILED.set(true);
                    self.close_all();
                    return;
                }
            } else {
                surface.window.close();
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
        let view = self.closing.borrow_mut().remove(&id);
        if let Some(view) = view {
            if let Some(browser) = view.browser()
                && let Some(host) = browser.host()
            {
                host.close_browser(1);
            }
            view.detach();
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
                    && let Some(host) = tab.view.browser().and_then(|b| b.host())
                {
                    tab.surface.closing.set(None);
                    host.close_browser(0);
                }
            }
            Action::Detach(id) => self.detach(id),
            Action::CloseDetached(id) => {
                let removed = self.tabs.borrow_mut().remove(id);
                if let Some(tab) = removed {
                    tab.scripts.close();
                    tab.surface.window.close();
                }
            }
            Action::AttachPopup {
                browser,
                surface_key,
                session,
                address,
            } => {
                if self.tab(browser.identifier()).is_none()
                    && let Some(surface) = self.ensure_surface(&surface_key)
                {
                    let _ = self.attach(&BrowserView::new(browser), &address, session, surface);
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
                }
            }
            Action::Cancel => {
                let Some(tab) = self.active() else {
                    return;
                };
                tab.surface.finish_edit();
                tab.surface.window.layout();
                self.focus_content();
            }
            Action::Submit => {
                let Some(tab) = self.active() else { return };
                let address = tab.surface.controls.address.text();
                let input = CefString::from(address.as_str()).to_string();
                let provider = PROVIDERS[tab.session.library.provider_index().unwrap_or_default()];
                if let Some(link) = tab.session.parse_link(&input) {
                    if !self.dispatch_link(&link) {
                        tab.surface.controls.address.select_all();
                    }
                } else if let Some(address) = navigation::resolve_with(&input, provider) {
                    self.navigate(&address);
                } else {
                    tab.surface.controls.address.select_all();
                }
            }
            Action::Desk => {
                self.show_desk();
            }
            Action::SyncBar => self.sync_bar(),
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
                    } else if let Some(browser) = tab.view.browser() {
                        if matches!(change, Change::RemoveBookmark(_)) {
                            self.bookmarks_changed(&tab.session);
                        }
                        browser.reload_ignore_cache();
                    }
                }
            }
            Action::Back | Action::Forward | Action::Reload => {
                if let Some(browser) = self.active().and_then(|t| t.view.browser()) {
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
                    let window = &tab.surface.window;
                    match action {
                        Action::CloseWindow => window.close(),
                        Action::Minimize => tab.surface.minimize(),
                        _ => tab.surface.toggle_fullscreen(),
                    }
                }
            }
            Action::Quit => self.close_all(),
            Action::Test => self.test.step(self),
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
            Action::Ui(key, command) => self.handle_ui_command(&key, command),
            Action::UiLayout(key, report) => {
                if let Some(surface) = self.surface_for(&key) {
                    surface.controls.apply_layout_report(report);
                    surface.sync_app_view();
                    if key == modules::BROWSER {
                        surface.controls.queue_resize(surface.content_size().0);
                    }
                }
            }
            Action::Taskbar(command) => taskbar::command(self, command),
            Action::TaskbarLayout(layout) => taskbar::apply_layout(self, layout),
            Action::ResizeBrowser => {
                if let Some(surface) = self.surface_for(modules::BROWSER) {
                    let width = surface.content_size().0;
                    surface.controls.resize(self, &surface, width);
                }
            }
            Action::RefreshDownloads => self.transfers.refresh(self),
        }
    }

    fn handle_ui_command(&self, key: &str, command: UiCommand) {
        let Some(surface) = self.surface_for(key) else {
            return;
        };
        match command {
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
            UiCommand::AddressFocusChanged { focused } => surface.controls.set_focused(focused),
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
            UiCommand::OpenSettings { surface_key } => {
                let Some(target_key) = settings_surface_key(&surface_key, key) else {
                    return;
                };
                let Some(target) = self.surface_for(target_key) else {
                    return;
                };
                target.controls.toggle_settings(true);
                target.controls.push_snapshot(self, &target);
            }
            UiCommand::CloseSurface { surface_key } => {
                if settings_surface_key(&surface_key, key).is_some()
                    && let Some(target) = self.surface_for(key)
                {
                    let approved = self.can_close_in(key) != 0;
                    diagnostics::record(
                        "native.surface.close_answer",
                        json!({"surface": key, "requested_surface": surface_key, "approved": approved}),
                    );
                    if approved {
                        target.window.approve_close();
                    } else {
                        target.window.retry_close_after_deferred_cef_close();
                    }
                }
            }
            UiCommand::SurfaceClosed { surface_key } => {
                if settings_surface_key(&surface_key, key).is_some()
                    && self.surface_for(key).is_some()
                {
                    let Some(target) = self.surface_for(key) else {
                        return;
                    };
                    target.window.mark_closed();
                    self.window_gone(key);
                }
            }
            UiCommand::SurfaceFocused {
                surface_key,
                focused,
            } if focused => {
                if settings_surface_key(&surface_key, key).is_some()
                    && let Some(target) = self.surface_for(key)
                    && let Some(id) = target.selected.get()
                {
                    self.tabs.borrow_mut().select(id);
                    Action::SyncBar.later();
                }
            }
            UiCommand::SurfaceFocused { .. } => {}
            UiCommand::SurfaceState {
                surface_key,
                focused,
                visible,
                minimized,
                fullscreen,
            } => {
                if settings_surface_key(&surface_key, key).is_some()
                    && let Some(target) = self.surface_for(key)
                {
                    target
                        .window
                        .update_state(focused, visible, minimized, fullscreen);
                    if focused {
                        if let Some(id) = target.selected.get() {
                            self.tabs.borrow_mut().select(id);
                        }
                        Action::SyncBar.later();
                    }
                    taskbar::sync(self);
                }
            }
            UiCommand::CloseSettings => {
                surface.controls.toggle_settings(false);
                surface.controls.push_snapshot(self, &surface);
            }
            UiCommand::OpenOverviewMenu => self.perform(Action::Overview),
            UiCommand::OpenOverflowMenu => self.perform(Action::Menu),
        }
    }

    fn sync_bar(&self) {
        taskbar::sync(self);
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

    fn navigate(&self, address: &str) {
        if let Some(tab) = self.active()
            && let Some(frame) = tab.view.browser().and_then(|b| b.main_frame())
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
        fn on_before_popup(&self, browser:Option<&mut Browser>, frame:Option<&mut Frame>,
            _popup_id:i32, target:Option<&CefString>, _name:Option<&CefString>,
            _disposition:WindowOpenDisposition, gesture:i32, _features:Option<&PopupFeatures>,
            window:Option<&mut WindowInfo>, client:Option<&mut Option<Client>>, _settings:Option<&mut BrowserSettings>,
            _extra:Option<&mut Option<DictionaryValue>>, _access:Option<&mut i32>)->i32 {
            let (Some(shell),Some(browser))=(current(),browser) else {return 0;};
            let url=target.map(|s|s.to_string()).unwrap_or_default();
            if shell.intercept_app(browser.identifier(), &url,
                gesture!=0 && frame.is_some_and(|f| f.is_main()!=0)) { return 1; }
            if let (Some(tab),Some(info))=(shell.tab(browser.identifier()),window) {
                let viewport=tab.surface.controls.viewport_bounds(&tab.surface);
                *info=WindowInfo::default().set_as_child(tab.surface.container_handle(),&Rect{x:0,y:0,width:viewport.width.max(1),height:viewport.height.max(1)});
                info.runtime_style=RuntimeStyle::ALLOY;
                if let Some(client)=client { *client=Some(DesktopClient::new(Arc::clone(&tab.session.library))); }
                shell.pending_popups.borrow_mut().push_back(PendingPopup{surface_key:tab.surface.key.clone(),session:Rc::clone(&tab.session),address:url});
            }
            0
        }
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            diagnostics::load("browser.created", browser.as_deref(), None, json!({}));
            BROWSERS.set(BROWSERS.get()+1);
            if let (Some(shell),Some(browser))=(current(),browser)
                && !shell.creating_sync.get()
                && shell.tab(browser.identifier()).is_none()
                && let Some(popup)=shell.pending_popups.borrow_mut().pop_front() {
                Action::AttachPopup{browser:browser.clone(),surface_key:popup.surface_key,session:popup.session,address:popup.address}.later();
            }
        }
        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            if let (Some(shell),Some(browser)) = (current(),browser) {
                let id=browser.identifier();
                let tab = shell.tab(id);
                let closing = tab.as_ref().is_some_and(|t|t.surface.closing.get()==Some(id));
                let attached = tab.as_ref().is_some_and(|t|t.view.is_attached()!=0);
                diagnostics::load("browser.do_close", Some(browser), None, json!({
                    "tab_exists": tab.is_some(),
                    "surface_closing": closing,
                    "view_attached": attached,
                    "quitting": shell.quitting.get(),
                }));
                if shell.quitting.get() {
                    return 0;
                }
                if closing {
                    let tab = shell.tabs.borrow().get(id).cloned();
                    if tab.is_some_and(|t| t.view.is_attached()==0) {
                        Action::CloseDetached(id).later();
                        return 1;
                    }
                } else if shell.tabs.borrow().get(id).is_some() {
                    Action::Detach(id).later();
                    return 1;
                }
            }
            0
        }
        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(b)=browser.as_deref(){ipc::revoke(b.identifier());}
            diagnostics::load("browser.before_close", browser.as_deref(), None, json!({
                "browser_count_before": BROWSERS.get(),
            }));
            BROWSERS.set(BROWSERS.get().saturating_sub(1));
            diagnostics::load("browser.closed", browser.as_deref(), None, json!({
                "browser_count_after": BROWSERS.get(),
            }));
            if let (Some(shell), Some(browser)) = (current(), browser) {
                let owner = shell.browser_surfaces.borrow_mut().remove(&browser.identifier());
                if let Some(surface) = owner {
                    shell.stop_closed_surface(&surface);
                }
            }
            if BROWSERS.get()==0 { super::stop_message_loop(); }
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
            if frame.is_none_or(|frame| frame.is_main() == 0) { return; }
            if let (Some(shell),Some(browser),Some(url))=(current(),browser,url)
                && let Some(tab)=shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                let url=url.to_string();
                let address=tab.session.library.page(&url).map_or(url,|p|p.address().to_owned());
                if tab.address != address {
                    tab.address=address;
                    tab.bookmarked = tab.surface.key == modules::BROWSER &&
                        tab.session.library.bookmarked(&tab.address).unwrap_or(false);
                    Action::Refresh(browser.identifier()).later();
                }
            }
        }
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            diagnostics::load("page.title", browser.as_deref(), None, json!({"has_title": title.is_some()}));
            let (Some(shell),Some(browser),Some(title))=(current(),browser,title) else { return };
            let title=title.to_string();
            if let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                tab.title=title.clone();
                if !tab.session.profile.is_private() && let Err(e)=tab.session.library.update_title(&tab.address,&title) {eprintln!("Cannot update history title: {e}");}
                Action::Refresh(browser.identifier()).later();
            }
            if shell.options.smoke && title == SMOKE_TITLE {
                SMOKE_PASSED.set(true);
                println!("CEF renderer confirmed JavaScript and animation frames");
                Action::Quit.later();
            }
        }
    }
}
