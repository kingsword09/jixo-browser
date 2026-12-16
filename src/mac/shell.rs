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
use profiles::Session;
use windows::{DesktopWindow, Surface};

use super::{BROWSERS, FAILED, SMOKE_PASSED};
use cef::*;
use controls::Controls;
use fde2e_browser::library::Library;
use fde2e_browser::{
    LaunchOptions, SMOKE_TITLE,
    library::{Change, PROVIDERS, Page},
    modules::{self, Link},
    navigation::{self, HOME, TabSet},
};
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSEventType};
use std::sync::Arc;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

thread_local! {
    // All CEF Views and AppKit events run on the main thread. Clone the Rc
    // before calling CEF, which can re-enter a delegate synchronously.
    static SHELL: RefCell<Option<Rc<Shell>>> = const { RefCell::new(None) };
    // AppKit may make a sibling key briefly while leaving a fullscreen Space.
    // A later click or explicit activation always wins over focus restoration.
    static FOCUS_INTENT: Cell<u64> = const { Cell::new(0) };
}

fn current() -> Option<Rc<Shell>> {
    SHELL.with_borrow(Clone::clone)
}

pub(super) fn create(options: Rc<LaunchOptions>) -> bool {
    window_create_top_level(Some(&mut DesktopWindow::new(
        desk::surface_key(options.start_url()).into(),
        Some(options),
    )))
    .is_some()
}

pub(super) fn release() {
    if let Some(shell) = SHELL.take() {
        for (_, tab) in shell.tabs.borrow().entries() {
            tab.scripts.close();
        }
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

pub(super) fn taskbar_button(number: isize, close: bool) {
    Action::Task(number, close).later();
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

#[derive(Clone, Copy, Debug)]
enum Action {
    New,
    NewPrivate,
    NewNormal,
    Select(i32),
    Close(i32),
    Detach(i32),
    ReleaseView(i32),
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
    Task(isize, bool),
    Manager,
    Bookmark,
    Library(Page),
    ChangeLibrary(i32, Change),
    Overview,
    Menu,
    Refresh(i32),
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
        post_task(ThreadId::UI, Some(&mut Command::new(self)));
    }
}

wrap_task! {
    struct Command { action: Action }
    impl Task {
        fn execute(&self) {
            if let Some(shell) = current() {
                shell.perform(self.action);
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
    view: BrowserView,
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

struct Shell {
    taskbar: taskbar::State,
    windows: RefCell<std::collections::HashMap<String, Rc<Surface>>>,
    options: Rc<LaunchOptions>,
    tabs: RefCell<TabSet<Tab>>,
    closing: RefCell<std::collections::HashMap<i32, (BrowserView, Panel)>>,
    test: acceptance::Driver,
    normal: Rc<Session>,
    apps: RefCell<fde2e_browser::apps::Catalog>,
    manager: manager::State,
    opening: RefCell<profiles::Opening>,
    loading_apps: RefCell<std::collections::HashSet<String>>,
    transfers: downloads::Transfers,
}

impl Shell {
    fn setup(window: &Window, options: Rc<LaunchOptions>) -> Option<Rc<Self>> {
        let first = desk::surface_key(options.start_url());
        let surface = Surface::new(first, window)?;
        let normal = Session::bind(
            options.profile.clone(),
            request_context_get_global_context()?,
            &options,
            &options.apps,
            None,
        )?;
        let shell = Rc::new(Shell {
            taskbar: taskbar::State::default(),
            windows: RefCell::new(std::collections::HashMap::from([(
                first.to_string(),
                surface,
            )])),
            apps: RefCell::new(options.apps.clone()),
            manager: manager::State::default(),
            options,
            tabs: RefCell::default(),
            closing: RefCell::default(),
            test: acceptance::Driver::default(),
            transfers: downloads::Transfers::default(),
            normal,
            opening: RefCell::default(),
            loading_apps: RefCell::default(),
        });
        SHELL.set(Some(Rc::clone(&shell)));
        if let Some(id) = &shell.options.selected_app {
            shell.open(shell.options.start_url())?;
            shell.activate_app(id, true).then_some(())?;
            if shell.options.bundle_test {
                Action::Test.later();
            }
        } else if shell.options.manager_test.is_some() || shell.options.windows_test {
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

    /// Register initialization while the view is blank. The first destination
    /// may load only after CEF has acknowledged the registration for this view.
    fn open_scripted(&self, address: &str, initializer: &str) -> Option<()> {
        self.open("about:blank")?;
        let tab = self.active()?;
        let browser = tab.view.browser()?;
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
                && let Some(frame) = tab.view.browser().and_then(|b| b.main_frame())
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
        let view = browser_view_create(
            Some(&mut DesktopClient::new(Arc::clone(&session.library))),
            Some(&CefString::from(session.library.document(address).as_str())),
            Some(&BrowserSettings::default()),
            None,
            Some(&mut session.context.clone()),
            Some(&mut ContentView::new()),
        )?;
        self.attach(&view, address, session, surface)
    }

    // CEF registers a theme observer per profile in each widget. Off-the-record
    // contexts may use the same theme service. Only mount one session at a
    // time, retaining the BrowserView objects and their live documents.
    fn mount_session(&self, surface: &Surface, session: &Rc<Session>) {
        if surface
            .mounted
            .borrow()
            .upgrade()
            .is_some_and(|old| Rc::ptr_eq(&old, session))
        {
            return;
        }
        let views: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| t.surface.key == surface.key)
            .map(|(_, t)| (t.view.clone(), Rc::ptr_eq(&t.session, session)))
            .collect();
        for (view, _) in &views {
            if view.is_attached() != 0 {
                view.set_visible(0);
            }
        }
        surface.content.remove_all_child_views();
        surface.mounted.replace(Rc::downgrade(session));
        for (view, belongs) in views {
            if belongs {
                surface.content.add_child_view(Some(&mut View::from(&view)));
            }
        }
    }

    fn attach(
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
        surface.content.add_child_view(Some(&mut View::from(view)));
        let Some(browser) = view.browser() else {
            surface
                .content
                .remove_child_view(Some(&mut View::from(view)));
            self.activate();
            return None;
        };
        self.tabs.borrow_mut().insert(
            browser.identifier(),
            Tab {
                bookmarked: surface.key == modules::BROWSER
                    && session.library.bookmarked(address).unwrap_or(false),
                surface,
                return_to,
                scripts: javascript::Scripts::default(),
                session,
                view: view.clone(),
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
        if let Some(tab) = self.active() {
            tab.view.request_focus();
        }
    }

    fn activate(&self) {
        let Some(tab) = self.active() else { return };
        let surface = &tab.surface;
        FOCUS_INTENT.set(FOCUS_INTENT.get().wrapping_add(1));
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
        self.refresh_surface(surface);
        surface.window.layout();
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
        let was_active = self.tabs.borrow().active() == Some(id);
        let removed = self.tabs.borrow_mut().remove(id);
        let Some(tab) = removed else { return };
        let surface = tab.surface;
        tab.scripts.close();
        tab.view.set_visible(0);
        self.closing
            .borrow_mut()
            .insert(id, (tab.view, surface.content.clone()));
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
            if surface.key == modules::BROWSER {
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
        // A synchronous drop can invalidate a GPU overlay still on screen.
        // Leave the hidden view in the hierarchy until the next frames commit.
        if post_delayed_task(
            ThreadId::UI,
            Some(&mut Command::new(Action::ReleaseView(id))),
            150,
        ) == 0
        {
            self.release_view(id);
        }
    }

    fn release_view(&self, id: i32) {
        let view = self.closing.borrow_mut().remove(&id);
        if let Some((view, content)) = view
            && view.is_attached() != 0
        {
            content.remove_child_view(Some(&mut View::from(&view)));
        }
    }

    fn perform(&self, action: Action) {
        if self.windows.borrow().is_empty() && !matches!(action, Action::ReleaseView(_)) {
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
            Action::ReleaseView(id) => self.release_view(id),
            Action::CloseDetached(id) => {
                // Drop the last view reference outside the CEF callback and the
                // RefCell borrow so destruction can synchronously notify us.
                let removed = self.tabs.borrow_mut().remove(id);
                if let Some(tab) = removed {
                    tab.scripts.close();
                    tab.surface.window.close();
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
                    tab.surface.controls.edit(&tab.surface.window, &tab.address);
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
                let input = CefString::from(&tab.surface.controls.address.text()).to_string();
                let provider = PROVIDERS[tab.session.library.provider_index().unwrap_or_default()];
                if let Some(link) = tab.session.parse_link(&input) {
                    if !self.dispatch_link(&link) {
                        tab.surface.controls.address.select_all(0);
                    }
                } else if let Some(address) = navigation::resolve_with(&input, provider) {
                    self.navigate(&address);
                } else {
                    tab.surface.controls.address.select_all(0);
                }
            }
            Action::Desk => {
                self.show_desk();
            }
            Action::SyncBar => self.sync_bar(),
            Action::Task(number, close) => self.task(number, close),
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
            Action::Overview | Action::Menu => self.surface().controls.menu(self, action),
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
            Action::Refresh(id) => {
                if let Some(tab) = self.tab(id) {
                    self.refresh_surface(&tab.surface);
                }
            }
            Action::ResizeBrowser => {
                if let Some(surface) = self.surface_for(modules::BROWSER)
                    && surface.window.is_closed() == 0
                {
                    surface.controls.resize(surface.window.size().width);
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
        let windows = self.windows.borrow();
        let Some(surface) = windows.values().find(|surface| {
            surface
                .native()
                .is_some_and(|window| window.windowNumber() == number)
        }) else {
            return;
        };
        let Some(window) = surface.native() else {
            return;
        };
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        window.makeKeyAndOrderFront(None);
        let alert = objc2_app_kit::NSAlert::new(mtm);
        alert.setMessageText(&objc2_foundation::NSString::from_str("应用设置"));
        alert.setInformativeText(&objc2_foundation::NSString::from_str(&format!(
            "应用：{}\n模块：{}\n\n这里集中管理该应用的窗口、存储和权限。",
            surface.title.borrow(),
            surface.key
        )));
        alert.setAlertStyle(objc2_app_kit::NSAlertStyle::Informational);
        alert.addButtonWithTitle(&objc2_foundation::NSString::from_str("完成"));
        alert.runModal();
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

wrap_browser_view_delegate! {
    struct ContentView {}
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
        fn delegate_for_popup_browser_view(&self, _view: Option<&mut BrowserView>, _settings: Option<&BrowserSettings>, _client: Option<&mut Client>, _is_devtools: i32) -> Option<BrowserViewDelegate> {
            Some(ContentView::new())
        }
        fn on_popup_browser_view_created(&self, parent: Option<&mut BrowserView>, popup: Option<&mut BrowserView>, is_devtools: i32) -> i32 {
            if is_devtools==0 && let (Some(shell), Some(view)) = (current(), popup)
                && let Some(opener) = parent.and_then(|p|p.browser())
                && let Some(tab) = shell.tab(opener.identifier()) {
                let surface=tab.surface;
                let session=tab.session;
                return i32::from(shell.attach(view, "", session,surface).is_some());
            }
            0
        }
    }
}

wrap_client! {
    struct DesktopClient { library: Arc<Library> }
    impl Client {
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
            _window:Option<&mut WindowInfo>, _client:Option<&mut Option<Client>>, _settings:Option<&mut BrowserSettings>,
            _extra:Option<&mut Option<DictionaryValue>>, _access:Option<&mut i32>)->i32 {
            let (Some(shell),Some(browser))=(current(),browser) else {return 0;};
            let url=target.map(|s|s.to_string()).unwrap_or_default();
            i32::from(shell.intercept_app(browser.identifier(), &url,
                gesture!=0 && frame.is_some_and(|f| f.is_main()!=0)))
        }
        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            BROWSERS.set(BROWSERS.get()+1);
        }
        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            if let (Some(shell),Some(browser)) = (current(),browser) {
                let id=browser.identifier();
                if shell.tab(id).is_some_and(|t|t.surface.closing.get()==Some(id)) {
                    // A detached view has no native window to notify after beforeunload.
                    let tab = shell.tabs.borrow().get(id).cloned();
                    if tab.is_some_and(|t| t.view.is_attached()==0) {
                        Action::CloseDetached(id).later();
                        return 1;
                    }
                } else if shell.tabs.borrow().get(id).is_some() {
                    // Alloy's default close action closes the whole window. Detach
                    // the individual view on the next UI tick after beforeunload.
                    Action::Detach(id).later();
                    return 1;
                }
            }
            0
        }
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            BROWSERS.set(BROWSERS.get().saturating_sub(1));
            if BROWSERS.get()==0 { quit_message_loop(); }
        }
    }
}

wrap_display_handler! {
    struct PageDisplay;
    impl DisplayHandler {
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if !frame.is_some_and(|f|f.is_main()!=0) { return; }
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
            let (Some(shell),Some(browser),Some(title))=(current(),browser,title) else { return };
            let title=title.to_string();
            if let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                tab.title=title.clone();
                if !tab.session.profile.is_private() && let Err(e)=tab.session.library.update_title(&tab.address,&title) {eprintln!("Cannot update history title: {e}");}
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
            } else if shell.options.smoke && !shell.options.windows_test && !shell.options.bundle_test && shell.options.manager_test.is_none() && title == SMOKE_TITLE {
                if shell.options.benchmark_tabs.is_some() && let Some(surface) = shell.surface_for(modules::BROWSER) {
                    println!("Browser resize rebuilds={} visible_tabs={}",surface.controls.resize_rebuilds.get(),surface.controls.visible_tab_count());
                }
                SMOKE_PASSED.set(true);
                println!("CEF renderer confirmed JavaScript and animation frames");
                Action::Quit.later();
            }
        }
    }
}
