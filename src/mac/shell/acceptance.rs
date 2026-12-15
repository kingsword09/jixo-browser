//! Runs only with the isolated loopback navigation fixture. No debugging port,
//! web-exposed host commands or global macOS input permissions are required.
mod bundle;
pub(super) mod javascript;
mod manager;
mod modules;
mod ports;
mod profiles;
mod routes;
mod windows;
use super::{Action, Command, HOME, SMOKE_PASSED, Shell};
use cef::*;
use fde2e_browser::library::{Page, downloads::Status};
use std::cell::Cell;

#[derive(Default)]
pub(super) struct Driver {
    pub(super) system_handler: Cell<bool>,
    previous_port: std::cell::RefCell<Option<(super::ports::Ports, fde2e_browser::message::Port)>>,
    replies: std::cell::RefCell<Vec<(&'static str, fde2e_browser::javascript::Outcome)>>,
    stage: Cell<u8>,
    original: Cell<i32>,
    other_bounds: Cell<Option<[i32; 4]>>,
    strip_rebuilds: Cell<u32>,
    polls: Cell<u16>,
    resolving_link: Cell<bool>,
}

fn click(browser: &Browser, x: i32, y: i32) {
    if let Some(host) = browser.host() {
        let mouse = MouseEvent { x, y, modifiers: 0 };
        host.send_mouse_click_event(Some(&mouse), MouseButtonType::LEFT, 0, 1);
        host.send_mouse_click_event(Some(&mouse), MouseButtonType::LEFT, 1, 1);
    }
}

// Resolve the actual target in the rendered document after two animation
// frames. Title notification alone is too early to dispatch a mouse event.
fn click_local_link(
    shell: &Shell,
    browser: &Browser,
    page: Page,
    title: &str,
    selector: &str,
) -> bool {
    let Some(frame) = browser.main_frame() else {
        return false;
    };
    let Some(tab) = shell.active() else {
        return false;
    };
    if tab
        .session
        .library
        .page(&CefString::from(&frame.url()).to_string())
        != Some(page)
        || browser.is_loading() != 0
    {
        return false;
    }
    if let Some(coords) = title.strip_prefix("target@")
        && let Some((x, y)) = coords.split_once(',')
        && let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>())
    {
        click(browser, x, y);
        return true;
    }
    if title == page.name() {
        let probe = format!(
            r#"requestAnimationFrame(() => requestAnimationFrame(() => {{
          const el = document.querySelector('{selector}');
          if (!el) return;
          const r = el.getBoundingClientRect();
          document.title = 'target@' + Math.round(r.x+r.width/2) + ',' + Math.round(r.y+r.height/2);
        }}))"#
        );
        frame.execute_java_script(Some(&CefString::from(probe.as_str())), None, 1);
    }
    false
}

fn cancel_fixture_dialog() -> bool {
    use objc2_app_kit::{NSApplication, NSSavePanel};
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return false;
    };
    let windows = NSApplication::sharedApplication(mtm).windows();
    for i in 0..windows.count() {
        let window = windows.objectAtIndex(i);
        if let Some(panel) = window.downcast_ref::<NSSavePanel>()
            && panel.isVisible()
            && panel
                .nameFieldStringValue()
                .to_string()
                .starts_with("fde2e-dialog-fixture")
        {
            // The disposable test process owns this panel. AppKit accepts nil as sender.
            unsafe {
                panel.cancel(None);
            }
            return true;
        }
    }
    false
}

impl Driver {
    pub(super) fn on_title(&self, title: &str, start: &str) {
        if self.stage.get() == 0 && title == start {
            self.stage.set(1);
            Action::Test.later();
        }
    }

    fn advance(&self) {
        self.stage.set(self.stage.get() + 1);
        self.polls.set(0);
    }

    pub(super) fn step(&self, shell: &Shell) {
        if shell.options.windows_test {
            return self.windows_step(shell);
        }
        if shell.options.manager_test.is_some() {
            return self.manager_step(shell);
        }
        if shell.options.bundle_test {
            return self.bundle_step(shell);
        }
        if shell.options.modules_test {
            return self.modules_step(shell);
        }
        if shell.options.routes_test {
            return self.routes_step(shell);
        }
        if shell.options.javascript_test {
            return self.javascript_step(shell);
        }
        if shell.options.profiles_test {
            return self.profile_step(shell);
        }
        if !shell.options.navigation_test {
            return;
        }
        let Some(tab) = shell.active() else { return };
        let Some(browser) = tab.view.browser() else {
            return;
        };
        let count = shell.tabs.borrow().entries().len();
        let id = browser.identifier();
        let stage = self.stage.get();
        let title = tab.title.as_str();
        let transfer = || {
            tab.session
                .library
                .latest_download()
                .ok()
                .flatten()
                .map(|(_, state)| state)
        };
        if self.polls.get() == 0 {
            println!("Navigation stage {stage}, {count} tabs, selected {id}, title {title}");
        }
        match stage {
            1 if title == "nav-first" && count == 1 && tab.view.is_drawn() != 0 => {
                let area = shell.surface().content.bounds();
                let bar = shell.surface().controls.strip_bounds();
                println!("Page bounds {area:?}, tab strip {bar:?}");
                if bar.height != 60 || bar.y < area.y + area.height || area.height < 200 {
                    eprintln!("Incorrect CEF page or tab strip layout");
                    Action::Quit.later();
                    return;
                }
                shell.perform(Action::Bookmark);
                if !shell.tab(id).is_some_and(|t| t.bookmarked) {
                    eprintln!("Bookmark indicator failed to refresh");
                    Action::Quit.later();
                    return;
                }
                self.original.set(id);
                shell.perform(Action::Select(id));
                self.advance();
            }
            2 if shell.surface().controls.address.has_focus() != 0 => {
                let address = CefString::from(&shell.surface().controls.address.text()).to_string();
                if address != shell.options.url {
                    eprintln!("Address editor does not show the current URL");
                    Action::Quit.later();
                    return;
                }
                let url = address.trim_end_matches("/first").to_owned() + "/second";
                shell
                    .surface()
                    .controls
                    .address
                    .set_text(Some(&CefString::from(url.as_str())));
                shell.surface().window.send_key_press(13, 0);
                self.advance();
            }
            3 if title == "nav-second" && browser.can_go_back() != 0 => {
                shell.perform(Action::Back);
                self.advance();
            }
            4 if title == "nav-first" && browser.can_go_forward() != 0 => {
                shell.perform(Action::Forward);
                self.advance();
            }
            5 if title == "nav-second" && browser.is_loading() == 0 => {
                shell.perform(Action::Reload);
                self.advance();
            }
            6 if title == "nav-reloaded" => {
                shell.perform(Action::New);
                self.advance();
            }
            7 if count == 2
                && id != self.original.get()
                && tab.address == HOME
                && title == "Dweb Browser" =>
            {
                shell.perform(Action::Select(self.original.get()));
                self.advance();
            }
            8 if id == self.original.get()
                && title == "nav-retained"
                && browser.can_go_back() != 0 =>
            {
                // The entire loopback page is a target=_blank anchor.
                click(&browser, 32, 32);
                self.advance();
            }
            9 if title == "nav-popup" && count == 3 => {
                shell.perform(Action::Close(id));
                self.advance();
            }
            10 if count == 2 && tab.address == HOME => {
                shell.perform(Action::Close(id));
                self.advance();
            }
            11 if count == 1 && id == self.original.get() && title == "nav-retained" => {
                shell.perform(Action::Close(id));
                self.advance();
            }
            12 if count == 1
                && id != self.original.get()
                && tab.address == HOME
                && click_local_link(
                    shell,
                    &browser,
                    Page::Home,
                    title,
                    ".shortcuts a:first-child",
                ) =>
            {
                self.advance()
            }
            13 if tab.address == Page::Bookmarks.address()
                && click_local_link(shell, &browser, Page::Bookmarks, title, "a.primary") =>
            {
                self.advance()
            }
            14 if title == "nav-first" && tab.address == shell.options.url && tab.bookmarked => {
                shell.perform(Action::Library(Page::History));
                self.advance();
            }
            15 if tab.address == Page::History.address() && title == Page::History.name() => {
                shell.perform(Action::Library(Page::Engines));
                self.advance();
            }
            16 if tab.address == Page::Engines.address()
                && click_local_link(
                    shell,
                    &browser,
                    Page::Engines,
                    title,
                    "a.row:nth-of-type(2)",
                ) =>
            {
                self.advance()
            }
            17 if tab.session.library.provider_index().ok() == Some(1)
                && browser.is_loading() == 0 =>
            {
                shell.navigate(&shell.options.url);
                self.advance();
            }
            18 if title == "nav-first"
                && tab.address == shell.options.url
                && browser.is_loading() == 0 =>
            {
                click(&browser, 32, 32);
                self.advance();
            }
            19 if transfer() == Some(Status::Running) => {
                shell.perform(Action::Home);
                self.advance();
            }
            20 if tab.address == HOME
                && click_local_link(
                    shell,
                    &browser,
                    Page::Home,
                    title,
                    ".shortcuts a:last-child",
                ) =>
            {
                self.advance()
            }
            21 if tab.address == Page::Downloads.address()
                && transfer() == Some(Status::Running)
                && click_local_link(
                    shell,
                    &browser,
                    Page::Downloads,
                    title,
                    r#"a[href*="/pause/"]"#,
                ) =>
            {
                self.advance()
            }
            22 if transfer() == Some(Status::Paused) && title == Page::Downloads.name() => {
                println!("CEF download paused");
                self.advance();
            }
            23 if transfer() == Some(Status::Paused)
                && click_local_link(
                    shell,
                    &browser,
                    Page::Downloads,
                    title,
                    r#"a[href*="/resume/"]"#,
                ) =>
            {
                self.advance()
            }
            24 if transfer() == Some(Status::Running) => {
                println!("CEF download resumed");
                self.advance();
            }
            25 if transfer() == Some(Status::Complete) => {
                let url =
                    shell.options.url.trim_end_matches("/first").to_owned() + "/cancel-attachment";
                if let Some(host) = browser.host() {
                    host.start_download(Some(&CefString::from(url.as_str())));
                }
                self.advance();
            }
            26 if transfer() == Some(Status::Running)
                && click_local_link(
                    shell,
                    &browser,
                    Page::Downloads,
                    title,
                    r#"a[href*="/cancel/"]"#,
                ) =>
            {
                self.advance()
            }
            27 if transfer() == Some(Status::Canceled) => {
                println!("CEF attachment completion and cancellation confirmed");
                let url =
                    shell.options.url.trim_end_matches("/first").to_owned() + "/dialog-attachment";
                if let Some(host) = browser.host() {
                    host.start_download(Some(&CefString::from(url.as_str())));
                }
                self.advance();
            }
            28 if cancel_fixture_dialog() => {
                println!("Native macOS save panel confirmed");
                self.advance();
            }
            29 if transfer() == Some(Status::Canceled) => {
                use objc2_app_kit::{NSApplication, NSWindowStyleMask as Style};
                let style = objc2::MainThreadMarker::new()
                    .and_then(|mtm| NSApplication::sharedApplication(mtm).mainWindow())
                    .map(|window| window.styleMask());
                if !style.is_some_and(|s| {
                    s.contains(Style::Closable | Style::Miniaturizable | Style::Resizable)
                }) {
                    eprintln!("Unexpected window style {style:?}");
                    Action::Quit.later();
                    return;
                }
                shell.surface().window.set_size(Some(&Size {
                    width: 520,
                    height: 480,
                }));
                self.advance();
            }
            30 if shell.surface().content.size().width == 520
                && shell.surface().controls.strip_bounds().width == 520
                && shell.surface().controls.strip_bounds().height == 60 =>
            {
                shell.surface().window.set_size(Some(&Size {
                    width: 1100,
                    height: 740,
                }));
                self.advance();
            }
            31 if shell.surface().content.size().width == 1100
                && shell.surface().controls.strip_bounds().width == 1100 =>
            {
                shell.perform(Action::New);
                self.advance();
            }
            32 if count == 2 && title == "Dweb Browser" && browser.is_loading() == 0 => {
                println!("Mac window controls, resize and restore confirmed");
                SMOKE_PASSED.set(true);
                println!("CEF navigation and tab lifetime confirmed");
                Action::Quit.later();
                return;
            }
            _ => {
                self.polls.set(self.polls.get() + 1);
                if self.polls.get() > 120 {
                    eprintln!(
                        "Navigation stage {stage} timed out ({count} tabs, id {id}, title {title}, home {}, editor focus {})",
                        tab.address == HOME,
                        shell.surface().controls.address.has_focus()
                    );
                    eprintln!("Last transfer status {:?}", transfer());
                    Action::Quit.later();
                    return;
                }
            }
        }
        post_delayed_task(ThreadId::UI, Some(&mut Command::new(Action::Test)), 75);
    }
}
