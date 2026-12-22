//! The host's JSON configuration: which addresses to watch and whom to wake.

use serde::Deserialize;

const MIN_INTERVAL_SECS: u64 = 10;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WakeTarget {
    /// An Android UnifiedPush endpoint (from the user's distributor app).
    UnifiedPush { endpoint: String },
    /// An iPhone behind the Ghost Talk push relay (`external-website/`).
    ApnsRelay { relay: String, wake_token: String },
}

#[derive(Clone, Debug, Deserialize)]
pub struct HostConfig {
    #[serde(default = "default_rest")]
    pub rest: String,
    #[serde(default = "default_interval")]
    pub interval_secs: u64,
    pub addresses: Vec<String>,
    pub targets: Vec<WakeTarget>,
}

fn default_rest() -> String {
    "https://api.kaspa.org".into()
}

fn default_interval() -> u64 {
    30
}

impl HostConfig {
    pub fn parse(json: &str) -> Result<Self, String> {
        let config: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.addresses.is_empty() || self.targets.is_empty() {
            return Err("config needs at least one address and one target".into());
        }
        if self.interval_secs < MIN_INTERVAL_SECS {
            return Err(format!(
                "interval_secs must be at least {MIN_INTERVAL_SECS}"
            ));
        }
        self.targets.iter().try_for_each(WakeTarget::validate)
    }
}

impl WakeTarget {
    fn validate(&self) -> Result<(), String> {
        let url = match self {
            Self::UnifiedPush { endpoint } => endpoint,
            Self::ApnsRelay { relay, .. } => relay,
        };
        if url.starts_with("https://") {
            Ok(())
        } else {
            Err(format!("wake targets must use https: {url}"))
        }
    }
}
