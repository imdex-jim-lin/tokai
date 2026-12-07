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
    updated_at: Option<String>,
) -> ProviderBundle {
    let plan_name = plan_info
        .pointer("/planInfo/planName")
        .and_then(|v| v.as_str());
    let plan = display_plan(membership, plan_name);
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
            resets_in: resets,
            detail: Some(detail),
        });
    }
    if let Some(limit) = grok_bot_weekly(grok_bot) {
        limits.push(limit);
    }

    let confidence = if limits.is_empty() {
        Confidence::Unavailable
    } else {
        Confidence::High
    };
    let note = if limits.is_empty() {
        "Cursor signed in, but this period has no usage figures.".into()
    } else {
        format!("Cursor {plan} usage for this billing period.")
    };

    ProviderBundle {
        provider: ProviderUsage {
            id: "cursor".into(),
            name: "Cursor".into(),
            symbol: "Cu".into(),
            plan: plan.clone(),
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

fn display_plan(membership: &str, plan_name: Option<&str>) -> String {
    let membership = membership.trim().to_ascii_lowercase();
    let from_api = plan_name.unwrap_or("").trim();
    let api_key = from_api.to_ascii_lowercase();
    if matches!(membership.as_str(), "enterprise" | "team" | "business")
        && (from_api.is_empty() || api_key == "pro" || api_key == "free")
    {
        return canonical(&membership);
    }
    if !api_key.is_empty() {
        return canonical(&api_key);
    }
    if membership.is_empty() {
        return "Cursor".into();
    }
    canonical(&membership)
}

fn canonical(key: &str) -> String {
    match key {
        "ultra" => "Ultra".into(),
        "pro" => "Pro".into(),
        "pro_plus" | "pro+" | "proplus" => "Pro+".into(),
        "free" | "hobby" | "free_trial" => "Free".into(),
        "team" | "business" => "Team".into(),
        "enterprise" => "Enterprise".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "Cursor".into(),
            }
        }
    }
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
    match value.get(key)? {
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
        let bundle = bundle_from_cursor("ultra", &plan, &period, &grok, None);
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
        let bundle = bundle_from_cursor("team", &plan, &period, &Value::Null, None);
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
}
