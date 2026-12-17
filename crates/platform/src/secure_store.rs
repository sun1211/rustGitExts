//! `SecureStore` (ARCHITECTURE 7.4): remembers an askpass answer the user chose to keep, in the OS credential store
//! (macOS Keychain, Windows Credential Manager, the Linux kernel keyring), keyed by the prompt text.
//!
//! Ported: `$SRC` `apps/desktop/src/main/electron-secure-store.ts` (Electron `safeStorage` blobs in a JSON file).
//! Approved difference (ARCHITECTURE section 13): v1.2 `credentials.json` is not readable here; the user is asked once more
//! and the answer then goes to the OS credential store. Values never reach a log or a file of ours.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Why a secure-store call failed (the message never contains the key or the value).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("secure store unavailable: {0}")]
pub struct SecureStoreError(pub String);

/// Keeps small secrets by key.
pub trait SecureStore: Send + Sync {
    /// The saved value, or `None` when nothing is saved (or it cannot be read: "nothing saved" is the safe answer).
    fn get(&self, key: &str) -> Option<String>;
    /// Saves (replaces) a value.
    fn set(&self, key: &str, value: &str) -> Result<(), SecureStoreError>;
    /// Forgets a value; forgetting an absent key is not an error.
    fn delete(&self, key: &str) -> Result<(), SecureStoreError>;
}

/// An in-memory store for tests and for platforms without a credential store.
#[derive(Debug, Default)]
pub struct MemorySecureStore {
    entries: Mutex<HashMap<String, String>>,
}

impl SecureStore for MemorySecureStore {
    fn get(&self, key: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecureStoreError> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), SecureStoreError> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
        Ok(())
    }
}

/// The OS credential store, under a service name (tests use their own so they never touch real entries).
#[derive(Debug, Clone)]
pub struct KeyringSecureStore {
    service: String,
}

impl KeyringSecureStore {
    /// The service name the app uses (the app id, so entries are recognisable in Keychain Access).
    pub const APP_SERVICE: &'static str = "dev.gitext.desktop";

    /// A store under `service`.
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &str) -> Result<keyring::Entry, SecureStoreError> {
        keyring::Entry::new(&self.service, key).map_err(|e| SecureStoreError(e.to_string()))
    }
}

impl SecureStore for KeyringSecureStore {
    fn get(&self, key: &str) -> Option<String> {
        // Any failure (no entry, locked keychain, no backend) reads as "nothing saved"; the user is simply asked again.
        self.entry(key).ok()?.get_password().ok()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecureStoreError> {
        self.entry(key)?
            .set_password(value)
            .map_err(|e| SecureStoreError(e.to_string()))
    }

    fn delete(&self, key: &str) -> Result<(), SecureStoreError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecureStoreError(e.to_string())),
        }
    }
}
