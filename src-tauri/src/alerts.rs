//! Desktop alerts: a limit nears or reaches its cap, a window resets, a limit
//! reset (banked, spendable) appears or is about to expire.
//!
//! [`evaluate`] is pure: it compares a snapshot with the remembered state and
//! returns what to announce. [`process`] is the thin side that loads and saves
//! that state and hands alerts to the OS. It runs inside `get_usage_snapshot`,
//! so alerts fire on every refresh even while the panel is hidden in the tray.
//! Everything is generic over the snapshot's providers and limits.
//!
//! State is always tracked, even while alerts are off, so switching them on
//! does not announce what was already true. The first complete snapshot after
//! launch only seeds state, with one exception: a limit reset close to its
//! expiry still gets its one reminder, because that reminder is the point.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::providers::{ProviderStatus, UsageSnapshot};

/// A window counts as rolled over when its reset time moves forward by more
/// than this, or, for a window with no reset time, when usage falls by at
/// least [`ROLLED_DROP`] points.
const ROLLED_SHIFT_SECS: i64 = 600;
const ROLLED_DROP: u32 = 10;
/// Finished limit resets stay in the state this long, then are forgotten.
const GRANT_KEEP_SECS: i64 = 86_400;
/// A notification the OS refuses is tried again on this many refreshes in all.
const MAX_TRIES: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertSettings {
    /// Master switch. Off by default.
    pub enabled: bool,
    /// A limit passes `threshold_percent`, and again at 100%.
    pub limit_alerts: bool,
    pub threshold_percent: u32,
    /// A limit that was high starts a new window.
    pub window_reset: bool,
    /// A new limit reset (Claude grant, Codex reset credit) becomes available.
    pub new_banked_reset: bool,
    /// A limit reset is about to expire unused.
    pub expiry_reminder: bool,
    pub expiry_lead_mins: u32,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            limit_alerts: true,
            threshold_percent: 80,
            window_reset: true,
            new_banked_reset: true,
            expiry_reminder: true,
            expiry_lead_mins: 24 * 60,
        }
    }
}

impl AlertSettings {
    /// Keeps hand-edited or stale values in range.
    pub fn sanitized(mut self) -> Self {
        self.threshold_percent = self.threshold_percent.clamp(1, 99);
        self.expiry_lead_mins = self.expiry_lead_mins.clamp(1, 30 * 24 * 60);
        self
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct AlertState {
    limits: BTreeMap<String, LimitState>,
    grants: BTreeMap<String, GrantState>,
    /// Alerts the OS refused, sent again on the next refreshes.
    #[serde(default)]
    pending: Vec<PendingAlert>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingAlert {
    title: String,
    body: String,
    tries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LimitState {
    used: u32,
    resets_at: Option<i64>,
    /// Highest usage seen in the current window.
    peak: u32,
    /// Thresholds already announced in the current window.
    fired: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GrantState {
    expires_at: i64,
    reminded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Limit,
    WindowReset,
    NewBankedReset,
    BankedExpiry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub kind: AlertKind,
    pub title: String,
    pub body: String,
}

/// What to announce for `snapshot`, updating `state`. `seed` records state and
/// announces nothing (see the module note).
pub fn evaluate(
    state: &mut AlertState,
    snapshot: &UsageSnapshot,
    settings: &AlertSettings,
    now: i64,
    seed: bool,
) -> Vec<Alert> {
    let mut alerts = Vec::new();
    let threshold = settings.threshold_percent.clamp(1, 99);
    let lead_secs = i64::from(settings.expiry_lead_mins) * 60;

    for provider in snapshot
        .providers
        .iter()
        .filter(|p| p.status == ProviderStatus::Connected)
    {
        for limit in &provider.limits {
            let key = format!("{}|{}", provider.id, limit.label);
            let used = limit.used_percent;
            let name = limit_name(&provider.name, &limit.label);
            let known = state.limits.contains_key(&key);
            let st = state.limits.entry(key).or_insert(LimitState {
                used,
                resets_at: limit.resets_at,
                peak: 0,
                fired: Vec::new(),
            });

            // A dated window rolls only when its reset moves forward: a lower
            // reading for the same reset is a stale source, not a new window.
            let rolled = known
                && match (st.resets_at, limit.resets_at) {
                    (Some(old), Some(new)) => new > old + ROLLED_SHIFT_SECS,
                    _ => used + ROLLED_DROP <= st.used,
                };
            if rolled {
                if st.peak >= threshold {
                    alerts.push(Alert {
                        kind: AlertKind::WindowReset,
                        title: format!("{name} reset — {used}% used"),
                        body: format!("Next reset in {}.", reset_text(&limit.resets_in)),
                    });
                }
                st.peak = 0;
                st.fired.clear();
            }
            st.used = used;
            st.resets_at = limit.resets_at;
            st.peak = st.peak.max(used);

            let crossed: Vec<u32> = [threshold, 100]
                .into_iter()
                .filter(|t| used >= *t && !st.fired.contains(t))
                .collect();
            if let Some(&top) = crossed.last() {
                st.fired.extend(&crossed);
                alerts.push(Alert {
                    kind: AlertKind::Limit,
                    title: if top == 100 {
                        format!("{name} reached ({used}%)")
                    } else {
                        format!("{name} at {used}%")
                    },
                    body: format!("Resets in {}.", reset_text(&limit.resets_in)),
                });
            }
        }

        for grant in &provider.resets {
            let key = format!(
                "{}|{}|{}|{}",
                provider.id,
                grant.title,
                grant.granted_at.unwrap_or(0),
                grant.expires_at
            );
            let known = state.grants.contains_key(&key);
            let st = state.grants.entry(key).or_insert(GrantState {
                expires_at: grant.expires_at,
                reminded: false,
            });
            let left = grant.expires_at - now;
            if !known && left > 0 {
                alerts.push(Alert {
                    kind: AlertKind::NewBankedReset,
                    title: format!("{} limit reset available", provider.name),
                    body: format!("{} — expires in {}.", grant.title, span(left)),
                });
            }
            if !st.reminded
                && left > 0
                && left <= lead_secs
                && settings.enabled
                && settings.expiry_reminder
            {
                st.reminded = true;
                alerts.push(Alert {
                    kind: AlertKind::BankedExpiry,
                    title: format!("{} limit reset expires soon", provider.name),
                    body: format!("{} — expires in {}.", grant.title, span(left)),
                });
            }
        }
    }
    state
        .grants
        .retain(|_, g| g.expires_at + GRANT_KEEP_SECS > now);

    alerts.retain(|a| {
        settings.enabled
            && match a.kind {
                AlertKind::Limit => settings.limit_alerts,
                AlertKind::WindowReset => settings.window_reset,
                AlertKind::NewBankedReset => settings.new_banked_reset,
                AlertKind::BankedExpiry => settings.expiry_reminder,
            }
            && (!seed || a.kind == AlertKind::BankedExpiry)
    });
    alerts
}

/// "Codex weekly limit", "Claude current session limit".
fn limit_name(provider: &str, label: &str) -> String {
    let label = label.to_lowercase();
    let suffix = if label.ends_with("limit") {
        ""
    } else {
        " limit"
    };
    format!("{provider} {label}{suffix}")
}

fn reset_text(resets_in: &str) -> &str {
    match resets_in.trim() {
        "" | "n/a" => "an unknown time",
        text => text,
    }
}

fn span(secs: i64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3_600, secs % 3_600 / 60);
    match (d, h) {
        (0, 0) => format!("{}m", m.max(1)),
        (0, _) => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h"),
    }
}

// ---- thin side: files, OS notifications -----------------------------------

fn settings_path() -> Option<PathBuf> {
    crate::providers::paths::config().map(|d| d.join("tokai").join("alerts.json"))
}

fn state_path() -> Option<PathBuf> {
    crate::providers::paths::tokai_cache().map(|d| d.join("alerts-state.json"))
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: Option<PathBuf>) -> T {
    path.and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: Option<PathBuf>, value: &T) -> Result<(), String> {
    let path = path.ok_or("no folder for Tokai's files")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

pub fn load_settings() -> AlertSettings {
    read_json::<AlertSettings>(settings_path()).sanitized()
}

pub fn save_settings(settings: AlertSettings) -> Result<AlertSettings, String> {
    let settings = settings.sanitized();
    write_json(settings_path(), &settings)?;
    Ok(settings)
}

pub fn notify(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

static SEEDED: AtomicBool = AtomicBool::new(false);
static BUSY: Mutex<()> = Mutex::new(());

/// Called with every complete snapshot. Partial ones (providers still pending)
/// are ignored so a half-loaded refresh never looks like a reset.
pub fn process(app: &AppHandle, snapshot: &UsageSnapshot) {
    if !snapshot.pending.is_empty() {
        return;
    }
    let _guard = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut state: AlertState = read_json(state_path());
    let seed = !SEEDED.load(Ordering::SeqCst);
    let settings = load_settings();
    let alerts = evaluate(&mut state, snapshot, &settings, now, seed);
    if !settings.enabled {
        state.pending.clear();
    }
    // A launch with every tool failing seeds nothing; wait for one that reads.
    if snapshot
        .providers
        .iter()
        .any(|p| p.status == ProviderStatus::Connected)
    {
        SEEDED.store(true, Ordering::SeqCst);
    }
    deliver(&mut state, alerts, |title, body| notify(app, title, body));
    if let Err(err) = write_json(state_path(), &state) {
        eprintln!("[tokai] alert state not saved: {err}");
    }
}

/// Sends earlier refused alerts and then `alerts` through `send`. `evaluate`
/// already marked them fired, so a refused one stays in `state.pending` and is
/// tried again on the next refresh, [`MAX_TRIES`] times in all.
fn deliver(
    state: &mut AlertState,
    alerts: Vec<Alert>,
    mut send: impl FnMut(&str, &str) -> Result<(), String>,
) {
    let queue = std::mem::take(&mut state.pending)
        .into_iter()
        .chain(alerts.into_iter().map(|a| PendingAlert {
            title: a.title,
            body: a.body,
            tries: 0,
        }));
    for mut alert in queue {
        if let Err(err) = send(&alert.title, &alert.body) {
            eprintln!("[tokai] notification failed: {err}");
            alert.tries += 1;
            if alert.tries < MAX_TRIES {
                state.pending.push(alert);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{
        AccountInfo, AccountMode, AccountPocket, Confidence, IndividualTier, PanelKpis, PlanMode,
        ProviderUsage, ResetGrant, UsageLimit,
    };

    const NOW: i64 = 1_800_000_000;

    fn limit(label: &str, used: u32, resets_at: i64) -> UsageLimit {
        UsageLimit {
            label: label.into(),
            used_percent: used,
            resets_in: "3d 4h".into(),
            detail: None,
            resets_at: Some(resets_at),
            window_secs: None,
        }
    }

    fn grant(title: &str, expires_at: i64) -> ResetGrant {
        ResetGrant {
            title: title.into(),
            granted_at: Some(NOW - 1000),
            expires_at,
            count: 1,
        }
    }

    fn snap(limits: Vec<UsageLimit>, resets: Vec<ResetGrant>) -> UsageSnapshot {
        let provider = ProviderUsage {
            id: "codex".into(),
            name: "Codex".into(),
            symbol: "Cx".into(),
            plan: "Pro".into(),
            account_type: String::new(),
            has_api: false,
            source: "codex".into(),
            limits,
            confidence: Confidence::High,
            note: String::new(),
            hero_label: None,
            info: vec![],
            fetched_at: None,
            status: ProviderStatus::Connected,
            resets,
        };
        UsageSnapshot {
            pending: vec![],
            updated_at: String::new(),
            account: AccountInfo {
                mode: AccountMode::Unknown,
                tier: IndividualTier::Unknown,
                plan_label: String::new(),
                plan_mode: PlanMode::Unknown,
                plan_mode_note: String::new(),
                pockets: Vec::<AccountPocket>::new(),
            },
            kpis: PanelKpis {
                primary_label: String::new(),
                primary_used_percent: 0,
                primary_resets_in: String::new(),
                session_used_percent: None,
                session_resets_in: None,
                weekly_used_percent: 0,
                weekly_resets_in: String::new(),
                extra_used_percent: None,
                extra_detail: None,
                api_used_percent: None,
                api_detail: None,
                resets_in: String::new(),
                reset_detail: String::new(),
                burn_rate_label: String::new(),
                burn_rate_detail: String::new(),
                daily_used_percent: 0,
            },
            models: vec![],
            providers: vec![provider],
            sources: vec![],
            trend: vec![],
            heatmap: vec![],
            confidence: Confidence::High,
            confidence_note: String::new(),
            trend_delta_label: String::new(),
        }
    }

    fn on() -> AlertSettings {
        AlertSettings {
            enabled: true,
            ..AlertSettings::default()
        }
    }

    fn weekly(used: u32) -> UsageSnapshot {
        snap(vec![limit("Weekly limit", used, NOW + 3 * 86_400)], vec![])
    }

    #[test]
    fn crossing_the_threshold_alerts_once_per_window() {
        let mut st = AlertState::default();
        assert!(evaluate(&mut st, &weekly(50), &on(), NOW, false).is_empty());
        let a = evaluate(&mut st, &weekly(82), &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex weekly limit at 82%");
        assert_eq!(a[0].body, "Resets in 3d 4h.");
        assert!(evaluate(&mut st, &weekly(85), &on(), NOW, false).is_empty());
        let a = evaluate(&mut st, &weekly(100), &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex weekly limit reached (100%)");
        assert!(evaluate(&mut st, &weekly(100), &on(), NOW, false).is_empty());
    }

    #[test]
    fn jumping_past_both_thresholds_sends_one_alert() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(10), &on(), NOW, false);
        let a = evaluate(&mut st, &weekly(100), &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert!(a[0].title.contains("reached"));
    }

    #[test]
    fn restart_does_not_repeat_an_alert() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(50), &on(), NOW, false);
        assert_eq!(evaluate(&mut st, &weekly(90), &on(), NOW, false).len(), 1);
        // The state is saved and reloaded; the next launch seeds on its first snapshot.
        let mut reloaded: AlertState =
            serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
        assert!(evaluate(&mut reloaded, &weekly(90), &on(), NOW + 300, true).is_empty());
        assert!(evaluate(&mut reloaded, &weekly(91), &on(), NOW + 600, false).is_empty());
    }

    #[test]
    fn startup_seeds_without_a_burst_and_later_crossings_still_alert() {
        let mut st = AlertState::default();
        let busy = snap(
            vec![
                limit("Weekly limit", 95, NOW + 86_400),
                limit("5-hour limit", 85, NOW + 3_600),
            ],
            vec![grant("Full reset", NOW + 10 * 86_400)],
        );
        assert!(evaluate(&mut st, &busy, &on(), NOW, true).is_empty());
        assert!(evaluate(&mut st, &busy, &on(), NOW + 60, false).is_empty());
        let hit = snap(
            vec![
                limit("Weekly limit", 100, NOW + 86_400),
                limit("5-hour limit", 85, NOW + 3_600),
            ],
            vec![grant("Full reset", NOW + 10 * 86_400)],
        );
        assert_eq!(evaluate(&mut st, &hit, &on(), NOW + 120, false).len(), 1);
    }

    #[test]
    fn alerts_off_tracks_state_so_switching_on_stays_quiet() {
        let mut st = AlertState::default();
        let off = AlertSettings::default();
        assert!(evaluate(&mut st, &weekly(90), &off, NOW, false).is_empty());
        assert!(evaluate(&mut st, &weekly(90), &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn each_toggle_and_threshold_is_honored() {
        let mut st = AlertState::default();
        let settings = AlertSettings {
            limit_alerts: false,
            ..on()
        };
        assert!(evaluate(&mut st, &weekly(99), &settings, NOW, false).is_empty());
        let mut st = AlertState::default();
        let settings = AlertSettings {
            threshold_percent: 60,
            ..on()
        };
        assert!(evaluate(&mut st, &weekly(55), &settings, NOW, false).is_empty());
        assert_eq!(
            evaluate(&mut st, &weekly(61), &settings, NOW, false).len(),
            1
        );
    }

    #[test]
    fn a_high_window_that_resets_alerts_and_rearms() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(90), &on(), NOW, false);
        let later = NOW + 4 * 86_400;
        let fresh = snap(vec![limit("Weekly limit", 0, later + 7 * 86_400)], vec![]);
        let a = evaluate(&mut st, &fresh, &on(), later, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::WindowReset);
        assert_eq!(a[0].title, "Codex weekly limit reset — 0% used");
        // Same window again: nothing. Crossing in the new window alerts again.
        assert!(evaluate(&mut st, &fresh, &on(), later + 60, false).is_empty());
        let next = snap(vec![limit("Weekly limit", 81, later + 7 * 86_400)], vec![]);
        assert_eq!(evaluate(&mut st, &next, &on(), later + 120, false).len(), 1);
    }

    #[test]
    fn a_low_window_that_resets_stays_quiet_and_jitter_is_not_a_reset() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(30), &on(), NOW, false);
        let fresh = snap(vec![limit("Weekly limit", 0, NOW + 10 * 86_400)], vec![]);
        assert!(evaluate(&mut st, &fresh, &on(), NOW + 86_400, false).is_empty());

        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(90), &on(), NOW, false);
        let jitter = snap(
            vec![limit("Weekly limit", 90, NOW + 3 * 86_400 + 30)],
            vec![],
        );
        assert!(evaluate(&mut st, &jitter, &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn a_stale_lower_reading_in_the_same_window_is_not_a_reset() {
        // Live 85%, then an older log fallback reads 74% for the same window.
        let mut st = AlertState::default();
        assert!(evaluate(&mut st, &weekly(79), &on(), NOW, false).is_empty());
        assert_eq!(
            evaluate(&mut st, &weekly(85), &on(), NOW + 60, false).len(),
            1
        );
        assert!(evaluate(&mut st, &weekly(74), &on(), NOW + 120, false).is_empty());
        assert!(evaluate(&mut st, &weekly(85), &on(), NOW + 180, false).is_empty());
        // An undated window still treats a big drop as a reset.
        let undated = |used| {
            snap(
                vec![UsageLimit {
                    resets_at: None,
                    ..limit("Daily", used, 0)
                }],
                vec![],
            )
        };
        let mut st = AlertState::default();
        evaluate(&mut st, &undated(90), &on(), NOW, false);
        let a = evaluate(&mut st, &undated(5), &on(), NOW + 60, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::WindowReset);
    }

    #[test]
    fn a_failed_notification_is_retried_on_the_next_refresh() {
        let mut st = AlertState::default();
        let mut sent = Vec::new();
        evaluate(&mut st, &weekly(50), &on(), NOW, false);
        let a = evaluate(&mut st, &weekly(85), &on(), NOW + 60, false);
        deliver(&mut st, a, |_, _| Err("notification daemon down".into()));
        let a = evaluate(&mut st, &weekly(85), &on(), NOW + 120, false);
        deliver(&mut st, a, |t, _| {
            sent.push(t.to_string());
            Ok(())
        });
        assert_eq!(sent, vec!["Codex weekly limit at 85%"]);
        // Delivered: nothing more to send.
        let a = evaluate(&mut st, &weekly(85), &on(), NOW + 180, false);
        deliver(&mut st, a, |t, _| {
            sent.push(t.to_string());
            Ok(())
        });
        assert_eq!(sent.len(), 1);
        // A notifier that keeps failing gives up after a few refreshes.
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(50), &on(), NOW, false);
        let mut tries = 0;
        for i in 1..10 {
            let a = evaluate(&mut st, &weekly(85), &on(), NOW + i * 60, false);
            deliver(&mut st, a, |_, _| {
                tries += 1;
                Err("down".into())
            });
        }
        assert_eq!(tries, MAX_TRIES);
    }

    #[test]
    fn a_new_banked_reset_alerts_once() {
        let mut st = AlertState::default();
        let none = snap(vec![], vec![]);
        evaluate(&mut st, &none, &on(), NOW, false);
        let one = snap(vec![], vec![grant("Full reset", NOW + 9 * 86_400)]);
        let a = evaluate(&mut st, &one, &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex limit reset available");
        assert_eq!(a[0].body, "Full reset — expires in 9d 0h.");
        assert!(evaluate(&mut st, &one, &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn a_banked_reset_reminds_once_inside_the_lead_time() {
        let mut st = AlertState::default();
        let expires = NOW + 3 * 86_400;
        let s = snap(vec![], vec![grant("Full reset", expires)]);
        evaluate(&mut st, &s, &on(), NOW, false);
        // 2 days left, lead 24h: quiet.
        assert!(evaluate(&mut st, &s, &on(), expires - 2 * 86_400, false).is_empty());
        let a = evaluate(&mut st, &s, &on(), expires - 3_600 * 5, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::BankedExpiry);
        assert_eq!(a[0].body, "Full reset — expires in 5h 0m.");
        assert!(evaluate(&mut st, &s, &on(), expires - 3_600, false).is_empty());
        // After expiry and a day, it is forgotten.
        evaluate(
            &mut st,
            &snap(vec![], vec![]),
            &on(),
            expires + 2 * 86_400,
            false,
        );
        assert!(st.grants.is_empty());
    }

    #[test]
    fn startup_still_sends_the_one_expiry_reminder() {
        let mut st = AlertState::default();
        let s = snap(vec![], vec![grant("Full reset", NOW + 3_600 * 6)]);
        let a = evaluate(&mut st, &s, &on(), NOW, true);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::BankedExpiry);
        assert!(evaluate(&mut st, &s, &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn reminders_wait_while_alerts_are_off() {
        let mut st = AlertState::default();
        let s = snap(vec![], vec![grant("Full reset", NOW + 3_600 * 6)]);
        assert!(evaluate(&mut st, &s, &AlertSettings::default(), NOW, false).is_empty());
        assert_eq!(evaluate(&mut st, &s, &on(), NOW + 60, false).len(), 1);
    }

    #[test]
    fn providers_that_are_not_connected_are_ignored() {
        let mut st = AlertState::default();
        let mut s = weekly(95);
        s.providers[0].status = ProviderStatus::Error;
        assert!(evaluate(&mut st, &s, &on(), NOW, false).is_empty());
        assert!(st.limits.is_empty());
    }

    #[test]
    fn settings_are_clamped() {
        let s = AlertSettings {
            threshold_percent: 500,
            expiry_lead_mins: 0,
            ..AlertSettings::default()
        }
        .sanitized();
        assert_eq!((s.threshold_percent, s.expiry_lead_mins), (99, 1));
    }
}
