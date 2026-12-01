//! Unified Host SQLite store (`D-027`, `D-030`).
//!
//! Consolidates user preferences/notes/favorites (`kv_state`), Activity durability records
//! (`activities`), 4-level policy overrides (`policy_overrides`), and hybrid local/remote
//! library sources (`library_sources`).

use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::BTreeMap,
    fmt, fs,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_engine::{
    device::DeviceKind,
    durability::{
        ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage,
    },
    identity::{ContentIdentity, DatMatch, HashMethod},
    library_source::{
        LibrarySourceCapabilities, LibrarySourceConfig, LibrarySourceKind, VaultItemRecord,
    },
    offline_intent::{IntentOpKind, IntentStatus, OfflineIntentRecord},
    patch::{DerivationRecipe, PatchFormat},
    policy::{FieldProvenance, PolicyEntry, PolicyScope},
    save_sync::SaveSyncBaseline,
    target_pack::{CardBindingRecord, CardLayoutMode, InstalledPackRecord, PackKind},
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
        store.migrate()?;
        Ok(store)
    }

    /// Opens an isolated in-memory SQLite database (tests or fallback).
    pub fn open_in_memory() -> Result<Self, HostError> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, HostError> {
        self.conn
            .lock()
            .map_err(|_| HostError::InvalidState("host SQLite lock poisoned".into()))
    }

    fn migrate(&self) -> Result<(), HostError> {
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
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM library_sources WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Local Vault Cache & Non-Destructive Derivations (M2 · v0.8)
    // ---------------------------------------------------------------------

    pub fn vault_replace_source_items(
        &self,
        source_id: &str,
        items: &[VaultItemRecord],
    ) -> Result<(), HostError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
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
                    normalized_sha256, dat_verified, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                "#,
            )?;
            for item in items {
                let hm = item
                    .hash_method
                    .map(|m| serde_json::to_string(&m))
                    .transpose()?;
                stmt.execute(params![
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
                ])?;
            }
        }
        tx.commit()?;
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
                   normalized_sha256, dat_verified, updated_at
            FROM vault_items
            WHERE (?1 IS NULL OR platform_id = ?1)
              AND (?2 IS NULL OR lower(title) LIKE ?2 OR lower(rel_path) LIKE ?2
                   OR lower(COALESCE(canonical_title, '')) LIKE ?2)
            ORDER BY title ASC, rel_path ASC
            "#,
        )?;
        let rows = stmt.query_map(params![platform_id, needle], |r| {
            Ok((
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
                r.get::<_, Option<String>>(10)?,
                r.get::<_, Option<String>>(11)?,
                r.get::<_, i64>(12)? != 0,
                r.get::<_, i64>(13)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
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
                normalized_crc32,
                normalized_sha256,
                dat_verified,
                updated_at_unix,
            ) = row?;
            let hash_method: Option<HashMethod> =
                hm_s.as_deref().map(serde_json::from_str).transpose()?;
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
        let conn = self.lock_conn()?;
        let op_s = match intent.op_kind {
            IntentOpKind::CopyToCard => "copy_to_card",
            IntentOpKind::RemoveFromCard => "remove_from_card",
            IntentOpKind::SyncSave => "sync_save",
        };
        let status_s = match intent.status {
            IntentStatus::Queued => "queued",
            IntentStatus::Applied => "applied",
            IntentStatus::Dismissed => "dismissed",
        };
        conn.execute(
            r#"
            INSERT INTO offline_intents (
                id, card_key, card_label, target_id, op_kind, title, source_path,
                dest_rel_path, expected_source_sha256, expected_card_sha256, status,
                created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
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
                status = excluded.status,
                updated_at = excluded.updated_at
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
                status_s,
                intent.created_at,
                intent.updated_at,
            ],
        )?;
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
                   dest_rel_path, expected_source_sha256, expected_card_sha256, status,
                   created_at, updated_at
            FROM offline_intents
            WHERE (?1 IS NULL OR card_key = ?1)
              AND (?2 IS NULL OR status = ?2)
            ORDER BY created_at ASC, id ASC
            "#,
        )?;
        let rows = stmt.query_map(params![card_key, status_filter], |r| {
            let op_s: String = r.get(4)?;
            let status_s: String = r.get(10)?;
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
                status_s,
                r.get::<_, i64>(11)?,
                r.get::<_, i64>(12)?,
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
                status_s,
                created_at,
                updated_at,
            ) = row?;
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
                status: parse_intent_status(&status_s)?,
                created_at,
                updated_at,
            });
        }
        Ok(out)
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

fn parse_intent_op(s: &str) -> Result<IntentOpKind, HostError> {
    match s.trim_matches('"') {
        "copy_to_card" => Ok(IntentOpKind::CopyToCard),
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
}
