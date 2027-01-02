use super::{
    super::events::{GTACK_MAGIC, GTCR_MAGIC},
    kktp_mailbox_id, Deserialize, KktpDirection, KktpMailboxMessage, KKTP_ANCHOR_PREFIX,
};

/// The public fields by which a carrier names its recipient.
#[derive(Deserialize)]
struct Recipient {
    recipient_kaspa_address: Option<String>,
    destination_hydra_id: Option<String>,
    initiator_hydra_id: Option<String>,
    responder_hydra_id: Option<String>,
}

/// Whether `envelope` names a recipient other than this identity and wallet.
/// Such mail can never become readable here. A carrier that names nobody, or
/// that cannot be read, is not foreign: only opening it can tell.
pub fn is_foreign_envelope(
    envelope: &[u8],
    hydra_id: &str,
    owns_address: impl Fn(&str) -> bool,
) -> bool {
    match KktpMailboxMessage::decode(envelope) {
        Ok(message) => is_foreign_message(&message, hydra_id),
        Err(_) => named_recipient(envelope)
            .is_some_and(|recipient| recipient.is_foreign(hydra_id, owns_address)),
    }
}

/// A message does not name its recipient, but its mailbox id binds both
/// identities and the session.
fn is_foreign_message(message: &KktpMailboxMessage, hydra_id: &str) -> bool {
    let sender = message.sender_hydra_id.as_str();
    let (initiator, responder) = match message.direction {
        KktpDirection::AtoB => (sender, hydra_id),
        KktpDirection::BtoA => (hydra_id, sender),
    };
    kktp_mailbox_id(&message.sid, initiator, responder)
        .is_ok_and(|mailbox_id| mailbox_id != message.mailbox_id)
}

fn named_recipient(envelope: &[u8]) -> Option<Recipient> {
    let body = [KKTP_ANCHOR_PREFIX, &GTCR_MAGIC, &GTACK_MAGIC]
        .into_iter()
        .find_map(|prefix| envelope.strip_prefix(prefix))?;
    serde_json::from_slice(body).ok()
}

impl Recipient {
    fn is_foreign(&self, hydra_id: &str, owns_address: impl Fn(&str) -> bool) -> bool {
        if let Some(address) = &self.recipient_kaspa_address {
            return !owns_address(address);
        }
        let mut named = [
            &self.destination_hydra_id,
            &self.initiator_hydra_id,
            &self.responder_hydra_id,
        ]
        .into_iter()
        .flatten()
        .peekable();
        named.peek().is_some() && named.all(|id| id != hydra_id)
    }
}

#[cfg(test)]
mod tests;
