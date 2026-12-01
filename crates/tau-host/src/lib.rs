//! Host runtime persistence (`SQLite`) and credential management (`OS Keychain`) for Tau Omega (`D-027`).

pub mod secrets;
pub mod store;

pub use secrets::{MemorySecretStore, OsKeychainStore, SecretStore};
pub use store::{HostError, HostStore, StoredMetadataLock, StoredPolicyOverride};
