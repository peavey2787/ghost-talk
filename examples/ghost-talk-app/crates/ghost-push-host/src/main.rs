//! `ghost-push-host <config.json>` — see the crate README.

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: ghost-push-host <config.json>")?;
    let json = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    let config = ghost_push_host::config::HostConfig::parse(&json)?;
    ghost_push_host::run(config).await;
    Ok(())
}
