use super::MailboxService;
use crate::{WalletRecord, WalletStateService};
use ghost_api::MailboxEvent;

fn le_hex(value: u32, bytes: usize) -> String {
    (0..bytes)
        .map(|index| format!("{:02x}", (value >> (index * 8)) & 0xff))
        .collect()
}
fn frame(id: &str, index: u16, count: u16, data: &str) -> String {
    format!(
        "474853540100{id}{}{}{}{data}",
        le_hex(index as u32, 2),
        le_hex(count as u32, 2),
        le_hex((data.len() / 2) as u32, 4)
    )
}

#[test]
fn reassembles_two_frames() {
    let id = "00112233445566778899aabbccddeeff";
    let events = vec![
        MailboxEvent {
            transaction_id: "1".repeat(64),
            payload_hex: frame(id, 0, 2, "aabb"),
            block_time: Some(1),
            ..Default::default()
        },
        MailboxEvent {
            transaction_id: "2".repeat(64),
            payload_hex: frame(id, 1, 2, "ccdd"),
            block_time: Some(2),
            ..Default::default()
        },
    ];
    let mut wallet = WalletRecord::default();
    MailboxService::absorb(&mut wallet, &events);
    let ready = MailboxService::ready(&wallet);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].envelope_hex, "aabbccdd");
    assert!(!ready[0].via_swarm);
    MailboxService::remove(&mut wallet, id);
    assert!(MailboxService::ready(&wallet).is_empty());
}

#[test]
fn rejects_malformed_or_replayed_frames_without_duplicate_state() {
    let mut wallet = WalletRecord::default();
    let id = "00112233445566778899aabbccddeeff";
    let valid = MailboxEvent {
        transaction_id: "3".repeat(64),
        payload_hex: frame(id, 0, 1, "aabb"),
        block_time: Some(1),
        ..Default::default()
    };
    let malformed = MailboxEvent {
        payload_hex: "not-hex".into(),
        ..valid.clone()
    };
    MailboxService::absorb(&mut wallet, &[malformed]);
    assert!(MailboxService::ready(&wallet).is_empty());

    MailboxService::absorb(&mut wallet, &[valid.clone(), valid]);
    assert_eq!(MailboxService::ready(&wallet).len(), 1);
    assert_eq!(wallet.mailbox_seen_txids.len(), 1);
}

#[test]
fn ready_envelopes_are_ordered_by_send_time_not_packet_id() {
    let event = |id: &str, body: &str, block_time| MailboxEvent {
        transaction_id: body.repeat(32),
        payload_hex: frame(id, 0, 1, body),
        block_time: Some(block_time),
        ..Default::default()
    };
    let mut wallet = WalletRecord::default();
    MailboxService::absorb(
        &mut wallet,
        &[
            event("00000000000000000000000000000000", "bb", 2),
            event("ffffffffffffffffffffffffffffffff", "aa", 1),
        ],
    );
    let bodies: Vec<String> = MailboxService::ready(&wallet)
        .into_iter()
        .map(|envelope| envelope.envelope_hex)
        .collect();
    assert_eq!(bodies, ["aa", "bb"]);
}

#[test]
fn a_large_backlog_is_kept_until_processed_then_trimmed_oldest_first() {
    let sent = |index: u64| MailboxEvent {
        transaction_id: format!("{index:064x}"),
        // Later mail sorts first by packet id.
        payload_hex: frame(&format!("{:032x}", 1_000 - index), 0, 1, "aa"),
        block_time: Some(index),
        ..Default::default()
    };
    let events = (0..200).map(sent).collect::<Vec<_>>();
    let mut wallet = WalletRecord::default();
    MailboxService::absorb(&mut wallet, &events);
    assert_eq!(MailboxService::ready(&wallet).len(), 200);

    assert!(MailboxService::trim(&mut wallet));
    let times = MailboxService::ready(&wallet)
        .iter()
        .filter_map(|envelope| envelope.block_time)
        .collect::<Vec<_>>();
    assert_eq!(times, (72..200).collect::<Vec<_>>());
    assert!(!MailboxService::trim(&mut wallet));
}

#[test]
fn swarm_frames_reassemble_marked_as_swarm_carried() {
    let mut wallet = WalletRecord::default();
    let id = "ffeeddccbbaa99887766554433221100";
    let event = MailboxEvent {
        transaction_id: "4".repeat(64),
        payload_hex: frame(id, 0, 1, "aabb"),
        via_swarm: true,
        ..Default::default()
    };
    MailboxService::absorb(&mut wallet, &[event]);
    let ready = MailboxService::ready(&wallet);
    assert_eq!(ready.len(), 1);
    assert!(ready[0].via_swarm);
}

#[test]
fn only_other_peoples_mail_is_dropped_along_with_its_transaction_ids() {
    let request_to = |index: u64, address: &str| {
        let body = format!(r#"KKTP:ANCHOR:{{"recipient_kaspa_address":"{address}"}}"#);
        MailboxEvent {
            transaction_id: format!("{index:064X}"),
            payload_hex: frame(&format!("{index:032x}"), 0, 1, &hex::encode(body)),
            ..Default::default()
        }
    };
    let unreadable = MailboxEvent {
        transaction_id: "5".repeat(64),
        payload_hex: frame(&"5".repeat(32), 0, 1, "aabb"),
        ..Default::default()
    };
    let half_arrived = MailboxEvent {
        transaction_id: "6".repeat(64),
        payload_hex: frame(&"6".repeat(32), 0, 2, "aabb"),
        ..Default::default()
    };
    let mut wallet = WalletRecord::default();
    wallet.public.receive_addresses = vec!["kaspatest:mine".into()];
    let mut state = Some(wallet);
    let events = [
        request_to(10, "kaspatest:mine"),
        request_to(11, "kaspatest:theirs"),
        unreadable,
        half_arrived,
    ];
    // Nothing can be judged before this wallet has its identity.
    WalletStateService::apply_live_update(&mut state, None, "1".into(), &events, None);
    assert_eq!(state.as_ref().unwrap().mailbox_pending.len(), 4);

    let hydra_id = "ab".repeat(32);
    WalletStateService::apply_live_update(&mut state, Some(&hydra_id), "2".into(), &[], None);
    let wallet = state.unwrap();

    let kept = [format!("{:032x}", 10), "5".repeat(32), "6".repeat(32)];
    assert!(wallet.mailbox_pending.keys().eq(kept.iter()));
    let seen = [format!("{:064x}", 10), "5".repeat(64), "6".repeat(64)];
    assert_eq!(wallet.mailbox_seen_txids, seen);
}
