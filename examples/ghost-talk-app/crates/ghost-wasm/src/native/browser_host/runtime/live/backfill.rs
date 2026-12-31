//! Replays the blocks a dropped or replaced live stream missed.

use super::{deliver, StreamTarget};
use crate::native::browser_host::support::debug;

/// Deliver blocks mined after the last delivered one. Duplicates of blocks
/// the new subscription also reports are harmless: carriers are idempotent
/// by txid and realtime bodies are replay-guarded.
pub(super) async fn backfill(target: &StreamTarget, blocks: &mut u64) {
    let Some(anchor) = target.last_block.borrow().clone() else {
        return;
    };
    let portal = target.portal.borrow().clone();
    match portal.blocks_since(&anchor).await {
        Ok(missed) => {
            let count = missed.len();
            let tip = portal.current_virtual_daa_score().await.unwrap_or_default();
            let now = crate::unix_millis();
            for block in missed
                .into_iter()
                .filter(|block| block.block_hash != anchor)
            {
                if !target.alive.get() {
                    return;
                }
                let mined_at_ms = ghost_kaspa::mined_at_ms(block.daa_score, tip, now);
                deliver(target, block, mined_at_ms, blocks);
            }
            debug::record(
                "info",
                "kaspa",
                "live-stream-backfilled",
                format!("blocks={count}"),
            );
        }
        Err(error) => debug::record("warn", "kaspa", "live-stream-backfill-failed", error),
    }
}
