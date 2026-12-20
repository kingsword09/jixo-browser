//! Engine-neutral desktop shell UI state, tab-strip windowing, and HostChannel
//! message schemas shared across macOS and Windows.

use crate::{library::Page, modules};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Canonical name of the registered NSH `NativeComponent` that hosts CEF child
/// browsers inside the shell layout.
pub const CEF_NATIVE_COMPONENT: &str = "dweb.cef_view";

/// Fixed height (in logical points) of the bottom browser tab strip / address
/// bar. Matches the `browser-navigation` acceptance specification.
pub const CHROME_BAR_HEIGHT: i32 = 60;

/// Host -> NSH UI event names delivered via `HostChannel::send`.
pub const EVENT_CHROME_STATE: &str = "dweb.chrome.state";
pub const EVENT_OPEN_MENU: &str = "dweb.chrome.menu";
pub const EVENT_TASKBAR_STATE: &str = "dweb.taskbar.state";

/// NSH UI -> Host command name delivered via `host_post`.
pub const CMD_CHROME_ACTION: &str = "dweb.chrome.action";
pub const CMD_CHROME_LAYOUT: &str = "dweb.chrome.layout";
pub const CMD_TASKBAR_ACTION: &str = "dweb.taskbar.action";
pub const CMD_TASKBAR_LAYOUT: &str = "dweb.taskbar.layout";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabItem {
    pub id: i32,
    pub title: String,
    pub address: String,
    pub bookmarked: bool,
    pub private: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettingsInfo {
    pub surface_key: String,
    pub label: String,
    pub tab_count: usize,
    pub active_address: String,
    pub private: bool,
    pub bookmarked: bool,
    pub can_bookmark: bool,
    pub installed_apps: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChromeSnapshot {
    pub surface_key: String,
    pub show_chrome: bool,
    pub editing: bool,
    pub focus_generation: u64,
    pub address_text: String,
    pub active_tab: Option<i32>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub bookmarked: bool,
    pub can_bookmark: bool,
    pub total_tabs: usize,
    pub tab_width: i32,
    pub visible_tabs: Vec<TabItem>,
    pub all_tabs: Vec<TabItem>,
    pub settings_open: bool,
    pub settings: Option<AppSettingsInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MenuKind {
    Overview,
    Overflow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuRequest {
    pub kind: MenuKind,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum UiCommand {
    NewTab,
    NewPrivateTab,
    NewNormalTab,
    SelectTab { id: i32 },
    CloseTab { id: i32 },
    Back,
    Forward,
    Reload,
    EditAddress,
    AddressDraft { text: String },
    SubmitAddress { text: String },
    CancelAddress,
    AddressFocusChanged { focused: bool },
    Home,
    Desk,
    Modules,
    Manager,
    ToggleBookmark,
    OpenLibrary { page: String },
    OpenSettings,
    CloseSettings,
    OpenOverviewMenu,
    OpenOverflowMenu,
}

impl UiCommand {
    pub fn library_page(page: Page) -> Self {
        let name = match page {
            Page::Home => "home",
            Page::Bookmarks => "bookmarks",
            Page::History => "history",
            Page::Engines => "engines",
            Page::Downloads => "downloads",
        };
        Self::OpenLibrary {
            page: name.to_owned(),
        }
    }

    pub fn parse_library_page(name: &str) -> Option<Page> {
        match name {
            "home" => Some(Page::Home),
            "bookmarks" => Some(Page::Bookmarks),
            "history" => Some(Page::History),
            "engines" => Some(Page::Engines),
            "downloads" => Some(Page::Downloads),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectSnapshot {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutReport {
    pub viewport: RectSnapshot,
    pub bar: RectSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarItem {
    pub key: String,
    pub label: String,
    pub active: bool,
    pub minimized: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarSnapshot {
    pub visible: bool,
    pub desk_active: bool,
    pub workspace_hidden: bool,
    pub items: Vec<TaskbarItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum TaskbarCommand {
    Desk,
    Select { key: String },
    Close { key: String },
}

/// Where the taskbar root laid out one application row, in points from the
/// root's top-left corner.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarRow {
    pub key: String,
    pub rect: RectSnapshot,
}

/// The controls the taskbar root drew, in points from its top-left corner.
/// The host hit-tests its grip against `grip`, and acceptance suites press
/// `desk` and `rows` with native pointer events.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarLayout {
    pub width: i32,
    pub height: i32,
    pub grip: RectSnapshot,
    pub desk: RectSnapshot,
    pub rows: Vec<TaskbarRow>,
}

impl TaskbarLayout {
    pub fn matches_viewport(&self, width: i32, height: i32) -> bool {
        self.width == width
            && self.height == height
            && self.grip.x == 0
            && self.grip.y == 0
            && self.grip.width == width
            && self.grip.height == crate::taskbar::GRIP as i32
            && self.desk.x == 0
            && self.desk.width == width
            && self.desk.height == crate::taskbar::FOOT as i32
            && self.desk.y == height - self.desk.height
    }
}

/// Deterministic tab-strip windowing and structural-rebuild tracker.
///
/// Matches the `desktop-windows` requirement: resizing width without changing
/// the visible tab range reuses existing tab controls without incrementing
/// `rebuilds` or `resize_rebuilds`.
#[derive(Clone, Debug, Default)]
pub struct ChromeStripModel {
    items: Vec<TabItem>,
    active: Option<i32>,
    mounted: Range<usize>,
    range: Range<usize>,
    tab_width: i32,
    window_width: i32,
    editing: bool,
    address_text: String,
    address_focused: bool,
    focus_generation: u64,
    settings_open: bool,
    rebuilds: u32,
    resize_rebuilds: u32,
}

impl ChromeStripModel {
    pub fn new(initial_width: i32) -> Self {
        Self {
            window_width: initial_width.max(430),
            tab_width: 220,
            ..Default::default()
        }
    }

    pub fn rebuilds(&self) -> u32 {
        self.rebuilds
    }

    pub fn resize_rebuilds(&self) -> u32 {
        self.resize_rebuilds
    }

    pub fn visible_tab_count(&self) -> usize {
        self.range.len()
    }

    pub fn tab_width(&self) -> i32 {
        self.tab_width
    }

    pub fn window_width(&self) -> i32 {
        self.window_width
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    pub fn set_editing(&mut self, editing: bool) {
        self.editing = editing;
        if !editing {
            self.address_focused = false;
        }
    }

    pub fn begin_edit(&mut self, initial_text: &str) {
        self.editing = true;
        self.address_text = initial_text.to_owned();
        self.address_focused = true;
        self.focus_generation = self.focus_generation.wrapping_add(1);
    }

    pub fn address_text(&self) -> &str {
        &self.address_text
    }

    pub fn set_address_text(&mut self, text: impl Into<String>) {
        self.address_text = text.into();
    }

    pub fn address_focused(&self) -> bool {
        self.address_focused
    }

    pub fn set_address_focused(&mut self, focused: bool) {
        self.address_focused = self.editing && focused;
    }

    pub fn settings_open(&self) -> bool {
        self.settings_open
    }

    pub fn set_settings_open(&mut self, open: bool) {
        self.settings_open = open;
    }

    /// Update the tab list and active tab. Returns `true` when any visible
    /// chrome state changed and should be sent to NSH.
    pub fn refresh(&mut self, items: Vec<TabItem>, active: Option<i32>, window_width: i32) -> bool {
        self.window_width = window_width.max(430);
        if self.active == active && self.items == items {
            return false;
        }
        self.active = active;
        self.items = items;
        self.layout_tabs(self.window_width, true);
        true
    }

    /// Apply a window width change. Returns `true` if layout/visibility changed.
    pub fn resize(&mut self, window_width: i32) -> bool {
        let width = window_width.max(430);
        self.window_width = width;
        self.layout_tabs(width, false)
    }

    fn layout_tabs(&mut self, window_width: i32, changed: bool) -> bool {
        let available = (window_width - 162).max(180);
        let capacity = (available / 184).max(1) as usize;
        let tab_width = (available / capacity as i32).clamp(180, 220);
        let len = self.items.len();
        let Some(active) = self.active else {
            self.mounted = 0..0;
            self.range = 0..0;
            self.tab_width = tab_width;
            return changed;
        };
        let Some(index) = self.items.iter().position(|item| item.id == active) else {
            return false;
        };
        let start = index.saturating_sub(capacity - 1);
        let range = start..len.min(start + capacity);
        // Reuse the mounted slice whenever the visible interval stays inside
        // the previously mounted range across interactive resize steps.
        if !changed && self.mounted.start <= range.start && self.mounted.end >= range.end {
            if self.tab_width == tab_width && self.range == range {
                return false;
            }
            self.range = range;
            self.tab_width = tab_width;
            return true;
        }
        self.mounted = range.clone();
        self.range = range;
        self.tab_width = tab_width;
        self.rebuilds += 1;
        if !changed {
            self.resize_rebuilds += 1;
        }
        true
    }

    pub fn snapshot(
        &self,
        surface_key: &str,
        can_go_back: bool,
        can_go_forward: bool,
        can_bookmark: bool,
        bookmarked: bool,
        settings: Option<AppSettingsInfo>,
    ) -> ChromeSnapshot {
        let visible_tabs = if self.range.end <= self.items.len() {
            self.items[self.range.clone()].to_vec()
        } else {
            Vec::new()
        };
        ChromeSnapshot {
            surface_key: surface_key.to_owned(),
            show_chrome: surface_key == modules::BROWSER,
            editing: self.editing,
            focus_generation: self.focus_generation,
            address_text: self.address_text.clone(),
            active_tab: self.active,
            can_go_back,
            can_go_forward,
            bookmarked,
            can_bookmark,
            total_tabs: self.items.len(),
            tab_width: self.tab_width,
            visible_tabs,
            all_tabs: self.items.clone(),
            settings_open: self.settings_open,
            settings,
        }
    }
}

/// Compute expected host viewport and bottom bar rects from content size so
/// both macOS and Windows hosts can synchronize native CEF child bounds and
/// report consistent layout geometry before the first async NSH commit.
pub fn split_layout(width: i32, height: i32, show_chrome: bool) -> LayoutReport {
    let width = width.max(0);
    let height = height.max(0);
    if !show_chrome {
        return LayoutReport {
            viewport: RectSnapshot {
                x: 0,
                y: 0,
                width,
                height,
            },
            bar: RectSnapshot::default(),
        };
    }
    let bar_h = CHROME_BAR_HEIGHT.min(height);
    let view_h = (height - bar_h).max(0);
    LayoutReport {
        viewport: RectSnapshot {
            x: 0,
            y: 0,
            width,
            height: view_h,
        },
        bar: RectSnapshot {
            x: 0,
            y: view_h,
            width,
            height: bar_h,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tabs(count: i32) -> Vec<TabItem> {
        (1..=count)
            .map(|id| TabItem {
                id,
                title: format!("Tab {id}"),
                address: format!("https://example.test/{id}"),
                bookmarked: false,
                private: false,
            })
            .collect()
    }

    #[test]
    fn width_change_within_visible_range_does_not_rebuild_strip() {
        let mut model = ChromeStripModel::new(1100);
        assert!(model.refresh(sample_tabs(3), Some(2), 1100));
        assert_eq!(model.rebuilds(), 1);
        assert_eq!(model.resize_rebuilds(), 0);
        assert_eq!(model.visible_tab_count(), 3);

        // Resizing from 1100 -> 1132 preserves the 3-tab visible range.
        assert!(!model.resize(1132) || model.rebuilds() == 1);
        assert_eq!(model.rebuilds(), 1);
        assert_eq!(model.resize_rebuilds(), 0);

        // Shrinking to 520 hides tabs without rebuilding because new range is subset of mounted.
        assert!(model.resize(520));
        assert_eq!(model.rebuilds(), 1);
        assert_eq!(model.resize_rebuilds(), 0);
        assert!(model.visible_tab_count() <= 2);

        // Restoring to 1100 stays within mounted range 0..3 -> still no rebuild!
        assert!(model.resize(1100));
        assert_eq!(model.rebuilds(), 1);
        assert_eq!(model.resize_rebuilds(), 0);
        assert_eq!(model.visible_tab_count(), 3);
    }

    #[test]
    fn expanding_beyond_mounted_range_records_resize_rebuild() {
        let mut model = ChromeStripModel::new(520);
        assert!(model.refresh(sample_tabs(6), Some(6), 520));
        assert_eq!(model.rebuilds(), 1);
        assert_eq!(model.visible_tab_count(), 1);

        // Growing to 1100 expands the visible slice beyond previously mounted 5..6.
        assert!(model.resize(1100));
        assert_eq!(model.rebuilds(), 2);
        assert_eq!(model.resize_rebuilds(), 1);
        assert!(model.visible_tab_count() >= 5);
    }

    #[test]
    fn split_layout_reserves_60pt_bottom_bar_only_for_browser() {
        let browser = split_layout(1100, 740, true);
        assert_eq!(browser.viewport.height, 680);
        assert_eq!(browser.bar.y, 680);
        assert_eq!(browser.bar.height, 60);
        assert_eq!(browser.bar.width, 1100);

        let app = split_layout(860, 620, false);
        assert_eq!(app.viewport.height, 620);
        assert_eq!(app.bar.height, 0);
    }

    #[test]
    fn ui_command_json_round_trip() {
        let cmd = UiCommand::SubmitAddress {
            text: "https://example.org".into(),
        };
        let encoded = serde_json::to_value(&cmd).unwrap();
        let decoded: UiCommand = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded, cmd);
        assert_eq!(
            UiCommand::parse_library_page("downloads"),
            Some(Page::Downloads)
        );
    }

    #[test]
    fn taskbar_hit_testing_waits_for_resized_footer_geometry() {
        let mut layout = TaskbarLayout {
            width: 64,
            height: 330,
            grip: RectSnapshot {
                x: 0,
                y: 0,
                width: 64,
                height: 23,
            },
            desk: RectSnapshot {
                x: 0,
                y: 278,
                width: 64,
                height: 52,
            },
            rows: Vec::new(),
        };
        assert!(layout.matches_viewport(64, 330));
        assert!(!layout.matches_viewport(64, 279));
        layout.height = 279;
        assert!(!layout.matches_viewport(64, 279));
        layout.desk.y = 227;
        assert!(layout.matches_viewport(64, 279));
        layout.height = 75;
        assert!(!layout.matches_viewport(64, 75));
        layout.desk.y = 23;
        assert!(layout.matches_viewport(64, 75));
        assert!(!layout.matches_viewport(65, 75));
    }
}
