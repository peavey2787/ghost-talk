#![forbid(unsafe_code)]
//! Ghost Talk push host: a small, self-hosted watcher. Run it on your own PC
//! or any cloud machine; it polls the Kaspa archive for Ghost Talk mail to
//! your addresses and wakes your phones with a content-free push, so they can
//! fetch and decrypt the mail themselves. Nothing here can read messages.

pub mod config;
pub mod wake;
pub mod watch;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use config::HostConfig;
use ghost_history::RestHistory;
use watch::WatchState;

const MAX_PAGES: usize = 16;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// One poll: fetch, decide, wake. Returns a log line.
pub async fn poll_once(
    history: &RestHistory,
    client: &reqwest::Client,
    config: &HostConfig,
    state: &mut WatchState,
) -> String {
    let started = now_ms();
    let scan = match history
        .wallet_history_since_ms(&config.addresses, state.since_ms)
        .await
    {
        Ok(scan) if scan.failed_addresses.is_empty() => scan,
        Ok(scan) => return format!("archive failed for {:?}", scan.failed_addresses),
        Err(error) => return format!("archive unreachable: {error}"),
    };
    let fresh = state.absorb(&scan.transactions, started);
    if fresh == 0 {
        return String::new();
    }
    let failures = wake::wake_all(client, &config.targets).await;
    format!("{fresh} new message(s); wake failures: {failures:?}")
}

/// Polls forever at the configured interval.
pub async fn run(config: HostConfig) {
    let history = RestHistory::new(&config.rest, MAX_PAGES);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default();
    let mut state = WatchState::starting_at(now_ms());
    loop {
        let line = poll_once(&history, &client, &config, &mut state).await;
        if !line.is_empty() {
            eprintln!("{line}");
        }
        tokio::time::sleep(Duration::from_secs(config.interval_secs)).await;
    }
}

#[cfg(test)]
mod tests;
