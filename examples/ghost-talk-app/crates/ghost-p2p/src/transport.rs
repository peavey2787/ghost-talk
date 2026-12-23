use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt;
use serde_json::json;

use ghost_realtime::{
    session_topic, GhostP2pTransport, LocalP2pBinding, P2pFuture, P2pIncoming, P2pStartConfig,
    P2pSubscription, SessionPeerBinding, SessionPeerBindings,
};

use crate::events::P2pNetEvent;
use crate::host::{self, HostInbox};
use crate::incoming::admit;

type SharedBindings = Rc<RefCell<SessionPeerBindings>>;

/// Ghost Talk's realtime transport over the app's one p2p-net node, reached
/// through the installed `NodeHost`. Clones share the node and one binding
/// table, so a caller can clone the handle out of UI
/// state instead of holding a borrow across an await.
#[derive(Clone, Default)]
pub struct P2pNetTransport {
    started: Rc<Cell<bool>>,
    bindings: SharedBindings,
}

pub struct P2pNetSubscription {
    inner: HostInbox,
    bindings: SharedBindings,
    sid: [u8; 16],
}

pub struct P2pNetEventSubscription {
    inner: UnboundedReceiver<P2pNetEvent>,
}

/// A shared gossip topic (swarm mailbox, room directory). Deliveries carry the
/// authenticated source peer; the payload's own signatures decide admission.
pub struct P2pNetTopicSubscription {
    inner: HostInbox,
}

impl P2pNetTransport {
    fn ensure_started(&self) -> Result<(), String> {
        if self.started.get() {
            Ok(())
        } else {
            Err("p2p-net has not started".to_string())
        }
    }

    pub fn subscribe_events(&self) -> Result<P2pNetEventSubscription, String> {
        self.ensure_started()?;
        let inner = host::subscribe_events();
        Ok(P2pNetEventSubscription { inner })
    }

    /// Gossip `payload` to every subscriber of a shared `topic`.
    pub async fn publish(&self, topic: &str, payload: &[u8]) -> Result<(), String> {
        self.ensure_started()?;
        let args = json!({ "topic": topic, "payload": host::payload(payload) });
        host::invoke("p2p_node_broadcast", args).await.map(drop)
    }

    pub async fn subscribe_topic(&self, topic: &str) -> Result<P2pNetTopicSubscription, String> {
        self.ensure_started()?;
        let inner = host::subscribe(topic).await?;
        Ok(P2pNetTopicSubscription { inner })
    }

    /// p2p-net's most recent application dial failure, for redial traces.
    pub async fn last_dial_error(&self) -> Option<String> {
        self.ensure_started().ok()?;
        host::invoke_as("p2p_node_dial_error", json!({}))
            .await
            .ok()
            .flatten()
    }

    pub fn has_bound_peer(&self, peer_id: &str) -> bool {
        self.bindings.borrow().contains_peer(peer_id)
    }
}

impl P2pNetEventSubscription {
    pub async fn next(&mut self) -> Result<P2pNetEvent, String> {
        self.inner
            .next()
            .await
            .ok_or_else(|| "p2p-net node events closed".to_string())
    }
}

impl P2pNetTopicSubscription {
    pub async fn next(&mut self) -> Result<P2pIncoming, String> {
        self.inner.recv().await
    }
}

impl P2pSubscription for P2pNetSubscription {
    fn next<'a>(&'a mut self) -> P2pFuture<'a, Option<P2pIncoming>> {
        Box::pin(async move {
            loop {
                let incoming = self.inner.recv().await?;
                if let Some(admitted) = admit(&self.sid, &self.bindings.borrow(), incoming) {
                    return Ok(Some(admitted));
                }
            }
        })
    }
}

impl GhostP2pTransport for P2pNetTransport {
    type Subscription = P2pNetSubscription;

    fn start<'a>(&'a mut self, config: P2pStartConfig) -> P2pFuture<'a, LocalP2pBinding> {
        Box::pin(async move {
            if self.started.get() {
                return self.local_binding().await;
            }
            let config = serde_json::to_value(&config).map_err(|error| error.to_string())?;
            let binding: LocalP2pBinding =
                host::invoke_as("p2p_node_start", json!({ "config": config })).await?;
            self.started.set(true);
            Ok(binding.with_peer_suffixes())
        })
    }

    fn local_binding<'a>(&'a self) -> P2pFuture<'a, LocalP2pBinding> {
        Box::pin(async move {
            self.ensure_started()?;
            let binding: LocalP2pBinding =
                host::invoke_as("p2p_node_local_binding", json!({})).await?;
            Ok(binding.with_peer_suffixes())
        })
    }

    fn bind_session<'a>(&'a mut self, binding: SessionPeerBinding) -> P2pFuture<'a, ()> {
        Box::pin(async move { self.bindings.borrow_mut().bind(binding) })
    }

    fn connect<'a>(&'a mut self, address: &'a str) -> P2pFuture<'a, ()> {
        Box::pin(async move {
            self.ensure_started()?;
            host::invoke("p2p_node_connect", json!({ "address": address }))
                .await
                .map(drop)
        })
    }

    fn send<'a>(&'a self, sid: [u8; 16], packet: &'a [u8]) -> P2pFuture<'a, ()> {
        Box::pin(async move {
            let peer_id = self
                .bindings
                .borrow()
                .get(&sid)
                .map(|binding| binding.peer_id.clone())
                .ok_or_else(|| "p2p session has no authenticated peer binding".to_string())?;
            self.ensure_started()?;
            let args = json!({
                "peer": peer_id,
                "topic": session_topic(&sid),
                "payload": host::payload(packet),
            });
            host::invoke("p2p_node_send", args).await.map(drop)
        })
    }

    fn subscribe<'a>(&'a self, sid: [u8; 16]) -> P2pFuture<'a, Self::Subscription> {
        Box::pin(async move {
            self.ensure_started()?;
            let inner = host::subscribe(&session_topic(&sid)).await?;
            Ok(P2pNetSubscription {
                inner,
                bindings: self.bindings.clone(),
                sid,
            })
        })
    }

    fn shutdown<'a>(&'a mut self) -> P2pFuture<'a, ()> {
        Box::pin(async move {
            *self.bindings.borrow_mut() = SessionPeerBindings::default();
            if !self.started.replace(false) {
                return Ok(());
            }
            host::invoke("p2p_node_shutdown", json!({})).await.map(drop)
        })
    }
}
