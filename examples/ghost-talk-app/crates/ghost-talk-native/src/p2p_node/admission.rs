//! Applies the user's IP policy to the running node. p2p-net has no address
//! filter of its own, so a peer that connects from a refused address is
//! disconnected as soon as its connection is reported.

use ghost_realtime::IpPolicy;
use p2p_net::{NodeEvent, NodeHandle, PeerId};

/// Disconnects the peer named by a `PeerConnected` event when its known
/// addresses are refused. Other events, and an inactive policy, do nothing.
pub(super) async fn enforce(node: &NodeHandle, policy: &IpPolicy, event: &NodeEvent) {
    let NodeEvent::PeerConnected { peer_id } = event else {
        return;
    };
    if !policy.is_active() {
        return;
    }
    let Ok(peers) = node.get_peers().await else {
        return;
    };
    let addresses = peers
        .into_iter()
        .find(|peer| &peer.peer_id == peer_id)
        .map(|peer| peer.addresses)
        .unwrap_or_default();
    if policy.admits_peer(&addresses) {
        return;
    }
    if let Ok(peer) = peer_id.parse::<PeerId>() {
        let _ = node.disconnect_peer(peer).await;
    }
}
