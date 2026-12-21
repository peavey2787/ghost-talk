//! Browser mailbox commands: contact requests, KKTP mailbox send/receive,
//! control carriers, and realtime carriers over Kaspa — or, for a no-spend
//! profile, handed back as frames for the swarm mailbox.

mod common;
mod control;
mod receive;
mod request;
mod send;

use serde_json::Value;

use crate::model::WalletProjection;
use crate::native::browser_host::support::util::{option_endpoint, required, to_value};

pub(in crate::native::browser_host) use common::{discard, frame};
pub(in crate::native::browser_host) use receive::open_first;
use request::send_contact_request;
pub(in crate::native::browser_host) use send::first_message;

pub(in crate::native::browser_host) async fn invoke(
    command: &str,
    args: &Value,
) -> Result<Value, String> {
    match command {
        "mailbox_set_spend_mode" => common::set_spend_mode(args),
        "mailbox_send_contact_request" => to_value(send_contact_request(args).await?),
        "hydra_receive_mailbox" => receive::receive(args),
        "mailbox_archive_since" => to_value(archive_since(args).await?),
        _ => to_value(send::invoke(command, args).await?),
    }
}

/// Ghost mail at any wallet address since `sinceMs`, from the REST archive.
async fn archive_since(args: &Value) -> Result<Vec<ghost_api::MailboxEvent>, String> {
    let projection: WalletProjection = required(args, "public")?;
    let public = ghost_kaspa::wallet::WalletPublic::from_projection(&projection);
    let since_ms: u64 = required(args, "sinceMs")?;
    super::archive::mail_since(&public, option_endpoint(args, "restEndpoint"), since_ms).await
}
