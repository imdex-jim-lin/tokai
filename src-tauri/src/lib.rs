/// A diagnostic line on stderr. Unlike `eprintln!`, it ignores a stderr that
/// went away (the terminal that started Tokai was closed) instead of
/// panicking, which aborts a release build. Defined before the modules so
/// every one of them can use it.
macro_rules! log {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod alerts;
mod checkup;
mod commands;
mod mcp;
mod providers;
mod push;
mod tray;
mod window;

use tauri::Manager;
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

/// The Ctrl+Shift+U chord that toggles the panel.
fn toggle_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyU)
}

/// A second launch hands its arguments to the running instance.
///
/// On Linux this runs on the D-Bus thread of the single-instance plugin, and
/// the X11 hotkey handler on its own thread. GTK may only be touched from the
/// main thread (touching it elsewhere hangs or stops repainting the window),
/// so the work is posted there and never waited for.
fn on_second_launch(app: &tauri::AppHandle, argv: &[String]) {
    let wants_toggle = argv.iter().any(|a| a == "--toggle" || a == "toggle");
    if argv.iter().any(|a| a == tray::HIDDEN_ARG) {
        // A login start while Tokai already runs: nothing to show.
    } else if wants_toggle {
        on_main(app, window::toggle_panel);
    } else {
        on_main(app, window::show_panel);
    }
}

/// Run a window action on the main thread without waiting for it.
fn on_main(app: &tauri::AppHandle, action: fn(&tauri::AppHandle) -> tauri::Result<()>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = action(&handle);
    });
}

/// On GNOME Wayland, X11 global-hotkey grabs only work while the XWayland
/// window is focused. After hide/minimize, Ctrl+Shift+U never arrives.
/// Prefer a GNOME custom shortcut -> scripts/tokai-toggle.sh instead.
fn register_toggle_shortcut(app: &tauri::App) {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("XDG_SESSION_TYPE").is_some_and(|v| v == "wayland");
    if wayland {
        log!("[tokai] Wayland session: skipping in-app Ctrl+Shift+U grab (unreliable after hide)");
        log!("[tokai] use GNOME custom shortcut bound to scripts/tokai-toggle.sh");
    } else if let Err(err) = app.global_shortcut().register(toggle_shortcut()) {
        log!("[tokai] global shortcut Ctrl+Shift+U failed: {err}");
        log!("[tokai] bind a desktop shortcut to: scripts/tokai-toggle.sh");
    }
}

/// Initial bottom-right placement after the first configure/map.
/// Only for compact panel sizes; never re-snap once the user can drag.
fn watch_main_window(app: &tauri::App) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let window_for_event = window.clone();
    let app_for_focus = app.handle().clone();
    let placed = std::sync::atomic::AtomicBool::new(false);
    window.on_window_event(move |event| {
        use tauri::WindowEvent;
        match event {
            WindowEvent::Focused(focused) => {
                window::on_focus_changed(&app_for_focus, *focused);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
                if !placed.load(std::sync::atomic::Ordering::SeqCst) =>
            {
                // Skip Analytics so Open Analytics can stay centered.
                if window::in_analytics() {
                    return;
                }
                if window::position_bottom_right(&window_for_event).is_ok() {
                    placed.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            _ => {}
        }
    });
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    tray::setup(app.handle())?;
    register_toggle_shortcut(app);

    // Show on startup, except a login start with a tray to wait in.
    // Without a tray, always show: there would be no way to open it.
    let login_start = std::env::args().any(|a| a == tray::HIDDEN_ARG);
    if login_start && tray::tray_mode() {
        window::start_in_tray(app.handle());
    } else {
        let _ = window::show_panel(app.handle());
    }

    watch_main_window(app);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `tokai --mcp`: serve the MCP tool on stdio instead of opening the panel.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        return mcp::serve();
    }
    #[cfg(target_os = "linux")]
    linux_display_defaults();

    let result = tauri::Builder::default()
        // Must be first so a second launch can hand off before other setup runs.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            on_second_launch(app, &argv);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![tray::HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if shortcut == &toggle_shortcut() && event.state == ShortcutState::Pressed {
                        on_main(app, window::toggle_panel);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::toggle_panel,
            commands::show_panel,
            commands::hide_panel,
            commands::close_panel,
            commands::tray_mode,
            commands::set_tray_status,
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
            commands::get_checkup,
            commands::apply_repairs,
            commands::set_window_opacity,
            commands::get_alert_settings,
            commands::set_alert_settings,
            commands::send_test_notification,
            commands::send_test_push
        ])
        .setup(setup)
        .run(tauri::generate_context!());
    if let Err(err) = result {
        log!("[tokai] error while running tokai: {err}");
        std::process::exit(1);
    }
}
