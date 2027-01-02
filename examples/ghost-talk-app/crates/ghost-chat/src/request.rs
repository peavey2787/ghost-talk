use serde::{Deserialize, Serialize};

pub use ghost_protocol::GhostRoomInviteContext as RoomInviteMeta;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingRequest {
    pub request_id: String,
    pub peer_hydra_id: String,
    pub peer_address: String,
    pub local_address: String,
    pub signed_request_hex: String,
    #[serde(default)]
    pub room_invite: Option<RoomInviteMeta>,
    #[serde(default)]
    pub call_id: Option<String>,
    #[serde(default)]
    pub call_action: Option<String>,
    /// When the request was sent, if its carrier told.
    #[serde(default)]
    pub sent_at_ms: Option<u64>,
    #[serde(default = "pending_state")]
    pub state: String,
}

fn pending_state() -> String {
    "pending".to_string()
}

impl Default for IncomingRequest {
    fn default() -> Self {
        Self {
            request_id: String::new(),
            peer_hydra_id: String::new(),
            peer_address: String::new(),
            local_address: String::new(),
            signed_request_hex: String::new(),
            room_invite: None,
            call_id: None,
            call_action: None,
            sent_at_ms: None,
            state: pending_state(),
        }
    }
}

impl IncomingRequest {
    pub fn set_state(&mut self, state: impl Into<String>) {
        self.state = state.into();
    }

    /// Whether this request is known to be newer than one sent at `other`.
    pub fn sent_after(&self, other: Option<u64>) -> bool {
        matches!((self.sent_at_ms, other), (Some(own), Some(other)) if own > other)
    }
}

#[cfg(test)]
mod tests {
    use super::IncomingRequest;

    #[test]
    fn default_request_is_pending_like_deserialized_missing_state() {
        assert_eq!(IncomingRequest::default().state, "pending");
    }

    #[test]
    fn only_a_request_known_to_be_newer_counts_as_sent_after() {
        let sent_at = |sent_at_ms| IncomingRequest {
            sent_at_ms,
            ..Default::default()
        };
        assert!(sent_at(Some(2)).sent_after(Some(1)));
        assert!(!sent_at(Some(1)).sent_after(Some(1)));
        assert!(!sent_at(Some(2)).sent_after(None));
        assert!(!sent_at(None).sent_after(Some(1)));
    }
}
