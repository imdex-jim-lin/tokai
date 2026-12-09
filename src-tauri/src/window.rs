use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

mod rules;

use rules::{
    bottom_right_target, focus_action, panel_mode_height, show_route, FocusAction, ShowRoute,
};

const MARGIN_LOGICAL: f64 = 16.0;
const PANEL_WIDTH: f64 = 384.0;
const PANEL_HEIGHT: f64 = 640.0;
const ANALYTICS_WIDTH: f64 = 1120.0;
const ANALYTICS_HEIGHT: f64 = 760.0;

/// Cancels in-flight delayed panel snaps so a user drag is not yanked back.
static CANCEL_PANEL_SNAP: AtomicBool = AtomicBool::new(false);

/// Our own dismissed flag. GTK/Tauri `is_minimized` / `is_visible` lie on GNOME
/// (minimized windows still report visible + not minimized), which trapped toggle
/// in a permanent hide loop.
static PANEL_DISMISSED: AtomicBool = AtomicBool::new(false);

/// The window shows Analytics (set by `enter_analytics_mode`, cleared by
/// `enter_panel_mode`). Pixel sizes cannot tell: they change with the scale.
static ANALYTICS: AtomicBool = AtomicBool::new(false);

pub(crate) fn in_analytics() -> bool {
    ANALYTICS.load(Ordering::SeqCst)
}

/// When pinned, the panel stays always-on-top and does not auto-hide on focus loss.
static PANEL_PINNED: AtomicBool = AtomicBool::new(false);

/// Ignore focus-loss auto-hide until this unix-ms (map/show can flicker focus).
static IGNORE_BLUR_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// Bumps so older delayed-snap threads exit when a newer fit/show schedules.
static PANEL_SNAP_GEN: AtomicU64 = AtomicU64::new(0);

/// Last height `fit_panel_height` applied (f64 bits; 0 = none yet).
static LAST_FIT_HEIGHT: AtomicU64 = AtomicU64::new(0);

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn arm_blur_grace(ms: u64) {
    IGNORE_BLUR_UNTIL_MS.store(now_unix_ms().saturating_add(ms), Ordering::SeqCst);
}

fn primary_monitor(window: &WebviewWindow) -> tauri::Result<tauri::Monitor> {
    window
        .primary_monitor()?
        .or(window.current_monitor()?)
        .ok_or_else(|| tauri::Error::WindowNotFound)
}

/// Place the window at the bottom-right of the primary (main) monitor.
pub(crate) fn position_bottom_right(window: &WebviewWindow) -> tauri::Result<()> {
    let monitor = primary_monitor(window)?;
    let origin = monitor.position();
    let screen = monitor.size();
    let scale = monitor.scale_factor();
    let win = window.outer_size()?;
    let win_scale = window.scale_factor().unwrap_or(scale);

    let Some((x, y)) = bottom_right_target(
        (origin.x, origin.y),
        (screen.width, screen.height),
        scale,
        (win.width, win.height),
        win_scale,
    ) else {
        let (w, h) = (win.width, win.height);
        log!("[tokai] panel position skipped: unstable size {w}x{h} at scale {win_scale:.2}");
        return Err(tauri::Error::WindowNotFound);
    };
    log!(
        "[tokai] panel bottom-right monitor=({},{}) screen={}x{} win={}x{} -> ({x},{y}) scale={scale:.2}",
        origin.x, origin.y, screen.width, screen.height, win.width, win.height
    );
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

fn position_center_monitor(window: &WebviewWindow) -> tauri::Result<()> {
    let monitor = primary_monitor(window)?;
    let origin = monitor.position();
    let screen = monitor.size();
    let win = window.outer_size()?;

    if win.width == 0 || win.height == 0 {
        return Err(tauri::Error::WindowNotFound);
    }

    let x = origin.x + (screen.width as i32 - win.width as i32) / 2;
    let y = origin.y + (screen.height as i32 - win.height as i32) / 2;
    let (ox, oy) = (origin.x, origin.y);
    log!("[tokai] analytics center monitor=({ox},{oy}) -> ({x},{y})");
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

/// Re-applies a placement a few times while the window manager settles. A
/// user drag (`cancel_panel_snap`) or a newer placement stops it, so a moved
/// panel or Analytics window stays where the user put it.
fn schedule_reposition(window: WebviewWindow, kind: &'static str) {
    CANCEL_PANEL_SNAP.store(false, Ordering::SeqCst);
    let gen = PANEL_SNAP_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let superseded = move || {
        CANCEL_PANEL_SNAP.load(Ordering::SeqCst) || PANEL_SNAP_GEN.load(Ordering::SeqCst) != gen
    };

    std::thread::spawn(move || {
        for delay_ms in [80_u64, 200, 450] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if superseded() {
                log!("[tokai] delayed {kind} position cancelled");
                return;
            }
            let win = window.clone();
            let _ = window.run_on_main_thread(move || {
                if superseded() {
                    return;
                }
                let result = if kind == "panel" {
                    position_bottom_right(&win)
                } else {
                    position_center_monitor(&win)
                };
                if let Err(err) = result {
                    log!("[tokai] delayed {kind} position skipped: {err}");
                }
            });
        }
    });
}

/// Stop delayed placements; call when the user starts dragging the window.
pub(crate) fn cancel_panel_snap() {
    CANCEL_PANEL_SNAP.store(true, Ordering::SeqCst);
}

fn present_window(window: &WebviewWindow) {
    // Order matters on GNOME: unminimize alone often leaves Iconic stuck.
    let _ = window.unminimize();
    let _ = window.show();

    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::{GtkWindowExt, WidgetExt};
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.deiconify();
            gtk_window.set_urgency_hint(true);
            gtk_window.show();
            gtk_window.present();
            if let Some(gdk_win) = WidgetExt::window(&gtk_window) {
                gdk_win.show();
                gdk_win.raise();
                gdk_win.focus(0);
            }
            gtk_window.set_urgency_hint(false);
        }
    }

    let _ = window.set_focus();
    let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
}

/// A login start with a tray: wait there, as if dismissed, without a hint.
pub(crate) fn start_in_tray(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    PANEL_DISMISSED.store(true, Ordering::SeqCst);
    let _ = window.set_skip_taskbar(true);
    let _ = window.hide();
    log!("[tokai] started in the tray");
}

pub(crate) fn show_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    PANEL_DISMISSED.store(false, Ordering::SeqCst);
    // Keep current height when already in panel-ish size so content fit is not
    // yanked back to the 640 default on every toggle/show.
    let current_h = window.outer_size().ok().map(|s| s.height).unwrap_or(0);
    let scale = window.scale_factor().unwrap_or(1.0);
    match show_route(in_analytics(), current_h, scale) {
        ShowRoute::Analytics => {
            // Same size, layer and place as when it was hidden. The window
            // manager can map it back on top, so set the layer again after.
            let _ = window.set_skip_taskbar(false);
            let _ = window.set_resizable(true);
            present_window(&window);
            let _ = window.set_always_on_top(false);
            log!("[tokai] show_panel -> analytics");
            return Ok(());
        }
        ShowRoute::ResetPanel => {
            let _ = enter_panel_mode(app);
        }
        ShowRoute::KeepPanel => {
            window.set_resizable(false)?;
            apply_pin_top(&window);
        }
    }
    // In tray mode the panel is a pop-up from the tray, not a taskbar window.
    let _ = window.set_skip_taskbar(crate::tray::tray_mode());
    CANCEL_PANEL_SNAP.store(false, Ordering::SeqCst);
    present_window(&window);
    arm_blur_grace(450);
    let _ = position_bottom_right(&window);
    schedule_reposition(window, "panel");
    log!("[tokai] show_panel");
    Ok(())
}

pub(crate) fn hide_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    PANEL_DISMISSED.store(true, Ordering::SeqCst);
    cancel_panel_snap();
    let _ = window.set_always_on_top(false);

    if crate::tray::tray_mode() {
        // The tray icon brings it back: leave no taskbar or Dock entry.
        log!("[tokai] hide_panel -> tray");
        window.hide()?;
        crate::tray::hint_once(app);
        return Ok(());
    }

    // No tray: minimize so the dock can bring it back. Not hide(): a
    // withdrawn window has no dock entry and stops receiving the X11 hotkey.
    log!("[tokai] hide_panel -> minimize");
    let _ = window.minimize();
    Ok(())
}

pub(crate) fn toggle_panel(app: &AppHandle) -> tauri::Result<()> {
    // Always trust our flag first. GTK often reports minimized Tokai as still
    // visible + not-minimized, which used to trap toggle in a permanent hide.
    if PANEL_DISMISSED.load(Ordering::SeqCst) {
        log!("[tokai] toggle -> show (dismissed flag)");
        show_panel(app)?;
        return Ok(());
    }

    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let minimized = window.is_minimized().unwrap_or(false);
    let visible = window.is_visible().unwrap_or(true);
    if minimized || !visible {
        log!("[tokai] toggle -> show (minimized={minimized} visible={visible})");
        show_panel(app)?;
    } else {
        log!("[tokai] toggle -> hide");
        hide_panel(app)?;
    }
    Ok(())
}

pub(crate) fn enter_panel_mode(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    ANALYTICS.store(false, Ordering::SeqCst);
    window.set_resizable(false)?;
    // The height the panel last asked for, not the window's size: on Back to
    // panel the panel's fit can land first, while GTK still reports the
    // Analytics size. Either order now ends at the fitted height.
    let height = panel_mode_height(f64::from_bits(LAST_FIT_HEIGHT.load(Ordering::SeqCst)));
    // fit_panel_height pins a GTK minimum; drop it so shrinks apply.
    #[cfg(target_os = "linux")]
    if let Ok(gtk_window) = window.gtk_window() {
        use gtk::prelude::WidgetExt;
        gtk_window.set_size_request(-1, -1);
    }
    window.set_size(LogicalSize::new(PANEL_WIDTH, height))?;
    apply_pin_top(&window);
    let _ = position_bottom_right(&window);
    Ok(())
}

fn apply_pin_top(window: &WebviewWindow) {
    // Pinned: stay above other windows. Unpinned: still float while visible so
    // blur/focus-loss can detect "clicked elsewhere" and fold the panel.
    let pinned = PANEL_PINNED.load(Ordering::SeqCst);
    let _ = window.set_always_on_top(true);
    if pinned {
        log!("[tokai] pin active (always on top, no auto-hide)");
    }
}

pub(crate) fn set_panel_pinned(app: &AppHandle, pinned: bool) -> tauri::Result<()> {
    PANEL_PINNED.store(pinned, Ordering::SeqCst);
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    apply_pin_top(&window);
    log!("[tokai] set_panel_pinned={pinned}");
    Ok(())
}

/// Fold the panel when focus is lost, unless the user pinned it.
pub(crate) fn on_focus_changed(app: &AppHandle, focused: bool) {
    let window = app.get_webview_window("main");
    let analytics = in_analytics();
    let action = focus_action(
        focused,
        PANEL_PINNED.load(Ordering::SeqCst),
        PANEL_DISMISSED.load(Ordering::SeqCst),
        now_unix_ms() < IGNORE_BLUR_UNTIL_MS.load(Ordering::SeqCst),
        analytics,
    );
    match action {
        FocusAction::Nothing => {}
        FocusAction::Restored => {
            // Without this, a panel brought back from the dock kept the dismissed
            // flag: it never auto-hid again and toggle tried to "show" it.
            PANEL_DISMISSED.store(false, Ordering::SeqCst);
            if let (Some(window), false) = (window.as_ref(), analytics) {
                // hide_panel dropped always-on-top; restore the panel's normal layer.
                apply_pin_top(window);
            }
            log!("[tokai] panel restored outside toggle -> no longer dismissed");
        }
        FocusAction::GraceIgnored => log!("[tokai] focus lost ignored (show grace)"),
        FocusAction::Hide => {
            log!("[tokai] focus lost (unpinned) -> hide");
            let _ = hide_panel(app);
        }
    }
}

pub(crate) fn reposition_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    position_bottom_right(&window)
}

/// Resize the compact panel to content height and keep it bottom-right.
pub(crate) fn fit_panel_height(app: &AppHandle, height: f64) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let clamped = height.clamp(380.0, 900.0);
    LAST_FIT_HEIGHT.store(clamped.to_bits(), Ordering::SeqCst);
    log!("[tokai] fit_panel_height -> {clamped:.0}");

    // GTK ignores set_size while resizable=false on some builds; flip briefly.
    let _ = window.set_resizable(true);
    window.set_size(LogicalSize::new(PANEL_WIDTH, clamped))?;

    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::{GtkWindowExt, WidgetExt};
        if let Ok(gtk_window) = window.gtk_window() {
            let w = PANEL_WIDTH.round() as i32;
            let h = clamped.round() as i32;
            // Clear prior size-request mins so shrinks (fewer model rows) apply.
            gtk_window.set_size_request(-1, -1);
            gtk_window.resize(w, h);
            gtk_window.set_size_request(w, h);
        }
    }

    let _ = window.set_resizable(false);
    if let Ok(size) = window.outer_size() {
        log!(
            "[tokai] fit_panel_height applied outer={}x{}",
            size.width,
            size.height
        );
    }
    // GTK grows/shrinks from the top-left; re-anchor bottom-right now and
    // again after the size settles so tab height changes stay parked.
    let _ = position_bottom_right(&window);
    schedule_reposition(window, "panel");
    Ok(())
}

pub(crate) fn enter_analytics_mode(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    ANALYTICS.store(true, Ordering::SeqCst);
    PANEL_DISMISSED.store(false, Ordering::SeqCst);
    cancel_panel_snap();
    clear_shape(&window);
    // fit_panel_height pins a GTK minimum size; drop it or Analytics keeps
    // the panel's height as its minimum.
    #[cfg(target_os = "linux")]
    if let Ok(gtk_window) = window.gtk_window() {
        use gtk::prelude::WidgetExt;
        gtk_window.set_size_request(-1, -1);
    }
    // Analytics is a normal window: it belongs in the taskbar.
    let _ = window.set_skip_taskbar(false);
    window.set_always_on_top(false)?;
    window.set_resizable(true)?;
    window.set_size(LogicalSize::new(ANALYTICS_WIDTH, ANALYTICS_HEIGHT))?;
    present_window(&window);
    let _ = position_center_monitor(&window);
    schedule_reposition(window, "analytics");
    Ok(())
}

/// Linux: shape the opaque panel window to the panel's rounded rectangle, so it
/// has round outside corners instead of square ones. A transparent WebKitGTK
/// window would do this with CSS but does not repaint reliably; an X11 shape
/// needs no transparency. Ignored under native Wayland. macOS and Windows use
/// transparent windows, so CSS already rounds them.
pub(crate) fn set_panel_shape(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    // Only the compact panel is shaped; Analytics is a normal window.
    if in_analytics() {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        use gtk::cairo::{RectangleInt, Region};
        use gtk::prelude::WidgetExt;
        let rects: Vec<RectangleInt> = rules::rounded_rect_rows(
            x.round() as i32,
            y.round() as i32,
            width.round() as i32,
            height.round() as i32,
            radius.round() as i32,
        )
        .into_iter()
        .map(|(x, y, w, h)| RectangleInt::new(x, y, w, h))
        .collect();
        if rects.is_empty() {
            return Ok(());
        }
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.shape_combine_region(Some(&Region::create_rectangles(&rects)));
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&window, x, y, width, height, radius);
    Ok(())
}

fn clear_shape(window: &WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.shape_combine_region(None);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = window;
}

/// Whole-window opacity for the translucency setting on Linux. A transparent
/// WebKitGTK window does not repaint reliably, so Linux keeps an opaque window
/// and asks the window manager to blend all of it (`_NET_WM_WINDOW_OPACITY`,
/// honored by KWin and Mutter). macOS and Windows use a transparent window
/// with see-through CSS backgrounds instead, so this does nothing there.
pub(crate) fn set_window_opacity(app: &AppHandle, opacity: f64) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let opacity = opacity.clamp(0.3, 1.0);
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.set_opacity(opacity);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&window, opacity);
    Ok(())
}
