use super::WalletRecord;

pub(super) fn merge_collections(local: &WalletRecord, remote: &mut WalletRecord) {
    append_unique(&mut remote.mailbox_seen_txids, &local.mailbox_seen_txids);
    append_unique(&mut remote.used_addresses, &local.used_addresses);
    for entry in &local.history {
        if !remote
            .history
            .iter()
            .any(|existing| existing.transaction_id == entry.transaction_id)
        {
            remote.history.push(entry.clone());
        }
    }
}

pub(super) fn append_unique(target: &mut Vec<String>, source: &[String]) {
    for value in source {
        if !target.contains(value) {
            target.push(value.clone());
        }
    }
}

pub(super) fn preserve_user_changes(
    baseline: &WalletRecord,
    local: &WalletRecord,
    remote: &mut WalletRecord,
) {
    preserve_pending_packets(baseline, local, remote);
    preserve_user_endpoints(baseline, local, remote);
    if local.profile_backup_hash != baseline.profile_backup_hash {
        remote.profile_backup_hash = local.profile_backup_hash.clone();
    }
    if local.registered_address != baseline.registered_address {
        remote.registered_address = local.registered_address.clone();
    }
    if local.kaskold_inventory != baseline.kaskold_inventory {
        remote.kaskold_inventory = local.kaskold_inventory.clone();
    }
}

fn preserve_pending_packets(
    baseline: &WalletRecord,
    local: &WalletRecord,
    remote: &mut WalletRecord,
) {
    for (packet_id, bucket) in &local.mailbox_pending {
        if baseline.mailbox_pending.get(packet_id) != Some(bucket) {
            remote
                .mailbox_pending
                .entry(packet_id.clone())
                .or_insert_with(|| bucket.clone());
        }
    }
}

fn preserve_user_endpoints(
    baseline: &WalletRecord,
    local: &WalletRecord,
    remote: &mut WalletRecord,
) {
    if local.rest_endpoint != baseline.rest_endpoint {
        remote.rest_endpoint = local.rest_endpoint.clone();
    }
    if local.wrpc_endpoint != baseline.wrpc_endpoint {
        remote.wrpc_endpoint = local.wrpc_endpoint.clone();
    }
}

pub(super) fn merge_checkpoints(local: &WalletRecord, remote: &mut WalletRecord) {
    if decimal_cmp(&local.mailbox_checkpoint, &remote.mailbox_checkpoint).is_gt() {
        remote.mailbox_checkpoint = local.mailbox_checkpoint.clone();
    }
    if decimal_cmp(&local.directory_checkpoint, &remote.directory_checkpoint).is_gt() {
        remote.directory_checkpoint = local.directory_checkpoint.clone();
    }
    remote.mailbox_synced_ms = remote.mailbox_synced_ms.max(local.mailbox_synced_ms);
}

fn decimal_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    let left = normalized_decimal(left);
    let right = normalized_decimal(right);
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

fn normalized_decimal(value: &str) -> &str {
    let trimmed = value.trim_start_matches('0');
    if trimmed.is_empty() {
        "0"
    } else {
        trimmed
    }
}
