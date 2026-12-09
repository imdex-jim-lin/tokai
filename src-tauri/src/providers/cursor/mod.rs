//! Cursor desktop usage.
//!
//! Reads the local Cursor session from `state.vscdb` (read-only, with the
//! SQLite built into Tokai) and asks the same Connect endpoints the IDE uses.
//! Tokai never writes Cursor's database and never refreshes its token: the
//! token lasts weeks and Cursor renews it whenever it runs.

mod map;
mod safe_storage;

use std::path::PathBuf;

use serde_json::Value;

use crate::providers::jwt;
use crate::providers::timefmt::{format_system_now, now_unix_ms};
use crate::providers::{ProviderBundle, ProviderError};

const PERIOD_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const PLAN_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo";
const GROK_BOT_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetSandUsageStatus";
const CREDIT_GRANTS_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCreditGrantsBalance";
const STRIPE_URL: &str = "https://cursor.com/api/auth/stripe";
const USAGE_SUMMARY_URL: &str = "https://cursor.com/api/usage-summary";
const EXPIRED: &str = "Cursor's sign-in has expired. Open Cursor once to refresh it.";

pub(super) fn collect_cursor() -> Result<ProviderBundle, ProviderError> {
    let auth = read_auth()?;
    let membership = auth.membership.unwrap_or_default();
    let access = auth.access_token.ok_or_else(|| {
        ProviderError::Missing(
            "Cursor is installed but not signed in. Open Cursor and sign in.".into(),
        )
    })?;
    // Read-only: Tokai never refreshes Cursor's token. It lasts weeks, and
    // Cursor renews it whenever it runs.
    if jwt::exp_ms(&access).is_some_and(|exp| exp <= now_unix_ms()) {
        return Err(ProviderError::Auth(EXPIRED.into()));
    }
    let period = connect_post(PERIOD_URL, &access)?;
    // The rest only adds detail; read it side by side so one slow call costs
    // one timeout, not five.
    let (plan, grok_bot, summary, stripe, grants) = std::thread::scope(|scope| {
        let token = access.as_str();
        let plan = scope.spawn(|| connect_post(PLAN_URL, token).unwrap_or(Value::Null));
        let grok = scope.spawn(|| connect_post(GROK_BOT_URL, token).unwrap_or(Value::Null));
        let summary = scope.spawn(|| fetch_usage_summary(token));
        let stripe = scope.spawn(|| cursor_com_get(STRIPE_URL, token));
        let grants = scope.spawn(|| connect_post(CREDIT_GRANTS_URL, token).unwrap_or(Value::Null));
        let join = |h: std::thread::ScopedJoinHandle<'_, Value>| h.join().unwrap_or(Value::Null);
        (
            join(plan),
            join(grok),
            join(summary),
            join(stripe),
            join(grants),
        )
    });
    let membership = format!("{membership} {}", map::stripe_seat_words(&stripe));
    let mut bundle = map::bundle_from_cursor(
        &membership,
        &plan,
        &period,
        &grok_bot,
        &summary,
        Some(format_system_now()),
    );
    map::apply_billing(&mut bundle, &stripe, &grants, (now_unix_ms() / 1000) as i64);
    map::apply_team(&mut bundle, auth.team.as_deref());
    Ok(bundle)
}

/// The cursor.com session cookie for the signed-in account, for history reads.
pub(crate) fn session_cookie() -> Result<String, ProviderError> {
    let access = read_auth()?.access_token.ok_or_else(|| {
        ProviderError::Missing(
            "Cursor is installed but not signed in. Open Cursor and sign in.".into(),
        )
    })?;
    if jwt::exp_ms(&access).is_some_and(|exp| exp <= now_unix_ms()) {
        return Err(ProviderError::Auth(EXPIRED.into()));
    }
    let user_id = jwt_user_id(&access)
        .ok_or_else(|| ProviderError::Parse("Cursor token names no user".into()))?;
    Ok(format!("WorkosCursorSessionToken={user_id}%3A%3A{access}"))
}

/// `~/.config/Cursor` on Linux, `~/Library/Application Support/Cursor` on
/// macOS, `%APPDATA%/Cursor` on Windows.
fn db_path() -> Result<PathBuf, ProviderError> {
    let config = crate::providers::paths::config()
        .ok_or_else(|| ProviderError::Missing("Install Cursor and sign in.".into()))?;
    Ok(config
        .join("Cursor")
        .join("User")
        .join("globalStorage")
        .join("state.vscdb"))
}

struct CursorAuth {
    access_token: Option<String>,
    membership: Option<String>,
    /// `cursorAuth/cachedTeam`: the organisation, as JSON.
    team: Option<String>,
}

/// Cursor's sign-in from its state database, opened read-only with the SQLite
/// built into Tokai (no system sqlite3 needed, which Windows lacks).
fn read_auth() -> Result<CursorAuth, ProviderError> {
    let path = db_path()?;
    if !path.exists() {
        return Err(ProviderError::Missing("Install Cursor and sign in.".into()));
    }
    let mut auth = read_auth_from(&path)?;
    // Cursor may encrypt the token at rest; `path` is
    // <Cursor>/User/globalStorage/state.vscdb and the key sits in <Cursor>.
    if let (Some(stored), Some(cursor_dir)) = (&auth.access_token, path.ancestors().nth(3)) {
        auth.access_token = Some(safe_storage::token(stored, cursor_dir)?);
    }
    Ok(auth)
}

fn read_auth_from(path: &std::path::Path) -> Result<CursorAuth, ProviderError> {
    use rusqlite::types::ValueRef;

    let unreadable = |err: rusqlite::Error| {
        ProviderError::Io(format!(
            "could not read Cursor's sign-in from state.vscdb: {err}"
        ))
    };
    // Leaves no -wal/-shm files in Cursor's folder; waits briefly on a busy lock.
    let db = crate::providers::history::sqlite::open_read_only(path).map_err(unreadable)?;
    let mut query = db
        .prepare("SELECT key, value FROM ItemTable WHERE key IN (?1, ?2, ?3)")
        .map_err(unreadable)?;
    let mut auth = CursorAuth {
        access_token: None,
        membership: None,
        team: None,
    };
    let mut rows = query
        .query([
            "cursorAuth/accessToken",
            "cursorAuth/stripeMembershipType",
            "cursorAuth/cachedTeam",
        ])
        .map_err(unreadable)?;
    while let Some(row) = rows.next().map_err(unreadable)? {
        let key: String = row.get(0).map_err(unreadable)?;
        // VS Code's ItemTable declares value as BLOB but stores text.
        let value = match row.get_ref(1).map_err(unreadable)? {
            ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                String::from_utf8_lossy(bytes).trim().to_string()
            }
            _ => String::new(),
        };
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "cursorAuth/accessToken" => auth.access_token = Some(value),
            "cursorAuth/stripeMembershipType" => auth.membership = Some(value),
            "cursorAuth/cachedTeam" => auth.team = Some(value),
            _ => {}
        }
    }
    Ok(auth)
}

/// Team and Enterprise seats often omit plan percentages on the period call.
/// `usage-summary` carries the membership and, for those seats, the request meter.
fn fetch_usage_summary(access: &str) -> Value {
    cursor_com_get(USAGE_SUMMARY_URL, access)
}

/// A cursor.com page's own read, signed with the session cookie the IDE uses.
/// Null when the token names no user or the read fails.
fn cursor_com_get(url: &str, access: &str) -> Value {
    let Some(user_id) = jwt_user_id(access) else {
        return Value::Null;
    };
    let cookie = format!("WorkosCursorSessionToken={user_id}%3A%3A{access}");
    match ureq::get(url)
        .set("Cookie", &cookie)
        .timeout(std::time::Duration::from_secs(10))
        .call()
    {
        Ok(body) => body.into_json().unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

fn jwt_user_id(token: &str) -> Option<String> {
    let value = jwt::claims(token)?;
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
        .timeout(std::time::Duration::from_secs(10))
        .set("Content-Type", "application/json")
        .set("Connect-Protocol-Version", "1")
        .send_json(serde_json::json!({}))
        .map_err(|err| match err {
            ureq::Error::Status(401 | 403, _) => ProviderError::Auth(EXPIRED.into()),
            other => ProviderError::Io(format!("cursor usage request failed: {other}")),
        })?;
    response
        .into_json()
        .map_err(|err| ProviderError::Parse(format!("cursor usage json: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_the_sign_in_leaves_no_files_in_cursors_folder() {
        let dir = std::env::temp_dir().join(format!("tokai-a09-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.vscdb");
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE ItemTable (key TEXT, value BLOB);
                 INSERT INTO ItemTable VALUES ('cursorAuth/accessToken', 'tok');",
            )
            .unwrap();
        // Cursor closed cleanly: no sidecar files.
        let _ = std::fs::remove_file(dir.join("state.vscdb-wal"));
        let _ = std::fs::remove_file(dir.join("state.vscdb-shm"));
        let _ = read_auth_from(&path);
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, ["state.vscdb"], "the read left files behind");
    }

    #[test]
    fn reads_cursor_sign_in_from_text_or_blob_values() {
        let dir = std::env::temp_dir().join(format!("tokai-cursor-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.vscdb");
        let _ = std::fs::remove_file(&path);
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
                 INSERT INTO ItemTable VALUES ('cursorAuth/accessToken', CAST('a.b.c' AS BLOB));
                 INSERT INTO ItemTable VALUES ('cursorAuth/stripeMembershipType', 'pro_plus');
                 INSERT INTO ItemTable VALUES ('cursorAuth/refreshToken', 'never-read');",
            )
            .unwrap();
        }
        let auth = read_auth_from(&path).expect("read-only open");
        assert_eq!(auth.access_token.as_deref(), Some("a.b.c"));
        assert_eq!(auth.membership.as_deref(), Some("pro_plus"));

        let empty = dir.join("empty.vscdb");
        let _ = std::fs::remove_file(&empty);
        rusqlite::Connection::open(&empty)
            .unwrap()
            .execute_batch("CREATE TABLE ItemTable (key TEXT, value BLOB);")
            .unwrap();
        let auth = read_auth_from(&empty).unwrap();
        assert!(auth.access_token.is_none(), "signed out: no token");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_live_cursor_period_when_signed_in() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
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
        for row in &bundle.provider.info {
            eprintln!("cursor info {}: {}", row.label, row.detail);
        }
    }
}
