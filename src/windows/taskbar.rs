//! A small always-on-top switcher for the independent application windows.
use super::{Action, Shell, current};
use cef::*;
use fde2e_browser::modules::{BROWSER, DESK, JMM};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
};

const BAR: u32 = 0xfff2f4fa;
const SELECTED: u32 = 0xffd9e7ff;
const INK: u32 = 0xff1d2a40;
const ACCENT: u32 = 0xff134ea2;
const BAR_MAX_WIDTH: i32 = 960;
const DESK_WIDTH: i32 = 84;
const ITEM_WIDTH: i32 = 124;
const CLOSE_WIDTH: i32 = 36;
const HEIGHT: i32 = 64;

#[derive(Clone, Eq, PartialEq)]
struct Item {
    key: String,
    label: String,
}

struct Entry {
    key: String,
    button: LabelButton,
    close: LabelButton,
}

#[derive(Default)]
struct State {
    panel: RefCell<Option<Panel>>,
    content: RefCell<Option<Panel>>,
    scroller: RefCell<Option<ScrollView>>,
    items: RefCell<Vec<Item>>,
    entries: RefCell<Vec<Entry>>,
    desk: RefCell<Option<LabelButton>>,
    hidden: RefCell<Vec<Weak<super::windows::Surface>>>,
    restore_key: RefCell<Option<String>>,
}

pub(super) struct Taskbar {
    window: Window,
    state: Rc<State>,
}

pub(super) struct Status {
    pub visible: bool,
    pub active: bool,
    pub topmost: bool,
    pub no_activate: bool,
    pub tool_window: bool,
    pub bounds: Rect,
    pub items: Vec<String>,
    pub hidden: usize,
    pub child_views: usize,
    pub horizontal_scrollbar: bool,
}

impl Taskbar {
    fn new() -> Option<Self> {
        let state = Rc::new(State::default());
        let mut delegate = BarWindow::new(Rc::clone(&state));
        let window = window_create_top_level(Some(&mut delegate))?;
        window.set_title(Some(&CefString::from("DWeb 应用")));
        window.set_always_on_top(1);
        let handle = window.window_handle().0.cast();
        unsafe {
            let style = GetWindowLongPtrW(handle, GWL_STYLE) as u32;
            let chrome = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
            SetWindowLongPtrW(handle, GWL_STYLE, (style & !chrome) as isize);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(
                handle,
                GWL_EXSTYLE,
                (style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize,
            );
            SetWindowPos(
                handle,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        Some(Self { window, state })
    }

    fn update(&self, items: Vec<Item>, active: Option<&str>, work_area: Rect) {
        let changed = *self.state.items.borrow() != items;
        if changed {
            let Some(content) = self.state.content.borrow().clone() else {
                return;
            };
            content.remove_all_child_views();
            self.state.entries.borrow_mut().clear();

            for item in &items {
                let Some(button) = make_button(
                    Some(item.key.clone()),
                    false,
                    &item.label,
                    &format!("切换到{}", item.label),
                    ITEM_WIDTH,
                ) else {
                    continue;
                };
                let Some(close) = make_button(
                    Some(item.key.clone()),
                    true,
                    "×",
                    &format!("关闭{}", item.label),
                    CLOSE_WIDTH,
                ) else {
                    continue;
                };
                content.add_child_view(Some(&mut View::from(&button)));
                content.add_child_view(Some(&mut View::from(&close)));
                self.state.entries.borrow_mut().push(Entry {
                    key: item.key.clone(),
                    button,
                    close,
                });
            }
            self.state.items.replace(items.clone());
            let button_count = items.len() as i32 * 2;
            let content_width = (items.len() as i32)
                .saturating_mul(ITEM_WIDTH + CLOSE_WIDTH)
                .saturating_add(button_count.saturating_sub(1) * 6)
                .max(1);
            content.set_size(Some(&Size {
                width: content_width,
                height: HEIGHT - 6,
            }));
            content.layout();
            let _ = self.state.scroller.borrow();
            self.window.layout();
        }

        if let Some(desk) = self.state.desk.borrow().as_ref() {
            let selected = active == Some(DESK);
            let label = CefString::from(if self.state.hidden.borrow().is_empty() {
                "显示桌面"
            } else {
                "恢复工作区"
            });
            desk.set_text(Some(&label));
            desk.set_tooltip_text(Some(&label));
            desk.set_accessible_name(Some(&label));
            desk.set_background_color(if selected { SELECTED } else { BAR });
            desk.set_enabled_text_colors(if selected { ACCENT } else { INK });
        }
        for entry in self.state.entries.borrow().iter() {
            let selected = active == Some(entry.key.as_str());
            entry
                .button
                .set_background_color(if selected { SELECTED } else { BAR });
            entry
                .button
                .set_enabled_text_colors(if selected { ACCENT } else { INK });
        }

        let item_count = items.len() as i32;
        let preferred_width = 100 + item_count * (ITEM_WIDTH + CLOSE_WIDTH + 12);
        let width = preferred_width
            .min(BAR_MAX_WIDTH)
            .min(work_area.width.saturating_sub(24).max(240));
        let height = HEIGHT + 14;
        let bounds = Rect {
            x: work_area.x + (work_area.width - width) / 2,
            y: work_area.y + work_area.height - height - 12,
            width,
            height,
        };
        self.window.set_bounds(Some(&bounds));
        self.window.layout();
        if self.window.is_visible() == 0 {
            self.window.show();
        }
        self.window.bring_to_top();
    }

    fn hide(&self) {
        if self.window.is_closed() == 0 && self.window.is_visible() != 0 {
            self.window.hide();
        }
    }

    fn click_point(&self, key: &str, close: bool) -> Option<(i32, i32)> {
        let view = if key == DESK {
            self.state
                .desk
                .borrow()
                .clone()
                .map(|button| View::from(&button))
        } else {
            self.state
                .entries
                .borrow()
                .iter()
                .find(|entry| entry.key == key)
                .map(|entry| View::from(if close { &entry.close } else { &entry.button }))
        }?;
        let bounds = view.bounds_in_screen();
        (bounds.width > 0 && bounds.height > 0)
            .then_some((bounds.x + bounds.width / 2, bounds.y + bounds.height / 2))
    }
}

pub(super) fn click_point(shell: &Shell, key: &str, close: bool) -> Option<(i32, i32)> {
    let taskbar = shell.taskbar.borrow();
    let bar = taskbar.as_ref()?;
    let (x, y) = bar.click_point(key, close)?;
    let scale = bar
        .window
        .display()
        .map_or(1.0, |display| display.device_scale_factor());
    Some((
        (x as f32 * scale).round() as i32,
        (y as f32 * scale).round() as i32,
    ))
}

pub(super) fn status(shell: &Shell) -> Option<Status> {
    let bar = shell.taskbar.borrow();
    let bar = bar.as_ref()?;
    let ex_style =
        unsafe { GetWindowLongPtrW(bar.window.window_handle().0.cast(), GWL_EXSTYLE) as u32 };
    let bounds = bar.window.bounds();
    Some(Status {
        visible: bar.window.is_visible() != 0,
        active: bar.window.is_active() != 0,
        topmost: bar.window.is_always_on_top() != 0,
        no_activate: ex_style & WS_EX_NOACTIVATE != 0,
        tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
        bounds,
        items: bar
            .state
            .items
            .borrow()
            .iter()
            .map(|item| item.key.clone())
            .collect(),
        hidden: bar.state.hidden.borrow().len(),
        child_views: bar
            .state
            .panel
            .borrow()
            .as_ref()
            .map_or(0, Panel::child_view_count),
        horizontal_scrollbar: bar
            .state
            .scroller
            .borrow()
            .as_ref()
            .is_some_and(|scroller| scroller.has_horizontal_scrollbar() != 0),
    })
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        if self.window.is_closed() == 0 {
            self.window.close();
        }
    }
}

fn make_button(
    key: Option<String>,
    close: bool,
    text: &str,
    tooltip: &str,
    width: i32,
) -> Option<LabelButton> {
    let button = label_button_create(
        Some(&mut ButtonAction::new(key, close)),
        Some(&CefString::from(text)),
    )?;
    let label = CefString::from(tooltip);
    button.set_tooltip_text(Some(&label));
    button.set_accessible_name(Some(&label));
    let size = Size { width, height: 44 };
    button.set_minimum_size(Some(&size));
    button.set_maximum_size(Some(&size));
    button.set_enabled_text_colors(INK);
    button.set_horizontal_alignment(HorizontalAlignment::CENTER);
    button.set_ink_drop_enabled(1);
    button.set_background_color(BAR);
    Some(button)
}

fn work_area(window: &Window) -> Rect {
    window
        .display()
        .or_else(display_get_primary)
        .map(|display| display.work_area())
        .unwrap_or(Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        })
}

pub(super) fn sync(shell: &Shell) {
    if shell.quitting.get() {
        shell.taskbar.replace(None);
        return;
    }
    let windows = shell.windows.borrow();
    let desk_open = windows
        .get(DESK)
        .is_some_and(|surface| surface.window.is_closed() == 0);
    let mut items = windows
        .values()
        .filter(|surface| surface.key != DESK && surface.window.is_closed() == 0)
        .map(|surface| {
            let label = match surface.key.as_str() {
                BROWSER => "浏览器".to_owned(),
                JMM => "安装管理".to_owned(),
                key => shell
                    .apps
                    .borrow()
                    .get(key)
                    .map(|app| app.app().short_name.clone())
                    .unwrap_or_else(|| key.to_owned()),
            };
            Item {
                key: surface.key.clone(),
                label,
            }
        })
        .collect::<Vec<_>>();
    let active = shell.active().map(|tab| tab.surface.key.clone());
    items.sort_by(|left, right| {
        (Some(right.key.as_str()) == active.as_deref())
            .cmp(&(Some(left.key.as_str()) == active.as_deref()))
            .then_with(|| left.key.cmp(&right.key))
    });
    let fullscreen = windows.values().any(|surface| surface.fullscreen());
    drop(windows);

    if !desk_open || items.is_empty() {
        shell.taskbar.replace(None);
        return;
    }
    if fullscreen {
        if let Some(taskbar) = shell.taskbar.borrow().as_ref() {
            taskbar.hide();
        }
        return;
    }

    if shell.taskbar.borrow().is_none() {
        shell.taskbar.replace(Taskbar::new());
    }
    if let Some(taskbar) = shell.taskbar.borrow().as_ref() {
        taskbar.update(items, active.as_deref(), work_area(&taskbar.window));
    }
}

wrap_button_delegate! {
    struct ButtonAction { key: Option<String>, close: bool }

    impl ViewDelegate {}

    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) {
            let Some(shell) = current() else { return };
            if let Some(key) = &self.key {
                if self.close {
                    if let Some(surface) = shell.surface_for(key) {
                        surface.window.close();
                    }
                } else {
                    shell.focus_surface(key);
                }
            } else {
                toggle_workspace(&shell);
            }
        }
    }
}

pub(super) fn toggle_workspace(shell: &Shell) {
    if restore_workspace(shell) {
        return;
    }
    let Some(desk) = shell.surface_for(DESK) else {
        return;
    };
    let windows = shell.windows.borrow().values().cloned().collect::<Vec<_>>();
    let visible = windows
        .iter()
        .filter(|surface| {
            surface.key != DESK
                && surface.window.is_closed() == 0
                && surface.window.is_visible() != 0
                && surface.window.is_minimized() == 0
                && !surface.fullscreen()
        })
        .cloned()
        .collect::<Vec<_>>();
    if visible.is_empty() {
        shell.focus_surface(&desk.key);
        return;
    }
    let restore_key = shell.active().map(|tab| tab.surface.key.clone());
    let state = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| Rc::clone(&bar.state));
    if let Some(state) = state {
        state
            .hidden
            .replace(visible.iter().map(Rc::downgrade).collect());
        state.restore_key.replace(restore_key);
    }
    shell.focus_surface(DESK);
    for surface in visible {
        surface.window.hide();
    }
    Action::SyncBar.later();
}

pub(super) fn restore_workspace(shell: &Shell) -> bool {
    let state = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| Rc::clone(&bar.state));
    let Some(state) = state else { return false };
    let hidden = state.hidden.take();
    if hidden.is_empty() {
        return false;
    }
    let restore_key = state.restore_key.take();
    let windows = hidden
        .into_iter()
        .filter_map(|surface| surface.upgrade())
        .filter(|surface| surface.window.is_closed() == 0)
        .collect::<Vec<_>>();
    for surface in &windows {
        if surface.window.is_minimized() != 0 {
            surface.window.restore();
        } else {
            surface.window.show();
        }
    }
    let target = restore_key
        .as_deref()
        .and_then(|key| windows.iter().find(|surface| surface.key == key))
        .or_else(|| windows.last());
    if let Some(surface) = target {
        shell.focus_surface(&surface.key);
    }
    Action::SyncBar.later();
    true
}

pub(super) fn window_gone(shell: &Shell, key: &str) {
    let state = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| Rc::clone(&bar.state));
    let Some(state) = state else { return };
    if key == DESK {
        if !shell.quitting.get() {
            restore_workspace(shell);
        }
    } else {
        state
            .hidden
            .borrow_mut()
            .retain(|surface| surface.upgrade().is_some_and(|surface| surface.key != key));
        if state.hidden.borrow().is_empty() {
            state.restore_key.take();
        }
    }
}

pub(super) fn selected_task(shell: &Shell, surface: &super::windows::Surface) {
    if surface.key == DESK {
        return;
    }
    let state = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| Rc::clone(&bar.state));
    let Some(state) = state else { return };
    state
        .hidden
        .borrow_mut()
        .retain(|item| item.upgrade().is_some_and(|item| item.key != surface.key));
    if state.hidden.borrow().is_empty() {
        state.restore_key.take();
    }
}

pub(super) fn quitting(shell: &Shell) {
    shell.quitting.set(true);
    if let Some(state) = shell
        .taskbar
        .borrow()
        .as_ref()
        .map(|bar| Rc::clone(&bar.state))
    {
        state.hidden.take();
        state.restore_key.take();
    }
    shell.taskbar.replace(None);
}

wrap_window_delegate! {
    struct BarWindow { state: Rc<State> }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: BAR_MAX_WIDTH, height: HEIGHT + 14 }
        }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 240, height: HEIGHT + 14 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            let Some(root_layout) = window.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 1,
                inside_border_insets: Insets { top: 7, bottom: 7, left: 8, right: 8 },
                between_child_spacing: 6,
                cross_axis_alignment: AxisAlignment::CENTER,
                ..Default::default()
            })) else { return };
            let Some(panel) = panel_create(None) else { return };
            panel.set_background_color(BAR);
            let Some(panel_layout) = panel
                .set_to_box_layout(Some(&BoxLayoutSettings {
                    horizontal: 1,
                    inside_border_insets: Insets {
                        top: 0,
                        bottom: 0,
                        left: 0,
                        right: 0,
                    },
                    between_child_spacing: 0,
                    cross_axis_alignment: AxisAlignment::CENTER,
                    ..Default::default()
                }))
            else {
                return;
            };
            window.add_child_view(Some(&mut View::from(&panel)));
            self.state.panel.replace(Some(panel.clone()));

            let Some(desk) = make_button(None, false, "桌面", "打开桌面", DESK_WIDTH) else { return };
            panel.add_child_view(Some(&mut View::from(&desk)));
            self.state.desk.replace(Some(desk));

            let Some(scroller) = scroll_view_create(None) else { return };
            let Some(content) = panel_create(None) else { return };
            content.set_background_color(BAR);
            if content
                .set_to_box_layout(Some(&BoxLayoutSettings {
                    horizontal: 1,
                    inside_border_insets: Insets::default(),
                    between_child_spacing: 6,
                    cross_axis_alignment: AxisAlignment::CENTER,
                    ..Default::default()
                }))
                .is_none()
            {
                return;
            }
            scroller.set_content_view(Some(&mut View::from(&content)));
            panel.add_child_view(Some(&mut View::from(&scroller)));
            panel_layout.set_flex_for_view(Some(&mut View::from(&scroller)), 1);
            root_layout.set_flex_for_view(Some(&mut View::from(&panel)), 1);
            self.state.content.replace(Some(content));
            self.state.scroller.replace(Some(scroller));
        }

        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 { 0 }
        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 { 0 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 { 0 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 { 0 }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 { 0 }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
    }
}
