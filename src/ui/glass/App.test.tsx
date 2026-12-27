import { expect, open, test } from "nsh/test";

const tab = { id: 7, title: "Jixo", bookmarked: false, private: false, address: "https://example.org/" };
const snapshot = {
  surface_key: "web.browser.dweb", show_chrome: true, active_tab: tab.id, visible_tabs: [tab], all_tabs: [tab],
  total_tabs: 1, tab_width: 220, editing: false, focus_generation: 0, address_text: tab.address,
  settings_open: false, settings: null, can_go_back: true, can_go_forward: false, can_bookmark: true, bookmarked: false,
};
const handlers = { "dweb.chrome.v1.action": null, "dweb.chrome.v1.layout": null };
const embedded = { width: 800, height: 600, host: { params: { snapshot }, handlers } };

test("Solid Glass sends browser actions and updates the native viewport", async () => {
  const app = await open("./App.tsx", embedded);
  expect(app.nativeProps("id:viewport")).toEqual({
    name: "dweb.cef_view", props: { surfaceKey: snapshot.surface_key, activeTab: 7 },
  });
  await app.press("id:new-tab");
  expect(app.host.posts().at(-1)).toEqual({ name: "dweb.chrome.v1.action", data: { action: "new_tab" } });
  expect(app.host.posts().filter(post => post.name === "dweb.chrome.v1.layout").at(-1)?.data).toEqual({
    viewport: { x: 0, y: 0, width: 800, height: 540 }, bar: { x: 0, y: 540, width: 800, height: 60 },
  });
  await app.host.send("dweb.chrome.v1.state", { ...snapshot, surface_key: "other", active_tab: 99 });
  expect(app.nativeProps("id:viewport")!.props).toEqual({ surfaceKey: snapshot.surface_key, activeTab: 7 });
  await app.host.send("dweb.chrome.v1.state", { ...snapshot, active_tab: 8 });
  expect(app.nativeProps("id:viewport")!.props).toEqual({ surfaceKey: snapshot.surface_key, activeTab: 8 });
});

test("the strip renders only the Rust window of tabs and the overview lists all", async () => {
  const app = await open("./App.tsx", { ...embedded, platform: "macos" });
  const second = { ...tab, id: 8, title: "Other" };
  await app.host.send("dweb.chrome.v1.state", {
    ...snapshot, all_tabs: [tab, second], visible_tabs: [second], active_tab: 8, total_tabs: 2,
  });
  expect(app.shows("id:tab-7")).toBe(false);
  await app.press("id:tab-8");
  await app.press("label:关闭 Other");
  await app.press("label:全部标签页");
  await app.host.send("dweb.chrome.v1.menu", { kind: { kind: "overview" }, x: 400, y: 540 });
  expect(app.menu()?.map(item => item.label)).toEqual(["Jixo", "Other"]);
  await app.chooseMenuItem("Jixo");
  await app.press("label:更多操作");
  await app.host.send("dweb.chrome.v1.menu", { kind: { kind: "overflow" }, x: null, y: null });
  expect(app.menu()?.map(item => item.label)).toEqual([
    "搜索或输入网址", "后退", "前进", "重新加载", "添加书签", "主页", "桌面", "DWeb 模块",
    "安装管理", "书签", "历史记录", "搜索引擎", "下载", "新建标签页", "新建无痕会话",
    "新建普通标签页", "应用设置",
  ]);
  await app.chooseMenuItem("添加书签");
  expect(app.host.posts().filter(post => post.name === "dweb.chrome.v1.action").map(post => post.data)).toEqual([
    { action: "select_tab", id: 8 }, { action: "close_tab", id: 8 }, { action: "open_overview_menu" },
    { action: "select_tab", id: 7 }, { action: "open_overflow_menu" }, { action: "toggle_bookmark" },
  ]);
});

test("the address field edits, submits and cancels through the host", async () => {
  const app = await open("./App.tsx", embedded);
  await app.host.send("dweb.chrome.v1.state", { ...snapshot, editing: true, address_text: "", focus_generation: 1 });
  await app.type("label:打开网址或搜索", "abc");
  await app.submit("id:address");
  await app.press("label:取消");
  const actions = app.host.posts().map(post => post.data);
  expect(actions).toContainEqual({ action: "address_draft", text: "abc" });
  expect(actions).toContainEqual({ action: "submit_address", text: "abc" });
  expect(actions).toContainEqual({ action: "cancel_address" });
});

test("Windows owns a caption above CEF and waits for Rust to approve close", async () => {
  const surface_key = "alpha.demo.dweb";
  const params = {
    windows_desktop: true, preferred_size: [800, 600], title: "Alpha",
    snapshot: { ...snapshot, surface_key, show_chrome: false },
  };
  const app = await open("./App.tsx", { platform: "windows", width: 800, height: 600, host: { params, handlers } });
  expect(app.windowIds()).toEqual([surface_key]);
  expect(app.shows("id:strip")).toBe(false);
  expect(app.host.posts().filter(post => post.name === "dweb.chrome.v1.layout").some(post =>
    (post.data as { viewport: { x: number; y: number; width: number; height: number } }).viewport
      .x === 0 && (post.data as { viewport: { x: number; y: number; width: number; height: number } }).viewport
      .y === 40 && (post.data as { viewport: { x: number; y: number; width: number; height: number } }).viewport
      .width === 800 && (post.data as { viewport: { x: number; y: number; width: number; height: number } }).viewport
      .height === 560,
  )).toBe(true);
  await app.press(`id:titlebar-settings-${surface_key}`);
  await app.window(surface_key).pressClose();
  expect(app.windowIds()).toEqual([surface_key]);
  const actions = app.host.posts().map(post => post.data);
  expect(actions).toContainEqual({ action: "open_settings", surface_key });
  expect(actions).toContainEqual({ action: "close_surface", surface_key });
  await app.host.send("dweb.window.v1.action", { action: "close_approved" });
  expect(app.windowIds()).toEqual([]);
  expect(app.quit()).toBe(false);
  expect(app.host.posts().filter(post => post.name === "dweb.chrome.v1.action").map(post => post.data))
    .toContainEqual({ action: "surface_closed", surface_key });
});

test("settings leaves room for CEF and the strip until the host closes it", async () => {
  const app = await open("./App.tsx", embedded);
  const viewport = () => app.host.posts().filter(post => post.name === "dweb.chrome.v1.layout").at(-1)?.data as {
    viewport: { height: number }; bar: { y: number };
  };
  const closed = viewport();
  await app.host.send("dweb.chrome.v1.state", { ...snapshot, settings_open: true });
  expect(app.shows("id:settings")).toBe(true);
  expect(viewport().viewport.height).toBeLessThan(closed.viewport.height);
  expect(viewport().bar.y).toBe(closed.bar.y);
  expect(app.nativeProps("id:viewport")!.props).toMatchObject({ activeTab: tab.id });
  await app.press("label:打开安装管理");
  await app.press("label:打开桌面");
  await app.press("label:关闭设置");
  expect(app.host.posts().filter(post => post.name === "dweb.chrome.v1.action").map(post => post.data)).toEqual([
    { action: "close_settings" }, { action: "manager" }, { action: "close_settings" }, { action: "desk" }, { action: "close_settings" },
  ]);
  expect(app.shows("id:settings")).toBe(true);
  await app.host.send("dweb.chrome.v1.state", snapshot);
  expect(app.shows("id:settings")).toBe(false);
  expect(viewport()).toEqual(closed);
});
