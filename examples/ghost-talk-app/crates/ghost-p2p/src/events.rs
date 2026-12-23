//! Mirror of p2p-net's transport-neutral browser event schema.
//! `ghost-realtime`'s `browser_contract` test pins the upstream side.

use ghost_realtime::LocalP2pBinding;
use serde::Deserialize;

/// Coarse p2p-net lifecycle events relevant to Ghost Talk routing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum P2pNetEvent {
    LocalBindingChanged(LocalP2pBinding),
    PeerConnected(String),
    PeerDisconnected(String),
    Online,
    Offline,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub(crate) enum NodeEventWire {
    LocalBindingChanged(LocalP2pBinding),
    PeerConnected { peer_id: String },
    PeerDisconnected { peer_id: String },
    Online,
    Offline,
}

impl From<NodeEventWire> for P2pNetEvent {
    fn from(event: NodeEventWire) -> Self {
        match event {
            NodeEventWire::LocalBindingChanged(binding) => {
                Self::LocalBindingChanged(binding.with_peer_suffixes())
            }
            NodeEventWire::PeerConnected { peer_id } => Self::PeerConnected(peer_id),
            NodeEventWire::PeerDisconnected { peer_id } => Self::PeerDisconnected(peer_id),
            NodeEventWire::Online => Self::Online,
            NodeEventWire::Offline => Self::Offline,
        }
    }
}

/// Parse a p2p-net node event; events Ghost Talk does not route on yield `None`.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn parse_event(value: serde_json::Value) -> Option<P2pNetEvent> {
    serde_json::from_value::<NodeEventWire>(value)
        .ok()
        .map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(json: &str) -> P2pNetEvent {
        serde_json::from_str::<NodeEventWire>(json).unwrap().into()
    }

    #[test]
    fn unrouted_events_are_ignored() {
        let value = serde_json::json!({"event": "relay_circuit_opened", "circuit_id": 1});
        assert_eq!(parse_event(value), None);
        let online = serde_json::json!({"event": "online"});
        assert_eq!(parse_event(online), Some(P2pNetEvent::Online));
    }

    #[test]
    fn upstream_event_schema_maps_to_ghost_events() {
        assert_eq!(
            event(r#"{"event":"peer_connected","peer_id":"a"}"#),
            P2pNetEvent::PeerConnected("a".into())
        );
        assert_eq!(
            event(r#"{"event":"peer_disconnected","peer_id":"a"}"#),
            P2pNetEvent::PeerDisconnected("a".into())
        );
        assert_eq!(event(r#"{"event":"online"}"#), P2pNetEvent::Online);
        assert_eq!(event(r#"{"event":"offline"}"#), P2pNetEvent::Offline);
        let changed = event(
            r#"{"event":"local_binding_changed","peer_id":"me","dial_addresses":["/ip4/1.2.3.4/tcp/1/p2p/relay/p2p-circuit"]}"#,
        );
        assert_eq!(
            changed,
            P2pNetEvent::LocalBindingChanged(LocalP2pBinding {
                peer_id: "me".into(),
                dial_addresses: vec!["/ip4/1.2.3.4/tcp/1/p2p/relay/p2p-circuit/p2p/me".into()],
            })
        );
    }
}
