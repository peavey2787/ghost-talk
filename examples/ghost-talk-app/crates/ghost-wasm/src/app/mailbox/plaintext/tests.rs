use super::*;

#[wasm_bindgen_test::wasm_bindgen_test]
fn a_received_message_is_dated_when_it_was_sent() {
    let sent_at_ms = 1_800_000_000_000;
    let mut chats = ChatStore::default();
    let mut contacts = ContactStore::default();
    let chat_id = ensure_visible_direct_chat(&mut chats, &mut contacts, "hydra", "sid", None);
    let envelope = storage::ReadyEnvelope {
        packet_id: "packet".into(),
        envelope_hex: String::new(),
        transaction_id: "tx".into(),
        block_time: Some(sent_at_ms),
        via_swarm: false,
    };

    insert_direct_message(&mut chats, &chat_id, &envelope, "wire", "sid", "hello");

    let created_at = chats[0].messages()[0].created_at;
    assert_eq!(created_at, sent_at_ms as f64);
}
