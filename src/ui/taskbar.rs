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
            .w_full()
            .h_full()
            .bg(rgb(COLOR_BAR))
            .border_1()
            .border_color(rgb(COLOR_BORDER))
            .rounded(px(12.0))
            .px(px(8.0))
            .py(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                view()
                    .w(px(68.0))
                    .h(px(36.0))
                    .flex_shrink_0()
                    .rounded(px(8.0))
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
                    .tooltip(text("打开桌面"))
                    .on_press(|_: &PressEvent| post_taskbar(TaskbarCommand::Desk))
                    .child(
                        text("桌面")
                            .text_size(px(13.0))
                            .text_color(move || {
                                if state.get().desk_active {
                                    rgb(COLOR_ACCENT)
                                } else {
                                    rgb(COLOR_INK)
                                }
                            })
                            .number_of_lines(1),
                    ),
            )
            .child(
                view()
                    .flex_1()
                    .h(px(36.0))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .overflow_hidden()
                    .child(each(
                        move || state.get().items,
                        |item: &TaskbarItem| item.key.clone(),
                        move |item: ReadSignal<TaskbarItem>, _| {
                            view()
                                .h(px(36.0))
                                .px(px(12.0))
                                .rounded(px(8.0))
                                .bg(move || {
                                    if item.get().active {
                                        rgb(COLOR_ACTIVE)
                                    } else {
                                        rgb(COLOR_ITEM)
                                    }
                                })
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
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
                                .child(
                                    text(move || item.get().label)
                                        .text_size(px(13.0))
                                        .text_color(move || {
                                            if item.get().active {
                                                rgb(COLOR_ACCENT)
                                            } else {
                                                rgb(COLOR_INK)
                                            }
                                        })
                                        .number_of_lines(1),
                                )
                        },
                    )),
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
