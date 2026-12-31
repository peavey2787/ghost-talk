/// How long after it was sent a call request still rings. Longer than any
/// caller waits, plus the time a push wake and opening the app take.
const RING_WINDOW_MS: u64 = 2 * 60 * 1_000;

/// Whether a call request sent at `sent_at_ms` should ring now. Mail catch-up
/// and backfill also deliver requests whose caller hung up long ago.
pub fn still_ringing(sent_at_ms: Option<u64>, now_ms: u64) -> bool {
    sent_at_ms.is_none_or(|sent| now_ms.saturating_sub(sent) <= RING_WINDOW_MS)
}

#[cfg(test)]
mod tests {
    use super::{still_ringing, RING_WINDOW_MS};

    #[test]
    fn recent_requests_ring_and_old_ones_do_not() {
        let now = 10 * RING_WINDOW_MS;
        assert!(still_ringing(Some(now), now));
        assert!(still_ringing(Some(now - RING_WINDOW_MS), now));
        assert!(!still_ringing(Some(now - RING_WINDOW_MS - 1), now));
    }

    #[test]
    fn a_sender_clock_ahead_of_ours_or_an_unknown_time_still_rings() {
        assert!(still_ringing(Some(5_000), 1_000));
        assert!(still_ringing(None, 1_000));
    }
}
