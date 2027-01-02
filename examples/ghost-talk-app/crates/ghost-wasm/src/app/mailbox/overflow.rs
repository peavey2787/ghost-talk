use crate::model::{ProfilePatch, WalletRecord, WalletStateService};

/// Forget the oldest mail that processing could not open, past the limit of
/// what a wallet keeps waiting. Runs after processing, so mail is never
/// dropped unread.
pub(super) fn drop_excess_mail(
    profile_id: &str,
    wallet: &mut Option<WalletRecord>,
) -> Option<ProfilePatch> {
    let before = wallet.clone();
    WalletStateService::trim_mailbox(wallet).then(|| {
        let mut patch = ProfilePatch::new(profile_id.to_owned());
        patch.wallet(before, wallet.clone());
        patch
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Profile;
    use ghost_runtime::PendingFrameBucket;

    /// A wallet with `packets` waiting, the lowest packet id sent last.
    fn waiting(packets: u64) -> Option<WalletRecord> {
        let mut wallet = WalletRecord::default();
        for index in 0..packets {
            let bucket = PendingFrameBucket {
                block_time: Some(packets - index),
                ..Default::default()
            };
            wallet.mailbox_pending.insert(format!("{index:04}"), bucket);
        }
        Some(wallet)
    }

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn excess_mail_is_dropped_through_a_wallet_patch() {
        let mut live = Profile::new("p".into(), "Local".into());
        WalletStateService::install(&mut live.wallet, waiting(200).unwrap());
        let mut trimmed = live.wallet.clone();
        let patch = drop_excess_mail(&live.id, &mut trimmed).expect("over the limit");
        let patched = crate::app::apply_profile_patch(&live, patch).unwrap();
        let kept = patched.wallet.unwrap().mailbox_pending;
        assert_eq!(kept, trimmed.unwrap().mailbox_pending);
        assert!(kept.contains_key("0000") && !kept.contains_key("0199"));
    }

    #[wasm_bindgen_test::wasm_bindgen_test]
    fn mail_within_the_limit_is_left_alone() {
        assert!(drop_excess_mail("p", &mut waiting(3)).is_none());
    }
}
