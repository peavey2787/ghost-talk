//! Two natively run Ghost Talk nodes deliver to each other directly, with no
//! relay: the app shells' configuration needs none on a reachable network.

#![cfg(all(feature = "p2p-net", not(target_arch = "wasm32")))]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ghost_realtime::{ghost_node_config, P2pInfrastructure};
use p2p_net::{
    start_node_with_platform, DesktopPlatformRuntime, Multiaddr, NodeConfig, NodeHandle,
    PublicBootstrapConfig,
};

const WAIT: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_millis(250);
const TOPIC: &str = "ghost-talk/native-delivery-test";

/// The app's node configuration, kept off public infrastructure so the test
/// runs offline and deterministically.
fn app_config() -> NodeConfig {
    let infrastructure = P2pInfrastructure {
        lan_discovery: false,
        ..P2pInfrastructure::default()
    };
    let mut config = ghost_node_config("testnet-10", &infrastructure);
    config.listen_addresses = vec!["/ip4/127.0.0.1/tcp/0".into()];
    config.discovery.public_bootstrap = PublicBootstrapConfig::private_infrastructure_only();
    config.discovery.dht.enabled = false;
    config.discovery.rendezvous.client_enabled = false;
    config.public_ip_probe.enabled = false;
    config
}

fn data_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ghost-realtime-native-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("node data folder");
    dir
}

async fn start(dir: &Path) -> NodeHandle {
    let platform = Arc::new(DesktopPlatformRuntime::with_data_dir(dir));
    start_node_with_platform(app_config(), platform.clone(), platform)
        .await
        .expect("start node")
}

async fn dial_addr(node: &NodeHandle) -> Multiaddr {
    let listen = tokio::time::timeout(WAIT, async {
        loop {
            let first = node
                .snapshot
                .lock()
                .await
                .local_listen_addresses
                .first()
                .cloned();
            if let Some(addr) = first {
                return addr;
            }
            tokio::time::sleep(RETRY).await;
        }
    })
    .await
    .expect("listen address");
    format!("{listen}/p2p/{}", node.peer_id)
        .parse()
        .expect("dial address")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_nodes_deliver_directly_without_a_relay() {
    let (alice_dir, bob_dir) = (data_dir("alice"), data_dir("bob"));
    let alice = start(&alice_dir).await;
    let bob = start(&bob_dir).await;
    let mut inbox = bob.subscribe(TOPIC).await.expect("bob subscribes");
    alice.subscribe(TOPIC).await.expect("alice subscribes");
    alice
        .connect_peer(dial_addr(&bob).await)
        .await
        .expect("direct dial");

    let delivered = tokio::time::timeout(WAIT, async {
        loop {
            let _ = alice
                .send_message(bob.peer_id, TOPIC, b"hello".to_vec())
                .await;
            if let Ok(Ok(message)) = tokio::time::timeout(RETRY, inbox.recv()).await {
                return message;
            }
        }
    })
    .await
    .expect("delivery without a relay");
    assert_eq!(delivered.payload, b"hello");
    assert_eq!(delivered.source_peer_id, alice.peer_id.to_string());

    alice.shutdown().await;
    bob.shutdown().await;
    let _ = std::fs::remove_dir_all(alice_dir);
    let _ = std::fs::remove_dir_all(bob_dir);
}
