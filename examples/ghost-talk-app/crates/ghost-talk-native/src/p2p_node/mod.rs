//! Native p2p-net node for the app shells. The WebView drives it through
//! these commands and receives deliveries and node events as Tauri events, so
//! the app runs a full native node (direct listeners, LAN discovery, optional
//! relay service, IP policy) instead of a browser-restricted one.

mod delivery;
mod platform;
mod service;

use ghost_realtime::{LocalP2pBinding, NodePayload, P2pStartConfig};
use tauri::{AppHandle, State};

pub(crate) use service::P2pNodeState;

fn node_data_dir(app: &AppHandle, profile_id: &str) -> Result<std::path::PathBuf, String> {
    if !is_folder_safe(profile_id) {
        return Err("p2p-net profile id is invalid".into());
    }
    Ok(crate::storage_root::data_root(app)?
        .join("p2p")
        .join(profile_id))
}

/// Profile ids name the node's data folder, so they must not escape it.
fn is_folder_safe(profile_id: &str) -> bool {
    !profile_id.is_empty()
        && profile_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn peer_id(text: &str) -> Result<p2p_net::PeerId, String> {
    text.parse()
        .map_err(|_| format!("invalid p2p peer id: {text}"))
}

#[tauri::command]
pub(crate) async fn p2p_node_start(
    app: AppHandle,
    state: State<'_, P2pNodeState>,
    config: P2pStartConfig,
) -> Result<LocalP2pBinding, String> {
    let data_dir = node_data_dir(&app, &config.profile_id)?;
    state.start(&app, &config, data_dir).await
}

#[tauri::command]
pub(crate) async fn p2p_node_local_binding(
    state: State<'_, P2pNodeState>,
) -> Result<LocalP2pBinding, String> {
    state.local_binding().await
}

#[tauri::command]
pub(crate) async fn p2p_node_connect(
    state: State<'_, P2pNodeState>,
    address: String,
) -> Result<(), String> {
    let address = address
        .parse()
        .map_err(|_| format!("invalid p2p address: {address}"))?;
    let node = state.node().await?;
    node.connect_peer(address)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn p2p_node_send(
    state: State<'_, P2pNodeState>,
    peer: String,
    topic: String,
    payload: NodePayload,
) -> Result<(), String> {
    let node = state.node().await?;
    node.send_message(peer_id(&peer)?, topic, payload.0)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn p2p_node_broadcast(
    state: State<'_, P2pNodeState>,
    topic: String,
    payload: NodePayload,
) -> Result<(), String> {
    let node = state.node().await?;
    node.broadcast(topic, payload.0)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn p2p_node_subscribe(
    app: AppHandle,
    state: State<'_, P2pNodeState>,
    subscription: u64,
    topic: String,
) -> Result<(), String> {
    state.subscribe(&app, subscription, topic).await
}

#[tauri::command]
pub(crate) async fn p2p_node_unsubscribe(
    state: State<'_, P2pNodeState>,
    subscription: u64,
) -> Result<(), String> {
    state.unsubscribe(subscription).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn p2p_node_dial_error(
    state: State<'_, P2pNodeState>,
) -> Result<Option<String>, String> {
    let node = state.node().await?;
    let snapshot = node.snapshot.lock().await;
    Ok(snapshot.last_application_dial_error.clone())
}

#[tauri::command]
pub(crate) async fn p2p_node_shutdown(state: State<'_, P2pNodeState>) -> Result<(), String> {
    state.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_folder_safe, peer_id};

    #[test]
    fn profile_ids_cannot_escape_the_node_folder() {
        assert!(is_folder_safe("profile-1_a"));
        assert!(!is_folder_safe(""));
        assert!(!is_folder_safe("../other"));
        assert!(!is_folder_safe("a/b"));
    }

    #[test]
    fn peer_ids_are_validated() {
        assert!(peer_id("not-a-peer").is_err());
        assert!(peer_id("12D3KooWHHzSeKaY8xuZVzkLbKFfvNgPPeKhFBGrMbNzbm5akpqu").is_ok());
    }
}
