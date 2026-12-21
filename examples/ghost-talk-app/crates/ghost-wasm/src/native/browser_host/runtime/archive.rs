//! The archival Kaspa REST service (api.kaspa.org by default): wallet history,
//! backup restore, and catch-up of mail that arrived while the app was closed.
//! Public nodes prune old blocks, so only the archive reaches that far back.

use ghost_api::MailboxEvent;
use ghost_kaspa::wallet::WalletPublic;
use serde_json::Value;
use std::collections::HashSet;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::Response;

const MAX_PAGES: usize = 64;

/// One archived transaction, as the REST service reports it.
pub(super) struct RawTransaction {
    pub(super) transaction_id: String,
    pub(super) blue_score: Option<u64>,
    pub(super) block_time: Option<u64>,
    pub(super) payload: Vec<u8>,
}

/// The configured REST base, or the network's public archive.
pub(super) fn rest_base<'a>(network: &str, rest_override: Option<&'a str>) -> &'a str {
    rest_override
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| ghost_core::kaspa_rest_base(network))
}

/// Ghost carriers at any wallet address since `since_ms`. Any address
/// failing fails the whole catch-up, so the caller keeps its sync point and
/// retries instead of skipping mail.
pub(in crate::native::browser_host) async fn mail_since(
    public: &WalletPublic,
    rest_override: Option<&str>,
    since_ms: u64,
) -> Result<Vec<MailboxEvent>, String> {
    let base = rest_base(&public.network, rest_override);
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    for address in public.all_addresses() {
        for raw in address_transactions(base, address, Some(since_ms)).await? {
            if raw.block_time.is_some_and(|time| time < since_ms)
                || !seen.insert(raw.transaction_id.clone())
            {
                continue;
            }
            events.extend(ghost_kaspa::archive_mailbox_event(
                raw.transaction_id,
                raw.blue_score,
                raw.block_time,
                &raw.payload,
            ));
        }
    }
    Ok(events)
}

/// Pages newest-first; with `stop_before_ms`, stops after the first page that
/// reaches back past that time.
pub(super) async fn address_transactions(
    base: &str,
    address: &str,
    stop_before_ms: Option<u64>,
) -> Result<Vec<RawTransaction>, String> {
    let mut before = None::<u64>;
    let mut out = Vec::new();
    for _ in 0..MAX_PAGES {
        let (entries, next) = fetch_page(base, address, before).await?;
        if entries.is_empty() {
            break;
        }
        let page = entries.iter().filter_map(parse).collect::<Vec<_>>();
        let reached_stop = stop_before_ms.is_some_and(|stop| {
            page.iter()
                .any(|raw| raw.block_time.is_some_and(|time| time < stop))
        });
        out.extend(page);
        let Some(next_before) = next.filter(|_| !reached_stop) else {
            break;
        };
        if before == Some(next_before) {
            return Err("history pagination cursor did not advance".into());
        }
        before = Some(next_before);
    }
    Ok(out)
}

async fn fetch_page(
    base: &str,
    address: &str,
    before: Option<u64>,
) -> Result<(Vec<Value>, Option<u64>), String> {
    let response = fetch(&history_url(base, address, before)).await?;
    if !response.ok() {
        return Err(format!(
            "history endpoint returned HTTP {}",
            response.status()
        ));
    }
    let next = response
        .headers()
        .get("x-next-page-before")
        .map_err(crate::native::invoke::js_error)?
        .and_then(|value| value.parse::<u64>().ok());
    let text = JsFuture::from(response.text().map_err(crate::native::invoke::js_error)?)
        .await
        .map_err(crate::native::invoke::js_error)?
        .as_string()
        .ok_or("history response was not text")?;
    let entries: Vec<Value> = serde_json::from_str(&text)
        .map_err(|error| format!("invalid history response: {error}"))?;
    Ok((entries, next))
}

async fn fetch(url: &str) -> Result<Response, String> {
    let window = web_sys::window().ok_or("Browser window unavailable")?;
    JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(crate::native::invoke::js_error)?
        .dyn_into::<Response>()
        .map_err(|_| "history endpoint returned a non-HTTP response".to_string())
}

fn history_url(base: &str, address: &str, before: Option<u64>) -> String {
    let base = base.trim_end_matches('/');
    let mut url =
        format!("{base}/addresses/{address}/full-transactions-page?limit=100&acceptance=accepted");
    if let Some(before) = before {
        url.push_str("&before=");
        url.push_str(&before.to_string());
    }
    url
}

fn parse(value: &Value) -> Option<RawTransaction> {
    let field = |snake: &str, camel: &str| value.get(snake).or_else(|| value.get(camel));
    Some(RawTransaction {
        transaction_id: field("transaction_id", "transactionId")?
            .as_str()?
            .to_owned(),
        blue_score: field("accepting_block_blue_score", "acceptingBlockBlueScore")
            .and_then(json_u64),
        block_time: field("block_time", "blockTime").and_then(json_u64),
        payload: value
            .get("payload")
            .and_then(Value::as_str)
            .and_then(|payload| hex::decode(payload).ok())
            .unwrap_or_default(),
    })
}

fn json_u64(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}
