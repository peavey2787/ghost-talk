//! The p2p-net platform adapter for this build target. Each adapter keeps the
//! node's identity, peer cache and certificates under `data_dir`.

use std::path::PathBuf;
use std::sync::Arc;

use p2p_net::{NodeConfig, NodeHandle, NodeStorage, PlatformRuntime};

pub(super) async fn start(config: NodeConfig, data_dir: PathBuf) -> Result<NodeHandle, String> {
    std::fs::create_dir_all(&data_dir)
        .map_err(|error| format!("p2p-net data folder {}: {error}", data_dir.display()))?;
    let (runtime, storage) = adapter(data_dir);
    p2p_net::start_node_with_platform(config, runtime, storage)
        .await
        .map_err(|error| error.to_string())
}

type Adapter = (Arc<dyn PlatformRuntime>, Arc<dyn NodeStorage>);

#[cfg(target_os = "android")]
fn adapter(data_dir: PathBuf) -> Adapter {
    let platform = Arc::new(p2p_net::AndroidPlatformRuntime::foreground_service(
        data_dir,
    ));
    (platform.clone(), platform)
}

#[cfg(target_os = "ios")]
fn adapter(data_dir: PathBuf) -> Adapter {
    let platform = Arc::new(p2p_net::IosPlatformRuntime::new(Some(data_dir)));
    (platform.clone(), platform)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn adapter(data_dir: PathBuf) -> Adapter {
    let platform = Arc::new(p2p_net::DesktopPlatformRuntime::with_data_dir(data_dir));
    (platform.clone(), platform)
}
