use super::*;
use crate::model::Profile;

fn incoming(address: &str, hydra: &str) -> HydraIncomingRequestProjection {
    HydraIncomingRequestProjection {
        request_id: "0123456789abcdef0123456789abcdef".into(),
        peer_address: address.into(),
        local_address: "kaspatest:local".into(),
        peer_label: "New peer".into(),
        peer_hydra_id: hydra.into(),
        signed_request_hex: "00".into(),
        room_invite: None,
        call_id: None,
        call_action: None,
        sent_at_ms: None,
    }
}

fn saved_contact(address: &str, hydra: Option<&str>) -> Contact {
    ghost_contacts::ContactService::new_contact(
        "saved-contact".into(),
        "Old saved contact".into(),
        address.into(),
        hydra.map(str::to_string),
    )
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn saved_contact_requires_both_authenticated_identifiers_when_hydra_is_known() {
    let mut profile = Profile::new("p".into(), "Local".into());
    ghost_contacts::ContactService::push(
        &mut profile.contacts,
        saved_contact("kaspatest:old", Some("old-hydra")),
    );

    upsert_incoming_request(
        &profile.contacts,
        &mut profile.chats,
        &profile.settings,
        incoming("kaspatest:new", "old-hydra"),
    );

    let chat = &profile.chats[0];
    assert_eq!(chat.contact_id(), None);
    assert_eq!(chat.label, "kaspatest:new");
    assert_eq!(chat.peer_kaspa_address(), Some("kaspatest:new"));
    assert_eq!(chat.peer_hydra_handle(), Some("old-hydra"));
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn saved_contact_does_not_match_same_address_with_different_hydra_identity() {
    let mut profile = Profile::new("p".into(), "Local".into());
    ghost_contacts::ContactService::push(
        &mut profile.contacts,
        saved_contact("kaspatest:same", Some("old-hydra")),
    );

    upsert_incoming_request(
        &profile.contacts,
        &mut profile.chats,
        &profile.settings,
        incoming("kaspatest:same", "new-hydra"),
    );

    let chat = &profile.chats[0];
    assert_eq!(chat.contact_id(), None);
    assert_eq!(chat.label, "kaspatest:same");
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn exact_saved_binding_still_uses_saved_contact_label() {
    let mut profile = Profile::new("p".into(), "Local".into());
    ghost_contacts::ContactService::push(
        &mut profile.contacts,
        saved_contact("kaspatest:same", Some("same-hydra")),
    );

    upsert_incoming_request(
        &profile.contacts,
        &mut profile.chats,
        &profile.settings,
        incoming("kaspatest:same", "same-hydra"),
    );

    let chat = &profile.chats[0];
    assert_eq!(chat.contact_id(), Some("saved-contact"));
    assert_eq!(chat.label, "Old saved contact");
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn incomplete_saved_binding_does_not_auto_match() {
    let mut profile = Profile::new("p".into(), "Local".into());
    ghost_contacts::ContactService::push(
        &mut profile.contacts,
        saved_contact("kaspatest:incomplete", None),
    );

    upsert_incoming_request(
        &profile.contacts,
        &mut profile.chats,
        &profile.settings,
        incoming("KASPATEST:INCOMPLETE", "new-hydra"),
    );

    let chat = &profile.chats[0];
    assert_eq!(chat.contact_id(), None);
    assert_eq!(chat.label, "KASPATEST:INCOMPLETE");
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn same_request_id_from_different_peer_does_not_reuse_old_thread() {
    let mut profile = Profile::new("p".into(), "Local".into());
    let first = incoming("kaspatest:first", "hydra-first");
    upsert_incoming_request(
        &profile.contacts,
        &mut profile.chats,
        &profile.settings,
        first.clone(),
    );
    assert_eq!(profile.chats.len(), 1);

    let mut second = incoming("kaspatest:second", "hydra-second");
    second.request_id = first.request_id;
    upsert_incoming_request(
        &profile.contacts,
        &mut profile.chats,
        &profile.settings,
        second,
    );

    assert_eq!(profile.chats.len(), 2);
    assert_eq!(profile.chats[0].label, "kaspatest:second");
    assert_eq!(profile.chats[1].label, "kaspatest:first");
}

/// Receive the requests `sent` as (id, send time), in order, and return the
/// chats they left behind.
fn received(sent: &[(&str, u64)]) -> ChatStore {
    let mut profile = Profile::new("p".into(), "Local".into());
    for (id, sent_at_ms) in sent {
        let request = HydraIncomingRequestProjection {
            request_id: id.repeat(16),
            sent_at_ms: Some(*sent_at_ms),
            ..incoming("kaspatest:peer", "hydra-peer")
        };
        upsert_incoming_request(
            &profile.contacts,
            &mut profile.chats,
            &profile.settings,
            request,
        );
    }
    profile.chats
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn the_newest_request_wins_whatever_order_mail_arrives_in() {
    for sent in [
        [("0a", 1_000), ("0b", 2_000)],
        [("0b", 2_000), ("0a", 1_000)],
    ] {
        let chats = received(&sent);
        assert_eq!(chats.len(), 1);
        let request = chats[0].incoming_request().unwrap();
        assert_eq!(request.request_id, "0b".repeat(16));
        assert_eq!(request.state, "pending");
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn an_older_request_does_not_reopen_an_accepted_one() {
    let mut chats = received(&[("0b", 2_000)]);
    let id = chats[0].id.clone();
    let peer = PeerBinding::new("kaspatest:peer", "hydra-peer").unwrap();
    assert!(ghost_chat::ChatService::accept_incoming_request(
        &mut chats,
        &id,
        None,
        &peer,
        "0b".repeat(16),
        false,
    ));
    let older = HydraIncomingRequestProjection {
        request_id: "0a".repeat(16),
        sent_at_ms: Some(1_000),
        ..incoming("kaspatest:peer", "hydra-peer")
    };
    let profile = Profile::new("p".into(), "Local".into());
    upsert_incoming_request(&profile.contacts, &mut chats, &profile.settings, older);
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].incoming_request().unwrap().state, "accepted");
}
