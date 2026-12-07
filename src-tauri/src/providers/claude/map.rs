//! Shared Claude usage mapping, aligned with Claude Monitor's
//! `mapApiUsageToStoredShape` / `mapLimitsArray` / `mapExtraUsage`.
//!
//! Prefer the `limits` array (what claude.ai/settings/usage renders), fall back
//! to legacy flat buckets (`five_hour`, `seven_day`, …). Fable has no flat
//! bucket; it only appears as `weekly_scoped`. Extra credits are minor units
//! (cents).

use crate::providers::claude::account::{resolve_account, AccountSignals};
use crate::providers::timefmt::format_resets_in;
use crate::providers::{
    AccountInfo, Confidence, ModelUsage, PlanMode, ProviderBundle, ProviderUsage, UsageLimit,
};

#[derive(Debug, Clone, Default)]
pub struct UsageWindows {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub seven_day_opus: Option<Window>,
    pub seven_day_sonnet: Option<Window>,
    pub seven_day_omelette: Option<Window>,
    pub extra: Option<ExtraCredits>,
    pub limits: Vec<LimitRow>,
}

#[derive(Debug, Clone)]
pub struct Window {
    pub utilization: Option<f64>,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExtraCredits {
    /// Present on the API; display currently keys off monthly_limit > 0.
    #[allow(dead_code)]
    pub is_enabled: bool,
    pub used_credits: f64,
    pub monthly_limit: f64,
    pub utilization: Option<f64>,
    pub currency: String,
}

#[derive(Debug, Clone)]
pub struct LimitRow {
    pub kind: Option<String>,
    pub percent: Option<u32>,
    pub percent_precise: Option<f64>,
    pub resets_at: Option<String>,
    pub model_display_name: Option<String>,
}

#[derive(Debug, Clone)]
struct Bucket {
    utilization: f64,
    resets_at: Option<String>,
}

pub fn bundle_from_windows(
    windows: UsageWindows,
    subscription: &str,
    rate_tier: Option<&str>,
    signals: &AccountSignals,
    note: &str,
    updated_at: Option<String>,
) -> ProviderBundle {
    let scoped = map_limits_array(&windows.limits);
    let identity = resolve_account(subscription, rate_tier, signals);
    let no_session = identity.no_session_plan
        && !windows.limits.is_empty()
        && !windows
            .limits
            .iter()
            .any(|limit| limit.kind.as_deref() == Some("session"));

    let session_bucket = if no_session {
        None
    } else {
        pick_bucket(scoped.session.as_ref(), windows.five_hour.as_ref())
    };
    let weekly_bucket = pick_bucket(scoped.weekly.as_ref(), windows.seven_day.as_ref());
    let opus_bucket = pick_bucket(scoped.opus.as_ref(), windows.seven_day_opus.as_ref());
    let sonnet_bucket = pick_bucket(scoped.sonnet.as_ref(), windows.seven_day_sonnet.as_ref());
    let fable_bucket = scoped.fable.clone();
    let design_bucket = pick_bucket(None, windows.seven_day_omelette.as_ref());

    let session = session_bucket.as_ref().map(|b| normalize_pct(b.utilization));
    let weekly = weekly_bucket.as_ref().map(|b| normalize_pct(b.utilization));
    let session_reset = session_bucket
        .as_ref()
        .and_then(|b| b.resets_at.as_deref());
    let weekly_reset = weekly_bucket
        .as_ref()
        .and_then(|b| b.resets_at.as_deref());

    let has_session = session.is_some();
    let tier = identity.tier.clone();
    let plan_label = identity.plan_label.clone();

    let (extra_pct, extra_detail, credits_offered) = map_extra(windows.extra.as_ref());

    let plan_mode = resolve_plan_mode(session, weekly, credits_offered);
    let mut plan_mode_note = match plan_mode {
        PlanMode::OnCredits => {
            let when = weekly_reset
                .map(format_resets_in)
                .unwrap_or_else(|| "the weekly reset".into());
            format!("Limit hit. Using usage credits until week resets ({when}).")
        }
        PlanMode::LimitHit => "Plan limit reached.".into(),
        PlanMode::OnPlan => format!("{plan_label} plan"),
        PlanMode::Unknown => "No usage windows yet.".into(),
    };
    if plan_label == "Free" && session.is_none() && weekly.is_none() {
        plan_mode_note =
            "Usage page is empty on Free. Limits show up on the next reply.".into();
    }
    let has_api = identity
        .pockets
        .iter()
        .any(|pocket| matches!(pocket, crate::providers::AccountPocket::Api));
    let api_detail = api_meter_detail(&plan_label, has_api);

    let primary_reset = if has_session {
        session_reset.or(weekly_reset)
    } else {
        weekly_reset.or(session_reset)
    };
    let resets_in = primary_reset
        .map(format_resets_in)
        .unwrap_or_else(|| "unknown".into());
    let reset_detail = primary_reset
        .map(|s| s.to_string())
        .unwrap_or_else(|| "No reset timestamp from usage API".into());

    let mut limits = Vec::new();
    if let Some(p) = session {
        limits.push(UsageLimit {
            label: "Current Session".into(),
            used_percent: p,
            resets_in: session_reset
                .map(format_resets_in)
                .unwrap_or_else(|| "unknown".into()),
            detail: None,
        });
    }
    if let Some(p) = weekly {
        limits.push(UsageLimit {
            label: "Weekly · all models".into(),
            used_percent: p,
            resets_in: weekly_reset
                .map(format_resets_in)
                .unwrap_or_else(|| "unknown".into()),
            detail: None,
        });
    }
    if let Some(p) = extra_pct {
        limits.push(UsageLimit {
            label: "Extra Credits".into(),
            used_percent: p.min(100),
            resets_in: "monthly".into(),
            detail: None,
        });
    }

    let mut models = Vec::new();
    push_model(
        &mut models,
        "Fable",
        fable_bucket.as_ref().map(|b| normalize_pct(b.utilization)),
    );
    push_model(
        &mut models,
        "Opus",
        opus_bucket.as_ref().map(|b| normalize_pct(b.utilization)),
    );
    push_model(
        &mut models,
        "Sonnet",
        sonnet_bucket.as_ref().map(|b| normalize_pct(b.utilization)),
    );
    push_model(
        &mut models,
        "Design",
        design_bucket.as_ref().map(|b| normalize_pct(b.utilization)),
    );

    ProviderBundle {
        provider: ProviderUsage {
            id: "claude-code".into(),
            name: "Claude Code".into(),
            symbol: "*".into(),
            plan: plan_label.clone(),
            account_type: String::new(),
            has_api: false,
            source: "claude".into(),
            limits,
            confidence: Confidence::High,
        },
        models,
        account: AccountInfo {
            mode: identity.mode,
            tier,
            plan_label,
            plan_mode,
            plan_mode_note,
            pockets: identity.pockets,
        },
        session_used_percent: session,
        session_resets_in: session_reset.map(format_resets_in),
        weekly_used_percent: weekly,
        weekly_resets_in: weekly_reset.map(format_resets_in),
        extra_used_percent: extra_pct,
        extra_detail,
        api_used_percent: None,
        api_detail,
        resets_in: Some(resets_in),
        reset_detail: Some(reset_detail),
        confidence: Confidence::High,
        note: note.into(),
        updated_at,
    }
}

#[derive(Default)]
struct ScopedBuckets {
    session: Option<Bucket>,
    weekly: Option<Bucket>,
    fable: Option<Bucket>,
    opus: Option<Bucket>,
    sonnet: Option<Bucket>,
}

/// Mirrors Claude Monitor `mapLimitsArray`.
fn map_limits_array(limits: &[LimitRow]) -> ScopedBuckets {
    let mut out = ScopedBuckets::default();
    for limit in limits {
        // Claude Monitor uses `limit.percent` (integer) as utilization; precise
        // is only a fallback when percent is absent.
        let utilization = limit
            .percent
            .map(|p| p as f64)
            .or(limit.percent_precise);
        let Some(utilization) = utilization else {
            continue;
        };
        let entry = Bucket {
            utilization,
            resets_at: limit.resets_at.clone(),
        };
        match limit.kind.as_deref() {
            Some("session") => out.session = Some(entry),
            Some("weekly_all") => out.weekly = Some(entry),
            Some("weekly_scoped") => {
                let model = limit
                    .model_display_name
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if model.contains("fable") {
                    out.fable = Some(entry);
                } else if model.contains("opus") {
                    out.opus = Some(entry);
                } else if model.contains("sonnet") {
                    out.sonnet = Some(entry);
                }
            }
            _ => {}
        }
    }
    out
}

/// Prefer limits-array entry; fall back to legacy flat bucket.
fn pick_bucket(scoped: Option<&Bucket>, flat: Option<&Window>) -> Option<Bucket> {
    if let Some(b) = scoped {
        return Some(b.clone());
    }
    flat.and_then(|w| {
        let utilization = w.utilization?;
        Some(Bucket {
            utilization,
            resets_at: w.resets_at.clone(),
        })
    })
}

/// Mirrors Claude Monitor `mapExtraUsage`: amounts are minor units (cents).
fn map_extra(extra: Option<&ExtraCredits>) -> (Option<u32>, Option<String>, bool) {
    let Some(extra) = extra else {
        return (None, None, false);
    };
    if !(extra.monthly_limit > 0.0) {
        return (None, None, false);
    }
    let used_major = extra.used_credits / 100.0;
    let limit_major = extra.monthly_limit / 100.0;
    let raw_pct = extra
        .utilization
        .unwrap_or_else(|| (extra.used_credits / extra.monthly_limit) * 100.0);
    let pct = raw_pct.round().clamp(0.0, 9999.0) as u32;
    let currency = if extra.currency.is_empty() {
        "USD"
    } else {
        extra.currency.as_str()
    };
    let detail = Some(format!(
        "{} / {}",
        format_money(used_major, currency),
        format_money(limit_major, currency)
    ));
    (Some(pct), detail, true)
}

fn format_money(major: f64, currency: &str) -> String {
    match currency {
        "EUR" => format!("€{major:.2}"),
        "USD" => format!("${major:.2}"),
        other => format!("{major:.2} {other}"),
    }
}

fn normalize_pct(value: f64) -> u32 {
    value.round().clamp(0.0, 100.0) as u32
}

fn push_model(models: &mut Vec<ModelUsage>, name: &str, percent: Option<u32>) {
    let Some(percent) = percent else {
        return;
    };
    models.push(ModelUsage {
        id: format!("claude-{}", name.to_ascii_lowercase()),
        name: name.into(),
        source: "claude".into(),
        used_percent: percent,
        tokens_label: "plan".into(),
        remaining_percent: 100u32.saturating_sub(percent),
    });
}

/// Included Console credit is a known plan fact. Live spend needs the Cost
/// Analytics API, which an individual claude.ai login cannot call.
fn api_meter_detail(plan_label: &str, has_api: bool) -> Option<String> {
    if !has_api {
        return None;
    }
    let included = match plan_label {
        "Ultra" => Some(200),
        "Max" => Some(100),
        _ => None,
    };
    Some(match included {
        Some(usd) => format!("${usd} included this month"),
        None => "Console spend is separate from the plan".into(),
    })
}

fn resolve_plan_mode(
    session: Option<u32>,
    weekly: Option<u32>,
    credits_offered: bool,
) -> PlanMode {
    let exhausted = session.unwrap_or(0) >= 100 || weekly.unwrap_or(0) >= 100;
    if exhausted && credits_offered {
        PlanMode::OnCredits
    } else if exhausted {
        PlanMode::LimitHit
    } else if session.is_some() || weekly.is_some() {
        PlanMode::OnPlan
    } else {
        PlanMode::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::IndividualTier;

    fn sample_ultra_on_credits() -> UsageWindows {
        UsageWindows {
            five_hour: None,
            seven_day: Some(Window {
                utilization: Some(100.0),
                resets_at: Some("2026-12-07T06:00:00Z".into()),
            }),
            seven_day_opus: None,
            seven_day_sonnet: None,
            seven_day_omelette: None,
            extra: Some(ExtraCredits {
                is_enabled: true,
                used_credits: 30881.0,
                monthly_limit: 40000.0,
                utilization: Some(77.2025),
                currency: "USD".into(),
            }),
            limits: vec![
                LimitRow {
                    kind: Some("weekly_all".into()),
                    percent: Some(100),
                    percent_precise: Some(100.0),
                    resets_at: Some("2026-12-07T06:00:00Z".into()),
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_scoped".into()),
                    percent: Some(57),
                    percent_precise: Some(56.3),
                    resets_at: Some("2026-12-07T05:59:59Z".into()),
                    model_display_name: Some("Fable".into()),
                },
            ],
        }
    }

    #[test]
    fn prefers_limits_array_and_maps_fable_and_cents() {
        let bundle = bundle_from_windows(
            sample_ultra_on_credits(),
            "max",
            Some("default_claude_max_20x"),
            &AccountSignals {
                organization_type: Some("claude_max".into()),
                plan_display_name: Some("Ultra".into()),
                has_api: true,
            },
            "test",
            None,
        );
        assert_eq!(bundle.account.tier, IndividualTier::Ultra);
        assert_eq!(bundle.account.plan_mode, PlanMode::OnCredits);
        assert_eq!(bundle.session_used_percent, None);
        assert_eq!(bundle.weekly_used_percent, Some(100));
        assert_eq!(bundle.extra_used_percent, Some(77));
        assert_eq!(
            bundle.extra_detail.as_deref(),
            Some("$308.81 / $400.00")
        );
        assert_eq!(bundle.models.len(), 1);
        assert_eq!(bundle.models[0].name, "Fable");
        assert_eq!(bundle.models[0].used_percent, 57);
        assert_eq!(
            bundle.account.pockets,
            vec![
                crate::providers::AccountPocket::Individual,
                crate::providers::AccountPocket::Api
            ]
        );
    }

    #[test]
    fn max_plan_keeps_session_from_limits() {
        let windows = UsageWindows {
            five_hour: Some(Window {
                utilization: Some(10.0),
                resets_at: Some("2026-12-06T12:00:00Z".into()),
            }),
            seven_day: Some(Window {
                utilization: Some(50.0),
                resets_at: None,
            }),
            seven_day_opus: None,
            seven_day_sonnet: None,
            seven_day_omelette: None,
            extra: Some(ExtraCredits {
                is_enabled: true,
                used_credits: 62.0,
                monthly_limit: 100.0,
                utilization: None,
                currency: "EUR".into(),
            }),
            limits: vec![
                LimitRow {
                    kind: Some("session".into()),
                    percent: Some(34),
                    percent_precise: Some(34.2),
                    resets_at: Some("2026-12-06T14:00:00Z".into()),
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_all".into()),
                    percent: Some(64),
                    percent_precise: Some(64.0),
                    resets_at: None,
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_scoped".into()),
                    percent: Some(46),
                    percent_precise: Some(46.0),
                    resets_at: None,
                    model_display_name: Some("Fable".into()),
                },
            ],
        };
        let bundle = bundle_from_windows(
            windows,
            "max",
            Some("default_claude_max_5x"),
            &AccountSignals::default(),
            "test",
            None,
        );
        assert_eq!(bundle.account.tier, IndividualTier::Max);
        assert_eq!(bundle.session_used_percent, Some(34));
        assert_eq!(bundle.weekly_used_percent, Some(64));
        assert_eq!(bundle.extra_used_percent, Some(62));
        assert_eq!(bundle.extra_detail.as_deref(), Some("€0.62 / €1.00"));
        assert_eq!(bundle.models[0].used_percent, 46);
    }
}
