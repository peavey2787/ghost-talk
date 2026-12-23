//! Installs `ghost-p2p`'s node host. Commands go through the app's normal
//! invoke path: the shell's native p2p-net node under Tauri, or the
//! standalone web host's in-page browser node. Under Tauri the node's
//! deliveries and events arrive as shell events.

use std::rc::Rc;

use ghost_p2p::{HostFuture, NodeHost};
use ghost_realtime::{NodeTopicMessage, NATIVE_NODE_EVENT, NATIVE_TOPIC_MESSAGE_EVENT};
use serde_json::Value;

struct AppHost;

impl NodeHost for AppHost {
    fn invoke(&self, command: &'static str, args: Value) -> HostFuture {
        Box::pin(super::invoke::invoke::<Value>(command, args))
    }
}

pub(crate) fn install_p2p_host() {
    ghost_p2p::install_node_host(Rc::new(AppHost));
    if !super::is_tauri() {
        return;
    }
    super::listen::<NodeTopicMessage, _>(
        NATIVE_TOPIC_MESSAGE_EVENT,
        ghost_p2p::deliver_node_message,
    );
    super::listen::<Value, _>(NATIVE_NODE_EVENT, ghost_p2p::deliver_node_event);
}
