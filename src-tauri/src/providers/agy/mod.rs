//! Antigravity CLI (agy): the Google AI plan's weekly meters.
//!
//! Runs agy's own `/usage` (`agy -p /usage`), which makes no model call and
//! uses agy's own sign-in, so no token passes through Tokai. The answer is
//! kept for five minutes: each run starts a process.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::providers::meter::{self, Meters};
use crate::providers::timefmt::{now_unix_ms, parse_iso_to_unix};
use crate::providers::{ProviderBundle, ProviderError, UsageLimit};

const REUSE_MS: u64 = 5 * 60 * 1000;
const RUN_TIMEOUT: Duration = Duration::from_secs(45);
const NOT_INSTALLED: &str = "Install Antigravity (agy), then run agy and sign in with Google.";

/// agy's folder: `AGY_HOME`, else `~/.gemini/antigravity-cli`.
pub(crate) fn base_dir() -> Result<PathBuf, ProviderError> {
    if let Some(dir) = std::env::var_os("AGY_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    Ok(crate::providers::paths::home()?
        .join(".gemini")
        .join("antigravity-cli"))
}

struct Cached {
    at_ms: u64,
    result: Result<Vec<UsageLimit>, ProviderError>,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

pub(super) fn collect_agy() -> Result<ProviderBundle, ProviderError> {
    if !base_dir()?.exists() {
        return Err(ProviderError::Missing(NOT_INSTALLED.into()));
    }
    let now_ms = now_unix_ms();
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    // Failures wait out the same five minutes, so a broken agy is not respawned every refresh.
    let fresh = cache.as_ref().filter(|c| now_ms < c.at_ms + REUSE_MS);
    let (result, at_ms) = match fresh {
        Some(c) => (c.result.clone(), c.at_ms),
        None => {
            let result = run_usage().and_then(|out| limits_from(&out));
            *cache = Some(Cached {
                at_ms: now_ms,
                result: result.clone(),
            });
            (result, now_ms)
        }
    };
    drop(cache);
    Ok(meter::bundle(
        Meters {
            id: "agy",
            name: "Antigravity",
            symbol: "Ag",
            plan: "Google AI",
            note: "Antigravity usage from agy /usage".into(),
            // A cached answer keeps its own age.
            updated_at: Some(format!("{}Z", at_ms / 1000)),
        },
        result?,
    ))
}

/// `agy -p /usage`, with a hard time limit. Never asks the model anything.
fn run_usage() -> Result<String, ProviderError> {
    let mut command = Command::new(agy_program());
    command
        .args(["-p", "/usage", "--print-timeout", "30s"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let (status, text) = run_bounded(command, RUN_TIMEOUT)?;
    if status.success() {
        Ok(text)
    } else {
        Err(ProviderError::Auth(
            "agy /usage failed. Run agy once and sign in with Google.".into(),
        ))
    }
}

/// Runs `command` and reads its stdout, all within `timeout`.
fn run_bounded(
    mut command: Command,
    timeout: Duration,
) -> Result<(std::process::ExitStatus, String), ProviderError> {
    // Its own process group, so a timeout can end everything agy started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            ProviderError::Missing(NOT_INSTALLED.into())
        } else {
            ProviderError::Io(format!("could not run agy: {err}"))
        }
    })?;
    let mut stdout = child.stdout.take();
    // The reader reports over a channel: a process agy started can keep stdout
    // open after agy exits, and the read must still end at the deadline.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(out) = stdout.as_mut() {
            let _ = out.take(1 << 20).read_to_string(&mut text);
        }
        let _ = tx.send(text);
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Ok(None) => {
                end_group(&mut child);
                let _ = child.wait();
                return Err(ProviderError::Io("agy /usage timed out".into()));
            }
            Err(err) => return Err(ProviderError::Io(format!("agy /usage failed: {err}"))),
        }
    };
    let text = rx
        .recv_timeout(timeout.saturating_sub(started.elapsed()))
        .map_err(|_| {
            // agy exited but something it started still holds stdout: end it too.
            end_group(&mut child);
            ProviderError::Io("agy /usage output did not end in time".into())
        })?;
    Ok((status, text))
}

/// Kill agy and, on Unix, every process left in its group.
fn end_group(child: &mut std::process::Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: kill(2) takes plain integers; a negative pid names the process
        // group agy leads (set by process_group(0)), and nothing else.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

/// `agy` on PATH, else where its installer puts it (a GUI launch often lacks `~/.local/bin`).
fn agy_program() -> PathBuf {
    let fallback = crate::providers::paths::home()
        .ok()
        .map(|home| home.join(".local").join("bin").join("agy"))
        .filter(|path| path.is_file());
    let on_path = std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths)
            .any(|dir| dir.join("agy").is_file() || dir.join("agy.exe").is_file())
    });
    match fallback {
        Some(path) if !on_path => path,
        _ => PathBuf::from("agy"),
    }
}

/// `/usage` rows are tab-separated: group, limit name, percent remaining, reset time.
/// Only the weekly rows are shown. A reset of 1970 means the meter has not started.
fn limits_from(text: &str) -> Result<Vec<UsageLimit>, ProviderError> {
    let limits: Vec<UsageLimit> = text
        .lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
            if cols.len() < 4 || !cols[1].to_ascii_lowercase().contains("weekly") {
                return None;
            }
            let left: f64 = cols[2].strip_suffix('%')?.trim().parse().ok()?;
            let resets_at = parse_iso_to_unix(cols[3]).filter(|at| *at > 0);
            let group = cols[0]
                .trim_end_matches(" models")
                .trim_end_matches(" Models");
            Some(meter::limit(
                &format!("{group} weekly"),
                100.0 - left,
                resets_at,
                Some(7 * 86_400),
            ))
        })
        .collect();
    if limits.is_empty() {
        return Err(ProviderError::Parse(
            "agy /usage printed no weekly limits. Run agy once and sign in with Google.".into(),
        ));
    }
    Ok(limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_process_left_holding_stdout_cannot_outlast_the_deadline() {
        // The direct child exits at once; a background process keeps stdout open.
        let pid_file = std::env::temp_dir().join(format!("tokai-agy-bg-{}", std::process::id()));
        let script = format!("sleep 30 & echo $! > {}; echo hi", pid_file.display());
        let mut command = Command::new("sh");
        command
            .args(["-c", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let started = Instant::now();
        let got = run_bounded(command, Duration::from_millis(500));
        assert!(got.is_err(), "the read past the deadline is an error");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "waited {:?}",
            started.elapsed()
        );
        // The background process was ended with agy's group, not left running.
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let _ = std::fs::remove_file(&pid_file);
        let gone = (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(25));
            // SAFETY: signal 0 only asks whether the process exists.
            unsafe { libc::kill(pid, 0) != 0 }
        });
        assert!(gone, "the process agy started is still running");
    }

    const SAMPLE: &str = "Gemini Models\tWeekly Limit Remaining\t65%\t2026-12-12T23:18:51Z\n\
Gemini Models\tFive Hour Limit Remaining\t97%\t2026-12-08T07:07:11Z\n\
Claude and GPT models\tWeekly Limit Remaining\t100%\t1970-01-01T00:00:00Z\n\
Claude and GPT models\tFive Hour Limit Remaining\t100%\t1970-01-01T00:00:00Z\n";

    #[test]
    fn shows_each_weekly_group_and_skips_the_five_hour_rows() {
        let limits = limits_from(SAMPLE).unwrap();
        let rows: Vec<_> = limits
            .iter()
            .map(|l| (l.label.as_str(), l.used_percent))
            .collect();
        assert_eq!(rows, [("Gemini weekly", 35), ("Claude and GPT weekly", 0)]);
        assert_eq!(
            limits[0].resets_at,
            parse_iso_to_unix("2026-12-12T23:18:51Z")
        );
        assert_eq!(limits[1].resets_at, None, "1970 means no reset yet");
        assert_eq!(limits[1].resets_in, "n/a");
    }

    #[test]
    fn output_without_weekly_rows_is_an_error_not_zeroes() {
        assert!(limits_from("").is_err());
        assert!(limits_from("Please sign in\n").is_err());
        assert!(limits_from("A\tWeekly Limit Remaining\tn/a\t2026-12-12T00:00:00Z").is_err());
    }

    #[test]
    fn reads_live_agy_usage_when_installed() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        match collect_agy() {
            Ok(bundle) => log!(
                "agy ok limits={:?}",
                bundle
                    .provider
                    .limits
                    .iter()
                    .map(|l| format!("{} {}% {}", l.label, l.used_percent, l.resets_in))
                    .collect::<Vec<_>>()
            ),
            Err(err) => log!("agy usage skipped: {err}"),
        }
    }
}
