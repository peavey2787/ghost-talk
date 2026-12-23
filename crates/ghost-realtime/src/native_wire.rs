//! Wire shapes between an app's WebView and the p2p-net node its native shell
//! runs. Payload bytes travel as base64 text inside the JSON IPC messages.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Native event carrying one delivery on a WebView subscription.
pub const NATIVE_TOPIC_MESSAGE_EVENT: &str = "p2p-node-message";
/// Native event carrying one p2p-net `NodeEvent`.
pub const NATIVE_NODE_EVENT: &str = "p2p-node-event";

/// One delivery for the WebView subscription `subscription`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeTopicMessage {
    pub subscription: u64,
    pub source_peer_id: String,
    pub topic: String,
    pub payload: NodePayload,
}

/// Opaque packet bytes, serialized as base64.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NodePayload(pub Vec<u8>);

impl Serialize for NodePayload {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for NodePayload {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD
            .decode(text)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_messages_round_trip_with_base64_payloads() {
        let message = NodeTopicMessage {
            subscription: 7,
            source_peer_id: "peer".into(),
            topic: "t".into(),
            payload: NodePayload(vec![0, 1, 254, 255]),
        };
        let json = serde_json::to_string(&message).unwrap();
        assert_eq!(
            json,
            r#"{"subscription":7,"sourcePeerId":"peer","topic":"t","payload":"AAH+/w=="}"#
        );
        assert_eq!(
            serde_json::from_str::<NodeTopicMessage>(&json).unwrap(),
            message
        );
        assert!(serde_json::from_str::<NodePayload>("\"!!\"").is_err());
    }
}
