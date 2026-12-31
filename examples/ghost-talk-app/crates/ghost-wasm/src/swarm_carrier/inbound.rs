use ghost_api::MailboxEvent;
use ghost_protocol::{swarm_frame_id, SwarmMailboxPacket};

/// Hold a swarm mailbox packet for other peers and, when it is addressed to
/// one of `addresses`, return the same mailbox event a Kaspa block would
/// deliver, marked as swarm-carried and stamped with its original send time.
pub(crate) fn mailbox_event(
    packet: &[u8],
    addresses: &[String],
    received_at_ms: u64,
) -> Option<MailboxEvent> {
    let packet = SwarmMailboxPacket::decode(packet).ok()?;
    super::retention::hold(&packet);
    packet.addressed_to(addresses.iter()).then(|| MailboxEvent {
        transaction_id: swarm_frame_id(&packet.frame),
        blue_score: String::new(),
        payload_hex: hex::encode(&packet.frame),
        block_time: Some(
            packet
                .sent_at_secs
                .saturating_mul(1_000)
                .min(received_at_ms),
        ),
        via_swarm: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn swarm_mail_is_dated_in_milliseconds_and_never_in_the_future() {
        let address = "kaspa:qpeer".to_string();
        let frame = ghost_protocol::fragment(ghost_core::Id128([5; 16]), b"KKTP:ANCHOR:{}")
            .unwrap()
            .remove(0);
        let packet = SwarmMailboxPacket::for_destination(&address, frame, 77).unwrap();
        let packet = packet.encode();
        let sent_at = |received_at_ms| {
            mailbox_event(&packet, std::slice::from_ref(&address), received_at_ms)
                .unwrap()
                .block_time
        };
        assert_eq!(sent_at(90_000), Some(77_000));
        assert_eq!(sent_at(60_000), Some(60_000));
    }
}
