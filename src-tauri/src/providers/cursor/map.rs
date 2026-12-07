//! Map Cursor's current-period payload into provider limits.
//!
//! Included spend, Auto, and API are separate pools. On-demand is a third
//! wallet and stays off the included percent.

use serde_json::Value;

use crate::providers::timefmt::format_resets_in_unix_ms;
use crate::providers::{
    AccountInfo, AccountMode, Confidence, IndividualTier, PlanMode, ProviderBundle, ProviderUsage,
    UsageLimit,
};

pub fn bundle_from_cursor(
    membership: &str,
    plan_info: &Value,
    period: &Value,
    grok_bot: &Value,
    summary: &Value,
    updated_at: Option<String>,
) -> ProviderBundle {
    let plan_name = plan_info
        .pointer("/planInfo/planName")
        .and_then(|v| v.as_str());
    let summary_membership = summary
        .get("membershipType")
        .and_then(|v| v.as_str());
    let identity = resolve_cursor_account(membership, plan_name, summary_membership, period);
    let plan = identity.option.clone().unwrap_or_else(|| identity.account_type.clone());
    let usage = period.get("planUsage").unwrap_or(period);
    let cycle_end = json_i64(period, "billingCycleEnd")
        .or_else(|| json_i64(plan_info, "/planInfo/billingCycleEnd"));
    let resets = cycle_end
        .map(format_resets_in_unix_ms)
        .unwrap_or_else(|| "n/a".into());

    let mut limits = Vec::new();
    if let Some(percent) = json_percent(usage, "autoPercentUsed") {
        limits.push(UsageLimit {
            label: "Cursor models".into(),
            used_percent: percent,
            resets_in: resets.clone(),
            detail: None,
        });
    }
    if let Some(percent) = json_percent(usage, "apiPercentUsed") {
        limits.push(UsageLimit {
            label: "Other models".into(),
            used_percent: percent,
            resets_in: resets.clone(),
            detail: None,
        });
    }
    if let Some((percent, detail)) = on_demand(period.get("spendLimitUsage")) {
        limits.push(UsageLimit {
            label: "On-demand".into(),
            used_percent: percent,
            resets_in: resets.clone(),
            detail: Some(detail),
        });
    }
    if let Some(limit) = grok_bot_weekly(grok_bot) {
        limits.push(limit);
    }
    if !limits.iter().any(|limit| limit.label == "Cursor models" || limit.label == "Other models" || limit.label == "Requests") {
        limits.splice(0..0, summary_plan_limits(summary, &resets));
    }
    if !limits.iter().any(|limit| limit.label == "On-demand") {
        if let Some((percent, detail)) = summary_on_demand(summary) {
            let resets = resets_for(&limits);
            limits.push(UsageLimit {
                label: "On-demand".into(),
                used_percent: percent,
                resets_in: resets,
                detail: Some(detail),
            });
        }
    }

    let confidence = if limits.is_empty() {
        Confidence::Unavailable
    } else {
        Confidence::High
    };
    let seat = match &identity.option {
        Some(option) => format!("{} {option}", identity.account_type),
        None => identity.account_type.clone(),
    };
    let note = if limits.is_empty() {
        format!("Cursor {seat} is signed in, but this period has no usage figures.")
    } else {
        format!("Cursor {seat} usage for this billing period.")
    };

    ProviderBundle {
        provider: ProviderUsage {
            id: "cursor".into(),
            name: "Cursor".into(),
            symbol: "Cu".into(),
            plan: plan.clone(),
            account_type: identity.account_type,
            has_api: identity.has_api,
            source: "cursor".into(),
            limits,
            confidence: confidence.clone(),
        },
        models: Vec::new(),
        account: AccountInfo {
            mode: AccountMode::Unknown,
            tier: IndividualTier::Unknown,
            plan_label: plan,
            plan_mode: PlanMode::Unknown,
            plan_mode_note: String::new(),
            pockets: Vec::new(),
        },
        session_used_percent: None,
        session_resets_in: None,
        weekly_used_percent: None,
        weekly_resets_in: None,
        extra_used_percent: None,
        extra_detail: None,
        api_used_percent: None,
        api_detail: None,
        resets_in: None,
        reset_detail: None,
        confidence,
        note,
        updated_at,
    }
}

struct CursorIdentity {
    account_type: String,
    option: Option<String>,
    has_api: bool,
}

fn resolve_cursor_account(
    membership: &str,
    plan_name: Option<&str>,
    summary_membership: Option<&str>,
    period: &Value,
) -> CursorIdentity {
    let sources = [membership, plan_name.unwrap_or(""), summary_membership.unwrap_or("")];
    let words: Vec<String> = sources.iter().flat_map(|source| words_of(source)).collect();
    let has_api = words.iter().any(|word| is_api_word(word));
    let enterprise = words.iter().any(|word| word == "enterprise");
    let team = words.iter().any(|word| matches!(word.as_str(), "team" | "teams" | "business"))
        || period
            .pointer("/spendLimitUsage/limitType")
            .and_then(|v| v.as_str())
            .is_some_and(|kind| kind.eq_ignore_ascii_case("team"))
        || period
            .pointer("/spendLimitUsage/pooledLimit")
            .and_then(json_number)
            .unwrap_or(0.0)
            > 0.0;
    let account_type = if enterprise {
        "Enterprise"
    } else if team {
        "Team"
    } else if has_api && option_in(&words, false).is_none() {
        "API"
    } else {
        "Personal"
    };
    let option = match account_type {
        "Team" => option_in(&words, true),
        "Personal" => option_in(&words, false),
        _ => None,
    };
    CursorIdentity {
        account_type: account_type.into(),
        option,
        has_api: has_api && account_type != "API",
    }
}

fn is_api_word(word: &str) -> bool {
    word == "api" || word.ends_with("_api") || word.starts_with("api_")
}

fn option_in(words: &[String], team: bool) -> Option<String> {
    let order: &[&str] = if team {
        &["ultra", "super", "premium"]
    } else {
        &["ultra", "super", "premium", "plus", "pro_plus", "pro", "free"]
    };
    for key in order {
        if words.iter().any(|word| word == key) {
            return Some(option_label(key).into());
        }
    }
    None
}

fn option_label(key: &str) -> &'static str {
    match key {
        "ultra" => "Ultra",
        "super" => "Super",
        "premium" => "Premium",
        "plus" => "Plus",
        "pro_plus" => "Pro+",
        "pro" => "Pro",
        _ => "Free",
    }
}

fn words_of(source: &str) -> Vec<String> {
    source
        .to_ascii_lowercase()
        .replace("pro+", "pro_plus")
        .replace("supergrok", "super")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "hobby" | "free_trial" => "free".to_string(),
            other => other.to_string(),
        })
        .collect()
}

fn summary_plan_limits(summary: &Value, resets: &str) -> Vec<UsageLimit> {
    let Some(plan) = summary
        .pointer("/individualUsage/plan")
        .or_else(|| summary.pointer("/teamUsage/plan"))
    else {
        return Vec::new();
    };
    let mut limits = Vec::new();
    if let Some(percent) = json_percent(plan, "autoPercentUsed") {
        limits.push(UsageLimit {
            label: "Cursor models".into(),
            used_percent: percent,
            resets_in: resets.into(),
            detail: None,
        });
    }
    if let Some(percent) = json_percent(plan, "apiPercentUsed") {
        limits.push(UsageLimit {
            label: "Other models".into(),
            used_percent: percent,
            resets_in: resets.into(),
            detail: None,
        });
    }
    if limits.is_empty() {
        if let (Some(used), Some(limit)) = (json_f64(plan, "used"), json_f64(plan, "limit")) {
            if limit > 0.0 {
                limits.push(UsageLimit {
                    label: "Requests".into(),
                    used_percent: cap_percent(used / limit * 100.0),
                    resets_in: resets.into(),
                    detail: Some(format!("{used:.0} / {limit:.0}")),
                });
            }
        }
    }
    limits
}

fn summary_on_demand(summary: &Value) -> Option<(u32, String)> {
    let node = summary
        .pointer("/individualUsage/onDemand")
        .or_else(|| summary.pointer("/teamUsage/onDemand"))?;
    let limit = json_f64(node, "limit")?;
    if limit <= 0.0 {
        return None;
    }
    let used = json_f64(node, "used").unwrap_or(0.0);
    Some((
        cap_percent(used / limit * 100.0),
        format!("{} / {}", money(used), money(limit)),
    ))
}

fn resets_for(limits: &[UsageLimit]) -> String {
    limits
        .iter()
        .find(|limit| limit.resets_in != "n/a")
        .map(|limit| limit.resets_in.clone())
        .unwrap_or_else(|| "n/a".into())
}

fn grok_bot_weekly(sand: &Value) -> Option<UsageLimit> {
    if sand.is_null() {
        return None;
    }
    if sand.get("isUnified").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    if sand.get("includedLimitZero").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    if sand.get("hasNonZeroIncludedLimit").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let percent = json_percent(sand, "usagePercent")?;
    let resets = json_i64(sand, "nextResetTimestampUtc")
        .map(|raw| {
            let ms = if raw < 1_000_000_000_000 {
                raw.saturating_mul(1000)
            } else {
                raw
            };
            format_resets_in_unix_ms(ms)
        })
        .unwrap_or_else(|| "weekly".into());
    Some(UsageLimit {
        label: "Grok Bot weekly".into(),
        used_percent: percent,
        resets_in: resets,
        detail: None,
    })
}

fn on_demand(spend: Option<&Value>) -> Option<(u32, String)> {
    let spend = spend?;
    let (used_key, limit_key) = if json_f64(spend, "pooledLimit").unwrap_or(0.0) > 0.0 {
        ("pooledUsed", "pooledLimit")
    } else if json_f64(spend, "individualLimit").unwrap_or(0.0) > 0.0 {
        ("individualUsed", "individualLimit")
    } else {
        return None;
    };
    let limit = json_f64(spend, limit_key)?;
    if limit <= 0.0 {
        return None;
    }
    let used = json_f64(spend, used_key).unwrap_or(0.0);
    Some((cap_percent(used / limit * 100.0), format!("{} / {}", money(used), money(limit))))
}

fn json_percent(value: &Value, key: &str) -> Option<u32> {
    let number = json_f64(value, key)?;
    if !number.is_finite() {
        return None;
    }
    Some(cap_percent(number))
}

fn json_f64(value: &Value, key: &str) -> Option<f64> {
    json_number(value.get(key)?)
}

fn json_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn json_i64(value: &Value, pointer: &str) -> Option<i64> {
    let found = if pointer.starts_with('/') {
        value.pointer(pointer)
    } else {
        value.get(pointer)
    }?;
    match found {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|n| n as i64)),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn cap_percent(value: f64) -> u32 {
    value.round().clamp(0.0, 100.0) as u32
}

fn money(cents: f64) -> String {
    format!("${:.2}", cents / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ultra_period_keeps_pools_separate() {
        let plan = json!({"planInfo": {"planName": "Ultra", "billingCycleEnd": "1771077734000"}});
        let period = json!({
            "billingCycleEnd": "1771077734000",
            "planUsage": {
                "includedSpend": 23222,
                "limit": 40000,
                "totalPercentUsed": 15.48,
                "autoPercentUsed": 0,
                "apiPercentUsed": 46.444
            },
            "spendLimitUsage": {
                "individualLimit": 0,
                "individualUsed": 0
            }
        });
        let grok = json!({
            "usagePercent": 35,
            "nextResetTimestampUtc": "1771077734000",
            "isUnified": false,
            "hasNonZeroIncludedLimit": true
        });
        let bundle = bundle_from_cursor("ultra", &plan, &period, &grok, &Value::Null, None);
        assert_eq!(bundle.provider.account_type, "Personal");
        assert_eq!(bundle.provider.plan, "Ultra");
        assert_eq!(bundle.provider.limits.len(), 3);
        assert_eq!(bundle.provider.limits[0].label, "Cursor models");
        assert_eq!(bundle.provider.limits[0].used_percent, 0);
        assert_eq!(bundle.provider.limits[1].label, "Other models");
        assert_eq!(bundle.provider.limits[1].used_percent, 46);
        assert_eq!(bundle.provider.limits[2].label, "Grok Bot weekly");
        assert_eq!(bundle.provider.limits[2].used_percent, 35);
        assert!(bundle.session_used_percent.is_none());
        assert!(bundle.weekly_used_percent.is_none());
    }

    #[test]
    fn team_membership_wins_over_a_pro_plan_name() {
        let plan = json!({"planInfo": {"planName": "Pro"}});
        let period = json!({
            "planUsage": {"totalPercentUsed": 10, "limit": 2000, "includedSpend": 200},
            "spendLimitUsage": {"pooledLimit": 50000, "pooledUsed": 12500, "limitType": "team"}
        });
        let bundle = bundle_from_cursor("team", &plan, &period, &Value::Null, &Value::Null, None);
        assert_eq!(bundle.provider.account_type, "Team");
        assert_eq!(bundle.provider.plan, "Team");
        let on_demand = bundle
            .provider
            .limits
            .iter()
            .find(|limit| limit.label == "On-demand")
            .expect("pooled on-demand");
        assert_eq!(on_demand.used_percent, 25);
        assert_eq!(on_demand.detail.as_deref(), Some("$125.00 / $500.00"));
    }

    #[test]
    fn personal_options_cover_free_plus_premium_super_and_ultra() {
        for (membership, option) in [
            ("free", "Free"),
            ("plus", "Plus"),
            ("premium", "Premium"),
            ("super", "Super"),
            ("ultra", "Ultra"),
        ] {
            let plan = json!({"planInfo": {"planName": option}});
            let bundle = bundle_from_cursor(membership, &plan, &json!({}), &Value::Null, &Value::Null, None);
            assert_eq!(bundle.provider.account_type, "Personal");
            assert_eq!(bundle.provider.plan, option);
        }
    }

    #[test]
    fn team_keeps_premium_super_or_ultra() {
        let plan = json!({"planInfo": {"planName": "Ultra"}});
        let bundle = bundle_from_cursor("team", &plan, &json!({}), &Value::Null, &Value::Null, None);
        assert_eq!(bundle.provider.account_type, "Team");
        assert_eq!(bundle.provider.plan, "Ultra");

        let premium = bundle_from_cursor(
            "business",
            &json!({"planInfo": {"planName": "Premium"}}),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        assert_eq!(premium.provider.account_type, "Team");
        assert_eq!(premium.provider.plan, "Premium");
    }

    #[test]
    fn enterprise_ignores_a_pro_plan_name_and_reads_requests() {
        let summary = json!({
            "membershipType": "enterprise",
            "individualUsage": {
                "plan": {"used": 120, "limit": 500},
                "onDemand": {"used": 2500, "limit": 10000}
            }
        });
        let bundle = bundle_from_cursor(
            "pro",
            &json!({"planInfo": {"planName": "Pro"}}),
            &json!({}),
            &Value::Null,
            &summary,
            None,
        );
        assert_eq!(bundle.provider.account_type, "Enterprise");
        assert_eq!(bundle.provider.plan, "Enterprise");
        assert!(!bundle.provider.has_api);
        let requests = bundle
            .provider
            .limits
            .iter()
            .find(|limit| limit.label == "Requests")
            .expect("request meter");
        assert_eq!(requests.used_percent, 24);
        assert_eq!(requests.detail.as_deref(), Some("120 / 500"));
        let on_demand = bundle
            .provider
            .limits
            .iter()
            .find(|limit| limit.label == "On-demand")
            .expect("on-demand");
        assert_eq!(on_demand.detail.as_deref(), Some("$25.00 / $100.00"));
    }

    #[test]
    fn api_is_its_own_seat_or_a_second_pocket() {
        let only = bundle_from_cursor("api", &json!({}), &json!({}), &Value::Null, &Value::Null, None);
        assert_eq!(only.provider.account_type, "API");
        assert_eq!(only.provider.plan, "API");
        assert!(!only.provider.has_api);

        let alongside = bundle_from_cursor(
            "ultra",
            &json!({"planInfo": {"planName": "Ultra"}}),
            &json!({}),
            &Value::Null,
            &json!({"membershipType": "usage_api"}),
            None,
        );
        assert_eq!(alongside.provider.account_type, "Personal");
        assert_eq!(alongside.provider.plan, "Ultra");
        assert!(alongside.provider.has_api);
    }
}
