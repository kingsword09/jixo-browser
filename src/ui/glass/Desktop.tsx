import { effect, host, Image, Text, token, View, type JSX } from "nsh";
import { TitleBar } from "nsh/base";
import { Application, currentWindow, Window } from "nsh/desktop";
import { barSurface, hovered, pressed } from "./src/sg";
import { launch, post, surface_key, type WindowAction } from "./protocol";

const requestClose = () => post({ action: "close_surface", surface_key });

export function Desktop(props: { content: () => JSX.Element }) {
  Application.setQuitMode("explicit");
  const [width, height] = launch.preferred_size;
  return (
    <Window id={surface_key} title={launch.title} defaultSize={{ width, height }}
      titleBar={{ style: "hidden", controls: "system", height: 40 }} activate={false}
      closeOnPress={false} onClosePress={requestClose}
      onOpenChange={({ open }) => {
        if (open) Window.get(surface_key)?.focus();
        else post({ action: "surface_closed", surface_key });
      }}>
      {props.content}
    </Window>
  );
}

export function Caption(props: { label: string }) {
  const win = currentWindow();
  effect(() => {
    const state = win.state();
    if (state) post({
      action: "surface_state", surface_key, focused: state.focused, visible: state.visible,
      minimized: state.minimized, fullscreen: state.mode === "fullScreen",
    });
  });
  host.on<WindowAction>("dweb.window.v1.action", message => {
    switch (message.action) {
      case "close_approved": win.close(); break;
      case "close_requested": requestClose(); break;
      case "show": win.show(); break;
      case "focus": win.focus(); break;
      case "hide": win.hide(); break;
      case "minimize": win.minimize(); break;
      case "restore": win.restore(); break;
      case "fullscreen": win.setMode("fullScreen"); break;
      case "windowed": win.setMode("normal"); break;
      case "title": win.set({ title: message.title }); break;
    }
  });
  return (
    <TitleBar style={{ ...barSurface(), height: 40, width: "100%", flexShrink: 0 }}>
      <If when={surface_key !== "desk.browser.dweb"}>
        <View testID={`titlebar-settings-${surface_key}`} accessible focusable role="button"
          accessibilityLabel={`打开 ${props.label} 应用设置`} desktop={{ windowDrag: false }}
          style={{ width: 40, height: 40, alignItems: "center", justifyContent: "center", borderRadius: 8, cursor: "pointer" }}
          hoverStyle={hovered()} activeStyle={pressed} focusVisibleStyle={{ borderColor: token("brand"), borderWidth: 2 }}
          onPress={() => post({ action: "open_settings", surface_key })}>
          <If when={!!launch.icon} else={
            <Text style={{ color: token("brand"), fontSize: 16, fontWeight: "700" }}>
              {Array.from(props.label || surface_key)[0]?.toUpperCase() ?? "?"}
            </Text>
          }>
            <Image src={launch.icon!} accessible={false} style={{ width: 24, height: 24, objectFit: "contain" }} />
          </If>
        </View>
      </If>
    </TitleBar>
  );
}
