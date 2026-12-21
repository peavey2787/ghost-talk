//! Catch-up of Kaspa mail that arrived while the app was closed. Public nodes
//! prune old blocks, so it comes from the archival REST service instead of a
//! block walk; duplicates of live deliveries are dropped by txid downstream.

use ghost_api::MailboxEvent;
use ghost_history::{rest_base_for_network, HistoryTx, RestHistory};
use ghost_kaspa::wallet::WalletPublic;

use crate::wallet_commands::WalletNetworkOptions;

/// Pages per address: 6,400 transactions, far more than any catch-up needs.
const MAX_PAGES: usize = 64;

#[tauri::command]
pub async fn mailbox_archive_since(
    public: WalletPublic,
    options: WalletNetworkOptions,
    since_ms: u64,
) -> Result<Vec<MailboxEvent>, String> {
    let rest = options
        .rest_endpoint
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| rest_base_for_network(&public.network));
    let addresses = public.all_addresses().cloned().collect::<Vec<_>>();
    let scan = RestHistory::new(rest, MAX_PAGES)
        .wallet_history_since_ms(&addresses, since_ms)
        .await?;
    // Any address failing fails the catch-up, so the app keeps its sync
    // point and retries instead of skipping mail.
    if let Some(failure) = scan.failed_addresses.first() {
        return Err(format!("Kaspa archive catch-up failed: {failure}"));
    }
    Ok(scan
        .transactions
        .into_iter()
        .filter_map(mailbox_event)
        .collect())
}

fn mailbox_event(transaction: HistoryTx) -> Option<MailboxEvent> {
    ghost_kaspa::archive_mailbox_event(
        transaction.transaction_id,
        transaction.accepting_block_blue_score,
        transaction.block_time,
        &transaction.payload,
    )
}
