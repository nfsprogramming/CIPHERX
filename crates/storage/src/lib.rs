use cipherx_core::error::CipherxError;
use std::path::PathBuf;

pub const DATABASE_FILE_NAME: &str = "cipherx.db";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatabaseStatus {
    Missing,
    Exists { schema_version: i64 },
    Error(String),
}

pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Baseline migration creating the meta table, plus the Phase 5 installation
/// state schema (§33, §34).
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_create_meta",
        sql: r#"
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
        "#,
    },
    Migration {
        version: 2,
        name: "0002_create_installed_tools",
        // Written ONLY after binary verification passes (§17). Rows reference
        // the registry by stable tool ID; registry metadata is not duplicated.
        sql: r#"
            CREATE TABLE IF NOT EXISTS installed_tools (
                tool_id TEXT PRIMARY KEY,
                version TEXT,
                source TEXT,
                method TEXT NOT NULL,
                binary TEXT,
                architecture TEXT,
                installed_at INTEGER NOT NULL,
                verified_at INTEGER,
                status TEXT NOT NULL,
                registry_version TEXT,
                checksum TEXT
            );
        "#,
    },
    Migration {
        version: 3,
        name: "0003_create_installation_history",
        // Every attempt is recorded, successful or not (§34).
        sql: r#"
            CREATE TABLE IF NOT EXISTS installation_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                installation_id TEXT NOT NULL,
                tool_id TEXT NOT NULL,
                requested_version TEXT,
                method TEXT NOT NULL,
                started_at INTEGER NOT NULL,
                completed_at INTEGER,
                status TEXT NOT NULL,
                error_code TEXT,
                error_message TEXT
            );
        "#,
    },
    Migration {
        version: 4,
        name: "0004_create_execution_history",
        // Record tool executions (Phase 6).
        sql: r#"
            CREATE TABLE IF NOT EXISTS execution_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tool_id TEXT NOT NULL,
                started_at INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                exit_status INTEGER
            );
        "#,
    },
    Migration {
        version: 5,
        name: "0005_add_execution_fields",
        // Phase 6: add execution_id, status, signal, working_directory, canonical_path
        sql: r#"
            ALTER TABLE execution_history ADD COLUMN execution_id TEXT NOT NULL DEFAULT '';
            ALTER TABLE execution_history ADD COLUMN status TEXT NOT NULL DEFAULT 'SUCCESS';
            ALTER TABLE execution_history ADD COLUMN signal INTEGER;
            ALTER TABLE execution_history ADD COLUMN working_directory TEXT;
            ALTER TABLE execution_history ADD COLUMN canonical_path TEXT;
        "#,
    },
];

/// A recorded, verified installation (Phase 5 §32-§33). Rows are written only
/// after binary verification passes.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledTool {
    pub tool_id: String,
    pub version: Option<String>,
    pub source: Option<String>,
    pub method: String,
    pub binary: Option<String>,
    pub architecture: Option<String>,
    pub installed_at: i64,
    pub verified_at: Option<i64>,
    pub status: String,
    pub registry_version: Option<String>,
    pub checksum: Option<String>,
}

/// A single installation attempt, successful or not (Phase 5 §34).
#[derive(Debug, Clone, PartialEq)]
pub struct InstallationHistoryRow {
    pub id: i64,
    pub installation_id: String,
    pub tool_id: String,
    pub requested_version: Option<String>,
    pub method: String,
    pub started_at: i64,
    pub completed_at: Option<i64>,
    pub status: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

/// A recorded tool execution (Phase 6).
#[derive(Debug, Clone, PartialEq)]
pub struct ExecutionHistoryRow {
    pub id: i64,
    pub execution_id: String,
    pub tool_id: String,
    pub started_at: i64,
    pub duration_ms: i64,
    pub exit_status: Option<i32>,
    pub signal: Option<i32>,
    pub status: String,
    pub working_directory: Option<String>,
    pub canonical_path: Option<String>,
}

/// Database storage backend.
pub struct SqliteStorage {
    conn: rusqlite::Connection,
}

impl SqliteStorage {
    /// Opens the database and applies migrations.
    pub fn open(path: &PathBuf) -> Result<Self, CipherxError> {
        let conn = rusqlite::Connection::open(path)
            .map_err(|e| CipherxError::storage_with_source("Failed to open database", e))?;

        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| CipherxError::storage_with_source("Failed to enable foreign keys", e))?;

        let mut storage = Self { conn };
        storage.migrate()?;
        Ok(storage)
    }

    /// Opens the database read-only (fails if missing).
    pub fn open_read_only(path: &PathBuf) -> Result<Self, CipherxError> {
        use rusqlite::OpenFlags;
        let conn = rusqlite::Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| {
                CipherxError::storage_with_source("Failed to open database read-only", e)
            })?;
        Ok(Self { conn })
    }

    /// Returns the current schema version (PRAGMA user_version).
    pub fn schema_version(&self) -> Result<i64, CipherxError> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| CipherxError::storage_with_source("Failed to read schema version", e))?;
        Ok(version)
    }

    /// Applies pending migrations.
    fn migrate(&mut self) -> Result<(), CipherxError> {
        let current = self.schema_version()?;
        let tx = self
            .conn
            .transaction()
            .map_err(|e| CipherxError::storage_with_source("Failed to start transaction", e))?;

        for migration in MIGRATIONS {
            if migration.version > current {
                tx.execute_batch(migration.sql).map_err(|e| {
                    CipherxError::storage_with_source(
                        format!("Failed to apply migration {}", migration.name),
                        e,
                    )
                })?;
            }
        }

        // Update schema version to latest
        let latest_version = MIGRATIONS.last().map(|m| m.version).unwrap_or(0);
        if latest_version > current {
            tx.pragma_update(None, "user_version", latest_version)
                .map_err(|e| {
                    CipherxError::storage_with_source("Failed to update schema version", e)
                })?;
        }

        tx.commit().map_err(|e| {
            CipherxError::storage_with_source("Failed to commit migration transaction", e)
        })?;

        Ok(())
    }

    /// Gets a value from the meta table.
    pub fn meta_get(&self, key: &str) -> Result<Option<String>, CipherxError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM meta WHERE key = ?")
            .map_err(|e| CipherxError::storage_with_source("Failed to prepare meta_get", e))?;
        let result = stmt.query_row([key], |row| row.get(0));
        match result {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(CipherxError::storage_with_source(
                "Failed to execute meta_get",
                e,
            )),
        }
    }

    /// Sets a value in the meta table.
    pub fn meta_set(&self, key: &str, value: &str) -> Result<(), CipherxError> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
                [key, value],
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to execute meta_set", e))?;
        Ok(())
    }

    pub fn record_installed(&self, tool: &InstalledTool) -> Result<(), CipherxError> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO installed_tools \
                 (tool_id, version, source, method, binary, architecture, installed_at, \
                  verified_at, status, registry_version, checksum) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                rusqlite::params![
                    tool.tool_id,
                    tool.version,
                    tool.source,
                    tool.method,
                    tool.binary,
                    tool.architecture,
                    tool.installed_at,
                    tool.verified_at,
                    tool.status,
                    tool.registry_version,
                    tool.checksum,
                ],
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to record installation", e))?;
        Ok(())
    }

    pub fn get_installed(&self, tool_id: &str) -> Result<Option<InstalledTool>, CipherxError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT tool_id, version, source, method, binary, architecture, installed_at, \
                 verified_at, status, registry_version, checksum \
                 FROM installed_tools WHERE tool_id = ?1",
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to query installed tool", e))?;
        let mut rows = stmt
            .query_map([tool_id], |row| {
                Ok(InstalledTool {
                    tool_id: row.get(0)?,
                    version: row.get(1)?,
                    source: row.get(2)?,
                    method: row.get(3)?,
                    binary: row.get(4)?,
                    architecture: row.get(5)?,
                    installed_at: row.get(6)?,
                    verified_at: row.get(7)?,
                    status: row.get(8)?,
                    registry_version: row.get(9)?,
                    checksum: row.get(10)?,
                })
            })
            .map_err(|e| CipherxError::storage_with_source("Failed to query installed tool", e))?;
        match rows.next() {
            Some(row) => row
                .map(Some)
                .map_err(|e| CipherxError::storage_with_source("Failed to read installed tool", e)),
            None => Ok(None),
        }
    }

    pub fn list_installed(&self) -> Result<Vec<InstalledTool>, CipherxError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT tool_id, version, source, method, binary, architecture, installed_at, \
                 verified_at, status, registry_version, checksum \
                 FROM installed_tools ORDER BY tool_id",
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to list installed tools", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(InstalledTool {
                    tool_id: row.get(0)?,
                    version: row.get(1)?,
                    source: row.get(2)?,
                    method: row.get(3)?,
                    binary: row.get(4)?,
                    architecture: row.get(5)?,
                    installed_at: row.get(6)?,
                    verified_at: row.get(7)?,
                    status: row.get(8)?,
                    registry_version: row.get(9)?,
                    checksum: row.get(10)?,
                })
            })
            .map_err(|e| CipherxError::storage_with_source("Failed to list installed tools", e))?;
        rows.collect::<Result<Vec<InstalledTool>, rusqlite::Error>>()
            .map_err(|e| CipherxError::storage_with_source("Failed to read installed tools", e))
    }

    pub fn remove_installed(&self, tool_id: &str) -> Result<(), CipherxError> {
        self.conn
            .execute("DELETE FROM installed_tools WHERE tool_id = ?1", [tool_id])
            .map_err(|e| {
                CipherxError::storage_with_source("Failed to remove installation record", e)
            })?;
        Ok(())
    }

    pub fn count_installed(&self) -> Result<i64, CipherxError> {
        self.conn
            .query_row("SELECT COUNT(*) FROM installed_tools", [], |row| row.get(0))
            .map_err(|e| CipherxError::storage_with_source("Failed to count installed tools", e))
    }

    // ----------------------------------------------- installation history --

    /// Records the start of an installation attempt; returns the history row id.
    pub fn history_start(
        &self,
        installation_id: &str,
        tool_id: &str,
        requested_version: Option<&str>,
        method: &str,
        started_at: i64,
    ) -> Result<i64, CipherxError> {
        self.conn
            .execute(
                "INSERT INTO installation_history \
                 (installation_id, tool_id, requested_version, method, started_at, status) \
                 VALUES (?1, ?2, ?3, ?4, ?5, 'running')",
                rusqlite::params![
                    installation_id,
                    tool_id,
                    requested_version,
                    method,
                    started_at
                ],
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to record history start", e))?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Finalizes a history row with a terminal status (§18).
    pub fn history_finish(
        &self,
        row_id: i64,
        status: &str,
        completed_at: i64,
        error_code: Option<&str>,
        error_message: Option<&str>,
    ) -> Result<(), CipherxError> {
        self.conn
            .execute(
                "UPDATE installation_history \
                 SET status = ?2, completed_at = ?3, error_code = ?4, error_message = ?5 \
                 WHERE id = ?1",
                rusqlite::params![row_id, status, completed_at, error_code, error_message],
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to record history finish", e))?;
        Ok(())
    }

    /// Records a tool execution (Phase 6).
    pub fn record_execution(&self, row: &ExecutionHistoryRow) -> Result<(), CipherxError> {
        self.conn
            .execute(
                "INSERT INTO execution_history \
                 (tool_id, started_at, duration_ms, exit_status, execution_id, status, signal, working_directory, canonical_path) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                rusqlite::params![
                    row.tool_id,
                    row.started_at,
                    row.duration_ms,
                    row.exit_status,
                    row.execution_id,
                    row.status,
                    row.signal,
                    row.working_directory,
                    row.canonical_path,
                ],
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to record execution", e))?;
        Ok(())
    }

    /// Lists recorded executions, oldest first (Phase 6 §25). Rows contain
    /// metadata only — never arguments, stdin, or tool output.
    pub fn list_executions(&self) -> Result<Vec<ExecutionHistoryRow>, CipherxError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, execution_id, tool_id, started_at, duration_ms, exit_status, \
                 signal, status, working_directory, canonical_path \
                 FROM execution_history ORDER BY id",
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to query executions", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ExecutionHistoryRow {
                    id: row.get(0)?,
                    execution_id: row.get(1)?,
                    tool_id: row.get(2)?,
                    started_at: row.get(3)?,
                    duration_ms: row.get(4)?,
                    exit_status: row.get(5)?,
                    signal: row.get(6)?,
                    status: row.get(7)?,
                    working_directory: row.get(8)?,
                    canonical_path: row.get(9)?,
                })
            })
            .map_err(|e| CipherxError::storage_with_source("Failed to query executions", e))?;
        rows.collect::<Result<Vec<ExecutionHistoryRow>, rusqlite::Error>>()
            .map_err(|e| CipherxError::storage_with_source("Failed to read executions", e))
    }

    /// Lists the most recent executions, newest first (Phase 7 §36, §37).
    pub fn recent_executions(
        &self,
        limit: usize,
    ) -> Result<Vec<ExecutionHistoryRow>, CipherxError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, execution_id, tool_id, started_at, duration_ms, exit_status, \
                 signal, status, working_directory, canonical_path \
                 FROM execution_history ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| CipherxError::storage_with_source("Failed to query executions", e))?;
        let rows = stmt
            .query_map([limit as i64], |row| {
                Ok(ExecutionHistoryRow {
                    id: row.get(0)?,
                    execution_id: row.get(1)?,
                    tool_id: row.get(2)?,
                    started_at: row.get(3)?,
                    duration_ms: row.get(4)?,
                    exit_status: row.get(5)?,
                    signal: row.get(6)?,
                    status: row.get(7)?,
                    working_directory: row.get(8)?,
                    canonical_path: row.get(9)?,
                })
            })
            .map_err(|e| CipherxError::storage_with_source("Failed to query executions", e))?;
        rows.collect::<Result<Vec<ExecutionHistoryRow>, rusqlite::Error>>()
            .map_err(|e| CipherxError::storage_with_source("Failed to read executions", e))
    }

    /// Clears execution history only. Installed tools and installation
    /// records are untouched (Phase 7 §85).
    pub fn clear_executions(&self) -> Result<usize, CipherxError> {
        self.conn
            .execute("DELETE FROM execution_history", [])
            .map_err(|e| CipherxError::storage_with_source("Failed to clear executions", e))
    }

    /// Lists the most recent installation attempts, newest first (Phase 7 §6).
    pub fn recent_installation_history(
        &self,
        limit: usize,
    ) -> Result<Vec<InstallationHistoryRow>, CipherxError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, installation_id, tool_id, requested_version, method, started_at, \
                 completed_at, status, error_code, error_message \
                 FROM installation_history ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| {
                CipherxError::storage_with_source("Failed to query installation history", e)
            })?;
        let rows = stmt
            .query_map([limit as i64], |row| {
                Ok(InstallationHistoryRow {
                    id: row.get(0)?,
                    installation_id: row.get(1)?,
                    tool_id: row.get(2)?,
                    requested_version: row.get(3)?,
                    method: row.get(4)?,
                    started_at: row.get(5)?,
                    completed_at: row.get(6)?,
                    status: row.get(7)?,
                    error_code: row.get(8)?,
                    error_message: row.get(9)?,
                })
            })
            .map_err(|e| {
                CipherxError::storage_with_source("Failed to query installation history", e)
            })?;
        rows.collect::<Result<Vec<InstallationHistoryRow>, rusqlite::Error>>()
            .map_err(|e| {
                CipherxError::storage_with_source("Failed to read installation history", e)
            })
    }
}

/// Probes database status without creating it.
pub fn probe_database(path: &PathBuf) -> DatabaseStatus {
    if !path.exists() {
        return DatabaseStatus::Missing;
    }

    use rusqlite::OpenFlags;
    let conn = match rusqlite::Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(c) => c,
        Err(e) => return DatabaseStatus::Error(e.to_string()),
    };

    match conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)) {
        Ok(version) => DatabaseStatus::Exists {
            schema_version: version,
        },
        Err(e) => DatabaseStatus::Error(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_storage_open_and_migrate() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);

        let storage = SqliteStorage::open(&db_path).unwrap();
        let version = storage.schema_version().unwrap();
        // Phase 5 added the installation-state migrations (v2, v3).
        assert_eq!(version, MIGRATIONS.last().unwrap().version);

        // Second open should not re-apply migrations
        let storage2 = SqliteStorage::open(&db_path).unwrap();
        assert_eq!(storage2.schema_version().unwrap(), version);
    }

    #[test]
    fn test_meta_get_set() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);
        let storage = SqliteStorage::open(&db_path).unwrap();

        assert!(storage.meta_get("test_key").unwrap().is_none());
        storage.meta_set("test_key", "test_value").unwrap();
        assert_eq!(
            storage.meta_get("test_key").unwrap(),
            Some("test_value".to_string())
        );
    }

    #[test]
    fn test_probe_missing() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("nonexistent.db");
        assert!(matches!(probe_database(&db_path), DatabaseStatus::Missing));
    }

    #[test]
    fn test_probe_exists() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);
        let _ = SqliteStorage::open(&db_path).unwrap();
        let latest = MIGRATIONS.last().unwrap().version;
        assert!(matches!(
            probe_database(&db_path),
            DatabaseStatus::Exists { schema_version } if schema_version == latest
        ));
    }

    #[test]
    fn test_installed_tool_lifecycle() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);
        let storage = SqliteStorage::open(&db_path).unwrap();

        assert!(storage.get_installed("nmap").unwrap().is_none());
        assert_eq!(storage.count_installed().unwrap(), 0);

        let record = InstalledTool {
            tool_id: "nmap".to_string(),
            version: Some("7.94".to_string()),
            source: Some("termux-packages".to_string()),
            method: "termux-package".to_string(),
            binary: Some("nmap".to_string()),
            architecture: Some("aarch64".to_string()),
            installed_at: 1_700_000_000,
            verified_at: Some(1_700_000_005),
            status: "verified".to_string(),
            registry_version: Some("0.3.0".to_string()),
            checksum: None,
        };
        storage.record_installed(&record).unwrap();
        assert_eq!(storage.count_installed().unwrap(), 1);

        let loaded = storage.get_installed("nmap").unwrap().unwrap();
        assert_eq!(loaded, record);

        assert_eq!(storage.list_installed().unwrap().len(), 1);

        storage.remove_installed("nmap").unwrap();
        assert!(storage.get_installed("nmap").unwrap().is_none());
        assert_eq!(storage.count_installed().unwrap(), 0);
    }

    #[test]
    fn test_installation_history_lifecycle() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);
        let storage = SqliteStorage::open(&db_path).unwrap();

        let row_id = storage
            .history_start(
                "install_nmap_123",
                "nmap",
                Some("repository-managed"),
                "termux-package",
                1_700_000_000,
            )
            .unwrap();
        storage
            .history_finish(row_id, "success", 1_700_000_030, None, None)
            .unwrap();

        let row_id2 = storage
            .history_start(
                "install_jadx_456",
                "jadx",
                None,
                "termux-package",
                1_700_000_100,
            )
            .unwrap();
        storage
            .history_finish(
                row_id2,
                "failed",
                1_700_000_105,
                Some("INSTALLATION_ERROR"),
                Some("pkg failed"),
            )
            .unwrap();
    }

    #[test]
    fn test_execution_history_roundtrip() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);
        let storage = SqliteStorage::open(&db_path).unwrap();

        assert!(storage.list_executions().unwrap().is_empty());

        let row = ExecutionHistoryRow {
            id: 0,
            execution_id: "exec_0190abcd".to_string(),
            tool_id: "nmap".to_string(),
            started_at: 1_700_000_000,
            duration_ms: 1_234,
            exit_status: Some(0),
            signal: None,
            status: "SUCCESS".to_string(),
            working_directory: Some("/home/user".to_string()),
            canonical_path: Some("/data/data/com.termux/files/usr/bin/nmap".to_string()),
        };
        storage.record_execution(&row).unwrap();

        let failed = ExecutionHistoryRow {
            exit_status: None,
            signal: Some(2),
            status: "INTERRUPTED".to_string(),
            duration_ms: 5_000,
            ..row.clone()
        };
        storage.record_execution(&failed).unwrap();

        let executions = storage.list_executions().unwrap();
        assert_eq!(executions.len(), 2);
        assert_eq!(executions[0].tool_id, "nmap");
        assert_eq!(executions[0].status, "SUCCESS");
        assert_eq!(executions[0].exit_status, Some(0));
        assert_eq!(executions[1].status, "INTERRUPTED");
        assert_eq!(executions[1].signal, Some(2));
    }

    #[test]
    fn test_recent_executions_and_clear() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DATABASE_FILE_NAME);
        let storage = SqliteStorage::open(&db_path).unwrap();

        let base = ExecutionHistoryRow {
            id: 0,
            execution_id: "exec_a".to_string(),
            tool_id: "nmap".to_string(),
            started_at: 1,
            duration_ms: 10,
            exit_status: Some(0),
            signal: None,
            status: "SUCCESS".to_string(),
            working_directory: None,
            canonical_path: None,
        };
        storage.record_execution(&base).unwrap();
        storage
            .record_execution(&ExecutionHistoryRow {
                execution_id: "exec_b".to_string(),
                tool_id: "ffuf".to_string(),
                started_at: 2,
                ..base.clone()
            })
            .unwrap();
        storage
            .record_execution(&ExecutionHistoryRow {
                execution_id: "exec_c".to_string(),
                tool_id: "jadx".to_string(),
                started_at: 3,
                ..base.clone()
            })
            .unwrap();

        let recent = storage.recent_executions(2).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].tool_id, "jadx", "newest first");
        assert_eq!(recent[1].tool_id, "ffuf");

        let cleared = storage.clear_executions().unwrap();
        assert_eq!(cleared, 3);
        assert!(storage.list_executions().unwrap().is_empty());

        // Clearing history must not touch installation records (§85).
        assert_eq!(storage.count_installed().unwrap(), 0);
    }
}
