mod alerts;
mod commands;
mod providers;
mod window;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Run the panel through XWayland on Linux unless the user chose a backend.
///
/// GNOME (and other Wayland compositors) do not let a native Wayland client
/// place its own window or keep it above others, so the panel opened mid-screen
/// and Pin could not stay on top. Under X11 both work, and the window can be
/// shaped to its rounded corners. `x11,wayland` falls back to Wayland where
/// there is no XWayland. The WebKit switches avoid blank or flickering frames
/// on some GPU drivers; all three match `npm run tauri:dev`.
#[cfg(target_os = "linux")]
fn linux_display_defaults() {
    for (key, value) in [
        ("GDK_BACKEND", "x11,wayland"),
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
        ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
    ] {
        if std::env::var_os(key).is_none() {
            // Safe: runs first thing in run(), before GTK or any thread starts.
            std::env::set_var(key, value);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    linux_display_defaults();

    tauri::Builder::default()
        // Must be first so a second launch can hand off before other setup runs.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let wants_toggle = argv.iter().any(|a| a == "--toggle" || a == "toggle");
            if wants_toggle {
                let _ = window::toggle_panel(app);
            } else {
                let _ = window::show_panel(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let target =
                        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyU);
                    if shortcut == &target && event.state == ShortcutState::Pressed {
                        let _ = window::toggle_panel(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::toggle_panel,
            commands::show_panel,
            commands::hide_panel,
            commands::quit_app,
            commands::enter_panel_mode,
            commands::enter_analytics_mode,
            commands::cancel_panel_snap,
            commands::reposition_panel,
            commands::fit_panel_height,
            commands::set_panel_pinned,
            commands::set_panel_shape,
            commands::get_usage_snapshot,
            commands::get_usage_history,
            commands::get_active_sessions,
            commands::set_window_opacity,
            commands::get_alert_settings,
            commands::set_alert_settings,
            commands::send_test_notification
        ])
        .setup(|app| {
            let show_i = MenuItem::with_id(app, "show", "Show / Hide", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            match TrayIconBuilder::new()
                .icon(
                    app.default_window_icon()
                        .expect("missing default window icon")
                        .clone(),
                )
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("Tokai")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        let _ = window::toggle_panel(app);
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let _ = window::toggle_panel(tray.app_handle());
                    }
                })
                .build(app)
            {
                Ok(_tray) => {}
                Err(err) => {
                    eprintln!("[tokai] tray unavailable (common on GNOME Wayland without AppIndicator): {err}");
                }
            }

            // On GNOME Wayland, X11 global-hotkey grabs only work while the XWayland
            // window is focused. After hide/minimize, Ctrl+Shift+U never arrives.
            // Prefer a GNOME custom shortcut -> scripts/tokai-toggle.sh instead.
            let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
                || std::env::var_os("XDG_SESSION_TYPE").is_some_and(|v| v == "wayland");
            if wayland {
                eprintln!(
                    "[tokai] Wayland session: skipping in-app Ctrl+Shift+U grab (unreliable after hide)"
                );
                eprintln!(
                    "[tokai] use GNOME custom shortcut bound to scripts/tokai-toggle.sh"
                );
            } else {
                let shortcut =
                    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyU);
                if let Err(err) = app.global_shortcut().register(shortcut) {
                    eprintln!("[tokai] global shortcut Ctrl+Shift+U failed: {err}");
                    eprintln!(
                        "[tokai] bind a desktop shortcut to: scripts/tokai-toggle.sh"
                    );
                }
            }

            // Always show on startup. Do not hide: tray/hotkey are unreliable on GNOME Wayland.
            let _ = window::show_panel(app.handle());

            // Initial bottom-right placement after the first configure/map.
            // Only for compact panel sizes; never re-snap once the user can drag.
            if let Some(window) = app.get_webview_window("main") {
                let window_for_event = window.clone();
                let app_for_focus = app.handle().clone();
                let placed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let placed_flag = placed.clone();
                window.on_window_event(move |event| {
                    use tauri::WindowEvent;
                    match event {
                        WindowEvent::Focused(false) => {
                            window::on_focus_changed(&app_for_focus, false);
                        }
                        WindowEvent::Focused(true) => {
                            window::on_focus_changed(&app_for_focus, true);
                        }
                        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
                            if !placed_flag.load(std::sync::atomic::Ordering::SeqCst) =>
                        {
                            // Skip analytics-sized frames so Open Analytics can stay centered.
                            if let Ok(size) = window_for_event.outer_size() {
                                if size.width > 900 {
                                    return;
                                }
                            }
                            if window::position_bottom_right(&window_for_event).is_ok() {
                                placed_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                            }
                        }
                        _ => {}
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tokai");
}
