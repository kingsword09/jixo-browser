use super::{Action, HOME, Shell};
use cef::*;
use fde2e_browser::library::{Page, recordable};

const SURFACE: u32 = 0xfff2f4fa;
const SELECTED: u32 = 0xffd9e7ff;
const INK: u32 = 0xff1d2a40;
const ACCENT: u32 = 0xff134ea2;
const COMMAND_BASE: i32 = 26_500;

pub(super) struct Controls {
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
        let available = (surface.window.size().width - 162).max(180);
        let capacity = (available / 184).max(1) as usize;
        let width = (available / capacity as i32).clamp(180, 220);
        let tabs = shell.tabs.borrow();
        let Some(active) = surface.selected.get() else {
            return;
        };
        let own: Vec<_> = tabs
            .entries()
            .iter()
            .filter(|(_, t)| t.surface.key == surface.key)
            .collect();
        let len = own.len();
        let index = own.iter().position(|(id, _)| *id == active).unwrap_or(0);
        let start = index.saturating_sub(capacity - 1);
        let visible = own
            .into_iter()
            .skip(start)
            .take(capacity)
            .map(|(id, t)| {
                (
                    *id,
                    t.label().chars().take(80).collect::<String>(),
                    t.address.clone(),
                    t.session.library.bookmarked(&t.address).unwrap_or(false),
                )
            })
            .collect::<Vec<_>>();
        drop(tabs);
        self.strip.set_background_color(SURFACE);
        self.editor.set_background_color(SURFACE);
        self.tabs.set_background_color(SURFACE);
        self.count
            .set_text(Some(&CefString::from(len.to_string().as_str())));
        self.tabs.remove_all_child_views();
        for (id, title, address, saved) in visible {
            let selected = id == active;
            let color = if selected { SELECTED } else { SURFACE };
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
            let label_width = width - if close { 36 } else { 4 };
            button(
                &self.tabs,
                Action::Select(id),
                &label,
                tooltip,
                label_width,
                color,
            );
            if close {
                button(
                    &self.tabs,
                    Action::Close(id),
                    "×",
                    "关闭标签页  ⌘W",
                    32,
                    color,
                );
            }
        }
        self.tabs.layout();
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
                let label = if tab
                    .session
                    .library
                    .bookmarked(&tab.address)
                    .unwrap_or(false)
                {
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
