//! Claude Code transcripts: every assistant reply records its model and token
//! usage. A reply is written several times while it streams (identical usage
//! each time), and resumed sessions copy earlier replies into new files, so
//! replies are counted once by message id + request id.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::leaks::{ClaudeScan, Leaks};
use super::sessions::project_name;
use super::stats::FileStats;
use super::tail::has;
use super::{
    add_to, load_index, read_new_lines, recent_jsonl, save_index, FileCursor, SourceRead, Tokens,
    Totals,
};
use crate::providers::timefmt::parse_iso_to_unix;

const INDEX: &str = "history-claude";
/// 3: file cursors carry session stats, so every transcript is read again once.
const VERSION: u32 = 3;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, FileCursor>,
    /// Reply key hash -> hour it was counted in, so it is counted once.
    seen: HashMap<u64, i64>,
    totals: Totals,
}

#[derive(Deserialize)]
struct Line {
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
}

/// Where Claude Code keeps transcripts: `CLAUDE_CONFIG_DIR`, `~/.claude`, and
/// the XDG-style `~/.config/claude` newer versions use.
pub(super) fn roots() -> Vec<PathBuf> {
    roots_from(
        std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
        crate::providers::paths::home().ok(),
        crate::providers::paths::config(),
    )
}

fn roots_from(
    env: Option<PathBuf>,
    home: Option<PathBuf>,
    config: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(dir) = env {
        roots.push(dir.join("projects"));
    }
    if let Some(home) = &home {
        roots.push(home.join(".claude").join("projects"));
    }
    if let Some(config) = config {
        roots.push(config.join("claude").join("projects"));
    }
    // macOS: config() is Application Support, but ~/.config/claude is used too.
    if let Some(home) = home {
        roots.push(home.join(".config").join("claude").join("projects"));
    }
    // The same folder can arrive by two routes (CLAUDE_CONFIG_DIR and XDG).
    let mut seen = std::collections::HashSet::new();
    roots
        .into_iter()
        .filter(|r| r.is_dir())
        .filter(|r| seen.insert(std::fs::canonicalize(r).unwrap_or_else(|_| r.clone())))
        .collect()
}

pub(super) fn read(since: i64, _now: i64) -> SourceRead {
    let roots = roots();
    if roots.is_empty() {
        return SourceRead::not_set_up("claude", "No Claude Code transcripts on this machine.");
    }
    let mut index: Index = load_index(INDEX, VERSION);
    index.version = VERSION;
    let mut totals = std::mem::take(&mut index.totals).into_map();

    let files: Vec<PathBuf> = roots.iter().flat_map(|r| recent_jsonl(r, since)).collect();
    let mut failed = 0;
    for (n, path) in files.iter().enumerate() {
        let key = path.to_string_lossy().to_string();
        let mut cursor = index.files.remove(&key).unwrap_or_default();
        let seen = &mut index.seen;
        let mut scan = ClaudeScan::default();
        let mut stats = std::mem::take(&mut cursor.stats);
        let needles: [&[u8]; 2] = [b"\"usage\"", b"\"type\":\"user\""];
        let result = read_new_lines(path, &mut cursor, &needles, |raw| {
            scan.line(raw);
            if stats.project.is_empty() && has(raw, b"\"cwd\"") {
                stats.project = project_of(raw);
            }
            if !has(raw, b"\"usage\"") {
                return;
            }
            if let Some((hash, at, model, tokens)) = parse(raw, since) {
                if let Some(hash) = hash {
                    if seen.contains_key(&hash) {
                        return;
                    }
                    seen.insert(hash, at);
                }
                add_to(&mut totals, "claude", &model, at, &tokens);
                let context = tokens.input + tokens.cache_read + tokens.cache_write;
                stats.turn(at, &tokens, context);
            }
        });
        // A rewritten file starts over: its old stats went with the old cursor.
        if cursor.offset > 0 {
            stats.add_leaks(scan.leaks, Leaks::default());
            stats.forget_before(since);
            cursor.stats = stats;
        }
        if result.is_err() {
            failed += 1;
        }
        index.files.insert(key, cursor);
        // A first scan can take a while; keep progress if Tokai quits midway.
        if n % 100 == 99 {
            index.totals = Totals::from_map(totals.clone(), since);
            save_index(INDEX, &index);
        }
    }

    // Forget files and replies that have aged out of the window.
    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    index.files.retain(|k, _| live.contains(k));
    index.seen.retain(|_, hour| *hour >= since);
    index.totals = Totals::from_map(totals, since);
    save_index(INDEX, &index);
    let stats = index
        .files
        .iter()
        .map(|(path, cursor)| FileStats {
            source: "claude",
            path: path.clone(),
            stats: cursor.stats.clone(),
        })
        .collect();

    let note = if failed > 0 {
        format!(
            "{} transcripts read, {failed} unreadable",
            files.len() - failed
        )
    } else {
        format!("{} transcripts read", files.len())
    };
    SourceRead {
        stats,
        ..SourceRead::ok("claude", index.totals.buckets, note)
    }
}

/// The project folder a user line's `cwd` names.
fn project_of(raw: &[u8]) -> String {
    #[derive(Deserialize)]
    struct Cwd {
        cwd: Option<String>,
    }
    let cwd = serde_json::from_slice::<Cwd>(raw).ok().and_then(|l| l.cwd);
    project_name(cwd.as_deref())
}

/// (dedup hash, unix seconds, model, tokens) for one assistant reply.
pub(super) fn parse(raw: &[u8], since: i64) -> Option<(Option<u64>, i64, String, Tokens)> {
    let line: Line = serde_json::from_slice(raw).ok()?;
    let message = line.message?;
    let usage = message.usage?;
    let model = message
        .model
        .filter(|m| !m.is_empty() && m != "<synthetic>")?;
    let at = parse_iso_to_unix(line.timestamp.as_deref()?)?;
    if at < since {
        return None;
    }
    let hash = match (&message.id, &line.request_id) {
        (None, None) => None,
        (id, req) => {
            let digest = Sha256::digest(format!(
                "{}|{}",
                id.as_deref().unwrap_or(""),
                req.as_deref().unwrap_or("")
            ));
            Some(u64::from_le_bytes(digest[..8].try_into().ok()?))
        }
    };
    let tokens = Tokens {
        input: usage.input_tokens.unwrap_or(0),
        output: usage.output_tokens.unwrap_or(0),
        cache_read: usage.cache_read_input_tokens.unwrap_or(0),
        cache_write: usage.cache_creation_input_tokens.unwrap_or(0),
        requests: 1,
        cents: 0.0,
    };
    Some((hash, at, model, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_transcript_folder_is_read_once_and_xdg_is_found_everywhere() {
        let home = std::env::temp_dir().join(format!("tokai-a06-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let xdg = home.join(".config").join("claude");
        std::fs::create_dir_all(xdg.join("projects")).unwrap();
        std::fs::create_dir_all(home.join(".claude").join("projects")).unwrap();
        // Linux: CLAUDE_CONFIG_DIR names the same XDG folder paths::config() gives.
        let linux = roots_from(
            Some(xdg.clone()),
            Some(home.clone()),
            Some(home.join(".config")),
        );
        // macOS: paths::config() is Application Support; ~/.config/claude still holds transcripts.
        let mac = roots_from(
            None,
            Some(home.clone()),
            Some(home.join("Library/Application Support")),
        );
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(linux.len(), 2, "a folder read twice: {linux:?}");
        assert!(
            mac.contains(&xdg.join("projects")),
            "~/.config/claude missed: {mac:?}"
        );
    }

    #[test]
    fn parses_a_reply_and_skips_synthetic_or_old_ones() {
        let line = br#"{"type":"assistant","timestamp":"2026-12-07T17:26:47.457Z","requestId":"req_1","message":{"id":"msg_1","model":"claude-opus-5-5","usage":{"input_tokens":3,"output_tokens":40,"cache_read_input_tokens":1000,"cache_creation_input_tokens":200}}}"#;
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let (hash, at, model, tokens) = parse(line, since).expect("reply");
        assert!(hash.is_some());
        assert_eq!(model, "claude-opus-5-5");
        assert_eq!(at, parse_iso_to_unix("2026-12-07T17:26:47Z").unwrap());
        assert_eq!(
            (
                tokens.input,
                tokens.output,
                tokens.cache_read,
                tokens.cache_write
            ),
            (3, 40, 1000, 200)
        );

        let synthetic = br#"{"timestamp":"2026-12-07T17:26:47Z","message":{"model":"<synthetic>","usage":{"input_tokens":1}}}"#;
        assert!(parse(synthetic, since).is_none());
        let old = br#"{"timestamp":"2026-11-01T00:00:00Z","message":{"model":"claude-opus-5-5","usage":{"input_tokens":1}}}"#;
        assert!(parse(old, since).is_none());
        let user_text = br#"{"timestamp":"2026-12-07T17:26:47Z","message":"usage is a word here"}"#;
        assert!(parse(user_text, since).is_none());
    }
}
