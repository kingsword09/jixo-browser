use super::{Action, HOME, Shell};
use cef::*;
use fde2e_browser::library::{Page, recordable};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const SURFACE: u32 = 0xfff2f4fa;
const SELECTED: u32 = 0xffd9e7ff;
const INK: u32 = 0xff1d2a40;
const ACCENT: u32 = 0xff134ea2;
const COMMAND_BASE: i32 = 26_500;

#[derive(Clone, Eq, PartialEq)]
struct TabInfo {
    id: i32,
    title: String,
    address: String,
    saved: bool,
}

struct TabButtons {
    label: LabelButton,
    close: Option<LabelButton>,
    width: Cell<i32>,
}

impl TabButtons {
    fn resize(&self, width: i32) {
        let previous = self.width.replace(width);
        if previous == width {
            return;
        }
        let size = Size {
            width: width - if self.close.is_some() { 36 } else { 4 },
            height: 40,
        };
        if width > previous {
            self.label.set_maximum_size(Some(&size));
            self.label.set_minimum_size(Some(&size));
        } else {
            self.label.set_minimum_size(Some(&size));
            self.label.set_maximum_size(Some(&size));
        }
    }

    fn show(&self, visible: bool) {
        self.label.set_visible(i32::from(visible));
        if let Some(close) = &self.close {
            close.set_visible(i32::from(visible));
        }
    }
}

#[derive(Default)]
struct Strip {
    items: Vec<TabInfo>,
    active: i32,
    range: std::ops::Range<usize>,
    width: i32,
    mounted: std::ops::Range<usize>,
    buttons: Vec<Rc<TabButtons>>,
}

pub(super) struct Controls {
    model: RefCell<Strip>,
    requested_width: Cell<i32>,
    pending: Cell<bool>,
    pub rebuilds: Cell<u32>,
    pub resize_rebuilds: Cell<u32>,
    strip: Panel,
    tabs: Panel,
    count: LabelButton,
    editor: Panel,
    pub(super) address: Textfield,
}

fn row(outer: bool) -> Option<(Panel, BoxLayout)> {
    let panel = if outer {
        panel_create(Some(&mut Bar::new()))?
    } else {
        panel_create(None)?
    };
    panel.set_background_color(SURFACE);
    let layout = panel.set_to_box_layout(Some(&BoxLayoutSettings {
        horizontal: 1,
        inside_border_insets: if outer {
            Insets {
                top: 10,
                bottom: 10,
                left: 10,
                right: 10,
            }
        } else {
            Insets::default()
        },
        between_child_spacing: if outer { 6 } else { 0 },
        cross_axis_alignment: AxisAlignment::STRETCH,
        ..Default::default()
    }))?;
    Some((panel, layout))
}

fn button(
    parent: &Panel,
    action: Action,
    text: &str,
    help: &str,
    width: i32,
    color: u32,
) -> Option<LabelButton> {
    let item = label_button_create(
        Some(&mut Press::new(action, color)),
        Some(&CefString::from(text)),
    )?;
    let label = CefString::from(help);
    item.set_tooltip_text(Some(&label));
    item.set_accessible_name(Some(&label));
    let size = Size { width, height: 40 };
    item.set_minimum_size(Some(&size));
    item.set_maximum_size(Some(&size));
    item.set_enabled_text_colors(if color == SELECTED { ACCENT } else { INK });
    item.set_horizontal_alignment(HorizontalAlignment::CENTER);
    item.set_ink_drop_enabled(1);
    parent.add_child_view(Some(&mut View::from(&item)));
    item.set_background_color(color);
    Some(item)
}

impl Controls {
    pub(super) fn strip_bounds(&self) -> Rect {
        self.strip.bounds()
    }

    pub(super) fn install(window: &Window) -> Option<Self> {
        let (strip, strip_layout) = row(true)?;
        button(&strip, Action::New, "＋", "新建标签页  ⌘T", 40, SURFACE)?;
        let (tabs, _) = row(false)?;
        strip.add_child_view(Some(&mut View::from(&tabs)));
        strip_layout.set_flex_for_view(Some(&mut View::from(&tabs)), 1);
        let count = button(&strip, Action::Overview, "1", "全部标签页", 40, SURFACE)?;
        button(&strip, Action::Menu, "⋮", "更多操作", 40, SURFACE)?;
        window.add_child_view(Some(&mut View::from(&strip)));

        let (editor, edit_layout) = row(true)?;
        button(&editor, Action::Back, "←", "后退  ⌘[", 36, SURFACE)?;
        button(&editor, Action::Forward, "→", "前进  ⌘]", 36, SURFACE)?;
        button(&editor, Action::Reload, "↻", "重新加载  ⌘R", 36, SURFACE)?;
        let address = textfield_create(Some(&mut Address::new()))?;
        let label = CefString::from("搜索或输入网址");
        address.set_placeholder_text(Some(&label));
        address.set_accessible_name(Some(&label));
        editor.add_child_view(Some(&mut View::from(&address)));
        edit_layout.set_flex_for_view(Some(&mut View::from(&address)), 1);
        button(
            &editor,
            Action::Submit,
            "前往",
            "打开网址或搜索",
            56,
            SELECTED,
        )?;
        button(&editor, Action::Cancel, "×", "取消  Esc", 36, SURFACE)?;
        editor.set_visible(0);
        window.add_child_view(Some(&mut View::from(&editor)));
        Some(Self {
            model: RefCell::default(),
            requested_width: Cell::default(),
            pending: Cell::default(),
            rebuilds: Cell::default(),
            resize_rebuilds: Cell::default(),
            strip,
            tabs,
            count,
            editor,
            address,
        })
    }

    pub(super) fn hide(&self) {
        self.strip.set_visible(0);
        self.editor.set_visible(0);
    }

    pub(super) fn set_editing(&self, editing: bool) {
        self.editor.set_visible(i32::from(editing));
        self.strip.set_visible(i32::from(!editing));
    }

    pub(super) fn edit(&self, window: &Window, address: &str) {
        self.set_editing(true);
        self.address
            .set_text(Some(&CefString::from(if address == HOME {
                ""
            } else {
                address
            })));
        window.layout();
        self.address.request_focus();
        self.address.select_all(0);
    }

    pub(super) fn refresh(&self, shell: &Shell, surface: &super::Surface) {
        let Some(active) = surface.selected.get() else {
            return;
        };
        let items = shell
            .tabs
            .borrow()
            .entries()
            .iter()
            .filter(|(_, t)| t.surface.key == surface.key)
            .map(|(id, t)| TabInfo {
                id: *id,
                title: t.label().chars().take(80).collect(),
                address: t.address.clone(),
                saved: t.bookmarked,
            })
            .collect::<Vec<_>>();
        let len = items.len();
        {
            let mut model = self.model.borrow_mut();
            if model.active == active && model.items == items {
                return;
            }
            model.active = active;
            model.items = items;
        }
        self.count
            .set_text(Some(&CefString::from(len.to_string().as_str())));
        let width = surface.window.size().width;
        self.requested_width.set(width);
        self.layout_tabs(width, true);
    }

    pub(super) fn queue_resize(&self, width: i32) {
        if self.requested_width.replace(width) != width && !self.pending.replace(true) {
            Action::ResizeBrowser.later();
        }
    }

    pub(super) fn resize(&self, width: i32) {
        self.pending.set(false);
        self.requested_width.set(width);
        self.layout_tabs(width, false);
    }

    fn layout_tabs(&self, window_width: i32, changed: bool) {
        let available = (window_width - 162).max(180);
        let capacity = (available / 184).max(1) as usize;
        let width = (available / capacity as i32).clamp(180, 220);
        let mut model = self.model.borrow_mut();
        let len = model.items.len();
        let Some(index) = model.items.iter().position(|item| item.id == model.active) else {
            return;
        };
        let start = index.saturating_sub(capacity - 1);
        let range = start..len.min(start + capacity);
        // The visible interval expands monotonically with capacity for a
        // fixed selection. Keep recently clipped views attached and hidden.
        // Crossing the same breakpoint again then only toggles visibility.
        if !changed && model.mounted.start <= range.start && model.mounted.end >= range.end {
            if model.width == width && model.range == range {
                return;
            }
            let old = std::mem::replace(&mut model.range, range.clone());
            model.width = width;
            let start = model.mounted.start;
            let buttons = model.buttons.clone();
            drop(model);
            for (index, pair) in buttons.iter().enumerate() {
                let index = start + index;
                let visible = range.contains(&index);
                if visible {
                    pair.resize(width);
                }
                if old.contains(&index) != visible {
                    pair.show(visible);
                }
            }
            self.tabs.layout();
            return;
        }
        let active = model.active;
        let visible = model.items[range.clone()].to_vec();
        model.mounted = range.clone();
        model.range = range;
        model.width = width;
        let old = std::mem::take(&mut model.buttons);
        drop(model);
        drop(old);
        self.rebuilds.set(self.rebuilds.get() + 1);
        if !changed {
            self.resize_rebuilds.set(self.resize_rebuilds.get() + 1);
        }
        self.tabs.remove_all_child_views();
        let mut buttons = Vec::with_capacity(visible.len());
        for TabInfo {
            id,
            title,
            address,
            saved,
        } in visible
        {
            let color = if id == active { SELECTED } else { SURFACE };
            let close = address != HOME || len > 1;
            let label = if title.is_empty() {
                "新标签页"
            } else {
                title.trim()
            };
            let label = if saved {
                format!("★ {label}")
            } else {
                label.into()
            };
            let tooltip = if address == HOME {
                "搜索或输入网址"
            } else {
                &address
            };
            let inset = if close { 36 } else { 4 };
            let Some(label) = button(
                &self.tabs,
                Action::Select(id),
                &label,
                tooltip,
                width - inset,
                color,
            ) else {
                continue;
            };
            let close = if close {
                button(
                    &self.tabs,
                    Action::Close(id),
                    "×",
                    "关闭标签页  ⌘W",
                    32,
                    color,
                )
            } else {
                None
            };
            buttons.push(Rc::new(TabButtons {
                label,
                close,
                width: Cell::new(width),
            }));
        }
        let mut model = self.model.borrow_mut();
        if buttons.len() != model.mounted.len() {
            model.mounted = 0..0;
        }
        model.buttons = buttons;
        drop(model);
        self.tabs.layout();
    }

    pub(super) fn visible_tab_count(&self) -> usize {
        let buttons = self.model.borrow().buttons.clone();
        buttons
            .iter()
            .filter(|pair| pair.label.is_visible() != 0)
            .count()
    }

    pub(super) fn menu(&self, shell: &Shell, action: Action) {
        let entries: Vec<(Action, String)> = if matches!(action, Action::Overview) {
            shell
                .tabs
                .borrow()
                .entries()
                .iter()
                .filter(|(_, t)| t.surface.key == fde2e_browser::modules::BROWSER)
                .map(|(id, tab)| (Action::Select(*id), tab.label().chars().take(80).collect()))
                .collect()
        } else {
            let mut items = vec![
                (Action::Edit, "搜索或输入网址    ⌘L".into()),
                (Action::Back, "后退    ⌘[".into()),
                (Action::Forward, "前进    ⌘]".into()),
                (Action::Reload, "重新加载    ⌘R".into()),
                (Action::Home, "主页".into()),
                (Action::Desk, "桌面    ⇧⌘D".into()),
                (Action::Modules, "DWeb 模块".into()),
                (Action::Manager, "安装管理".into()),
                (Action::Library(Page::Bookmarks), "书签    ⇧⌘B".into()),
                (Action::Library(Page::History), "历史记录    ⌘Y".into()),
                (Action::Library(Page::Engines), "搜索引擎".into()),
                (Action::Library(Page::Downloads), "下载    ⌘J".into()),
                (Action::New, "新建标签页    ⌘T".into()),
                (Action::NewPrivate, "新建无痕会话    ⇧⌘N".into()),
                (Action::NewNormal, "新建普通标签页    ⌘N".into()),
            ];
            if let Some(tab) = shell.active()
                && recordable(&tab.address)
            {
                let label = if tab.bookmarked {
                    "移除书签    ⌘D"
                } else {
                    "添加书签    ⌘D"
                };
                items.insert(4, (Action::Bookmark, label.into()));
            }
            items
        };
        let actions = entries.iter().map(|(a, _)| *a).collect::<Vec<_>>();
        let Some(menu) = menu_model_create(Some(&mut Menu::new(actions))) else {
            return;
        };
        for (index, (action, label)) in entries.iter().enumerate() {
            let command_id = COMMAND_BASE + index as i32;
            let title = CefString::from(label.as_str());
            if let Action::Select(id) = action {
                menu.add_check_item(command_id, Some(&title));
                menu.set_checked(
                    command_id,
                    i32::from(shell.tabs.borrow().active() == Some(*id)),
                );
            } else {
                menu.add_item(command_id, Some(&title));
            }
        }
        let bounds = self.strip.bounds_in_screen();
        shell.surface().window.show_menu(
            Some(&mut menu.clone()),
            Some(&Point {
                x: bounds.x + bounds.width - 15,
                y: bounds.y,
            }),
            MenuAnchorPosition::TOPRIGHT,
        );
    }
}

wrap_panel_delegate! {
    struct Bar {}
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size { Size {width:430,height:60} }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size { Size {width:0,height:60} }
    }
    impl PanelDelegate {}
}

wrap_button_delegate! {
    struct Press { action: Action, color: u32 }
    impl ViewDelegate {
        fn on_theme_changed(&self, view: Option<&mut View>) {
            if let Some(view) = view { view.set_background_color(self.color); }
        }
    }
    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) { self.action.later(); }
    }
}

wrap_textfield_delegate! {
    struct Address {}
    impl ViewDelegate {}
    impl TextfieldDelegate {
        fn on_key_event(&self, _field: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            let Some(event)=event else { return 0 };
            if !matches!(event.type_,KeyEventType::RAWKEYDOWN | KeyEventType::KEYDOWN) {return 0;}
            match event.windows_key_code {
                13 => Action::Submit.later(),
                27 => Action::Cancel.later(),
                _ => return 0,
            }
            1
        }
    }
}

wrap_menu_model_delegate! {
    struct Menu { actions: Vec<Action> }
    impl MenuModelDelegate {
        fn execute_command(&self,_model: Option<&mut MenuModel>, command: i32, _flags: EventFlags) {
            if let Some(action) = self.actions.get((command-COMMAND_BASE) as usize) {
                action.later();
            }
        }
    }
}
