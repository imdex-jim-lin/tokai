use tauri::{AppHandle, Emitter};

use crate::providers::{self, UsageSnapshot};
use crate::window;

#[tauri::command]
pub fn toggle_panel(app: AppHandle) -> Result<(), String> {
    window::toggle_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn show_panel(app: AppHandle) -> Result<(), String> {
    window::show_panel(&app).map_err(|e| e.to_string())
}

/// The panel's X: hide to the tray when there is one, otherwise quit (a
/// hidden window with no tray would have no way back).
#[tauri::command]
pub fn close_panel(app: AppHandle) -> Result<(), String> {
    if crate::tray::tray_mode() {
        window::hide_panel(&app).map_err(|e| e.to_string())
    } else {
        app.exit(0);
        Ok(())
    }
}

/// Whether dismissing the panel hides it to a tray icon.
#[tauri::command]
pub fn tray_mode() -> bool {
    crate::tray::tray_mode()
}

/// The tray tooltip ("Tokai: Claude 42%, Codex 80%") and its warning dot.
#[tauri::command]
pub fn set_tray_status(app: AppHandle, tooltip: String, warn: bool) {
    crate::tray::set_status(&app, &tooltip, warn);
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) -> Result<(), String> {
    window::hide_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn enter_panel_mode(app: AppHandle) -> Result<(), String> {
    window::enter_panel_mode(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn enter_analytics_mode(app: AppHandle) -> Result<(), String> {
    window::enter_analytics_mode(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_panel_snap() {
    window::cancel_panel_snap();
}

#[tauri::command]
pub fn reposition_panel(app: AppHandle) -> Result<(), String> {
    window::reposition_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fit_panel_height(app: AppHandle, height: f64) -> Result<(), String> {
    window::fit_panel_height(&app, height).map_err(|e| e.to_string())
}

/// Cut the panel window to the panel's rounded rectangle (Linux; see `window::set_panel_shape`).
#[tauri::command]
pub fn set_panel_shape(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) -> Result<(), String> {
    window::set_panel_shape(&app, x, y, width, height, radius).map_err(|e| e.to_string())
}

/// Translucency on Linux: blend the whole window (see `window::set_window_opacity`).
#[tauri::command]
pub fn set_window_opacity(app: AppHandle, opacity: f64) -> Result<(), String> {
    window::set_window_opacity(&app, opacity).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_panel_pinned(app: AppHandle, pinned: bool) -> Result<(), String> {
    window::set_panel_pinned(&app, pinned).map_err(|e| e.to_string())
}

/// Measured token history for the last `days` days, from the tools' own logs.
/// The first call scans the logs once (seconds); later calls read only what
/// was appended since.
#[tauri::command]
pub async fn get_usage_history(days: u32) -> Result<providers::history::UsageHistory, String> {
    tauri::async_runtime::spawn_blocking(move || providers::history::collect(days))
        .await
        .map_err(|e| format!("history read failed: {e}"))
}

/// Collection makes several network calls (seconds). Run it off the main
/// thread so the panel keeps painting and handling window events meanwhile.
/// While it runs, each provider that answers is sent as a `usage-partial`
/// event, so a first launch can fill in tool by tool.
#[tauri::command]
pub async fn get_usage_snapshot(app: AppHandle) -> Result<UsageSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        providers::collect_usage_snapshot_with(|partial| {
            let _ = app.emit("usage-partial", partial);
        })
    })
    .await
    .map_err(|e| format!("usage collection failed: {e}"))
}
