use super::{HistoryTx, RestHistory, WalletHistoryScan};
use ghost_core::KaspaAddress;
use std::collections::BTreeMap;

impl RestHistory {
    /// Explicit user-requested archival discovery across the wallet's derived
    /// address set. This does not participate in live balance/UTXO state.
    pub async fn wallet_history(&self, addresses: &[String]) -> Result<WalletHistoryScan, String> {
        self.wallet_history_scan(addresses, TimeWindow::default())
            .await
    }

    /// REST is reserved for genuinely historical transactions. Entries whose
    /// block time is missing or newer than `cutoff_ms` are excluded because the
    /// REST service must never become an authority for current wallet state.
    pub async fn wallet_history_before_ms(
        &self,
        addresses: &[String],
        cutoff_ms: u64,
    ) -> Result<WalletHistoryScan, String> {
        let window = TimeWindow {
            before_ms: Some(cutoff_ms),
            ..TimeWindow::default()
        };
        self.wallet_history_scan(addresses, window).await
    }

    /// Transactions at or after `since_ms` (or with no block time yet), for
    /// catching up on mail that arrived while the app was closed. Paging
    /// stops once an address's history reaches back past `since_ms`.
    pub async fn wallet_history_since_ms(
        &self,
        addresses: &[String],
        since_ms: u64,
    ) -> Result<WalletHistoryScan, String> {
        let window = TimeWindow {
            after_ms: Some(since_ms),
            ..TimeWindow::default()
        };
        self.wallet_history_scan(addresses, window).await
    }

    async fn wallet_history_scan(
        &self,
        addresses: &[String],
        window: TimeWindow,
    ) -> Result<WalletHistoryScan, String> {
        const CONCURRENCY: usize = 4;

        let mut queue = unique_addresses(addresses).into_iter();
        let mut jobs = tokio::task::JoinSet::new();
        let mut accumulator = HistoryAccumulator::default();

        for _ in 0..CONCURRENCY {
            let Some(address) = queue.next() else {
                break;
            };
            spawn_history_job(&mut jobs, self.clone(), address, window.after_ms);
        }

        while let Some(joined) = jobs.join_next().await {
            accumulator.absorb(joined, window);
            if let Some(address) = queue.next() {
                spawn_history_job(&mut jobs, self.clone(), address, window.after_ms);
            }
        }

        accumulator.finish()
    }
}

/// Block-time bounds, inclusive; `None` leaves that side open.
#[derive(Clone, Copy, Default)]
struct TimeWindow {
    after_ms: Option<u64>,
    before_ms: Option<u64>,
}

impl TimeWindow {
    /// An entry without a block time is excluded by `before_ms` (it may be
    /// current) but kept by `after_ms` (it may be new).
    fn contains(self, transaction: &HistoryTx) -> bool {
        let time = transaction.block_time;
        self.before_ms
            .is_none_or(|before| time.is_some_and(|time| time <= before))
            && self
                .after_ms
                .is_none_or(|after| time.is_none_or(|time| time >= after))
    }
}

#[derive(Default)]
struct HistoryAccumulator {
    unique: BTreeMap<String, HistoryTx>,
    failed_addresses: Vec<String>,
    successful_addresses: usize,
}

impl HistoryAccumulator {
    fn absorb(
        &mut self,
        joined: Result<(String, Result<Vec<HistoryTx>, String>), tokio::task::JoinError>,
        window: TimeWindow,
    ) {
        match joined {
            Ok((_address, Ok(transactions))) => self.absorb_success(transactions, window),
            Ok((address, Err(error))) => self.failed_addresses.push(format!("{address}: {error}")),
            Err(error) => self
                .failed_addresses
                .push(format!("history worker failed: {error}")),
        }
    }

    fn absorb_success(&mut self, transactions: Vec<HistoryTx>, window: TimeWindow) {
        self.successful_addresses += 1;
        for transaction in transactions {
            if window.contains(&transaction) {
                merge_history_transaction(&mut self.unique, transaction);
            }
        }
    }

    fn finish(self) -> Result<WalletHistoryScan, String> {
        if self.successful_addresses == 0 && !self.failed_addresses.is_empty() {
            return Err(format!(
                "Historical transaction requests failed for every wallet address; first failure: {}",
                self.failed_addresses[0]
            ));
        }
        let mut transactions = self.unique.into_values().collect::<Vec<_>>();
        transactions.sort_by_key(|transaction| {
            std::cmp::Reverse(transaction.accepting_block_blue_score.unwrap_or_default())
        });
        Ok(WalletHistoryScan {
            transactions,
            failed_addresses: self.failed_addresses,
        })
    }
}

fn unique_addresses(addresses: &[String]) -> Vec<String> {
    let mut ordered = Vec::new();
    for address in addresses {
        if !ordered.contains(address) {
            ordered.push(address.clone());
        }
    }
    ordered
}

fn spawn_history_job(
    jobs: &mut tokio::task::JoinSet<(String, Result<Vec<HistoryTx>, String>)>,
    history: RestHistory,
    address: String,
    stop_before_ms: Option<u64>,
) {
    jobs.spawn(async move {
        let result = match KaspaAddress::parse(&address) {
            Ok(parsed) => history.address_transactions(&parsed, stop_before_ms).await,
            Err(error) => Err(error),
        };
        (address, result)
    });
}

fn merge_history_transaction(unique: &mut BTreeMap<String, HistoryTx>, mut transaction: HistoryTx) {
    if let Some(existing) = unique.get_mut(&transaction.transaction_id) {
        for matched in transaction.addresses.drain(..) {
            if !existing.addresses.contains(&matched) {
                existing.addresses.push(matched);
            }
        }
        return;
    }
    unique.insert(transaction.transaction_id.clone(), transaction);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(block_time: Option<u64>) -> HistoryTx {
        HistoryTx {
            transaction_id: "aa".into(),
            accepting_block_blue_score: None,
            block_time,
            payload: Vec::new(),
            addresses: Vec::new(),
        }
    }

    #[test]
    fn since_window_keeps_new_and_unconfirmed_entries() {
        let window = TimeWindow {
            after_ms: Some(1_000),
            ..TimeWindow::default()
        };
        assert!(window.contains(&tx(Some(1_000))));
        assert!(window.contains(&tx(Some(2_000))));
        assert!(window.contains(&tx(None)));
        assert!(!window.contains(&tx(Some(999))));
    }

    #[test]
    fn before_window_excludes_entries_without_block_time() {
        let window = TimeWindow {
            before_ms: Some(1_000),
            ..TimeWindow::default()
        };
        assert!(window.contains(&tx(Some(1_000))));
        assert!(!window.contains(&tx(Some(1_001))));
        assert!(!window.contains(&tx(None)));
    }
}
