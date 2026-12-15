mod acceptance;
mod controls;
mod downloads;
mod local;

use super::{BROWSERS, FAILED, SMOKE_PASSED};
use cef::*;
use controls::Controls;
use fde2e_browser::{
    LaunchOptions, SMOKE_TITLE,
    library::{Change, Library, PROVIDERS, Page},
    navigation::{self, HOME, TabSet},
};
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSEventType};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

thread_local! {
    // All CEF Views and AppKit events run on the main thread. Clone the Rc
    // before calling CEF, which can re-enter a delegate synchronously.
    static SHELL: RefCell<Option<Rc<Shell>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Shell>> {
    SHELL.with_borrow(Clone::clone)
}

pub(super) fn create(options: Rc<LaunchOptions>) -> bool {
    window_create_top_level(Some(&mut DesktopWindow::new(options))).is_some()
}

pub(super) fn release() {
    SHELL.take();
}

pub(super) fn close_window() {
    if let Some(shell) = current() {
        shell.window.close();
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    New,
    Select(i32),
    Close(i32),
    Detach(i32),
    ReleaseView(i32),
    Back,
    Forward,
    Reload,
    Edit,
    Submit,
    Cancel,
    Home,
    Bookmark,
    Library(Page),
    ChangeLibrary(i32, Change),
    Overview,
    Menu,
    Redraw,
    RefreshDownloads,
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
    if event.r#type() != NSEventType::KeyDown {
        return false;
    }
    let flags = event.modifierFlags();
    if !flags.contains(Flags::Command) || flags.intersects(Flags::Option | Flags::Control) {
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
    let action = match key.as_str() {
        "t" => Action::New,
        "w" if flags.contains(Flags::Shift) => Action::Quit,
        "w" => match shell.tabs.borrow().active() {
            Some(id) => Action::Close(id),
            None => return false,
        },
        "q" => Action::Quit,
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
            let entry = if index == 8 {
                tabs.entries().last()
            } else {
                tabs.entries().get(index)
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
    view: BrowserView,
    address: String,
    title: String,
}

impl Tab {
    fn label(&self) -> &str {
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
    window: Window,
    content: Panel,
    controls: Controls,
    options: Rc<LaunchOptions>,
    tabs: RefCell<TabSet<Tab>>,
    closing: RefCell<std::collections::HashMap<i32, BrowserView>>,
    window_close_id: Cell<Option<i32>>,
    test: acceptance::Driver,
    library: Arc<Library>,
    transfers: downloads::Transfers,
}

impl Shell {
    fn setup(window: &Window, options: Rc<LaunchOptions>) -> Option<Rc<Self>> {
        let layout = window.set_to_box_layout(Some(&BoxLayoutSettings {
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        let content = panel_create(None)?;
        content.set_to_fill_layout()?;
        window.add_child_view(Some(&mut View::from(&content)));
        layout.set_flex_for_view(Some(&mut View::from(&content)), 1);
        let controls = Controls::install(window)?;
        let library = match Library::open(&options.data_dir) {
            Ok(library) => Arc::new(library),
            Err(error) => {
                eprintln!("Unable to open the browser library: {error}");
                return None;
            }
        };
        if !local::register(Arc::clone(&library)) {
            return None;
        }
        let shell = Rc::new(Shell {
            window: window.clone(),
            content,
            controls,
            options,
            tabs: RefCell::default(),
            closing: RefCell::default(),
            window_close_id: Cell::new(None),
            test: acceptance::Driver::default(),
            transfers: downloads::Transfers::default(),
            library,
        });
        SHELL.set(Some(Rc::clone(&shell)));
        shell.open(&shell.options.url)?;
        window.show();
        shell.focus_content();
        Some(shell)
    }

    fn open(&self, address: &str) -> Option<()> {
        let view = browser_view_create(
            Some(&mut DesktopClient::new()),
            Some(&CefString::from(self.library.document(address).as_str())),
            Some(&BrowserSettings::default()),
            None,
            None,
            Some(&mut ContentView::new()),
        )?;
        self.attach(&view, address)
    }

    fn attach(&self, view: &BrowserView, address: &str) -> Option<()> {
        self.content.add_child_view(Some(&mut View::from(view)));
        let Some(browser) = view.browser() else {
            self.content.remove_child_view(Some(&mut View::from(view)));
            return None;
        };
        self.tabs.borrow_mut().insert(
            browser.identifier(),
            Tab {
                view: view.clone(),
                address: address.into(),
                title: String::new(),
            },
        );
        self.activate();
        Some(())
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
        self.controls.set_editing(false);
        let tabs = self.tabs.borrow();
        let views = tabs
            .entries()
            .iter()
            .map(|(id, t)| (t.view.clone(), Some(*id) == tabs.active()))
            .collect::<Vec<_>>();
        drop(tabs);
        for (view, selected) in views {
            view.set_visible(i32::from(selected));
        }
        self.redraw();
        self.focus_content();
    }

    fn redraw(&self) {
        if self.window.is_closed() != 0 {
            return;
        }
        if let Some(tab) = self.active() {
            self.window.set_title(Some(&CefString::from(tab.label())));
        }
        self.controls.refresh(self);
        self.window.layout();
    }

    fn detach(&self, id: i32) {
        let removed = self.tabs.borrow_mut().remove(id);
        let Some(tab) = removed else { return };
        tab.view.set_visible(0);
        self.closing.borrow_mut().insert(id, tab.view);
        if self.tabs.borrow().active().is_none() && self.open(HOME).is_none() {
            FAILED.set(true);
            self.window.close();
            return;
        }
        self.activate();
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
        if let Some(view) = view {
            self.content.remove_child_view(Some(&mut View::from(&view)));
        }
    }

    fn perform(&self, action: Action) {
        if self.window.is_closed() != 0 {
            return;
        }
        match action {
            Action::New => {
                if self.open(HOME).is_none() {
                    eprintln!("Unable to create a tab");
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
                self.window_close_id.set(None);
                let tab = self.tabs.borrow().get(id).cloned();
                if let Some(host) = tab.and_then(|t| t.view.browser()).and_then(|b| b.host()) {
                    host.close_browser(0);
                }
            }
            Action::Detach(id) => self.detach(id),
            Action::ReleaseView(id) => self.release_view(id),
            Action::Edit => {
                if let Some(tab) = self.active() {
                    self.controls.edit(&self.window, &tab.address);
                }
            }
            Action::Cancel => {
                self.controls.set_editing(false);
                self.window.layout();
                self.focus_content();
            }
            Action::Submit => {
                let input = CefString::from(&self.controls.address.text()).to_string();
                let provider = PROVIDERS[self.library.provider_index().unwrap_or_default()];
                if let Some(address) = navigation::resolve_with(&input, provider) {
                    self.navigate(&address);
                } else {
                    self.controls.address.select_all(0);
                }
            }
            Action::Home => self.navigate(HOME),
            Action::Bookmark => {
                if let Some(tab) = self.active() {
                    if let Err(e) = self.library.toggle_bookmark(&tab.address, &tab.title) {
                        eprintln!("Cannot save bookmark: {e}");
                    }
                    self.redraw();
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
                            self.transfers.control(row, operation);
                        }
                    } else if let Err(e) = self.library.apply(change) {
                        eprintln!("Cannot update the browser library: {e}");
                    } else if let Some(browser) = tab.view.browser() {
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
            Action::Overview | Action::Menu => self.controls.menu(self, action),
            Action::Quit => self.window.close(),
            Action::Redraw => self.redraw(),
            Action::RefreshDownloads => self.transfers.refresh(self),
            Action::Test => self.test.step(self),
        }
    }

    fn navigate(&self, address: &str) {
        if let Some(frame) = self
            .active()
            .and_then(|t| t.view.browser())
            .and_then(|b| b.main_frame())
        {
            self.perform(Action::Cancel);
            frame.load_url(Some(&CefString::from(
                self.library.document(address).as_str(),
            )));
        }
    }

    fn can_close(&self) -> i32 {
        let views: Vec<_> = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .map(|(_, t)| t.view.clone())
            .collect();
        for view in views {
            if let Some(browser) = view.browser()
                && let Some(host) = browser.host()
                && host.is_ready_to_be_closed() == 0
            {
                self.window_close_id.set(Some(browser.identifier()));
                if host.try_close_browser() == 0 {
                    return 0;
                }
            }
        }
        1
    }
}

wrap_window_delegate! {
    struct DesktopWindow { options: Rc<LaunchOptions> }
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
            if window.and_then(|w| Shell::setup(w, Rc::clone(&self.options))).is_none() {
                FAILED.set(true);
                quit_message_loop();
            }
        }
        fn on_window_bounds_changed(&self, _window: Option<&mut Window>, _bounds: Option<&Rect>) {
            Action::Redraw.later();
        }
        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            current().map_or(1,|shell|shell.can_close())
        }
        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            release();
        }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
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
        fn on_popup_browser_view_created(&self, _view: Option<&mut BrowserView>, popup: Option<&mut BrowserView>, is_devtools: i32) -> i32 {
            if is_devtools==0 && let (Some(shell), Some(view)) = (current(), popup) {
                return i32::from(shell.attach(view, "").is_some());
            }
            0
        }
    }
}

wrap_client! {
    struct DesktopClient;
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(WindowLifetime::new()) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(PageDisplay::new()) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(local::Visits::new()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(downloads::WebDownloads::new()) }
        fn request_handler(&self) -> Option<RequestHandler> { Some(local::LocalNavigation::new()) }
    }
}

wrap_life_span_handler! {
    struct WindowLifetime;
    impl LifeSpanHandler {
        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            BROWSERS.set(BROWSERS.get()+1);
        }
        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            if let (Some(shell),Some(browser)) = (current(),browser) {
                let id=browser.identifier();
                if shell.window_close_id.get()!=Some(id) && shell.tabs.borrow().get(id).is_some() {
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
                tab.address=shell.library.page(&url).map_or(url,|p|p.address().to_owned());
                Action::Redraw.later();
            }
        }
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let (Some(shell),Some(browser),Some(title))=(current(),browser,title) else { return };
            let title=title.to_string();
            if let Some(tab) = shell.tabs.borrow_mut().get_mut(browser.identifier()) {
                tab.title=title.clone();
                if let Err(e)=shell.library.update_title(&tab.address,&title) {eprintln!("Cannot update history title: {e}");}
                Action::Redraw.later();
            }
            if shell.options.navigation_test {
                shell.test.on_title(&title);
            } else if shell.options.smoke && title == SMOKE_TITLE {
                SMOKE_PASSED.set(true);
                println!("CEF renderer confirmed JavaScript and animation frames");
                Action::Quit.later();
            }
        }
    }
}
