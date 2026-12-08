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

/** The panel's X: hides to the tray when there is one, otherwise quits. */
export async function closePanel(): Promise<void> {
  await call("close_panel");
}

/** Whether dismissing the panel hides it to a tray icon (false in the browser preview). */
export async function getTrayMode(): Promise<boolean> {
  try {
    return await invoke<boolean>("tray_mode");
  } catch {
    return false;
  }
}

/** The tray tooltip and its warning dot. */
export async function setTrayStatus(tooltip: string, warn: boolean): Promise<void> {
  await call("set_tray_status", { tooltip, warn });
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

/**
 * Mouse-down handler for a bar that moves the window (the panel header, the
 * Analytics top bar). The drag starts only once the pointer moves: a plain
 * click must not start a window-manager move, which can take focus away and
 * fold an unpinned panel. Controls inside the bar keep their clicks.
 */
export function dragFromBar(e: MouseEvent): void {
  const target = e.target as HTMLElement;
  if (target.closest("button, a, input, textarea, select, [data-no-drag]")) return;
  if (e.button !== 0) return;
  const startX = e.screenX;
  const startY = e.screenY;
  const stop = () => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", stop);
  };
  const onMove = (move: MouseEvent) => {
    if ((move.buttons & 1) === 0) return stop();
    if (Math.hypot(move.screenX - startX, move.screenY - startY) < 4) return;
    stop();
    void startWindowDrag();
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", stop);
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
