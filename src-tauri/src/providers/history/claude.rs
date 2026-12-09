//! Claude Code transcripts: every assistant reply records its model and token
//! usage. A reply is written several times while it streams (identical usage
//! each time), and resumed sessions copy earlier replies into new files, so
//! replies are counted once by message id + request id.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

pub(super) use super::claude_line::parse;
use super::claude_line::{reply_of, ClaudeLine, Reply};
use super::leaks::{ClaudeScan, Leaks};
use super::sessions::project_name;
use super::stats::FileStats;
use super::tail::has;
use super::{
    add_to, load_index, read_new_lines, recent_jsonl, save_index, FileCursor, SourceRead, Totals,
};
use serde::{Deserialize, Serialize};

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
    // Files are read on worker threads a chunk at a time, then counted in file
    // order, so a reply copied into several files still counts in the first.
    for chunk in files.chunks(CHUNK) {
        let jobs: Vec<(PathBuf, FileCursor)> = chunk
            .iter()
            .map(|path| {
                let key = path.to_string_lossy().to_string();
                (path.clone(), index.files.remove(&key).unwrap_or_default())
            })
            .collect();
        for read in read_parallel(jobs, since) {
            failed += usize::from(read.failed);
            let key = read.path.to_string_lossy().to_string();
            let cursor = count_file(read, &mut index.seen, &mut totals, since);
            index.files.insert(key, cursor);
        }
        // A first scan can take a while; keep progress if Tokai quits midway.
        index.totals = Totals::from_map(totals.clone(), since);
        save_index(INDEX, &index);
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

/// Files read in parallel per chunk; progress is saved after each chunk.
const CHUNK: usize = 64;

/// What one transcript's appended lines hold, read on a worker thread.
struct FileRead {
    path: PathBuf,
    cursor: FileCursor,
    /// Replies in file order, not yet deduplicated.
    replies: Vec<Reply>,
    leaks: Leaks,
    project: Option<String>,
    failed: bool,
}

/// Read every job on up to 8 threads; the reads come back in job order.
fn read_parallel(jobs: Vec<(PathBuf, FileCursor)>, since: i64) -> Vec<FileRead> {
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, 8)
        .min(jobs.len());
    let queue = Mutex::new(jobs.into_iter().enumerate().rev().collect::<Vec<_>>());
    let next = || queue.lock().ok().and_then(|mut q| q.pop());
    let mut reads: Vec<(usize, FileRead)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some((n, (path, cursor))) = next() {
                        done.push((n, read_file(path, cursor, since)));
                    }
                    done
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .flatten()
            .collect()
    });
    reads.sort_by_key(|(n, _)| *n);
    reads.into_iter().map(|(_, read)| read).collect()
}

/// Parse a transcript's appended lines once each: replies, project and leak counts.
fn read_file(path: PathBuf, mut cursor: FileCursor, since: i64) -> FileRead {
    // A file that shrank was rewritten: its stats go with the old cursor.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() < cursor.offset) {
        cursor = FileCursor::default();
    }
    let mut scan = ClaudeScan::default();
    let mut replies = Vec::new();
    let mut project = None;
    let mut need_project = cursor.stats.project.is_empty();
    let needles: [&[u8]; 2] = [b"\"usage\"", b"\"type\":\"user\""];
    let result = read_new_lines(&path, &mut cursor, &needles, |raw| {
        let leak = ClaudeScan::wants(raw);
        let usage = has(raw, b"\"usage\"");
        let cwd = need_project && has(raw, b"\"cwd\"");
        if !(leak || usage || cwd) {
            return;
        }
        let Ok(line) = serde_json::from_slice::<ClaudeLine>(raw) else {
            // An odd line the typed read rejects: still count its tokens the old way.
            replies.extend(usage.then(|| parse(raw, since)).flatten());
            return;
        };
        if leak {
            scan.parsed(&line);
        }
        if cwd {
            let name = project_name(line.cwd.as_deref());
            need_project = name.is_empty();
            project = (!name.is_empty()).then_some(name);
        }
        if usage {
            replies.extend(reply_of(&line, since));
        }
    });
    FileRead {
        path,
        cursor,
        replies,
        leaks: scan.leaks,
        project,
        failed: result.is_err(),
    }
}

/// Count a file's replies once each and fold them into its session stats.
fn count_file(
    read: FileRead,
    seen: &mut HashMap<u64, i64>,
    totals: &mut HashMap<(i64, String), super::HourBucket>,
    since: i64,
) -> FileCursor {
    let mut cursor = read.cursor;
    let mut stats = std::mem::take(&mut cursor.stats);
    if let Some(project) = read.project {
        stats.project = project;
    }
    for (hash, at, model, tokens) in read.replies {
        if let Some(hash) = hash {
            if seen.contains_key(&hash) {
                continue;
            }
            seen.insert(hash, at);
        }
        add_to(totals, "claude", &model, at, &tokens);
        let context = tokens.input + tokens.cache_read + tokens.cache_write;
        stats.turn(at, &tokens, context);
    }
    if cursor.offset > 0 {
        stats.add_leaks(read.leaks, Leaks::default());
        stats.forget_before(since);
        cursor.stats = stats;
    }
    cursor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::timefmt::parse_iso_to_unix;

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
    fn parallel_reads_count_a_copied_reply_once_in_file_order() {
        let dir = std::env::temp_dir().join(format!("tokai-claude-par-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let reply = |id: &str| {
            format!(
                r#"{{"type":"assistant","timestamp":"2026-12-07T17:00:00Z","requestId":"r-{id}","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":10,"output_tokens":1}},"content":[{{"type":"tool_use","id":"t-{id}","name":"Read","input":{{}}}}]}}}}"#
            )
        };
        // A resumed session copies the first file's reply; an odd line still counts its tokens.
        let first = format!("{{\"type\":\"user\",\"cwd\":\"/work/tokai\",\"message\":{{\"content\":\"go\"}}}}\n{}\n", reply("a"));
        let odd = r#"{"type":"assistant","timestamp":"2026-12-07T17:05:00Z","message":{"id":"c","model":"claude-opus-5-5","usage":{"input_tokens":5},"content":[{"type":"tool_use","input":"not an object"}]}}"#;
        let second = format!("{}\n{}\n{odd}\n", reply("a"), reply("b"));
        let files: Vec<PathBuf> = [first, second]
            .iter()
            .enumerate()
            .map(|(n, body)| {
                let path = dir.join(format!("{n}.jsonl"));
                std::fs::write(&path, body).unwrap();
                path
            })
            .collect();
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let jobs = files
            .iter()
            .map(|p| (p.clone(), FileCursor::default()))
            .collect();
        let (mut seen, mut totals) = (HashMap::new(), HashMap::new());
        let cursors: Vec<FileCursor> = read_parallel(jobs, since)
            .into_iter()
            .map(|read| count_file(read, &mut seen, &mut totals, since))
            .collect();
        let _ = std::fs::remove_dir_all(&dir);

        let input: u64 = totals.values().map(|b| b.input).sum();
        assert_eq!(
            input,
            10 + 10 + 5,
            "reply a counted once, b and the odd line once each"
        );
        assert_eq!(cursors[0].stats.project, "tokai");
        assert_eq!(
            (cursors[0].stats.leaks.turns, cursors[0].stats.leaks.prompts),
            (1, 1)
        );
        assert_eq!(
            cursors[1].stats.leaks.turns, 2,
            "the copy of a is not the second file's turn"
        );
        assert_eq!(
            cursors[1].stats.leaks.reads, 2,
            "each file counts its own tool calls"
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
