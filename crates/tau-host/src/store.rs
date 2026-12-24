//! Unified Host SQLite store (`D-027`, `D-030`).
//!
//! Consolidates user preferences/notes/favorites (`kv_state`), Activity durability records
//! (`activities`), 4-level policy overrides (`policy_overrides`), and hybrid local/remote
//! library sources (`library_sources`).

use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_engine::{
    card_profile::CardProfile,
    collections::{CollectionKind, LibraryCollectionRecord, SmartRule, SmartRuleMatch},
    device::DeviceKind,
    durability::{
        ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage,
    },
    file_facts::{FileFacts, MovedFile, READER},
    gamedb::Recorded,
    identity::{ContentIdentity, DatMatch, HashMethod},
    library_source::{
        LibrarySourceCapabilities, LibrarySourceConfig, LibrarySourceKind, VaultItemRecord,
    },
    mod_meta::ModMetadataRecord,
    offline_intent::{
        IntentOpKind, IntentStatus, OfflineIntentRecord, SyncPatchRecipe, SyncPatchSpec,
        SyncPatchStep,
    },
    patch::{DerivationRecipe, PatchFormat},
    policy::{FieldProvenance, PolicyEntry, PolicyScope},
    save_sync::SaveSyncBaseline,
    target_pack::{CardBindingRecord, CardLayoutMode, InstalledPackRecord, PackKind},
    trash::TrashQuarantineRecord,
    variants::{LibraryChanges, PluginConversion, PluginGame, PluginLibrary, PluginRelease},
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredMetadataLock {
    pub item_key: String,
    pub field_name: String,
    pub provider_id: String,
    pub locked: bool,
    pub value_json: String,
    pub updated_at: i64,
}

#[derive(Debug)]
pub enum HostError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    Json(serde_json::Error),
    InvalidState(String),
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostError::Io(e) => write!(f, "host I/O error: {e}"),
            HostError::Sqlite(e) => write!(f, "host database error: {e}"),
            HostError::Json(e) => write!(f, "host JSON error: {e}"),
            HostError::InvalidState(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for HostError {}

impl From<std::io::Error> for HostError {
    fn from(value: std::io::Error) -> Self {
        HostError::Io(value)
    }
}

impl From<rusqlite::Error> for HostError {
    fn from(value: rusqlite::Error) -> Self {
        HostError::Sqlite(value)
    }
}

impl From<serde_json::Error> for HostError {
    fn from(value: serde_json::Error) -> Self {
        HostError::Json(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredPolicyOverride {
    pub scope: PolicyScope,
    pub scope_id: String,
    pub field_key: String,
    pub value_json: String,
    pub locked: bool,
    pub provenance: FieldProvenance,
    pub updated_at: i64,
}

/// Thread-safe wrapper around the desktop SQLite database.
pub struct HostStore {
    conn: Mutex<Connection>,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn migrate_mod_meta_rel(
    tx: &rusqlite::Transaction<'_>,
    source_id: &str,
    old_rel: &str,
    new_rel: &str,
    now: i64,
) -> Result<(), HostError> {
    if old_rel == new_rel {
        return Ok(());
    }
    let existing: Option<String> = tx
        .query_row(
            "SELECT metadata_json FROM mod_metadata WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, old_rel],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(json) = existing {
        let mut rec: ModMetadataRecord = serde_json::from_str(&json)?;
        rec.rel_path = new_rel.to_string();
        rec.updated_at_unix = now;
        let updated_json = serde_json::to_string(&rec)?;
        tx.execute(
            "DELETE FROM mod_metadata WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, old_rel],
        )?;
        tx.execute(
            r#"
            INSERT INTO mod_metadata (source_id, rel_path, metadata_json, updated_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(source_id, rel_path) DO UPDATE SET
                metadata_json = excluded.metadata_json,
                updated_at = excluded.updated_at
            "#,
            params![source_id, new_rel, updated_json, now],
        )?;
    }
    Ok(())
}

/// A memory card, known by its volume (D-046).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardRecord {
    pub id: String,
    pub label: String,
    /// Where it was last mounted.
    pub path: String,
    /// What the user said it is for.
    pub binding: Option<CardBindingRecord>,
    pub first_seen: i64,
    pub last_seen: i64,
    pub declined_at: i64,
}

pub enum CardQuery<'a> {
    All,
    Id(&'a str),
    Path(&'a str),
}

/// A file on a card.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardFile {
    pub bytes: u64,
    /// Its date when it was read; 0 when that date does not prove anything.
    pub modified: i64,
    pub sha256: String,
    /// What Omega put there, if it did.
    pub sent_sha256: Option<String>,
    pub sent_at: Option<i64>,
}

fn save_card_file(
    conn: &Connection,
    card_id: &str,
    path: &str,
    file: &CardFile,
) -> Result<(), HostError> {
    conn.prepare_cached(
        "INSERT OR REPLACE INTO card_files
         (card_id, path, bytes, modified, sha256, sent_sha256, sent_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![
        card_id,
        path,
        i64::try_from(file.bytes).unwrap_or(i64::MAX),
        file.modified,
        file.sha256,
        file.sent_sha256,
        file.sent_at
    ])?;
    Ok(())
}

/// Everything kept about a file under its path goes to its new path.
fn carry_path(
    tx: &rusqlite::Transaction<'_>,
    source_id: &str,
    old_rel: &str,
    new_rel: &str,
    now: i64,
) -> Result<(), HostError> {
    if old_rel == new_rel {
        return Ok(());
    }
    for sql in [
        "UPDATE OR REPLACE vault_items SET rel_path = ?3, updated_at = ?4 WHERE source_id = ?1 AND rel_path = ?2",
        "UPDATE vault_items SET parent_rel_path = ?3, updated_at = ?4 WHERE source_id = ?1 AND parent_rel_path = ?2",
        "UPDATE sync_patch_recipes SET base_rel_path = ?3, updated_at = ?4 WHERE source_id = ?1 AND base_rel_path = ?2",
    ] {
        tx.execute(sql, params![source_id, old_rel, new_rel, now])?;
    }
    for table in [
        "file_system_choices",
        "database_matches",
        "kept_out",
        "file_facts",
    ] {
        tx.execute(
            &format!("UPDATE OR REPLACE {table} SET path = ?3 WHERE source_id = ?1 AND path = ?2"),
            params![source_id, old_rel, new_rel],
        )?;
    }
    migrate_mod_meta_rel(tx, source_id, old_rel, new_rel, now)
}

/// Current SQLite schema migration version in this binary.
const LATEST_SCHEMA_VERSION: i64 = 17;
/// Maximum number of pre-migration snapshots retained alongside the database.
const MAX_MIGRATION_SNAPSHOTS: usize = 5;

fn backup_pre_migration(db_path: &Path, from_version: i64) -> Result<(), HostError> {
    if !db_path.is_file() {
        return Ok(());
    }
    let parent = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = db_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("tau-omega");
    let backup_dir = parent.join("migration-backups");
    fs::create_dir_all(&backup_dir)?;

    let now = unix_now().max(0);
    let mut seq = 0u32;
    let dest = loop {
        let candidate_name = if seq == 0 {
            format!("{stem}.v{from_version:03}-{now:012}.sqlite")
        } else {
            format!("{stem}.v{from_version:03}-{now:012}-{seq}.sqlite")
        };
        let candidate = backup_dir.join(candidate_name);
        if !candidate.exists() {
            break candidate;
        }
        seq = seq.saturating_add(1);
    };

    let tmp = backup_dir.join(format!(
        ".{}.tmp",
        dest.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("snapshot.sqlite")
    ));
    fs::copy(db_path, &tmp)?;
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }

    prune_migration_snapshots(&backup_dir, stem, MAX_MIGRATION_SNAPSHOTS)?;
    Ok(())
}

fn prune_migration_snapshots(backup_dir: &Path, stem: &str, keep: usize) -> Result<(), HostError> {
    let prefix = format!("{stem}.v");
    let mut entries: Vec<(std::time::SystemTime, String, std::path::PathBuf)> = Vec::new();
    for entry in fs::read_dir(backup_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with(&prefix) || !name.ends_with(".sqlite") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        entries.push((modified, name.to_string(), path));
    }
    if entries.len() <= keep {
        return Ok(());
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, old_path) in entries.into_iter().skip(keep) {
        let _ = fs::remove_file(old_path);
    }
    Ok(())
}

impl HostStore {
    /// Opens or creates a persistent SQLite database at `path` and applies schema migrations.
    pub fn open(path: &Path) -> Result<Self, HostError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate_with_path(Some(path))?;
        Ok(store)
    }

    /// Opens an isolated in-memory SQLite database (tests or fallback).
    pub fn open_in_memory() -> Result<Self, HostError> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate_with_path(None)?;
        Ok(store)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, HostError> {
        self.conn
            .lock()
            .map_err(|_| HostError::InvalidState("host SQLite lock poisoned".into()))
    }

    fn migrate_with_path(&self, db_path: Option<&Path>) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at INTEGER NOT NULL
            );
            "#,
        )?;
        let current: Option<i64> = conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();

        if let (Some(path), Some(ver)) = (db_path, current)
            && ver < LATEST_SCHEMA_VERSION
        {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            backup_pre_migration(path, ver)?;
        }

        if current.unwrap_or(0) < 1 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS kv_state (
                    namespace TEXT NOT NULL,
                    key TEXT NOT NULL,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (namespace, key)
                );

                CREATE TABLE IF NOT EXISTS activities (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    title TEXT NOT NULL,
                    detail TEXT NOT NULL,
                    target_device TEXT,
                    card_label TEXT,
                    stage TEXT NOT NULL,
                    status TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    completed_at INTEGER,
                    error_code INTEGER,
                    error_message TEXT,
                    evidence_json TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_activities_updated
                    ON activities (updated_at DESC);

                CREATE TABLE IF NOT EXISTS policy_overrides (
                    scope_kind TEXT NOT NULL,
                    scope_id TEXT NOT NULL,
                    field_key TEXT NOT NULL,
                    value_json TEXT NOT NULL,
                    locked INTEGER NOT NULL DEFAULT 0,
                    provenance TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (scope_kind, scope_id, field_key)
                );

                CREATE TABLE IF NOT EXISTS library_sources (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    name TEXT NOT NULL,
                    location TEXT NOT NULL,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    config_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                "#,
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 2 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS vault_items (
                    source_id TEXT NOT NULL,
                    rel_path TEXT NOT NULL,
                    platform_id TEXT,
                    title TEXT NOT NULL,
                    canonical_title TEXT,
                    region TEXT,
                    bytes INTEGER NOT NULL,
                    hash_method TEXT,
                    raw_crc32 TEXT,
                    raw_sha256 TEXT,
                    normalized_crc32 TEXT,
                    normalized_sha256 TEXT,
                    dat_verified INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (source_id, rel_path)
                );
                CREATE INDEX IF NOT EXISTS idx_vault_platform
                    ON vault_items (platform_id, title);

                CREATE TABLE IF NOT EXISTS derivations (
                    id TEXT PRIMARY KEY,
                    base_rel TEXT NOT NULL,
                    base_sha256 TEXT NOT NULL,
                    patch_name TEXT NOT NULL,
                    patch_format TEXT NOT NULL,
                    output_rel TEXT NOT NULL,
                    output_sha256 TEXT NOT NULL,
                    output_crc32 TEXT NOT NULL,
                    output_bytes INTEGER NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_derivations_base_sha
                    ON derivations (base_sha256, created_at DESC);
                "#,
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 3 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS installed_packs (
                    pack_id TEXT PRIMARY KEY,
                    pack_kind TEXT NOT NULL,
                    version TEXT NOT NULL,
                    enabled INTEGER NOT NULL,
                    manifest_json TEXT NOT NULL,
                    sha256 TEXT NOT NULL,
                    installed_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS card_bindings (
                    card_key TEXT PRIMARY KEY,
                    card_label TEXT NOT NULL,
                    hardware_id TEXT NOT NULL,
                    revision_id TEXT,
                    stack_id TEXT,
                    layout_mode TEXT NOT NULL,
                    confirmed_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS save_sync_baselines (
                    game_key TEXT NOT NULL,
                    target_id TEXT NOT NULL,
                    card_key TEXT NOT NULL,
                    base_sha256 TEXT NOT NULL,
                    card_sha256 TEXT NOT NULL,
                    vault_sha256 TEXT NOT NULL,
                    synced_at INTEGER NOT NULL,
                    PRIMARY KEY (game_key, target_id, card_key)
                );

                CREATE TABLE IF NOT EXISTS metadata_locks (
                    item_key TEXT NOT NULL,
                    field_name TEXT NOT NULL,
                    provider_id TEXT NOT NULL,
                    locked INTEGER NOT NULL,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (item_key, field_name)
                );
                "#,
            )?;

            let existing_packs: i64 =
                conn.query_row("SELECT COUNT(*) FROM installed_packs", [], |r| r.get(0))?;
            if existing_packs == 0 {
                let now = unix_now();
                conn.execute(
                    r#"
                    INSERT OR IGNORE INTO installed_packs (
                        pack_id, pack_kind, version, enabled, manifest_json, sha256, installed_at
                    ) VALUES (?1, ?2, ?3, 1, '{}', '', ?4)
                    "#,
                    params!["analogue_pocket", "hardware", "0.9.0", now],
                )?;

                let has_gamebub_activity: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM activities WHERE lower(COALESCE(target_device, '')) LIKE '%game_bub%')",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    != 0;
                let has_gamebub_kv: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM kv_state WHERE lower(key) LIKE '%gamebub%' OR lower(key) LIKE '%game_bub%' OR lower(value_json) LIKE '%game_bub%')",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    != 0;
                if has_gamebub_activity || has_gamebub_kv {
                    conn.execute(
                        r#"
                        INSERT OR IGNORE INTO installed_packs (
                            pack_id, pack_kind, version, enabled, manifest_json, sha256, installed_at
                        ) VALUES (?1, ?2, ?3, 1, '{}', '', ?4)
                        "#,
                        params!["game_bub", "hardware", "0.9.0", now],
                    )?;
                }
            }

            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (3, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 4 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS offline_intents (
                    id TEXT PRIMARY KEY,
                    card_key TEXT NOT NULL,
                    card_label TEXT NOT NULL,
                    target_id TEXT NOT NULL,
                    op_kind TEXT NOT NULL,
                    title TEXT NOT NULL,
                    source_path TEXT,
                    dest_rel_path TEXT NOT NULL,
                    expected_source_sha256 TEXT,
                    expected_card_sha256 TEXT,
                    status TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_offline_intents_card_status
                    ON offline_intents(card_key, status);
                "#,
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (4, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 5 {
            let has_vault_items: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='vault_items')",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                != 0;
            if has_vault_items {
                for (col, ddl) in [
                    (
                        "internal_id",
                        "ALTER TABLE vault_items ADD COLUMN internal_id TEXT",
                    ),
                    (
                        "internal_title",
                        "ALTER TABLE vault_items ADD COLUMN internal_title TEXT",
                    ),
                    (
                        "parent_rel_path",
                        "ALTER TABLE vault_items ADD COLUMN parent_rel_path TEXT",
                    ),
                    (
                        "mod_label",
                        "ALTER TABLE vault_items ADD COLUMN mod_label TEXT",
                    ),
                    (
                        "is_recognized",
                        "ALTER TABLE vault_items ADD COLUMN is_recognized INTEGER NOT NULL DEFAULT 1",
                    ),
                ] {
                    let exists: bool = conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('vault_items') WHERE name = ?1)",
                            params![col],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap_or(0)
                        != 0;
                    if !exists {
                        conn.execute_batch(ddl)?;
                    }
                }
            }
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (5, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 6 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS mod_metadata (
                    source_id TEXT NOT NULL,
                    rel_path TEXT NOT NULL,
                    metadata_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (source_id, rel_path)
                );
                "#,
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (6, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 7 {
            let has_intents_table: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='offline_intents')",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                != 0;
            if has_intents_table {
                let has_patch_spec: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('offline_intents') WHERE name = 'patch_spec_json')",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    != 0;
                if !has_patch_spec {
                    conn.execute_batch(
                        "ALTER TABLE offline_intents ADD COLUMN patch_spec_json TEXT",
                    )?;
                }
            }

            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS sync_patch_recipes (
                    id TEXT PRIMARY KEY,
                    source_id TEXT NOT NULL,
                    base_rel_path TEXT NOT NULL,
                    platform_id TEXT,
                    title TEXT NOT NULL,
                    output_filename TEXT NOT NULL,
                    steps_json TEXT NOT NULL,
                    mod_label TEXT,
                    version TEXT,
                    expected_output_crc32 TEXT,
                    expected_output_sha256 TEXT,
                    expected_output_bytes INTEGER,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_sync_patch_recipes_base
                    ON sync_patch_recipes (source_id, base_rel_path);

                CREATE TABLE IF NOT EXISTS trash_quarantine (
                    id TEXT PRIMARY KEY,
                    source_id TEXT NOT NULL,
                    original_rel_path TEXT NOT NULL,
                    trash_rel_path TEXT NOT NULL,
                    platform_id TEXT,
                    title TEXT NOT NULL,
                    bytes INTEGER NOT NULL,
                    sha256 TEXT,
                    reason TEXT NOT NULL,
                    item_snapshot_json TEXT NOT NULL,
                    mod_meta_snapshot_json TEXT,
                    quarantined_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_trash_quarantined_at
                    ON trash_quarantine (quarantined_at DESC);

                CREATE TABLE IF NOT EXISTS library_collections (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    description TEXT,
                    icon TEXT,
                    kind TEXT NOT NULL,
                    is_builtin INTEGER NOT NULL DEFAULT 0,
                    match_mode TEXT NOT NULL DEFAULT 'all',
                    rules_json TEXT NOT NULL,
                    item_keys_json TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                "#,
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (7, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 8 {
            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS plugin_games (
                    plugin_id TEXT NOT NULL,
                    game_id TEXT NOT NULL,
                    title TEXT NOT NULL,
                    group_key TEXT NOT NULL,
                    details TEXT NOT NULL DEFAULT '',
                    model TEXT NOT NULL DEFAULT '',
                    preferred_sha256 TEXT,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY (plugin_id, game_id)
                );

                CREATE TABLE IF NOT EXISTS plugin_releases (
                    plugin_id TEXT NOT NULL,
                    sha256 TEXT NOT NULL,
                    game_id TEXT NOT NULL,
                    source_id TEXT NOT NULL,
                    rel_path TEXT NOT NULL,
                    format TEXT NOT NULL,
                    label TEXT NOT NULL,
                    bytes INTEGER NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY (plugin_id, sha256)
                );

                CREATE TABLE IF NOT EXISTS plugin_conversions (
                    plugin_id TEXT NOT NULL,
                    output_sha256 TEXT NOT NULL,
                    input_sha256 TEXT NOT NULL,
                    converter_id TEXT NOT NULL,
                    fidelity TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY (plugin_id, output_sha256)
                );

                CREATE TABLE IF NOT EXISTS plugin_facts (
                    plugin_id TEXT NOT NULL,
                    provider_id TEXT NOT NULL,
                    sha256 TEXT NOT NULL,
                    facts TEXT,
                    looked_up_at INTEGER NOT NULL,
                    PRIMARY KEY (plugin_id, provider_id, sha256)
                );
                "#,
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (8, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 9 {
            // Removing a folder used to leave its scanned games in the library.
            let indexed: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('vault_items', 'library_sources')",
                [],
                |r| r.get(0),
            )?;
            if indexed == 2 {
                conn.execute(
                    "DELETE FROM vault_items WHERE source_id NOT IN (SELECT id FROM library_sources)",
                    [],
                )?;
            }
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (9, ?1)",
                params![unix_now()],
            )?;
        }

        if current.unwrap_or(0) < 10 {
            // The user's own system choices, kept apart from what a scan guesses (D-040).
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS file_system_choices (
                    source_id TEXT NOT NULL,
                    path TEXT NOT NULL,
                    platform_id TEXT NOT NULL,
                    PRIMARY KEY (source_id, path)
                )",
            )?;
            let indexed: i64 = tx.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name = 'vault_items'",
                [],
                |r| r.get(0),
            )?;
            if indexed == 1 {
                // Earlier versions kept a hand-made move only in the index. A system no rule of theirs could have
                // arrived at must have been one.
                let filed: Vec<(String, String, String)> = tx
                    .prepare(
                        "SELECT source_id, rel_path, platform_id FROM vault_items
                         WHERE platform_id IS NOT NULL AND parent_rel_path IS NULL",
                    )?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<Result<_, _>>()?;
                for (source, rel, platform) in filed {
                    if !tau_engine::filetypes::once_guessable(&rel, &platform) {
                        tx.execute(
                            "INSERT OR IGNORE INTO file_system_choices (source_id, path, platform_id)
                             VALUES (?1, ?2, ?3)",
                            params![source, rel, platform],
                        )?;
                    }
                }
            }
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (10, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 11 {
            // What game databases have said about the user's files (D-041).
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS database_matches (
                    source_id TEXT NOT NULL,
                    path TEXT NOT NULL,
                    platform_id TEXT NOT NULL,
                    title TEXT NOT NULL,
                    rom_name TEXT NOT NULL,
                    db_set TEXT NOT NULL,
                    bytes INTEGER NOT NULL,
                    modified INTEGER NOT NULL,
                    PRIMARY KEY (source_id, path)
                )",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (11, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 12 {
            // Imports (D-042): files kept out of a linked folder's list, and the record each import can be undone from.
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS kept_out (
                    source_id TEXT NOT NULL,
                    path TEXT NOT NULL,
                    PRIMARY KEY (source_id, path)
                );
                CREATE TABLE IF NOT EXISTS import_jobs (
                    id TEXT PRIMARY KEY,
                    created_at INTEGER NOT NULL,
                    job_json TEXT NOT NULL
                )",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (12, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 13 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS plugin_game_controls (
                    plugin_id TEXT NOT NULL,
                    game_id TEXT NOT NULL,
                    controls_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (plugin_id, game_id)
                )",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (13, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 14 {
            // What reading each library file said (D-045). Apart from the scan's list, which every scan writes anew.
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS file_facts (
                    source_id TEXT NOT NULL,
                    path TEXT NOT NULL,
                    reader INTEGER NOT NULL,
                    facts_json TEXT NOT NULL,
                    PRIMARY KEY (source_id, path)
                )",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (14, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 15 {
            // Cards by their volume instead of where they are mounted (D-046). `card_bindings` and
            // `offline_intents.card_key` are still written: Stable reads them.
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS cards (
                    card_id TEXT PRIMARY KEY,
                    label TEXT NOT NULL,
                    path TEXT NOT NULL,
                    binding_json TEXT,
                    first_seen INTEGER NOT NULL,
                    last_seen INTEGER NOT NULL,
                    declined_at INTEGER NOT NULL DEFAULT 0
                )",
            )?;
            let has_card_id: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('offline_intents') WHERE name = 'card_id')",
                [],
                |r| r.get(0),
            )?;
            if !has_card_id {
                tx.execute_batch("ALTER TABLE offline_intents ADD COLUMN card_id TEXT")?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (15, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 16 {
            // Files on cards: what they held when they were last read, and what Omega put there (D-047).
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS card_files (
                    card_id TEXT NOT NULL,
                    path TEXT NOT NULL,
                    bytes INTEGER NOT NULL,
                    modified INTEGER NOT NULL,
                    sha256 TEXT NOT NULL,
                    sent_sha256 TEXT,
                    sent_at INTEGER,
                    PRIMARY KEY (card_id, path)
                )",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (16, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }

        if current.unwrap_or(0) < 17 {
            // What belongs on each card (D-048).
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS card_profiles (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    entries_json TEXT NOT NULL,
                    never_json TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS card_profile_cards (
                    card_id TEXT PRIMARY KEY,
                    profile_id TEXT NOT NULL
                );",
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (17, ?1)",
                params![unix_now()],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Plugin libraries: games, their files and conversions (D-038)
    // ---------------------------------------------------------------------

    pub fn plugin_library_load(&self, plugin_id: &str) -> Result<PluginLibrary, HostError> {
        let conn = self.lock_conn()?;
        let controls: BTreeMap<String, String> = conn
            .prepare(
                "SELECT game_id, controls_json FROM plugin_game_controls WHERE plugin_id = ?1",
            )?
            .query_map(params![plugin_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        let mut games = conn
            .prepare(
                "SELECT game_id, title, group_key, details, model, preferred_sha256
                 FROM plugin_games WHERE plugin_id = ?1 ORDER BY created_at, game_id",
            )?
            .query_map(params![plugin_id], |r| {
                Ok(PluginGame {
                    game_id: r.get(0)?,
                    title: r.get(1)?,
                    group_key: r.get(2)?,
                    details: r.get(3)?,
                    model: r.get(4)?,
                    preferred_sha256: r.get(5)?,
                    controls_json: None,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for game in &mut games {
            game.controls_json = controls.get(&game.game_id).cloned();
        }
        let releases = conn
            .prepare(
                "SELECT sha256, game_id, source_id, rel_path, format, label, bytes
                 FROM plugin_releases WHERE plugin_id = ?1 ORDER BY created_at, rel_path",
            )?
            .query_map(params![plugin_id], |r| {
                Ok(PluginRelease {
                    sha256: r.get(0)?,
                    game_id: r.get(1)?,
                    source_id: r.get(2)?,
                    rel_path: r.get(3)?,
                    format: r.get(4)?,
                    label: r.get(5)?,
                    bytes: r.get::<_, i64>(6)?.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let conversions = conn
            .prepare(
                "SELECT output_sha256, input_sha256, converter_id, fidelity, created_at
                 FROM plugin_conversions WHERE plugin_id = ?1 ORDER BY created_at",
            )?
            .query_map(params![plugin_id], |r| {
                Ok(PluginConversion {
                    output_sha256: r.get(0)?,
                    input_sha256: r.get(1)?,
                    converter_id: r.get(2)?,
                    fidelity: r.get(3)?,
                    created_at_unix: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PluginLibrary {
            games,
            releases,
            conversions,
        })
    }

    /// Remembers a file Omega made, as a file of the same game, and how it was made.
    pub fn plugin_library_add_conversion(
        &self,
        plugin_id: &str,
        release: &PluginRelease,
        conversion: &PluginConversion,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        tx.execute(
            "INSERT OR IGNORE INTO plugin_releases
                 (plugin_id, sha256, game_id, source_id, rel_path, format, label, bytes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                plugin_id,
                release.sha256,
                release.game_id,
                release.source_id,
                release.rel_path,
                release.format,
                release.label,
                release.bytes as i64,
                now
            ],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO plugin_conversions
                 (plugin_id, output_sha256, input_sha256, converter_id, fidelity, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                plugin_id,
                conversion.output_sha256,
                conversion.input_sha256,
                conversion.converter_id,
                conversion.fidelity,
                conversion.created_at_unix
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The user's choice of file for a game; `None` hands the choice back to Omega.
    pub fn plugin_set_preferred(
        &self,
        plugin_id: &str,
        game_id: &str,
        sha256: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE plugin_games SET preferred_sha256 = ?3
             WHERE plugin_id = ?1 AND game_id = ?2
               AND (?3 IS NULL OR EXISTS (SELECT 1 FROM plugin_releases r
                    WHERE r.plugin_id = ?1 AND r.game_id = ?2 AND r.sha256 = ?3))",
            params![plugin_id, game_id, sha256],
        )?;
        if changed == 0 {
            return Err(HostError::InvalidState("that game has no such file".into()));
        }
        Ok(())
    }

    /// Saves or clears a custom control mapping (opaque JSON) for a game in a plugin library.
    pub fn plugin_set_controls(
        &self,
        plugin_id: &str,
        game_id: &str,
        controls_json: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        match controls_json {
            Some(json) => {
                let exists: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM plugin_games WHERE plugin_id = ?1 AND game_id = ?2",
                    params![plugin_id, game_id],
                    |r| r.get(0),
                )?;
                if exists == 0 {
                    return Err(HostError::InvalidState("unknown plugin game".into()));
                }
                conn.execute(
                    "INSERT INTO plugin_game_controls (plugin_id, game_id, controls_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(plugin_id, game_id) DO UPDATE SET
                         controls_json = excluded.controls_json,
                         updated_at = excluded.updated_at",
                    params![plugin_id, game_id, json, unix_now()],
                )?;
            }
            None => {
                conn.execute(
                    "DELETE FROM plugin_game_controls WHERE plugin_id = ?1 AND game_id = ?2",
                    params![plugin_id, game_id],
                )?;
            }
        }
        Ok(())
    }

    /// Stores what a scan found. A game that exists is never rewritten, so its id and the user's edits stay.
    pub fn plugin_library_apply(
        &self,
        plugin_id: &str,
        changes: &LibraryChanges,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        for g in &changes.new_games {
            tx.execute(
                "INSERT OR IGNORE INTO plugin_games
                     (plugin_id, game_id, title, group_key, details, model, preferred_sha256, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    plugin_id,
                    g.game_id,
                    g.title,
                    g.group_key,
                    g.details,
                    g.model,
                    g.preferred_sha256,
                    now
                ],
            )?;
        }
        for updated in &changes.updated_games {
            tx.execute(
                "UPDATE plugin_games SET title = ?3, group_key = ?4
                 WHERE plugin_id = ?1 AND game_id = ?2",
                params![plugin_id, updated.game_id, updated.title, updated.group_key],
            )?;
        }
        for r in &changes.releases {
            tx.execute(
                "INSERT INTO plugin_releases
                     (plugin_id, sha256, game_id, source_id, rel_path, format, label, bytes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(plugin_id, sha256) DO UPDATE SET
                     source_id = excluded.source_id,
                     rel_path = excluded.rel_path,
                     label = excluded.label",
                params![
                    plugin_id,
                    r.sha256,
                    r.game_id,
                    r.source_id,
                    r.rel_path,
                    r.format,
                    r.label,
                    r.bytes as i64,
                    now
                ],
            )?;
        }
        for (old_id, keep_id) in &changes.merged_games {
            tx.execute(
                "UPDATE plugin_releases SET game_id = ?3
                 WHERE plugin_id = ?1 AND game_id = ?2",
                params![plugin_id, old_id, keep_id],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO plugin_game_controls (plugin_id, game_id, controls_json, updated_at)
                 SELECT plugin_id, ?3, controls_json, updated_at
                 FROM plugin_game_controls
                 WHERE plugin_id = ?1 AND game_id = ?2",
                params![plugin_id, old_id, keep_id],
            )?;
            tx.execute(
                "DELETE FROM plugin_game_controls WHERE plugin_id = ?1 AND game_id = ?2",
                params![plugin_id, old_id],
            )?;
            tx.execute(
                "DELETE FROM plugin_games WHERE plugin_id = ?1 AND game_id = ?2",
                params![plugin_id, old_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// What a provider answered, by file hash. A file it did not know maps to `None`.
    pub fn plugin_facts_load(
        &self,
        plugin_id: &str,
        provider_id: &str,
    ) -> Result<std::collections::BTreeMap<String, Option<String>>, HostError> {
        let conn = self.lock_conn()?;
        let mut query = conn.prepare(
            "SELECT sha256, facts FROM plugin_facts WHERE plugin_id = ?1 AND provider_id = ?2",
        )?;
        let rows = query.query_map(params![plugin_id, provider_id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn plugin_facts_save(
        &self,
        plugin_id: &str,
        provider_id: &str,
        sha256: &str,
        facts: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO plugin_facts (plugin_id, provider_id, sha256, facts, looked_up_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![plugin_id, provider_id, sha256, facts, unix_now()],
        )?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Unified KV State (migrated from browser localStorage & loose JSON)
    // ---------------------------------------------------------------------

    pub fn kv_get(&self, namespace: &str, key: &str) -> Result<Option<String>, HostError> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT value_json FROM kv_state WHERE namespace = ?1 AND key = ?2",
                params![namespace, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(row)
    }

    pub fn kv_set(&self, namespace: &str, key: &str, value_json: &str) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO kv_state (namespace, key, value_json, updated_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(namespace, key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at
            "#,
            params![namespace, key, value_json, unix_now()],
        )?;
        Ok(())
    }

    pub fn kv_delete(&self, namespace: &str, key: &str) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM kv_state WHERE namespace = ?1 AND key = ?2",
            params![namespace, key],
        )?;
        Ok(())
    }

    pub fn kv_list(&self, namespace: &str) -> Result<BTreeMap<String, String>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT key, value_json FROM kv_state WHERE namespace = ?1 ORDER BY key ASC",
        )?;
        let rows = stmt.query_map(params![namespace], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (k, v) = row?;
            out.insert(k, v);
        }
        Ok(out)
    }

    /// Imports key/value pairs from legacy `localStorage` only when SQLite does not yet hold them.
    pub fn kv_import_missing_batch(
        &self,
        namespace: &str,
        entries: &BTreeMap<String, String>,
    ) -> Result<usize, HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO kv_state (namespace, key, value_json, updated_at) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (k, v) in entries {
                inserted += stmt.execute(params![namespace, k, v, now])?;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    // ---------------------------------------------------------------------
    // Activity Queue & Durability Evidence Ladder
    // ---------------------------------------------------------------------

    pub fn activity_upsert(&self, record: &ActivityRecord) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let kind_s = serde_json::to_string(&record.kind)?;
        let stage_s = serde_json::to_string(&record.stage)?;
        let status_s = serde_json::to_string(&record.status)?;
        let device_s = record
            .target_device
            .map(|d| serde_json::to_string(&d))
            .transpose()?;
        let evidence_s = serde_json::to_string(&record.evidence)?;

        conn.execute(
            r#"
            INSERT INTO activities (
                id, kind, title, detail, target_device, card_label,
                stage, status, created_at, updated_at, completed_at,
                error_code, error_message, evidence_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                title = excluded.title,
                detail = excluded.detail,
                target_device = excluded.target_device,
                card_label = excluded.card_label,
                stage = excluded.stage,
                status = excluded.status,
                updated_at = excluded.updated_at,
                completed_at = excluded.completed_at,
                error_code = excluded.error_code,
                error_message = excluded.error_message,
                evidence_json = excluded.evidence_json
            "#,
            params![
                record.id,
                kind_s,
                record.title,
                record.detail,
                device_s,
                record.card_label,
                stage_s,
                status_s,
                record.created_at_unix,
                record.updated_at_unix,
                record.completed_at_unix,
                record.error_code.map(i64::from),
                record.error_message,
                evidence_s
            ],
        )?;
        Ok(())
    }

    pub fn activity_get(&self, id: &str) -> Result<Option<ActivityRecord>, HostError> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                r#"
                SELECT id, kind, title, detail, target_device, card_label,
                       stage, status, created_at, updated_at, completed_at,
                       error_code, error_message, evidence_json
                FROM activities WHERE id = ?1
                "#,
                params![id],
                row_to_activity,
            )
            .optional()?;
        match row {
            Some(parsed) => Ok(Some(parsed?)),
            None => Ok(None),
        }
    }

    pub fn activity_list(
        &self,
        limit: usize,
        problems_only: bool,
    ) -> Result<Vec<ActivityRecord>, HostError> {
        let conn = self.lock_conn()?;
        let sql = if problems_only {
            r#"
            SELECT id, kind, title, detail, target_device, card_label,
                   stage, status, created_at, updated_at, completed_at,
                   error_code, error_message, evidence_json
            FROM activities
            WHERE status IN ('"failed"', '"needs_recovery"') OR stage = '"needs_recovery"'
            ORDER BY updated_at DESC, rowid DESC
            LIMIT ?1
            "#
        } else {
            r#"
            SELECT id, kind, title, detail, target_device, card_label,
                   stage, status, created_at, updated_at, completed_at,
                   error_code, error_message, evidence_json
            FROM activities
            ORDER BY updated_at DESC, rowid DESC
            LIMIT ?1
            "#
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![limit as i64], row_to_activity)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r??);
        }
        Ok(out)
    }

    /// Advances an existing Activity record cleanly along the Durability Evidence Ladder.
    pub fn activity_advance_stage(
        &self,
        id: &str,
        next_stage: DurabilityStage,
        status: ActivityStatus,
        error_code: Option<u16>,
        error_message: Option<String>,
    ) -> Result<ActivityRecord, HostError> {
        let mut rec = self
            .activity_get(id)?
            .ok_or_else(|| HostError::InvalidState(format!("unknown activity id: {id}")))?;
        if !rec.stage.can_advance_to(next_stage) {
            return Err(HostError::InvalidState(format!(
                "invalid durability transition: {} -> {}",
                rec.stage.label(),
                next_stage.label()
            )));
        }
        let now = unix_now();
        rec.stage = next_stage;
        rec.status = status;
        rec.updated_at_unix = now;
        if let Some(code) = error_code {
            rec.error_code = Some(code);
        }
        if let Some(msg) = error_message {
            rec.error_message = Some(msg);
        }
        match next_stage {
            DurabilityStage::Flushed => rec.evidence.flushed_at_unix = Some(now),
            DurabilityStage::Verified => rec.evidence.verified_at_unix = Some(now),
            DurabilityStage::SafeToEject => {
                rec.evidence.ejected_at_unix = Some(now);
                rec.completed_at_unix = Some(now);
            }
            _ => {}
        }
        if matches!(
            status,
            ActivityStatus::Completed | ActivityStatus::Cancelled
        ) && rec.completed_at_unix.is_none()
        {
            rec.completed_at_unix = Some(now);
        }
        self.activity_upsert(&rec)?;
        Ok(rec)
    }

    pub fn activity_prune(&self, keep_last: usize) -> Result<usize, HostError> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute(
            r#"
            DELETE FROM activities
            WHERE id NOT IN (
                SELECT id FROM activities ORDER BY updated_at DESC, rowid DESC LIMIT ?1
            )
            "#,
            params![keep_last as i64],
        )?;
        Ok(deleted)
    }

    // ---------------------------------------------------------------------
    // Policy Overrides
    // ---------------------------------------------------------------------

    pub fn policy_set(&self, scope_id: &str, entry: &PolicyEntry) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let scope_s = serde_json::to_string(&entry.scope)?;
        let prov_s = serde_json::to_string(&entry.provenance)?;
        conn.execute(
            r#"
            INSERT INTO policy_overrides (
                scope_kind, scope_id, field_key, value_json, locked, provenance, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(scope_kind, scope_id, field_key) DO UPDATE SET
                value_json = excluded.value_json,
                locked = excluded.locked,
                provenance = excluded.provenance,
                updated_at = excluded.updated_at
            "#,
            params![
                scope_s,
                scope_id,
                entry.field_key,
                entry.value_json,
                i64::from(entry.locked),
                prov_s,
                unix_now()
            ],
        )?;
        Ok(())
    }

    pub fn policy_list(
        &self,
        scope: Option<PolicyScope>,
        scope_id: Option<&str>,
    ) -> Result<Vec<StoredPolicyOverride>, HostError> {
        let conn = self.lock_conn()?;
        let scope_s = scope.map(|s| serde_json::to_string(&s)).transpose()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT scope_kind, scope_id, field_key, value_json, locked, provenance, updated_at
            FROM policy_overrides
            WHERE (?1 IS NULL OR scope_kind = ?1)
              AND (?2 IS NULL OR scope_id = ?2)
            ORDER BY scope_kind ASC, scope_id ASC, field_key ASC
            "#,
        )?;
        let rows = stmt.query_map(params![scope_s, scope_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)? != 0,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (sk, sid, fk, vj, locked, pv, ua) = row?;
            out.push(StoredPolicyOverride {
                scope: serde_json::from_str(&sk)?,
                scope_id: sid,
                field_key: fk,
                value_json: vj,
                locked,
                provenance: serde_json::from_str(&pv)?,
                updated_at: ua,
            });
        }
        Ok(out)
    }

    // ---------------------------------------------------------------------
    // Hybrid Library Sources (Local Vault + Pluggable Remote Adapters)
    // ---------------------------------------------------------------------

    pub fn library_source_upsert(&self, source: &LibrarySourceConfig) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let kind_s = serde_json::to_string(&source.kind)?;
        let cfg_s = serde_json::to_string(&source.capabilities)?;
        conn.execute(
            r#"
            INSERT INTO library_sources (
                id, kind, name, location, enabled, config_json, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                name = excluded.name,
                location = excluded.location,
                enabled = excluded.enabled,
                config_json = excluded.config_json,
                updated_at = excluded.updated_at
            "#,
            params![
                source.id,
                kind_s,
                source.name,
                source.location,
                i64::from(source.enabled),
                cfg_s,
                unix_now()
            ],
        )?;
        Ok(())
    }

    pub fn library_source_list(&self) -> Result<Vec<LibrarySourceConfig>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, kind, name, location, enabled, config_json FROM library_sources ORDER BY name ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)? != 0,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, ks, name, location, enabled, cfg_s) = row?;
            let kind: LibrarySourceKind = serde_json::from_str(&ks)?;
            let capabilities: LibrarySourceCapabilities = serde_json::from_str(&cfg_s)?;
            out.push(LibrarySourceConfig {
                id,
                kind,
                name,
                location,
                enabled,
                capabilities,
            });
        }
        Ok(out)
    }

    pub fn library_source_delete(&self, id: &str) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM library_sources WHERE id = ?1", params![id])?;
        // The scanned games are only an index of the folder, so they go with it.
        tx.execute("DELETE FROM vault_items WHERE source_id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM file_system_choices WHERE source_id = ?1",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM database_matches WHERE source_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM kept_out WHERE source_id = ?1", params![id])?;
        tx.execute("DELETE FROM file_facts WHERE source_id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// What is remembered about the files of a source (D-045), by path. What an older reader said is left out.
    pub fn file_facts(&self, source_id: &str) -> Result<BTreeMap<String, FileFacts>, HostError> {
        let conn = self.lock_conn()?;
        let rows: Vec<(String, String)> = conn
            .prepare(
                "SELECT path, facts_json FROM file_facts WHERE source_id = ?1 AND reader = ?2",
            )?
            .query_map(params![source_id, READER], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        // Facts that cannot be read are only read from the file again.
        Ok(rows
            .into_iter()
            .filter_map(|(path, json)| Some((path, serde_json::from_str(&json).ok()?)))
            .collect())
    }

    /// Keeps these facts; with `only_these`, forgets every other file of the source. A file whose date cannot be
    /// trusted yet is not kept.
    pub fn file_facts_save<'a>(
        &self,
        source_id: &str,
        facts: impl IntoIterator<Item = (&'a String, &'a FileFacts)>,
        only_these: bool,
    ) -> Result<(), HostError> {
        let now = unix_now();
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        if only_these {
            tx.execute(
                "DELETE FROM file_facts WHERE source_id = ?1",
                params![source_id],
            )?;
        }
        {
            let mut keep = tx.prepare(
                "INSERT OR REPLACE INTO file_facts (source_id, path, reader, facts_json)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (path, facts) in facts {
                if facts.settled(now) {
                    keep.execute(params![
                        source_id,
                        path,
                        READER,
                        serde_json::to_string(facts)?
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Files of one source an import kept out of its list.
    pub fn kept_out(&self, source_id: &str) -> Result<BTreeSet<String>, HostError> {
        let conn = self.lock_conn()?;
        let paths = conn
            .prepare("SELECT path FROM kept_out WHERE source_id = ?1")?
            .query_map(params![source_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(paths)
    }

    pub fn kept_out_set(&self, source_id: &str, path: &str, out: bool) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let sql = if out {
            "INSERT OR IGNORE INTO kept_out (source_id, path) VALUES (?1, ?2)"
        } else {
            "DELETE FROM kept_out WHERE source_id = ?1 AND path = ?2"
        };
        conn.execute(sql, params![source_id, path])?;
        Ok(())
    }

    /// Writes the record of one import, replacing it as the import goes on.
    pub fn import_job_save(&self, id: &str, job_json: &str) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO import_jobs (id, created_at, job_json) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET job_json = excluded.job_json",
            params![id, unix_now(), job_json],
        )?;
        Ok(())
    }

    pub fn import_job(&self, id: &str) -> Result<Option<String>, HostError> {
        let conn = self.lock_conn()?;
        Ok(conn
            .query_row(
                "SELECT job_json FROM import_jobs WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The newest import records: id, when it was made, and the record itself.
    pub fn import_jobs(&self, limit: u32) -> Result<Vec<(String, i64, String)>, HostError> {
        let conn = self.lock_conn()?;
        let rows = conn
            .prepare(
                "SELECT id, created_at, job_json FROM import_jobs
                 ORDER BY created_at DESC, rowid DESC LIMIT ?1",
            )?
            .query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// What game databases have said about files of one source, by path.
    pub fn database_matches(
        &self,
        source_id: &str,
    ) -> Result<BTreeMap<String, Recorded>, HostError> {
        let conn = self.lock_conn()?;
        let rows = conn
            .prepare(
                "SELECT path, platform_id, title, rom_name, db_set, bytes, modified
                 FROM database_matches WHERE source_id = ?1",
            )?
            .query_map(params![source_id], |r| {
                Ok((
                    r.get(0)?,
                    Recorded {
                        system: r.get(1)?,
                        title: r.get(2)?,
                        rom_name: r.get(3)?,
                        set: r.get(4)?,
                        bytes: r.get::<_, i64>(5)? as u64,
                        modified: r.get(6)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn database_match_set(
        &self,
        source_id: &str,
        path: &str,
        found: &Recorded,
    ) -> Result<(), HostError> {
        self.lock_conn()?.execute(
            "INSERT OR REPLACE INTO database_matches
             (source_id, path, platform_id, title, rom_name, db_set, bytes, modified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                source_id,
                path,
                found.system,
                found.title,
                found.rom_name,
                found.set,
                found.bytes as i64,
                found.modified
            ],
        )?;
        Ok(())
    }

    /// The user's own say about what system files are, by path in a source: `dir/name.ext`, `dir/` or empty for the
    /// whole source.
    pub fn file_system_choices(
        &self,
        source_id: &str,
    ) -> Result<BTreeMap<String, String>, HostError> {
        let conn = self.lock_conn()?;
        let choices = conn
            .prepare("SELECT path, platform_id FROM file_system_choices WHERE source_id = ?1")?
            .query_map(params![source_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(choices)
    }

    /// Records a choice, or with `None` leaves the path to Omega again.
    pub fn file_system_choice_set(
        &self,
        source_id: &str,
        path: &str,
        platform_id: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        match platform_id {
            Some(platform) => conn.execute(
                "INSERT INTO file_system_choices (source_id, path, platform_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT(source_id, path) DO UPDATE SET platform_id = excluded.platform_id",
                params![source_id, path, platform],
            )?,
            None => conn.execute(
                "DELETE FROM file_system_choices WHERE source_id = ?1 AND path = ?2",
                params![source_id, path],
            )?,
        };
        Ok(())
    }

    /// Files an indexed item under a system, or under none.
    pub fn vault_set_item_system(
        &self,
        source_id: &str,
        rel_path: &str,
        platform_id: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE vault_items SET platform_id = ?3, is_recognized = ?4, updated_at = ?5
             WHERE source_id = ?1 AND rel_path = ?2",
            params![
                source_id,
                rel_path,
                platform_id,
                i64::from(platform_id.is_some()),
                unix_now()
            ],
        )?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Local Vault Cache & Non-Destructive Derivations (M2 · v0.8)
    // ---------------------------------------------------------------------

    #[allow(clippy::type_complexity)]
    pub fn vault_replace_source_items(
        &self,
        source_id: &str,
        items: &[VaultItemRecord],
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;

        // Preserve mod links and cleaned-up titles for unchanged rel_paths. A system is never carried over from the
        // last scan: the rules and the user's choices give it afresh (D-040).
        let mut preserved: std::collections::HashMap<
            String,
            (
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
            ),
        > = std::collections::HashMap::new();
        {
            let mut prev_stmt = tx.prepare(
                "SELECT rel_path, platform_id, canonical_title, parent_rel_path, mod_label FROM vault_items WHERE source_id = ?1",
            )?;
            let prev_rows = prev_stmt.query_map(params![source_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?;
            for row in prev_rows.flatten() {
                preserved.insert(row.0, (row.1, row.2, row.3, row.4, None));
            }
        }

        tx.execute(
            "DELETE FROM vault_items WHERE source_id = ?1",
            params![source_id],
        )?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO vault_items (
                    source_id, rel_path, platform_id, title, canonical_title, region,
                    bytes, hash_method, raw_crc32, raw_sha256, normalized_crc32,
                    normalized_sha256, dat_verified, updated_at,
                    internal_id, internal_title, parent_rel_path, mod_label, is_recognized
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
                "#,
            )?;
            for item in items {
                let prev = preserved.get(&item.rel_path);
                // A patched file that says nothing for itself stays with the system of the game it was made from.
                let eff_plat = item
                    .platform_id
                    .as_deref()
                    .or_else(|| prev.filter(|p| p.2.is_some()).and_then(|p| p.0.as_deref()));
                let eff_canon = item
                    .canonical_title
                    .as_deref()
                    .or_else(|| prev.and_then(|p| p.1.as_deref()));
                let eff_parent = item
                    .parent_rel_path
                    .as_deref()
                    .or_else(|| prev.and_then(|p| p.2.as_deref()));
                let eff_mod_label = item
                    .mod_label
                    .as_deref()
                    .or_else(|| prev.and_then(|p| p.3.as_deref()));
                let eff_recognized = eff_plat.is_some();

                let hm = item
                    .hash_method
                    .map(|m| serde_json::to_string(&m))
                    .transpose()?;
                stmt.execute(params![
                    item.source_id,
                    item.rel_path,
                    eff_plat,
                    item.title,
                    eff_canon,
                    item.region,
                    item.bytes as i64,
                    hm,
                    item.raw_crc32,
                    item.raw_sha256,
                    item.normalized_crc32,
                    item.normalized_sha256,
                    i64::from(item.dat_verified),
                    item.updated_at_unix,
                    item.internal_id,
                    item.internal_title,
                    eff_parent,
                    eff_mod_label,
                    i64::from(eff_recognized),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn vault_upsert_item(&self, item: &VaultItemRecord) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let hm = item
            .hash_method
            .map(|m| serde_json::to_string(&m))
            .transpose()?;
        conn.execute(
            r#"
            INSERT INTO vault_items (
                source_id, rel_path, platform_id, title, canonical_title, region,
                bytes, hash_method, raw_crc32, raw_sha256, normalized_crc32,
                normalized_sha256, dat_verified, updated_at,
                internal_id, internal_title, parent_rel_path, mod_label, is_recognized
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
            ON CONFLICT(source_id, rel_path) DO UPDATE SET
                platform_id = COALESCE(excluded.platform_id, vault_items.platform_id),
                title = excluded.title,
                canonical_title = COALESCE(excluded.canonical_title, vault_items.canonical_title),
                region = COALESCE(excluded.region, vault_items.region),
                bytes = excluded.bytes,
                hash_method = COALESCE(excluded.hash_method, vault_items.hash_method),
                raw_crc32 = COALESCE(excluded.raw_crc32, vault_items.raw_crc32),
                raw_sha256 = COALESCE(excluded.raw_sha256, vault_items.raw_sha256),
                normalized_crc32 = COALESCE(excluded.normalized_crc32, vault_items.normalized_crc32),
                normalized_sha256 = COALESCE(excluded.normalized_sha256, vault_items.normalized_sha256),
                dat_verified = MAX(vault_items.dat_verified, excluded.dat_verified),
                updated_at = excluded.updated_at,
                internal_id = COALESCE(excluded.internal_id, vault_items.internal_id),
                internal_title = COALESCE(excluded.internal_title, vault_items.internal_title),
                parent_rel_path = COALESCE(excluded.parent_rel_path, vault_items.parent_rel_path),
                mod_label = COALESCE(excluded.mod_label, vault_items.mod_label),
                is_recognized = MAX(vault_items.is_recognized, excluded.is_recognized)
            "#,
            params![
                item.source_id,
                item.rel_path,
                item.platform_id,
                item.title,
                item.canonical_title,
                item.region,
                item.bytes as i64,
                hm,
                item.raw_crc32,
                item.raw_sha256,
                item.normalized_crc32,
                item.normalized_sha256,
                i64::from(item.dat_verified),
                item.updated_at_unix,
                item.internal_id,
                item.internal_title,
                item.parent_rel_path,
                item.mod_label,
                i64::from(item.is_recognized),
            ],
        )?;
        Ok(())
    }

    pub fn vault_rename_item(
        &self,
        source_id: &str,
        old_rel: &str,
        new_rel: &str,
        new_title: &str,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        carry_path(&tx, source_id, old_rel, new_rel, now)?;
        tx.execute(
            "UPDATE vault_items SET title = ?3, updated_at = ?4 WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, new_rel, new_title, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn vault_move_item(
        &self,
        source_id: &str,
        old_rel: &str,
        new_rel: &str,
        new_platform_id: Option<&str>,
        is_recognized: bool,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        carry_path(&tx, source_id, old_rel, new_rel, now)?;
        tx.execute(
            "UPDATE vault_items SET platform_id = ?3, is_recognized = ?4, updated_at = ?5 WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, new_rel, new_platform_id, i64::from(is_recognized), now],
        )?;
        tx.execute(
            "UPDATE sync_patch_recipes SET platform_id = COALESCE(?3, platform_id) WHERE source_id = ?1 AND base_rel_path = ?2",
            params![source_id, new_rel, new_platform_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Files a scan found somewhere else than before: what was kept about them goes along.
    pub fn vault_files_moved(&self, source_id: &str, moves: &[MovedFile]) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        for m in moves {
            carry_path(&tx, source_id, &m.from, &m.to, now)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn vault_delete_item_and_unlink_children(
        &self,
        source_id: &str,
        rel_path: &str,
    ) -> Result<(Option<ModMetadataRecord>, usize), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        let meta_json: Option<String> = tx
            .query_row(
                "SELECT metadata_json FROM mod_metadata WHERE source_id = ?1 AND rel_path = ?2",
                params![source_id, rel_path],
                |r| r.get(0),
            )
            .optional()?;
        let mod_meta = meta_json
            .map(|j| serde_json::from_str::<ModMetadataRecord>(&j))
            .transpose()?;
        tx.execute(
            "DELETE FROM mod_metadata WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, rel_path],
        )?;
        let unlinked = tx.execute(
            "UPDATE vault_items SET parent_rel_path = NULL, updated_at = ?3 WHERE source_id = ?1 AND parent_rel_path = ?2",
            params![source_id, rel_path, now],
        )?;
        tx.execute(
            "DELETE FROM vault_items WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, rel_path],
        )?;
        tx.commit()?;
        Ok((mod_meta, unlinked))
    }

    pub fn vault_set_mod_link(
        &self,
        source_id: &str,
        mod_rel: &str,
        parent_rel: Option<&str>,
        mod_label: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let now = unix_now();
        conn.execute(
            "UPDATE vault_items SET parent_rel_path = ?3, mod_label = ?4, updated_at = ?5 WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, mod_rel, parent_rel, mod_label, now],
        )?;
        Ok(())
    }

    pub fn vault_link_mods_batch(
        &self,
        source_id: &str,
        links: &[(String, String, Option<String>)],
    ) -> Result<usize, HostError> {
        if links.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now = unix_now();
        let mut updated = 0usize;
        {
            let mut stmt = tx.prepare(
                "UPDATE vault_items SET parent_rel_path = ?3, mod_label = ?4, updated_at = ?5 WHERE source_id = ?1 AND rel_path = ?2",
            )?;
            for (mod_rel, parent_rel, mod_label) in links {
                if mod_rel == parent_rel {
                    continue;
                }
                updated += stmt.execute(params![
                    source_id,
                    mod_rel,
                    parent_rel,
                    mod_label.as_deref(),
                    now
                ])?;
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn vault_update_internal_meta(
        &self,
        source_id: &str,
        rel_path: &str,
        internal_id: Option<&str>,
        internal_title: Option<&str>,
        canonical_title: Option<&str>,
        identity: Option<&ContentIdentity>,
        dat_verified: bool,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let hm = identity
            .map(|id| serde_json::to_string(&id.hash_method))
            .transpose()?;
        let now = unix_now();
        conn.execute(
            r#"
            UPDATE vault_items SET
                internal_id = COALESCE(?3, internal_id),
                internal_title = COALESCE(?4, internal_title),
                canonical_title = COALESCE(?5, canonical_title),
                hash_method = COALESCE(?6, hash_method),
                raw_crc32 = COALESCE(?7, raw_crc32),
                raw_sha256 = COALESCE(?8, raw_sha256),
                normalized_crc32 = COALESCE(?9, normalized_crc32),
                normalized_sha256 = COALESCE(?10, normalized_sha256),
                dat_verified = MAX(dat_verified, ?11),
                updated_at = ?12
            WHERE source_id = ?1 AND rel_path = ?2
            "#,
            params![
                source_id,
                rel_path,
                internal_id,
                internal_title,
                canonical_title,
                hm,
                identity.map(|id| id.raw_crc32.as_str()),
                identity.map(|id| id.raw_sha256.as_str()),
                identity.map(|id| id.normalized_crc32.as_str()),
                identity.map(|id| id.normalized_sha256.as_str()),
                i64::from(dat_verified),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn vault_update_identity(
        &self,
        source_id: &str,
        rel_path: &str,
        identity: &ContentIdentity,
        dat_match: Option<&DatMatch>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let hm = serde_json::to_string(&identity.hash_method)?;
        let now = unix_now();
        conn.execute(
            r#"
            UPDATE vault_items SET
                hash_method = ?3,
                raw_crc32 = ?4,
                raw_sha256 = ?5,
                normalized_crc32 = ?6,
                normalized_sha256 = ?7,
                canonical_title = COALESCE(?8, canonical_title),
                region = COALESCE(?9, region),
                dat_verified = ?10,
                updated_at = ?11
            WHERE source_id = ?1 AND rel_path = ?2
            "#,
            params![
                source_id,
                rel_path,
                hm,
                identity.raw_crc32,
                identity.raw_sha256,
                identity.normalized_crc32,
                identity.normalized_sha256,
                dat_match.map(|m| m.canonical_title.as_str()),
                dat_match.and_then(|m| m.region.as_deref()),
                i64::from(dat_match.is_some_and(|m| m.verified)),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn vault_list_items(
        &self,
        platform_id: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<VaultItemRecord>, HostError> {
        let conn = self.lock_conn()?;
        let needle = query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{}%", q.to_ascii_lowercase()));
        let mut stmt = conn.prepare(
            r#"
            SELECT source_id, rel_path, platform_id, title, canonical_title, region,
                   bytes, hash_method, raw_crc32, raw_sha256, normalized_crc32,
                   normalized_sha256, dat_verified, updated_at,
                   internal_id, internal_title, parent_rel_path, mod_label, is_recognized
            FROM vault_items
            WHERE (?1 IS NULL OR platform_id = ?1)
              AND (?2 IS NULL OR lower(title) LIKE ?2 OR lower(rel_path) LIKE ?2
                   OR lower(COALESCE(canonical_title, '')) LIKE ?2
                   OR lower(COALESCE(internal_id, '')) LIKE ?2
                   OR lower(COALESCE(internal_title, '')) LIKE ?2)
            ORDER BY title ASC, rel_path ASC
            "#,
        )?;
        let rows = stmt.query_map(params![platform_id, needle], |r| {
            Ok((
                (
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ),
                (
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, i64>(12)? != 0,
                    r.get::<_, i64>(13)?,
                    r.get::<_, Option<String>>(14)?,
                    r.get::<_, Option<String>>(15)?,
                    r.get::<_, Option<String>>(16)?,
                    r.get::<_, Option<String>>(17)?,
                    r.get::<_, i64>(18)? != 0,
                ),
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                (
                    source_id,
                    rel_path,
                    plat,
                    title,
                    canonical_title,
                    region,
                    bytes,
                    hm_s,
                    raw_crc32,
                    raw_sha256,
                ),
                (
                    normalized_crc32,
                    normalized_sha256,
                    dat_verified,
                    updated_at_unix,
                    internal_id,
                    internal_title,
                    parent_rel_path,
                    mod_label,
                    is_recognized,
                ),
            ) = row?;
            let hash_method: Option<HashMethod> =
                hm_s.as_deref().map(serde_json::from_str).transpose()?;
            let system_file = tau_engine::filetypes::is_system_file(&rel_path);
            out.push(VaultItemRecord {
                source_id,
                rel_path,
                platform_id: plat,
                title,
                canonical_title,
                region,
                bytes: u64::try_from(bytes).unwrap_or(0),
                hash_method,
                raw_crc32,
                raw_sha256,
                normalized_crc32,
                normalized_sha256,
                dat_verified,
                updated_at_unix,
                internal_id,
                internal_title,
                parent_rel_path,
                mod_label,
                is_recognized,
                system_file,
            });
        }
        Ok(out)
    }

    pub fn derivation_insert(&self, recipe: &DerivationRecipe) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let fmt_s = serde_json::to_string(&recipe.patch_format)?;
        conn.execute(
            r#"
            INSERT INTO derivations (
                id, base_rel, base_sha256, patch_name, patch_format,
                output_rel, output_sha256, output_crc32, output_bytes, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                output_rel = excluded.output_rel,
                output_sha256 = excluded.output_sha256,
                output_crc32 = excluded.output_crc32,
                output_bytes = excluded.output_bytes
            "#,
            params![
                recipe.id,
                recipe.base_rel,
                recipe.base_sha256,
                recipe.patch_name,
                fmt_s,
                recipe.output_rel,
                recipe.output_sha256,
                recipe.output_crc32,
                recipe.output_bytes as i64,
                recipe.created_at_unix,
            ],
        )?;
        Ok(())
    }

    pub fn derivation_list(
        &self,
        base_sha256: Option<&str>,
    ) -> Result<Vec<DerivationRecipe>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, base_rel, base_sha256, patch_name, patch_format,
                   output_rel, output_sha256, output_crc32, output_bytes, created_at
            FROM derivations
            WHERE (?1 IS NULL OR base_sha256 = ?1)
            ORDER BY created_at DESC, rowid DESC
            "#,
        )?;
        let rows = stmt.query_map(params![base_sha256], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, i64>(9)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                id,
                base_rel,
                base_sha,
                patch_name,
                fmt_s,
                output_rel,
                output_sha256,
                output_crc32,
                output_bytes,
                created_at_unix,
            ) = row?;
            let patch_format: PatchFormat = serde_json::from_str(&fmt_s)?;
            out.push(DerivationRecipe {
                id,
                base_rel,
                base_sha256: base_sha,
                patch_name,
                patch_format,
                output_rel,
                output_sha256,
                output_crc32,
                output_bytes: u64::try_from(output_bytes).unwrap_or(0),
                created_at_unix,
            });
        }
        Ok(out)
    }

    // ---------------------------------------------------------------------
    // Structured Mod Metadata & Patch Lineage
    // ---------------------------------------------------------------------

    pub fn mod_meta_get(
        &self,
        source_id: &str,
        rel_path: &str,
    ) -> Result<Option<ModMetadataRecord>, HostError> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT metadata_json FROM mod_metadata WHERE source_id = ?1 AND rel_path = ?2",
                params![source_id, rel_path],
                |r| r.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    pub fn mod_meta_list(
        &self,
        source_id: Option<&str>,
    ) -> Result<Vec<ModMetadataRecord>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT metadata_json
            FROM mod_metadata
            WHERE (?1 IS NULL OR source_id = ?1)
            ORDER BY updated_at DESC, source_id ASC, rel_path ASC
            "#,
        )?;
        let rows = stmt.query_map(params![source_id], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let json = row?;
            out.push(serde_json::from_str(&json)?);
        }
        Ok(out)
    }

    pub fn mod_meta_upsert(&self, rec: &ModMetadataRecord) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let mut normalized = rec.clone();
        let now = unix_now();
        normalized.updated_at_unix = now;
        let json = serde_json::to_string(&normalized)?;
        conn.execute(
            r#"
            INSERT INTO mod_metadata (source_id, rel_path, metadata_json, updated_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(source_id, rel_path) DO UPDATE SET
                metadata_json = excluded.metadata_json,
                updated_at = excluded.updated_at
            "#,
            params![normalized.source_id, normalized.rel_path, json, now],
        )?;
        Ok(())
    }

    pub fn mod_meta_delete(&self, source_id: &str, rel_path: &str) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM mod_metadata WHERE source_id = ?1 AND rel_path = ?2",
            params![source_id, rel_path],
        )?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Virtual Patch-on-Sync Recipes, Safe Trash Quarantine & Collections
    // ---------------------------------------------------------------------

    pub fn sync_patch_recipe_upsert(&self, rec: &SyncPatchRecipe) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let steps_json = serde_json::to_string(&rec.steps)?;
        conn.execute(
            r#"
            INSERT INTO sync_patch_recipes (
                id, source_id, base_rel_path, platform_id, title, output_filename,
                steps_json, mod_label, version, expected_output_crc32,
                expected_output_sha256, expected_output_bytes, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            ON CONFLICT(id) DO UPDATE SET
                source_id = excluded.source_id,
                base_rel_path = excluded.base_rel_path,
                platform_id = excluded.platform_id,
                title = excluded.title,
                output_filename = excluded.output_filename,
                steps_json = excluded.steps_json,
                mod_label = excluded.mod_label,
                version = excluded.version,
                expected_output_crc32 = excluded.expected_output_crc32,
                expected_output_sha256 = excluded.expected_output_sha256,
                expected_output_bytes = excluded.expected_output_bytes,
                updated_at = excluded.updated_at
            "#,
            params![
                rec.id,
                rec.source_id,
                rec.base_rel_path,
                rec.platform_id,
                rec.title,
                rec.output_filename,
                steps_json,
                rec.mod_label,
                rec.version,
                rec.expected_output_crc32,
                rec.expected_output_sha256,
                rec.expected_output_bytes.map(|b| b as i64),
                rec.created_at_unix,
                rec.updated_at_unix,
            ],
        )?;
        Ok(())
    }

    pub fn sync_patch_recipe_list(
        &self,
        source_id: Option<&str>,
        base_rel_path: Option<&str>,
    ) -> Result<Vec<SyncPatchRecipe>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, source_id, base_rel_path, platform_id, title, output_filename,
                   steps_json, mod_label, version, expected_output_crc32,
                   expected_output_sha256, expected_output_bytes, created_at, updated_at
            FROM sync_patch_recipes
            WHERE (?1 IS NULL OR source_id = ?1)
              AND (?2 IS NULL OR base_rel_path = ?2)
            ORDER BY updated_at DESC, id ASC
            "#,
        )?;
        let rows = stmt.query_map(params![source_id, base_rel_path], |r| {
            Ok((
                (
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ),
                (
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<i64>>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                ),
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                (id, sid, base_rel_path, platform_id, title, output_filename, steps_json),
                (mod_label, version, crc32, sha256, bytes_opt, created_at_unix, updated_at_unix),
            ) = row?;
            let steps: Vec<SyncPatchStep> = serde_json::from_str(&steps_json)?;
            out.push(SyncPatchRecipe {
                id,
                source_id: sid,
                base_rel_path,
                platform_id,
                title,
                output_filename,
                steps,
                mod_label,
                version,
                expected_output_crc32: crc32,
                expected_output_sha256: sha256,
                expected_output_bytes: bytes_opt.map(|b| b.max(0) as u64),
                created_at_unix,
                updated_at_unix,
            });
        }
        Ok(out)
    }

    pub fn sync_patch_recipe_get(&self, id: &str) -> Result<Option<SyncPatchRecipe>, HostError> {
        let mut all = self.sync_patch_recipe_list(None, None)?;
        Ok(all.drain(..).find(|r| r.id == id))
    }

    pub fn sync_patch_recipe_delete(&self, id: &str) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let changed = conn.execute("DELETE FROM sync_patch_recipes WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn trash_insert(
        &self,
        record: &TrashQuarantineRecord,
        item_snapshot_json: &str,
        mod_meta_snapshot_json: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO trash_quarantine (
                id, source_id, original_rel_path, trash_rel_path, platform_id, title,
                bytes, sha256, reason, item_snapshot_json, mod_meta_snapshot_json, quarantined_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
                trash_rel_path = excluded.trash_rel_path,
                reason = excluded.reason,
                quarantined_at = excluded.quarantined_at
            "#,
            params![
                record.id,
                record.source_id,
                record.original_rel_path,
                record.trash_rel_path,
                record.platform_id,
                record.title,
                record.bytes as i64,
                record.sha256,
                record.reason,
                item_snapshot_json,
                mod_meta_snapshot_json,
                record.quarantined_at_unix,
            ],
        )?;
        Ok(())
    }

    pub fn trash_list(
        &self,
        source_id: Option<&str>,
    ) -> Result<Vec<TrashQuarantineRecord>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, source_id, original_rel_path, trash_rel_path, platform_id, title,
                   bytes, sha256, reason, quarantined_at
            FROM trash_quarantine
            WHERE (?1 IS NULL OR source_id = ?1)
            ORDER BY quarantined_at DESC, id DESC
            "#,
        )?;
        let rows = stmt.query_map(params![source_id], |r| {
            Ok(TrashQuarantineRecord {
                id: r.get(0)?,
                source_id: r.get(1)?,
                original_rel_path: r.get(2)?,
                trash_rel_path: r.get(3)?,
                platform_id: r.get(4)?,
                title: r.get(5)?,
                bytes: r.get::<_, i64>(6)?.max(0) as u64,
                sha256: r.get(7)?,
                reason: r.get(8)?,
                quarantined_at_unix: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn trash_get_full(
        &self,
        id: &str,
    ) -> Result<Option<(TrashQuarantineRecord, String, Option<String>)>, HostError> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                r#"
                SELECT id, source_id, original_rel_path, trash_rel_path, platform_id, title,
                       bytes, sha256, reason, quarantined_at, item_snapshot_json, mod_meta_snapshot_json
                FROM trash_quarantine
                WHERE id = ?1
                "#,
                params![id],
                |r| {
                    Ok((
                        TrashQuarantineRecord {
                            id: r.get(0)?,
                            source_id: r.get(1)?,
                            original_rel_path: r.get(2)?,
                            trash_rel_path: r.get(3)?,
                            platform_id: r.get(4)?,
                            title: r.get(5)?,
                            bytes: r.get::<_, i64>(6)?.max(0) as u64,
                            sha256: r.get(7)?,
                            reason: r.get(8)?,
                            quarantined_at_unix: r.get(9)?,
                        },
                        r.get::<_, String>(10)?,
                        r.get::<_, Option<String>>(11)?,
                    ))
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn trash_delete(&self, id: &str) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let changed = conn.execute("DELETE FROM trash_quarantine WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn collection_list(&self) -> Result<Vec<LibraryCollectionRecord>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, name, description, icon, kind, is_builtin, match_mode,
                   rules_json, item_keys_json, created_at, updated_at
            FROM library_collections
            ORDER BY is_builtin DESC, name ASC, id ASC
            "#,
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)? != 0,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, i64>(9)?,
                r.get::<_, i64>(10)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                id,
                name,
                description,
                icon,
                kind_s,
                is_builtin,
                match_s,
                rules_json,
                keys_json,
                created_at_unix,
                updated_at_unix,
            ) = row?;
            let kind = match kind_s.trim_matches('"') {
                "smart" => CollectionKind::Smart,
                _ => CollectionKind::Manual,
            };
            let match_mode = match match_s.trim_matches('"') {
                "any" => SmartRuleMatch::Any,
                _ => SmartRuleMatch::All,
            };
            let rules: Vec<SmartRule> = serde_json::from_str(&rules_json)?;
            let item_keys: Vec<String> = serde_json::from_str(&keys_json)?;
            out.push(LibraryCollectionRecord {
                id,
                name,
                description,
                icon,
                kind,
                is_builtin,
                match_mode,
                rules,
                item_keys,
                created_at_unix,
                updated_at_unix,
            });
        }
        Ok(out)
    }

    pub fn collection_upsert(&self, rec: &LibraryCollectionRecord) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let kind_s = match rec.kind {
            CollectionKind::Manual => "manual",
            CollectionKind::Smart => "smart",
        };
        let match_s = match rec.match_mode {
            SmartRuleMatch::All => "all",
            SmartRuleMatch::Any => "any",
        };
        let rules_json = serde_json::to_string(&rec.rules)?;
        let keys_json = serde_json::to_string(&rec.item_keys)?;
        conn.execute(
            r#"
            INSERT INTO library_collections (
                id, name, description, icon, kind, is_builtin, match_mode,
                rules_json, item_keys_json, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                icon = excluded.icon,
                kind = excluded.kind,
                is_builtin = excluded.is_builtin,
                match_mode = excluded.match_mode,
                rules_json = excluded.rules_json,
                item_keys_json = excluded.item_keys_json,
                updated_at = excluded.updated_at
            "#,
            params![
                rec.id,
                rec.name,
                rec.description,
                rec.icon,
                kind_s,
                i64::from(rec.is_builtin),
                match_s,
                rules_json,
                keys_json,
                rec.created_at_unix,
                rec.updated_at_unix,
            ],
        )?;
        Ok(())
    }

    pub fn collection_delete(&self, id: &str) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "DELETE FROM library_collections WHERE id = ?1 AND is_builtin = 0",
            params![id],
        )?;
        Ok(changed > 0)
    }

    pub fn collection_set_members(
        &self,
        id: &str,
        item_keys: &[String],
    ) -> Result<Option<LibraryCollectionRecord>, HostError> {
        let now = unix_now();
        let keys_json = serde_json::to_string(item_keys)?;
        {
            let conn = self.lock_conn()?;
            let changed = conn.execute(
                "UPDATE library_collections SET item_keys_json = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, keys_json, now],
            )?;
            if changed == 0 {
                return Ok(None);
            }
        }
        Ok(self.collection_list()?.into_iter().find(|c| c.id == id))
    }

    // ---------------------------------------------------------------------
    // Modular Target Packs, Card Bindings, Save Sync & Metadata Locks (M3)
    // ---------------------------------------------------------------------

    pub fn list_installed_packs(&self) -> Result<Vec<InstalledPackRecord>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT pack_id, pack_kind, version, enabled, manifest_json, sha256, installed_at
            FROM installed_packs
            ORDER BY pack_kind ASC, pack_id ASC
            "#,
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? != 0,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (pack_id, kind_s, version, enabled, manifest_json, sha256, installed_at) = row?;
            let pack_kind = parse_pack_kind(&kind_s)?;
            out.push(InstalledPackRecord {
                pack_id,
                pack_kind,
                version,
                enabled,
                manifest_json,
                sha256,
                installed_at,
            });
        }
        Ok(out)
    }

    pub fn upsert_installed_pack(&self, record: &InstalledPackRecord) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let kind_s = match record.pack_kind {
            PackKind::Hardware => "hardware",
            PackKind::Stack => "stack",
        };
        conn.execute(
            r#"
            INSERT INTO installed_packs (
                pack_id, pack_kind, version, enabled, manifest_json, sha256, installed_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(pack_id) DO UPDATE SET
                pack_kind = excluded.pack_kind,
                version = excluded.version,
                enabled = excluded.enabled,
                manifest_json = excluded.manifest_json,
                sha256 = excluded.sha256,
                installed_at = excluded.installed_at
            "#,
            params![
                record.pack_id,
                kind_s,
                record.version,
                i64::from(record.enabled),
                record.manifest_json,
                record.sha256,
                record.installed_at,
            ],
        )?;
        Ok(())
    }

    pub fn set_pack_enabled(&self, pack_id: &str, enabled: bool) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE installed_packs SET enabled = ?2 WHERE pack_id = ?1",
            params![pack_id, i64::from(enabled)],
        )?;
        Ok(changed > 0)
    }

    pub fn get_card_binding(&self, card_key: &str) -> Result<Option<CardBindingRecord>, HostError> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                r#"
                SELECT card_key, card_label, hardware_id, revision_id, stack_id, layout_mode, confirmed_at
                FROM card_bindings WHERE card_key = ?1
                "#,
                params![card_key],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()?;
        match row {
            None => Ok(None),
            Some((
                card_key,
                card_label,
                hardware_id,
                revision_id,
                stack_id,
                layout_s,
                confirmed_at,
            )) => Ok(Some(CardBindingRecord {
                card_key,
                card_label,
                hardware_id,
                revision_id,
                stack_id,
                layout_mode: parse_layout_mode(&layout_s)?,
                confirmed_at,
            })),
        }
    }

    pub fn list_card_bindings(&self) -> Result<Vec<CardBindingRecord>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT card_key, card_label, hardware_id, revision_id, stack_id, layout_mode, confirmed_at
            FROM card_bindings
            ORDER BY confirmed_at DESC, card_key ASC
            "#,
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (card_key, card_label, hardware_id, revision_id, stack_id, layout_s, confirmed_at) =
                row?;
            out.push(CardBindingRecord {
                card_key,
                card_label,
                hardware_id,
                revision_id,
                stack_id,
                layout_mode: parse_layout_mode(&layout_s)?,
                confirmed_at,
            });
        }
        Ok(out)
    }

    pub fn upsert_card_binding(&self, binding: &CardBindingRecord) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        let layout_s = match binding.layout_mode {
            CardLayoutMode::KeepExisting => "keep_existing",
            CardLayoutMode::PreparedBlank => "prepared_blank",
        };
        conn.execute(
            r#"
            INSERT INTO card_bindings (
                card_key, card_label, hardware_id, revision_id, stack_id, layout_mode, confirmed_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(card_key) DO UPDATE SET
                card_label = excluded.card_label,
                hardware_id = excluded.hardware_id,
                revision_id = excluded.revision_id,
                stack_id = excluded.stack_id,
                layout_mode = excluded.layout_mode,
                confirmed_at = excluded.confirmed_at
            "#,
            params![
                binding.card_key,
                binding.card_label,
                binding.hardware_id,
                binding.revision_id,
                binding.stack_id,
                layout_s,
                binding.confirmed_at,
            ],
        )?;
        Ok(())
    }

    pub fn delete_card_binding(&self, card_key: &str) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute(
            "DELETE FROM card_bindings WHERE card_key = ?1",
            params![card_key],
        )?;
        Ok(deleted > 0)
    }

    pub fn get_save_sync_baseline(
        &self,
        game_key: &str,
        target_id: &str,
        card_key: &str,
    ) -> Result<Option<SaveSyncBaseline>, HostError> {
        let conn = self.lock_conn()?;
        conn.query_row(
            r#"
            SELECT game_key, target_id, card_key, base_sha256, card_sha256, vault_sha256, synced_at
            FROM save_sync_baselines
            WHERE game_key = ?1 AND target_id = ?2 AND card_key = ?3
            "#,
            params![game_key, target_id, card_key],
            |r| {
                Ok(SaveSyncBaseline {
                    game_key: r.get(0)?,
                    target_id: r.get(1)?,
                    card_key: r.get(2)?,
                    base_sha256: r.get(3)?,
                    card_sha256: r.get(4)?,
                    vault_sha256: r.get(5)?,
                    synced_at: r.get(6)?,
                })
            },
        )
        .optional()
        .map_err(HostError::from)
    }

    pub fn upsert_save_sync_baseline(&self, baseline: &SaveSyncBaseline) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO save_sync_baselines (
                game_key, target_id, card_key, base_sha256, card_sha256, vault_sha256, synced_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(game_key, target_id, card_key) DO UPDATE SET
                base_sha256 = excluded.base_sha256,
                card_sha256 = excluded.card_sha256,
                vault_sha256 = excluded.vault_sha256,
                synced_at = excluded.synced_at
            "#,
            params![
                baseline.game_key,
                baseline.target_id,
                baseline.card_key,
                baseline.base_sha256,
                baseline.card_sha256,
                baseline.vault_sha256,
                baseline.synced_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_save_sync_baselines(&self) -> Result<Vec<SaveSyncBaseline>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT game_key, target_id, card_key, base_sha256, card_sha256, vault_sha256, synced_at
            FROM save_sync_baselines
            ORDER BY synced_at DESC
            "#,
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(SaveSyncBaseline {
                game_key: r.get(0)?,
                target_id: r.get(1)?,
                card_key: r.get(2)?,
                base_sha256: r.get(3)?,
                card_sha256: r.get(4)?,
                vault_sha256: r.get(5)?,
                synced_at: r.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(HostError::from)
    }

    pub fn list_metadata_locks(
        &self,
        item_key: &str,
    ) -> Result<Vec<StoredMetadataLock>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT item_key, field_name, provider_id, locked, value_json, updated_at
            FROM metadata_locks
            WHERE item_key = ?1
            ORDER BY field_name ASC
            "#,
        )?;
        let rows = stmt.query_map(params![item_key], |r| {
            Ok(StoredMetadataLock {
                item_key: r.get(0)?,
                field_name: r.get(1)?,
                provider_id: r.get(2)?,
                locked: r.get::<_, i64>(3)? != 0,
                value_json: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(HostError::from)
    }

    pub fn upsert_metadata_lock(&self, lock: &StoredMetadataLock) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO metadata_locks (
                item_key, field_name, provider_id, locked, value_json, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(item_key, field_name) DO UPDATE SET
                provider_id = excluded.provider_id,
                locked = excluded.locked,
                value_json = excluded.value_json,
                updated_at = excluded.updated_at
            "#,
            params![
                lock.item_key,
                lock.field_name,
                lock.provider_id,
                i64::from(lock.locked),
                lock.value_json,
                lock.updated_at,
            ],
        )?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Offline Intents (`v4`, auto-reconciled on card reconnect)
    // ---------------------------------------------------------------------

    pub fn upsert_offline_intent(&self, intent: &OfflineIntentRecord) -> Result<(), HostError> {
        write_intent(&*self.lock_conn()?, intent)
    }

    /// Puts changes on the waiting list in one go. A change already waiting for the same place on the same card gives
    /// way to the new one.
    pub fn offline_intents_queue(&self, intents: &[OfflineIntentRecord]) -> Result<(), HostError> {
        let place = |i: &OfflineIntentRecord| {
            let card = i.card_id.clone().unwrap_or_else(|| i.card_key.clone());
            (card, i.dest_rel_path.to_lowercase())
        };
        let places: BTreeSet<_> = intents.iter().map(place).collect();
        let waiting = self.list_offline_intents(None, Some(IntentStatus::Queued))?;
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        for old in waiting.iter().filter(|i| places.contains(&place(i))) {
            tx.execute(
                "UPDATE offline_intents SET status = 'dismissed', updated_at = ?2 WHERE id = ?1",
                params![old.id, unix_now()],
            )?;
        }
        for intent in intents {
            write_intent(&tx, intent)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A change was carried out. `card_id` and `file` say what is on the card now, where the card can be named.
    pub fn offline_intent_done(
        &self,
        id: &str,
        card_id: &str,
        path: &str,
        file: Option<&CardFile>,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE offline_intents SET status = 'applied', updated_at = ?2 WHERE id = ?1",
            params![id, unix_now()],
        )?;
        match file {
            Some(file) => save_card_file(&tx, card_id, path, file)?,
            None => {
                tx.execute(
                    "DELETE FROM card_files WHERE card_id = ?1 AND path = ?2",
                    params![card_id, path],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn card_profiles(&self) -> Result<Vec<CardProfile>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, entries_json, never_json, created_at, updated_at
             FROM card_profiles ORDER BY name COLLATE NOCASE, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                CardProfile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                    ..CardProfile::default()
                },
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        rows.map(|row| {
            let (profile, entries, never) = row?;
            // An unreadable list is an error: shown as empty it would offer to clear the card.
            Ok(CardProfile {
                entries: serde_json::from_str(&entries)?,
                never: serde_json::from_str(&never)?,
                ..profile
            })
        })
        .collect()
    }

    pub fn card_profile_save(&self, p: &CardProfile) -> Result<(), HostError> {
        self.lock_conn()?.execute(
            "INSERT INTO card_profiles (id, name, entries_json, never_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, entries_json = excluded.entries_json,
                never_json = excluded.never_json, updated_at = excluded.updated_at",
            params![
                p.id,
                p.name,
                serde_json::to_string(&p.entries)?,
                serde_json::to_string(&p.never)?,
                p.created_at,
                p.updated_at
            ],
        )?;
        Ok(())
    }

    /// Forgets a profile. Nothing on a card changes.
    pub fn card_profile_delete(&self, id: &str) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM card_profiles WHERE id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM card_profile_cards WHERE profile_id = ?1",
            params![id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Which profile each card has, by card.
    pub fn card_profile_cards(&self) -> Result<BTreeMap<String, String>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT card_id, profile_id FROM card_profile_cards")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.map(|row| row.map_err(HostError::from)).collect()
    }

    pub fn card_profile_use(
        &self,
        card_id: &str,
        profile_id: Option<&str>,
    ) -> Result<(), HostError> {
        let conn = self.lock_conn()?;
        match profile_id {
            Some(id) => conn.execute(
                "INSERT OR REPLACE INTO card_profile_cards (card_id, profile_id) VALUES (?1, ?2)",
                params![card_id, id],
            )?,
            None => conn.execute(
                "DELETE FROM card_profile_cards WHERE card_id = ?1",
                params![card_id],
            )?,
        };
        Ok(())
    }

    pub fn card_files(&self, card_id: &str) -> Result<BTreeMap<String, CardFile>, HostError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT path, bytes, modified, sha256, sent_sha256, sent_at
             FROM card_files WHERE card_id = ?1",
        )?;
        let rows = stmt.query_map(params![card_id], |r| {
            Ok((
                r.get(0)?,
                CardFile {
                    bytes: u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                    modified: r.get(2)?,
                    sha256: r.get(3)?,
                    sent_sha256: r.get(4)?,
                    sent_at: r.get(5)?,
                },
            ))
        })?;
        rows.map(|row| row.map_err(HostError::from)).collect()
    }

    pub fn card_files_save<'a>(
        &self,
        card_id: &str,
        files: impl IntoIterator<Item = (&'a String, &'a CardFile)>,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        for (path, file) in files {
            save_card_file(&tx, card_id, path, file)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_offline_intents(
        &self,
        card_key: Option<&str>,
        status: Option<IntentStatus>,
    ) -> Result<Vec<OfflineIntentRecord>, HostError> {
        let conn = self.lock_conn()?;
        let status_filter = status.map(|st| match st {
            IntentStatus::Queued => "queued",
            IntentStatus::Applied => "applied",
            IntentStatus::Dismissed => "dismissed",
        });
        let mut stmt = conn.prepare(
            r#"
            SELECT id, card_key, card_label, target_id, op_kind, title, source_path,
                   dest_rel_path, expected_source_sha256, expected_card_sha256,
                   patch_spec_json, status, created_at, updated_at, card_id
            FROM offline_intents
            WHERE (?1 IS NULL OR card_key = ?1)
              AND (?2 IS NULL OR status = ?2)
            ORDER BY created_at ASC, rowid ASC
            "#,
        )?;
        let rows = stmt.query_map(params![card_key, status_filter], |r| {
            let op_s: String = r.get(4)?;
            let status_s: String = r.get(11)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                op_s,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, Option<String>>(10)?,
                status_s,
                r.get::<_, i64>(12)?,
                r.get::<_, i64>(13)?,
                r.get::<_, Option<String>>(14)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (
                id,
                card_key,
                card_label,
                target_id,
                op_s,
                title,
                source_path,
                dest_rel_path,
                expected_source_sha256,
                expected_card_sha256,
                patch_spec_json,
                status_s,
                created_at,
                updated_at,
                card_id,
            ) = row?;
            let patch_spec: Option<SyncPatchSpec> = patch_spec_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()?;
            out.push(OfflineIntentRecord {
                id,
                card_key,
                card_label,
                target_id,
                op_kind: parse_intent_op(&op_s)?,
                title,
                source_path,
                dest_rel_path,
                expected_source_sha256,
                expected_card_sha256,
                patch_spec,
                status: parse_intent_status(&status_s)?,
                created_at,
                updated_at,
                card_id,
            });
        }
        Ok(out)
    }

    /// The user said that the connected card is the one these changes were meant for.
    pub fn offline_intents_are_for(
        &self,
        ids: &[String],
        card_id: &str,
        card_key: &str,
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        for id in ids {
            // Formatted since: the card it was before is no more.
            tx.execute(
                "UPDATE cards SET path = '' WHERE card_id <> ?2
                 AND card_id = (SELECT card_id FROM offline_intents WHERE id = ?1)",
                params![id, card_id],
            )?;
            tx.execute(
                "UPDATE offline_intents SET card_id = ?2, card_key = ?3 WHERE id = ?1",
                params![id, card_id, card_key],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The cards last seen at a path, or the one with this id.
    pub fn cards(&self, find: CardQuery<'_>) -> Result<Vec<CardRecord>, HostError> {
        let conn = self.lock_conn()?;
        let (column, value) = match find {
            CardQuery::All => ("''", ""),
            CardQuery::Id(id) => ("card_id", id),
            CardQuery::Path(path) => ("path", path),
        };
        let mut stmt = conn.prepare(&format!(
            "SELECT card_id, label, path, binding_json, first_seen, last_seen, declined_at
             FROM cards WHERE {column} = ?1 ORDER BY last_seen DESC, card_id"
        ))?;
        let rows = stmt.query_map(params![value], |r| {
            Ok((
                r.get::<_, Option<String>>(3)?,
                CardRecord {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    path: r.get(2)?,
                    binding: None,
                    first_seen: r.get(4)?,
                    last_seen: r.get(5)?,
                    declined_at: r.get(6)?,
                },
            ))
        })?;
        rows.map(|row| {
            let (binding, mut card) = row?;
            card.binding = binding.map(|b| serde_json::from_str(&b)).transpose()?;
            Ok(card)
        })
        .collect()
    }

    pub fn card_save(&self, card: &CardRecord) -> Result<(), HostError> {
        let binding = card
            .binding
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        self.lock_conn()?.execute(
            "INSERT INTO cards (card_id, label, path, binding_json, first_seen, last_seen, declined_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(card_id) DO UPDATE SET label = excluded.label, path = excluded.path,
                binding_json = excluded.binding_json, last_seen = excluded.last_seen,
                declined_at = excluded.declined_at",
            params![
                card.id,
                card.label,
                card.path,
                binding,
                card.first_seen,
                card.last_seen,
                card.declined_at
            ],
        )?;
        Ok(())
    }

    pub fn set_offline_intent_status(
        &self,
        id: &str,
        status: IntentStatus,
    ) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let status_s = match status {
            IntentStatus::Queued => "queued",
            IntentStatus::Applied => "applied",
            IntentStatus::Dismissed => "dismissed",
        };
        let changed = conn.execute(
            "UPDATE offline_intents SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, status_s, unix_now()],
        )?;
        Ok(changed > 0)
    }

    pub fn delete_offline_intent(&self, id: &str) -> Result<bool, HostError> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute("DELETE FROM offline_intents WHERE id = ?1", params![id])?;
        Ok(deleted > 0)
    }
}

fn write_intent(conn: &Connection, intent: &OfflineIntentRecord) -> Result<(), HostError> {
    let op_s = match intent.op_kind {
        IntentOpKind::CopyToCard => "copy_to_card",
        IntentOpKind::PatchAndCopyToCard => "patch_and_copy_to_card",
        IntentOpKind::RemoveFromCard => "remove_from_card",
        IntentOpKind::SyncSave => "sync_save",
    };
    let status_s = match intent.status {
        IntentStatus::Queued => "queued",
        IntentStatus::Applied => "applied",
        IntentStatus::Dismissed => "dismissed",
    };
    let patch_spec_json = intent
        .patch_spec
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    conn.execute(
        r#"
            INSERT INTO offline_intents (
                id, card_key, card_label, target_id, op_kind, title, source_path,
                dest_rel_path, expected_source_sha256, expected_card_sha256, patch_spec_json,
                status, created_at, updated_at, card_id
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            ON CONFLICT(id) DO UPDATE SET
                card_key = excluded.card_key,
                card_label = excluded.card_label,
                target_id = excluded.target_id,
                op_kind = excluded.op_kind,
                title = excluded.title,
                source_path = excluded.source_path,
                dest_rel_path = excluded.dest_rel_path,
                expected_source_sha256 = excluded.expected_source_sha256,
                expected_card_sha256 = excluded.expected_card_sha256,
                patch_spec_json = excluded.patch_spec_json,
                status = excluded.status,
                updated_at = excluded.updated_at,
                card_id = excluded.card_id
            "#,
        params![
            intent.id,
            intent.card_key,
            intent.card_label,
            intent.target_id,
            op_s,
            intent.title,
            intent.source_path,
            intent.dest_rel_path,
            intent.expected_source_sha256,
            intent.expected_card_sha256,
            patch_spec_json,
            status_s,
            intent.created_at,
            intent.updated_at,
            intent.card_id,
        ],
    )?;
    Ok(())
}

fn parse_intent_op(s: &str) -> Result<IntentOpKind, HostError> {
    match s.trim_matches('"') {
        "copy_to_card" => Ok(IntentOpKind::CopyToCard),
        "patch_and_copy_to_card" => Ok(IntentOpKind::PatchAndCopyToCard),
        "remove_from_card" => Ok(IntentOpKind::RemoveFromCard),
        "sync_save" => Ok(IntentOpKind::SyncSave),
        other => Err(HostError::InvalidState(format!(
            "unknown intent op_kind in database: {other}"
        ))),
    }
}

fn parse_intent_status(s: &str) -> Result<IntentStatus, HostError> {
    match s.trim_matches('"') {
        "queued" => Ok(IntentStatus::Queued),
        "applied" => Ok(IntentStatus::Applied),
        "dismissed" => Ok(IntentStatus::Dismissed),
        other => Err(HostError::InvalidState(format!(
            "unknown intent status in database: {other}"
        ))),
    }
}

fn parse_pack_kind(s: &str) -> Result<PackKind, HostError> {
    match s.trim_matches('"') {
        "hardware" => Ok(PackKind::Hardware),
        "stack" => Ok(PackKind::Stack),
        other => Err(HostError::InvalidState(format!(
            "unknown pack_kind in database: {other}"
        ))),
    }
}

fn parse_layout_mode(s: &str) -> Result<CardLayoutMode, HostError> {
    match s.trim_matches('"') {
        "keep_existing" => Ok(CardLayoutMode::KeepExisting),
        "prepared_blank" => Ok(CardLayoutMode::PreparedBlank),
        other => Err(HostError::InvalidState(format!(
            "unknown layout_mode in database: {other}"
        ))),
    }
}

fn row_to_activity(row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<ActivityRecord, HostError>> {
    let id: String = row.get(0)?;
    let kind_s: String = row.get(1)?;
    let title: String = row.get(2)?;
    let detail: String = row.get(3)?;
    let dev_s: Option<String> = row.get(4)?;
    let card_label: Option<String> = row.get(5)?;
    let stage_s: String = row.get(6)?;
    let status_s: String = row.get(7)?;
    let created_at_unix: i64 = row.get(8)?;
    let updated_at_unix: i64 = row.get(9)?;
    let completed_at_unix: Option<i64> = row.get(10)?;
    let error_code_i: Option<i64> = row.get(11)?;
    let error_message: Option<String> = row.get(12)?;
    let evidence_s: String = row.get(13)?;

    let parsed = (|| -> Result<ActivityRecord, HostError> {
        let kind: ActivityKind = serde_json::from_str(&kind_s)?;
        let target_device: Option<DeviceKind> = dev_s
            .as_deref()
            .and_then(|s| serde_json::from_str::<DeviceKind>(s).ok());
        let stage: DurabilityStage = serde_json::from_str(&stage_s)?;
        let status: ActivityStatus = serde_json::from_str(&status_s)?;
        let evidence: DurabilityEvidence = serde_json::from_str(&evidence_s)?;
        let error_code = error_code_i.and_then(|v| u16::try_from(v).ok());
        Ok(ActivityRecord {
            id,
            kind,
            title,
            detail,
            target_device,
            card_label,
            stage,
            status,
            created_at_unix,
            updated_at_unix,
            completed_at_unix,
            error_code,
            error_message,
            evidence,
        })
    })();

    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;

    #[test]
    fn kv_import_respects_existing_sqlite_values() {
        let store = HostStore::open_in_memory().unwrap();
        store.kv_set("ui", "tau.core.favorites", "[\"A\"]").unwrap();

        let mut legacy = BTreeMap::new();
        legacy.insert("tau.core.favorites".into(), "[\"LEGACY\"]".into());
        legacy.insert("tau.core.notes".into(), "{\"A\":\"kept\"}".into());

        let imported = store.kv_import_missing_batch("ui", &legacy).unwrap();
        assert_eq!(imported, 1);
        assert_eq!(
            store.kv_get("ui", "tau.core.favorites").unwrap().as_deref(),
            Some("[\"A\"]")
        );
        assert_eq!(
            store.kv_get("ui", "tau.core.notes").unwrap().as_deref(),
            Some("{\"A\":\"kept\"}")
        );
    }

    #[test]
    fn activity_durability_ladder_persists_across_reopen() {
        let dir = ApprovedTempRoot::new_in_system_temp("tau-host-db").unwrap();
        let db_path = dir.resolve_rel(Path::new("host.sqlite")).unwrap();

        let rec = ActivityRecord {
            id: "act-1".into(),
            kind: ActivityKind::LibrarySync,
            title: "Music sync to Pock".into(),
            detail: "3 albums copied".into(),
            target_device: Some(DeviceKind::AnaloguePocket),
            card_label: Some("Pock".into()),
            stage: DurabilityStage::Planned,
            status: ActivityStatus::Pending,
            created_at_unix: 1000,
            updated_at_unix: 1000,
            completed_at_unix: None,
            error_code: None,
            error_message: None,
            evidence: DurabilityEvidence {
                plan_token: Some("tok-123".into()),
                bytes_written: 1024,
                verified_files: 4,
                host_verified_only: true,
                ..DurabilityEvidence::default()
            },
        };

        {
            let store = HostStore::open(&db_path).unwrap();
            store.activity_upsert(&rec).unwrap();
            let verified = store
                .activity_advance_stage(
                    "act-1",
                    DurabilityStage::Verified,
                    ActivityStatus::Running,
                    None,
                    None,
                )
                .unwrap();
            assert!(verified.evidence.verified_at_unix.is_some());
            assert!(
                store
                    .activity_advance_stage(
                        "act-1",
                        DurabilityStage::Staged,
                        ActivityStatus::Running,
                        None,
                        None
                    )
                    .is_err()
            );
            store
                .activity_advance_stage(
                    "act-1",
                    DurabilityStage::SafeToEject,
                    ActivityStatus::Completed,
                    None,
                    None,
                )
                .unwrap();
        }

        let reopened = HostStore::open(&db_path).unwrap();
        let loaded = reopened.activity_get("act-1").unwrap().unwrap();
        assert_eq!(loaded.stage, DurabilityStage::SafeToEject);
        assert_eq!(loaded.status, ActivityStatus::Completed);
        assert!(loaded.completed_at_unix.is_some());
    }

    #[test]
    fn upgrades_a_version_7_database_and_keeps_a_plugin_library() {
        let root = std::env::temp_dir().join(format!("tau-host-v8-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let db = root.join("host.sqlite");
        {
            let store = HostStore::open(&db).unwrap();
            store.kv_set("n", "k", "1").unwrap();
            // Back to what version 7 left behind.
            store
                .lock_conn()
                .unwrap()
                .execute_batch(
                    "DROP TABLE plugin_games; DROP TABLE plugin_releases; DROP TABLE plugin_conversions; DROP TABLE plugin_facts;
                     DELETE FROM schema_migrations WHERE version > 7;",
                )
                .unwrap();
        }
        let game = PluginGame {
            game_id: "g".into(),
            title: "Jet Pac".into(),
            group_key: "jet pac".into(),
            details: String::new(),
            model: "48k".into(),
            preferred_sha256: None,
            controls_json: None,
        };
        let release = PluginRelease {
            sha256: "a".into(),
            game_id: "g".into(),
            source_id: "s".into(),
            rel_path: "Jet Pac.tap".into(),
            format: "tap".into(),
            label: "TAP".into(),
            bytes: 12,
        };
        {
            let store = HostStore::open(&db).unwrap();
            assert_eq!(store.kv_get("n", "k").unwrap().as_deref(), Some("1"));
            assert_eq!(
                store.plugin_library_load("p").unwrap(),
                PluginLibrary::default()
            );
            store
                .plugin_library_apply(
                    "p",
                    &LibraryChanges {
                        new_games: vec![game.clone()],
                        releases: vec![release.clone()],
                        unidentified: 0,
                        ..LibraryChanges::default()
                    },
                )
                .unwrap();
            // A later scan moves the file and offers the game again; only the place changes.
            store
                .plugin_library_apply(
                    "p",
                    &LibraryChanges {
                        new_games: vec![PluginGame {
                            title: "Other".into(),
                            ..game.clone()
                        }],
                        releases: vec![PluginRelease {
                            rel_path: "moved/Jet Pac.tap".into(),
                            game_id: "other".into(),
                            ..release.clone()
                        }],
                        unidentified: 0,
                        ..LibraryChanges::default()
                    },
                )
                .unwrap();
        }
        let loaded = HostStore::open(&db)
            .unwrap()
            .plugin_library_load("p")
            .unwrap();
        assert_eq!(loaded.games, vec![game]);
        assert_eq!(loaded.releases[0].game_id, "g");
        assert_eq!(loaded.releases[0].rel_path, "moved/Jet Pac.tap");
        assert!(
            HostStore::open(&db)
                .unwrap()
                .plugin_library_load("q")
                .unwrap()
                .games
                .is_empty()
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn plugin_controls_persist_and_clear() {
        let store = HostStore::open_in_memory().unwrap();
        let game = PluginGame {
            game_id: "g-ctl".into(),
            title: "Manic Miner".into(),
            group_key: "manic miner".into(),
            details: String::new(),
            model: "48k".into(),
            preferred_sha256: None,
            controls_json: None,
        };
        store
            .plugin_library_apply(
                "spectrumdeck",
                &LibraryChanges {
                    new_games: vec![game],
                    releases: Vec::new(),
                    unidentified: 0,
                    ..LibraryChanges::default()
                },
            )
            .unwrap();

        assert!(
            store
                .plugin_set_controls("spectrumdeck", "missing", Some("{}"))
                .is_err()
        );
        store
            .plugin_set_controls("spectrumdeck", "g-ctl", Some("{\"defaultScheme\":0}"))
            .unwrap();
        let loaded = store.plugin_library_load("spectrumdeck").unwrap();
        assert_eq!(
            loaded.games[0].controls_json.as_deref(),
            Some("{\"defaultScheme\":0}")
        );

        store
            .plugin_set_controls("spectrumdeck", "g-ctl", None)
            .unwrap();
        let cleared = store.plugin_library_load("spectrumdeck").unwrap();
        assert_eq!(cleared.games[0].controls_json, None);
    }

    #[test]
    fn library_sources_and_policies_round_trip() {
        let store = HostStore::open_in_memory().unwrap();
        store
            .library_source_upsert(&LibrarySourceConfig {
                id: "vault-1".into(),
                kind: LibrarySourceKind::LocalVault,
                name: "Main Vault".into(),
                location: "/Users/test/ROMs".into(),
                enabled: true,
                capabilities: LibrarySourceCapabilities {
                    offline_available: true,
                    supports_collections: true,
                    supports_saves_sync: true,
                    requires_auth: false,
                },
            })
            .unwrap();
        let sources = store.library_source_list().unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].kind, LibrarySourceKind::LocalVault);

        store
            .policy_set(
                "gb",
                &PolicyEntry {
                    scope: PolicyScope::Platform,
                    field_key: "region.order".into(),
                    value_json: "[\"USA\",\"Japan\"]".into(),
                    locked: true,
                    provenance: FieldProvenance::UserEdit,
                },
            )
            .unwrap();
        let policies = store
            .policy_list(Some(PolicyScope::Platform), Some("gb"))
            .unwrap();
        assert_eq!(policies.len(), 1);
        assert!(policies[0].locked);
    }

    #[test]
    fn vault_cache_and_derivations_persist_in_v2_schema() {
        let store = HostStore::open_in_memory().unwrap();
        store
            .vault_replace_source_items(
                "vault-1",
                &[VaultItemRecord {
                    source_id: "vault-1".into(),
                    rel_path: "gba/Golden Sun.gba".into(),
                    platform_id: Some("gba".into()),
                    title: "Golden Sun".into(),
                    canonical_title: Some("Golden Sun (USA, Europe)".into()),
                    region: Some("USA, Europe".into()),
                    bytes: 8_388_608,
                    hash_method: Some(HashMethod::Raw),
                    raw_crc32: Some("deadbeef".into()),
                    raw_sha256: Some("abc".into()),
                    normalized_crc32: Some("deadbeef".into()),
                    normalized_sha256: Some("abc".into()),
                    dat_verified: true,
                    updated_at_unix: 1000,
                    internal_id: None,
                    internal_title: None,
                    parent_rel_path: None,
                    mod_label: None,
                    is_recognized: true,
                    system_file: false,
                }],
            )
            .unwrap();

        let filtered = store.vault_list_items(Some("gba"), Some("golden")).unwrap();
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].dat_verified);

        let recipe = DerivationRecipe {
            id: "drv-1".into(),
            base_rel: "gba/Golden Sun.gba".into(),
            base_sha256: "abc".into(),
            patch_name: "Reloaded.bps".into(),
            patch_format: PatchFormat::Bps,
            output_rel: "gba/Golden Sun Reloaded.gba".into(),
            output_sha256: "def".into(),
            output_crc32: "12345678".into(),
            output_bytes: 8_388_608,
            created_at_unix: 1001,
        };
        store.derivation_insert(&recipe).unwrap();
        let listed = store.derivation_list(Some("abc")).unwrap();
        assert_eq!(listed, vec![recipe]);
    }

    #[test]
    fn facts_about_files_outlive_a_scan_and_go_with_their_folder() {
        let store = HostStore::open_in_memory().unwrap();
        let facts = FileFacts {
            bytes: 5,
            modified: 1_000,
            ..FileFacts::default()
        };
        let fresh = FileFacts {
            modified: unix_now(),
            ..facts.clone()
        };
        let (a, b, c) = ("gb/a.gb".to_string(), "gb/b.gb".into(), "gb/c.gb".into());
        store
            .file_facts_save("s", [(&a, &facts), (&b, &facts), (&c, &fresh)], true)
            .unwrap();
        // What Stable does on a scan leaves them alone.
        store.vault_replace_source_items("s", &[]).unwrap();
        let kept = store.file_facts("s").unwrap();
        assert_eq!(kept.len(), 2, "a file changed just now is not trusted");
        assert_eq!(kept[&a], facts);
        store.file_facts_save("s", [(&a, &facts)], true).unwrap();
        assert_eq!(store.file_facts("s").unwrap().len(), 1);
        store
            .lock_conn()
            .unwrap()
            .execute("UPDATE file_facts SET reader = 0", [])
            .unwrap();
        assert!(store.file_facts("s").unwrap().is_empty());
        store.file_facts_save("s", [(&a, &facts)], false).unwrap();
        store.library_source_delete("s").unwrap();
        assert!(store.file_facts("s").unwrap().is_empty());
    }

    #[test]
    fn pre_migration_snapshot_created_before_upgrade_and_reopen_is_noop() {
        let root = std::env::temp_dir().join(format!("tau-host-mig-snap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let db = root.join("tau-omega.sqlite");

        // Create a DB, put data in it, and roll back schema_migrations to v14 so the next open migrates to v16.
        {
            let store = HostStore::open(&db).unwrap();
            store.kv_set("prefs", "theme", "crimson").unwrap();
            store
                .lock_conn()
                .unwrap()
                .execute_batch(
                    "DROP TABLE card_files; DELETE FROM schema_migrations WHERE version > 15;",
                )
                .unwrap();
        }
        let backup_dir = root.join("migration-backups");
        assert!(
            !backup_dir.exists(),
            "fresh DB creation must not write a pre-migration snapshot"
        );

        // Opening the v15 DB creates a v015 snapshot before upgrading to v16.
        {
            let upgraded = HostStore::open(&db).unwrap();
            assert_eq!(
                upgraded.kv_get("prefs", "theme").unwrap().as_deref(),
                Some("crimson")
            );
            let max_ver: i64 = upgraded
                .lock_conn()
                .unwrap()
                .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(max_ver, LATEST_SCHEMA_VERSION);
        }

        let snapshots: Vec<_> = fs::read_dir(&backup_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .collect();
        assert_eq!(snapshots.len(), 1);
        let snap_name = snapshots[0].file_name().unwrap().to_str().unwrap();
        assert!(snap_name.starts_with("tau-omega.v015-"));
        assert!(snap_name.ends_with(".sqlite"));

        // Verify the snapshot itself is a valid SQLite DB at schema v15 holding our KV row.
        let snap_conn = Connection::open(&snapshots[0]).unwrap();
        let snap_ver: i64 = snap_conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(snap_ver, 15);
        let snap_val: String = snap_conn
            .query_row(
                "SELECT value_json FROM kv_state WHERE namespace = 'prefs' AND key = 'theme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(snap_val, "crimson");
        drop(snap_conn);

        // Reopening an already-current DB writes zero additional snapshots.
        HostStore::open(&db).unwrap();
        assert_eq!(fs::read_dir(&backup_dir).unwrap().count(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pre_migration_snapshot_retention_keeps_newest_five() {
        let root = std::env::temp_dir().join(format!("tau-host-mig-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let backup_dir = root.join("migration-backups");
        fs::create_dir_all(&backup_dir).unwrap();

        for i in 1..=8u64 {
            let p = backup_dir.join(format!("tau-omega.v006-00000000000{i}.sqlite"));
            fs::write(&p, format!("snap-{i}")).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }

        prune_migration_snapshots(&backup_dir, "tau-omega", MAX_MIGRATION_SNAPSHOTS).unwrap();
        let mut remaining: Vec<String> = fs::read_dir(&backup_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        remaining.sort();
        assert_eq!(
            remaining,
            vec![
                "tau-omega.v006-000000000004.sqlite",
                "tau-omega.v006-000000000005.sqlite",
                "tau-omega.v006-000000000006.sqlite",
                "tau-omega.v006-000000000007.sqlite",
                "tau-omega.v006-000000000008.sqlite",
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }
}
