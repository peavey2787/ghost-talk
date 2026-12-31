use super::MailboxService;
use crate::WalletRecord;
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
