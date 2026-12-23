//! Ghost Talk's adapter for the shared realtime transport contract.
//!
//! The contract (`GhostP2pTransport`, session bindings, route state) is owned
//! by `ghost-realtime`; this crate implements it over the app's one p2p-net
//! node, reached through an installed `NodeHost`: the native node in the app
//! shells, or `BrowserNode` behind the standalone web build's command host.

#![forbid(unsafe_code)]

mod events;
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(any(target_arch = "wasm32", test))]
mod incoming;
#[cfg(target_arch = "wasm32")]
mod node;
#[cfg(target_arch = "wasm32")]
mod transport;

pub use events::P2pNetEvent;
pub use ghost_realtime::{
    GhostP2pTransport, LocalP2pBinding, P2pInfrastructure, P2pRouteState, P2pStartConfig,
    P2pSubscription, SessionPeerBinding,
};
#[cfg(target_arch = "wasm32")]
pub use host::{deliver_node_event, deliver_node_message, install_node_host, HostFuture, NodeHost};
#[cfg(target_arch = "wasm32")]
pub use node::BrowserNode;
#[cfg(target_arch = "wasm32")]
pub use transport::{
    P2pNetEventSubscription, P2pNetSubscription, P2pNetTopicSubscription, P2pNetTransport,
};
