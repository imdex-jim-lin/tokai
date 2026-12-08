import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

async function call(cmd: string, args?: Record<string, unknown>): Promise<void> {
  try {
    await invoke(cmd, args);
  } catch {
    // browser / non-tauri preview
  }
}

/** Compact panel: size + bottom-right of primary monitor + show. */
export async function showPanel(): Promise<void> {
  await call("show_panel");
}

/** Compact panel geometry only (caller may already be visible). */
export async function enterPanelMode(): Promise<void> {
  await call("enter_panel_mode");
  await call("show_panel");
}

/** Analytics window: larger size, centered on the main monitor. */
export async function enterAnalyticsMode(): Promise<void> {
  await call("enter_analytics_mode");
}

/** Quit Tokai (the panel's X). */
export async function quitApp(): Promise<void> {
  await call("quit_app");
}

export async function hideMainWindow(): Promise<void> {
  await call("hide_panel");
}

/** Grow/shrink the panel window to match content, then re-snap bottom-right. */
export async function fitPanelHeight(contentHeight: number): Promise<void> {
  const height = Math.ceil(contentHeight);
  if (!(height > 0)) return;
  await call("fit_panel_height", { height });
}

/** Pin keeps the panel always-on-top; unpin auto-hides when focus moves elsewhere. */
export async function setPanelPinned(pinned: boolean): Promise<void> {
  await call("set_panel_pinned", { pinned });
}

/** Linux: cut the window to the panel's rounded rectangle (CSS pixels). */
export async function setPanelShape(rect: {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}): Promise<void> {
  await call("set_panel_shape", rect);
}

/** Start a native window drag from the panel surface. */
export async function startWindowDrag(): Promise<void> {
  try {
    await call("cancel_panel_snap");
    await getCurrentWindow().startDragging();
  } catch {
    // browser / non-tauri preview
  }
}
