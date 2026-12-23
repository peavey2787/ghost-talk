//! The command channel to whichever p2p-net node the app runs: the native
//! node inside the app shell (Tauri commands) or, on the standalone web
//! build, the in-page browser node behind the same `p2p_node_*` commands.
//! The host pushes deliveries and node events back through
//! `deliver_node_message` / `deliver_node_event`; subscription ids are
//! allocated here and registered before the host is asked to fill them.

use std::{cell::RefCell, collections::HashMap, future::Future, pin::Pin, rc::Rc};

use futures_channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use futures_util::StreamExt;
use ghost_realtime::{NodePayload, NodeTopicMessage, P2pIncoming};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::events::P2pNetEvent;

pub type HostFuture = Pin<Box<dyn Future<Output = Result<Value, String>>>>;

/// The app's command channel to its p2p-net node.
pub trait NodeHost {
    fn invoke(&self, command: &'static str, args: Value) -> HostFuture;
}

#[derive(Default)]
struct Registry {
    host: Option<Rc<dyn NodeHost>>,
    next_subscription: u64,
    inboxes: HashMap<u64, UnboundedSender<P2pIncoming>>,
    events: Vec<UnboundedSender<P2pNetEvent>>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::default();
}

/// Route this page's p2p traffic through `host`.
pub fn install_node_host(host: Rc<dyn NodeHost>) {
    REGISTRY.with(|registry| registry.borrow_mut().host = Some(host));
}

/// Hand one delivery to the subscription that asked for it.
pub fn deliver_node_message(message: NodeTopicMessage) {
    let incoming = P2pIncoming {
        source_peer_id: message.source_peer_id,
        topic: message.topic,
        packet: message.payload.0,
    };
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        let closed = registry
            .inboxes
            .get(&message.subscription)
            .is_some_and(|inbox| inbox.unbounded_send(incoming).is_err());
        if closed {
            registry.inboxes.remove(&message.subscription);
        }
    });
}

/// Hand one node event to every event subscriber. Events Ghost Talk does not
/// route on (relay accounting and the like) are ignored.
pub fn deliver_node_event(value: Value) {
    let Some(event) = crate::events::parse_event(value) else {
        return;
    };
    REGISTRY.with(|registry| {
        registry
            .borrow_mut()
            .events
            .retain(|subscriber| subscriber.unbounded_send(event.clone()).is_ok());
    });
}

pub(crate) fn subscribe_events() -> UnboundedReceiver<P2pNetEvent> {
    let (sender, receiver) = unbounded();
    REGISTRY.with(|registry| registry.borrow_mut().events.push(sender));
    receiver
}

/// A topic subscription; dropping it releases the host's forwarder.
pub(crate) struct HostInbox {
    id: u64,
    receiver: UnboundedReceiver<P2pIncoming>,
}

impl HostInbox {
    pub(crate) async fn recv(&mut self) -> Result<P2pIncoming, String> {
        self.receiver
            .next()
            .await
            .ok_or_else(|| "p2p subscription closed".to_string())
    }
}

impl Drop for HostInbox {
    fn drop(&mut self) {
        let id = self.id;
        REGISTRY.with(|registry| registry.borrow_mut().inboxes.remove(&id));
        wasm_bindgen_futures::spawn_local(async move {
            let _ = invoke("p2p_node_unsubscribe", json!({ "subscription": id })).await;
        });
    }
}

pub(crate) async fn subscribe(topic: &str) -> Result<HostInbox, String> {
    let (sender, receiver) = unbounded();
    let id = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        registry.next_subscription += 1;
        let id = registry.next_subscription;
        registry.inboxes.insert(id, sender);
        id
    });
    let inbox = HostInbox { id, receiver };
    invoke(
        "p2p_node_subscribe",
        json!({ "subscription": id, "topic": topic }),
    )
    .await?;
    Ok(inbox)
}

pub(crate) async fn invoke_as<T: DeserializeOwned>(
    command: &'static str,
    args: Value,
) -> Result<T, String> {
    let value = invoke(command, args).await?;
    serde_json::from_value(value).map_err(|error| format!("{command} response: {error}"))
}

pub(crate) async fn invoke(command: &'static str, args: Value) -> Result<Value, String> {
    let host = REGISTRY
        .with(|registry| registry.borrow().host.clone())
        .ok_or_else(|| "the p2p node host is not installed".to_string())?;
    host.invoke(command, args).await
}

pub(crate) fn payload(bytes: &[u8]) -> NodePayload {
    NodePayload(bytes.to_vec())
}
