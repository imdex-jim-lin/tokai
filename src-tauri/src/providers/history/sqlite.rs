//! Read-only SQLite opens that leave the other tool's folder untouched.
//!
//! A plain read-only open of a WAL database creates `-wal` and `-shm` files
//! when they are missing, and cannot remove them. A database with nothing in
//! its WAL has nothing live to miss, so it opens `immutable`, which writes no
//! file at all. One with WAL content (its tool is writing) opens normally.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

pub(crate) fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    let wal = std::fs::metadata(format!("{}-wal", path.display())).map_or(0, |m| m.len());
    let db = if wal == 0 {
        Connection::open_with_flags(
            immutable_uri(path),
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?
    } else {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?
    };
    // The tool may be writing; wait briefly instead of failing on a busy lock.
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    Ok(db)
}

/// `file:/home/me/a b.db?immutable=1`, with the path percent-encoded. A
/// relative path is made absolute first, as the plain open would resolve it.
fn immutable_uri(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = path.to_string_lossy();
    #[cfg(windows)]
    let text = text.replace('\\', "/");
    let mut uri = String::from("file:");
    if !text.starts_with('/') {
        uri.push('/'); // Windows drive paths: file:/C:/…
    }
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri.push_str("?immutable=1");
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_without_creating_wal_files_and_encodes_the_path() {
        #[cfg(not(windows))]
        assert_eq!(
            immutable_uri(Path::new("/tmp/a b/c#1.db")),
            "file:/tmp/a%20b/c%231.db?immutable=1"
        );
        #[cfg(windows)]
        assert_eq!(
            immutable_uri(Path::new("C:\\Users\\me\\x.db")),
            "file:/C:/Users/me/x.db?immutable=1"
        );

        let dir = std::env::temp_dir().join(format!("tokai-sqlite-ro-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a b.db");
        let _ = std::fs::remove_file(&path);
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE t (x); INSERT INTO t VALUES (7);",
            )
            .unwrap();
        }
        // The writer closed cleanly: no sidecar files are left to read.
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
        let db = open_read_only(&path).unwrap();
        let x: i64 = db.query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(x, 7);
        drop(db);
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["a b.db"], "the read left nothing behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_relative_path_opens_the_same_file() {
        // Tests run in the crate folder; a relative path stays relative to it.
        let rel = format!("target/tokai-x04-{}.db", std::process::id());
        let path = Path::new(&rel);
        let _ = std::fs::remove_file(path);
        Connection::open(path)
            .unwrap()
            .execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (7);")
            .unwrap();
        let read = open_read_only(path)
            .and_then(|db| db.query_row("SELECT x FROM t", [], |r| r.get::<_, i64>(0)));
        let _ = std::fs::remove_file(path);
        assert_eq!(read.ok(), Some(7));
    }
}
