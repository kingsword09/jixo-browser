//! Shared pure-Rust NSH root component for desktop browser and app windows.
//!
//! Owns only native chrome and management UI:
//! - Flex viewport embedding the host's registered `"dweb.cef_view"` `NativeComponent`
//! - 60pt bottom tab strip, address editor, navigation buttons (`←`, `→`, `↻`),
//!   native tab overview and overflow popup menus, and app settings bar.

use super::model::{
    CEF_NATIVE_COMPONENT, CHROME_BAR_HEIGHT, CMD_CHROME_ACTION, CMD_CHROME_LAYOUT, ChromeSnapshot,
    EVENT_CHROME_STATE, EVENT_OPEN_MENU, LayoutReport, MenuKind, MenuRequest, RectSnapshot,
    TabItem, UiCommand,
};
use crate::library::Page;
use nsh_core::{
    access::Capabilities,
    element::{
        desktop::{MenuItem, popup_menu, popup_menu_at},
        input,
    },
    prelude::*,
};
use serde_json::json;

const COLOR_SURFACE: u32 = 0xf2f4fa;
const COLOR_SELECTED: u32 = 0xd9e7ff;
const COLOR_INK: u32 = 0x1d2a40;
const COLOR_ACCENT: u32 = 0x134ea2;
const COLOR_MUTED: u32 = 0x5c6b82;
const COLOR_BORDER: u32 = 0xd6deec;
const COLOR_WHITE: u32 = 0xffffff;

fn post_cmd(cmd: UiCommand) {
    if let Ok(value) = serde_json::to_value(cmd) {
        host_post(CMD_CHROME_ACTION, value);
    }
}

fn post_layout(report: LayoutReport) {
    if let Ok(value) = serde_json::to_value(report) {
        host_post(CMD_CHROME_LAYOUT, value);
    }
}

fn bounds_to_rect(b: Bounds<Points>) -> RectSnapshot {
    RectSnapshot {
        x: b.origin.x.0.round() as i32,
        y: b.origin.y.0.round() as i32,
        width: b.size.width.0.round() as i32,
        height: b.size.height.0.round() as i32,
    }
}

fn show_native_menu(snapshot: &ChromeSnapshot, req: &MenuRequest) {
    let items: Vec<MenuItem> = match req.kind {
        MenuKind::Overview => snapshot
            .all_tabs
            .iter()
            .map(|tab| {
                let id = tab.id;
                let checked = snapshot.active_tab == Some(id);
                MenuItem::new(tab.title.clone())
                    .checked(checked)
                    .on_select(move || post_cmd(UiCommand::SelectTab { id }))
            })
            .collect(),
        MenuKind::Overflow => {
            let mut items = vec![
                MenuItem::new("搜索或输入网址").on_select(|| post_cmd(UiCommand::EditAddress)),
                MenuItem::new("后退")
                    .disabled(!snapshot.can_go_back)
                    .on_select(|| post_cmd(UiCommand::Back)),
                MenuItem::new("前进")
                    .disabled(!snapshot.can_go_forward)
                    .on_select(|| post_cmd(UiCommand::Forward)),
                MenuItem::new("重新加载").on_select(|| post_cmd(UiCommand::Reload)),
            ];
            if snapshot.can_bookmark {
                let label = if snapshot.bookmarked {
                    "移除书签"
                } else {
                    "添加书签"
                };
                items.push(MenuItem::new(label).on_select(|| post_cmd(UiCommand::ToggleBookmark)));
            }
            items.extend([
                MenuItem::separator(),
                MenuItem::new("主页").on_select(|| post_cmd(UiCommand::Home)),
                MenuItem::new("桌面").on_select(|| post_cmd(UiCommand::Desk)),
                MenuItem::new("DWeb 模块").on_select(|| post_cmd(UiCommand::Modules)),
                MenuItem::new("安装管理").on_select(|| post_cmd(UiCommand::Manager)),
                MenuItem::separator(),
                MenuItem::new("书签")
                    .on_select(|| post_cmd(UiCommand::library_page(Page::Bookmarks))),
                MenuItem::new("历史记录")
                    .on_select(|| post_cmd(UiCommand::library_page(Page::History))),
                MenuItem::new("搜索引擎")
                    .on_select(|| post_cmd(UiCommand::library_page(Page::Engines))),
                MenuItem::new("下载")
                    .on_select(|| post_cmd(UiCommand::library_page(Page::Downloads))),
                MenuItem::separator(),
                MenuItem::new("新建标签页").on_select(|| post_cmd(UiCommand::NewTab)),
                MenuItem::new("新建无痕会话").on_select(|| post_cmd(UiCommand::NewPrivateTab)),
                MenuItem::new("新建普通标签页").on_select(|| post_cmd(UiCommand::NewNormalTab)),
                MenuItem::separator(),
                MenuItem::new("应用设置").on_select(|| post_cmd(UiCommand::OpenSettings)),
            ]);
            items
        }
    };
    if items.is_empty() {
        return;
    }
    if let (Some(x), Some(y)) = (req.x, req.y) {
        drop(popup_menu_at(items, point(px(x), px(y))));
    } else {
        drop(popup_menu(items));
    }
}

fn action_button(
    label: impl IntoReactive<SharedString>,
    help: &'static str,
    width_px: f32,
    bg_hex: u32,
    fg_hex: u32,
    on_press: impl Fn() + 'static,
) -> AnyElement {
    view()
        .w(px(width_px))
        .h(px(40.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .bg(rgb(bg_hex))
        .cursor_pointer()
        .tooltip(text(help))
        .on_press(move |_: &PressEvent| on_press())
        .child(
            text(label)
                .text_size(px(14.0))
                .text_color(rgb(fg_hex))
                .number_of_lines(1),
        )
        .into_element()
}

pub struct BrowserShellRoot;

#[derive(Clone, PartialEq, Props)]
pub struct ShellRootProps {
    pub initial_json: String,
}

impl Component for BrowserShellRoot {
    type Props = ShellRootProps;
    type Event = NoEvent;

    fn view(props: Self::Props, _cx: Scope<Self::Event>) -> impl IntoElement {
        let initial: ChromeSnapshot = serde_json::from_str(&props.initial_json).unwrap_or_default();
        let state = signal(initial.clone());
        let draft = signal(initial.address_text.clone());
        let last_focus_gen = signal(initial.focus_generation);
        let viewport_rect = signal(RectSnapshot::default());
        let bar_rect = signal(RectSnapshot::default());
        let addr_ref = element_ref();

        on_host_event(EVENT_CHROME_STATE, move |value| {
            if let Ok(next) = serde_json::from_value::<ChromeSnapshot>(value.clone()) {
                let should_focus = next.editing && next.focus_generation != last_focus_gen.get();
                if next.editing && (should_focus || draft.get() != next.address_text) {
                    draft.set(next.address_text.clone());
                }
                if should_focus {
                    last_focus_gen.set(next.focus_generation);
                }
                state.set(next);
                if should_focus {
                    addr_ref.focus();
                    addr_ref.select_all();
                }
            }
        });

        on_host_event(EVENT_OPEN_MENU, move |value| {
            if let Ok(req) = serde_json::from_value::<MenuRequest>(value.clone()) {
                let snap = state.get();
                show_native_menu(&snap, &req);
            }
        });

        let surface_key = move || json!(state.get().surface_key);
        let active_tab_prop = move || json!(state.get().active_tab);

        view()
            .flex_col()
            .w_full()
            .h_full()
            .bg(rgb(COLOR_WHITE))
            .child(
                // Viewport container hosting the registered CEF NativeComponent.
                view()
                    .flex_1()
                    .w_full()
                    .on_layout(move |b: &Bounds<Points>| {
                        let rect = bounds_to_rect(*b);
                        if viewport_rect.get() != rect {
                            viewport_rect.set(rect);
                            post_layout(LayoutReport {
                                viewport: rect,
                                bar: bar_rect.get(),
                            });
                        }
                    })
                    .child(
                        native(CEF_NATIVE_COMPONENT)
                            .prop("surfaceKey", surface_key)
                            .prop("activeTab", active_tab_prop)
                            .w_full()
                            .h_full(),
                    ),
            )
            .child(when(
                move || state.get().settings_open,
                move || {
                    view()
                        .w_full()
                        .bg(rgb(COLOR_SURFACE))
                        .border_t_1()
                        .border_t_color(rgb(COLOR_BORDER))
                        .px(px(14.0))
                        .py(px(10.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            view()
                                .flex_col()
                                .flex_1()
                                .gap(px(2.0))
                                .child(
                                    text(move || {
                                        state.get().settings.as_ref().map_or_else(
                                            || "应用设置".to_owned(),
                                            |s| format!("{} · {} 个标签页", s.label, s.tab_count),
                                        )
                                    })
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(COLOR_INK))
                                    .number_of_lines(1),
                                )
                                .child(
                                    text(move || {
                                        state.get().settings.as_ref().map_or_else(
                                            String::new,
                                            |s| {
                                                let mode = if s.private {
                                                    "无痕会话"
                                                } else {
                                                    "标准配置"
                                                };
                                                format!(
                                                    "{mode} · 已安装 {} 个应用 · {}",
                                                    s.installed_apps, s.active_address
                                                )
                                            },
                                        )
                                    })
                                    .text_size(px(11.0))
                                    .text_color(rgb(COLOR_MUTED))
                                    .number_of_lines(1),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(action_button(
                                    "安装管理",
                                    "打开安装管理",
                                    78.0,
                                    COLOR_SELECTED,
                                    COLOR_ACCENT,
                                    || {
                                        post_cmd(UiCommand::CloseSettings);
                                        post_cmd(UiCommand::Manager);
                                    },
                                ))
                                .child(action_button(
                                    "桌面",
                                    "打开桌面",
                                    54.0,
                                    COLOR_WHITE,
                                    COLOR_INK,
                                    || {
                                        post_cmd(UiCommand::CloseSettings);
                                        post_cmd(UiCommand::Desk);
                                    },
                                ))
                                .child(action_button(
                                    "关闭",
                                    "关闭设置",
                                    54.0,
                                    COLOR_WHITE,
                                    COLOR_INK,
                                    || post_cmd(UiCommand::CloseSettings),
                                )),
                        )
                },
            ))
            .child(when(
                move || state.get().show_chrome,
                move || {
                    view()
                        .w_full()
                        .h(px(CHROME_BAR_HEIGHT as f32))
                        .flex_shrink_0()
                        .bg(rgb(COLOR_SURFACE))
                        .border_t_1()
                        .border_t_color(rgb(COLOR_BORDER))
                        .px(px(10.0))
                        .py(px(10.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .on_layout(move |b: &Bounds<Points>| {
                            let rect = bounds_to_rect(*b);
                            if bar_rect.get() != rect {
                                bar_rect.set(rect);
                                post_layout(LayoutReport {
                                    viewport: viewport_rect.get(),
                                    bar: rect,
                                });
                            }
                        })
                        .child(
                            when(
                                move || state.get().editing,
                                move || {
                                    view()
                                        .flex_1()
                                        .h(px(40.0))
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(action_button(
                                            "←",
                                            "后退",
                                            36.0,
                                            COLOR_WHITE,
                                            COLOR_INK,
                                            || post_cmd(UiCommand::Back),
                                        ))
                                        .child(action_button(
                                            "→",
                                            "前进",
                                            36.0,
                                            COLOR_WHITE,
                                            COLOR_INK,
                                            || post_cmd(UiCommand::Forward),
                                        ))
                                        .child(action_button(
                                            "↻",
                                            "重新加载",
                                            36.0,
                                            COLOR_WHITE,
                                            COLOR_INK,
                                            || post_cmd(UiCommand::Reload),
                                        ))
                                        .child(
                                            input()
                                                .element_ref(&addr_ref)
                                                .flex_1()
                                                .h(px(36.0))
                                                .px(px(10.0))
                                                .rounded(px(8.0))
                                                .bg(rgb(COLOR_WHITE))
                                                .border_1()
                                                .border_color(rgb(COLOR_BORDER))
                                                .text_color(rgb(COLOR_INK))
                                                .text_size(px(13.0))
                                                .placeholder("搜索或输入网址")
                                                .value(move || draft.get())
                                                .on_change(move |value: &str| {
                                                    let owned = value.to_owned();
                                                    draft.set(owned.clone());
                                                    post_cmd(UiCommand::AddressDraft {
                                                        text: owned,
                                                    });
                                                })
                                                .on_submit(move |value: &str| {
                                                    post_cmd(UiCommand::SubmitAddress {
                                                        text: value.to_owned(),
                                                    });
                                                })
                                                .on_focus(move || {
                                                    post_cmd(UiCommand::AddressFocusChanged {
                                                        focused: true,
                                                    });
                                                })
                                                .on_blur(move || {
                                                    post_cmd(UiCommand::AddressFocusChanged {
                                                        focused: false,
                                                    });
                                                })
                                                .on_key_down(move |ev: &KeyEvent| {
                                                    if ev.key.as_ref() == "Escape" {
                                                        post_cmd(UiCommand::CancelAddress);
                                                    }
                                                }),
                                        )
                                        .child(action_button(
                                            "前往",
                                            "打开网址或搜索",
                                            56.0,
                                            COLOR_SELECTED,
                                            COLOR_ACCENT,
                                            move || {
                                                post_cmd(UiCommand::SubmitAddress {
                                                    text: draft.get(),
                                                });
                                            },
                                        ))
                                        .child(action_button(
                                            "×",
                                            "取消",
                                            36.0,
                                            COLOR_WHITE,
                                            COLOR_INK,
                                            || post_cmd(UiCommand::CancelAddress),
                                        ))
                                },
                            )
                            .otherwise(move || {
                                view()
                                    .flex_1()
                                    .h(px(40.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(action_button(
                                        "＋",
                                        "新建标签页",
                                        40.0,
                                        COLOR_WHITE,
                                        COLOR_INK,
                                        || post_cmd(UiCommand::NewTab),
                                    ))
                                    .child(
                                        view()
                                            .flex_1()
                                            .h(px(40.0))
                                            .flex_row()
                                            .items_center()
                                            .gap(px(4.0))
                                            .overflow_hidden()
                                            .child(each(
                                                move || state.get().visible_tabs,
                                                |tab: &TabItem| tab.id,
                                                move |item: ReadSignal<TabItem>, _| {
                                                    let is_selected = move || {
                                                        state.get().active_tab
                                                            == Some(item.get().id)
                                                    };
                                                    let show_close = move || {
                                                        is_selected() || state.get().total_tabs > 1
                                                    };
                                                    view()
                                                        .h(px(40.0))
                                                        .w(move || px(state.get().tab_width as f32))
                                                        .flex_shrink_0()
                                                        .flex_row()
                                                        .items_center()
                                                        .rounded(px(8.0))
                                                        .bg(move || {
                                                            if is_selected() {
                                                                rgb(COLOR_SELECTED)
                                                            } else {
                                                                rgb(COLOR_WHITE)
                                                            }
                                                        })
                                                        .overflow_hidden()
                                                        .child(
                                                            view()
                                                                .flex_1()
                                                                .h_full()
                                                                .px(px(10.0))
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_press(move |_: &PressEvent| {
                                                                    post_cmd(
                                                                        UiCommand::SelectTab {
                                                                            id: item.get().id,
                                                                        },
                                                                    );
                                                                })
                                                                .child(
                                                                    text(move || {
                                                                        let t = item.get();
                                                                        if t.bookmarked {
                                                                            format!("★ {}", t.title)
                                                                        } else {
                                                                            t.title
                                                                        }
                                                                    })
                                                                    .text_size(px(13.0))
                                                                    .text_color(move || {
                                                                        if is_selected() {
                                                                            rgb(COLOR_ACCENT)
                                                                        } else {
                                                                            rgb(COLOR_INK)
                                                                        }
                                                                    })
                                                                    .number_of_lines(1),
                                                                ),
                                                        )
                                                        .child(when(show_close, move || {
                                                            view()
                                                                .w(px(30.0))
                                                                .h_full()
                                                                .flex_shrink_0()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .tooltip(text("关闭标签页"))
                                                                .on_press(move |_: &PressEvent| {
                                                                    post_cmd(UiCommand::CloseTab {
                                                                        id: item.get().id,
                                                                    });
                                                                })
                                                                .child(
                                                                    text("×")
                                                                        .text_size(px(13.0))
                                                                        .text_color(rgb(
                                                                            COLOR_MUTED,
                                                                        )),
                                                                )
                                                        }))
                                                },
                                            )),
                                    )
                                    .child(action_button(
                                        move || state.get().total_tabs.max(1).to_string(),
                                        "全部标签页",
                                        40.0,
                                        COLOR_WHITE,
                                        COLOR_INK,
                                        || post_cmd(UiCommand::OpenOverviewMenu),
                                    ))
                                    .child(action_button(
                                        "⋮",
                                        "更多操作",
                                        40.0,
                                        COLOR_WHITE,
                                        COLOR_INK,
                                        || post_cmd(UiCommand::OpenOverflowMenu),
                                    ))
                            }),
                        )
                },
            ))
    }
}

pub fn shell_root(initial: ChromeSnapshot) -> nsh_engine::App {
    let initial_json = serde_json::to_string(&initial).unwrap_or_default();
    let mut capabilities = Capabilities::all();
    capabilities.host = vec!["dweb.chrome.*".to_owned()];
    nsh_engine::App::Rust(
        nsh_engine::Root::new::<BrowserShellRoot>(move || ShellRootProps {
            initial_json: initial_json.clone(),
        })
        .capabilities(capabilities),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_declares_chrome_host_grants() {
        let nsh_engine::App::Rust(root) = shell_root(ChromeSnapshot::default()) else {
            panic!("expected Rust shell root");
        };
        let access = nsh_core::access::Access {
            declared: root.capabilities_ref().cloned().expect("capabilities"),
            granted: None,
        };
        assert!(access.allows_host(CMD_CHROME_ACTION));
        assert!(access.allows_host(CMD_CHROME_LAYOUT));
        assert!(!access.allows_host("dweb.taskbar.action"));
    }
}
