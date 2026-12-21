use ghost_api::{WalletHistoryEntry, WalletHistoryResult};
use ghost_kaspa::wallet::WalletPublic;
use std::collections::{BTreeMap, HashSet};

use super::archive::{self, RawTransaction};

pub(in crate::native::browser_host) async fn gather(
    public: &WalletPublic,
    rest_override: Option<&str>,
    priority: &[String],
) -> Result<WalletHistoryResult, String> {
    let addresses = ordered_addresses(public, priority);
    let base = archive::rest_base(&public.network, rest_override);
    let mut unique = BTreeMap::<String, WalletHistoryEntry>::new();
    let mut warnings = Vec::new();
    let mut successes = 0usize;
    for address in addresses {
        match fetch_address(base, &address).await {
            Ok(entries) => {
                successes += 1;
                for entry in entries {
                    merge_entry(&mut unique, entry);
                }
            }
            Err(error) => warnings.push(format!("{address}: {error}")),
        }
    }
    if successes == 0 && !warnings.is_empty() {
        return Err(format!(
            "Historical transaction requests failed for every wallet address; first failure: {}",
            warnings[0]
        ));
    }
    let mut history = unique.into_values().collect::<Vec<_>>();
    history.sort_by_key(|entry| std::cmp::Reverse(entry.blue_score.parse::<u64>().unwrap_or(0)));
    let mut used_addresses = history
        .iter()
        .flat_map(|entry| entry.addresses.iter().cloned())
        .collect::<Vec<_>>();
    used_addresses.sort();
    used_addresses.dedup();
    Ok(WalletHistoryResult {
        recommended_receive_index: recommended_receive_index(public, &used_addresses),
        history,
        warnings,
        used_addresses,
    })
}

fn ordered_addresses(public: &WalletPublic, priority: &[String]) -> Vec<String> {
    let wallet = public.all_addresses().cloned().collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    priority
        .iter()
        .filter(|address| wallet.contains(*address))
        .chain(public.all_addresses())
        .filter(|address| seen.insert((*address).clone()))
        .cloned()
        .collect()
}

async fn fetch_address(base: &str, address: &str) -> Result<Vec<WalletHistoryEntry>, String> {
    Ok(archive::address_transactions(base, address, None)
        .await?
        .into_iter()
        .map(|raw| project_entry(address, raw))
        .collect())
}

pub(in crate::native::browser_host) async fn backup_payloads(
    network: &str,
    addresses: &[String],
    cutoff_ms: u64,
) -> Result<Vec<(u64, Vec<u8>)>, String> {
    let base = ghost_core::kaspa_rest_base(network);
    let mut out = Vec::new();
    for address in addresses {
        for raw in archive::address_transactions(base, address, None).await? {
            if raw.block_time.is_some_and(|time| time <= cutoff_ms) {
                out.push((raw.blue_score.unwrap_or_default(), raw.payload));
            }
        }
    }
    Ok(out)
}

fn project_entry(address: &str, raw: RawTransaction) -> WalletHistoryEntry {
    ghost_kaspa::project_wallet_history_entry(
        raw.transaction_id,
        raw.blue_score,
        raw.block_time,
        &raw.payload,
        vec![address.to_owned()],
    )
}

fn merge_entry(unique: &mut BTreeMap<String, WalletHistoryEntry>, mut entry: WalletHistoryEntry) {
    if let Some(existing) = unique.get_mut(&entry.transaction_id) {
        for address in entry.addresses.drain(..) {
            if !existing.addresses.contains(&address) {
                existing.addresses.push(address);
            }
        }
        return;
    }
    unique.insert(entry.transaction_id.clone(), entry);
}

fn recommended_receive_index(public: &WalletPublic, observed: &[String]) -> usize {
    if public.receive_addresses.is_empty() {
        return 0;
    }
    let observed = observed.iter().map(String::as_str).collect::<HashSet<_>>();
    let highest = public
        .receive_addresses
        .iter()
        .enumerate()
        .filter_map(|(index, address)| observed.contains(address.as_str()).then_some(index))
        .max();
    let last = public.receive_addresses.len() - 1;
    match highest {
        Some(index) if index >= public.next_receive_index => index.saturating_add(1).min(last),
        _ => public.next_receive_index.min(last),
    }
}
