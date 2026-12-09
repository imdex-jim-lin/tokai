//! Bounded reads of large, append-only log files: a window, the tail, its
//! complete lines, and the time of the last event. Shared by the Active agents
//! readers (`sessions.rs`), leak counts and Codex thread names.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::providers::timefmt::parse_iso_to_unix;

pub(super) const PROBE_BYTES: u64 = 64 << 10;
/// Most a session read takes from the end of a transcript.
pub(super) const TAIL_BYTES: u64 = 4 << 20;

pub(super) fn has(line: &[u8], needle: &[u8]) -> bool {
    memchr::memmem::find(line, needle).is_some()
}

pub(super) fn modified(entry: &fs::DirEntry) -> Option<i64> {
    let secs = entry
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(secs as i64)
}

/// Up to `len` bytes from `start`, and how many bytes the file had.
pub(super) fn read_window(path: &Path, start: u64, len: u64) -> io::Result<(Vec<u8>, u64)> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(start.min(size)))?;
    let mut buf = Vec::new();
    file.take(len).read_to_end(&mut buf)?;
    Ok((buf, size))
}

/// The last `len` bytes and where they start. A window that starts mid-file
/// begins inside a line, so callers skip the first piece.
pub(super) fn read_tail(path: &Path, len: u64) -> io::Result<(Vec<u8>, u64)> {
    let size = fs::metadata(path)?.len();
    let start = size.saturating_sub(len);
    let (buf, _) = read_window(path, start, len)?;
    Ok((buf, start))
}

pub(super) fn lines(buf: &[u8], skip_first: bool) -> impl DoubleEndedIterator<Item = &[u8]> {
    let mut parts = buf.split(|b| *b == b'\n');
    if skip_first {
        parts.next();
    }
    parts.filter(|line| !line.is_empty())
}

/// Unix seconds of the last `"timestamp":"..."` near the end of the file. A
/// few huge lines in a row can push it out of the first 64 KB, so the window
/// widens up to the tail size; past that the file counts as idle.
pub(super) fn last_event(path: &Path) -> Option<i64> {
    const KEY: &[u8] = b"\"timestamp\":\"";
    for len in [PROBE_BYTES, 1 << 20, TAIL_BYTES] {
        let (buf, _) = read_tail(path, len).ok()?;
        // Complete lines only: a record still being written can hold half a
        // timestamp. Walk back past any value that does not parse.
        let mut hay = &buf[..memchr::memrchr(b'\n', &buf).unwrap_or(0)];
        while let Some(i) = memchr::memmem::rfind(hay, KEY) {
            let value = &hay[i + KEY.len()..];
            let at = value
                .iter()
                .position(|b| *b == b'"')
                .and_then(|end| std::str::from_utf8(&value[..end]).ok())
                .and_then(parse_iso_to_unix);
            if at.is_some() {
                return at;
            }
            hay = &hay[..i];
        }
    }
    None
}

/// `.jsonl` files under `root` modified at or after `since` (unix seconds).
pub(super) fn recent_jsonl(root: &Path, since: i64) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(root, since, &mut out, 0);
    out
}

fn walk(dir: &Path, since: i64, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            walk(&path, since, out, depth + 1);
        } else if path.extension().is_some_and(|ext| ext == "jsonl") {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            if modified >= since {
                out.push(path);
            }
        }
    }
}
