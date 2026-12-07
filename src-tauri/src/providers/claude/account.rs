//! Which Claude pockets are signed in on this machine.
//!
//! A person can have a personal plan (Free/Pro/Max/Ultra), a Team or Enterprise
//! org, and a Console API key at the same time. The plan pill is the
//! subscription name. The pocket pills are every shape we can see.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use crate::providers::{AccountMode, AccountPocket, IndividualTier};

#[derive(Debug, Clone, Default)]
pub struct AccountSignals {
    pub organization_type: Option<String>,
    pub plan_display_name: Option<String>,
    pub has_api: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedAccount {
    pub mode: AccountMode,
    pub tier: IndividualTier,
    pub plan_label: String,
    pub pockets: Vec<AccountPocket>,
    /// Ultra has no 5-hour window. Other plans keep it.
    pub no_session_plan: bool,
}

pub fn load_account_signals() -> AccountSignals {
    let mut signals = AccountSignals::default();
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return signals;
    };

    if let Ok(raw) = fs::read_to_string(home.join(".claude.json")) {
        if let Ok(root) = serde_json::from_str::<Value>(&raw) {
            signals.organization_type = json_str(&root, "/oauthAccount/organizationType");
            signals.plan_display_name = json_str(&root, "/oauthAccount/planDisplayName");
            let approved = root
                .pointer("/customApiKeyResponses/approved")
                .and_then(|v| v.as_array())
                .map(|items| !items.is_empty())
                .unwrap_or(false);
            if approved {
                signals.has_api = true;
            }
        }
    }

    let configs = home.join(".config").join("anthropic").join("configs");
    if configs
        .read_dir()
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .any(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
    {
        signals.has_api = true;
    }

    signals
}

pub fn resolve_account(
    subscription: &str,
    rate_tier: Option<&str>,
    signals: &AccountSignals,
) -> ResolvedAccount {
    let blob = format!(
        "{} {} {} {}",
        subscription.to_ascii_lowercase(),
        rate_tier.unwrap_or("").to_ascii_lowercase(),
        signals
            .organization_type
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase(),
        signals
            .plan_display_name
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase(),
    );

    let org_pocket = if blob.contains("enterprise") {
        AccountPocket::Enterprise
    } else if blob.contains("team") {
        AccountPocket::Team
    } else {
        AccountPocket::Individual
    };

    let plan_label = if blob.contains("ultra") || blob.contains("20x") {
        "Ultra"
    } else if matches!(org_pocket, AccountPocket::Enterprise) {
        "Enterprise"
    } else if matches!(org_pocket, AccountPocket::Team) {
        "Team"
    } else if blob.contains("max") {
        "Max"
    } else if blob.contains("pro") {
        "Pro"
    } else if blob.contains("free")
        || blob.contains("default_claude_ai")
        || blob.contains("default_claude")
    {
        "Free"
    } else if signals.has_api {
        "API"
    } else {
        "Individual"
    };

    let tier = match plan_label {
        "Free" => IndividualTier::Free,
        "Pro" => IndividualTier::Pro,
        "Max" => IndividualTier::Max,
        "Ultra" => IndividualTier::Ultra,
        _ => IndividualTier::Unknown,
    };

    let mut pockets = Vec::new();
    let has_org = !subscription.is_empty()
        || rate_tier.is_some()
        || signals.organization_type.is_some()
        || signals.plan_display_name.is_some();
    if has_org {
        pockets.push(org_pocket.clone());
    }
    if signals.has_api {
        pockets.push(AccountPocket::Api);
    }
    if pockets.is_empty() {
        pockets.push(AccountPocket::Individual);
    }

    let mode = pockets
        .iter()
        .find(|pocket| !matches!(pocket, AccountPocket::Api))
        .cloned()
        .map(|pocket| match pocket {
            AccountPocket::Individual => AccountMode::Individual,
            AccountPocket::Team => AccountMode::Team,
            AccountPocket::Enterprise => AccountMode::Enterprise,
            AccountPocket::Api => AccountMode::Api,
        })
        .unwrap_or(AccountMode::Api);

    ResolvedAccount {
        mode,
        tier,
        plan_label: plan_label.into(),
        pockets,
        no_session_plan: plan_label == "Ultra",
    }
}

fn json_str(root: &Value, pointer: &str) -> Option<String> {
    root.pointer(pointer)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultra_plus_api_is_two_pockets() {
        let signals = AccountSignals {
            organization_type: Some("claude_max".into()),
            plan_display_name: Some("Ultra".into()),
            has_api: true,
        };
        let account = resolve_account("max", Some("default_claude_max_20x"), &signals);
        assert_eq!(account.plan_label, "Ultra");
        assert_eq!(account.mode, AccountMode::Individual);
        assert!(account.no_session_plan);
        assert_eq!(
            account.pockets,
            vec![AccountPocket::Individual, AccountPocket::Api]
        );
    }

    #[test]
    fn max_5x_keeps_a_session_plan() {
        let account = resolve_account(
            "max",
            Some("default_claude_max_5x"),
            &AccountSignals::default(),
        );
        assert_eq!(account.plan_label, "Max");
        assert!(!account.no_session_plan);
        assert_eq!(account.pockets, vec![AccountPocket::Individual]);
    }

    #[test]
    fn team_and_enterprise_are_their_own_pockets() {
        let team = resolve_account("team", Some("default_claude_team"), &AccountSignals::default());
        assert_eq!(team.plan_label, "Team");
        assert_eq!(team.mode, AccountMode::Team);
        let enterprise = resolve_account(
            "",
            None,
            &AccountSignals {
                organization_type: Some("claude_enterprise".into()),
                plan_display_name: None,
                has_api: false,
            },
        );
        assert_eq!(enterprise.plan_label, "Enterprise");
        assert_eq!(enterprise.pockets, vec![AccountPocket::Enterprise]);
    }
}
