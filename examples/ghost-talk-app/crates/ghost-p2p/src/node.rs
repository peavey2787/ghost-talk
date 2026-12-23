//! p2p-net's in-page browser node, used only by the standalone web build's
//! command host. It serves the same `p2p_node_*` contract as the native node:
//! subscriptions and node events are forwarded to `deliver_node_message` /
//! `deliver_node_event`.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use futures_channel::oneshot;
use futures_util::future::{select, Either};
use ghost_realtime::{
    ghost_node_config, storage_namespace, LocalP2pBinding, NodePayload, NodeTopicMessage,
    P2pStartConfig,
};
use js_sys::{Reflect, Uint8Array};
use p2p_net::wasm::WasmNode;
use p2p_net::wasm::{WasmEventSubscription, WasmSubscription};
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;

use crate::host::{deliver_node_event, deliver_node_message};

/// Shutdown waits up to 60 s for in-flight operations to release the node.
const SHUTDOWN_POLL_MS: u32 = 250;
const SHUTDOWN_POLLS: u32 = 240;

/// Clones share one node; `shutdown` waits for the other clones to drop.
#[derive(Clone)]
pub struct BrowserNode {
    node: Rc<WasmNode>,
    subscriptions: Rc<RefCell<HashMap<u64, oneshot::Sender<()>>>>,
}

impl BrowserNode {
    pub async fn start(config: &P2pStartConfig) -> Result<Self, String> {
        let node_config = ghost_node_config(&config.network_id, &config.infrastructure);
        let value = serde_wasm_bindgen::to_value(&node_config)
            .map_err(|error| format!("p2p-net config: {error}"))?;
        let node = WasmNode::start(value, storage_namespace(&config.profile_id))
            .await
            .map_err(js_error)?;
        spawn_local(forward_events(node.subscribe_events()));
        Ok(Self {
            node: Rc::new(node),
            subscriptions: Rc::default(),
        })
    }

    pub async fn local_binding(&self) -> Result<LocalP2pBinding, String> {
        let value = self.node.local_binding().await.map_err(js_error)?;
        let binding: LocalP2pBinding = serde_wasm_bindgen::from_value(value)
            .map_err(|error| format!("invalid p2p-net local binding: {error}"))?;
        Ok(binding.with_peer_suffixes())
    }

    pub async fn connect(&self, address: String) -> Result<(), String> {
        self.node.connect_peer(address).await.map_err(js_error)
    }

    pub async fn send(&self, peer: String, topic: String, payload: &[u8]) -> Result<(), String> {
        let bytes = Uint8Array::from(payload);
        self.node
            .send_message(peer, topic, bytes)
            .await
            .map_err(js_error)
    }

    pub async fn broadcast(&self, topic: String, payload: &[u8]) -> Result<(), String> {
        let bytes = Uint8Array::from(payload);
        self.node.broadcast(topic, bytes).await.map_err(js_error)
    }

    /// Forwards `topic` deliveries tagged with the caller's `subscription` id.
    pub async fn subscribe(&self, subscription: u64, topic: String) -> Result<(), String> {
        let inbox = self.node.subscribe(topic).await.map_err(js_error)?;
        let (cancel, cancelled) = oneshot::channel();
        if let Some(previous) = self.subscriptions.borrow_mut().insert(subscription, cancel) {
            let _ = previous.send(());
        }
        spawn_local(forward_messages(subscription, inbox, cancelled));
        Ok(())
    }

    pub fn unsubscribe(&self, subscription: u64) {
        if let Some(cancel) = self.subscriptions.borrow_mut().remove(&subscription) {
            let _ = cancel.send(());
        }
    }

    /// p2p-net's most recent application dial failure, for redial traces.
    pub async fn last_dial_error(&self) -> Option<String> {
        let json = self.node.snapshot().await.ok()?;
        let snapshot: serde_json::Value = serde_json::from_str(&json).ok()?;
        snapshot["last_application_dial_error"]
            .as_str()
            .map(str::to_owned)
    }

    /// Stops the node once in-flight operations release it. Dropping it
    /// un-shut would leave its swarm running, still holding relay circuits
    /// and the profile lock.
    pub async fn shutdown(self) -> Result<(), String> {
        for (_, cancel) in self.subscriptions.borrow_mut().drain() {
            let _ = cancel.send(());
        }
        let mut node = self.node;
        for _ in 0..SHUTDOWN_POLLS {
            match Rc::try_unwrap(node) {
                Ok(mut owned) => return owned.shutdown().await.map_err(js_error),
                Err(shared) => node = shared,
            }
            gloo_timers::future::TimeoutFuture::new(SHUTDOWN_POLL_MS).await;
        }
        Err("p2p-net stayed busy; shutdown abandoned".into())
    }
}

async fn forward_messages(
    subscription: u64,
    mut inbox: WasmSubscription,
    mut cancelled: oneshot::Receiver<()>,
) {
    loop {
        let next = Box::pin(inbox.recv());
        let value = match select(next, &mut cancelled).await {
            Either::Left((Ok(value), _)) => value,
            Either::Left((Err(_), _)) | Either::Right(_) => return,
        };
        if let Ok(message) = read_message(subscription, &value) {
            deliver_node_message(message);
        }
    }
}

async fn forward_events(mut events: WasmEventSubscription) {
    while let Ok(value) = events.recv().await {
        if let Ok(event) = serde_wasm_bindgen::from_value(value) {
            deliver_node_event(event);
        }
    }
}

fn read_message(subscription: u64, value: &JsValue) -> Result<NodeTopicMessage, String> {
    let field = |name: &str| Reflect::get(value, &JsValue::from_str(name)).map_err(js_error);
    let text = |name: &str| {
        field(name)?
            .as_string()
            .ok_or_else(|| format!("p2p-net message field {name} is not a string"))
    };
    Ok(NodeTopicMessage {
        subscription,
        source_peer_id: text("sourcePeerId")?,
        topic: text("topic")?,
        payload: NodePayload(Uint8Array::new(&field("payload")?).to_vec()),
    })
}

fn js_error(value: JsValue) -> String {
    Reflect::get(&value, &JsValue::from_str("message"))
        .ok()
        .and_then(|message| message.as_string())
        .or_else(|| value.as_string())
        .unwrap_or_else(|| "p2p-net browser operation failed".into())
}
