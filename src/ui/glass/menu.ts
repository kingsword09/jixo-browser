import { Menu, type MenuItem } from "nsh/desktop";
import { post, surface_key, type Command, type MenuRequest, type Snapshot } from "./protocol";

function item(label: string, command: Command, disabled = false): MenuItem {
  return { label, disabled, onSelect: () => post(command) };
}

function overflow(state: Snapshot): MenuItem[] {
  const separator: MenuItem = { type: "separator" };
  return [
    item("搜索或输入网址", { action: "edit_address" }),
    item("后退", { action: "back" }, !state.can_go_back),
    item("前进", { action: "forward" }, !state.can_go_forward),
    item("重新加载", { action: "reload" }),
    ...(state.can_bookmark ? [item(state.bookmarked ? "移除书签" : "添加书签", { action: "toggle_bookmark" })] : []),
    separator,
    item("主页", { action: "home" }),
    item("桌面", { action: "desk" }),
    item("DWeb 模块", { action: "modules" }),
    item("安装管理", { action: "manager" }),
    separator,
    item("书签", { action: "open_library", page: "bookmarks" }),
    item("历史记录", { action: "open_library", page: "history" }),
    item("搜索引擎", { action: "open_library", page: "engines" }),
    item("下载", { action: "open_library", page: "downloads" }),
    separator,
    item("新建标签页", { action: "new_tab" }),
    item("新建无痕会话", { action: "new_private_tab" }),
    item("新建普通标签页", { action: "new_normal_tab" }),
    separator,
    item("应用设置", { action: "open_settings", surface_key }),
  ];
}

export function showMenu(request: MenuRequest, state: Snapshot) {
  const items = request.kind.kind === "overview"
    ? state.all_tabs.map(tab => ({
        label: tab.title, checked: state.active_tab === tab.id,
        onSelect: () => post({ action: "select_tab", id: tab.id }),
      }))
    : overflow(state);
  const { x, y } = request;
  if (items.length) void Menu.popup(items, x !== null && y !== null ? { x, y } : undefined);
}
