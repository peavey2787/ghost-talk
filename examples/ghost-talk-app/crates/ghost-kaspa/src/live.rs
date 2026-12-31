use sha2::{Digest, Sha256};

/// Deterministic fallback id for a Ghost carrier when a live node omits tx verbose data.
pub fn fallback_live_event_id(block_hash: &str, tx_index: usize, payload: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"GhostTalk/live-block-event/v1\0");
    hasher.update(block_hash.as_bytes());
    hasher.update((tx_index as u64).to_le_bytes());
    hasher.update(payload);
    hex::encode(hasher.finalize())
}

/// Kaspa's target block interval; the DAA score rises by one per block.
const BLOCK_INTERVAL_MS: u64 = 100;

/// Approximate mining time of a backfilled block, from how far its DAA score
/// trails the node's current one. Portal reports no block timestamps.
pub fn mined_at_ms(daa_score: u64, tip_daa_score: u64, now_ms: u64) -> u64 {
    let blocks_ago = tip_daa_score.saturating_sub(daa_score);
    now_ms.saturating_sub(blocks_ago.saturating_mul(BLOCK_INTERVAL_MS))
}

/// The mailbox event both hosts emit for one Kaspa-carried live observation
/// mined at `mined_at_ms`.
pub fn live_mailbox_event(
    observation: ghost_core::TransactionObservation,
    mined_at_ms: u64,
) -> ghost_api::MailboxEvent {
    ghost_api::MailboxEvent {
        transaction_id: observation.txid,
        blue_score: observation.daa_score.to_string(),
        payload_hex: hex::encode(observation.payload),
        block_time: Some(mined_at_ms),
        via_swarm: false,
    }
}

/// The mailbox event both hosts emit for one archived (REST) transaction,
/// or `None` when its payload is not a Ghost carrier.
pub fn archive_mailbox_event(
    transaction_id: String,
    blue_score: Option<u64>,
    block_time: Option<u64>,
    payload: &[u8],
) -> Option<ghost_api::MailboxEvent> {
    is_live_ghost_carrier(payload).then(|| ghost_api::MailboxEvent {
        transaction_id,
        blue_score: blue_score.unwrap_or_default().to_string(),
        payload_hex: hex::encode(payload),
        block_time,
        via_swarm: false,
    })
}

/// Return true only for payloads owned by Ghost Talk/KasKold transport protocols.
pub fn is_live_ghost_carrier(payload: &[u8]) -> bool {
    payload.starts_with(b"KKTP:")
        || (payload.len() >= 4
            && matches!(
                &payload[..4],
                b"GHST"
                    | b"GTCD"
                    | b"GTCR"
                    | b"GTCA"
                    | b"GTAK"
                    | b"GTVA"
                    | b"GTVL"
                    | b"GTBK"
                    | b"GTR1"
                    | b"GTRA"
            ))
}

#[cfg(test)]
mod tests {
    use super::{archive_mailbox_event, is_live_ghost_carrier, live_mailbox_event, mined_at_ms};

    #[test]
    fn live_observations_become_kaspa_carried_mailbox_events() {
        let observation = ghost_core::TransactionObservation {
            txid: "ab".into(),
            daa_score: 7,
            payload: b"GHST".to_vec(),
        };
        let event = live_mailbox_event(observation, 1_000);
        assert_eq!(event.blue_score, "7");
        assert_eq!(event.payload_hex, "47485354");
        assert_eq!(event.block_time, Some(1_000));
        assert!(!event.via_swarm);
    }

    #[test]
    fn backfilled_blocks_are_dated_by_their_distance_from_the_tip() {
        assert_eq!(mined_at_ms(400, 1_000, 100_000), 40_000);
        assert_eq!(mined_at_ms(1_000, 1_000, 100_000), 100_000);
        // An unknown or older tip counts as just mined.
        assert_eq!(mined_at_ms(1_000, 0, 100_000), 100_000);
    }

    #[test]
    fn realtime_and_mailbox_carriers_are_live_but_other_payloads_are_not() {
        for carrier in [
            &b"GTR1...."[..],
            b"KKTP:ANCHOR:{}",
            b"GHST....",
            b"GTCR....",
            b"GTRA{}",
        ] {
            assert!(is_live_ghost_carrier(carrier));
        }
        for other in [&b""[..], b"GTR", b"hello", b"GTR2...."] {
            assert!(!is_live_ghost_carrier(other));
        }
    }

    #[test]
    fn archived_carriers_become_mailbox_events_and_other_payloads_are_dropped() {
        let event = archive_mailbox_event("ab".into(), Some(9), Some(1_000), b"GHST").unwrap();
        assert_eq!(event.blue_score, "9");
        assert_eq!(event.block_time, Some(1_000));
        assert_eq!(event.payload_hex, "47485354");
        assert!(!event.via_swarm);
        assert!(archive_mailbox_event("cd".into(), None, None, b"hello").is_none());
    }
}
