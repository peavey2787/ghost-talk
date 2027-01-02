use crate::{PendingFrameBucket, WalletRecord};
use ghost_api::MailboxEvent;

const GHST_MAGIC: &str = "47485354";
const GHST_HEADER_BYTES: usize = 30;
const MAX_FRAGMENTS: usize = 128;
const MAX_PENDING_PACKETS: usize = 128;
const MAX_SEEN_TXIDS: usize = 2048;

#[derive(Clone, Debug, PartialEq)]
pub struct ReadyEnvelope {
    pub packet_id: String,
    pub envelope_hex: String,
    pub transaction_id: String,
    pub block_time: Option<u64>,
    /// Reassembled from swarm-carried frames: not stored on Kaspa.
    pub via_swarm: bool,
}

fn absorb_mailbox_events(wallet: &mut WalletRecord, events: &[MailboxEvent]) {
    for event in events {
        absorb_mailbox_event(wallet, event);
    }
}

fn absorb_mailbox_event(wallet: &mut WalletRecord, event: &MailboxEvent) {
    let txid = event.transaction_id.to_lowercase();
    if wallet.mailbox_seen_txids.iter().any(|seen| seen == &txid) {
        return;
    }
    let Some(frame) = parse_frame(&event.payload_hex) else {
        return;
    };
    if !merge_frame(wallet, event, &frame) {
        wallet.mailbox_pending.remove(&frame.packet_id);
        return;
    }
    remember_mailbox_tx(wallet, txid);
}

fn merge_frame(wallet: &mut WalletRecord, event: &MailboxEvent, frame: &Frame) -> bool {
    let bucket = wallet
        .mailbox_pending
        .entry(frame.packet_id.clone())
        .or_insert_with(|| new_frame_bucket(frame, event));
    if bucket.count != frame.count {
        return false;
    }
    let key = frame.index.to_string();
    if bucket
        .parts
        .get(&key)
        .is_some_and(|old| old != &frame.data_hex)
    {
        return false;
    }
    bucket.parts.insert(key.clone(), frame.data_hex.clone());
    bucket.txids.insert(key, event.transaction_id.clone());
    bucket.block_time = newest_block_time(bucket.block_time, event.block_time);
    true
}

fn new_frame_bucket(frame: &Frame, event: &MailboxEvent) -> PendingFrameBucket {
    PendingFrameBucket {
        count: frame.count,
        parts: Default::default(),
        txids: Default::default(),
        block_time: event.block_time,
        via_swarm: event.via_swarm,
    }
}

fn newest_block_time(current: Option<u64>, incoming: Option<u64>) -> Option<u64> {
    match (current, incoming) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

fn remember_mailbox_tx(wallet: &mut WalletRecord, txid: String) {
    if !valid_txid(&txid) {
        return;
    }
    wallet.mailbox_seen_txids.push(txid);
    let excess = wallet
        .mailbox_seen_txids
        .len()
        .saturating_sub(MAX_SEEN_TXIDS);
    if excess > 0 {
        wallet.mailbox_seen_txids.drain(0..excess);
    }
}

fn valid_txid(txid: &str) -> bool {
    txid.len() == 64 && txid.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn trim_pending_packets(wallet: &mut WalletRecord) -> bool {
    let excess = wallet
        .mailbox_pending
        .len()
        .saturating_sub(MAX_PENDING_PACKETS);
    let mut by_age = wallet
        .mailbox_pending
        .iter()
        .map(|(packet_id, bucket)| (bucket.block_time, packet_id.clone()))
        .collect::<Vec<_>>();
    by_age.sort();
    for (_, packet_id) in by_age.into_iter().take(excess) {
        wallet.mailbox_pending.remove(&packet_id);
    }
    excess > 0
}

fn ready_envelopes(wallet: &WalletRecord) -> Vec<ReadyEnvelope> {
    let mut output = Vec::new();
    for (packet_id, bucket) in &wallet.mailbox_pending {
        if bucket.count == 0 || bucket.count > MAX_FRAGMENTS {
            continue;
        }
        let mut envelope_hex = String::new();
        let mut transaction_id = String::new();
        let mut complete = true;
        for index in 0..bucket.count {
            let key = index.to_string();
            let Some(part) = bucket.parts.get(&key) else {
                complete = false;
                break;
            };
            envelope_hex.push_str(part);
            if let Some(txid) = bucket.txids.get(&key) {
                transaction_id = txid.clone();
            }
        }
        if complete {
            output.push(ReadyEnvelope {
                packet_id: packet_id.clone(),
                envelope_hex,
                transaction_id,
                block_time: bucket.block_time,
                via_swarm: bucket.via_swarm,
            });
        }
    }
    // Oldest first: a hang-up must follow the call it ends, and pending
    // packets are keyed by random id.
    output.sort_by_key(|envelope| envelope.block_time);
    output
}

fn remove_envelope(wallet: &mut WalletRecord, packet_id: &str) {
    wallet.mailbox_pending.remove(packet_id);
}

fn drop_foreign_packets(wallet: &mut WalletRecord, hydra_id: &str) {
    for envelope in ready_envelopes(wallet) {
        if is_foreign(wallet, hydra_id, &envelope) {
            forget_packet(wallet, &envelope.packet_id);
        }
    }
}

fn is_foreign(wallet: &WalletRecord, hydra_id: &str, envelope: &ReadyEnvelope) -> bool {
    hex::decode(&envelope.envelope_hex).is_ok_and(|bytes| {
        ghost_protocol::is_foreign_envelope(&bytes, hydra_id, |address| {
            wallet.public.all_addresses().any(|own| own == address)
        })
    })
}

/// Remove a packet and its transaction ids, which would otherwise crowd this
/// wallet's own out of the limited list of mail already received.
fn forget_packet(wallet: &mut WalletRecord, packet_id: &str) {
    let Some(bucket) = wallet.mailbox_pending.remove(packet_id) else {
        return;
    };
    wallet.mailbox_seen_txids.retain(|seen| {
        !bucket
            .txids
            .values()
            .any(|txid| txid.eq_ignore_ascii_case(seen))
    });
}

/// Sole owner of durable mailbox frame reassembly and envelope lifecycle.
pub struct MailboxService;

impl MailboxService {
    pub fn absorb(wallet: &mut WalletRecord, events: &[MailboxEvent]) {
        absorb_mailbox_events(wallet, events);
    }
    pub fn ready(wallet: &WalletRecord) -> Vec<ReadyEnvelope> {
        ready_envelopes(wallet)
    }
    pub fn remove(wallet: &mut WalletRecord, packet_id: &str) {
        remove_envelope(wallet, packet_id);
    }
    /// Drop complete packets that name another identity or wallet: live blocks
    /// carry everyone's mail.
    pub fn drop_foreign(wallet: &mut WalletRecord, hydra_id: &str) {
        drop_foreign_packets(wallet, hydra_id);
    }
    /// Drop the oldest packets past the limit of what may wait; true when any
    /// were. Call it after processing, never on mail nobody has tried to open.
    pub fn trim(wallet: &mut WalletRecord) -> bool {
        trim_pending_packets(wallet)
    }
}

struct Frame {
    packet_id: String,
    index: usize,
    count: usize,
    data_hex: String,
}

fn parse_frame(payload: &str) -> Option<Frame> {
    let hex = payload.trim().to_ascii_lowercase();
    if hex.len() < GHST_HEADER_BYTES * 2
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
        || !hex.starts_with(GHST_MAGIC)
    {
        return None;
    }
    if u8::from_str_radix(&hex[8..10], 16).ok()? != 1 {
        return None;
    }
    let packet_id = hex[12..44].to_string();
    let index = little_endian(&hex[44..48])?;
    let count = little_endian(&hex[48..52])?;
    let declared = little_endian(&hex[52..60])?;
    let data_hex = hex[60..].to_string();
    if count == 0 || count > MAX_FRAGMENTS || index >= count || declared != data_hex.len() / 2 {
        return None;
    }
    Some(Frame {
        packet_id,
        index,
        count,
        data_hex,
    })
}

fn little_endian(hex: &str) -> Option<usize> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let mut value = 0usize;
    for (index, offset) in (0..hex.len()).step_by(2).enumerate() {
        let byte = usize::from_str_radix(&hex[offset..offset + 2], 16).ok()?;
        value = value.checked_add(byte.checked_shl((index * 8) as u32)?)?;
    }
    Some(value)
}

#[cfg(test)]
mod tests;
