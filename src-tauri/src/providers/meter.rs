//! Shared shape for plans that report only a few percent meters (OpenCode Go,
//! Google AI through agy): rows in, one bundle out.

use super::timefmt::format_resets_in_unix;
use super::{
    AccountInfo, AccountMode, Confidence, IndividualTier, PlanMode, ProviderBundle, ProviderStatus,
    ProviderUsage, UsageLimit,
};

/// One meter row. `resets_at` is unix seconds; None when the tool names no reset.
pub fn limit(
    label: &str,
    used_percent: f64,
    resets_at: Option<i64>,
    window_secs: Option<i64>,
) -> UsageLimit {
    UsageLimit {
        label: label.into(),
        used_percent: used_percent.round().clamp(0.0, 100.0) as u32,
        resets_in: resets_at
            .map(format_resets_in_unix)
            .unwrap_or_else(|| "n/a".into()),
        detail: None,
        resets_at,
        window_secs,
    }
}

/// The meter closest to blocking the user; a tie keeps the earlier (shorter) row.
fn hero(limits: &[UsageLimit]) -> Option<String> {
    limits
        .iter()
        .fold(None::<&UsageLimit>, |best, l| match best {
            Some(b) if b.used_percent >= l.used_percent => Some(b),
            _ => Some(l),
        })
        .map(|l| l.label.clone())
}

pub struct Meters<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub symbol: &'a str,
    pub plan: &'a str,
    pub note: String,
    pub updated_at: Option<String>,
}

pub fn bundle(meta: Meters<'_>, limits: Vec<UsageLimit>) -> ProviderBundle {
    let confidence = if limits.is_empty() {
        Confidence::Unavailable
    } else {
        Confidence::High
    };
    ProviderBundle {
        provider: ProviderUsage {
            id: meta.id.into(),
            name: meta.name.into(),
            symbol: meta.symbol.into(),
            plan: meta.plan.into(),
            account_type: "Personal".into(),
            has_api: false,
            source: meta.id.into(),
            hero_label: hero(&limits),
            limits,
            confidence: confidence.clone(),
            note: meta.note.clone(),
            info: Vec::new(),
            fetched_at: None,
            status: ProviderStatus::Connected,
            resets: Vec::new(),
        },
        models: Vec::new(),
        account: AccountInfo {
            mode: AccountMode::Unknown,
            tier: IndividualTier::Unknown,
            plan_label: meta.plan.into(),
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
        note: meta.note,
        updated_at: meta.updated_at,
    }
}
