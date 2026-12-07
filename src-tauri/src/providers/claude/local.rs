//! Claude Code local file adapter.
//!
//! Reads `~/.claude.json` `cachedUsageUtilization` for reported plan windows.
//! Uses the same Claude Monitor mapping as the OAuth adapter. Measured
//! `projects.*.lastModelUsage` is only a fallback when no plan model caps exist.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use crate::providers::claude::account::load_account_signals;
use crate::providers::claude::map::{
    bundle_from_windows, ExtraCredits, LimitRow, UsageWindows, Window,
};
use crate::providers::timefmt::{format_system_now, parse_iso_to_unix};
use crate::providers::{ModelUsage, ProviderBundle, ProviderError, UsageProvider};

#[derive(Debug, Default)]
pub struct ClaudeLocalProvider;

impl UsageProvider for ClaudeLocalProvider {
    fn id(&self) -> &'static str {
        "claude-local"
    }

    fn collect(&self) -> Result<ProviderBundle, ProviderError> {
        let path = claude_json_path()?;
        let raw = fs::read_to_string(&path)
            .map_err(|e| ProviderError::Io(format!("read {}: {e}", path.display())))?;
        let root: ClaudeJson = serde_json::from_str(&raw)
            .map_err(|e| ProviderError::Parse(format!("parse {}: {e}", path.display())))?;

        let util = root
            .cached_usage_utilization
            .ok_or_else(|| ProviderError::Missing("cachedUsageUtilization missing".into()))?;

        let block = util.utilization.unwrap_or_default();
        let subscription = root
            .oauth_account
            .as_ref()
            .and_then(|a| a.plan_display_name.as_deref())
            .unwrap_or("");
        let rate_tier = root
            .oauth_account
            .as_ref()
            .and_then(|a| a.organization_rate_limit_tier.as_deref());

        let mut note_parts = vec!["Claude local cache (~/.claude.json)".to_string()];
        if let Some(ms) = util.fetched_at_ms {
            note_parts.push(format!("fetched {}", format_fetched_ms(ms)));
        }

        let updated_at = util
            .fetched_at_ms
            .map(ms_to_iso)
            .or_else(|| Some(format_system_now()));

        let mut windows = block.into_windows();
        let dropped = drop_expired(&mut windows, now_unix_secs());
        if dropped > 0 {
            note_parts.push(format!("{dropped} window(s) past reset hidden"));
        }
        let stale = dropped > 0
            || util
                .fetched_at_ms
                .is_none_or(|ms| now_unix_secs() - (ms / 1000) as i64 > STALE_AFTER_SECS);

        let mut bundle = bundle_from_windows(
            windows,
            subscription,
            rate_tier,
            &load_account_signals(),
            &note_parts.join("; "),
            updated_at,
        );

        // A cache is reported data, but it can lag the live meter.
        if stale
            || (bundle.weekly_used_percent.is_none() && bundle.session_used_percent.is_none())
        {
            bundle.confidence = crate::providers::Confidence::Medium;
            bundle.provider.confidence = crate::providers::Confidence::Medium;
        }

        if bundle.models.is_empty() {
            bundle.models = aggregate_models(&root.projects);
            if !bundle.models.is_empty() {
                bundle.note.push_str("; model rows from measured spend share");
            }
        }

        Ok(bundle)
    }
}

/// Cached figures older than this are shown with Medium confidence.
const STALE_AFTER_SECS: i64 = 15 * 60;

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A cached window whose reset time has passed no longer describes the
/// current period. Hide it instead of showing last week's percent.
fn drop_expired(windows: &mut UsageWindows, now: i64) -> usize {
    let expired = |resets_at: Option<&str>| {
        resets_at
            .and_then(parse_iso_to_unix)
            .is_some_and(|at| at <= now)
    };
    let mut dropped = 0;
    for slot in [
        &mut windows.five_hour,
        &mut windows.seven_day,
        &mut windows.seven_day_opus,
        &mut windows.seven_day_sonnet,
        &mut windows.seven_day_omelette,
    ] {
        if slot.as_ref().is_some_and(|w| expired(w.resets_at.as_deref())) {
            *slot = None;
            dropped += 1;
        }
    }
    let before = windows.limits.len();
    windows.limits.retain(|limit| !expired(limit.resets_at.as_deref()));
    dropped + (before - windows.limits.len())
}

fn claude_json_path() -> Result<PathBuf, ProviderError> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| ProviderError::Missing("HOME unset".into()))?;
    Ok(PathBuf::from(home).join(".claude.json"))
}

fn aggregate_models(projects: &BTreeMap<String, ProjectEntry>) -> Vec<ModelUsage> {
    #[derive(Default)]
    struct Acc {
        cost: f64,
        input: u64,
        output: u64,
        cache_read: u64,
        cache_write: u64,
    }

    let mut by_family: BTreeMap<&'static str, Acc> = BTreeMap::new();

    for project in projects.values() {
        let Some(usage) = &project.last_model_usage else {
            continue;
        };
        for (model_id, u) in usage {
            let family = model_family(model_id);
            let acc = by_family.entry(family).or_default();
            acc.cost += u.cost_usd.unwrap_or(0.0);
            acc.input += u.input_tokens.unwrap_or(0);
            acc.output += u.output_tokens.unwrap_or(0);
            acc.cache_read += u.cache_read_input_tokens.unwrap_or(0);
            acc.cache_write += u.cache_creation_input_tokens.unwrap_or(0);
        }
    }

    let total_cost: f64 = by_family.values().map(|a| a.cost).sum::<f64>().max(0.000_001);

    let mut models: Vec<ModelUsage> = by_family
        .into_iter()
        .map(|(family, acc)| {
            let share = ((acc.cost / total_cost) * 100.0).round().clamp(0.0, 100.0) as u32;
            let tokens = acc.input + acc.output + acc.cache_read + acc.cache_write;
            ModelUsage {
                id: format!("claude-{}", family.to_lowercase()),
                name: family.into(),
                source: "claude".into(),
                used_percent: share,
                tokens_label: format_tokens(tokens),
                remaining_percent: 100u32.saturating_sub(share),
            }
        })
        .collect();

    models.sort_by(|a, b| b.used_percent.cmp(&a.used_percent));
    models
}

fn model_family(model_id: &str) -> &'static str {
    let lower = model_id.to_ascii_lowercase();
    if lower.contains("opus") {
        "Opus"
    } else if lower.contains("sonnet") {
        "Sonnet"
    } else if lower.contains("haiku") {
        "Haiku"
    } else if lower.contains("fable") {
        "Fable"
    } else {
        "Other"
    }
}

fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn format_fetched_ms(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let age = now - secs;
    if age < 60 {
        "just now".into()
    } else if age < 3_600 {
        format!("{}m ago", age / 60)
    } else if age < 86_400 {
        format!("{}h ago", age / 3_600)
    } else {
        format!("{}d ago", age / 86_400)
    }
}

fn ms_to_iso(ms: u64) -> String {
    let secs = ms / 1000;
    let t = UNIX_EPOCH + Duration::from_secs(secs);
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => format!("{}Z", d.as_secs()),
        Err(_) => secs.to_string(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeJson {
    cached_usage_utilization: Option<CachedUsageUtilization>,
    oauth_account: Option<OauthAccount>,
    #[serde(default)]
    projects: BTreeMap<String, ProjectEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OauthAccount {
    plan_display_name: Option<String>,
    organization_rate_limit_tier: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedUsageUtilization {
    fetched_at_ms: Option<u64>,
    utilization: Option<UtilizationBlock>,
}

#[derive(Debug, Default, Deserialize)]
struct UtilizationBlock {
    five_hour: Option<UsageWindow>,
    seven_day: Option<UsageWindow>,
    seven_day_opus: Option<UsageWindow>,
    seven_day_sonnet: Option<UsageWindow>,
    seven_day_omelette: Option<UsageWindow>,
    extra_usage: Option<ExtraUsageLocal>,
    #[serde(default)]
    limits: Vec<LimitEntry>,
}

impl UtilizationBlock {
    fn into_windows(self) -> UsageWindows {
        UsageWindows {
            five_hour: self.five_hour.map(Into::into),
            seven_day: self.seven_day.map(Into::into),
            seven_day_opus: self.seven_day_opus.map(Into::into),
            seven_day_sonnet: self.seven_day_sonnet.map(Into::into),
            seven_day_omelette: self.seven_day_omelette.map(Into::into),
            extra: self.extra_usage.and_then(|e| e.into_credits()),
            limits: self
                .limits
                .into_iter()
                .map(|l| LimitRow {
                    kind: l.kind,
                    percent: l.percent,
                    percent_precise: l.percent_precise,
                    resets_at: l.resets_at,
                    model_display_name: l
                        .scope
                        .and_then(|s| s.model)
                        .and_then(|m| m.display_name),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct UsageWindow {
    utilization: Option<f64>,
    used_percentage: Option<f64>,
    percent: Option<f64>,
    resets_at: Option<String>,
}

impl From<UsageWindow> for Window {
    fn from(w: UsageWindow) -> Self {
        Window {
            utilization: w.utilization.or(w.used_percentage).or(w.percent),
            resets_at: w.resets_at,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ExtraUsageLocal {
    decimal_places: Option<u32>,
    is_enabled: Option<bool>,
    user_disabled: Option<bool>,
    spend_limit_reached: Option<bool>,
    utilization: Option<f64>,
    used_credits: Option<f64>,
    monthly_limit: Option<f64>,
    currency: Option<String>,
}

impl ExtraUsageLocal {
    fn into_credits(self) -> Option<ExtraCredits> {
        let used = self.used_credits?;
        Some(ExtraCredits {
            is_enabled: self.is_enabled,
            user_disabled: self.user_disabled.unwrap_or(false),
            spend_limit_reached: self.spend_limit_reached.unwrap_or(false),
            used_credits: used,
            monthly_limit: self.monthly_limit,
            decimal_places: self.decimal_places,
            utilization: self.utilization,
            currency: self.currency.unwrap_or_else(|| "USD".into()),
        })
    }
}

#[derive(Debug, Deserialize)]
struct LimitEntry {
    kind: Option<String>,
    percent: Option<u32>,
    percent_precise: Option<f64>,
    resets_at: Option<String>,
    scope: Option<LimitScope>,
}

#[derive(Debug, Deserialize)]
struct LimitScope {
    model: Option<LimitModel>,
}

#[derive(Debug, Deserialize)]
struct LimitModel {
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectEntry {
    last_model_usage: Option<BTreeMap<String, ModelCounters>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelCounters {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    #[serde(rename = "costUSD")]
    cost_usd: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::UsageProvider;

    #[test]
    fn reads_local_claude_json_when_present() {
        let path = match claude_json_path() {
            Ok(p) if p.exists() => p,
            _ => return,
        };
        let bundle = ClaudeLocalProvider.collect().expect("claude local collect");
        assert_eq!(bundle.provider.source, "claude");
        assert!(
            bundle.weekly_used_percent.is_some()
                || bundle.session_used_percent.is_some()
                || bundle.note.contains("past reset hidden"),
            "expected at least one plan window from {}",
            path.display()
        );
        eprintln!(
            "claude local ok tier={:?} mode={:?} session={:?} weekly={:?} extra={:?} detail={:?} models={:?}",
            bundle.account.tier,
            bundle.account.plan_mode,
            bundle.session_used_percent,
            bundle.weekly_used_percent,
            bundle.extra_used_percent,
            bundle.extra_detail,
            bundle
                .models
                .iter()
                .map(|m| format!("{}={}", m.name, m.used_percent))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn expired_cache_windows_are_hidden() {
        let now = parse_iso_to_unix("2026-12-07T12:00:00Z").unwrap();
        let mut windows = UsageWindows {
            five_hour: Some(Window {
                utilization: Some(100.0),
                resets_at: Some("2026-12-07T10:00:00+00:00".into()),
            }),
            seven_day: Some(Window {
                utilization: Some(40.0),
                resets_at: Some("2026-12-14T06:00:00.959678+00:00".into()),
            }),
            limits: vec![
                LimitRow {
                    kind: Some("session".into()),
                    percent: Some(100),
                    percent_precise: None,
                    resets_at: Some("2026-12-07T10:00:00Z".into()),
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_all".into()),
                    percent: Some(40),
                    percent_precise: None,
                    resets_at: Some("2026-12-14T06:00:00Z".into()),
                    model_display_name: None,
                },
            ],
            ..Default::default()
        };
        assert_eq!(drop_expired(&mut windows, now), 2);
        assert!(windows.five_hour.is_none());
        assert!(windows.seven_day.is_some());
        assert_eq!(windows.limits.len(), 1);
        assert_eq!(windows.limits[0].kind.as_deref(), Some("weekly_all"));
    }
}
