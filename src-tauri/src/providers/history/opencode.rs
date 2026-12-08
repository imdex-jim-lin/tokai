//! OpenCode sessions: one SQLite file, `opencode.db`, opened read-only. Each
//! assistant message carries its model and token counts once; the step-finish
//! parts repeat those numbers, so they are not added again. The message table
//! is small next to the whole file (the tool outputs), so each read scans just
//! the messages inside the window.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::types::ValueRef;
use serde::Deserialize;

use super::{add_to, HourBucket, SourceRead, Tokens};

#[derive(Deserialize)]
struct Message {
    role: Option<String>,
    #[serde(rename = "modelID")]
    model_id: Option<String>,
    #[serde(rename = "providerID")]
    provider_id: Option<String>,
    tokens: Option<Usage>,
    time: Option<Time>,
}

#[derive(Deserialize)]
struct Time {
    created: Option<f64>,
}

#[derive(Deserialize)]
struct Usage {
    input: Option<f64>,
    output: Option<f64>,
    reasoning: Option<f64>,
    cache: Option<Cache>,
}

#[derive(Deserialize)]
struct Cache {
    read: Option<f64>,
    write: Option<f64>,
}

pub fn read(since: i64, _now: i64) -> SourceRead {
    let path = match crate::providers::opencode::db_path() {
        Ok(path) if path.is_file() => path,
        _ => return SourceRead::not_set_up("opencode", "No OpenCode history on this machine."),
    };
    match read_db(&path, since) {
        Ok((buckets, replies)) => SourceRead::ok(
            "opencode",
            buckets,
            format!("{replies} assistant replies read"),
        ),
        Err(err) => SourceRead::error("opencode", &format!("could not read opencode.db: {err}")),
    }
}

fn read_db(path: &Path, since: i64) -> rusqlite::Result<(Vec<HourBucket>, u64)> {
    let db = super::sqlite::open_read_only(path)?;
    let mut query =
        db.prepare("SELECT time_created, data FROM message WHERE time_created >= ?1")?;
    let mut rows = query.query([since * 1000])?;
    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    let mut replies = 0;
    while let Some(row) = rows.next()? {
        let created: i64 = row.get(0)?;
        let raw = match row.get_ref(1)? {
            ValueRef::Text(b) | ValueRef::Blob(b) => b,
            _ => continue,
        };
        if let Some((at, model, tokens)) = parse(raw, created) {
            if at >= since {
                add_to(&mut totals, "opencode", &model, at, &tokens);
                replies += 1;
            }
        }
    }
    Ok((totals.into_values().collect(), replies))
}

/// (unix seconds, "provider/model", tokens) for one assistant message with usage.
fn parse(raw: &[u8], created_ms: i64) -> Option<(i64, String, Tokens)> {
    let message: Message = serde_json::from_slice(raw).ok()?;
    if message.role.as_deref() != Some("assistant") {
        return None;
    }
    let usage = message.tokens?;
    let count = |v: Option<f64>| v.filter(|n| *n > 0.0).unwrap_or(0.0) as u64;
    let tokens = Tokens {
        input: count(usage.input),
        // Reasoning tokens are billed as output.
        output: count(usage.output) + count(usage.reasoning),
        cache_read: count(usage.cache.as_ref().and_then(|c| c.read)),
        cache_write: count(usage.cache.as_ref().and_then(|c| c.write)),
        requests: 1,
        cents: 0.0,
    };
    if tokens.input + tokens.output + tokens.cache_read + tokens.cache_write == 0 {
        return None;
    }
    let at_ms = message
        .time
        .and_then(|t| t.created)
        .map_or(created_ms, |ms| ms as i64);
    let model = match (
        message.provider_id.filter(|p| !p.is_empty()),
        message.model_id.filter(|m| !m.is_empty()),
    ) {
        (Some(provider), Some(model)) => format!("{provider}/{model}"),
        (None, Some(model)) => model,
        _ => "unknown".into(),
    };
    Some((at_ms / 1000, model, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_assistant_message_once_and_ignores_the_rest() {
        let dir = std::env::temp_dir().join(format!("tokai-opencode-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("opencode.db");
        let _ = std::fs::remove_file(&path);
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(
                r#"CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT, time_created INTEGER, time_updated INTEGER, data TEXT);
                CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT, data TEXT);
                INSERT INTO message VALUES ('m1','s',1796186520608,1796186528982,
                  '{"role":"assistant","modelID":"deepseek-v4.1-flash","providerID":"opencode-go","tokens":{"total":40524,"input":38728,"output":4,"reasoning":6,"cache":{"write":3,"read":1792}},"time":{"created":1796186520608}}');
                INSERT INTO message VALUES ('m2','s',1796186600000,1796186600000,'{"role":"user","time":{"created":1796186600000}}');
                INSERT INTO message VALUES ('m3','s',1796186700000,1796186700000,'{"role":"assistant","modelID":"x","tokens":{"input":0,"output":0,"cache":{"read":0,"write":0}}}');
                INSERT INTO message VALUES ('old','s',1000000,1000000,'{"role":"assistant","modelID":"x","tokens":{"input":9}}');
                INSERT INTO message VALUES ('bad','s',1796186800000,1796186800000,'not json');
                INSERT INTO part VALUES ('p1','m1','{"type":"step-finish","tokens":{"input":38728,"output":4}}');"#,
            )
            .unwrap();
        }
        let (buckets, replies) = read_db(&path, 1_796_000_000).unwrap();
        assert_eq!(
            replies, 1,
            "user, empty, old and unreadable rows add nothing"
        );
        assert_eq!(buckets.len(), 1);
        let b = &buckets[0];
        assert_eq!(b.model, "opencode-go/deepseek-v4.1-flash");
        assert_eq!(
            (b.input, b.output, b.cache_read, b.cache_write, b.requests),
            (38728, 10, 1792, 3, 1)
        );
        assert_eq!(b.hour, 1_796_186_520 - 1_796_186_520 % 3600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
