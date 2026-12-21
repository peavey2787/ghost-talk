//! The remembered-unlock device key: 32 random bytes that encrypt the
//! automatic-login credential. It lives in the OS keystore (Windows
//! Credential Manager, macOS Keychain, Linux Secret Service) so copying the
//! app's data folder never yields both the credential and its key.

use rand::{rngs::OsRng, RngCore};

/// Existing key, or `None` when this OS user never stored one.
pub(super) fn load() -> Result<Option<[u8; 32]>, String> {
    keystore::get()
}

pub(super) fn load_or_create() -> Result<[u8; 32], String> {
    if let Some(key) = load()? {
        return Ok(key);
    }
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    keystore::set(&key)?;
    Ok(key)
}

fn to_key(bytes: &[u8]) -> Result<[u8; 32], String> {
    bytes
        .try_into()
        .map_err(|_| "remembered-unlock device key has invalid length".to_string())
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod keystore {
    use std::sync::Once;

    use keyring_core::{Entry, Error};

    const SERVICE: &str = "org.ghosttalk.app";
    const USER: &str = "remembered-unlock-device-key";

    fn entry() -> Result<Entry, String> {
        static STORE: Once = Once::new();
        STORE.call_once(install_store);
        Entry::new(SERVICE, USER).map_err(|error| format!("system keystore unavailable: {error}"))
    }

    #[cfg(windows)]
    fn install_store() {
        if let Ok(store) = windows_native_keyring_store::Store::new() {
            keyring_core::set_default_store(store);
        }
    }

    #[cfg(target_os = "macos")]
    fn install_store() {
        if let Ok(store) = apple_native_keyring_store::keychain::Store::new() {
            keyring_core::set_default_store(store);
        }
    }

    #[cfg(target_os = "linux")]
    fn install_store() {
        if let Ok(store) = zbus_secret_service_keyring_store::Store::new() {
            keyring_core::set_default_store(store);
        }
    }

    pub(super) fn get() -> Result<Option<[u8; 32]>, String> {
        match entry()?.get_secret() {
            Ok(secret) => super::to_key(&secret).map(Some),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(format!("read system keystore: {error}")),
        }
    }

    pub(super) fn set(key: &[u8; 32]) -> Result<(), String> {
        entry()?
            .set_secret(key)
            .map_err(|error| format!("write system keystore: {error}"))
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod keystore {
    const UNSUPPORTED: &str =
        "Automatic login needs the system keystore, which this build does not support yet.";

    pub(super) fn get() -> Result<Option<[u8; 32]>, String> {
        Err(UNSUPPORTED.into())
    }

    pub(super) fn set(_key: &[u8; 32]) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn device_keys_must_be_exactly_32_bytes() {
        assert!(super::to_key(&[7; 32]).is_ok());
        assert!(super::to_key(&[7; 31]).is_err());
    }
}
