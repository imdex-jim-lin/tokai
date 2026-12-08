#![allow(
    clippy::needless_pass_by_value,
    reason = "Tauri commands receive owned arguments (AppHandle, String) from the IPC layer"
)]

use tauri::{AppHandle, Emitter};

use crate::alerts::{self, AlertSettings};
use crate::providers::{self, UsageSnapshot};
use crate::window;

#[tauri::command]
pub(crate) fn toggle_panel(app: AppHandle) -> Result<(), String> {
    window::toggle_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn show_panel(app: AppHandle) -> Result<(), String> {
    window::show_panel(&app).map_err(|e| e.to_string())
}

/// The panel's X: hide to the tray when there is one, otherwise quit (a
/// hidden window with no tray would have no way back).
#[tauri::command]
pub(crate) fn close_panel(app: AppHandle) -> Result<(), String> {
    if crate::tray::tray_mode() {
        window::hide_panel(&app).map_err(|e| e.to_string())
    } else {
        app.exit(0);
        Ok(())
    }
}

/// Whether dismissing the panel hides it to a tray icon.
#[tauri::command]
pub(crate) fn tray_mode() -> bool {
    crate::tray::tray_mode()
}

/// The tray tooltip ("Tokai: Claude 42%, Codex 80%") and its warning dot.
#[tauri::command]
pub(crate) fn set_tray_status(app: AppHandle, tooltip: String, warn: bool) {
    crate::tray::set_status(&app, &tooltip, warn);
}

#[tauri::command]
pub(crate) fn hide_panel(app: AppHandle) -> Result<(), String> {
    window::hide_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn enter_panel_mode(app: AppHandle) -> Result<(), String> {
    window::enter_panel_mode(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn enter_analytics_mode(app: AppHandle) -> Result<(), String> {
    window::enter_analytics_mode(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn cancel_panel_snap() {
    window::cancel_panel_snap();
}

#[tauri::command]
pub(crate) fn reposition_panel(app: AppHandle) -> Result<(), String> {
    window::reposition_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn fit_panel_height(app: AppHandle, height: f64) -> Result<(), String> {
    window::fit_panel_height(&app, height).map_err(|e| e.to_string())
}

/// Cut the panel window to the panel's rounded rectangle (Linux; see `window::set_panel_shape`).
#[tauri::command]
pub(crate) fn set_panel_shape(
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
pub(crate) fn set_window_opacity(app: AppHandle, opacity: f64) -> Result<(), String> {
    window::set_window_opacity(&app, opacity).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn set_panel_pinned(app: AppHandle, pinned: bool) -> Result<(), String> {
    window::set_panel_pinned(&app, pinned).map_err(|e| e.to_string())
}

/// Measured token history for the last `days` days, from the tools' own logs.
/// The first call scans the logs once (seconds); later calls read only what
/// was appended since.
#[tauri::command]
pub(crate) async fn get_usage_history(
    days: u32,
) -> Result<providers::history::UsageHistory, String> {
    tauri::async_runtime::spawn_blocking(move || providers::history::collect(days))
        .await
        .map_err(|e| format!("history read failed: {e}"))
}

/// Sessions with activity in the last half hour, read from the tail of each
/// transcript (bounded reads; see `history::sessions`).
#[tauri::command]
pub(crate) async fn get_active_sessions(
) -> Result<providers::history::sessions::ActiveSessions, String> {
    tauri::async_runtime::spawn_blocking(providers::history::sessions::collect)
        .await
        .map_err(|e| format!("session read failed: {e}"))
}

/// Claude Code and Codex settings judged against their targets (reads only).
#[tauri::command]
pub(crate) async fn get_checkup() -> Result<crate::checkup::Checkup, String> {
    tauri::async_runtime::spawn_blocking(crate::checkup::collect)
        .await
        .map_err(|e| format!("checkup failed: {e}"))
}

/// Auto Fix: backs up, then writes the repairs the user ticked.
#[tauri::command]
pub(crate) async fn apply_repairs(ids: Vec<String>) -> Result<crate::checkup::Applied, String> {
    tauri::async_runtime::spawn_blocking(move || crate::checkup::fix(&ids))
        .await
        .map_err(|e| format!("auto fix failed: {e}"))?
}

/// Collection makes several network calls (seconds). Run it off the main
/// thread so the panel keeps painting and handling window events meanwhile.
/// While it runs, each provider that answers is sent as a `usage-partial`
/// event, so a first launch can fill in tool by tool.
#[tauri::command]
pub(crate) async fn get_usage_snapshot(app: AppHandle) -> Result<UsageSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let snapshot = providers::collect_usage_snapshot_with(|partial| {
            let _ = app.emit("usage-partial", partial);
        });
        alerts::process(&app, &snapshot);
        snapshot
    })
    .await
    .map_err(|e| format!("usage collection failed: {e}"))
}

#[tauri::command]
pub(crate) fn get_alert_settings() -> AlertSettings {
    alerts::load_settings()
}

#[tauri::command]
pub(crate) fn set_alert_settings(settings: AlertSettings) -> Result<AlertSettings, String> {
    alerts::save_settings(settings)
}

/// Sends one message now over ntfy or Telegram, with the saved settings, so
/// the user can check the channel. The error never carries the token.
#[tauri::command]
pub(crate) async fn send_test_push(channel: String) -> Result<(), String> {
    let channel = crate::push::Channel::parse(&channel).ok_or("unknown channel")?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::push::send_test(&alerts::load_settings(), channel)
    })
    .await
    .map_err(|e| format!("test send failed: {e}"))?
}

/// Sends one notification now, so the user can see how alerts will look.
#[tauri::command]
pub(crate) fn send_test_notification(app: AppHandle) -> Result<(), String> {
    alerts::notify(
        &app,
        "Tokai test notification",
        "Alerts will look like this.",
    )
}
