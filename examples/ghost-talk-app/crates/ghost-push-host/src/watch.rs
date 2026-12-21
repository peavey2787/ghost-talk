//! Deciding when to wake: new Ghost carriers since the last poll.

use std::collections::HashSet;

use ghost_history::HistoryTx;

/// Remembers which carriers already caused a wake, and from when to poll.
#[derive(Debug, Default)]
pub struct WatchState {
    pub since_ms: u64,
    seen: HashSet<String>,
}

impl WatchState {
    pub fn starting_at(since_ms: u64) -> Self {
        Self {
            since_ms,
            seen: HashSet::new(),
        }
    }

    /// Records the poll and returns how many carriers are new.
    pub fn absorb(&mut self, transactions: &[HistoryTx], polled_at_ms: u64) -> usize {
        let fresh = transactions
            .iter()
            .filter(|tx| is_mail(&tx.payload))
            .filter(|tx| self.seen.insert(tx.transaction_id.clone()))
            .count();
        // Overlap polls so a transaction accepted mid-poll is not missed;
        // `seen` keeps the overlap from waking twice.
        self.since_ms = polled_at_ms.saturating_sub(OVERLAP_MS).max(self.since_ms);
        fresh
    }
}

const OVERLAP_MS: u64 = 5 * 60 * 1000;

/// Ghost carriers other than the owner's own profile backups (`GTBK`),
/// which are not mail and must not wake the owner's phones.
fn is_mail(payload: &[u8]) -> bool {
    ghost_history::is_ghost_payload(payload) && !payload.starts_with(b"GTBK")
}
