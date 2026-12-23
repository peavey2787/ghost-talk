//! The app's single p2p-net node and the tasks that forward its traffic to
//! the WebView. The WebView owns subscription ids, so a delivery can never
//! race ahead of the subscription it belongs to.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use ghost_realtime::{
    ghost_node_config, IpPolicy, LocalP2pBinding, P2pStartConfig, NATIVE_NODE_EVENT,
    NATIVE_TOPIC_MESSAGE_EVENT,
};
use p2p_net::NodeHandle;
use tauri::async_runtime::{spawn, JoinHandle};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

/// Pause before re-subscribing after the node's event stream lagged or closed.
const EVENT_RESUBSCRIBE_DELAY: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(crate) struct P2pNodeState {
    inner: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    node: Option<NodeHandle>,
    policy: IpPolicy,
    events: Option<JoinHandle<()>>,
    subscriptions: HashMap<u64, JoinHandle<()>>,
}

impl Running {
    fn node(&self) -> Result<NodeHandle, String> {
        self.node
            .clone()
            .ok_or_else(|| "p2p-net has not started".to_string())
    }

    fn drop_forwarders(&mut self) {
        for (_, task) in self.subscriptions.drain() {
            task.abort();
        }
        if let Some(task) = self.events.take() {
            task.abort();
        }
    }
}

impl P2pNodeState {
    /// Starts the node for a fresh WebView session. A node left running by an
    /// earlier session (e.g. a WebView reload) is shut down first, so every
    /// start applies the current settings and owns no stale subscriptions.
    pub(crate) async fn start(
        &self,
        app: &AppHandle,
        config: &P2pStartConfig,
        data_dir: PathBuf,
    ) -> Result<LocalP2pBinding, String> {
        let mut running = self.inner.lock().await;
        stop(&mut running).await;
        let policy = IpPolicy::new(&config.infrastructure)?;
        let node_config = ghost_node_config(&config.network_id, &config.infrastructure);
        let node = super::platform::start(node_config, data_dir).await?;
        running.events = Some(spawn(forward_events(
            app.clone(),
            node.clone(),
            policy.clone(),
        )));
        running.policy = policy;
        running.node = Some(node.clone());
        Ok(binding(&node).await)
    }

    pub(crate) async fn node(&self) -> Result<NodeHandle, String> {
        self.inner.lock().await.node()
    }

    /// Dials `address` unless the IP policy blocks it.
    pub(crate) async fn connect(&self, address: String) -> Result<(), String> {
        let (node, admitted) = {
            let running = self.inner.lock().await;
            (running.node()?, running.policy.admits_dial(&address))
        };
        if !admitted {
            return Err(format!("{address} is on the blocked IP list"));
        }
        let address = address
            .parse()
            .map_err(|_| format!("invalid p2p address: {address}"))?;
        node.connect_peer(address)
            .await
            .map_err(|error| error.to_string())
    }

    pub(crate) async fn local_binding(&self) -> Result<LocalP2pBinding, String> {
        Ok(binding(&self.node().await?).await)
    }

    pub(crate) async fn subscribe(
        &self,
        app: &AppHandle,
        id: u64,
        topic: String,
    ) -> Result<(), String> {
        let mut running = self.inner.lock().await;
        let node = running.node()?;
        let inbox = node
            .subscribe(topic)
            .await
            .map_err(|error| error.to_string())?;
        let task = spawn(super::delivery::relay(id, inbox, {
            let app = app.clone();
            move |delivery| {
                let _ = app.emit(NATIVE_TOPIC_MESSAGE_EVENT, delivery);
            }
        }));
        if let Some(previous) = running.subscriptions.insert(id, task) {
            previous.abort();
        }
        Ok(())
    }

    pub(crate) async fn unsubscribe(&self, id: u64) {
        if let Some(task) = self.inner.lock().await.subscriptions.remove(&id) {
            task.abort();
        }
    }

    pub(crate) async fn shutdown(&self) {
        stop(&mut *self.inner.lock().await).await;
    }
}

async fn stop(running: &mut Running) {
    running.drop_forwarders();
    if let Some(node) = running.node.take() {
        node.shutdown().await;
    }
}

async fn binding(node: &NodeHandle) -> LocalP2pBinding {
    let local = node.local_binding().await;
    LocalP2pBinding {
        peer_id: local.peer_id,
        dial_addresses: local.dial_addresses,
    }
    .with_peer_suffixes()
}

async fn forward_events(app: AppHandle, node: NodeHandle, policy: IpPolicy) {
    loop {
        let mut events = node.subscribe_events();
        while let Ok(event) = events.recv().await {
            super::admission::enforce(&node, &policy, &event).await;
            let _ = app.emit(NATIVE_NODE_EVENT, event);
        }
        tokio::time::sleep(EVENT_RESUBSCRIBE_DELAY).await;
    }
}
