//! Cursor desktop usage.
//!
//! Reads the local Cursor session from `state.vscdb` and asks the same
//! Connect endpoint the IDE uses for the current billing period. The access
//! token stays in memory. Tokai does not write Cursor's database.

mod map;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use serde_json::Value;

use crate::providers::timefmt::{format_system_now, now_unix_ms};
use crate::providers::{ProviderBundle, ProviderError};

const PERIOD_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const PLAN_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo";
const GROK_BOT_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetSandUsageStatus";
const TOKEN_URL: &str = "https://api2.cursor.sh/oauth/token";
/// Public Cursor desktop OAuth client id.
const OAUTH_CLIENT_ID: &str = "KbZUR41cY7W6zRSdpSUJ7I7mLYBKOCmB";

/// A refreshed access token kept in memory, tied to the Cursor login it came
/// from. Signing in to another account in Cursor changes the stored token, which
/// discards this cache.
struct FreshAccess {
    source: String,
    token: String,
    exp_ms: u64,
}

static FRESH_ACCESS: Mutex<Option<FreshAccess>> = Mutex::new(None);

pub fn collect_cursor() -> Result<ProviderBundle, ProviderError> {
    let membership = read_auth_value("cursorAuth/stripeMembershipType")?.unwrap_or_default();
    let access = read_auth_value("cursorAuth/accessToken")?
        .ok_or_else(|| ProviderError::Missing("Cursor is not signed in on this machine".into()))?;
    let refresh = read_auth_value("cursorAuth/refreshToken")?;
    let mut token = fresh_access_token(&access, refresh.as_deref(), false)?;

    let period = match connect_post(PERIOD_URL, &token) {
        Err(ProviderError::Auth(_)) => {
            // The token looked valid but was revoked. Refresh once and retry.
            forget();
            token = fresh_access_token(&access, refresh.as_deref(), true)?;
            connect_post(PERIOD_URL, &token)?
        }
        other => other?,
    };
    let access = token;
    let plan = connect_post(PLAN_URL, &access).unwrap_or(Value::Null);
    let grok_bot = connect_post(GROK_BOT_URL, &access).unwrap_or(Value::Null);
    let summary = fetch_usage_summary(&access);
    Ok(map::bundle_from_cursor(
        &membership,
        &plan,
        &period,
        &grok_bot,
        &summary,
        Some(format_system_now()),
    ))
}

fn db_path() -> Result<PathBuf, ProviderError> {
    let home = std::env::var_os("HOME").ok_or_else(|| ProviderError::Missing("HOME unset".into()))?;
    Ok(PathBuf::from(home)
        .join(".config")
        .join("Cursor")
        .join("User")
        .join("globalStorage")
        .join("state.vscdb"))
}

fn read_auth_value(key: &str) -> Result<Option<String>, ProviderError> {
    let path = db_path()?;
    if !path.exists() {
        return Err(ProviderError::Missing(
            "Cursor state database was not found".into(),
        ));
    }
    let uri = format!("file:{}?mode=ro", path.display());
    let output = Command::new("sqlite3")
        .arg(&uri)
        .arg(format!(
            "SELECT value FROM ItemTable WHERE key = '{key}' LIMIT 1;"
        ))
        .output()
        .map_err(|err| ProviderError::Io(format!("sqlite3: {err}")))?;
    if !output.status.success() {
        return Err(ProviderError::Io(
            "could not read Cursor auth from state.vscdb".into(),
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

fn fresh_access_token(
    stored: &str,
    refresh: Option<&str>,
    force_refresh: bool,
) -> Result<String, ProviderError> {
    let now = now_unix_ms();
    if !force_refresh {
        if let Ok(guard) = FRESH_ACCESS.lock() {
            if let Some(fresh) = guard.as_ref() {
                if fresh.source == stored && fresh.exp_ms > now.saturating_add(60_000) {
                    return Ok(fresh.token.clone());
                }
            }
        }
        if jwt_exp_ms(stored).is_some_and(|exp| exp > now.saturating_add(60_000)) {
            remember(stored, stored);
            return Ok(stored.to_string());
        }
    }
    let refresh = refresh.ok_or_else(|| {
        ProviderError::Auth("Cursor session expired. Open Cursor and sign in again.".into())
    })?;
    let rotated = refresh_access_token(refresh)?;
    remember(stored, &rotated);
    Ok(rotated)
}

fn remember(source: &str, token: &str) {
    let exp_ms = jwt_exp_ms(token).unwrap_or(0);
    if let Ok(mut guard) = FRESH_ACCESS.lock() {
        *guard = Some(FreshAccess {
            source: source.to_string(),
            token: token.to_string(),
            exp_ms,
        });
    }
}

fn forget() {
    if let Ok(mut guard) = FRESH_ACCESS.lock() {
        *guard = None;
    }
}

fn refresh_access_token(refresh: &str) -> Result<String, ProviderError> {
    let response = ureq::post(TOKEN_URL)
        .set("Content-Type", "application/json")
        .send_json(serde_json::json!({
            "grant_type": "refresh_token",
            "client_id": OAUTH_CLIENT_ID,
            "refresh_token": refresh,
        }))
        .map_err(|err| match err {
            ureq::Error::Status(400 | 401 | 403, _) => {
                ProviderError::Auth("Cursor session expired. Open Cursor and sign in again.".into())
            }
            other => ProviderError::Io(format!("cursor token refresh failed: {other}")),
        })?;
    let body: Value = response
        .into_json()
        .map_err(|err| ProviderError::Parse(format!("cursor token json: {err}")))?;
    if body.get("shouldLogout").and_then(|v| v.as_bool()) == Some(true) {
        return Err(ProviderError::Auth(
            "Cursor session expired. Open Cursor and sign in again.".into(),
        ));
    }
    body.get("access_token")
        .and_then(|v| v.as_str())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_string())
        .ok_or_else(|| ProviderError::Auth("Cursor token refresh returned no access token".into()))
}

/// Team and Enterprise seats often omit plan percentages on the period call.
/// `usage-summary` carries the membership and, for those seats, the request meter.
fn fetch_usage_summary(access: &str) -> Value {
    let Some(user_id) = jwt_user_id(access) else {
        return Value::Null;
    };
    let cookie = format!("WorkosCursorSessionToken={user_id}%3A%3A{access}");
    let response = ureq::get("https://cursor.com/api/usage-summary")
        .set("Cookie", &cookie)
        .call();
    match response {
        Ok(body) => body.into_json().unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

fn jwt_user_id(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let bytes = b64url_decode(payload)?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let sub = value.get("sub")?.as_str()?;
    let id = sub.rsplit('|').next()?.trim();
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn connect_post(url: &str, access: &str) -> Result<Value, ProviderError> {
    let response = ureq::post(url)
        .set("Authorization", &format!("Bearer {access}"))
        .set("Content-Type", "application/json")
        .set("Connect-Protocol-Version", "1")
        .send_json(serde_json::json!({}))
        .map_err(|err| match err {
            ureq::Error::Status(401 | 403, _) => {
                ProviderError::Auth("Cursor usage unauthorized".into())
            }
            other => ProviderError::Io(format!("cursor usage request failed: {other}")),
        })?;
    response
        .into_json()
        .map_err(|err| ProviderError::Parse(format!("cursor usage json: {err}")))
}

fn jwt_exp_ms(token: &str) -> Option<u64> {
    let payload = token.split('.').nth(1)?;
    let bytes = b64url_decode(payload)?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let exp = value.get("exp")?.as_u64()?;
    Some(exp.saturating_mul(1000))
}

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for &c in input.as_bytes() {
        if c == b'=' {
            break;
        }
        let v = val(c)?;
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_live_cursor_period_when_signed_in() {
        let Ok(path) = db_path() else {
            return;
        };
        if !path.exists() {
            return;
        }
        let bundle = match collect_cursor() {
            Ok(bundle) => bundle,
            Err(err) => {
                eprintln!("cursor usage skipped: {err}");
                return;
            }
        };
        assert_eq!(bundle.provider.source, "cursor");
        assert!(!bundle.provider.plan.is_empty());
        eprintln!(
            "cursor ok type={} plan={} api={} limits={:?}",
            bundle.provider.account_type,
            bundle.provider.plan,
            bundle.provider.has_api,
            bundle
                .provider
                .limits
                .iter()
                .map(|limit| format!(
                    "{} {}% {}",
                    limit.label,
                    limit.used_percent,
                    limit.detail.as_deref().unwrap_or("")
                ))
                .collect::<Vec<_>>()
        );
    }
}
