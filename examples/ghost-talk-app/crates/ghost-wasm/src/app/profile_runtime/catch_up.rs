//! Catch-up of Kaspa mail that arrived while the app was closed, asleep or
//! offline. Public nodes prune old blocks, so missed mail comes from the
//! archival REST service. The results go through the live-event path, which
//! drops anything already received by txid.

use super::{live_profile_by_id, native, spawn_local, AppRuntime, AppState};
use crate::app::shell::persist_profiles;
use crate::app::state::handle_wallet_live_event;
use crate::model::WalletLiveEvent;
use ghost_api::MailboxEvent;
use gloo_timers::future::TimeoutFuture;

/// Re-read this far before the last sync point: block timestamps come from
/// miners' clocks and acceptance lags mining.
const MARGIN_MS: u64 = 10 * 60 * 1_000;
/// Archived mail handed over per step. Waiting mail is saved with the profile,
/// and browser storage is small, so a long absence is taken in parts.
const BATCH_EVENTS: usize = 64;
/// How often to check whether the last batch has been processed.
const BATCH_POLL_MS: u32 = 100;
/// A wallet that has never synced (new install, import, upgrade) catches up
/// on the last two days.
const FIRST_SYNC_LOOKBACK_MS: u64 = 48 * 60 * 60 * 1_000;

/// Start a catch-up for `profile_id` unless one is already running.
pub(crate) fn catch_up_mail(profile_id: String, state: AppState, live: AppRuntime) {
    if !live.catch_up_busy.borrow_mut().insert(profile_id.clone()) {
        return;
    }
    spawn_local(async move {
        run(&profile_id, &state, &live).await;
        live.catch_up_busy.borrow_mut().remove(&profile_id);
    });
}

/// Catch up the active profile whenever the app returns to the foreground:
/// mobile systems suspend a backgrounded app, and its live stream with it.
pub(crate) fn register_resume_catch_up(state: AppState, live: AppRuntime) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let watched = document.clone();
    let closure = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        if watched.hidden() {
            return;
        }
        if let Some(profile_id) = live.active_id.borrow().clone() {
            catch_up_mail(profile_id, state.clone(), live.clone());
        }
    });
    let registered = document.add_event_listener_with_callback(
        "visibilitychange",
        wasm_bindgen::JsCast::unchecked_ref(closure.as_ref()),
    );
    if registered.is_ok() {
        // Lives as long as the page.
        closure.forget();
    }
}

async fn run(profile_id: &str, state: &AppState, live: &AppRuntime) {
    let Some(profile) = live_profile_by_id(live, profile_id) else {
        return;
    };
    let Some(wallet) = profile.wallet.as_ref() else {
        return;
    };
    let started_ms = crate::unix_millis();
    let since_ms = since_ms(wallet.mailbox_synced_ms, started_ms);
    match native::mailbox_archive_since(&profile, since_ms).await {
        Ok(mut mailbox) => {
            let own_addresses = wallet.public.all_addresses().cloned().collect::<Vec<_>>();
            ghost_kaspa::drop_answered_requests(&mut mailbox, &own_addresses);
            if deliver(profile_id, mailbox, state, live).await {
                record_synced(profile_id, started_ms, state, live);
            }
        }
        Err(error) => {
            let _ = native::record_debug("kaspa", "mail-catch-up-failed", &error).await;
        }
    }
}

fn since_ms(synced_ms: u64, now_ms: u64) -> u64 {
    if synced_ms == 0 {
        return now_ms.saturating_sub(FIRST_SYNC_LOOKBACK_MS);
    }
    synced_ms.saturating_sub(MARGIN_MS)
}

/// Hand over `mailbox` oldest first, waiting until each batch is processed.
/// False when the profile was locked or left before all of it was.
async fn deliver(
    profile_id: &str,
    mut mailbox: Vec<MailboxEvent>,
    state: &AppState,
    live: &AppRuntime,
) -> bool {
    mailbox.sort_by_key(|event| event.block_time);
    for batch in mailbox.chunks(BATCH_EVENTS) {
        let Some(event) = batch_event(profile_id, batch, live) else {
            return false;
        };
        handle_wallet_live_event(event, state.clone(), live.clone());
        while live.mailbox_busy.borrow().contains(profile_id) {
            TimeoutFuture::new(BATCH_POLL_MS).await;
        }
    }
    true
}

/// `batch` as a live event of the still-active profile. Reads the checkpoint
/// now: live blocks may have advanced it since the archive was asked.
fn batch_event(
    profile_id: &str,
    batch: &[MailboxEvent],
    live: &AppRuntime,
) -> Option<WalletLiveEvent> {
    if live.active_id.borrow().as_deref() != Some(profile_id) {
        return None;
    }
    let wallet = live_profile_by_id(live, profile_id)?.wallet?;
    Some(WalletLiveEvent {
        profile_id: profile_id.to_owned(),
        snapshot: None,
        checkpoint: wallet.mailbox_checkpoint,
        mailbox: batch.to_vec(),
    })
}

fn record_synced(profile_id: &str, synced_ms: u64, state: &AppState, live: &AppRuntime) {
    let mut profiles = live.profiles.borrow().clone();
    let Some(profile) = profiles.iter_mut().find(|profile| profile.id == profile_id) else {
        return;
    };
    crate::model::WalletStateService::set_mailbox_synced(&mut profile.wallet, synced_ms);
    persist_profiles(state, live, profiles);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn never_synced_wallets_look_back_two_days() {
        let now = 10 * FIRST_SYNC_LOOKBACK_MS;
        assert_eq!(since_ms(0, now), now - FIRST_SYNC_LOOKBACK_MS);
        assert_eq!(since_ms(0, 5), 0);
    }

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn synced_wallets_reread_a_margin_before_the_sync_point() {
        assert_eq!(since_ms(MARGIN_MS + 7, 99), 7);
        assert_eq!(since_ms(1, 99), 0);
    }
}
