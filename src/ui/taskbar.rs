//! Shared pure-Rust NSH root component for desktop floating/topmost taskbars.

use super::model::{
    CMD_TASKBAR_ACTION, EVENT_TASKBAR_STATE, TaskbarCommand, TaskbarItem, TaskbarSnapshot,
};
use nsh_core::prelude::*;

const COLOR_BAR: u32 = 0xf0f4fb;
const COLOR_ITEM: u32 = 0xffffff;
const COLOR_ACTIVE: u32 = 0xd9e7ff;
const COLOR_INK: u32 = 0x1d2a40;
const COLOR_ACCENT: u32 = 0x134ea2;
const COLOR_BORDER: u32 = 0xcad6ea;
const COLOR_MARKER: u32 = 0x2468d8;
const BAR_WIDTH: f32 = 64.0;
const GRIP_HEIGHT: f32 = 23.0;
const FOOT_HEIGHT: f32 = 52.0;
const ROW_HEIGHT: f32 = 51.0;

fn post_taskbar(cmd: TaskbarCommand) {
    if let Ok(value) = serde_json::to_value(cmd) {
        host_post(CMD_TASKBAR_ACTION, value);
    }
}

pub struct TaskbarRoot;

#[derive(Clone, PartialEq, Props)]
pub struct TaskbarRootProps {
    pub initial_json: String,
}

impl Component for TaskbarRoot {
    type Props = TaskbarRootProps;
    type Event = NoEvent;

    fn view(props: Self::Props, _cx: Scope<Self::Event>) -> impl IntoElement {
        let initial: TaskbarSnapshot =
            serde_json::from_str(&props.initial_json).unwrap_or_default();
        let state = signal(initial);

        on_host_event(EVENT_TASKBAR_STATE, move |value| {
            if let Ok(next) = serde_json::from_value::<TaskbarSnapshot>(value.clone()) {
                state.set(next);
            }
        });

        view()
            .w(px(BAR_WIDTH))
            .h_full()
            .bg(rgb(COLOR_BAR))
            .border_1()
            .border_color(rgb(COLOR_BORDER))
            .rounded(px(12.0))
            .items_center()
            .flex_col()
            .child(
                view()
                    .w_full()
                    .h(px(GRIP_HEIGHT))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .child(
                        view()
                            .w(px(24.0))
                            .h(px(4.0))
                            .rounded(px(2.0))
                            .bg(rgb(COLOR_BORDER)),
                    ),
            )
            .child(view().w_full().flex_1().overflow_hidden().child(each(
                move || state.get().items,
                |item: &TaskbarItem| item.key.clone(),
                move |item: ReadSignal<TaskbarItem>, _| {
                    view()
                        .w_full()
                        .h(px(ROW_HEIGHT))
                        .flex_shrink_0()
                        .flex_row()
                        .items_center()
                        .cursor_pointer()
                        .tooltip(text(move || item.get().label))
                        .on_press(move |_: &PressEvent| {
                            post_taskbar(TaskbarCommand::Select {
                                key: item.get().key,
                            });
                        })
                        .on_context_menu(move |_: &ContextMenuEvent| {
                            post_taskbar(TaskbarCommand::Close {
                                key: item.get().key,
                            });
                        })
                        .child(view().w(px(4.0)).h(px(16.0)).rounded(px(2.0)).bg(move || {
                            if item.get().active {
                                rgb(COLOR_MARKER)
                            } else {
                                rgb(COLOR_BAR)
                            }
                        }))
                        .child(
                            view()
                                .w(px(40.0))
                                .h(px(40.0))
                                .rounded(px(10.0))
                                .bg(move || {
                                    if item.get().active {
                                        rgb(COLOR_ACTIVE)
                                    } else {
                                        rgb(COLOR_ITEM)
                                    }
                                })
                                .items_center()
                                .justify_center()
                                .child(
                                    text(move || {
                                        item.get().label.chars().next().unwrap_or('•').to_string()
                                    })
                                    .text_size(px(18.0))
                                    .text_color(move || {
                                        if item.get().active {
                                            rgb(COLOR_ACCENT)
                                        } else {
                                            rgb(COLOR_INK)
                                        }
                                    })
                                    .number_of_lines(1),
                                ),
                        )
                },
            )))
            .child(
                view()
                    .w_full()
                    .h(px(FOOT_HEIGHT))
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(rgb(COLOR_BORDER))
                    .items_center()
                    .justify_center()
                    .child(
                        view()
                            .w(px(40.0))
                            .h(px(40.0))
                            .rounded(px(10.0))
                            .bg(move || {
                                if state.get().desk_active {
                                    rgb(COLOR_ACTIVE)
                                } else {
                                    rgb(COLOR_ITEM)
                                }
                            })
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
                                text("桌面")
                                    .text_size(px(12.0))
                                    .text_color(move || {
                                        if state.get().desk_active {
                                            rgb(COLOR_ACCENT)
                                        } else {
                                            rgb(COLOR_INK)
                                        }
                                    })
                                    .number_of_lines(1),
                            ),
                    ),
            )
    }
}

pub fn taskbar_root(initial: TaskbarSnapshot) -> nsh_engine::App {
    let initial_json = serde_json::to_string(&initial).unwrap_or_default();
    nsh_engine::App::Rust(nsh_engine::Root::new::<TaskbarRoot>(move || {
        TaskbarRootProps {
            initial_json: initial_json.clone(),
        }
    }))
}
