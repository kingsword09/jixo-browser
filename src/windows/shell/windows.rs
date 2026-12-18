//! CEF owns each top-level Win32 window. Window placement and lifecycle stay
//! on the CEF UI thread so its Views remain attached to their native parent.
use super::{Action, Controls, Shell, current};
use cef::*;
use fde2e_browser::{LaunchOptions, modules};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

pub struct Surface {
    pub key: String,
    pub window: Window,
    pub content: Panel,
    pub controls: Controls,
    pub selected: Cell<Option<i32>>,
    pub mounted: RefCell<Weak<super::profiles::Session>>,
    pub closing: Cell<Option<i32>>,
    pub previous: Cell<Option<i32>>,
    pub title: RefCell<String>,
}

impl Surface {
    pub fn new(key: &str, window: &Window) -> Option<Rc<Self>> {
        let layout = window.set_to_box_layout(Some(&BoxLayoutSettings {
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        let content = panel_create(None)?;
        content.set_to_fill_layout()?;
        window.add_child_view(Some(&mut View::from(&content)));
        layout.set_flex_for_view(Some(&mut View::from(&content)), 1);
        let controls = Controls::install(window)?;
        if key != modules::BROWSER {
            controls.hide();
        }
        for (command, key_code, shift) in [
            (super::ACCELERATOR_NEW, b'T' as i32, false),
            (super::ACCELERATOR_NEW_PRIVATE, b'N' as i32, true),
            (super::ACCELERATOR_NEW_NORMAL, b'N' as i32, false),
            (super::ACCELERATOR_CLOSE, b'W' as i32, false),
            (super::ACCELERATOR_CLOSE_WINDOW, b'W' as i32, true),
            (super::ACCELERATOR_MINIMIZE, b'M' as i32, false),
            (super::ACCELERATOR_QUIT, b'Q' as i32, false),
            (super::ACCELERATOR_BOOKMARK, b'D' as i32, false),
            (super::ACCELERATOR_HISTORY, b'Y' as i32, false),
            (super::ACCELERATOR_DOWNLOADS, b'J' as i32, false),
            (super::ACCELERATOR_BOOKMARKS, b'B' as i32, true),
            (super::ACCELERATOR_EDIT, b'L' as i32, false),
            (super::ACCELERATOR_RELOAD, b'R' as i32, false),
            (super::ACCELERATOR_BACK, 0xDB, false),
            (super::ACCELERATOR_FORWARD, 0xDD, false),
            (super::ACCELERATOR_DESK, b'D' as i32, true),
            (super::ACCELERATOR_FULLSCREEN, 0x0D, true),
        ] {
            window.set_accelerator(command, key_code, i32::from(shift), 1, 0, 1);
        }
        for index in 0..9 {
            window.set_accelerator(
                super::ACCELERATOR_TAB_BASE + index,
                b'1' as i32 + index,
                0,
                1,
                0,
                1,
            );
        }
        Some(Rc::new(Self {
            key: key.to_owned(),
            window: window.clone(),
            content,
            controls,
            selected: Cell::new(None),
            mounted: RefCell::new(Weak::new()),
            closing: Cell::new(None),
            previous: Cell::new(None),
            title: RefCell::new(String::new()),
        }))
    }

    pub fn set_title(&self, title: String) {
        if *self.title.borrow() != title {
            self.window
                .set_title(Some(&CefString::from(title.as_str())));
            self.title.replace(title);
        }
    }

    pub fn fullscreen(&self) -> bool {
        self.window.is_fullscreen() != 0
    }

    pub fn minimize(&self) {
        if !self.fullscreen() {
            self.window.minimize();
        }
    }

    pub fn toggle_fullscreen(&self) {
        self.window.set_fullscreen(i32::from(!self.fullscreen()));
    }

    pub fn front(&self) {
        if self.window.is_closed() == 0 {
            if self.window.is_minimized() != 0 {
                self.window.restore();
            }
            self.window.show();
            self.window.bring_to_top();
            self.window.activate();
        }
    }

    pub fn finish_edit(&self) {
        if self.key == modules::BROWSER {
            self.controls.set_editing(false);
        } else {
            self.controls.hide();
        }
    }
}

impl Shell {
    pub(super) fn surface_for(&self, key: &str) -> Option<Rc<Surface>> {
        self.windows.borrow().get(key).cloned()
    }

    pub(super) fn surface(&self) -> Rc<Surface> {
        self.active()
            .map(|tab| tab.surface)
            .expect("a selected window for an active command")
    }

    pub(super) fn ensure_surface(&self, key: &str) -> Option<Rc<Surface>> {
        if let Some(surface) = self.surface_for(key) {
            return Some(surface);
        }
        let window = window_create_top_level(Some(&mut DesktopWindow::new(key.to_owned(), None)))?;
        let surface = self.surface_for(key)?;
        surface.previous.set(self.tabs.borrow().active());
        let cascade = (self.windows.borrow().len() % 6) as i32;
        if let Some(tab) = self.active() {
            let bounds = tab.surface.window.bounds();
            let shift = if cascade == 0 { 24 } else { 32 };
            let size = window.size();
            let area = window.display().map(|display| display.work_area());
            let mut position = Point {
                x: bounds.x + shift,
                y: bounds.y + shift,
            };
            if let Some(area) = area {
                position.x = position.x.min(area.x + area.width - size.width).max(area.x);
                position.y = position
                    .y
                    .min(area.y + area.height - size.height)
                    .max(area.y);
            }
            window.set_position(Some(&position));
        }
        self.windows
            .borrow_mut()
            .insert(key.to_owned(), Rc::clone(&surface));
        window.show();
        Some(surface)
    }

    pub(super) fn focus_surface(&self, key: &str) -> bool {
        let Some(surface) = self.surface_for(key) else {
            return false;
        };
        let Some(id) = surface.selected.get() else {
            return false;
        };
        if !self.tabs.borrow_mut().select(id) {
            return false;
        }
        self.activate();
        true
    }

    pub(super) fn close_all(&self) {
        super::taskbar::quitting(self);
        let windows = self
            .windows
            .borrow()
            .values()
            .map(|surface| surface.window.clone())
            .collect::<Vec<_>>();
        for window in windows {
            if window.is_closed() == 0 {
                window.close();
            }
        }
    }

    pub fn window_gone(&self, key: &str) {
        let surface = self.windows.borrow_mut().remove(key);
        let Some(surface) = surface else { return };
        super::taskbar::window_gone(self, key);
        let ids = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, tab)| Rc::ptr_eq(&tab.surface, &surface))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        let active = self
            .tabs
            .borrow()
            .active()
            .is_some_and(|id| ids.contains(&id));
        for id in ids {
            if let Some(tab) = self.tabs.borrow_mut().remove(id) {
                tab.scripts.close();
            }
        }
        if active {
            let target = surface
                .previous
                .get()
                .filter(|id| self.tabs.borrow().get(*id).is_some())
                .or_else(|| self.active().and_then(|tab| tab.surface.selected.get()));
            if let Some(id) = target {
                self.tabs.borrow_mut().select(id);
            }
        }
        Action::SyncBar.later();
    }

    pub fn can_close_in(&self, key: &str) -> i32 {
        let Some(surface) = self.surface_for(key) else {
            return 1;
        };
        let views = self
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, tab)| Rc::ptr_eq(&tab.surface, &surface))
            .map(|(_, tab)| tab.view.clone())
            .collect::<Vec<_>>();
        for view in views {
            if let Some(host) = view.browser().and_then(|browser| browser.host())
                && host.is_ready_to_be_closed() == 0
            {
                if let Some(browser) = view.browser() {
                    surface.closing.set(Some(browser.identifier()));
                }
                if host.try_close_browser() == 0 {
                    return 0;
                }
            }
        }
        1
    }

    pub(super) fn sync_bar(&self) {
        super::taskbar::sync(self);
    }
}

wrap_window_delegate! {
    pub(super) struct DesktopWindow { key: String, options: Option<Rc<LaunchOptions>> }
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            match self.key.as_str() {
                modules::DESK => Size { width: 1152, height: 760 },
                modules::BROWSER => Size { width: 1100, height: 740 },
                modules::JMM => Size { width: 790, height: 610 },
                _ => Size { width: 860, height: 620 },
            }
        }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 430, height: 300 }
        }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(options) = &self.options {
                if window
                    .and_then(|window| Shell::setup(window, Rc::clone(options)))
                    .is_none()
                {
                    super::FAILED.set(true);
                    quit_message_loop();
                }
            } else if let Some(window) = window
                && let Some(shell) = current()
                && let Some(surface) = Surface::new(&self.key, window)
            {
                surface.previous.set(shell.tabs.borrow().active());
                shell
                    .windows
                    .borrow_mut()
                    .insert(self.key.clone(), surface);
            }
        }
        fn on_window_activation_changed(&self, _window: Option<&mut Window>, active: i32) {
            if active != 0
                && let Some(shell) = current()
                && let Some(surface) = shell.surface_for(&self.key)
                && let Some(id) = surface.selected.get()
                && shell.tabs.borrow_mut().select(id)
            {
                super::taskbar::selected_task(&shell, &surface);
                Action::SyncBar.later();
            }
        }
        fn on_accelerator(&self, _window: Option<&mut Window>, command_id: i32) -> i32 {
            if let Some(shell) = current() {
                shell.accelerator(command_id);
                1
            } else {
                0
            }
        }
        fn on_window_bounds_changed(&self, _window: Option<&mut Window>, bounds: Option<&Rect>) {
            if self.key == modules::BROWSER
                && let Some(bounds) = bounds
                && let Some(surface) = current().and_then(|shell| shell.surface_for(&self.key))
            {
                surface.controls.queue_resize(bounds.width);
            }
        }
        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            current().map_or(1, |shell| shell.can_close_in(&self.key))
        }
        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            if let Some(shell) = current() { shell.window_gone(&self.key); }
        }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
    }
}
