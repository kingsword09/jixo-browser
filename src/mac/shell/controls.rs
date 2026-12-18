//! Host-side bridge connecting the shared NSH UI shell (`src/ui/`) and the
//! macOS `Surface` state, replacing CEF Views `Panel` / `Textfield` / `Button`
//! / `MenuModel`.

use super::{Action, Shell, Surface};
use cef::*;
use fde2e_browser::{
    library::recordable,
    modules,
    navigation::HOME,
    ui::model::{
        AppSettingsInfo, CMD_CHROME_ACTION, CMD_CHROME_LAYOUT, ChromeSnapshot, ChromeStripModel,
        EVENT_CHROME_STATE, EVENT_OPEN_MENU, LayoutReport, MenuKind, MenuRequest, RectSnapshot,
        TabItem, UiCommand, split_layout,
    },
};
use nsh_engine::HostChannel;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Compatibility wrapper around the shared NSH address-editor state so host
/// logic and acceptance helpers can read/set/focus text without CEF Views.
#[derive(Clone)]
pub(super) struct AddressField {
    model: Rc<RefCell<ChromeStripModel>>,
    channel: HostChannel,
    surface_key: String,
    dirty: Rc<Cell<bool>>,
}

impl AddressField {
    pub(super) fn text(&self) -> String {
        self.model.borrow().address_text().to_owned()
    }

    pub(super) fn set_text(&self, text: &str) {
        self.model.borrow_mut().set_address_text(text);
        self.dirty.set(true);
        let _ = &self.channel;
        let _ = &self.surface_key;
        Action::SyncChrome(self.surface_key.clone()).later();
    }

    pub(super) fn has_focus(&self) -> bool {
        let m = self.model.borrow();
        m.editing() && m.address_focused()
    }

    pub(super) fn select_all(&self) {
        let current = self.model.borrow().address_text().to_owned();
        self.model.borrow_mut().begin_edit(&current);
        Action::SyncChrome(self.surface_key.clone()).later();
    }
}

pub(super) struct Controls {
    surface_key: String,
    channel: HostChannel,
    model: Rc<RefCell<ChromeStripModel>>,
    last_sent: RefCell<Option<ChromeSnapshot>>,
    reported_layout: Cell<Option<LayoutReport>>,
    requested_width: Cell<i32>,
    pending: Cell<bool>,
    pub rebuilds: Cell<u32>,
    pub resize_rebuilds: Cell<u32>,
    pub(super) address: AddressField,
}

impl Controls {
    pub(super) fn new(surface_key: &str, channel: HostChannel, initial_width: i32) -> Self {
        let model = Rc::new(RefCell::new(ChromeStripModel::new(initial_width)));
        let dirty = Rc::new(Cell::new(false));
        let address = AddressField {
            model: Rc::clone(&model),
            channel: channel.clone(),
            surface_key: surface_key.to_owned(),
            dirty,
        };
        Self::bind_channel(surface_key.to_owned(), &channel);
        Self {
            surface_key: surface_key.to_owned(),
            channel,
            model,
            last_sent: RefCell::default(),
            reported_layout: Cell::default(),
            requested_width: Cell::new(initial_width),
            pending: Cell::new(false),
            rebuilds: Cell::default(),
            resize_rebuilds: Cell::default(),
            address,
        }
    }

    fn bind_channel(surface_key: String, channel: &HostChannel) {
        let key_cmd = surface_key.clone();
        channel.handle(CMD_CHROME_ACTION, move |call| {
            if let Ok(cmd) = serde_json::from_value::<UiCommand>(call.data().clone()) {
                // `HostChannel::handle` executes on the NSH engine thread; hop
                // onto the CEF UI / AppKit main thread before touching Shell.
                Action::Ui(key_cmd.clone(), cmd).later();
            }
            call.resolve(serde_json::json!(true));
        });
        let key_layout = surface_key;
        channel.handle(CMD_CHROME_LAYOUT, move |call| {
            if let Ok(report) = serde_json::from_value::<LayoutReport>(call.data().clone()) {
                Action::UiLayout(key_layout.clone(), report).later();
            }
            call.resolve(serde_json::json!(true));
        });
    }

    pub(super) fn apply_layout_report(&self, report: LayoutReport) {
        self.reported_layout.set(Some(report));
    }

    fn resolved_layout(&self, surface: &Surface) -> LayoutReport {
        let (w, h) = surface.content_size();
        let expected = split_layout(w, h, self.surface_key == modules::BROWSER);
        if let Some(reported) = self.reported_layout.get()
            && reported.viewport.width == expected.viewport.width
            && reported.viewport.height == expected.viewport.height
        {
            return reported;
        }
        expected
    }

    pub(super) fn viewport_bounds(&self, surface: &Surface) -> Rect {
        let r: RectSnapshot = self.resolved_layout(surface).viewport;
        Rect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }

    pub(super) fn strip_bounds(&self, surface: &Surface) -> Rect {
        let r: RectSnapshot = self.resolved_layout(surface).bar;
        Rect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }

    pub(super) fn hide(&self) {
        self.model.borrow_mut().set_editing(false);
    }

    pub(super) fn set_editing(&self, editing: bool) {
        self.model.borrow_mut().set_editing(editing);
    }

    pub(super) fn edit(&self, address: &str) {
        let initial = if address == HOME { "" } else { address };
        self.model.borrow_mut().begin_edit(initial);
    }

    pub(super) fn set_draft(&self, text: &str) {
        self.model.borrow_mut().set_address_text(text);
    }

    pub(super) fn set_focused(&self, focused: bool) {
        self.model.borrow_mut().set_address_focused(focused);
    }

    pub(super) fn toggle_settings(&self, open: bool) {
        self.model.borrow_mut().set_settings_open(open);
    }

    pub(super) fn settings_open(&self) -> bool {
        self.model.borrow().settings_open()
    }

    pub(super) fn refresh(&self, shell: &Shell, surface: &Surface) {
        let active = surface.selected.get();
        let items: Vec<TabItem> = shell
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| t.surface.key == surface.key)
            .map(|(id, t)| TabItem {
                id: *id,
                title: t.label().chars().take(80).collect(),
                address: t.address.clone(),
                bookmarked: t.bookmarked,
                private: t.session.profile.is_private(),
            })
            .collect();
        let width = surface.content_size().0;
        self.requested_width.set(width);
        let (rebuilds, resize_rebuilds) = {
            let mut model = self.model.borrow_mut();
            let _ = model.refresh(items, active, width);
            (model.rebuilds(), model.resize_rebuilds())
        };
        self.rebuilds.set(rebuilds);
        self.resize_rebuilds.set(resize_rebuilds);
        self.push_snapshot(shell, surface);
    }

    pub(super) fn push_snapshot(&self, shell: &Shell, surface: &Surface) {
        let active_tab = surface.selected.get().and_then(|id| shell.tab(id));
        let (can_go_back, can_go_forward, can_bookmark, bookmarked, active_address, private) =
            if let Some(tab) = active_tab {
                (
                    tab.browser.can_go_back() != 0,
                    tab.browser.can_go_forward() != 0,
                    recordable(&tab.address),
                    tab.bookmarked,
                    tab.address,
                    tab.session.profile.is_private(),
                )
            } else {
                (false, false, false, false, String::new(), false)
            };
        let label = match surface.key.as_str() {
            modules::BROWSER => "浏览器".to_owned(),
            modules::JMM => "安装管理".to_owned(),
            modules::DESK => "桌面".to_owned(),
            other => other.to_owned(),
        };
        let tab_count = shell
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| t.surface.key == surface.key)
            .count();
        let installed_apps = shell.apps.borrow().len();
        let settings = Some(AppSettingsInfo {
            surface_key: surface.key.clone(),
            label,
            tab_count,
            active_address,
            private,
            bookmarked,
            can_bookmark,
            installed_apps,
        });
        let snapshot = self.model.borrow().snapshot(
            &surface.key,
            can_go_back,
            can_go_forward,
            can_bookmark,
            bookmarked,
            settings,
        );
        let changed = self
            .last_sent
            .borrow()
            .as_ref()
            .is_none_or(|prev| prev != &snapshot);
        if changed {
            self.last_sent.replace(Some(snapshot.clone()));
            if let Ok(value) = serde_json::to_value(snapshot) {
                let _ = self.channel.send(EVENT_CHROME_STATE, value);
            }
        }
    }

    pub(super) fn queue_resize(&self, width: i32) {
        if self.requested_width.replace(width) != width && !self.pending.replace(true) {
            Action::ResizeBrowser.later();
        }
    }

    pub(super) fn resize(&self, shell: &Shell, surface: &Surface, width: i32) {
        self.pending.set(false);
        self.requested_width.set(width);
        let (rebuilds, resize_rebuilds) = {
            let mut model = self.model.borrow_mut();
            let _ = model.resize(width);
            (model.rebuilds(), model.resize_rebuilds())
        };
        self.rebuilds.set(rebuilds);
        self.resize_rebuilds.set(resize_rebuilds);
        self.push_snapshot(shell, surface);
    }

    pub(super) fn visible_tab_count(&self) -> usize {
        self.model.borrow().visible_tab_count()
    }

    pub(super) fn open_menu(&self, shell: &Shell, surface: &Surface, kind: MenuKind) {
        self.push_snapshot(shell, surface);
        let bar = self.strip_bounds(surface);
        let req = MenuRequest {
            kind,
            x: Some((bar.x + bar.width - 24).max(12) as f32),
            y: Some((bar.y - 4).max(12) as f32),
        };
        if let Ok(value) = serde_json::to_value(req) {
            let _ = self.channel.send(EVENT_OPEN_MENU, value);
        }
    }
}
