use ghost_api::MailboxEvent;
use ghost_protocol::{kktp_anchor_type, CarrierFrame, GhostContactAccept, GhostContactRequest};
use std::collections::HashSet;

/// Remove the contact requests this wallet has already answered. A restored
/// wallet reads back both the requests it once received and its own signed
/// answers; accepting one again reaches a session its sender has dropped.
pub fn drop_answered_requests(mailbox: &mut Vec<MailboxEvent>, own_addresses: &[String]) {
    let answered = mailbox
        .iter()
        .filter_map(|event| own_answer(event, own_addresses))
        .collect::<HashSet<_>>();
    mailbox.retain(|event| !requested(event).is_some_and(|id| answered.contains(&id)));
}

/// The request id `event` answers, when this wallet signed the answer.
fn own_answer(event: &MailboxEvent, own_addresses: &[String]) -> Option<String> {
    let accepted = GhostContactAccept::decode(&anchor(event, "response")?).ok()?;
    let own = own_addresses.contains(&accepted.acceptor_kaspa_address)
        && crate::verify_contact_accept(&accepted).is_ok();
    own.then_some(accepted.request_id)
}

fn requested(event: &MailboxEvent) -> Option<String> {
    let request = GhostContactRequest::decode(&anchor(event, "discovery")?).ok()?;
    Some(request.request_id)
}

/// The KKTP anchor of `kind` in `event`. Requests and answers each fit in one
/// carrier frame.
fn anchor(event: &MailboxEvent, kind: &str) -> Option<Vec<u8>> {
    let frame = CarrierFrame::decode(&hex::decode(&event.payload_hex).ok()?).ok()?;
    let found = kktp_anchor_type(&frame.payload).ok()?.as_deref() == Some(kind);
    found.then_some(frame.payload)
}

#[cfg(all(test, feature = "upstream"))]
mod tests {
    use super::drop_answered_requests;
    use crate::portal::bootstrap_tests::{address_for, signed_descriptor};
    use ghost_api::MailboxEvent;
    use ghost_protocol::{GhostContactAccept, GhostContactRequest, GHOST_KKTP_VERSION};

    const SENDER: [u8; 32] = [1; 32];
    const OWN: [u8; 32] = [2; 32];

    fn event(carrier: Vec<u8>) -> MailboxEvent {
        let frame = ghost_protocol::fragment(ghost_core::Id128([7; 16]), &carrier)
            .unwrap()
            .remove(0);
        MailboxEvent {
            payload_hex: hex::encode(frame),
            ..Default::default()
        }
    }

    fn request(id: &str) -> MailboxEvent {
        let mut request = GhostContactRequest {
            version: GHOST_KKTP_VERSION,
            request_id: id.repeat(16),
            recipient_kaspa_address: address_for(&OWN),
            sender: signed_descriptor(&SENDER, 3),
            room_invite: None,
            call_invite: None,
            signature_hex: String::new(),
        };
        crate::sign_contact_request(&mut request, &SENDER).unwrap();
        event(request.encode().unwrap())
    }

    fn answer(id: &str) -> GhostContactAccept {
        let mut accepted = GhostContactAccept {
            version: GHOST_KKTP_VERSION,
            request_id: id.repeat(16),
            recipient_kaspa_address: address_for(&SENDER),
            acceptor_kaspa_address: address_for(&OWN),
            responder: signed_descriptor(&OWN, 4),
            signature_hex: String::new(),
        };
        crate::sign_contact_accept(&mut accepted, &OWN).unwrap();
        accepted
    }

    fn kept(mut mailbox: Vec<MailboxEvent>, own_address: String) -> Vec<MailboxEvent> {
        drop_answered_requests(&mut mailbox, &[own_address]);
        mailbox
    }

    #[test]
    fn only_requests_this_wallet_answered_are_dropped() {
        let other = MailboxEvent {
            payload_hex: "47485354".into(),
            ..Default::default()
        };
        let answer = event(answer("12").encode().unwrap());
        let open = request("34");
        assert_eq!(
            kept(
                vec![request("12"), other.clone(), answer.clone(), open.clone()],
                address_for(&OWN),
            ),
            [other, answer, open]
        );
    }

    #[test]
    fn another_wallets_answer_does_not_hide_a_request() {
        let mailbox = vec![request("12"), event(answer("12").encode().unwrap())];
        assert_eq!(kept(mailbox.clone(), address_for(&SENDER)), mailbox);
    }

    #[test]
    fn a_forged_answer_does_not_hide_a_request() {
        let mut forged = answer("12");
        forged.request_id = "34".repeat(16);
        let mailbox = vec![request("34"), event(forged.encode().unwrap())];
        assert_eq!(kept(mailbox.clone(), address_for(&OWN)), mailbox);
    }
}
