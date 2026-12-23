//! Relays one topic subscription's messages to the WebView, tagged with the
//! WebView-owned subscription id.

use ghost_realtime::{NodePayload, NodeTopicMessage};
use p2p_net::{AppMessage, AppSubscription};
use tokio::sync::broadcast::error::RecvError;

/// A source of topic messages; the node's subscription in the app, a plain
/// channel in tests.
pub(super) trait TopicInbox {
    async fn next(&mut self) -> Result<AppMessage, RecvError>;
}

impl TopicInbox for AppSubscription {
    async fn next(&mut self) -> Result<AppMessage, RecvError> {
        self.recv().await
    }
}

/// Emits every message until the inbox closes; lagged gaps are skipped.
pub(super) async fn relay(
    subscription: u64,
    mut inbox: impl TopicInbox,
    mut emit: impl FnMut(NodeTopicMessage),
) {
    loop {
        match inbox.next().await {
            Ok(message) => emit(delivery(subscription, message)),
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        }
    }
}

fn delivery(subscription: u64, message: AppMessage) -> NodeTopicMessage {
    NodeTopicMessage {
        subscription,
        source_peer_id: message.source_peer_id,
        topic: message.topic,
        payload: NodePayload(message.payload),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::broadcast;

    impl TopicInbox for broadcast::Receiver<AppMessage> {
        async fn next(&mut self) -> Result<AppMessage, RecvError> {
            self.recv().await
        }
    }

    fn message(payload: &[u8]) -> AppMessage {
        AppMessage {
            schema_version: 1,
            network_id: 1,
            topic: "room".into(),
            source_peer_id: "alice".into(),
            target_peer_id: None,
            timestamp_ns: 0,
            nonce_hex: String::new(),
            payload: payload.to_vec(),
        }
    }

    #[tokio::test]
    async fn relays_tagged_messages_skipping_lag_until_closed() {
        let (sender, inbox) = broadcast::channel(1);
        sender.send(message(b"lost")).unwrap();
        sender.send(message(b"kept")).unwrap();
        drop(sender);
        let mut seen = Vec::new();
        relay(7, inbox, |delivery| seen.push(delivery)).await;
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].subscription, 7);
        assert_eq!(seen[0].source_peer_id, "alice");
        assert_eq!(seen[0].topic, "room");
        assert_eq!(seen[0].payload.0, b"kept");
    }
}
