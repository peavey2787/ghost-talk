use super::{is_foreign_envelope, kktp_mailbox_id, KktpDirection, KktpMailboxMessage};
use crate::{
    GhostCallSignal, GhostContactAccept, GhostContactDescriptor, GhostContactRequest,
    GhostDeliveryAck, KktpHandshakeControl, KktpSessionEnd, GHOST_KKTP_VERSION,
};

const ALICE: &str = "aa";
const BOB: &str = "bb";
const CAROL: &str = "cc";

fn hydra(name: &str) -> String {
    name.repeat(32)
}

fn address(name: &str) -> String {
    format!("kaspatest:{name}")
}

/// Whether `name`'s app would treat `envelope` as somebody else's mail.
fn foreign_to(name: &str, envelope: &[u8]) -> bool {
    is_foreign_envelope(envelope, &hydra(name), |found| found == address(name))
}

fn descriptor(name: &str) -> GhostContactDescriptor {
    GhostContactDescriptor {
        version: 1,
        kaspa_address: address(name),
        hydra_contact_card_b64: "AQID".into(),
        display_name: name.into(),
        hydra_identity_id: hydra(name),
        discoverable: false,
        username: String::new(),
        description: String::new(),
        interests: Vec::new(),
        avatar: None,
        capabilities: Vec::new(),
        expires_daa: None,
        signature_hex: "00".repeat(64),
    }
}

fn request(version: u16) -> Vec<u8> {
    GhostContactRequest {
        version,
        request_id: "11".repeat(16),
        recipient_kaspa_address: address(BOB),
        sender: descriptor(ALICE),
        room_invite: None,
        call_invite: None,
        signature_hex: "22".repeat(64),
    }
    .encode()
    .unwrap()
}

fn acceptance() -> Vec<u8> {
    GhostContactAccept {
        version: GHOST_KKTP_VERSION,
        request_id: "11".repeat(16),
        recipient_kaspa_address: address(BOB),
        acceptor_kaspa_address: address(ALICE),
        responder: descriptor(ALICE),
        signature_hex: "22".repeat(64),
    }
    .encode()
    .unwrap()
}

fn call_signal() -> Vec<u8> {
    GhostCallSignal {
        kind: "call_signal".into(),
        version: GHOST_KKTP_VERSION,
        signal_id: "11".repeat(16),
        call_id: "22".repeat(16),
        action: "request".into(),
        recipient_kaspa_address: address(BOB),
        sender: descriptor(ALICE),
        signature_hex: "33".repeat(64),
    }
    .encode()
    .unwrap()
}

fn session_end() -> Vec<u8> {
    KktpSessionEnd {
        kind: "session_end".into(),
        version: GHOST_KKTP_VERSION,
        sid: "11".repeat(16),
        initiator_hydra_id: hydra(ALICE),
        responder_hydra_id: hydra(BOB),
        sender_hydra_id: hydra(ALICE),
        sender_kaspa_address: address(ALICE),
        recipient_kaspa_address: address(BOB),
        reason: "left".into(),
        pq_sig_b64: "AQID".into(),
        sig: "22".repeat(64),
    }
    .encode()
    .unwrap()
}

fn delivery_ack() -> Vec<u8> {
    GhostDeliveryAck {
        version: 1,
        signer_kaspa_address: address(ALICE),
        signer_hydra_id: hydra(ALICE),
        destination_hydra_id: hydra(BOB),
        message_id: "11".repeat(16),
        signature_hex: "22".repeat(64),
    }
    .encode()
    .unwrap()
}

fn handshake(stage: &str) -> Vec<u8> {
    KktpHandshakeControl {
        kind: "ghost_handshake".into(),
        version: GHOST_KKTP_VERSION,
        sid: "11".repeat(16),
        stage: stage.into(),
        initiator_hydra_id: hydra(ALICE),
        responder_hydra_id: hydra(BOB),
        payload_b64: "AQID".into(),
        first_message: None,
        pq_sig_b64: "AQID".into(),
    }
    .encode()
    .unwrap()
}

/// A message `sender` wrote in the session Alice opened with Bob.
fn message(sender: &str, direction: KktpDirection) -> Vec<u8> {
    let sid = "11".repeat(16);
    KktpMailboxMessage {
        kind: "msg".into(),
        version: GHOST_KKTP_VERSION,
        mailbox_id: kktp_mailbox_id(&sid, &hydra(ALICE), &hydra(BOB)).unwrap(),
        sid,
        direction,
        seq: 0,
        sender_hydra_id: hydra(sender),
        message_id: "22".repeat(16),
        profile: "Off".into(),
        ciphertext_b64: "AQID".into(),
    }
    .encode()
    .unwrap()
}

#[test]
fn only_the_named_recipient_keeps_a_carrier() {
    let to_bob = [
        ("contact request", request(GHOST_KKTP_VERSION)),
        ("version 1 contact request", request(1)),
        ("acceptance", acceptance()),
        ("call signal", call_signal()),
        ("session end", session_end()),
        ("delivery ack", delivery_ack()),
        ("message", message(ALICE, KktpDirection::AtoB)),
    ];
    for (kind, envelope) in &to_bob {
        assert!(!foreign_to(BOB, envelope), "{kind} is Bob's");
        assert!(foreign_to(CAROL, envelope), "{kind} is not Carol's");
        assert!(foreign_to(ALICE, envelope), "{kind} has left Alice");
    }
}

#[test]
fn a_reply_belongs_to_the_side_that_opened_the_session() {
    let reply = message(BOB, KktpDirection::BtoA);
    assert!(!foreign_to(ALICE, &reply));
    assert!(foreign_to(BOB, &reply));
    assert!(foreign_to(CAROL, &reply));
}

#[test]
fn every_handshake_stage_belongs_to_its_two_participants() {
    for stage in ["pq_init", "pq_resp", "pq_finish"] {
        let envelope = handshake(stage);
        assert!(!foreign_to(ALICE, &envelope));
        assert!(!foreign_to(BOB, &envelope));
        assert!(foreign_to(CAROL, &envelope));
    }
}

#[test]
fn carriers_that_name_nobody_or_cannot_be_read_are_kept() {
    for envelope in [
        &b""[..],
        b"GTR1 realtime",
        b"GTCR not json",
        b"KKTP:ANCHOR:{}",
        b"KKTP:ANCHOR:{\"type\":\"later\"}",
        b"KKTP:broken",
    ] {
        assert!(!foreign_to(CAROL, envelope));
    }
}
