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
    seen: u64,
    total: u64,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

pub(super) fn read(since: i64, now: i64) -> SourceRead {
    let now_ms = now_unix_ms();
    if let Ok(guard) = CACHE.lock() {
        if let Some(c) = guard.as_ref() {
            if now_ms < c.fetched_ms + REUSE_MS && c.since <= since {
                return finish(c.buckets.clone(), c.seen, c.total);
            }
        }
    }
    let cookie = match crate::providers::cursor::session_cookie() {
        Ok(cookie) => cookie,
        Err(ProviderError::Missing(note)) => return SourceRead::not_set_up("cursor", &note),
        Err(err) => return SourceRead::error("cursor", &err.to_string()),
    };
    let page = |page: u64| -> Result<Value, String> {
        ureq::post(EVENTS_URL)
            .timeout(std::time::Duration::from_secs(15))
            .set("Cookie", &cookie)
            .set("Origin", "https://cursor.com")
            .send_json(serde_json::json!({
                "startDate": (since * 1000).to_string(),
                "endDate": (now * 1000).to_string(),
                "page": page,
                "pageSize": PAGE_SIZE,
            }))
            .map_err(|e| format!("Cursor usage events: {e}"))?
            .into_json()
            .map_err(|e| format!("Cursor usage events json: {e}"))
    };
    match fetch_pages(page) {
        Ok((buckets, seen, total)) => {
            if let Ok(mut guard) = CACHE.lock() {
                *guard = Some(Cached {
                    fetched_ms: now_ms,
                    since,
                    buckets: buckets.clone(),
                    seen,
                    total,
                });
            }
            finish(buckets, seen, total)
        }
        Err(err) => SourceRead::error("cursor", &err),
    }
}

/// The read's result. A read stopped by [`MAX_PAGES`] says so, with counts.
fn finish(buckets: Vec<HourBucket>, seen: u64, total: u64) -> SourceRead {
    let mut read = SourceRead::ok("cursor", buckets, format!("{seen} usage events read"));
    if seen < total {
        read.status.status = "partial".into();
        read.status.note =
            format!("{seen} of {total} usage events read (page limit); totals are short");
    }
    read
}

/// Reads up to [`MAX_PAGES`] pages; returns the buckets, the events read and
/// the events the API reports.
fn fetch_pages(
    mut page: impl FnMut(u64) -> Result<Value, String>,
) -> Result<(Vec<HourBucket>, u64, u64), String> {
    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    let (mut seen, mut total) = (0u64, 0u64);
    for n in 1..=MAX_PAGES {
        let body = page(n)?;
        total = body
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
    Ok((totals.into_values().collect(), seen, total))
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
    fn a_read_cut_by_the_page_limit_says_it_is_incomplete() {
        let event = json!({"timestamp": 1796656871848i64, "model": "m",
            "tokenUsage": {"inputTokens": 1}});
        let page = |_| {
            Ok(json!({"totalUsageEventsCount": 20_001,
            "usageEventsDisplay": vec![event.clone(); PAGE_SIZE as usize]}))
        };
        let (buckets, seen, total) = fetch_pages(page).unwrap();
        assert_eq!((seen, total), (20_000, 20_001));
        let read = finish(buckets, seen, total);
        assert_eq!(
            read.status.status, "partial",
            "a capped read looked complete"
        );
        assert!(
            read.status.note.contains("20000 of 20001"),
            "{}",
            read.status.note
        );
        assert_eq!(read.buckets.iter().map(|b| b.input).sum::<u64>(), 20_000);
    }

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
