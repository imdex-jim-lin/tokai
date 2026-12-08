//! The tray icon and tray mode.
//!
//! With a tray to come back to, dismissing the panel (clicking away, Esc, the
//! X) hides it there, with no taskbar or Dock entry. Without one (GNOME with
//! no AppIndicator extension), the panel minimizes and the X quits, since a
//! hidden window would have no way back. The check runs each time, so turning
//! a tray extension on or off takes effect without a restart.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

use crate::window;

const TRAY_ID: &str = "tokai";

/// Passed by the login item, so a login start stays in the tray.
pub(crate) const HIDDEN_ARG: &str = "--hidden";

static TRAY_BUILT: AtomicBool = AtomicBool::new(false);
static ICONS: OnceLock<(Image<'static>, Image<'static>)> = OnceLock::new();

/// True when the panel can hide to a tray icon the user can see.
pub(crate) fn tray_mode() -> bool {
    TRAY_BUILT.load(Ordering::SeqCst) && host_available()
}

/// Windows and macOS always show tray icons. On Linux an icon shows only when
/// a StatusNotifier host is running (KDE, XFCE, Cinnamon, Ubuntu, GNOME with
/// the AppIndicator extension); the tray library succeeds either way, so ask
/// the session bus.
#[cfg(target_os = "linux")]
fn host_available() -> bool {
    use zbus::blocking::{fdo::DBusProxy, Connection};
    static BUS: OnceLock<Option<Connection>> = OnceLock::new();
    let Some(conn) = BUS.get_or_init(|| Connection::session().ok()) else {
        return false;
    };
    let Ok(proxy) = DBusProxy::new(conn) else {
        return false;
    };
    let Ok(name) = "org.kde.StatusNotifierWatcher".try_into() else {
        return false;
    };
    proxy.name_has_owner(name).unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
fn host_available() -> bool {
    true
}

pub(crate) fn setup(app: &AppHandle) -> tauri::Result<()> {
    let login_on = app.autolaunch().is_enabled().unwrap_or(false);
    let show = MenuItem::with_id(app, "show", "Show Tokai", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "Refresh now", true, None::<&str>)?;
    let analytics = MenuItem::with_id(app, "analytics", "Open Analytics…", true, None::<&str>)?;
    let login =
        CheckMenuItem::with_id(app, "login", "Start at login", true, login_on, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Tokai", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &refresh,
            &analytics,
            &PredefinedMenuItem::separator(app)?,
            &login,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let (normal, _) = icons(app);
    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(normal.clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Tokai");
    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);

    let login_item = login;
    let built = builder
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => {
                let _ = window::show_panel(app);
            }
            "refresh" => {
                let _ = app.emit("tray-refresh", ());
            }
            "analytics" => {
                let _ = app.emit("tray-open-analytics", ());
            }
            "login" => {
                let autolaunch = app.autolaunch();
                let on = autolaunch.is_enabled().unwrap_or(false);
                let result = if on {
                    autolaunch.disable()
                } else {
                    autolaunch.enable()
                };
                if let Err(err) = result {
                    eprintln!("[tokai] start at login: {err}");
                }
                let _ = login_item.set_checked(autolaunch.is_enabled().unwrap_or(false));
            }
            "quit" => app.exit(0),
            _ => {}
        })
        // Windows and macOS report clicks; Linux trays only open the menu.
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
        .build(app);

    match built {
        Ok(_) => {
            TRAY_BUILT.store(true, Ordering::SeqCst);
            eprintln!("[tokai] tray icon ready; tray mode: {}", tray_mode());
            #[cfg(target_os = "macos")]
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        }
        Err(err) => eprintln!("[tokai] tray unavailable: {err}"),
    }
    Ok(())
}

/// Tooltip ("Tokai: Claude 42%, Codex 80%") and the warning dot past 80%.
pub(crate) fn set_status(app: &AppHandle, tooltip: &str, warn: bool) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let _ = tray.set_tooltip(Some(tooltip));
    // A macOS template icon is a mask: it cannot carry a coloured dot.
    if cfg!(target_os = "macos") {
        return;
    }
    let (normal, warning) = icons(app);
    let _ = tray.set_icon(Some(if warn {
        warning.clone()
    } else {
        normal.clone()
    }));
}

/// The first time the panel hides to the tray, say where it went. Once.
pub(crate) fn hint_once(app: &AppHandle) {
    let Some(marker) = crate::providers::tokai_cache_dir().map(|dir| dir.join("tray-hint-shown"))
    else {
        return;
    };
    if marker.exists() {
        return;
    }
    let place = if cfg!(target_os = "macos") {
        "the menu bar"
    } else if cfg!(target_os = "windows") {
        "the notification area"
    } else {
        "the tray"
    };
    let shown = app
        .notification()
        .builder()
        .title("Tokai is still running")
        .body(format!("Open it again from its icon in {place}."))
        .show();
    if let Err(err) = shown {
        eprintln!("[tokai] tray hint not shown: {err}");
    }
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&marker, b"");
}

fn icons(app: &AppHandle) -> &'static (Image<'static>, Image<'static>) {
    ICONS.get_or_init(|| {
        #[cfg(target_os = "macos")]
        {
            let _ = app;
            let template = bars_template(36);
            (template.clone(), template)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let base = app
                .default_window_icon()
                .cloned()
                .map(|icon| Image::new_owned(icon.rgba().to_vec(), icon.width(), icon.height()))
                .unwrap_or_else(|| bars_template(32));
            let warning = with_warning_dot(&base);
            (base, warning)
        }
    })
}

/// The app icon with an amber dot in its top-right corner, ringed in dark so
/// it reads on light and dark taskbars.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn with_warning_dot(base: &Image<'_>) -> Image<'static> {
    let (w, h) = (base.width(), base.height());
    let mut rgba = base.rgba().to_vec();
    let size = w.min(h) as f32;
    let (cx, cy) = (w as f32 * 0.76, h as f32 * 0.24);
    let radius = size * 0.22;
    let ring = size * 0.05;
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let color = if d <= radius - ring {
                [0xe0, 0xaf, 0x68, 0xff]
            } else if d <= radius {
                [0x1a, 0x1b, 0x26, 0xff]
            } else {
                continue;
            };
            let i = ((y * w + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&color);
        }
    }
    Image::new_owned(rgba, w, h)
}

/// Tokai's three bars in black on transparent: a macOS template icon, and the
/// fallback when the app icon is missing.
fn bars_template(size: u32) -> Image<'static> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let unit = size as f32 / 16.0;
    // (x, top, bottom) in the 16-unit grid of the app mark.
    for (x0, top, bottom) in [(3.0, 7.0, 13.0), (7.0, 3.0, 13.0), (11.0, 5.0, 13.0)] {
        let (x0, x1) = ((x0 * unit) as u32, ((x0 + 2.0) * unit) as u32);
        let (y0, y1) = ((top * unit) as u32, (bottom * unit) as u32);
        for y in y0..y1.min(size) {
            for x in x0..x1.min(size) {
                let i = ((y * size + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 0xff]);
            }
        }
    }
    Image::new_owned(rgba, size, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_dot_paints_only_the_top_right_corner() {
        let base = Image::new_owned(vec![0u8; 32 * 32 * 4], 32, 32);
        let dotted = with_warning_dot(&base);
        let px = |x: u32, y: u32| {
            let i = ((y * 32 + x) * 4) as usize;
            dotted.rgba()[i..i + 4].to_vec()
        };
        assert_eq!(px(24, 8), vec![0xe0, 0xaf, 0x68, 0xff]);
        assert_eq!(px(4, 28), vec![0, 0, 0, 0]);
    }

    #[test]
    fn the_template_draws_three_bars() {
        let icon = bars_template(16);
        let alpha = |x: u32, y: u32| icon.rgba()[((y * 16 + x) * 4 + 3) as usize];
        assert_eq!(alpha(3, 12), 0xff);
        assert_eq!(alpha(7, 4), 0xff);
        assert_eq!(alpha(11, 6), 0xff);
        assert_eq!(alpha(5, 12), 0);
        assert_eq!(alpha(3, 4), 0);
    }
}
