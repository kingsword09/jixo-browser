//! Shared pure-Rust NSH root component for the desktop floating taskbar.
//!
//! The vertical dock both desktop hosts show: a grip, one tile per running
//! application, a separator and the Desk button. Its geometry comes only
//! from `crate::taskbar`, and after each layout it reports where it drew
//! the grip, the Desk button and every row, so a host can hit-test its grip
//! and acceptance suites can press the rendered controls.

use super::model::{
    CMD_TASKBAR_ACTION, CMD_TASKBAR_LAYOUT, EVENT_TASKBAR_STATE, RectSnapshot, TaskbarCommand,
    TaskbarItem, TaskbarLayout, TaskbarRow, TaskbarSnapshot,
};
use crate::{modules, taskbar};
use nsh_core::{
    access::Capabilities,
    element::{
        ImageSrc,
        desktop::{MenuItem, popup_menu_at},
    },
    prelude::*,
};

const BROWSER_ICON: &str = include_str!("../../assets/browser-icons/web.browser.dweb.svg");
const MANAGER_ICON: &str = include_str!("../../assets/browser-icons/jmm.browser.dweb.svg");
const DESK_ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="1.5" y="1.5" width="9.4" height="9.4" rx="2.4" fill="currentColor"/><rect x="13.1" y="1.5" width="9.4" height="9.4" rx="2.4" fill="currentColor"/><rect x="13.1" y="13.1" width="9.4" height="9.4" rx="2.4" fill="currentColor"/><rect x="1.5" y="13.1" width="9.4" height="9.4" rx="2.4" fill="currentColor"/></svg>"#;

const PILL: f32 = 24.0;
const PILL_THICKNESS: f32 = 4.0;
const TILE: f32 = 40.0;
const MARKER: f32 = 4.0;
const MARKER_HEIGHT: f32 = 16.0;
const RULE_HEIGHT: f32 = 1.0;
const RULE_INSET: f32 = 12.0;
/// Between the rule and the Desk button, as on the native bar (`FOOT - 8`
/// leaves 4 below the button).
const RULE_GAP: f32 = 3.0;
const DESK_BUTTON: f32 = 52.0;
const DESK_BUTTON_HEIGHT: f32 = 44.0;

const FALLBACK_ACCENT: AdaptiveColor = AdaptiveColor::rgb(0x007aff, 0x0a84ff);
const INK: AdaptiveColor = AdaptiveColor::rgb(0x000000, 0xffffff);

/// The system colours of the previous native bar, in its order: orange,
/// indigo, teal, purple and blue.
const TINTS: [AdaptiveColor; 5] = [
    AdaptiveColor::rgb(0xff9500, 0xff9f0a),
    AdaptiveColor::rgb(0x5856d6, 0x5e5ce6),
    AdaptiveColor::rgb(0x5ac8fa, 0x64d2ff),
    AdaptiveColor::rgb(0xaf52de, 0xbf5af2),
    AdaptiveColor::rgb(0x007aff, 0x0a84ff),
];

/// The bar's own fill where the platform blurs nothing behind it.
const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xf3f2ef, 0x202020);

fn accent() -> AdaptiveColor {
    accent_color().unwrap_or(FALLBACK_ACCENT)
}

/// `separatorColor`: tile borders and the rule above the Desk button.
fn separator() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x0000001a), rgba(0xffffff1a))
}

/// `tertiaryLabelColor`: the grip pill.
fn tertiary_label() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x00000040), rgba(0xffffff40))
}

/// `secondaryLabelColor`: the Desk button while the desktop is not shown.
fn secondary_label() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x3c3c4399), rgba(0xebebf599))
}

fn tile_color(key: &str) -> AdaptiveColor {
    if key == modules::BROWSER {
        AdaptiveColor::rgb(0xffffff, 0x323234)
    } else if key == modules::JMM {
        TINTS[4].opacity(0.15)
    } else {
        TINTS[taskbar::tint(key)].opacity(0.24)
    }
}

fn post_taskbar(command: TaskbarCommand) {
    if let Ok(value) = serde_json::to_value(command) {
        host_post(CMD_TASKBAR_ACTION, value);
    }
}

/// Closes one application from the menu its tile opens.
fn close_menu(label: &str, key: String, at: Point<Points>) {
    drop(popup_menu_at(
        vec![
            MenuItem::new(format!("关闭{label}"))
                .on_select(move || post_taskbar(TaskbarCommand::Close { key: key.clone() })),
        ],
        at,
    ));
}

fn rect(bounds: Bounds<Points>, dx: f32, dy: f32) -> RectSnapshot {
    RectSnapshot {
        x: (bounds.origin.x.0 + dx).round() as i32,
        y: (bounds.origin.y.0 + dy).round() as i32,
        width: bounds.size.width.0.round() as i32,
        height: bounds.size.height.0.round() as i32,
    }
}

/// What the root has laid out. Every layout listener refreshes its part and
/// publishes the whole report once it differs from the last one sent.
#[derive(Clone)]
struct Report {
    size: Signal<(i32, i32)>,
    grip: Signal<RectSnapshot>,
    list: Signal<RectSnapshot>,
    desk: Signal<RectSnapshot>,
    /// Each row's frame inside the row list.
    rows: Signal<Vec<TaskbarRow>>,
    sent: Signal<TaskbarLayout>,
}

impl Report {
    fn publish(&self) {
        let (width, height) = self.size.get();
        let list = self.list.get();
        let report = TaskbarLayout {
            width,
            height,
            grip: self.grip.get(),
            desk: self.desk.get(),
            rows: self
                .rows
                .get()
                .into_iter()
                .map(|row| TaskbarRow {
                    key: row.key,
                    rect: RectSnapshot {
                        x: row.rect.x + list.x,
                        y: row.rect.y + list.y,
                        ..row.rect
                    },
                })
                .collect(),
        };
        if height > 0 && self.sent.get() != report {
            self.sent.set(report.clone());
            if let Ok(value) = serde_json::to_value(&report) {
                host_post(CMD_TASKBAR_LAYOUT, value);
            }
        }
    }
}

fn tile(item: ReadSignal<TaskbarItem>, key: &str) -> AnyElement {
    let faded = move || -> f32 { if item.get().active { 1.0 } else { 0.90 } };
    let content = match key {
        modules::BROWSER => svg(ImageSrc::svg_markup(BROWSER_ICON))
            .w(px(30.0))
            .h(px(30.0))
            .opacity(faded)
            .into_element(),
        modules::JMM => svg(ImageSrc::svg_markup(MANAGER_ICON))
            .w(px(28.0))
            .h(px(28.0))
            .opacity(faded)
            .into_element(),
        _ => text(move || item.get().label.chars().next().unwrap_or('•').to_string())
            .text_size(px(20.0))
            .font_weight(FontWeight::BOLD)
            .text_color(INK)
            .number_of_lines(1)
            .opacity(faded)
            .into_element(),
    };
    view()
        .w(px(TILE))
        .h(px(TILE))
        .flex_shrink_0()
        .rounded(px(10.0))
        .border(px(0.5))
        .border_color(separator())
        .bg(tile_color(key))
        .items_center()
        .justify_center()
        .child(content)
        .into_element()
}

fn row(item: ReadSignal<TaskbarItem>, report: Report) -> AnyElement {
    let key = item.get().key;
    let press_key = key.clone();
    let menu_key = key.clone();
    let layout_key = key.clone();
    view()
        .w_full()
        .h(px(taskbar::ROW as f32))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .cursor_pointer()
        .tooltip(text(move || item.get().label))
        .on_press(move |_: &PressEvent| {
            post_taskbar(TaskbarCommand::Select {
                key: press_key.clone(),
            })
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            close_menu(&item.get().label, menu_key.clone(), event.page_position)
        })
        .on_layout(move |bounds: &Bounds<Points>| {
            let frame = rect(*bounds, 0., 0.);
            let mut rows = report.rows.get();
            match rows.iter_mut().find(|row| row.key == layout_key) {
                Some(row) if row.rect == frame => return,
                Some(row) => row.rect = frame,
                None => rows.push(TaskbarRow {
                    key: layout_key.clone(),
                    rect: frame,
                }),
            }
            rows.sort_by_key(|row| row.rect.y);
            report.rows.set(rows);
            report.publish();
        })
        .child(view().w(px(MARKER)).flex_shrink_0())
        .child(
            view()
                .w(px(MARKER))
                .h(px(MARKER_HEIGHT))
                .flex_shrink_0()
                .rounded(px(2.0))
                .bg(move || {
                    if item.get().active {
                        accent()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                }),
        )
        .child(view().w(px(MARKER)).flex_shrink_0())
        .child(tile(item, &key))
        .into_element()
}

pub struct TaskbarRoot;

#[derive(Clone, PartialEq, Props)]
pub struct TaskbarRootProps {
    pub initial_json: String,
    /// The platform blurs what is behind the bar (macOS). Otherwise the root
    /// paints a solid background that follows the system appearance.
    pub material: bool,
}

impl Component for TaskbarRoot {
    type Props = TaskbarRootProps;
    type Event = NoEvent;

    fn view(props: Self::Props, _cx: Scope<Self::Event>) -> impl IntoElement {
        let initial: TaskbarSnapshot =
            serde_json::from_str(&props.initial_json).unwrap_or_default();
        let state = signal(initial);
        let report = Report {
            size: signal((0, 0)),
            grip: signal(RectSnapshot::default()),
            list: signal(RectSnapshot::default()),
            desk: signal(RectSnapshot::default()),
            rows: signal(Vec::new()),
            sent: signal(TaskbarLayout::default()),
        };

        on_host_event(EVENT_TASKBAR_STATE, {
            let report = report.clone();
            move |value| {
                if let Ok(next) = serde_json::from_value::<TaskbarSnapshot>(value.clone()) {
                    state.set(next);
                    // A row that went away never reports again: drop it here.
                    let keys: Vec<String> =
                        state.get().items.into_iter().map(|item| item.key).collect();
                    let mut rows = report.rows.get();
                    let before = rows.len();
                    rows.retain(|row| keys.contains(&row.key));
                    if rows.len() != before {
                        report.rows.set(rows);
                    }
                    report.publish();
                }
            }
        });

        let root = view()
            .w(px(taskbar::WIDTH as f32))
            .h_full()
            .flex_col()
            .items_center();
        let root = if props.material {
            // The sidebar material the previous AppKit bar drew, blurring
            // what is behind the panel (its host makes the panel clear).
            let mut backdrop = MacOsBackdrop::default();
            backdrop.material = MacOsBackdropMaterial::Sidebar;
            backdrop.blending = MacOsBackdropBlending::BehindWindow;
            root.macos_backdrop(Some(backdrop))
        } else {
            root.bg(SURFACE)
        };
        let sized = report.clone();
        let gripped = report.clone();
        let listed = report.clone();
        let footed = report.clone();
        root.on_layout(move |bounds: &Bounds<Points>| {
            let frame = rect(*bounds, 0., 0.);
            sized.size.set((frame.width, frame.height));
            sized.publish();
        })
        .child(
            view()
                .w_full()
                .h(px(taskbar::GRIP as f32))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .on_layout(move |bounds: &Bounds<Points>| {
                    gripped.grip.set(rect(*bounds, 0., 0.));
                    gripped.publish();
                })
                .child(
                    view()
                        .w(px(PILL))
                        .h(px(PILL_THICKNESS))
                        .rounded(px(PILL_THICKNESS / 2.))
                        .bg(tertiary_label())
                        .tooltip(text("拖动贴边，双击折叠或展开")),
                ),
        )
        .child(
            view()
                .w_full()
                .flex_1()
                .overflow_hidden()
                .on_layout(move |bounds: &Bounds<Points>| {
                    listed.list.set(rect(*bounds, 0., 0.));
                    listed.publish();
                })
                .child(each(
                    move || state.get().items,
                    |item: &TaskbarItem| item.key.clone(),
                    move |item: ReadSignal<TaskbarItem>, _| row(item, report.clone()),
                )),
        )
        .child(
            view()
                .w_full()
                .h(px(taskbar::FOOT as f32))
                .flex_shrink_0()
                .flex_col()
                .items_center()
                .on_layout(move |bounds: &Bounds<Points>| {
                    footed.desk.set(rect(*bounds, 0., 0.));
                    footed.publish();
                })
                // The rule sits at the top of the footer, under the last
                // application, as on the native bar: with it the footer is
                // exactly `FOOT` and every row gets exactly `ROW`.
                .child(when(
                    move || !state.get().items.is_empty(),
                    move || {
                        view()
                            .w(px(taskbar::WIDTH as f32 - 2. * RULE_INSET))
                            .h(px(RULE_HEIGHT))
                            .flex_shrink_0()
                            .bg(separator())
                    },
                ))
                .child(view().h(px(RULE_GAP)).flex_shrink_0())
                .child(
                    view()
                        .w(px(DESK_BUTTON))
                        .h(px(DESK_BUTTON_HEIGHT))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .tooltip(text(move || {
                            if state.get().workspace_hidden {
                                "恢复工作区"
                            } else {
                                "显示桌面"
                            }
                        }))
                        .on_press(|_: &PressEvent| post_taskbar(TaskbarCommand::Desk))
                        .child(
                            svg(ImageSrc::svg_markup(DESK_ICON))
                                .w(px(22.0))
                                .h(px(22.0))
                                .text_color(move || {
                                    if state.get().workspace_hidden {
                                        accent()
                                    } else {
                                        secondary_label()
                                    }
                                }),
                        ),
                ),
        )
    }
}

pub fn taskbar_root(initial: TaskbarSnapshot, material: bool) -> nsh_engine::App {
    let initial_json = serde_json::to_string(&initial).unwrap_or_default();
    let mut capabilities = Capabilities::all();
    capabilities.host = vec!["dweb.taskbar.*".to_owned()];
    nsh_engine::App::Rust(
        nsh_engine::Root::new::<TaskbarRoot>(move || TaskbarRootProps {
            initial_json: initial_json.clone(),
            material,
        })
        .capabilities(capabilities),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_colors_match_the_native_bar_per_module() {
        assert_eq!(
            tile_color(modules::BROWSER),
            AdaptiveColor::rgb(0xffffff, 0x323234)
        );
        assert!((tile_color(modules::JMM).light.a - 0.15).abs() < 1e-6);
        // Installed applications keep the tint of their key, as on the
        // native bar, faded to the same 0.24 as its tile.
        let installed = tile_color("clock");
        let tint = TINTS[taskbar::tint("clock")];
        assert!((installed.light.a - 0.24).abs() < 1e-6);
        assert_eq!(installed.light, tint.light.opacity(0.24));
        assert_eq!(installed.dark, tint.dark.opacity(0.24));
    }

    #[test]
    fn layout_report_round_trips_with_its_rows() {
        let layout = TaskbarLayout {
            width: 64,
            height: 126,
            grip: RectSnapshot {
                x: 0,
                y: 0,
                width: 64,
                height: 23,
            },
            desk: RectSnapshot::default(),
            rows: vec![TaskbarRow {
                key: "web.browser.dweb".to_owned(),
                rect: RectSnapshot::default(),
            }],
        };
        let json = serde_json::to_value(&layout).unwrap();
        assert_eq!(json["rows"][0]["rect"]["width"], 0);
        assert_eq!(
            serde_json::from_value::<TaskbarLayout>(json).unwrap(),
            layout
        );
    }

    #[test]
    fn root_declares_taskbar_host_grants() {
        let nsh_engine::App::Rust(root) = taskbar_root(TaskbarSnapshot::default(), true) else {
            panic!("expected Rust taskbar root");
        };
        let access = nsh_core::access::Access {
            declared: root.capabilities_ref().cloned().expect("capabilities"),
            granted: None,
        };
        assert!(access.allows_host(CMD_TASKBAR_LAYOUT));
        assert!(access.allows_host(CMD_TASKBAR_ACTION));
        assert!(!access.allows_host("dweb.chrome.action"));
    }
}
