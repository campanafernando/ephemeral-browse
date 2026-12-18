//! `browse serve`: the relay in the foreground, with every tool this build links in. It runs until it is stopped and
//! checks for updates at launch and hourly. One browse started itself (OPENCODE_BROWSER_MANAGED_RELAY=1) also restarts
//! on a new executable once idle; one a person runs in a terminal keeps running the old one until they restart it.

use std::sync::Arc;
use std::time::Duration;

use browse_relay::ServeOptions;

use crate::{VERSION, browsers, relay, update};

/// How long no agent may have used the browser before an update restarts the relay.
const QUIET: Duration = Duration::from_secs(120);

pub const BUILD_ID: &str = match option_env!("BROWSE_BUILD_ID") {
    Some(id) => id,
    None => VERSION,
};

async fn signalled() {
    #[cfg(unix)]
    {
        let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

/// QUIET, or less with OPENCODE_BROWSER_AUTO_UPDATE_QUIET_MS (for tests).
fn quiet() -> Duration {
    std::env::var("OPENCODE_BROWSER_AUTO_UPDATE_QUIET_MS").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis).map_or(QUIET, |q| q.min(QUIET))
}

/// Most worker threads an explicit `OPENCODE_BROWSER_WORKER_THREADS` may ask for. The relay is IO-bound, the
/// default already tops out at 8, and 32 still leaves headroom on a large host without letting a typo spawn
/// hundreds of threads (each with its own stack).
const MAX_WORKER_THREADS: usize = 32;

/// Worker threads for the relay's Tokio runtime (`OPENCODE_BROWSER_WORKER_THREADS`, else cores clamped to 4..=8;
/// an explicit value is clamped to 1..=32).
fn worker_threads() -> usize {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    worker_threads_from(std::env::var("OPENCODE_BROWSER_WORKER_THREADS").ok().as_deref(), cores)
}

/// A positive explicit value, clamped to [`MAX_WORKER_THREADS`]; otherwise the default: `cores` clamped to 4..=8.
/// Zero, negative, unparsable and overflowing values all take the default rather than failing the relay.
fn worker_threads_from(raw: Option<&str>, cores: usize) -> usize {
    match raw.and_then(|value| value.trim().parse::<usize>().ok()) {
        Some(n) if n > 0 => n.min(MAX_WORKER_THREADS),
        _ => cores.clamp(4, 8),
    }
}

pub fn run() -> anyhow::Result<i32> {
    let spawned = std::env::var("OPENCODE_BROWSER_MANAGED_RELAY").as_deref() == Ok("1");
    let quiet = quiet();
    let options = ServeOptions {
        version: VERSION.into(),
        build_id: BUILD_ID.into(),
        auto_update: Some(Arc::new(update::status_json)),
        installed: Some(Arc::new(browsers::with_extension)),
        profile_names: Some(Arc::new(browsers::profile_name)),
        ..ServeOptions::default()
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(worker_threads()).enable_all().build()?;
    let restart = runtime.block_on(async move {
        let handle = browse_relay::start(options, relay::local_tools()).await?;
        if !spawned {
            eprintln!("browse relay listening at http://127.0.0.1:{}", handle.port());
        }
        let mut auto_update = update::status_json();
        let relay = handle.relay.clone();
        let mut updater = update::Updater::spawn(Arc::new(move || relay.idle(quiet)));
        let mut notice = None;
        let mut restart = None;
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        let stop = signalled();
        tokio::pin!(stop);
        loop {
            // POST /shutdown (a client's stop, an update) ends the relay task; exit with it instead of waiting for the
            // next tick, so the process is gone as soon as `browse uninstall` or `browse restart` sees it closed.
            let stopped = handle.relay.stopped.notified();
            tokio::pin!(stopped);
            stopped.as_mut().enable();
            if handle.relay.is_stopping() {
                break;
            }
            tokio::select! {
                _ = &mut stop => break,
                _ = &mut stopped => break,
                _ = tick.tick() => {}
            }
            let Some(updater) = &mut updater else { continue };
            let pending = update::pending_notice();
            if pending != notice {
                notice = pending;
                handle.update_notice(notice.clone());
            }
            // The background check's state reaches connected options pages as it changes, not only on handshake.
            let status = update::status_json();
            if status != auto_update {
                auto_update = status;
                handle.relay.send_relay_settings(None);
            }
            if spawned
                && handle.idle(quiet)
                && let Some(next) = updater.replacement()
            {
                restart = Some(next);
                break;
            }
        }
        handle.stop();
        handle.wait().await;
        anyhow::Ok(restart)
    })?;
    drop(runtime);
    if let Some(next) = restart {
        // The port is free again: start the updated executable in our place.
        relay::start_from(&next)?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_threads_default_stays_in_4_to_8() {
        for (cores, expected) in [(0, 4), (1, 4), (2, 4), (4, 4), (6, 6), (8, 8), (48, 8)] {
            assert_eq!(worker_threads_from(None, cores), expected, "cores {cores}");
        }
    }

    #[test]
    fn worker_threads_explicit_valid_values_are_kept() {
        for value in ["1", "2", "4", "8", "16", "32", " 8 "] {
            let expected = value.trim().parse::<usize>().expect("a test value");
            assert_eq!(worker_threads_from(Some(value), 4), expected, "{value:?}");
        }
    }

    #[test]
    fn worker_threads_clamp_at_the_upper_bound() {
        let max = usize::MAX.to_string();
        assert_eq!(worker_threads_from(Some("33"), 4), MAX_WORKER_THREADS);
        assert_eq!(worker_threads_from(Some("1024"), 10), MAX_WORKER_THREADS);
        assert_eq!(worker_threads_from(Some(&max), 8), MAX_WORKER_THREADS);
    }

    #[test]
    fn worker_threads_invalid_or_overflowing_fall_back_to_default() {
        // 2^128 does not fit any usize, so parsing overflows instead of clamping.
        let overflow = "340282366920938463463374607431768211456";
        for value in ["", " ", "0", "-1", "abc", "4.5", overflow] {
            assert_eq!(worker_threads_from(Some(value), 4), 4, "{value:?}");
            assert_eq!(worker_threads_from(Some(value), 48), 8, "{value:?}");
        }
    }
}
