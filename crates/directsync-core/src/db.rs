use crate::error::CoreResult;
use crate::models::{
    AssetStatus, AssetType, BackedUpAsset, BackupRoot, BucketStorageStat, DevicePlatform,
    SafeToClearSummary, SessionStatus, SessionSummary, StorageAnalyticsSummary, TransportMode,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Thread-safe (`Send + Sync`) SQLite WAL-backed persistence store for backup roots, sessions, and assets.
pub struct Database {
    conn: Mutex<Connection>,
}

/// Parameters for recording or updating a synced asset.
#[derive(Debug, Clone)]
pub struct UpsertAssetParams<'a> {
    pub device_udid: &'a str,
    pub root_id: i64,
    pub session_id: &'a str,
    pub remote_path: &'a str,
    pub relative_local_path: &'a str,
    pub transcoded_relative_path: Option<&'a str>,
    pub blake3_hash: &'a str,
    pub file_size: u64,
    pub remote_mtime: Option<i64>,
    pub captured_at: Option<&'a str>,
    pub content_identifier: Option<&'a str>,
    pub asset_type: AssetType,
    pub status: AssetStatus,
    pub error_message: Option<&'a str>,
}

impl Database {
    /// Opens (or creates) a SQLite database at `path` and applies WAL + schema migrations.
    pub fn open(path: &Path) -> CoreResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.configure_pragmas()?;
        db.migrate()?;
        Ok(db)
    }

    /// Opens an in-memory SQLite database for automated tests.
    pub fn open_in_memory() -> CoreResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.configure_pragmas()?;
        db.migrate()?;
        Ok(db)
    }

    fn configure_pragmas(&self) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        Ok(())
    }

    fn migrate(&self) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS backup_roots (
                root_id INTEGER PRIMARY KEY AUTOINCREMENT,
                label TEXT NOT NULL,
                base_path TEXT NOT NULL UNIQUE,
                folder_pattern TEXT NOT NULL DEFAULT 'YYYY/MM - Month/DD',
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );

            CREATE TABLE IF NOT EXISTS sync_sessions (
                session_id TEXT PRIMARY KEY,
                device_udid TEXT NOT NULL,
                root_id INTEGER NOT NULL REFERENCES backup_roots(root_id),
                transport_mode TEXT NOT NULL,
                platform TEXT NOT NULL DEFAULT 'UNKNOWN',
                started_at DATETIME NOT NULL,
                completed_at DATETIME NULL,
                files_transferred INTEGER DEFAULT 0,
                files_skipped INTEGER DEFAULT 0,
                files_failed INTEGER DEFAULT 0,
                bytes_transferred INTEGER DEFAULT 0,
                status TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS backed_up_assets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                device_udid TEXT NOT NULL,
                root_id INTEGER NOT NULL REFERENCES backup_roots(root_id),
                session_id TEXT NULL REFERENCES sync_sessions(session_id),
                remote_path TEXT NOT NULL,
                relative_local_path TEXT NOT NULL,
                transcoded_relative_path TEXT NULL,
                blake3_hash TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                remote_mtime INTEGER NULL,
                captured_at DATETIME NULL,
                content_identifier TEXT NULL,
                synced_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                asset_type TEXT NOT NULL,
                status TEXT NOT NULL,
                error_message TEXT NULL,
                retry_count INTEGER NOT NULL DEFAULT 0,
                CONSTRAINT uq_device_remote_hash UNIQUE (device_udid, remote_path, blake3_hash)
            );

            CREATE INDEX IF NOT EXISTS idx_assets_hash ON backed_up_assets(blake3_hash);
            CREATE INDEX IF NOT EXISTS idx_assets_device_path ON backed_up_assets(device_udid, remote_path);
            CREATE INDEX IF NOT EXISTS idx_assets_content_id ON backed_up_assets(content_identifier);",
        )?;

        let user_version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if user_version < 2 {
            let mut has_platform = false;
            {
                let mut stmt = conn.prepare("PRAGMA table_info(sync_sessions)")?;
                let cols = stmt.query_map([], |row| row.get::<_, String>(1))?;
                for col in cols {
                    if col?.eq_ignore_ascii_case("platform") {
                        has_platform = true;
                        break;
                    }
                }
            }
            if !has_platform {
                conn.execute(
                    "ALTER TABLE sync_sessions ADD COLUMN platform TEXT NOT NULL DEFAULT 'UNKNOWN'",
                    [],
                )?;
            }
            conn.execute_batch(
                "UPDATE sync_sessions
                 SET platform = 'IOS'
                 WHERE platform = 'UNKNOWN' AND transport_mode = 'USB';
                 UPDATE sync_sessions
                 SET platform = 'ANDROID'
                 WHERE platform = 'UNKNOWN' AND transport_mode IN ('ANDROID_MTP', 'ANDROID_ADB');
                 PRAGMA user_version = 2;",
            )?;
        }
        Ok(())
    }

    /// Registers or returns an existing backup root profile by normalized `base_path`.
    pub fn ensure_backup_root(
        &self,
        label: &str,
        base_path: &Path,
        folder_pattern: &str,
    ) -> CoreResult<BackupRoot> {
        let base_str = base_path.to_string_lossy().to_string();
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO backup_roots (label, base_path, folder_pattern)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(base_path) DO UPDATE SET
               label = excluded.label,
               folder_pattern = excluded.folder_pattern",
            params![label, base_str, folder_pattern],
        )?;

        let root = conn.query_row(
            "SELECT root_id, label, base_path, folder_pattern
             FROM backup_roots
             WHERE base_path = ?1",
            params![base_str],
            |row| {
                Ok(BackupRoot {
                    root_id: row.get(0)?,
                    label: row.get(1)?,
                    base_path: PathBuf::from(row.get::<_, String>(2)?),
                    folder_pattern: row.get(3)?,
                })
            },
        )?;
        Ok(root)
    }

    /// Creates a new `sync_sessions` row in `IN_PROGRESS` state, inferring `platform`
    /// from `transport_mode`.
    pub fn start_session(
        &self,
        session_id: &str,
        device_udid: &str,
        root_id: i64,
        transport_mode: TransportMode,
    ) -> CoreResult<()> {
        self.start_session_with_platform(
            session_id,
            device_udid,
            root_id,
            transport_mode,
            DevicePlatform::from_transport(transport_mode),
        )
    }

    /// Creates a new `sync_sessions` row in `IN_PROGRESS` state with an explicit device platform.
    pub fn start_session_with_platform(
        &self,
        session_id: &str,
        device_udid: &str,
        root_id: i64,
        transport_mode: TransportMode,
        platform: DevicePlatform,
    ) -> CoreResult<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO sync_sessions
             (session_id, device_udid, root_id, transport_mode, platform, started_at, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                session_id,
                device_udid,
                root_id,
                transport_mode.as_str(),
                platform.as_str(),
                now,
                SessionStatus::InProgress.as_str(),
            ],
        )?;
        Ok(())
    }

    /// Updates live counters on an active (`IN_PROGRESS`) `sync_sessions` row.
    pub fn update_session_counts(
        &self,
        session_id: &str,
        files_transferred: usize,
        files_skipped: usize,
        files_failed: usize,
        bytes_transferred: u64,
    ) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE sync_sessions
             SET files_transferred = ?2,
                 files_skipped = ?3,
                 files_failed = ?4,
                 bytes_transferred = ?5
             WHERE session_id = ?1",
            params![
                session_id,
                files_transferred as i64,
                files_skipped as i64,
                files_failed as i64,
                bytes_transferred as i64,
            ],
        )?;
        Ok(())
    }

    /// Finalizes a `sync_sessions` row with summary counters and terminal status.
    pub fn finish_session(
        &self,
        session_id: &str,
        files_transferred: usize,
        files_skipped: usize,
        files_failed: usize,
        bytes_transferred: u64,
        status: SessionStatus,
    ) -> CoreResult<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE sync_sessions
             SET completed_at = ?2,
                 files_transferred = ?3,
                 files_skipped = ?4,
                 files_failed = ?5,
                 bytes_transferred = ?6,
                 status = ?7
             WHERE session_id = ?1",
            params![
                session_id,
                now,
                files_transferred as i64,
                files_skipped as i64,
                files_failed as i64,
                bytes_transferred as i64,
                status.as_str(),
            ],
        )?;
        Ok(())
    }

    /// Fast-path delta triage: checks if `(device_udid, root_id, remote_path)` already has
    /// a `COMPLETED` record matching `file_size` and (when available) `remote_mtime`.
    pub fn is_fast_path_synced(
        &self,
        device_udid: &str,
        root_id: i64,
        remote_path: &str,
        file_size: u64,
        remote_mtime: Option<i64>,
    ) -> CoreResult<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let row: Option<(i64, Option<i64>)> = conn
            .query_row(
                "SELECT file_size, remote_mtime
                 FROM backed_up_assets
                 WHERE device_udid = ?1
                   AND root_id = ?2
                   AND remote_path = ?3
                   AND status = 'COMPLETED'
                 ORDER BY id DESC
                 LIMIT 1",
                params![device_udid, root_id, remote_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        let Some((db_size, db_mtime)) = row else {
            return Ok(false);
        };

        if db_size as u64 != file_size {
            return Ok(false);
        }

        match (remote_mtime, db_mtime) {
            (Some(rm), Some(dm)) => Ok(rm == dm),
            _ => Ok(true),
        }
    }

    /// Checks whether any `COMPLETED` asset under `root_id` already has this BLAKE3 digest.
    pub fn find_completed_by_hash(
        &self,
        root_id: i64,
        blake3_hash: &str,
    ) -> CoreResult<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let rel: Option<String> = conn
            .query_row(
                "SELECT relative_local_path
                 FROM backed_up_assets
                 WHERE root_id = ?1 AND blake3_hash = ?2 AND status = 'COMPLETED'
                 LIMIT 1",
                params![root_id, blake3_hash],
                |r| r.get(0),
            )
            .optional()?;
        Ok(rel)
    }

    /// Inserts or updates a backed-up asset record atomically.
    pub fn upsert_asset(&self, p: UpsertAssetParams<'_>) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO backed_up_assets (
                device_udid, root_id, session_id, remote_path, relative_local_path,
                transcoded_relative_path, blake3_hash, file_size, remote_mtime,
                captured_at, content_identifier, asset_type, status, error_message, retry_count
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                CASE WHEN ?13 = 'FAILED' THEN 1 ELSE 0 END
            )
            ON CONFLICT(device_udid, remote_path, blake3_hash) DO UPDATE SET
                root_id = excluded.root_id,
                session_id = excluded.session_id,
                relative_local_path = excluded.relative_local_path,
                transcoded_relative_path = excluded.transcoded_relative_path,
                file_size = excluded.file_size,
                remote_mtime = excluded.remote_mtime,
                captured_at = excluded.captured_at,
                content_identifier = excluded.content_identifier,
                synced_at = CURRENT_TIMESTAMP,
                asset_type = excluded.asset_type,
                status = excluded.status,
                error_message = excluded.error_message,
                retry_count = CASE
                    WHEN excluded.status = 'FAILED' THEN backed_up_assets.retry_count + 1
                    ELSE backed_up_assets.retry_count
                END",
            params![
                p.device_udid,
                p.root_id,
                p.session_id,
                p.remote_path,
                p.relative_local_path,
                p.transcoded_relative_path,
                p.blake3_hash,
                p.file_size as i64,
                p.remote_mtime,
                p.captured_at,
                p.content_identifier,
                p.asset_type.as_str(),
                p.status.as_str(),
                p.error_message,
            ],
        )?;
        Ok(())
    }

    /// Lists all `COMPLETED` assets under a given `root_id` for integrity auditing.
    pub fn list_completed_assets(&self, root_id: i64) -> CoreResult<Vec<BackedUpAsset>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, device_udid, root_id, session_id, remote_path,
                    relative_local_path, transcoded_relative_path, blake3_hash,
                    file_size, remote_mtime, captured_at, content_identifier,
                    asset_type, status, error_message, retry_count
             FROM backed_up_assets
             WHERE root_id = ?1 AND status = 'COMPLETED'
             ORDER BY id ASC",
        )?;

        let rows = stmt.query_map(params![root_id], |row| {
            let asset_type_str: String = row.get(12)?;
            let status_str: String = row.get(13)?;
            Ok(BackedUpAsset {
                id: row.get(0)?,
                device_udid: row.get(1)?,
                root_id: row.get(2)?,
                session_id: row.get(3)?,
                remote_path: row.get(4)?,
                relative_local_path: row.get(5)?,
                transcoded_relative_path: row.get(6)?,
                blake3_hash: row.get(7)?,
                file_size: row.get::<_, i64>(8)? as u64,
                remote_mtime: row.get(9)?,
                captured_at: row.get(10)?,
                content_identifier: row.get(11)?,
                asset_type: AssetType::from_str(&asset_type_str),
                status: AssetStatus::from_str(&status_str),
                error_message: row.get(14)?,
                retry_count: row.get(15)?,
            })
        })?;

        let mut assets = Vec::new();
        for item in rows {
            assets.push(item?);
        }
        Ok(assets)
    }

    /// Removes `COMPLETED` asset records matching `relative_local_path` under `root_id`
    /// so missing or corrupted local files are re-transferred on the next scan/sync.
    pub fn invalidate_assets_by_relative_paths(
        &self,
        root_id: i64,
        relative_paths: &[String],
    ) -> CoreResult<usize> {
        if relative_paths.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let mut deleted = 0usize;
        {
            let mut stmt = tx.prepare(
                "DELETE FROM backed_up_assets
                 WHERE root_id = ?1 AND relative_local_path = ?2 AND status = 'COMPLETED'",
            )?;
            for rel in relative_paths {
                deleted += stmt.execute(params![root_id, rel])?;
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    /// Returns recent sync sessions ordered newest first.
    pub fn list_recent_sessions(&self, limit: usize) -> CoreResult<Vec<SessionSummary>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT session_id, device_udid, transport_mode, platform, status,
                    started_at, completed_at, files_transferred, files_skipped,
                    files_failed, bytes_transferred
             FROM sync_sessions
             ORDER BY started_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let platform_str: String = r.get(3)?;
            Ok(SessionSummary {
                session_id: r.get(0)?,
                device_udid: r.get(1)?,
                transport_mode: r.get(2)?,
                platform: DevicePlatform::from_str(&platform_str),
                status: r.get(4)?,
                started_at: r.get(5)?,
                completed_at: r.get(6)?,
                files_transferred: r.get(7)?,
                files_skipped: r.get(8)?,
                files_failed: r.get(9)?,
                bytes_transferred: r.get(10)?,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Computes deduplication savings and storage breakdowns by device, capture year, and type.
    pub fn compute_storage_analytics(&self, root_id: i64) -> CoreResult<StorageAnalyticsSummary> {
        use std::collections::{BTreeMap, HashSet};
        let assets = self.list_completed_assets(root_id)?;
        let mut seen_local_paths = HashSet::new();
        let mut total_stored_bytes = 0u64;
        let mut deduped_files = 0usize;
        let mut deduped_bytes_saved = 0u64;

        let mut by_device: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        let mut by_year: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        let mut by_type: BTreeMap<String, (usize, u64)> = BTreeMap::new();

        for asset in &assets {
            let is_unique = seen_local_paths.insert(asset.relative_local_path.clone());
            if is_unique {
                total_stored_bytes = total_stored_bytes.saturating_add(asset.file_size);
                let year = asset
                    .captured_at
                    .as_deref()
                    .and_then(|s| s.get(0..4))
                    .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
                    .unwrap_or("Unknown")
                    .to_string();
                let y_entry = by_year.entry(year).or_insert((0, 0));
                y_entry.0 += 1;
                y_entry.1 = y_entry.1.saturating_add(asset.file_size);

                let t_entry = by_type
                    .entry(asset.asset_type.as_str().to_string())
                    .or_insert((0, 0));
                t_entry.0 += 1;
                t_entry.1 = t_entry.1.saturating_add(asset.file_size);
            } else {
                deduped_files += 1;
                deduped_bytes_saved = deduped_bytes_saved.saturating_add(asset.file_size);
            }

            let d_entry = by_device.entry(asset.device_udid.clone()).or_insert((0, 0));
            d_entry.0 += 1;
            d_entry.1 = d_entry.1.saturating_add(asset.file_size);
        }

        let to_sorted = |map: BTreeMap<String, (usize, u64)>| -> Vec<BucketStorageStat> {
            let mut v: Vec<BucketStorageStat> = map
                .into_iter()
                .map(|(key, (files, bytes))| BucketStorageStat { key, files, bytes })
                .collect();
            v.sort_by(|a, b| b.bytes.cmp(&a.bytes));
            v
        };

        Ok(StorageAnalyticsSummary {
            total_asset_rows: assets.len(),
            unique_stored_files: seen_local_paths.len(),
            total_stored_bytes,
            deduped_files,
            deduped_bytes_saved,
            by_device: to_sorted(by_device),
            by_year: to_sorted(by_year),
            by_type: to_sorted(by_type),
        })
    }

    /// Aggregates verified-on-disk scope so users know which capture range is safe to clear on phones.
    pub fn compute_safe_to_clear_summary(
        &self,
        root_id: i64,
        integrity_clean: bool,
    ) -> CoreResult<SafeToClearSummary> {
        use std::collections::{BTreeMap, HashSet};
        let assets = self.list_completed_assets(root_id)?;
        let mut seen_paths = HashSet::new();
        let mut verified_bytes = 0u64;
        let mut earliest: Option<String> = None;
        let mut latest: Option<String> = None;
        let mut by_device: BTreeMap<String, (usize, u64)> = BTreeMap::new();

        for asset in &assets {
            if seen_paths.insert(asset.relative_local_path.clone()) {
                verified_bytes = verified_bytes.saturating_add(asset.file_size);
            }
            if let Some(date_prefix) = asset.captured_at.as_deref().and_then(|s| s.get(0..10)) {
                earliest = Some(match earliest {
                    Some(prev) if prev.as_str() <= date_prefix => prev,
                    _ => date_prefix.to_string(),
                });
                latest = Some(match latest {
                    Some(prev) if prev.as_str() >= date_prefix => prev,
                    _ => date_prefix.to_string(),
                });
            }
            let d = by_device.entry(asset.device_udid.clone()).or_insert((0, 0));
            d.0 += 1;
            d.1 = d.1.saturating_add(asset.file_size);
        }

        let mut dev_vec: Vec<BucketStorageStat> = by_device
            .into_iter()
            .map(|(key, (files, bytes))| BucketStorageStat { key, files, bytes })
            .collect();
        dev_vec.sort_by(|a, b| b.bytes.cmp(&a.bytes));

        Ok(SafeToClearSummary {
            verified_files: seen_paths.len(),
            verified_bytes,
            earliest_captured_date: earliest,
            latest_captured_date: latest,
            integrity_clean,
            by_device: dev_vec,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_allows_same_remote_path_with_different_hash_after_device_reset() {
        let db = Database::open_in_memory().unwrap();
        let root = db
            .ensure_backup_root("default", Path::new("D:/Photos"), "YYYY/MM - Month/DD")
            .unwrap();
        db.start_session("s1", "udid-1", root.root_id, TransportMode::Mock)
            .unwrap();
        db.upsert_asset(UpsertAssetParams {
            device_udid: "udid-1",
            root_id: root.root_id,
            session_id: "s1",
            remote_path: "/DCIM/100APPLE/IMG_0001.HEIC",
            relative_local_path: "2024/04 - April/18/IMG_0001.HEIC",
            transcoded_relative_path: None,
            blake3_hash: "hash_old_photo",
            file_size: 1234,
            remote_mtime: Some(1000),
            captured_at: Some("2024-04-18T10:00:00Z"),
            content_identifier: None,
            asset_type: AssetType::Photo,
            status: AssetStatus::Completed,
            error_message: None,
        })
        .unwrap();

        // Simulate DCIM counter reset: new photo takes the same remote_path with a new hash.
        db.upsert_asset(UpsertAssetParams {
            device_udid: "udid-1",
            root_id: root.root_id,
            session_id: "s1",
            remote_path: "/DCIM/100APPLE/IMG_0001.HEIC",
            relative_local_path: "2025/01 - January/02/IMG_0001.HEIC",
            transcoded_relative_path: None,
            blake3_hash: "hash_new_photo",
            file_size: 2048,
            remote_mtime: Some(2000),
            captured_at: Some("2025-01-02T12:00:00Z"),
            content_identifier: None,
            asset_type: AssetType::Photo,
            status: AssetStatus::Completed,
            error_message: None,
        })
        .unwrap();

        let assets = db.list_completed_assets(root.root_id).unwrap();
        assert_eq!(assets.len(), 2);
        assert!(db
            .is_fast_path_synced(
                "udid-1",
                root.root_id,
                "/DCIM/100APPLE/IMG_0001.HEIC",
                2048,
                Some(2000),
            )
            .unwrap());
    }

    #[test]
    fn invalidate_assets_allows_targeted_resync() {
        let dir = tempfile::TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("test.db")).unwrap();
        let root = db
            .ensure_backup_root("default", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();
        db.start_session("s1", "udid-1", root.root_id, TransportMode::Usb)
            .unwrap();

        db.upsert_asset(UpsertAssetParams {
            device_udid: "udid-1",
            root_id: root.root_id,
            session_id: "s1",
            remote_path: "/DCIM/100APPLE/IMG_0001.HEIC",
            relative_local_path: "2025/01 - January/02/IMG_0001.HEIC",
            transcoded_relative_path: None,
            blake3_hash: "hash_broken",
            file_size: 2048,
            remote_mtime: Some(2000),
            captured_at: Some("2025-01-02T12:00:00Z"),
            content_identifier: None,
            asset_type: AssetType::Photo,
            status: AssetStatus::Completed,
            error_message: None,
        })
        .unwrap();

        let removed = db
            .invalidate_assets_by_relative_paths(
                root.root_id,
                &["2025/01 - January/02/IMG_0001.HEIC".to_string()],
            )
            .unwrap();
        assert_eq!(removed, 1);
        assert!(!db
            .is_fast_path_synced(
                "udid-1",
                root.root_id,
                "/DCIM/100APPLE/IMG_0001.HEIC",
                2048,
                Some(2000),
            )
            .unwrap());
    }

    #[test]
    fn v1_database_upgrades_cleanly_to_v2_with_platform_column() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("v1_legacy.db");
        {
            let legacy = Connection::open(&db_path).unwrap();
            legacy
                .execute_batch(
                    "CREATE TABLE backup_roots (
                        root_id INTEGER PRIMARY KEY AUTOINCREMENT,
                        label TEXT NOT NULL,
                        base_path TEXT NOT NULL UNIQUE,
                        folder_pattern TEXT NOT NULL DEFAULT 'YYYY/MM - Month/DD',
                        created_at DATETIME DEFAULT CURRENT_TIMESTAMP
                    );
                    CREATE TABLE sync_sessions (
                        session_id TEXT PRIMARY KEY,
                        device_udid TEXT NOT NULL,
                        root_id INTEGER NOT NULL REFERENCES backup_roots(root_id),
                        transport_mode TEXT NOT NULL,
                        started_at DATETIME NOT NULL,
                        completed_at DATETIME NULL,
                        files_transferred INTEGER DEFAULT 0,
                        files_skipped INTEGER DEFAULT 0,
                        files_failed INTEGER DEFAULT 0,
                        bytes_transferred INTEGER DEFAULT 0,
                        status TEXT NOT NULL
                    );
                    INSERT INTO backup_roots (root_id, label, base_path) VALUES (1, 'default', 'D:/Photos');
                    INSERT INTO sync_sessions (session_id, device_udid, root_id, transport_mode, started_at, status)
                    VALUES ('legacy-usb', 'iphone-1', 1, 'USB', '2025-01-01T00:00:00Z', 'COMPLETED');",
                )
                .unwrap();
        }

        let upgraded = Database::open(&db_path).unwrap();
        let sessions = upgraded.list_recent_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "legacy-usb");
        assert_eq!(sessions[0].platform, DevicePlatform::Ios);

        upgraded
            .start_session_with_platform(
                "android-mtp-1",
                "pixel-9",
                1,
                TransportMode::AndroidMtp,
                DevicePlatform::Android,
            )
            .unwrap();
        let sessions_after = upgraded.list_recent_sessions(10).unwrap();
        assert_eq!(sessions_after.len(), 2);
        assert_eq!(sessions_after[0].platform, DevicePlatform::Android);
    }

    #[test]
    fn analytics_tracks_storage_by_year_device_and_dedupe_savings() {
        let db = Database::open_in_memory().unwrap();
        let root = db
            .ensure_backup_root("default", Path::new("D:/Photos"), "YYYY/MM - Month/DD")
            .unwrap();
        db.start_session("s1", "iphone-1", root.root_id, TransportMode::Usb)
            .unwrap();
        db.upsert_asset(UpsertAssetParams {
            device_udid: "iphone-1",
            root_id: root.root_id,
            session_id: "s1",
            remote_path: "/DCIM/100APPLE/IMG_1.HEIC",
            relative_local_path: "2025/01 - January/01/IMG_1.HEIC",
            transcoded_relative_path: None,
            blake3_hash: "samehash",
            file_size: 4000,
            remote_mtime: Some(100),
            captured_at: Some("2025-01-01T10:00:00Z"),
            content_identifier: None,
            asset_type: AssetType::Photo,
            status: AssetStatus::Completed,
            error_message: None,
        })
        .unwrap();
        // Second phone has identical hash mapped to same relative_local_path
        db.upsert_asset(UpsertAssetParams {
            device_udid: "pixel-1",
            root_id: root.root_id,
            session_id: "s1",
            remote_path: "/DCIM/Camera/PXL_1.jpg",
            relative_local_path: "2025/01 - January/01/IMG_1.HEIC",
            transcoded_relative_path: None,
            blake3_hash: "samehash",
            file_size: 4000,
            remote_mtime: Some(100),
            captured_at: Some("2025-01-01T10:00:00Z"),
            content_identifier: None,
            asset_type: AssetType::Photo,
            status: AssetStatus::Completed,
            error_message: None,
        })
        .unwrap();

        let stats = db.compute_storage_analytics(root.root_id).unwrap();
        assert_eq!(stats.total_asset_rows, 2);
        assert_eq!(stats.unique_stored_files, 1);
        assert_eq!(stats.total_stored_bytes, 4000);
        assert_eq!(stats.deduped_files, 1);
        assert_eq!(stats.deduped_bytes_saved, 4000);
        assert_eq!(stats.by_year[0].key, "2025");
        assert_eq!(stats.by_device.len(), 2);
    }
}
