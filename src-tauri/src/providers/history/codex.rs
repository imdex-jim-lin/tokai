//! Codex session logs: `turn_context` lines name the model, and `token_count`
//! events carry the session's running totals. Each event adds what the totals
//! grew by since the previous one, so repeated events never double count.
//!
//! Codex counts cached input inside `input_tokens`; here input is the uncached
//! part and cached input is its own column.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    add_to, load_index, read_new_lines, recent_jsonl, save_index, FileCursor, SourceRead, Tokens,
    Totals,
};
use crate::providers::timefmt::parse_iso_to_unix;

const INDEX: &str = "history-codex";
const VERSION: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, FileCursor>,
    totals: Totals,
}

/// Carried per file between reads.
#[derive(Default, Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub(super) struct Running {
    input: u64,
    cached: u64,
    output: u64,
    cache_write: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct FileState {
    pub(super) model: Option<String>,
    pub(super) last: Option<Running>,
}

pub(super) fn sessions_dir() -> Option<PathBuf> {
    let home = match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => crate::providers::paths::home().ok()?.join(".codex"),
    };
    Some(home.join("sessions")).filter(|dir| dir.is_dir())
}

pub fn read(since: i64, _now: i64) -> SourceRead {
    let Some(dir) = sessions_dir() else {
        return SourceRead::not_set_up("codex", "No Codex session logs on this machine.");
    };
    let mut index: Index = load_index(INDEX, VERSION);
    index.version = VERSION;
    let mut totals = std::mem::take(&mut index.totals).into_map();

    let files = recent_jsonl(&dir, since);
    for path in &files {
        let key = path.to_string_lossy().to_string();
        let mut cursor = index.files.remove(&key).unwrap_or_default();
        let mut state: FileState = serde_json::from_value(cursor.state.clone()).unwrap_or_default();
        let _ = read_new_lines(
            path,
            &mut cursor,
            &[b"turn_context", b"token_count"],
            |raw| {
                let Ok(line) = serde_json::from_slice::<Value>(raw) else {
                    return;
                };
                if let Some((at, model, tokens)) = step(&line, &mut state) {
                    if at >= since {
                        add_to(&mut totals, "codex", &model, at, &tokens);
                    }
                }
            },
        );
        cursor.state = serde_json::to_value(&state).unwrap_or(Value::Null);
        index.files.insert(key, cursor);
    }

    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    index.files.retain(|k, _| live.contains(k));
    index.totals = Totals::from_map(totals, since);
    save_index(INDEX, &index);
    SourceRead::ok(
        "codex",
        index.totals.buckets,
        format!("{} sessions read", files.len()),
    )
}

/// Advance one line. Returns the tokens a `token_count` event added.
pub(super) fn step(line: &Value, state: &mut FileState) -> Option<(i64, String, Tokens)> {
    let payload = line.get("payload")?;
    if line.get("type").and_then(|v| v.as_str()) == Some("turn_context") {
        if let Some(model) = payload.get("model").and_then(|v| v.as_str()) {
            state.model = Some(model.to_string());
        }
        return None;
    }
    if payload.get("type").and_then(|v| v.as_str()) != Some("token_count") {
        return None;
    }
    let total = payload.pointer("/info/total_token_usage")?;
    let num = |key: &str| total.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
    let now = Running {
        input: num("input_tokens"),
        cached: num("cached_input_tokens"),
        output: num("output_tokens"),
        cache_write: num("cache_write_input_tokens"),
    };
    let prev = state.last.unwrap_or_default();
    state.last = Some(now);
    // Totals only grow within a session; a drop means they started over.
    let grew = |a: u64, b: u64| if a >= b { a - b } else { a };
    let input = grew(now.input, prev.input);
    let cached = grew(now.cached, prev.cached).min(input);
    let delta = Tokens {
        input: input - cached,
        cache_read: cached,
        output: grew(now.output, prev.output),
        cache_write: grew(now.cache_write, prev.cache_write),
        requests: 1,
        cents: 0.0,
    };
    if delta.input + delta.cache_read + delta.output + delta.cache_write == 0 {
        return None;
    }
    let at = parse_iso_to_unix(line.get("timestamp")?.as_str()?)?;
    let model = state.model.clone().unwrap_or_else(|| "unknown".into());
    Some((at, model, delta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn count(input: u64, cached: u64, output: u64) -> Value {
        json!({"timestamp": "2026-12-07T07:15:21.972Z", "type": "event_msg",
               "payload": {"type": "token_count", "info": {"total_token_usage": {
                   "input_tokens": input, "cached_input_tokens": cached, "output_tokens": output}}}})
    }

    #[test]
    fn counts_what_the_running_totals_grew_by() {
        let mut state = FileState::default();
        let ctx = json!({"timestamp": "2026-12-07T07:00:00Z", "type": "turn_context", "payload": {"model": "gpt-6.1-terra"}});
        assert!(step(&ctx, &mut state).is_none());

        let (_, model, first) = step(&count(1000, 800, 50), &mut state).unwrap();
        assert_eq!(model, "gpt-6.1-terra");
        assert_eq!(
            (first.input, first.cache_read, first.output),
            (200, 800, 50)
        );

        // The same event repeated adds nothing.
        assert!(step(&count(1000, 800, 50), &mut state).is_none());

        let (_, _, second) = step(&count(1500, 1200, 80), &mut state).unwrap();
        assert_eq!(
            (second.input, second.cache_read, second.output),
            (100, 400, 30)
        );
    }
}
