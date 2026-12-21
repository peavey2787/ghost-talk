//! Sending content-free wakes. No message data ever leaves this host.

use crate::config::WakeTarget;

/// What a target receives: a constant marker, never message content.
pub const UNIFIED_PUSH_BODY: &str = "ghost-talk:wake";

pub fn request(client: &reqwest::Client, target: &WakeTarget) -> reqwest::RequestBuilder {
    match target {
        WakeTarget::UnifiedPush { endpoint } => client
            .post(endpoint)
            .header("TTL", "86400")
            .header("Urgency", "high")
            .body(UNIFIED_PUSH_BODY),
        WakeTarget::ApnsRelay { relay, wake_token } => client
            .post(relay)
            .json(&serde_json::json!({ "wakeToken": wake_token })),
    }
}

/// Wakes every target; returns the failures as readable lines.
pub async fn wake_all(client: &reqwest::Client, targets: &[WakeTarget]) -> Vec<String> {
    let mut failures = Vec::new();
    for target in targets {
        if let Err(error) = send(client, target).await {
            failures.push(error);
        }
    }
    failures
}

async fn send(client: &reqwest::Client, target: &WakeTarget) -> Result<(), String> {
    let response = request(client, target)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    response
        .error_for_status()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
