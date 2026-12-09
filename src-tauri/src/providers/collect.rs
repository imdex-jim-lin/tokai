//! Reading every provider side by side, with a deadline, so one slow or
//! stuck tool never holds up the others or piles up threads.

use std::sync::atomic::{AtomicBool, Ordering};

use super::{merge_results, Collected, ProviderError, UsageSnapshot, PROVIDERS, PROVIDER_COUNT};

/// Collects every provider side by side, so the slowest one sets the refresh
/// time, not the sum. Each time one answers while others are still working,
/// `on_partial` gets the snapshot so far, with the rest listed in `pending`:
/// a first launch fills in tool by tool.
pub(crate) fn collect_usage_snapshot_with(on_partial: impl Fn(&UsageSnapshot)) -> UsageSnapshot {
    collect_all(
        PROVIDERS.map(|def| def.collect),
        COLLECT_DEADLINE,
        &RUNNING,
        on_partial,
    )
}

/// Which providers have a read still going. A read that hangs past the
/// deadline (a locked keyring waiting on a prompt, a stuck child process)
/// keeps its thread; the next refreshes skip that tool instead of starting
/// another, so a long run cannot pile up threads.
static RUNNING: [AtomicBool; PROVIDER_COUNT] = [const { AtomicBool::new(false) }; PROVIDER_COUNT];

/// Only the tools in `sources`; the rest count as not set up. For `tokai --mcp`.
pub(crate) fn collect_sources(sources: &[&str]) -> UsageSnapshot {
    let skip: fn() -> Collected = || Err(ProviderError::Missing(String::new()));
    let collects = PROVIDERS.map(|d| {
        if sources.contains(&d.source) {
            d.collect
        } else {
            skip
        }
    });
    collect_all(collects, COLLECT_DEADLINE, &RUNNING, |_| {})
}

/// The panel waits 60 s for a refresh; collection stops waiting before that.
const COLLECT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(50);

pub(super) fn collect_all(
    collects: [fn() -> Collected; PROVIDER_COUNT],
    deadline: std::time::Duration,
    running: &'static [AtomicBool; PROVIDER_COUNT],
    on_partial: impl Fn(&UsageSnapshot),
) -> UsageSnapshot {
    let mut results: [Option<Collected>; PROVIDER_COUNT] = Default::default();
    let (tx, rx) = std::sync::mpsc::channel::<(usize, Collected)>();
    for (index, collect) in collects.into_iter().enumerate() {
        let def = &PROVIDERS[index];
        if running[index].swap(true, Ordering::SeqCst) {
            results[index] = Some(Err(ProviderError::Io(format!(
                "{} is still answering an earlier refresh",
                def.name
            ))));
            continue;
        }
        let source = def.source;
        let tx = tx.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(collect)
                .unwrap_or_else(|_| Err(ProviderError::Io(format!("{source} collector panicked"))));
            running[index].store(false, Ordering::SeqCst);
            let _ = tx.send((index, result));
        });
    }
    drop(tx);
    let start = std::time::Instant::now();
    while results.iter().any(Option::is_none) {
        let left = deadline.saturating_sub(start.elapsed());
        let Ok((index, result)) = rx.recv_timeout(left) else {
            break;
        };
        log_result(PROVIDERS[index].source, &result);
        results[index] = Some(result);
        if results.iter().any(Option::is_none) {
            on_partial(&merge_results(&results));
        }
    }
    // Tools still working at the deadline count as failed for this refresh;
    // their threads finish on their own and their answers are dropped.
    for (index, slot) in results.iter_mut().enumerate() {
        if slot.is_none() {
            let source = PROVIDERS[index].source;
            log!("[tokai] provider {source} timed out");
            *slot = Some(Err(ProviderError::Io(format!(
                "{} did not answer in {} s",
                PROVIDERS[index].name,
                deadline.as_secs()
            ))));
        }
    }
    merge_results(&results)
}

fn log_result(source: &str, result: &Collected) {
    match result {
        Ok(bundle) => log!(
            "[tokai] provider {source} ok plan={:?} type={:?} limits={} models={} confidence={:?}",
            bundle.provider.plan,
            bundle.provider.account_type,
            bundle.provider.limits.len(),
            bundle.models.len(),
            bundle.confidence
        ),
        Err(err) => log!("[tokai] provider {source} failed: {err}"),
    }
}
