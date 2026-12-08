//! Provider adapters normalize into [`snapshot::UsageSnapshot`].
//!
//! Each provider can expose multiple sources (live API, local cache, measured
//! reconstruction). Prefer live reported data; fall back without inventing numbers.

mod agy;
mod claude;
mod codex;
mod cursor;
pub mod history;
mod jwt;
mod meter;
mod opencode;
pub(crate) mod paths;
pub mod reset_feed;
mod secrets;
mod snapshot;
mod timefmt;

pub use snapshot::*;

use std::fmt;

/// One provider's contribution before merge.
#[derive(Debug, Clone)]
pub struct ProviderBundle {
    pub provider: ProviderUsage,
    pub models: Vec<ModelUsage>,
    pub account: AccountInfo,
    pub session_used_percent: Option<u32>,
    pub session_resets_in: Option<String>,
    pub weekly_used_percent: Option<u32>,
    pub weekly_resets_in: Option<String>,
    pub extra_used_percent: Option<u32>,
    pub extra_detail: Option<String>,
    /// Console API spend against the included monthly credit. None until an Admin key can read it.
    pub api_used_percent: Option<u32>,
    pub api_detail: Option<String>,
    pub resets_in: Option<String>,
    pub reset_detail: Option<String>,
    pub confidence: Confidence,
    pub note: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ProviderError {
    Io(String),
    Parse(String),
    Missing(String),
    Auth(String),
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) | Self::Parse(m) | Self::Missing(m) | Self::Auth(m) => write!(f, "{m}"),
        }
    }
}

pub trait UsageProvider: Send + Sync {
    fn collect(&self) -> Result<ProviderBundle, ProviderError>;
}

/// Collect from every registered adapter and merge into one snapshot.
type Collected = Result<ProviderBundle, ProviderError>;

/// A provider as the panel orders it.
struct ProviderDef {
    source: &'static str,
    name: &'static str,
    symbol: &'static str,
    collect: fn() -> Collected,
}

const PROVIDER_COUNT: usize = 5;

const PROVIDERS: [ProviderDef; PROVIDER_COUNT] = [
    ProviderDef {
        source: "claude",
        name: "Claude Code",
        symbol: "*",
        collect: claude::collect_claude,
    },
    ProviderDef {
        source: "codex",
        name: "Codex",
        symbol: "Cx",
        collect: codex::collect_codex,
    },
    ProviderDef {
        source: "cursor",
        name: "Cursor",
        symbol: "Cu",
        collect: cursor::collect_cursor,
    },
    ProviderDef {
        source: "opencode",
        name: "OpenCode",
        symbol: "Oc",
        collect: opencode::collect_opencode,
    },
    ProviderDef {
        source: "agy",
        name: "Antigravity",
        symbol: "Ag",
        collect: agy::collect_agy,
    },
];

/// Collects every provider side by side, so the slowest one sets the refresh
/// time, not the sum. Each time one answers while others are still working,
/// `on_partial` gets the snapshot so far, with the rest listed in `pending`:
/// a first launch fills in tool by tool.
pub fn collect_usage_snapshot_with(on_partial: impl Fn(&UsageSnapshot)) -> UsageSnapshot {
    collect_all(
        PROVIDERS.map(|def| def.collect),
        COLLECT_DEADLINE,
        on_partial,
    )
}

/// The panel waits 60 s for a refresh; collection stops waiting before that.
const COLLECT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(50);

fn collect_all(
    collects: [fn() -> Collected; PROVIDER_COUNT],
    deadline: std::time::Duration,
    on_partial: impl Fn(&UsageSnapshot),
) -> UsageSnapshot {
    let mut results: [Option<Collected>; PROVIDER_COUNT] = Default::default();
    let (tx, rx) = std::sync::mpsc::channel::<(usize, Collected)>();
    for (index, collect) in collects.into_iter().enumerate() {
        let source = PROVIDERS[index].source;
        let tx = tx.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(collect)
                .unwrap_or_else(|_| Err(ProviderError::Io(format!("{source} collector panicked"))));
            let _ = tx.send((index, result));
        });
    }
    drop(tx);
    let start = std::time::Instant::now();
    while results.iter().any(Option::is_none) {
        let left = deadline.saturating_sub(start.elapsed());
        let Ok((index, result)) = rx.recv_timeout(left) else {
            break;
        };
        log_result(PROVIDERS[index].source, &result);
        results[index] = Some(result);
        if results.iter().any(Option::is_none) {
            on_partial(&merge_results(&results));
        }
    }
    // Tools still working at the deadline count as failed for this refresh;
    // their threads finish on their own and their answers are dropped.
    for (index, slot) in results.iter_mut().enumerate() {
        if slot.is_none() {
            let source = PROVIDERS[index].source;
            eprintln!("[tokai] provider {source} timed out");
            *slot = Some(Err(ProviderError::Io(format!(
                "{} did not answer in {} s",
                PROVIDERS[index].name,
                deadline.as_secs()
            ))));
        }
    }
    merge_results(&results)
}

fn log_result(source: &str, result: &Collected) {
    match result {
        Ok(bundle) => eprintln!(
            "[tokai] provider {source} ok plan={:?} type={:?} limits={} models={} confidence={:?}",
            bundle.provider.plan,
            bundle.provider.account_type,
            bundle.provider.limits.len(),
            bundle.models.len(),
            bundle.confidence
        ),
        Err(err) => eprintln!("[tokai] provider {source} failed: {err}"),
    }
}

/// One snapshot from the providers that have answered; the others are `pending`.
fn merge_results(results: &[Option<Collected>; PROVIDER_COUNT]) -> UsageSnapshot {
    let mut bundles = Vec::new();
    let mut notes = Vec::new();
    let mut pending = Vec::new();
    let mut worst = Confidence::High;
    let mut updated_at: Option<String> = None;
    let mut claude_error: Option<String> = None;

    for (def, result) in PROVIDERS.iter().zip(results) {
        let source = def.source;
        match result {
            None => pending.push(source.to_string()),
            Some(Ok(bundle)) => {
                worst = worse_confidence(worst, bundle.confidence.clone());
                // Claude's time wins; otherwise the first provider that has one.
                if updated_at.is_none() && bundle.updated_at.is_some() {
                    updated_at = bundle.updated_at.clone();
                }
                notes.push(bundle.note.clone());
                bundles.push(bundle.clone());
            }
            Some(Err(err)) => {
                notes.push(format!("{source} unavailable ({err})"));
                if source == "claude" {
                    claude_error = Some(err.to_string());
                }
                worst = worse_for(worst, err);
                bundles.push(unavailable_bundle(source, def.name, def.symbol, err));
            }
        }
    }

    let mut snapshot = merge_bundles(bundles, notes, worst, updated_at);
    snapshot.pending = pending;
    if let Some(err) = claude_error {
        snapshot.account.plan_mode_note = format!("Claude usage is not available. {err}");
    }
    snapshot
}

/// A provider that is not set up says nothing about data quality; only a real
/// failure lowers the snapshot's confidence.
fn worse_for(worst: Confidence, err: &ProviderError) -> Confidence {
    match err {
        ProviderError::Missing(_) => worst,
        _ => worse_confidence(worst, Confidence::Unavailable),
    }
}

/// Keeps a failed or missing provider visible with its reason instead of
/// dropping it. `Missing` means not set up; anything else is an error.
fn unavailable_bundle(id: &str, name: &str, symbol: &str, err: &ProviderError) -> ProviderBundle {
    let reason = err.to_string();
    let status = match err {
        ProviderError::Missing(_) => ProviderStatus::NotSetUp,
        _ => ProviderStatus::Error,
    };
    ProviderBundle {
        provider: ProviderUsage {
            id: id.into(),
            name: name.into(),
            symbol: symbol.into(),
            plan: "Unavailable".into(),
            account_type: String::new(),
            has_api: false,
            source: id.into(),
            limits: Vec::new(),
            confidence: Confidence::Unavailable,
            note: reason.clone(),
            hero_label: None,
            info: Vec::new(),
            fetched_at: None,
            status,
            resets: Vec::new(),
        },
        models: Vec::new(),
        account: AccountInfo {
            mode: AccountMode::Unknown,
            tier: IndividualTier::Unknown,
            plan_label: String::new(),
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
        confidence: Confidence::Unavailable,
        note: reason,
        updated_at: None,
    }
}

fn worse_confidence(a: Confidence, b: Confidence) -> Confidence {
    use Confidence::*;
    let rank = |c: &Confidence| match c {
        High => 0,
        Medium => 1,
        Low => 2,
        Unavailable => 3,
    };
    if rank(&b) > rank(&a) {
        b
    } else {
        a
    }
}

fn merge_bundles(
    bundles: Vec<ProviderBundle>,
    notes: Vec<String>,
    confidence: Confidence,
    updated_at: Option<String>,
) -> UsageSnapshot {
    let mut providers = Vec::new();
    let mut models = Vec::new();
    let mut sources = Vec::new();

    let mut account = AccountInfo {
        mode: AccountMode::Unknown,
        tier: IndividualTier::Unknown,
        plan_label: "Unknown".into(),
        plan_mode: PlanMode::Unknown,
        plan_mode_note: "No account data yet".into(),
        pockets: Vec::new(),
    };
    let mut session: Option<u32> = None;
    let mut session_resets: Option<String> = None;
    let mut weekly = 0_u32;
    let mut weekly_resets = "n/a".to_string();
    let mut have_weekly = false;
    let mut extra: Option<u32> = None;
    let mut extra_detail: Option<String> = None;
    let mut api_used: Option<u32> = None;
    let mut api_detail: Option<String> = None;
    let mut resets_in = "n/a".to_string();
    let mut reset_detail = "No provider windows yet".to_string();

    for mut bundle in bundles {
        if bundle.provider.note.is_empty() {
            bundle.provider.note = bundle.note.clone();
        }
        // updated_at is "<unix secs>Z" from every adapter.
        bundle.provider.fetched_at = bundle
            .updated_at
            .as_deref()
            .and_then(|at| at.trim_end_matches('Z').parse::<i64>().ok());
        // Claude owns the shared hero. Codex and Cursor stay on their
        // own provider limits so a second plan cannot overwrite those percents.
        let drives_hero = bundle.provider.source == "claude";
        if drives_hero {
            account = bundle.account.clone();
            if bundle.session_used_percent.is_some() {
                session = bundle.session_used_percent;
                session_resets = bundle.session_resets_in.clone();
            }
            if let Some(v) = bundle.weekly_used_percent {
                weekly = v;
                have_weekly = true;
            }
            if let Some(r) = bundle.weekly_resets_in {
                weekly_resets = r;
            }
            if bundle.extra_used_percent.is_some() {
                extra = bundle.extra_used_percent;
                extra_detail = bundle.extra_detail.clone();
            }
            if bundle.api_detail.is_some() {
                api_used = bundle.api_used_percent;
                api_detail = bundle.api_detail.clone();
            }
            if let Some(r) = bundle.resets_in {
                resets_in = r;
            }
            if let Some(d) = bundle.reset_detail {
                reset_detail = d;
            }
        }

        let source_id = bundle.provider.source.clone();
        let name = bundle.provider.name.clone();
        providers.push(bundle.provider);
        models.extend(bundle.models);
        sources.push(SourceSlice {
            id: source_id,
            name,
            percent: 0,
            color_var: "--tokai-warn".into(),
        });
    }

    let model_total: u32 = models.iter().map(|m| m.used_percent).sum::<u32>().max(1);
    for source in &mut sources {
        let share: u32 = models
            .iter()
            .filter(|m| m.source == source.id)
            .map(|m| m.used_percent)
            .sum();
        source.percent = ((share as u64 * 100) / model_total as u64) as u32;
    }

    if !have_weekly {
        weekly = 0;
    }

    // Hero shows the live constraint, never a blended total of separate wallets.
    // 1. On credits: Extra Credits.
    // 2. Weekly spent while the session is not: weekly is what blocks the user.
    // 3. A session window: Current Session.
    // 4. Else the fuller of weekly vs the hottest per-model weekly cap.
    let hottest_model = models
        .iter()
        .filter(|m| m.source == "claude")
        .max_by_key(|m| m.used_percent);
    let weekly_hero = || {
        (
            "Weekly · all models".to_string(),
            weekly,
            weekly_resets.clone(),
            0,
        )
    };
    let session_full = session.is_some_and(|s| s >= 100);
    let (primary_label, primary_used, primary_resets, daily_alias) =
        if let (PlanMode::OnCredits, Some(p)) = (&account.plan_mode, extra) {
            (
                "Extra Credits".to_string(),
                p.min(100),
                "monthly".to_string(),
                0,
            )
        } else if have_weekly && weekly >= 100 && !session_full {
            weekly_hero()
        } else if let Some(s) = session {
            (
                "Current Session".to_string(),
                s,
                session_resets.clone().unwrap_or_else(|| resets_in.clone()),
                s,
            )
        } else if let Some(model) =
            hottest_model.filter(|m| !have_weekly || m.used_percent > weekly)
        {
            (
                format!("{} weekly", model.name),
                model.used_percent,
                weekly_resets.clone(),
                0,
            )
        } else {
            weekly_hero()
        };

    UsageSnapshot {
        pending: Vec::new(),
        updated_at: updated_at.unwrap_or_else(chrono_now_iso),
        account,
        kpis: PanelKpis {
            primary_label,
            primary_used_percent: primary_used,
            primary_resets_in: primary_resets,
            session_used_percent: session,
            session_resets_in: session_resets,
            weekly_used_percent: weekly,
            weekly_resets_in: weekly_resets,
            extra_used_percent: extra,
            extra_detail,
            api_used_percent: api_used,
            api_detail,
            resets_in,
            reset_detail,
            burn_rate_label: "n/a".into(),
            burn_rate_detail: "Burn rate needs history".into(),
            daily_used_percent: daily_alias,
        },
        models,
        providers,
        sources,
        trend: Vec::new(),
        heatmap: Vec::new(),
        confidence,
        confidence_note: if notes.is_empty() {
            "No providers collected".into()
        } else {
            notes.join(" · ")
        },
        trend_delta_label: "n/a".into(),
    }
}

fn chrono_now_iso() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// Tokai's own cache folder, for app state outside the providers.
pub(crate) fn tokai_cache_dir() -> Option<std::path::PathBuf> {
    paths::tokai_cache()
}

/// Tests that read this machine's real sign-ins and call the providers run only
/// with `TOKAI_LIVE_TESTS=1`, so a plain `cargo test` never touches anyone's accounts.
#[cfg(test)]
pub(crate) fn live_tests_enabled() -> bool {
    std::env::var("TOKAI_LIVE_TESTS").is_ok_and(|v| v == "1")
}

#[cfg(test)]
mod read_only_tests {
    /// Tokai must never write another tool's sign-in: rotating or rewriting a
    /// token can sign that tool out. Guard against it coming back.
    #[test]
    fn no_adapter_writes_or_refreshes_credentials() {
        let sources = [
            include_str!("claude/oauth.rs"),
            include_str!("claude/local.rs"),
            include_str!("claude/account.rs"),
            include_str!("codex/mod.rs"),
            include_str!("cursor/mod.rs"),
            include_str!("cursor/safe_storage.rs"),
            include_str!("opencode/mod.rs"),
            include_str!("agy/mod.rs"),
        ];
        for source in sources {
            let code: String = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for banned in [
                "grant_type",
                "refresh_token\":",
                "set_password",
                "delete_credential",
            ] {
                assert!(!code.contains(banned), "found {banned:?} in an adapter");
            }
        }
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    #[test]
    fn missing_means_not_set_up_and_never_lowers_confidence() {
        let missing = ProviderError::Missing("Install Cursor and sign in.".into());
        let bundle = unavailable_bundle("cursor", "Cursor", "Cu", &missing);
        assert_eq!(bundle.provider.status, ProviderStatus::NotSetUp);
        assert_eq!(bundle.provider.note, "Install Cursor and sign in.");
        assert_eq!(worse_for(Confidence::High, &missing), Confidence::High);

        let expired = ProviderError::Auth("Codex sign-in expired.".into());
        let bundle = unavailable_bundle("codex", "Codex", "Cx", &expired);
        assert_eq!(bundle.provider.status, ProviderStatus::Error);
        assert_eq!(
            worse_for(Confidence::High, &expired),
            Confidence::Unavailable
        );
    }

    #[test]
    fn a_failed_claude_keeps_its_place_and_reason() {
        let err = ProviderError::Missing("Install Claude Code, then run claude /login.".into());
        let snap = merge_bundles(
            vec![unavailable_bundle("claude", "Claude Code", "*", &err)],
            vec![],
            Confidence::High,
            None,
        );
        let claude = snap
            .providers
            .iter()
            .find(|p| p.source == "claude")
            .expect("claude stub");
        assert_eq!(claude.status, ProviderStatus::NotSetUp);
        assert!(claude.limits.is_empty());
    }
}

#[cfg(test)]
mod partial_tests {
    use super::*;

    #[test]
    fn a_partial_snapshot_lists_the_providers_still_working() {
        let missing = ProviderError::Missing("Install Codex, then run codex login.".into());
        let results: [Option<Collected>; PROVIDER_COUNT] =
            [None, Some(Err(missing)), None, None, None];
        let snap = merge_results(&results);
        assert_eq!(
            snap.pending,
            vec![
                "claude".to_string(),
                "cursor".to_string(),
                "opencode".to_string(),
                "agy".to_string()
            ]
        );
        assert_eq!(snap.providers.len(), 1);
        assert_eq!(snap.providers[0].status, ProviderStatus::NotSetUp);
    }

    #[test]
    fn one_slow_tool_cannot_hold_the_refresh_past_the_deadline() {
        fn quick() -> Collected {
            Err(ProviderError::Missing("not here".into()))
        }
        fn slow() -> Collected {
            std::thread::sleep(std::time::Duration::from_secs(5));
            Err(ProviderError::Missing("not here".into()))
        }
        let start = std::time::Instant::now();
        let snap = collect_all(
            [quick, quick, quick, quick, slow],
            std::time::Duration::from_millis(300),
            |_| {},
        );
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "waited {:?}",
            start.elapsed()
        );
        assert!(snap.pending.is_empty());
        let agy = snap.providers.iter().find(|p| p.source == "agy").unwrap();
        assert_eq!(agy.status, ProviderStatus::Error);
    }

    #[test]
    fn a_complete_snapshot_has_nothing_pending() {
        let err = ProviderError::Missing("not here".into());
        let results: [Option<Collected>; PROVIDER_COUNT] =
            std::array::from_fn(|_| Some(Err(err.clone())));
        let snap = merge_results(&results);
        assert!(snap.pending.is_empty());
        assert_eq!(snap.providers.len(), PROVIDER_COUNT);
        assert!(snap
            .account
            .plan_mode_note
            .starts_with("Claude usage is not available."));
    }
}

#[cfg(test)]
mod snapshot_ipc_tests {
    #[test]
    fn live_snapshot_serializes_for_ipc() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        let snap = super::collect_usage_snapshot_with(|_| {});
        let json = serde_json::to_string(&snap).expect("snapshot serializes");
        eprintln!(
            "snapshot json bytes={} providers={}",
            json.len(),
            snap.providers.len()
        );
        eprintln!("account note: {}", snap.account.plan_mode_note);
        for p in &snap.providers {
            eprintln!(
                "provider {} status={:?} type={:?} plan={:?} conf={:?} limits={} info={} note={:?}",
                p.source,
                p.status,
                p.account_type,
                p.plan,
                p.confidence,
                p.limits.len(),
                p.info.len(),
                p.note
            );
        }
    }
}
