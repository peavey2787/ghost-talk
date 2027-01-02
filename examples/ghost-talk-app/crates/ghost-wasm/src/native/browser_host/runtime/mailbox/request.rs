use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ghost_api::{HydraIncomingRequestProjection, HydraMailboxResult, MailboxSendResult};
use ghost_hydra::HydraFacade;
use ghost_kaspa::wallet::{WalletPublic, WalletSecret};
use serde_json::Value;

use super::common::{discard, frame, BrowserWallet};
use crate::native::browser_host::{runtime::session, support::util::required_str, HYDRA_RUNTIMES};

pub(super) async fn send_contact_request(args: &Value) -> Result<MailboxSendResult, String> {
    let mut wallet = BrowserWallet::open(args)?;
    let destination = required_str(args, "destination")?;
    let request_id = required_str(args, "requestId")?;
    let request = build_contact_request(args, &wallet.secret, &wallet.public)?;
    let sent = wallet
        .send(
            args,
            destination,
            frame(&request.encode()?)?,
            true,
            Some(request_id.to_owned()),
        )
        .await?;
    session::remember_contact_request(&wallet.profile_id, request_id)?;
    Ok(sent)
}

fn build_contact_request(
    args: &Value,
    secret: &WalletSecret,
    public: &WalletPublic,
) -> Result<ghost_protocol::GhostContactRequest, String> {
    let profile_id = required_str(args, "profileId")?;
    let identity_id = required_str(args, "identityId")?;
    let descriptor = ghost_kaspa::build_private_descriptor(
        secret,
        public,
        &contact_card(profile_id, identity_id)?,
        identity_id,
        required_str(args, "senderDisplayName")?,
    )?;
    let mut request = ghost_protocol::GhostContactRequest {
        version: ghost_protocol::GHOST_KKTP_VERSION,
        request_id: required_str(args, "requestId")?.to_owned(),
        recipient_kaspa_address: required_str(args, "destination")?.to_owned(),
        sender: descriptor,
        room_invite: room_invite(args)?,
        call_invite: call_invite(args)?,
        signature_hex: String::new(),
    };
    let mut signing_key = ghost_kaspa::wallet::receive_private_key(secret, 0)?;
    let signed = ghost_kaspa::sign_contact_request(&mut request, &signing_key);
    zeroize::Zeroize::zeroize(&mut signing_key);
    signed?;
    request.encode()?;
    Ok(request)
}

pub(in crate::native::browser_host) fn receive_contact_request(
    profile_id: &str,
    identity_id: &str,
    local_addresses: &[String],
    envelope: &[u8],
) -> Result<HydraMailboxResult, String> {
    let request = ghost_protocol::GhostContactRequest::decode(envelope)?;
    ghost_kaspa::verify_contact_request(&request)?;
    // Our own sent request, read back from the archive or a live block.
    if request.sender.hydra_identity_id == identity_id {
        return Ok(discard());
    }
    if !local_addresses
        .iter()
        .any(|address| address == &request.recipient_kaspa_address)
    {
        return Err("contact request is not addressed to this Ghost Talk wallet".into());
    }
    let card = BASE64
        .decode(&request.sender.hydra_contact_card_b64)
        .map_err(|_| "contact-request HYDRA contact card is not valid base64".to_string())?;
    let peer_hydra_id = preview_contact(profile_id, identity_id, &card, &request)?;
    Ok(HydraMailboxResult {
        incoming_request: Some(HydraIncomingRequestProjection {
            request_id: request.request_id,
            peer_address: request.sender.kaspa_address,
            local_address: request.recipient_kaspa_address,
            peer_label: request.sender.display_name,
            peer_hydra_id,
            signed_request_hex: hex::encode(envelope),
            room_invite: request
                .room_invite
                .map(|invite| ghost_chat::RoomInviteMeta {
                    room_id: invite.room_id,
                    room_name: invite.room_name,
                }),
            call_id: request
                .call_invite
                .as_ref()
                .map(|invite| invite.call_id.clone()),
            call_action: request.call_invite.map(|invite| invite.action),
            sent_at_ms: None,
        }),
        discard: true,
        ..Default::default()
    })
}

fn preview_contact(
    profile_id: &str,
    identity_id: &str,
    card: &[u8],
    request: &ghost_protocol::GhostContactRequest,
) -> Result<String, String> {
    HYDRA_RUNTIMES.with(|runtimes| {
        let runtimes = runtimes.borrow();
        let hydra = runtimes
            .get(profile_id)
            .ok_or_else(|| "HYDRA profile must be unlocked before receiving mail".to_string())?;
        ensure_unlocked(hydra, identity_id)?;
        let contact = hydra.preview_contact(card)?;
        if request.sender.hydra_identity_id != contact.handle {
            return Err(
                "contact-request HYDRA identity does not match its authenticated contact card"
                    .into(),
            );
        }
        Ok(contact.handle)
    })
}

fn ensure_unlocked(hydra: &HydraFacade, identity_id: &str) -> Result<(), String> {
    hydra
        .list_identities()
        .iter()
        .any(|identity| identity.id == identity_id && identity.unlocked)
        .then_some(())
        .ok_or_else(|| "selected HYDRA identity is not unlocked".to_string())
}

fn contact_card(profile_id: &str, identity_id: &str) -> Result<Vec<u8>, String> {
    HYDRA_RUNTIMES.with(|runtimes| {
        let runtimes = runtimes.borrow();
        let hydra = runtimes
            .get(profile_id)
            .ok_or_else(|| "HYDRA profile must be unlocked before sending mail".to_string())?;
        ensure_unlocked(hydra, identity_id)?;
        hydra.contact_card()
    })
}

fn room_invite(args: &Value) -> Result<Option<ghost_protocol::GhostRoomInviteContext>, String> {
    match (
        args.get("roomId").and_then(Value::as_str),
        args.get("roomName").and_then(Value::as_str),
    ) {
        (None, None) => Ok(None),
        (Some(room_id), Some(room_name)) => Ok(Some(ghost_protocol::GhostRoomInviteContext {
            room_id: room_id.to_owned(),
            room_name: room_name.to_owned(),
        })),
        _ => Err("room invite bootstrap requires both room id and room name".into()),
    }
}

fn call_invite(args: &Value) -> Result<Option<ghost_protocol::GhostCallInviteContext>, String> {
    let Some(call_id) = args.get("callId").and_then(Value::as_str) else {
        return Ok(None);
    };
    let action = args
        .get("callAction")
        .and_then(Value::as_str)
        .unwrap_or("request");
    Ok(Some(ghost_protocol::GhostCallInviteContext {
        call_id: call_id.to_owned(),
        action: action.to_owned(),
    }))
}

#[cfg(test)]
mod tests {
    use super::receive_contact_request;

    /// A signed request from HYDRA identity `identity` to another wallet.
    fn sent_request(identity: &str) -> Vec<u8> {
        let mnemonic = format!("{}art", "abandon ".repeat(23));
        let (secret, public) =
            ghost_kaspa::wallet::import_wallet(&mnemonic, "", "m/44'/111111'/0'", "testnet-10")
                .unwrap();
        let sender =
            ghost_kaspa::build_private_descriptor(&secret, &public, &[1, 2, 3, 4], identity, "Me")
                .unwrap();
        let mut request = ghost_protocol::GhostContactRequest {
            version: ghost_protocol::GHOST_KKTP_VERSION,
            request_id: "12".repeat(16),
            recipient_kaspa_address: public.receive_addresses[1].clone(),
            sender,
            room_invite: None,
            call_invite: None,
            signature_hex: String::new(),
        };
        let key = ghost_kaspa::wallet::receive_private_key(&secret, 0).unwrap();
        ghost_kaspa::sign_contact_request(&mut request, &key).unwrap();
        request.encode().unwrap()
    }

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn our_own_request_read_back_from_the_chain_is_finished_not_retried() {
        let identity = "ab".repeat(32);
        let envelope = sent_request(&identity);
        let result = receive_contact_request("p", &identity, &[], &envelope).unwrap();
        assert!(result.discard && result.incoming_request.is_none());

        let other = "cd".repeat(32);
        assert!(receive_contact_request("p", &other, &[], &envelope).is_err());
    }
}
