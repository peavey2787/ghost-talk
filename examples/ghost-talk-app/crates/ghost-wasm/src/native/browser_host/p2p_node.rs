//! Standalone web parity for the native `p2p_node_*` commands: the same
//! contract served by p2p-net's in-page browser node.

use std::cell::RefCell;

use ghost_p2p::{BrowserNode, P2pStartConfig};
use ghost_realtime::NodePayload;
use serde_json::Value;

use super::support::util::{required, required_str, to_value};

thread_local! {
    static NODE: RefCell<Option<BrowserNode>> = const { RefCell::new(None) };
}

fn node() -> Result<BrowserNode, String> {
    NODE.with(|slot| slot.borrow().clone())
        .ok_or_else(|| "p2p-net has not started".to_string())
}

pub(super) async fn invoke(command: &str, args: &Value) -> Result<Value, String> {
    match command {
        "p2p_node_start" => start(required(args, "config")?).await,
        "p2p_node_shutdown" => shutdown().await.map(|()| Value::Null),
        "p2p_node_local_binding" => to_value(node()?.local_binding().await?),
        "p2p_node_dial_error" => to_value(node()?.last_dial_error().await),
        _ => invoke_traffic(command, args).await.map(|()| Value::Null),
    }
}

async fn invoke_traffic(command: &str, args: &Value) -> Result<(), String> {
    match command {
        "p2p_node_connect" => node()?.connect(required_str(args, "address")?.into()).await,
        "p2p_node_send" => send(args).await,
        "p2p_node_broadcast" => {
            let NodePayload(payload) = required(args, "payload")?;
            node()?
                .broadcast(required_str(args, "topic")?.into(), &payload)
                .await
        }
        _ => invoke_subscription(command, args).await,
    }
}

async fn send(args: &Value) -> Result<(), String> {
    let NodePayload(payload) = required(args, "payload")?;
    let (peer, topic) = (required_str(args, "peer")?, required_str(args, "topic")?);
    node()?.send(peer.into(), topic.into(), &payload).await
}

async fn invoke_subscription(command: &str, args: &Value) -> Result<(), String> {
    let subscription = required(args, "subscription")?;
    match command {
        "p2p_node_subscribe" => {
            let topic = required_str(args, "topic")?.to_owned();
            node()?.subscribe(subscription, topic).await
        }
        "p2p_node_unsubscribe" => {
            node()?.unsubscribe(subscription);
            Ok(())
        }
        _ => Err(format!("unknown browser p2p command: {command}")),
    }
}

/// Starts a fresh node, stopping any earlier one first, as the native host does.
async fn start(config: P2pStartConfig) -> Result<Value, String> {
    shutdown().await?;
    let node = BrowserNode::start(&config).await?;
    NODE.with(|slot| *slot.borrow_mut() = Some(node.clone()));
    to_value(node.local_binding().await?)
}

async fn shutdown() -> Result<(), String> {
    match NODE.with(|slot| slot.borrow_mut().take()) {
        Some(node) => node.shutdown().await,
        None => Ok(()),
    }
}
