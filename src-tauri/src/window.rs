use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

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

/// Bottom-right corner position on a monitor, in its pixels. The window size is
/// in the pixels of the monitor it is on now (`win_scale`), which can differ.
/// None for first-map garbage sizes, so the panel does not flash mid-screen.
fn bottom_right_target(
    origin: (i32, i32),
    screen: (u32, u32),
    scale: f64,
    win: (u32, u32),
    win_scale: f64,
) -> Option<(i32, i32)> {
    if win.0 == 0 || win.1 == 0 {
        return None;
    }
    // The size it will have on the target monitor.
    let to_target = |px: u32| (f64::from(px) / win_scale.max(0.1) * scale).round() as u32;
    let win = (to_target(win.0), to_target(win.1));
    // Height is content-driven, so only guard width + a coarse min height.
    let expected_w = (PANEL_WIDTH * scale).round() as u32;
    if win.0 > expected_w + 120 || win.1 < 200 {
        return None;
    }
    let margin = (MARGIN_LOGICAL * scale).round() as i32;
    let x = origin.0 + screen.0 as i32 - win.0 as i32 - margin;
    let y = origin.1 + screen.1 as i32 - win.1 as i32 - margin;
    Some((x.max(origin.0), y.max(origin.1)))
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

/// What `show_panel` restores.
#[derive(Debug, PartialEq, Eq)]
enum ShowRoute {
    /// Analytics was hidden by the tray or shortcut: bring it back as it was.
    Analytics,
    /// The panel at its fitted height.
    KeepPanel,
    /// The panel at its default size.
    ResetPanel,
}

fn show_route(analytics: bool, height_px: u32, scale: f64) -> ShowRoute {
    let logical_h = f64::from(height_px) / scale.max(0.1);
    if analytics {
        ShowRoute::Analytics
    } else if (300.0..=1000.0).contains(&logical_h) {
        ShowRoute::KeepPanel
    } else {
        ShowRoute::ResetPanel
    }
}

/// Height for `enter_panel_mode`: keep a panel-ish fitted size (same band as
/// KeepPanel); otherwise the 640 default. Width gate matches
/// `bottom_right_target`'s panel-width slack (+120).
fn panel_mode_height(logical_w: f64, logical_h: f64) -> f64 {
    if logical_w <= PANEL_WIDTH + 120.0 && (300.0..=1000.0).contains(&logical_h) {
        logical_h
    } else {
        PANEL_HEIGHT
    }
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
    // Default when leaving Analytics / non-panel size; keep a panel-ish fitted
    // height so content fit is not yanked back to 640 (same idea as KeepPanel).
    // Frontend fitPanelHeight still tightens when the default was used.
    let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
    let (logical_w, logical_h) = window
        .outer_size()
        .map(|s| (f64::from(s.width) / scale, f64::from(s.height) / scale))
        .unwrap_or((PANEL_WIDTH, PANEL_HEIGHT));
    let height = panel_mode_height(logical_w, logical_h);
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

/// What a focus change should do to the quick panel.
#[derive(Debug, PartialEq, Eq)]
enum FocusAction {
    Nothing,
    /// Focused again after a hide, by a route other than `show_panel` (the dock,
    /// Alt+Tab, a click): the panel is visible, so it is no longer dismissed.
    Restored,
    /// Focus left an unpinned panel: fold it away.
    Hide,
    /// Focus left during the show grace period (map/show flickers focus).
    GraceIgnored,
}

#[allow(
    clippy::fn_params_excessive_bools,
    reason = "a pure truth table over five independent window flags"
)]
fn focus_action(
    focused: bool,
    pinned: bool,
    dismissed: bool,
    in_grace: bool,
    analytics: bool,
) -> FocusAction {
    if focused {
        return if dismissed {
            FocusAction::Restored
        } else {
            FocusAction::Nothing
        };
    }
    // Auto-hide is a quick-panel behavior; the Analytics window stays.
    if pinned || dismissed || analytics {
        return FocusAction::Nothing;
    }
    if in_grace {
        return FocusAction::GraceIgnored;
    }
    FocusAction::Hide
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

/// One-pixel rows (and a middle block) covering a rounded rectangle, for an X11
/// window shape. Corners are stepped per row, which at a 20px radius reads as a
/// clean curve.
#[cfg(any(test, target_os = "linux"))]
fn rounded_rect_rows(x: i32, y: i32, w: i32, h: i32, r: i32) -> Vec<(i32, i32, i32, i32)> {
    if w <= 0 || h <= 0 {
        return Vec::new();
    }
    let r = r.clamp(0, w.min(h) / 2);
    let mut rows = Vec::with_capacity(2 * r as usize + 1);
    for dy in 0..r {
        let fy = f64::from(r) - f64::from(dy) - 0.5;
        let inset = (f64::from(r) - (f64::from(r * r) - fy * fy).max(0.0).sqrt()).round() as i32;
        rows.push((x + inset, y + dy, w - 2 * inset, 1));
        rows.push((x + inset, y + h - 1 - dy, w - 2 * inset, 1));
    }
    if h > 2 * r {
        rows.push((x, y + r, w, h - 2 * r));
    }
    rows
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
        let rects: Vec<RectangleInt> = rounded_rect_rows(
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

#[cfg(test)]
mod tests {
    use super::{
        bottom_right_target, focus_action, panel_mode_height, rounded_rect_rows, show_route,
        FocusAction, ShowRoute, PANEL_HEIGHT,
    };

    #[test]
    fn rounded_rect_covers_the_middle_and_narrows_at_the_corners() {
        let rows = rounded_rect_rows(4, 4, 376, 700, 20);
        // Middle block spans the full width between the corner rows.
        assert!(rows.contains(&(4, 24, 376, 660)));
        // The first row is inset the most, the last corner row hardly at all.
        let top = rows.iter().find(|r| r.1 == 4).unwrap();
        let near_middle = rows.iter().find(|r| r.1 == 23).unwrap();
        assert!(top.0 > near_middle.0 && top.2 < near_middle.2);
        // Top and bottom corners mirror each other.
        let bottom = rows.iter().find(|r| r.1 == 4 + 700 - 1).unwrap();
        assert_eq!((top.0, top.2), (bottom.0, bottom.2));
        // Every pixel row of the rectangle is covered exactly once.
        let covered: i32 = rows.iter().map(|r| r.3).sum();
        assert_eq!(covered, 700);
    }

    #[test]
    fn rounded_rect_handles_tiny_and_empty_sizes() {
        assert!(rounded_rect_rows(0, 0, 0, 10, 20).is_empty());
        let rows = rounded_rect_rows(0, 0, 10, 10, 20); // radius clamps to 5
        assert_eq!(rows.iter().map(|r| r.3).sum::<i32>(), 10);
    }

    #[test]
    fn bottom_right_uses_the_target_monitor_scale() {
        // Same scale: 384x640 panel on a 1920x1080 monitor.
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (384, 640), 1.0),
            Some((1520, 424))
        );
        // The panel sits on a 2x monitor (768x1280 px) and goes back to the 1x primary.
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (768, 1280), 2.0),
            Some((1520, 424))
        );
        // The reverse: on a 1x monitor (384x640 px), placed on a 2x primary.
        assert_eq!(
            bottom_right_target((0, 0), (3840, 2160), 2.0, (384, 640), 1.0),
            Some((3840 - 768 - 32, 2160 - 1280 - 32))
        );
        // Analytics-sized or unmapped frames are skipped.
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (1120, 760), 1.0),
            None
        );
        assert_eq!(
            bottom_right_target((0, 0), (1920, 1080), 1.0, (0, 0), 1.0),
            None
        );
    }

    #[test]
    fn show_restores_the_window_mode_that_was_hidden() {
        // Analytics hidden by the tray or shortcut comes back as Analytics.
        assert_eq!(show_route(true, 760, 1.0), ShowRoute::Analytics);
        assert_eq!(show_route(true, 1520, 2.0), ShowRoute::Analytics);
        // A fitted 900 px panel at 200% keeps its height.
        assert_eq!(show_route(false, 1800, 2.0), ShowRoute::KeepPanel);
        assert_eq!(show_route(false, 640, 1.0), ShowRoute::KeepPanel);
        assert_eq!(show_route(false, 0, 1.0), ShowRoute::ResetPanel);
    }

    #[test]
    fn panel_mode_keeps_a_fitted_height_and_defaults_otherwise() {
        // Leaving Analytics (wide): default until the frontend fits.
        assert_eq!(panel_mode_height(1120.0, 760.0), PANEL_HEIGHT);
        // Fit already applied: keep content height (Back to panel race).
        assert_eq!(panel_mode_height(384.0, 387.0), 387.0);
        // Logical sizes (scale already divided out) still keep / reset.
        assert_eq!(panel_mode_height(384.0, 900.0), 900.0);
        assert_eq!(panel_mode_height(504.0, 500.0), 500.0); // PANEL_WIDTH + 120
        assert_eq!(panel_mode_height(505.0, 500.0), PANEL_HEIGHT);
        // Outside the KeepPanel band: default.
        assert_eq!(panel_mode_height(384.0, 0.0), PANEL_HEIGHT);
        assert_eq!(panel_mode_height(384.0, 299.0), PANEL_HEIGHT);
        assert_eq!(panel_mode_height(384.0, 1001.0), PANEL_HEIGHT);
    }

    #[test]
    fn unpinned_panel_hides_when_focus_leaves() {
        assert_eq!(
            focus_action(false, false, false, false, false),
            FocusAction::Hide
        );
    }

    #[test]
    fn pinned_panel_and_analytics_stay() {
        assert_eq!(
            focus_action(false, true, false, false, false),
            FocusAction::Nothing
        );
        assert_eq!(
            focus_action(false, false, false, false, true),
            FocusAction::Nothing
        );
    }

    #[test]
    fn show_grace_ignores_focus_flicker() {
        assert_eq!(
            focus_action(false, false, false, true, false),
            FocusAction::GraceIgnored
        );
    }

    /// Hide, restore from the dock, pin, unpin, switch apps: it must hide again.
    #[test]
    fn panel_restored_from_dock_auto_hides_again() {
        let mut dismissed = true; // auto-hidden earlier
        if focus_action(true, false, dismissed, false, false) == FocusAction::Restored {
            dismissed = false;
        }
        assert!(
            !dismissed,
            "focus after a restore clears the dismissed flag"
        );
        assert_eq!(
            focus_action(false, false, dismissed, false, false),
            FocusAction::Hide
        );
    }
}
