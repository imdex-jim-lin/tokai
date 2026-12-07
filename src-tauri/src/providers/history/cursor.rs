//! Cursor usage events from the account's dashboard API: one event per
//! request, with its model and token counts. Only on-demand events
//! (`USAGE_EVENT_KIND_USAGE_BASED`) are billed; other kinds carry a
//! `chargedCents` that is the plan's own accounting, not a charge.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::Value;

use super::{add_to, HourBucket, SourceRead, Tokens};
use crate::providers::timefmt::now_unix_ms;
use crate::providers::ProviderError;

const EVENTS_URL: &str = "https://cursor.com/api/dashboard/get-filtered-usage-events";
const PAGE_SIZE: u64 = 500;
/// A month of heavy use stays well under this; it bounds a runaway read.
const MAX_PAGES: u64 = 40;
const REUSE_MS: u64 = 5 * 60 * 1000;

struct Cached {
    fetched_ms: u64,
    since: i64,
    buckets: Vec<HourBucket>,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

pub fn read(since: i64, now: i64) -> SourceRead {
    let now_ms = now_unix_ms();
    if let Ok(guard) = CACHE.lock() {
        if let Some(c) = guard.as_ref() {
            if now_ms < c.fetched_ms + REUSE_MS && c.since <= since {
                return SourceRead::ok("cursor", c.buckets.clone(), "Cursor usage events".into());
            }
        }
    }
    let cookie = match crate::providers::cursor::session_cookie() {
        Ok(cookie) => cookie,
        Err(ProviderError::Missing(note)) => return SourceRead::not_set_up("cursor", &note),
        Err(err) => return SourceRead::error("cursor", &err.to_string()),
    };
    match fetch(&cookie, since, now) {
        Ok((buckets, events)) => {
            if let Ok(mut guard) = CACHE.lock() {
                *guard = Some(Cached {
                    fetched_ms: now_ms,
                    since,
                    buckets: buckets.clone(),
                });
            }
            SourceRead::ok("cursor", buckets, format!("{events} usage events read"))
        }
        Err(err) => SourceRead::error("cursor", &err),
    }
}

fn fetch(cookie: &str, since: i64, now: i64) -> Result<(Vec<HourBucket>, u64), String> {
    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    let mut seen = 0u64;
    for page in 1..=MAX_PAGES {
        let body: Value = ureq::post(EVENTS_URL)
            .timeout(std::time::Duration::from_secs(15))
            .set("Cookie", cookie)
            .set("Origin", "https://cursor.com")
            .send_json(serde_json::json!({
                "startDate": (since * 1000).to_string(),
                "endDate": (now * 1000).to_string(),
                "page": page,
                "pageSize": PAGE_SIZE,
            }))
            .map_err(|e| format!("Cursor usage events: {e}"))?
            .into_json()
            .map_err(|e| format!("Cursor usage events json: {e}"))?;
        let total = body
            .get("totalUsageEventsCount")
            .and_then(number)
            .unwrap_or(0.0) as u64;
        let events = body
            .get("usageEventsDisplay")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if events.is_empty() {
            break;
        }
        for event in &events {
            if let Some((at, model, tokens)) = parse_event(event) {
                add_to(&mut totals, "cursor", &model, at, &tokens);
            }
        }
        seen += events.len() as u64;
        if seen >= total {
            break;
        }
    }
    Ok((totals.into_values().collect(), seen))
}

fn parse_event(event: &Value) -> Option<(i64, String, Tokens)> {
    let at = (event.get("timestamp").and_then(number)? / 1000.0) as i64;
    let model = event
        .get("model")
        .and_then(|v| v.as_str())
        .filter(|m| !m.is_empty())
        .unwrap_or("unknown")
        .to_string();
    let usage = event.get("tokenUsage");
    let tok = |key: &str| {
        usage
            .and_then(|u| u.get(key))
            .and_then(number)
            .unwrap_or(0.0) as u64
    };
    let billed = event.get("kind").and_then(|v| v.as_str()) == Some("USAGE_EVENT_KIND_USAGE_BASED")
        && event.get("isChargeable").and_then(|v| v.as_bool()) != Some(false);
    let cents = if billed {
        event
            .get("chargedCents")
            .and_then(number)
            .unwrap_or(0.0)
            .max(0.0)
    } else {
        0.0
    };
    Some((
        at,
        model,
        Tokens {
            input: tok("inputTokens"),
            output: tok("outputTokens"),
            cache_read: tok("cacheReadTokens"),
            cache_write: tok("cacheWriteTokens"),
            requests: 1,
            cents,
        },
    ))
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_on_demand_events_count_as_spend() {
        let included = json!({"timestamp": "1796656871848", "model": "grok-bot-default",
            "kind": "USAGE_EVENT_KIND_INCLUDED_IN_ULTRA", "chargedCents": 4.94, "isChargeable": true,
            "tokenUsage": {"inputTokens": 17740, "outputTokens": 700, "cacheReadTokens": 19456}});
        let (at, model, t) = parse_event(&included).unwrap();
        assert_eq!(at, 1_796_656_871);
        assert_eq!(model, "grok-bot-default");
        assert_eq!(
            (t.input, t.output, t.cache_read, t.cents),
            (17740, 700, 19456, 0.0)
        );

        let billed = json!({"timestamp": 1796656871848i64, "model": "claude-opus",
            "kind": "USAGE_EVENT_KIND_USAGE_BASED", "chargedCents": "12.5"});
        let (_, _, t) = parse_event(&billed).unwrap();
        assert_eq!(t.cents, 12.5);
        assert_eq!(t.input, 0, "no tokenUsage counts zero tokens");
    }
}
