import { host, mount, nativeComponent, signal, Text, token, View } from "nsh";
import { Caption, Desktop } from "./Desktop";
import { barSurface, Button } from "./src/sg";
import { Strip } from "./Strip";
import { showMenu } from "./menu";
import { launch, observeLayout, post, surface_key, type MenuRequest, type Snapshot } from "./protocol";

const CefView = nativeComponent<{ surfaceKey: string; activeTab: number | null }>("dweb.cef_view", {
  props: ["surfaceKey", "activeTab"],
});

function Settings(props: { state: Snapshot }) {
  const info = () => props.state.settings;
  const close = () => post({ action: "close_settings" });
  return (
    <View testID="settings" style={{ ...barSurface("top"), flexShrink: 0, flexDirection: "row", alignItems: "center", gap: 8, padding: 10 }}>
      <View style={{ flex: 1, gap: 2 }}>
        <Text style={{ numberOfLines: 1, color: token("foreground"), fontSize: 13, fontWeight: "600" }}>
          {info() ? `${info()!.label} · ${info()!.tab_count} 个标签页` : "应用设置"}
        </Text>
        <Text style={{ numberOfLines: 1, color: token("muted-foreground"), fontSize: 11 }}>
          {info() ? `${info()!.private ? "无痕会话" : "标准配置"} · 已安装 ${info()!.installed_apps} 个应用 · ${info()!.active_address}` : ""}
        </Text>
      </View>
      <Button label="安装管理" accessibilityLabel="打开安装管理" variant="secondary" onPress={() => { close(); post({ action: "manager" }); }} />
      <Button label="桌面" accessibilityLabel="打开桌面" variant="secondary" onPress={() => { close(); post({ action: "desk" }); }} />
      <Button label="关闭" accessibilityLabel="关闭设置" variant="ghost" onPress={close} />
    </View>
  );
}

function Chrome() {
  const state = signal(launch.snapshot);
  const layout = observeLayout();
  host.on<Snapshot>("dweb.chrome.v1.state", next => {
    if (next.surface_key === surface_key) state.set(next);
  });
  host.on<MenuRequest>("dweb.chrome.v1.menu", request => showMenu(request, state()));
  return (
    <View style={{ width: "100%", height: "100%", backgroundColor: token("background") }}>
      <If when={launch.windows_desktop}>
        <Caption label={state().settings?.label ?? surface_key} />
      </If>
      <View style={{ flex: 1, width: "100%" }} onLayout={layout("viewport")}>
        <CefView testID="viewport" style={{ width: "100%", height: "100%" }} surfaceKey={surface_key} activeTab={state().active_tab} />
      </View>
      <If when={state().settings_open}>
        <Settings state={state()} />
      </If>
      <If when={state().show_chrome}>
        <View testID="strip" onLayout={layout("bar")}
          style={{ ...barSurface("top"), height: 60, flexShrink: 0, flexDirection: "row", paddingHorizontal: 10, alignItems: "center" }}>
          <Strip state={state()} />
        </View>
      </If>
    </View>
  );
}

mount(() => launch.windows_desktop ? <Desktop content={Chrome} /> : <Chrome />);
