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
/// Logical height reserved for the Windows hidden NSH titlebar.
pub const WINDOWS_TITLEBAR_HEIGHT: i32 = 40;

/// Host -> NSH UI event names delivered via `HostChannel::send`.
pub const EVENT_CHROME_STATE: &str = "dweb.chrome.state";
pub const EVENT_OPEN_MENU: &str = "dweb.chrome.menu";
pub const EVENT_TASKBAR_STATE: &str = "dweb.taskbar.state";

/// NSH UI -> Host command name delivered via `host_post`.
pub const CMD_CHROME_ACTION: &str = "dweb.chrome.action";
pub const CMD_CHROME_LAYOUT: &str = "dweb.chrome.layout";
pub const CMD_TASKBAR_ACTION: &str = "dweb.taskbar.action";
pub const CMD_TASKBAR_LAYOUT: &str = "dweb.taskbar.layout";
/// Host -> NSH command stream for a surface-owned desktop window.
pub const EVENT_WINDOW_ACTION: &str = "dweb.window.action";

/// The platform host in which the shared shell root is mounted.
///
/// Windows uses an NSH-owned desktop window. macOS keeps its existing
/// AppView-in-NSWindow path and therefore renders the shell directly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShellHostMode {
    #[default]
    Embedded,
    WindowsDesktopWindow,
}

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
    SelectTab {
        id: i32,
    },
    CloseTab {
        id: i32,
    },
    Back,
    Forward,
    Reload,
    EditAddress,
    AddressDraft {
        text: String,
    },
    SubmitAddress {
        text: String,
    },
    CancelAddress,
    AddressFocusChanged {
        focused: bool,
    },
    Home,
    Desk,
    Modules,
    Manager,
    ToggleBookmark,
    OpenLibrary {
        page: String,
    },
    OpenSettings {
        surface_key: String,
    },
    CloseSurface {
        surface_key: String,
    },
    SurfaceClosed {
        surface_key: String,
    },
    SurfaceFocused {
        surface_key: String,
        focused: bool,
    },
    SurfaceState {
        surface_key: String,
        focused: bool,
        visible: bool,
        minimized: bool,
        fullscreen: bool,
    },
    CloseSettings,
    OpenOverviewMenu,
    OpenOverflowMenu,
}

/// Resolve the owning surface for a settings action. The explicit key is
/// retained in the typed command so a button in an inactive window cannot
/// accidentally target the globally selected tab.
pub fn settings_surface_key<'a>(command_key: &'a str, event_surface_key: &str) -> Option<&'a str> {
    (!command_key.is_empty() && command_key == event_surface_key).then_some(command_key)
}

/// Convert a physical native-component rectangle to logical points.
///
/// NSH reports native component placement in physical pixels while the shell
/// model and CEF content sizing use logical points.
pub fn physical_to_logical_rect(rect: RectSnapshot, scale: f32) -> RectSnapshot {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    RectSnapshot {
        x: (rect.x as f32 / scale).round() as i32,
        y: (rect.y as f32 / scale).round() as i32,
        width: (rect.width as f32 / scale).round() as i32,
        height: (rect.height as f32 / scale).round() as i32,
    }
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
    split_layout_with_top_inset(width, height, show_chrome, 0)
}

/// Compute the shell split while reserving a platform-owned top inset.
///
/// Windows desktop surfaces render the NSH hidden titlebar inside the client
/// area, so the browser viewport starts below that 40pt region. macOS passes
/// zero because its titlebar is outside the shared shell content.
pub fn split_layout_with_top_inset(
    width: i32,
    height: i32,
    show_chrome: bool,
    top_inset: i32,
) -> LayoutReport {
    let width = width.max(0);
    let height = height.max(0);
    let top_inset = top_inset.max(0).min(height);
    let content_height = (height - top_inset).max(0);
    if !show_chrome {
        return LayoutReport {
            viewport: RectSnapshot {
                x: 0,
                y: top_inset,
                width,
                height: content_height,
            },
            bar: RectSnapshot::default(),
        };
    }
    let bar_h = CHROME_BAR_HEIGHT.min(content_height);
    let view_h = (content_height - bar_h).max(0);
    LayoutReport {
        viewport: RectSnapshot {
            x: 0,
            y: top_inset,
            width,
            height: view_h,
        },
        bar: RectSnapshot {
            x: 0,
            y: top_inset + view_h,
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
    fn windows_split_layout_reserves_titlebar_and_bottom_bar() {
        let browser = split_layout_with_top_inset(1100, 740, true, WINDOWS_TITLEBAR_HEIGHT);
        assert_eq!(
            browser.viewport,
            RectSnapshot {
                x: 0,
                y: 40,
                width: 1100,
                height: 640
            }
        );
        assert_eq!(
            browser.bar,
            RectSnapshot {
                x: 0,
                y: 680,
                width: 1100,
                height: 60
            }
        );

        let app = split_layout_with_top_inset(860, 620, false, WINDOWS_TITLEBAR_HEIGHT);
        assert_eq!(
            app.viewport,
            RectSnapshot {
                x: 0,
                y: 40,
                width: 860,
                height: 580
            }
        );
        assert_eq!(app.bar, RectSnapshot::default());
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

    #[test]
    fn settings_command_keeps_the_surface_that_owns_the_button() {
        assert_eq!(settings_surface_key("jmm", "jmm"), Some("jmm"));
        assert_eq!(settings_surface_key("jmm", "browser"), None);
        assert_eq!(settings_surface_key("", "browser"), None);
    }

    #[test]
    fn lifecycle_payload_cannot_cross_surface_binding() {
        assert_eq!(settings_surface_key("browser", "jmm"), None);
        assert_eq!(settings_surface_key("jmm", "browser"), None);
        assert_eq!(settings_surface_key("jmm", "jmm"), Some("jmm"));
    }

    #[test]
    fn physical_native_component_bounds_convert_at_dpi_scale() {
        let physical = RectSnapshot {
            x: 15,
            y: 30,
            width: 1600,
            height: 900,
        };
        assert_eq!(physical_to_logical_rect(physical, 1.0), physical);
        assert_eq!(
            physical_to_logical_rect(physical, 1.25),
            RectSnapshot {
                x: 12,
                y: 24,
                width: 1280,
                height: 720,
            }
        );
        assert_eq!(
            physical_to_logical_rect(physical, 1.5),
            RectSnapshot {
                x: 10,
                y: 20,
                width: 1067,
                height: 600,
            }
        );
        assert_eq!(
            physical_to_logical_rect(
                RectSnapshot {
                    x: 13,
                    y: 17,
                    width: 1279,
                    height: 719,
                },
                1.25,
            ),
            RectSnapshot {
                x: 10,
                y: 14,
                width: 1023,
                height: 575,
            }
        );
        assert_eq!(physical_to_logical_rect(physical, 0.0), physical);
        assert_eq!(physical_to_logical_rect(physical, f32::NAN), physical);
    }

    #[test]
    fn close_approval_command_round_trips_with_its_surface_key() {
        let command = UiCommand::CloseSurface {
            surface_key: "jmm".to_owned(),
        };
        let decoded: UiCommand =
            serde_json::from_value(serde_json::to_value(&command).unwrap()).unwrap();
        assert_eq!(decoded, command);
        assert_eq!(WINDOWS_TITLEBAR_HEIGHT, 40);
    }

    #[test]
    fn native_surface_state_round_trips_fullscreen_and_visibility() {
        let command = UiCommand::SurfaceState {
            surface_key: "browser".to_owned(),
            focused: true,
            visible: true,
            minimized: false,
            fullscreen: true,
        };
        let decoded: UiCommand =
            serde_json::from_value(serde_json::to_value(&command).unwrap()).unwrap();
        assert_eq!(decoded, command);
    }
}
