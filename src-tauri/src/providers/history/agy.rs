//! Antigravity CLI (agy): one SQLite file per conversation, rows of protobuf.
//! Each `gen_metadata` row is one model call with its usage; the first step it
//! produced carries the time. Files are opened read-only and resumed from the
//! next unread row, so a refresh reads only new calls.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::proto::Message;
use super::{add_to, load_index, save_index, HourBucket, SourceRead, Tokens, Totals};

const INDEX: &str = "history-agy";
const VERSION: u32 = 1;
/// A conversation changed this recently may still be writing its steps.
const LIVE_SECS: i64 = 600;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, Cursor>,
    totals: Totals,
}

/// How far one conversation file has been read.
#[derive(Default, Clone, Serialize, Deserialize)]
struct Cursor {
    /// Modified time and size when last read; an unchanged file is skipped.
    stamp: String,
    /// First `gen_metadata` row not yet counted.
    next_idx: i64,
}

pub fn read(since: i64, now: i64) -> SourceRead {
    let root = match crate::providers::agy::base_dir() {
        Ok(base) if base.join("conversations").is_dir() => base.join("conversations"),
        _ => return SourceRead::not_set_up("agy", "No Antigravity conversations on this machine."),
    };
    let mut index: Index = load_index(INDEX, VERSION);
    index.version = VERSION;
    let mut totals = std::mem::take(&mut index.totals).into_map();

    let files = recent_conversations(&root, since);
    let mut failed = 0;
    for (n, (path, modified, stamp)) in files.iter().enumerate() {
        let key = path.to_string_lossy().to_string();
        let mut cursor = index.files.remove(&key).unwrap_or_default();
        if cursor.stamp != *stamp {
            let live = now - modified < LIVE_SECS;
            match read_file(path, cursor.next_idx, since, live, &mut totals) {
                Ok(next_idx) => {
                    cursor.next_idx = next_idx;
                    // A live file is looked at again next time, even if it then stops changing.
                    cursor.stamp = if live { String::new() } else { stamp.clone() };
                }
                Err(_) => failed += 1,
            }
        }
        index.files.insert(key, cursor);
        // A first scan can take a while; keep progress if Tokai quits midway.
        if n % 100 == 99 {
            index.totals = Totals::from_map(totals.clone(), since);
            save_index(INDEX, &index);
        }
    }

    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|(p, _, _)| p.to_string_lossy().to_string())
        .collect();
    index.files.retain(|k, _| live.contains(k));
    index.totals = Totals::from_map(totals, since);
    save_index(INDEX, &index);

    let note = if failed > 0 {
        format!(
            "{} conversations read, {failed} unreadable",
            files.len() - failed
        )
    } else {
        format!("{} conversations read", files.len())
    };
    SourceRead::ok("agy", index.totals.buckets, note)
}

/// `*.db` conversation files changed at or after `since`, with their change
/// time and a stamp (database plus WAL time and size).
fn recent_conversations(root: &Path, since: i64) -> Vec<(PathBuf, i64, String)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let stat = |path: &Path| {
        let meta = std::fs::metadata(path).ok()?;
        let secs = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs() as i64;
        Some((secs, meta.len()))
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "db"))
        .filter_map(|path| {
            let (db_secs, db_len) = stat(&path)?;
            let (wal_secs, wal_len) =
                stat(&PathBuf::from(format!("{}-wal", path.display()))).unwrap_or((0, 0));
            let modified = db_secs.max(wal_secs);
            (modified >= since)
                .then(|| (path, modified, format!("{modified}-{}", db_len + wal_len)))
        })
        .collect()
}

/// What a call's first step says about its time.
enum Step {
    At(i64),
    /// The step row exists but carries no time: it never will.
    Untimed,
    /// The step row is not written yet.
    NotYet,
}

/// One `gen_metadata` row.
enum Call {
    Turn(i64, String, Tokens),
    /// Usage is recorded but its steps are not: a live conversation is still writing.
    Pending,
    /// Nothing to count (no usage, no steps).
    Skip,
}

/// Counts the calls from `from_idx` on and returns the next unread row. In a
/// live conversation, a call whose steps are not written yet holds the cursor back.
fn read_file(
    path: &Path,
    from_idx: i64,
    since: i64,
    live: bool,
    totals: &mut HashMap<(i64, String), HourBucket>,
) -> rusqlite::Result<i64> {
    let db = super::sqlite::open_read_only(path)?;
    let mut step = db.prepare("SELECT metadata FROM steps WHERE idx = ?1")?;
    let mut calls =
        db.prepare("SELECT idx, data FROM gen_metadata WHERE idx >= ?1 ORDER BY idx")?;
    let mut rows = calls.query([from_idx])?;
    let mut next = from_idx;
    while let Some(row) = rows.next()? {
        let idx: i64 = row.get(0)?;
        let data: Vec<u8> = row.get::<_, Option<Vec<u8>>>(1)?.unwrap_or_default();
        let step_time = |step_idx: u64| match step
            .query_row([step_idx as i64], |r| r.get::<_, Option<Vec<u8>>>(0))
        {
            Ok(meta) => meta
                .and_then(|m| Some(Message::parse(&m).sub(1)?.int(1) as i64))
                .filter(|t| *t > 0)
                .map_or(Step::Untimed, Step::At),
            Err(_) => Step::NotYet,
        };
        match parse_call(&data, step_time) {
            Call::Turn(at, model, tokens) => {
                if at >= since {
                    add_to(totals, "agy", &model, at, &tokens);
                }
            }
            Call::Pending if live => break,
            Call::Pending | Call::Skip => {}
        }
        next = idx + 1;
    }
    Ok(next)
}

/// One model call; `step_time` looks up a step by index.
fn parse_call(data: &[u8], step_time: impl FnOnce(u64) -> Step) -> Call {
    let top = Message::parse(data);
    let (Some(call), Some(first_step)) = (top.sub(1), top.repeated(2).first().copied()) else {
        return Call::Skip;
    };
    let Some(usage) = call.sub(4) else {
        return Call::Skip;
    };
    let at = match step_time(first_step) {
        Step::At(at) => at,
        Step::NotYet => return Call::Pending,
        Step::Untimed => return Call::Skip,
    };
    let model = Some(call.text(19))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "unknown".into());
    Call::Turn(
        at,
        model,
        Tokens {
            input: usage.int(2),
            output: usage.int(3),
            cache_write: usage.int(4),
            cache_read: usage.int(5),
            requests: 1,
            cents: 0.0,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }
    fn int_field(field: u64, v: u64) -> Vec<u8> {
        [varint(field << 3), varint(v)].concat()
    }
    fn bytes_field(field: u64, b: &[u8]) -> Vec<u8> {
        [varint(field << 3 | 2), varint(b.len() as u64), b.to_vec()].concat()
    }

    /// A model call: usage (input, output, cache write, cache read) and the steps it made.
    fn call(model: &str, usage: [u64; 4], steps: &[u64]) -> Vec<u8> {
        let usage_msg = [
            int_field(2, usage[0]),
            int_field(3, usage[1]),
            int_field(4, usage[2]),
            int_field(5, usage[3]),
        ]
        .concat();
        let gen = [
            bytes_field(4, &usage_msg),
            bytes_field(19, model.as_bytes()),
        ]
        .concat();
        let packed: Vec<u8> = steps.iter().flat_map(|s| varint(*s)).collect();
        [bytes_field(1, &gen), bytes_field(2, &packed)].concat()
    }

    fn step_meta(seconds: u64) -> Vec<u8> {
        bytes_field(1, &int_field(1, seconds))
    }

    #[test]
    fn each_model_call_is_one_turn_with_the_time_of_its_first_step() {
        let data = call("gemini-3.5-pro", [100, 20, 5, 900], &[7, 8]);
        let Call::Turn(at, model, t) = parse_call(&data, |idx| {
            assert_eq!(idx, 7);
            Step::At(1_796_186_520)
        }) else {
            panic!("a turn");
        };
        assert_eq!((at, model.as_str()), (1_796_186_520, "gemini-3.5-pro"));
        assert_eq!(
            (t.input, t.output, t.cache_write, t.cache_read),
            (100, 20, 5, 900)
        );
        assert_eq!(t.requests, 1);
        assert!(matches!(parse_call(&data, |_| Step::NotYet), Call::Pending));
        assert!(matches!(parse_call(&data, |_| Step::Untimed), Call::Skip));
        assert!(matches!(
            parse_call(&bytes_field(1, &[]), |_| Step::At(1)),
            Call::Skip
        ));
    }

    #[test]
    fn reads_a_conversation_and_resumes_after_the_last_call() {
        let dir = std::env::temp_dir().join(format!("tokai-agy-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c1.db");
        let _ = std::fs::remove_file(&path);
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, metadata BLOB);
             CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);",
        )
        .unwrap();
        let add = |idx: i64, step: i64, seconds: Option<u64>, usage: [u64; 4]| {
            if let Some(s) = seconds {
                db.execute("INSERT INTO steps VALUES (?1, 0, ?2)", (step, step_meta(s)))
                    .unwrap();
            }
            db.execute(
                "INSERT INTO gen_metadata VALUES (?1, ?2, 0)",
                (idx, call("m", usage, &[step as u64])),
            )
            .unwrap();
        };
        add(0, 1, Some(1_796_186_520), [10, 1, 0, 100]);
        add(1, 2, Some(1_796_186_530), [20, 2, 0, 200]);
        add(2, 3, None, [30, 3, 0, 300]); // steps not written yet

        let mut totals = HashMap::new();
        // Live file: the unfinished call holds the cursor back.
        let next = read_file(&path, 0, 0, true, &mut totals).unwrap();
        assert_eq!(next, 2);
        let sum = |t: &HashMap<(i64, String), HourBucket>| {
            t.values()
                .fold((0, 0), |a, b| (a.0 + b.input, a.1 + b.requests))
        };
        assert_eq!(sum(&totals), (30, 2));

        // The steps arrive; the next read adds only the third call.
        db.execute(
            "INSERT INTO steps VALUES (3, 0, ?1)",
            [step_meta(1_796_186_540)],
        )
        .unwrap();
        let next = read_file(&path, next, 0, true, &mut totals).unwrap();
        assert_eq!(next, 3);
        assert_eq!(sum(&totals), (60, 3));

        // A call whose step has no time never will: skipped, even while live.
        db.execute("INSERT INTO steps VALUES (4, 0, NULL)", [])
            .unwrap();
        db.execute(
            "INSERT INTO gen_metadata VALUES (3, ?1, 0)",
            [call("m", [40, 4, 0, 400], &[4])],
        )
        .unwrap();
        let next = read_file(&path, next, 0, true, &mut totals).unwrap();
        assert_eq!(next, 4);
        assert_eq!(sum(&totals), (60, 3));

        // Calls older than the window are skipped.
        let mut old = HashMap::new();
        read_file(&path, 0, 1_796_186_535, false, &mut old).unwrap();
        assert_eq!(sum(&old), (30, 1));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
