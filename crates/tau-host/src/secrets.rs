//! OS Keychain secret storage abstraction (`D-027`).
//!
//! Stores provider API tokens and RomM credentials in the platform's secure credential vault
//! rather than SQLite or `localStorage`.

use std::{collections::BTreeMap, fmt, sync::Mutex};

const DEFAULT_SERVICE: &str = "com.alfatreze.tau-omega";

#[derive(Debug)]
pub struct SecretError(String);

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SecretError {}

pub trait SecretStore: Send + Sync {
    fn has_secret(&self, account: &str) -> Result<bool, SecretError>;
    fn set_secret(&self, account: &str, secret: &str) -> Result<(), SecretError>;
    fn get_secret(&self, account: &str) -> Result<Option<String>, SecretError>;
    fn delete_secret(&self, account: &str) -> Result<(), SecretError>;
}

/// Platform-native OS Keychain / Credential Manager store.
#[derive(Debug, Clone)]
pub struct OsKeychainStore {
    service: String,
}

impl Default for OsKeychainStore {
    fn default() -> Self {
        Self::new(DEFAULT_SERVICE)
    }
}

impl OsKeychainStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry, SecretError> {
        if account.trim().is_empty() {
            return Err(SecretError("secret account name cannot be empty".into()));
        }
        keyring::Entry::new(&self.service, account).map_err(|e| SecretError(e.to_string()))
    }
}

impl SecretStore for OsKeychainStore {
    fn has_secret(&self, account: &str) -> Result<bool, SecretError> {
        Ok(self.get_secret(account)?.is_some())
    }

    fn set_secret(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        self.entry(account)?
            .set_password(secret)
            .map_err(|e| SecretError(e.to_string()))
    }

    fn get_secret(&self, account: &str) -> Result<Option<String>, SecretError> {
        match self.entry(account)?.get_password() {
            Ok(pw) => Ok(Some(pw)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretError(e.to_string())),
        }
    }

    fn delete_secret(&self, account: &str) -> Result<(), SecretError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretError(e.to_string())),
        }
    }
}

/// In-memory secret store for tests and isolated environments.
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    entries: Mutex<BTreeMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn has_secret(&self, account: &str) -> Result<bool, SecretError> {
        let map = self
            .entries
            .lock()
            .map_err(|_| SecretError("secret store lock poisoned".into()))?;
        Ok(map.contains_key(account))
    }

    fn set_secret(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        if account.trim().is_empty() {
            return Err(SecretError("secret account name cannot be empty".into()));
        }
        let mut map = self
            .entries
            .lock()
            .map_err(|_| SecretError("secret store lock poisoned".into()))?;
        map.insert(account.to_string(), secret.to_string());
        Ok(())
    }

    fn get_secret(&self, account: &str) -> Result<Option<String>, SecretError> {
        let map = self
            .entries
            .lock()
            .map_err(|_| SecretError("secret store lock poisoned".into()))?;
        Ok(map.get(account).cloned())
    }

    fn delete_secret(&self, account: &str) -> Result<(), SecretError> {
        let mut map = self
            .entries
            .lock()
            .map_err(|_| SecretError("secret store lock poisoned".into()))?;
        map.remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_secret_store_crud_works_without_exposing_missing_entries() {
        let store = MemorySecretStore::default();
        assert!(!store.has_secret("romm.default").unwrap());
        store.set_secret("romm.default", "tok-secret").unwrap();
        assert!(store.has_secret("romm.default").unwrap());
        assert_eq!(
            store.get_secret("romm.default").unwrap().as_deref(),
            Some("tok-secret")
        );
        store.delete_secret("romm.default").unwrap();
        assert!(!store.has_secret("romm.default").unwrap());
        assert_eq!(store.get_secret("romm.default").unwrap(), None);
    }
}
