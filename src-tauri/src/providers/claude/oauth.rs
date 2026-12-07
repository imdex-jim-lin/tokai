//! Claude Code live usage via Anthropic's OAuth usage endpoint.
//!
//! Same path Claude Code's `/usage` screen uses:
//! `GET https://api.anthropic.com/api/oauth/usage`
//! with the bearer token from `~/.claude/.credentials.json`.
//!
//! Mapping matches Claude Monitor's org `/usage` parser (prefer `limits[]`,
//! Fable from `weekly_scoped`, credits in minor units).

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use crate::providers::claude::account::load_account_signals;
use crate::providers::claude::map::{
    bundle_from_windows, ExtraCredits, LimitRow, UsageWindows, Window,
};
use crate::providers::timefmt::{
    format_resets_in_unix, now_unix_ms, parse_iso_to_unix,
};
use crate::providers::{Confidence, InfoRow, ProviderBundle, ProviderError, UsageProvider};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const TOKEN_URL: &str = "https://console.anthropic.com/v1/oauth/token";
const OAUTH_BETA: &str = "oauth-2025-04-20";
/// Public Claude Code OAuth client id (used by the CLI itself).
const OAUTH_CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const USER_AGENT: &str = "claude-code/2.1.337";

#[derive(Debug, Default)]
pub struct ClaudeOauthProvider;

impl UsageProvider for ClaudeOauthProvider {
    fn id(&self) -> &'static str {
        "claude-oauth"
    }

    fn collect(&self) -> Result<ProviderBundle, ProviderError> {
        let cred_path = credentials_path()?;
        let mut root: Value = read_json(&cred_path)?;
        let refreshed = {
            let oauth = root.get_mut("claudeAiOauth").ok_or_else(|| {
                ProviderError::Missing("claudeAiOauth missing (API key mode?)".into())
            })?;
            ensure_fresh_access_token(oauth)?
        };
        if refreshed {
            write_credentials_atomic(&cred_path, &root)?;
        }

        let access = oauth_string(&root, "accessToken")?;
        let subscription = root
            .pointer("/claudeAiOauth/subscriptionType")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let rate_tier = root
            .pointer("/claudeAiOauth/rateLimitTier")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let account = root
            .pointer("/claudeAiOauth/accountUuid")
            .or_else(|| root.pointer("/claudeAiOauth/organizationUuid"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let (raw, fetched_ms) = match live_or_cached(&access, &account)? {
            Live::Fetched(raw, at) | Live::Cached(raw, at) => (raw, at),
            Live::Unauthorized => {
                eprintln!("[tokai] claude oauth usage 401; refreshing token");
                {
                    let oauth = root.get_mut("claudeAiOauth").ok_or_else(|| {
                        ProviderError::Missing("claudeAiOauth missing".into())
                    })?;
                    refresh_access_token(oauth)?;
                }
                write_credentials_atomic(&cred_path, &root)?;
                let access = oauth_string(&root, "accessToken")?;
                match live_or_cached(&access, &account)? {
                    Live::Fetched(raw, at) | Live::Cached(raw, at) => (raw, at),
                    Live::Unauthorized => {
                        return Err(ProviderError::Auth("oauth usage unauthorized".into()))
                    }
                }
            }
        };
        let usage: OauthUsage = serde_json::from_value(raw)
            .map_err(|e| ProviderError::Parse(format!("oauth usage json: {e}")))?;

        let access = oauth_string(&root, "accessToken")?;
        let age_secs = now_unix_ms().saturating_sub(fetched_ms) / 1000;
        let note = if age_secs < MIN_LIVE_INTERVAL_MS / 1000 {
            "Claude usage via OAuth".to_string()
        } else {
            format!("Claude usage via OAuth, last read {} ago", ago(age_secs))
        };
        let mut bundle = bundle_from_windows(
            usage.into_windows(),
            &subscription,
            rate_tier.as_deref(),
            &load_account_signals(),
            &note,
            Some(format!("{}Z", fetched_ms / 1000)),
        );
        if age_secs > STALE_AFTER_SECS {
            bundle.confidence = Confidence::Medium;
            bundle.provider.confidence = Confidence::Medium;
        }
        if let Some(row) = reset_grants_row(&access, &account) {
            bundle.provider.info.insert(0, row);
        }
        Ok(bundle)
    }
}

/// Claude Code's reset-offer check. Anthropic rate-limits it hard and only
/// answers a Claude Code client, so it is read at most hourly per account.
const RESET_GRANTS_URL: &str = "https://api.anthropic.com/api/oauth/usage?cedar_ember=1&skip_spend=1";
const RESET_GRANTS_USER_AGENT: &str = "claude-cli/2.1.337 (external, cli)";
const RESET_GRANTS_EVERY_MS: u64 = 60 * 60 * 1000;

/// "Limit resets · 1 · expires in 92d". Read at most hourly; between reads,
/// and when a read fails, the last good list stands (expired grants still drop
/// out by date). None when there are no resets left.
fn reset_grants_row(access: &str, account: &str) -> Option<InfoRow> {
    let now = now_unix_ms();
    let mut cache = load_live_cache(account);
    if now >= cache.grants_attempt_ms + RESET_GRANTS_EVERY_MS {
        cache.grants_attempt_ms = now;
        match fetch_reset_grants(access) {
            Some(fresh) => cache.grants = Some(fresh),
            // Nothing known yet: try again in 10 minutes rather than an hour.
            None if cache.grants.is_none() => {
                cache.grants_attempt_ms = now - (RESET_GRANTS_EVERY_MS - 10 * 60 * 1000);
            }
            None => {}
        }
        save_live_cache(&cache);
    }
    summarize_grants(cache.grants.as_ref()?, (now / 1000) as i64)
}

fn fetch_reset_grants(access: &str) -> Option<Value> {
    let body: Value = ureq::get(RESET_GRANTS_URL)
        .set("Authorization", &format!("Bearer {access}"))
        .set("anthropic-beta", OAUTH_BETA)
        .set("Accept", "application/json")
        .set("User-Agent", RESET_GRANTS_USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .call()
        .map_err(|e| eprintln!("[tokai] claude reset grants skipped: {e}"))
        .ok()?
        .into_json()
        .ok()?;
    body.get("cedar_ember").filter(|v| v.is_object()).cloned()
}

/// Counts resets still left on live grants and names the soonest expiry.
fn summarize_grants(cedar: &Value, now: i64) -> Option<InfoRow> {
    if cedar.get("eligible").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let mut count = 0u64;
    let mut soonest: Option<i64> = None;
    for grant in cedar.get("grants")?.as_array()? {
        let left = grant.get("resets_left").and_then(|v| v.as_u64()).unwrap_or(0);
        let paused = grant.get("paused").and_then(|v| v.as_bool()).unwrap_or(false);
        let ends = grant
            .get("ends_at")
            .and_then(|v| v.as_str())
            .and_then(parse_iso_to_unix);
        if left == 0 || paused || ends.is_some_and(|at| at <= now) {
            continue;
        }
        count += left;
        if let Some(at) = ends {
            soonest = Some(soonest.map_or(at, |s| s.min(at)));
        }
    }
    if count == 0 {
        return None;
    }
    Some(InfoRow {
        label: "Limit resets".into(),
        detail: match soonest {
            Some(at) => format!("{count} · expires in {}", format_resets_in_unix(at)),
            None => format!("{count} available"),
        },
    })
}

fn oauth_string(root: &Value, field: &str) -> Result<String, ProviderError> {
    root.pointer(&format!("/claudeAiOauth/{field}"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| ProviderError::Missing(format!("{field} missing")))
}

/// Claude Code polls the same endpoint, so Tokai reads it at most this often.
/// Refreshes in between reuse the last live result.
const MIN_LIVE_INTERVAL_MS: u64 = 3 * 60 * 1000;
/// A remembered live result older than this is shown with Medium confidence.
const STALE_AFTER_SECS: u64 = 15 * 60;
/// Wait after a 429 when the response names no Retry-After.
const DEFAULT_BACKOFF_SECS: u64 = 300;

enum Live {
    /// Just read from the endpoint, at this unix ms.
    Fetched(Value, u64),
    /// The last live result, read at this unix ms (recent, or the endpoint is
    /// rate limited or unreachable right now).
    Cached(Value, u64),
    /// The token was rejected; refresh it and ask again.
    Unauthorized,
}

/// The last live usage body, kept on disk so a restart or a 429 shows that
/// instead of Claude Code's older cache. Percentages only; no tokens.
#[derive(serde::Serialize, Deserialize, Default)]
struct LiveCache {
    account: String,
    fetched_ms: u64,
    backoff_until_ms: u64,
    usage: Option<Value>,
    /// Last good `cedar_ember` (reset grants) object, and when it was last asked for.
    #[serde(default)]
    grants: Option<Value>,
    #[serde(default)]
    grants_attempt_ms: u64,
}

fn live_cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("tokai").join("claude-usage.json"))
}

fn load_live_cache(account: &str) -> LiveCache {
    live_cache_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<LiveCache>(&raw).ok())
        .filter(|c| c.account == account)
        .unwrap_or_else(|| LiveCache {
            account: account.to_string(),
            ..Default::default()
        })
}

fn save_live_cache(cache: &LiveCache) {
    let Some(path) = live_cache_path() else { return };
    let Some(dir) = path.parent() else { return };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(".claude-usage.json.tmp");
    let Ok(body) = serde_json::to_vec(cache) else { return };
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

fn live_or_cached(access: &str, account: &str) -> Result<Live, ProviderError> {
    let now = now_unix_ms();
    let mut cache = load_live_cache(account);
    let remembered = |cache: &LiveCache| cache.usage.clone().map(|u| Live::Cached(u, cache.fetched_ms));

    if now < cache.fetched_ms + MIN_LIVE_INTERVAL_MS {
        if let Some(live) = remembered(&cache) {
            return Ok(live);
        }
    }
    if now < cache.backoff_until_ms {
        let secs = (cache.backoff_until_ms - now) / 1000;
        return remembered(&cache).ok_or_else(|| {
            ProviderError::Io(format!("oauth usage rate limited; retrying in {secs}s"))
        });
    }

    let result = ureq::get(USAGE_URL)
        .timeout(std::time::Duration::from_secs(10))
        .set("Authorization", &format!("Bearer {access}"))
        .set("anthropic-beta", OAUTH_BETA)
        .set("User-Agent", USER_AGENT)
        .set("Content-Type", "application/json")
        .call();
    match result {
        Ok(response) => {
            let raw: Value = response
                .into_json()
                .map_err(|e| ProviderError::Parse(format!("oauth usage json: {e}")))?;
            cache.fetched_ms = now;
            cache.backoff_until_ms = 0;
            cache.usage = Some(raw.clone());
            save_live_cache(&cache);
            Ok(Live::Fetched(raw, now))
        }
        Err(ureq::Error::Status(401 | 403, _)) => Ok(Live::Unauthorized),
        Err(ureq::Error::Status(429, response)) => {
            let wait_secs = response
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(DEFAULT_BACKOFF_SECS)
                .clamp(30, 3600);
            cache.backoff_until_ms = now + wait_secs * 1000;
            save_live_cache(&cache);
            eprintln!("[tokai] claude oauth usage 429; backing off {wait_secs}s");
            remembered(&cache).ok_or_else(|| {
                ProviderError::Io(format!("oauth usage rate limited; retrying in {wait_secs}s"))
            })
        }
        Err(other) => {
            eprintln!("[tokai] claude oauth usage failed: {other}");
            remembered(&cache)
                .ok_or_else(|| ProviderError::Io(format!("oauth usage request failed: {other}")))
        }
    }
}

fn ago(secs: u64) -> String {
    match secs {
        s if s < 3_600 => format!("{}m", (s / 60).max(1)),
        s if s < 86_400 => format!("{}h", s / 3_600),
        s => format!("{}d", s / 86_400),
    }
}

/// Returns true when the token object was rotated and should be persisted.
fn ensure_fresh_access_token(oauth: &mut Value) -> Result<bool, ProviderError> {
    let expires_at = oauth.get("expiresAt").and_then(|v| v.as_u64()).unwrap_or(0);
    let expires_ms = if expires_at >= 100_000_000_000 {
        expires_at
    } else {
        expires_at.saturating_mul(1000)
    };
    // Refresh a minute early.
    if expires_ms > now_unix_ms().saturating_add(60_000) {
        return Ok(false);
    }
    eprintln!("[tokai] claude oauth token near expiry; refreshing");
    refresh_access_token(oauth)?;
    Ok(true)
}

fn refresh_access_token(oauth: &mut Value) -> Result<(), ProviderError> {
    let refresh = oauth
        .get("refreshToken")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ProviderError::Missing("refreshToken missing".into()))?
        .to_string();

    let body = ureq::post(TOKEN_URL)
        .timeout(std::time::Duration::from_secs(10))
        .set("Content-Type", "application/json")
        .set("anthropic-beta", OAUTH_BETA)
        .set("User-Agent", USER_AGENT)
        .send_json(serde_json::json!({
            "grant_type": "refresh_token",
            "refresh_token": refresh,
            "client_id": OAUTH_CLIENT_ID,
        }))
        .map_err(|e| match e {
            ureq::Error::Status(400 | 401 | 403, _) => {
                ProviderError::Auth("refresh rejected; run claude /login".into())
            }
            other => ProviderError::Io(format!("token refresh failed: {other}")),
        })?;

    let token: TokenResponse = body
        .into_json()
        .map_err(|e| ProviderError::Parse(format!("token refresh json: {e}")))?;

    let obj = oauth
        .as_object_mut()
        .ok_or_else(|| ProviderError::Parse("claudeAiOauth not an object".into()))?;
    obj.insert("accessToken".into(), Value::String(token.access_token));
    if let Some(refresh) = token.refresh_token {
        obj.insert("refreshToken".into(), Value::String(refresh));
    }
    let expires_at_ms = now_unix_ms().saturating_add(token.expires_in.unwrap_or(3600) * 1000);
    obj.insert("expiresAt".into(), Value::from(expires_at_ms));
    Ok(())
}

fn credentials_path() -> Result<PathBuf, ProviderError> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| ProviderError::Missing("HOME unset".into()))?;
    let path = PathBuf::from(home).join(".claude").join(".credentials.json");
    if path.exists() {
        Ok(path)
    } else {
        Err(ProviderError::Missing(format!(
            "missing {}",
            path.display()
        )))
    }
}

fn read_json(path: &PathBuf) -> Result<Value, ProviderError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| ProviderError::Io(format!("read {}: {e}", path.display())))?;
    serde_json::from_str(&raw)
        .map_err(|e| ProviderError::Parse(format!("parse {}: {e}", path.display())))
}

fn write_credentials_atomic(path: &PathBuf, root: &Value) -> Result<(), ProviderError> {
    let dir = path
        .parent()
        .ok_or_else(|| ProviderError::Io("credentials path has no parent".into()))?;
    let tmp = dir.join(".credentials.json.tokai.tmp");
    let body = serde_json::to_vec_pretty(root)
        .map_err(|e| ProviderError::Parse(format!("serialize credentials: {e}")))?;
    fs::write(&tmp, body).map_err(|e| ProviderError::Io(format!("write temp creds: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| ProviderError::Io(format!("replace creds: {e}")))?;
    Ok(())
}

#[derive(Debug, Deserialize)]
struct OauthUsage {
    five_hour: Option<UsageWindow>,
    seven_day: Option<UsageWindow>,
    seven_day_opus: Option<UsageWindow>,
    seven_day_sonnet: Option<UsageWindow>,
    seven_day_omelette: Option<UsageWindow>,
    extra_usage: Option<ExtraUsage>,
    #[serde(default)]
    limits: Vec<LimitEntry>,
}

impl OauthUsage {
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
    resets_at: Option<String>,
}

impl From<UsageWindow> for Window {
    fn from(w: UsageWindow) -> Self {
        Window {
            utilization: w.utilization,
            resets_at: w.resets_at,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ExtraUsage {
    decimal_places: Option<u32>,
    is_enabled: Option<bool>,
    user_disabled: Option<bool>,
    spend_limit_reached: Option<bool>,
    utilization: Option<f64>,
    used_credits: Option<f64>,
    monthly_limit: Option<f64>,
    currency: Option<String>,
}

impl ExtraUsage {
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
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::UsageProvider;

    #[test]
    fn reset_grants_count_only_live_resets() {
        let now = parse_iso_to_unix("2026-12-07T12:00:00Z").unwrap();
        let cedar = serde_json::json!({
            "eligible": true,
            "grants": [
                {"resets_left": 0, "paused": false, "ends_at": "2026-12-10T22:00:00+00:00"},
                {"resets_left": 1, "paused": false, "ends_at": "2027-03-09T07:59:00+00:00"},
                {"resets_left": 2, "paused": true, "ends_at": "2027-01-01T00:00:00+00:00"},
                {"resets_left": 1, "paused": false, "ends_at": "2026-12-01T00:00:00+00:00"}
            ]
        });
        let row = summarize_grants(&cedar, now).expect("one live reset");
        assert_eq!(row.label, "Limit resets");
        assert!(row.detail.starts_with("1 · expires in "), "{}", row.detail);
        assert!(summarize_grants(&serde_json::json!({"eligible": false, "grants": []}), now).is_none());
        assert!(summarize_grants(&serde_json::json!({"eligible": true, "grants": []}), now).is_none());
    }

    #[test]
    fn reads_live_oauth_usage_when_creds_present() {
        if credentials_path().is_err() {
            return;
        }
        let bundle = match ClaudeOauthProvider.collect() {
            Ok(b) => b,
            Err(err) => {
                eprintln!("claude oauth skipped: {err}");
                return;
            }
        };
        assert_eq!(bundle.provider.source, "claude");
        assert_eq!(bundle.account.mode, crate::providers::AccountMode::Individual);
        assert!(
            bundle.weekly_used_percent.is_some()
                || bundle.session_used_percent.is_some()
                || !bundle.provider.limits.is_empty(),
            "expected live plan windows"
        );
        eprintln!(
            "claude oauth ok tier={:?} mode={:?} session={:?} weekly={:?} extra={:?} detail={:?} models={:?}",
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
}
