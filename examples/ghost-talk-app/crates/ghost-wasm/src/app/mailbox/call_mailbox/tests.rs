use super::*;
use crate::model::{HydraCallSignalProjection, ReceivedProjection};

const CALL_ID: &str = "0123456789abcdef0123456789abcdef";
const NOW_MS: u64 = 1_800_000_000_000;
const HOURS_AGO_MS: u64 = NOW_MS - 11 * 60 * 60 * 1_000;

fn received(plaintext: String) -> Option<ReceivedProjection> {
    Some(ReceivedProjection {
        from: "hydra".into(),
        plaintext,
        content_type: None,
        session_sid: Some("sid".into()),
    })
}

/// One result carrying `action` in all three call carriers at once.
fn call_result(action: &str) -> HydraMailboxResult {
    let packet = live_voice::LiveVoicePacket::new(CALL_ID.to_string(), action);
    HydraMailboxResult {
        call_signal: Some(HydraCallSignalProjection {
            call_id: CALL_ID.into(),
            action: action.into(),
            ..Default::default()
        }),
        incoming_request: Some(HydraIncomingRequestProjection {
            call_id: Some(CALL_ID.into()),
            call_action: Some(action.into()),
            ..Default::default()
        }),
        received: received(live_voice::encode_live(&packet).unwrap()),
        ..Default::default()
    }
}

fn kept(mut result: HydraMailboxResult, sent_at_ms: u64) -> [bool; 3] {
    drop_expired_call_request(&mut result, Some(sent_at_ms), NOW_MS);
    [
        result.call_signal.is_some(),
        result.incoming_request.is_some(),
        result.received.is_some(),
    ]
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn an_old_call_request_is_dropped_from_every_carrier() {
    assert_eq!(kept(call_result("request"), HOURS_AGO_MS), [false; 3]);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn a_recent_call_request_still_rings() {
    assert_eq!(kept(call_result("request"), NOW_MS - 5_000), [true; 3]);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn an_old_hang_up_still_ends_a_ringing_call() {
    assert_eq!(kept(call_result("hangup"), HOURS_AGO_MS), [true; 3]);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn old_chat_requests_and_messages_are_kept() {
    let result = HydraMailboxResult {
        incoming_request: Some(HydraIncomingRequestProjection::default()),
        received: received("hello".into()),
        ..call_result("request")
    };
    assert_eq!(kept(result, HOURS_AGO_MS), [false, true, true]);
}
