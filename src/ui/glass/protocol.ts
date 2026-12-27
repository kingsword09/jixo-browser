import { host } from "nsh";

export interface Tab {
  id: number;
  title: string;
  address: string;
  bookmarked: boolean;
  private: boolean;
}

interface Settings {
  surface_key: string;
  label: string;
  tab_count: number;
  active_address: string;
  private: boolean;
  installed_apps: number;
}

export interface Snapshot {
  surface_key: string;
  active_tab: number | null;
  show_chrome: boolean;
  editing: boolean;
  focus_generation: number;
  address_text: string;
  can_go_back: boolean;
  can_go_forward: boolean;
  bookmarked: boolean;
  can_bookmark: boolean;
  total_tabs: number;
  tab_width: number;
  visible_tabs: Tab[];
  all_tabs: Tab[];
  settings_open: boolean;
  settings: Settings | null;
}

interface Launch {
  snapshot: Snapshot;
  windows_desktop: boolean;
  title: string;
  preferred_size: [number, number];
  icon?: string;
}

export type Command =
  | { action: "new_tab" | "new_private_tab" | "new_normal_tab" | "back" | "forward" | "reload"
      | "edit_address" | "cancel_address" | "home" | "desk" | "modules" | "manager" | "toggle_bookmark"
      | "close_settings" | "open_overview_menu" | "open_overflow_menu" }
  | { action: "select_tab" | "close_tab"; id: number }
  | { action: "address_draft" | "submit_address"; text: string }
  | { action: "address_focus_changed"; focused: boolean }
  | { action: "open_library"; page: "bookmarks" | "history" | "engines" | "downloads" }
  | { action: "open_settings" | "close_surface" | "surface_closed"; surface_key: string }
  | { action: "surface_state"; surface_key: string; focused: boolean; visible: boolean; minimized: boolean; fullscreen: boolean };

export type WindowAction =
  | { action: "close_approved" | "close_requested" | "show" | "focus" | "hide" | "minimize" | "restore" | "fullscreen" | "windowed" }
  | { action: "title"; title: string };

export interface MenuRequest {
  kind: { kind: "overview" | "overflow" };
  x: number | null;
  y: number | null;
}

export const launch = host.params as unknown as Launch;
export const surface_key = launch.snapshot.surface_key;

export function post(command: Command) {
  host.post("dweb.chrome.v1.action", command);
}

export function observeLayout() {
  const empty = { x: 0, y: 0, width: 0, height: 0 };
  const report = { viewport: empty, bar: empty };
  return (part: keyof typeof report) => ({ bounds }: {
    bounds: { origin: { x: number; y: number }; size: { width: number; height: number } };
  }) => {
    const previous = report[part];
    const x = Math.round(bounds.origin.x);
    const y = Math.round(bounds.origin.y);
    const width = Math.round(bounds.size.width);
    const height = Math.round(bounds.size.height);
    if (previous.x === x && previous.y === y && previous.width === width && previous.height === height) return;
    report[part] = { x, y, width, height };
    host.post("dweb.chrome.v1.layout", report);
  };
}
