//! Provider-wide reset announcements from the public feed at agentresets.com,
//! ported from Token Furnace (`services/resets-client.ts`). One GET of a public
//! JSON file: no sign-in, nothing about the user is sent. It is read only while
//! one of its alerts is switched on (see `alerts::check_feed`).
//!
//! The feed is fetched at most once per [`REUSE_SECS`]. The last good copy is
//! kept: a failed fetch serves it marked stale, and waits [`REUSE_SECS`] before
//! trying again, so an outage never turns into a request per refresh.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use super::timefmt::parse_iso_to_unix;

pub(crate) const FEED_URL: &str = "https://agentresets.com/api/v1/resets.json";
const REUSE_SECS: i64 = 300;
const TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Feed {
    pub products: Vec<Product>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Product {
    /// Feed key: "claude", "codex", …
    pub id: String,
    pub name: String,
    pub events: Vec<Event>,
    /// A reset the vendor announced for a future time.
    pub scheduled_for: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Event {
    /// "2026-11-10". Stable across fetches, part of the event's key.
    pub date: String,
    /// When it was announced, unix seconds; `None` for archive entries with only a day.
    pub time: Option<i64>,
    /// A banked (spend-later) credit rather than a reset of the current window.
    pub banked: bool,
    pub summary: String,
}

impl Event {
    /// One event, stable across fetches: product, day, instant and kind.
    pub(crate) fn key(&self, product: &str) -> String {
        format!(
            "{product}|{}|{}|{}",
            self.date,
            self.time.map(|t| t.to_string()).unwrap_or_default(),
            if self.banked { "banked" } else { "regular" }
        )
    }

    /// The instant, or the start of its day (UTC) for a day-only entry.
    pub(crate) fn at(&self) -> Option<i64> {
        self.time
            .or_else(|| parse_iso_to_unix(&format!("{}T00:00:00Z", self.date)))
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The feed as Tokai uses it, or `None` when the body is not schema 1.
/// Malformed products or events are dropped, never guessed.
pub(crate) fn parse(body: &Value) -> Option<Feed> {
    if body.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let products = body.get("products")?.as_object()?;
    Some(Feed {
        products: products
            .iter()
            .filter(|(_, p)| p.is_object())
            .map(|(id, p)| Product {
                id: id.clone(),
                name: text(p, "name").unwrap_or_else(|| id.clone()),
                events: p
                    .get("events")
                    .and_then(Value::as_array)
                    .map(|events| events.iter().filter_map(parse_event).collect())
                    .unwrap_or_default(),
                scheduled_for: p
                    .get("announced_schedule")
                    .filter(|s| {
                        // Only a firm announcement; a rumour or estimate is not news.
                        text(s, "certainty").is_none_or(|c| c == "announced")
                    })
                    .and_then(|s| text(s, "scheduled_for"))
                    .and_then(|t| parse_iso_to_unix(&t)),
            })
            .collect(),
    })
}

fn parse_event(v: &Value) -> Option<Event> {
    let date = text(v, "date")?;
    // "2026-11-10": ten characters, digits and dashes.
    let valid = date.len() == 10
        && date.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    if !valid {
        return None;
    }
    Some(Event {
        date,
        time: text(v, "time").and_then(|t| parse_iso_to_unix(&t)),
        banked: v.get("kind").and_then(Value::as_str) == Some("banked"),
        summary: text(v, "summary").unwrap_or_default(),
    })
}

struct Cache {
    feed: Option<Feed>,
    /// Last attempt, successful or not, unix seconds.
    tried_at: i64,
    /// The last attempt failed: `feed` is an older copy.
    stale: bool,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// The feed and whether it is fresh (the last fetch succeeded). Fetches at
/// most once per [`REUSE_SECS`]; `None` until a fetch has ever succeeded.
pub(crate) fn current(now: i64) -> Option<(Feed, bool)> {
    current_with(now, fetch)
}

fn current_with(now: i64, fetch: impl FnOnce() -> Option<Feed>) -> Option<(Feed, bool)> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let due = cache
        .as_ref()
        .is_none_or(|c| now - c.tried_at >= REUSE_SECS || now < c.tried_at);
    if due {
        let previous = cache.take().and_then(|c| c.feed);
        *cache = Some(match fetch() {
            Some(feed) => Cache {
                feed: Some(feed),
                tried_at: now,
                stale: false,
            },
            None => Cache {
                feed: previous,
                tried_at: now,
                stale: true,
            },
        });
    }
    let c = cache.as_ref()?;
    c.feed.clone().map(|f| (f, !c.stale))
}

fn fetch() -> Option<Feed> {
    let body: Value = ureq::get(FEED_URL)
        .set("Accept", "application/json")
        .set("User-Agent", "tokai")
        .timeout(TIMEOUT)
        .call()
        .map_err(|e| eprintln!("[tokai] reset feed: {e}"))
        .ok()?
        .into_json()
        .map_err(|e| eprintln!("[tokai] reset feed json: {e}"))
        .ok()?;
    parse(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "schema_version": 1,
            "generated_at": "2026-12-08T00:25:03Z",
            "products": {
                "claude": {
                    "name": "Claude",
                    "vendor": "Anthropic",
                    "events": [
                        {"date": "2026-11-10", "time": "2026-11-10T21:59:58Z", "kind": "regular",
                         "summary": "One free full reset."},
                        {"date": "2026-09-01", "time": null, "kind": "banked", "summary": ""},
                        {"date": "not a date", "kind": "regular"},
                        {"time": "2026-11-10T21:59:58Z"},
                        "junk"
                    ],
                    "announced_schedule": {"scheduled_for": "2026-12-09T17:00:00Z", "certainty": "announced"}
                },
                "codex": {"events": [], "announced_schedule": {"scheduled_for": "2026-12-09T17:00:00Z", "certainty": "rumoured"}},
                "broken": 7
            }
        })
    }

    #[test]
    fn parses_the_documented_shape_and_drops_bad_entries() {
        let feed = parse(&sample()).unwrap();
        assert_eq!(feed.products.len(), 2);
        let claude = feed.products.iter().find(|p| p.id == "claude").unwrap();
        assert_eq!(claude.name, "Claude");
        assert_eq!(
            claude.events.len(),
            2,
            "bad date, no date and non-objects are dropped"
        );
        assert_eq!(
            claude.events[0].time,
            parse_iso_to_unix("2026-11-10T21:59:58Z")
        );
        assert!(!claude.events[0].banked);
        assert!(claude.events[1].banked && claude.events[1].time.is_none());
        assert_eq!(
            claude.scheduled_for,
            parse_iso_to_unix("2026-12-09T17:00:00Z")
        );
        // A schedule that is not a firm announcement is ignored; a missing name falls back to the id.
        let codex = feed.products.iter().find(|p| p.id == "codex").unwrap();
        assert_eq!((codex.name.as_str(), codex.scheduled_for), ("codex", None));
    }

    #[test]
    fn another_schema_or_shape_is_rejected() {
        let mut v2 = sample();
        v2["schema_version"] = json!(2);
        assert!(parse(&v2).is_none());
        assert!(parse(&json!({"schema_version": 1})).is_none());
        assert!(parse(&json!([])).is_none());
    }

    #[test]
    fn event_keys_are_stable_and_day_only_entries_have_a_time() {
        let feed = parse(&sample()).unwrap();
        let e = &feed.products[0].events;
        assert_eq!(
            e[0].key("claude"),
            format!(
                "claude|2026-11-10|{}|regular",
                parse_iso_to_unix("2026-11-10T21:59:58Z").unwrap()
            )
        );
        assert_eq!(e[1].key("claude"), "claude|2026-09-01||banked");
        assert_eq!(e[1].at(), parse_iso_to_unix("2026-09-01T00:00:00Z"));
    }

    #[test]
    fn the_cache_reuses_for_five_minutes_and_keeps_the_last_good_copy() {
        // One test owns the shared cache, so the steps run in order.
        *CACHE.lock().unwrap() = None;
        let feed = parse(&sample()).unwrap();
        let mut calls = 0;
        let ok = |calls: &mut i32| {
            *calls += 1;
            Some(feed.clone())
        };
        assert_eq!(
            current_with(1_000, || ok(&mut calls)).map(|f| f.1),
            Some(true)
        );
        // Inside the window: no new request.
        current_with(1_299, || ok(&mut calls));
        assert_eq!(calls, 1);
        // A failure after the window: the old copy, marked stale.
        let (kept, fresh) = current_with(1_300, || None).unwrap();
        assert_eq!((kept, fresh), (feed.clone(), false));
        // A failure does not retry on the next refresh either.
        current_with(1_360, || ok(&mut calls));
        assert_eq!(calls, 1);
        // After the window it fetches again and is fresh.
        assert_eq!(
            current_with(1_600, || ok(&mut calls)).map(|f| f.1),
            Some(true)
        );
        assert_eq!(calls, 2);
        // Never fetched successfully: nothing to serve.
        *CACHE.lock().unwrap() = None;
        assert!(current_with(2_000, || None).is_none());
    }
}
