use super::request_ingress::{is_call_bootstrap_request, upsert_incoming_request};
use crate::app::state::live_voice;
use crate::model::{
    CallRuntimeEvent, Chat, ChatStore, ContactStore, HydraIncomingRequestProjection,
    HydraMailboxResult, Profile, RealtimeControl, Settings,
};
use ghost_domain::identity::{optional_binding_matches, PeerBinding};
/// Forget a call request that is too old to ring, in whichever of its three
/// carriers it came, so it neither rings, opens a chat, nor gets a paid
/// decline. Hang-ups always pass: they may end a call still ringing here.
pub(super) fn drop_expired_call_request(
    result: &mut HydraMailboxResult,
    sent_at_ms: Option<u64>,
    now_ms: u64,
) {
    if ghost_domain::call::still_ringing(sent_at_ms, now_ms) {
        return;
    }
    result
        .call_signal
        .take_if(|signal| signal.action == "request");
    result
        .incoming_request
        .take_if(|request| is_call_bootstrap_request(request));
    result
        .received
        .take_if(|received| live_voice::is_call_request(&received.plaintext));
}

pub(super) fn collect_call_runtime_events(
    call_signal_is_new: bool,
    result: &HydraMailboxResult,
    events: &mut Vec<CallRuntimeEvent>,
) {
    if call_signal_is_new {
        if let Some(signal) = result.call_signal.as_ref() {
            events.push(CallRuntimeEvent::SignedSignal(signal.clone()));
        }
    }
    if let Some(accepted) = result.contact_accepted.as_ref() {
        events.push(CallRuntimeEvent::ContactAccepted(accepted.clone()));
    }
}

pub(super) fn enqueue_bootstrap_call_control(
    profile: &Profile,
    result: &HydraMailboxResult,
    realtime_controls: &mut Vec<RealtimeControl>,
) -> Result<(), String> {
    let Some(request) = result.incoming_request() else {
        return Ok(());
    };
    let Some(call_id) = request.call_id.as_deref() else {
        return Ok(());
    };
    let Some(live_kind) = call_bootstrap_live_kind(request.call_action.as_deref()) else {
        return Ok(());
    };
    let Some(chat_id) = resolve_call_chat_id(profile, request, call_id) else {
        return Ok(());
    };
    let body = live_voice::encode_live(&live_voice::LiveVoicePacket::new(
        call_id.to_string(),
        live_kind,
    ))?;
    realtime_controls.push(RealtimeControl {
        id: format!("call-bootstrap-{}", request.request_id),
        chat_id,
        session_sid: request.request_id.clone(),
        body,
    });
    Ok(())
}

fn call_bootstrap_live_kind(action: Option<&str>) -> Option<&'static str> {
    match action.unwrap_or("request") {
        "request" => Some("request"),
        "decline" => Some("decline"),
        "cancel" => Some("hangup"),
        _ => None,
    }
}

fn resolve_call_chat_id(
    profile: &Profile,
    request: &HydraIncomingRequestProjection,
    call_id: &str,
) -> Option<String> {
    request_chat_id(profile, call_id).or_else(|| peer_chat_id(profile, request))
}

fn request_chat_id(profile: &Profile, call_id: &str) -> Option<String> {
    profile
        .chats
        .iter()
        .find(|chat| {
            chat.incoming_request().is_some_and(|incoming| {
                incoming.call_id.as_deref() == Some(call_id) && incoming.state != "ignored"
            })
        })
        .map(|chat| chat.id.clone())
}

fn peer_chat_id(profile: &Profile, request: &HydraIncomingRequestProjection) -> Option<String> {
    profile
        .chats
        .iter()
        .find(|chat| chat.reusable_direct() && request_peer_matches(chat, request))
        .map(|chat| chat.id.clone())
}

fn request_peer_matches(chat: &Chat, request: &HydraIncomingRequestProjection) -> bool {
    PeerBinding::new(request.peer_address.clone(), request.peer_hydra_id.clone())
        .ok()
        .is_some_and(|peer| {
            optional_binding_matches(chat.peer_kaspa_address(), chat.peer_hydra_handle(), &peer)
        })
}

pub(super) fn apply_incoming_request(
    contacts: &ContactStore,
    chats: &mut ChatStore,
    settings: &Settings,
    result: &HydraMailboxResult,
    sent_at_ms: Option<u64>,
) {
    let Some(mut request) = result.incoming_request().cloned() else {
        return;
    };
    request.sent_at_ms = sent_at_ms;
    if request.call_id.is_some() && !is_call_bootstrap_request(&request) {
        return;
    }
    upsert_incoming_request(contacts, chats, settings, request);
}

#[cfg(test)]
mod tests;
