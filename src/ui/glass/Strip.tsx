import { effect, signal, Text, token, View, type InputRef } from "nsh";
import { Button, control, hovered, Icon, IconButton, Input, selected } from "./src/sg";
import { post, type Snapshot } from "./protocol";

interface Props {
  state: Snapshot;
}

function Editor(props: Props) {
  const draft = signal(props.state.address_text);
  let editor: InputRef | undefined;
  let generation = props.state.focus_generation;
  let lastAddress = props.state.address_text;
  effect(() => {
    const { address_text, focus_generation } = props.state;
    if (address_text !== lastAddress || focus_generation !== generation) {
      lastAddress = address_text;
      draft.set(address_text);
    }
    if (focus_generation !== generation) {
      generation = focus_generation;
      editor?.focus();
      editor?.setSelection(0, address_text.length);
    }
  });
  return (
    <View style={{ flex: 1, flexDirection: "row", gap: 6, alignItems: "center" }}>
      <IconButton icon="chevron-left" accessibilityLabel="后退" disabled={!props.state.can_go_back}
        onPress={() => post({ action: "back" })} />
      <IconButton icon="chevron-right" accessibilityLabel="前进" disabled={!props.state.can_go_forward}
        onPress={() => post({ action: "forward" })} />
      <IconButton icon="refresh-cw" accessibilityLabel="重新加载" onPress={() => post({ action: "reload" })} />
      <Input testID="address" accessibilityLabel="打开网址或搜索" placeholder="搜索或输入网址"
        ref={node => { editor = node; }} style={{ flex: 1, minWidth: 0 }} autoFocus selectTextOnFocus
        autoCorrect={false} autoCapitalize="none" returnKeyType="go" value={draft()}
        onChange={text => { draft.set(text); post({ action: "address_draft", text }); }}
        onFocus={() => post({ action: "address_focus_changed", focused: true })}
        onBlur={() => post({ action: "address_focus_changed", focused: false })}
        onKeyDown={event => { if (event.key === "Escape") post({ action: "cancel_address" }); }}
        onSubmit={text => post({ action: "submit_address", text })} />
      <Button label="前往" variant="primary" onPress={() => post({ action: "submit_address", text: draft() })} />
      <IconButton icon="x" accessibilityLabel="取消" onPress={() => post({ action: "cancel_address" })} />
    </View>
  );
}

export function Strip(props: Props) {
  return (
    <If when={props.state.editing} else={
      <View style={{ flex: 1, flexDirection: "row", alignItems: "center", gap: 6 }}>
        <IconButton testID="new-tab" icon="plus" size="lg" accessibilityLabel="新建标签页" tooltip="新建标签页"
          onPress={() => post({ action: "new_tab" })} />
        <View style={{ flex: 1, flexDirection: "row", gap: 4, overflow: "hidden" }}>
          <Each of={props.state.visible_tabs} key={tab => tab.id}>
            {tab => (
              <View style={{ ...control(), ...(tab().id === props.state.active_tab ? selected() : {}),
                width: props.state.tab_width, flexShrink: 0, height: 40, flexDirection: "row", alignItems: "center", paddingRight: 6 }}>
                <View testID={`tab-${tab().id}`} accessible focusable role="tab" accessibilityLabel={tab().title}
                  accessibilityState={{ selected: props.state.active_tab === tab().id }}
                  style={{ flex: 1, height: 40, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 10, cursor: "pointer" }}
                  hoverStyle={hovered()} focusVisibleStyle={{ borderWidth: 2, borderRadius: 10, borderColor: token("brand") }}
                  onPress={() => post({ action: "select_tab", id: tab().id })}>
                  <Icon name={tab().private ? "shield" : tab().bookmarked ? "star" : "globe"} size={15}
                    tint={token(tab().bookmarked ? "brand" : "muted-foreground")} />
                  <Text style={{ numberOfLines: 1, flex: 1, fontSize: 13, color: token("foreground") }}>{tab().title}</Text>
                </View>
                <IconButton icon="x" size="sm" accessibilityLabel={`关闭 ${tab().title}`}
                  onPress={() => post({ action: "close_tab", id: tab().id })} />
              </View>
            )}
          </Each>
        </View>
        <Button label={String(Math.max(1, props.state.total_tabs))} accessibilityLabel="全部标签页" tooltip="全部标签页"
          variant="secondary" style={{ width: 44, paddingHorizontal: 0 }} onPress={() => post({ action: "open_overview_menu" })} />
        <IconButton icon="ellipsis" size="lg" accessibilityLabel="更多操作" tooltip="更多操作"
          onPress={() => post({ action: "open_overflow_menu" })} />
      </View>
    }>
      <Editor state={props.state} />
    </If>
  );
}
