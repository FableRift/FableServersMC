//! SQLite persistence layer.
//!
//! All of Fable's own metadata — servers, installed content, scheduled tasks and
//! backup records — lives in a single SQLite database (`<app data>/fable.db`).
//! JSON files that Minecraft itself requires (`whitelist.json`, `ops.json`,
//! `server.properties`, `.mrpack` manifests, …) are still handled as game files.

use crate::content::{ContentEntry, Manifest};
use crate::models::{BackupInfo, ModpackRef, ServerConfig, TaskDef};
use crate::state::AppState;
use crate::util::sanitize_server_id;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;

CREATE TABLE IF NOT EXISTS servers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    loader TEXT NOT NULL,
    loader_version TEXT,
    mc_version TEXT NOT NULL,
    java_path TEXT NOT NULL DEFAULT 'java',
    java_major INTEGER,
    memory_min_mb INTEGER NOT NULL DEFAULT 1024,
    memory_max_mb INTEGER NOT NULL DEFAULT 2048,
    port INTEGER NOT NULL,
    eula_accepted INTEGER NOT NULL DEFAULT 0,
    jvm_args TEXT NOT NULL DEFAULT '',
    jar_file TEXT NOT NULL DEFAULT 'server.jar',
    launch_kind TEXT NOT NULL DEFAULT 'jar',
    modpack_project_id TEXT,
    modpack_version_id TEXT,
    modpack_title TEXT,
    modpack_version_number TEXT,
    modpack_icon_url TEXT,
    created_at TEXT NOT NULL,
    last_started_at TEXT,
    auto_start INTEGER NOT NULL DEFAULT 0,
    auto_restart INTEGER NOT NULL DEFAULT 0,
    auto_restart_delay_secs INTEGER NOT NULL DEFAULT 10,
    notes TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_servers_created ON servers(created_at DESC);

CREATE TABLE IF NOT EXISTS content_entries (
    server_id TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL,
    version_id TEXT NOT NULL,
    project_type TEXT NOT NULL,
    title TEXT NOT NULL,
    filename TEXT NOT NULL,
    rel_path TEXT NOT NULL,
    version_number TEXT NOT NULL,
    installed_at TEXT NOT NULL,
    icon_url TEXT,
    PRIMARY KEY (server_id, rel_path)
);
CREATE INDEX IF NOT EXISTS idx_content_server ON content_entries(server_id);

CREATE TABLE IF NOT EXISTS tasks (
    server_id TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    action TEXT NOT NULL,
    value TEXT NOT NULL DEFAULT '',
    schedule TEXT NOT NULL,
    interval_minutes INTEGER NOT NULL DEFAULT 360,
    "time" TEXT NOT NULL DEFAULT '04:00',
    enabled INTEGER NOT NULL DEFAULT 1,
    next_run INTEGER NOT NULL DEFAULT 0,
    last_run INTEGER,
    last_result TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (server_id, id)
);
CREATE INDEX IF NOT EXISTS idx_tasks_server ON tasks(server_id, sort_order);

CREATE TABLE IF NOT EXISTS backups (
    server_id TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    filename TEXT NOT NULL,
    size INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    entries INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (server_id, id)
);
CREATE INDEX IF NOT EXISTS idx_backups_server ON backups(server_id, created_at DESC);

CREATE TABLE IF NOT EXISTS backup_includes (
    server_id TEXT NOT NULL,
    backup_id TEXT NOT NULL,
    item TEXT NOT NULL,
    PRIMARY KEY (server_id, backup_id, item),
    FOREIGN KEY (server_id, backup_id) REFERENCES backups(server_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS app_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT OR IGNORE INTO app_meta(key, value) VALUES ('schema_version', '2');
PRAGMA user_version = 2;

-- Fable Cloud (shared workspaces + forced sync) -------------------------
CREATE TABLE IF NOT EXISTS cloud_account (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    api_url TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    workspace_name TEXT NOT NULL,
    invite_code TEXT NOT NULL,
    device_id TEXT NOT NULL,
    device_name TEXT NOT NULL,
    device_token TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cloud_links (
    server_id TEXT PRIMARY KEY REFERENCES servers(id) ON DELETE CASCADE,
    cloud_server_id TEXT NOT NULL UNIQUE,
    cloud_name TEXT NOT NULL,
    base_revision INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'synced',
    last_sync_at TEXT,
    last_error TEXT,
    checkout_path TEXT,
    checkout_level_name TEXT,
    checkout_at INTEGER,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cloud_links_cloud ON cloud_links(cloud_server_id);
"#;

const SERVER_COLUMNS: &str = "id, name, loader, loader_version, mc_version, java_path, java_major, \
    memory_min_mb, memory_max_mb, port, eula_accepted, jvm_args, jar_file, launch_kind, \
    modpack_project_id, modpack_version_id, modpack_title, modpack_version_number, modpack_icon_url, \
    created_at, last_started_at, auto_start, auto_restart, auto_restart_delay_secs, notes";

/// Opens (creating if needed) the SQLite database and ensures the schema exists.
pub fn open_database(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create data directory: {e}"))?;
    }
    let conn = Connection::open(path)
        .map_err(|e| format!("Could not open SQLite database {}: {e}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| format!("Could not configure SQLite: {e}"))?;
    conn.execute_batch(SCHEMA)
        .map_err(|e| format!("Could not initialize SQLite schema: {e}"))?;
    Ok(conn)
}

fn server_from_row(row: &Row<'_>) -> rusqlite::Result<ServerConfig> {
    let modpack_version_id: Option<String> = row.get(15)?;
    let modpack = if let Some(version_id) = modpack_version_id {
        Some(ModpackRef {
            project_id: row.get(14)?,
            version_id,
            title: row
                .get::<_, Option<String>>(16)?
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Modpack".to_string()),
            version_number: row.get(17)?,
            icon_url: row.get(18)?,
        })
    } else {
        None
    };
    Ok(ServerConfig {
        id: row.get(0)?,
        name: row.get(1)?,
        loader: row.get(2)?,
        loader_version: row.get(3)?,
        mc_version: row.get(4)?,
        java_path: row.get(5)?,
        java_major: row.get::<_, Option<i64>>(6)?.map(|v| v.max(0) as u32),
        memory_min_mb: row.get::<_, i64>(7)?.max(0) as u32,
        memory_max_mb: row.get::<_, i64>(8)?.max(0) as u32,
        port: row.get::<_, i64>(9)?.clamp(0, u16::MAX as i64) as u16,
        eula_accepted: row.get::<_, i64>(10)? != 0,
        jvm_args: row.get(11)?,
        jar_file: row.get(12)?,
        launch_kind: row.get(13)?,
        modpack,
        created_at: row.get(19)?,
        last_started_at: row.get(20)?,
        auto_start: row.get::<_, i64>(21)? != 0,
        auto_restart: row.get::<_, i64>(22)? != 0,
        auto_restart_delay_secs: row.get::<_, i64>(23)?.max(1) as u32,
        notes: row.get(24)?,
    })
}

impl AppState {
    // ------------------------------------------------------------------
    // Servers
    // ------------------------------------------------------------------

    pub fn server_exists(&self, id: &str) -> bool {
        let conn = self.lock_db();
        conn.query_row("SELECT 1 FROM servers WHERE id = ?1", params![id], |_| {
            Ok(())
        })
        .optional()
        .ok()
        .flatten()
        .is_some()
    }

    pub fn load_server(&self, id: &str) -> Result<ServerConfig, String> {
        let conn = self.lock_db();
        let sql = format!("SELECT {SERVER_COLUMNS} FROM servers WHERE id = ?1");
        conn.query_row(&sql, params![id], server_from_row)
            .optional()
            .map_err(|e| format!("Could not load server configuration: {e}"))?
            .ok_or_else(|| "Server not found".to_string())
    }

    pub fn save_server(&self, cfg: &ServerConfig) -> Result<(), String> {
        let conn = self.lock_db();
        let mp = cfg.modpack.as_ref();
        conn.execute(
            "INSERT INTO servers (
                id, name, loader, loader_version, mc_version, java_path, java_major,
                memory_min_mb, memory_max_mb, port, eula_accepted, jvm_args, jar_file, launch_kind,
                modpack_project_id, modpack_version_id, modpack_title, modpack_version_number, modpack_icon_url,
                created_at, last_started_at, auto_start, auto_restart, auto_restart_delay_secs, notes
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25
             )
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                loader = excluded.loader,
                loader_version = excluded.loader_version,
                mc_version = excluded.mc_version,
                java_path = excluded.java_path,
                java_major = excluded.java_major,
                memory_min_mb = excluded.memory_min_mb,
                memory_max_mb = excluded.memory_max_mb,
                port = excluded.port,
                eula_accepted = excluded.eula_accepted,
                jvm_args = excluded.jvm_args,
                jar_file = excluded.jar_file,
                launch_kind = excluded.launch_kind,
                modpack_project_id = excluded.modpack_project_id,
                modpack_version_id = excluded.modpack_version_id,
                modpack_title = excluded.modpack_title,
                modpack_version_number = excluded.modpack_version_number,
                modpack_icon_url = excluded.modpack_icon_url,
                last_started_at = excluded.last_started_at,
                auto_start = excluded.auto_start,
                auto_restart = excluded.auto_restart,
                auto_restart_delay_secs = excluded.auto_restart_delay_secs,
                notes = excluded.notes",
            params![
                &cfg.id,
                &cfg.name,
                &cfg.loader,
                cfg.loader_version.as_deref(),
                &cfg.mc_version,
                &cfg.java_path,
                cfg.java_major.map(|v| v as i64),
                cfg.memory_min_mb as i64,
                cfg.memory_max_mb as i64,
                cfg.port as i64,
                cfg.eula_accepted as i64,
                &cfg.jvm_args,
                &cfg.jar_file,
                &cfg.launch_kind,
                mp.and_then(|m| m.project_id.as_deref()),
                mp.map(|m| m.version_id.as_str()),
                mp.map(|m| m.title.as_str()),
                mp.and_then(|m| m.version_number.as_deref()),
                mp.and_then(|m| m.icon_url.as_deref()),
                &cfg.created_at,
                cfg.last_started_at.as_deref(),
                cfg.auto_start as i64,
                cfg.auto_restart as i64,
                cfg.auto_restart_delay_secs as i64,
                &cfg.notes,
            ],
        )
        .map_err(|e| format!("Could not save server configuration: {e}"))?;
        Ok(())
    }

    pub fn list_servers(&self) -> Vec<ServerConfig> {
        let conn = self.lock_db();
        let sql = format!("SELECT {SERVER_COLUMNS} FROM servers ORDER BY created_at DESC, name COLLATE NOCASE ASC");
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return Vec::new();
        };
        let rows = stmt.query_map([], server_from_row);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn delete_server_record(&self, id: &str) -> Result<(), String> {
        let conn = self.lock_db();
        conn.execute("DELETE FROM servers WHERE id = ?1", params![id])
            .map_err(|e| format!("Could not delete server record: {e}"))?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Installed content manifest
    // ------------------------------------------------------------------

    pub fn load_content_entries(&self, server_id: &str) -> Result<Vec<ContentEntry>, String> {
        let conn = self.lock_db();
        let mut stmt = conn
            .prepare(
                "SELECT project_id, version_id, project_type, title, filename, rel_path, version_number, installed_at, icon_url
                 FROM content_entries WHERE server_id = ?1 ORDER BY rowid ASC",
            )
            .map_err(|e| format!("Could not load content manifest: {e}"))?;
        let rows = stmt
            .query_map(params![server_id], |row| {
                Ok(ContentEntry {
                    project_id: row.get(0)?,
                    version_id: row.get(1)?,
                    project_type: row.get(2)?,
                    title: row.get(3)?,
                    filename: row.get(4)?,
                    rel_path: row.get(5)?,
                    version_number: row.get(6)?,
                    installed_at: row.get(7)?,
                    icon_url: row.get(8)?,
                })
            })
            .map_err(|e| format!("Could not load content manifest: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Could not read content manifest: {e}"))
    }

    pub fn replace_content_entries(
        &self,
        server_id: &str,
        entries: &[ContentEntry],
    ) -> Result<(), String> {
        let mut conn = self.lock_db();
        let tx = conn
            .transaction()
            .map_err(|e| format!("Could not update content manifest: {e}"))?;
        tx.execute(
            "DELETE FROM content_entries WHERE server_id = ?1",
            params![server_id],
        )
        .map_err(|e| format!("Could not update content manifest: {e}"))?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO content_entries
                        (server_id, project_id, version_id, project_type, title, filename, rel_path, version_number, installed_at, icon_url)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )
                .map_err(|e| format!("Could not update content manifest: {e}"))?;
            for e in entries {
                stmt.execute(params![
                    server_id,
                    &e.project_id,
                    &e.version_id,
                    &e.project_type,
                    &e.title,
                    &e.filename,
                    &e.rel_path,
                    &e.version_number,
                    &e.installed_at,
                    e.icon_url.as_deref(),
                ])
                .map_err(|e| format!("Could not update content manifest: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Could not update content manifest: {e}"))?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Scheduled tasks
    // ------------------------------------------------------------------

    pub fn load_tasks(&self, server_id: &str) -> Result<Vec<TaskDef>, String> {
        let conn = self.lock_db();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, action, value, schedule, interval_minutes, \"time\", enabled, next_run, last_run, last_result
                 FROM tasks WHERE server_id = ?1 ORDER BY sort_order ASC, rowid ASC",
            )
            .map_err(|e| format!("Could not load scheduled tasks: {e}"))?;
        let rows = stmt
            .query_map(params![server_id], |row| {
                Ok(TaskDef {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    action: row.get(2)?,
                    value: row.get(3)?,
                    schedule: row.get(4)?,
                    interval_minutes: row.get::<_, i64>(5)?.max(1) as u32,
                    time: row.get(6)?,
                    enabled: row.get::<_, i64>(7)? != 0,
                    next_run: row.get(8)?,
                    last_run: row.get(9)?,
                    last_result: row.get(10)?,
                })
            })
            .map_err(|e| format!("Could not load scheduled tasks: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Could not read scheduled tasks: {e}"))
    }

    pub fn replace_tasks(&self, server_id: &str, tasks: &[TaskDef]) -> Result<(), String> {
        let mut conn = self.lock_db();
        let tx = conn
            .transaction()
            .map_err(|e| format!("Could not save scheduled tasks: {e}"))?;
        tx.execute("DELETE FROM tasks WHERE server_id = ?1", params![server_id])
            .map_err(|e| format!("Could not save scheduled tasks: {e}"))?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO tasks
                        (server_id, id, name, action, value, schedule, interval_minutes, \"time\", enabled, next_run, last_run, last_result, sort_order)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                )
                .map_err(|e| format!("Could not save scheduled tasks: {e}"))?;
            for (idx, t) in tasks.iter().enumerate() {
                stmt.execute(params![
                    server_id,
                    &t.id,
                    &t.name,
                    &t.action,
                    &t.value,
                    &t.schedule,
                    t.interval_minutes as i64,
                    &t.time,
                    t.enabled as i64,
                    t.next_run,
                    t.last_run,
                    t.last_result.as_deref(),
                    idx as i64,
                ])
                .map_err(|e| format!("Could not save scheduled tasks: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Could not save scheduled tasks: {e}"))?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Backups metadata
    // ------------------------------------------------------------------

    pub fn load_backups(&self, server_id: &str) -> Result<Vec<BackupInfo>, String> {
        let conn = self.lock_db();
        let records: Vec<BackupInfo> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, filename, size, created_at, entries
                     FROM backups WHERE server_id = ?1 ORDER BY created_at DESC, rowid DESC",
                )
                .map_err(|e| format!("Could not load backups: {e}"))?;
            let rows = stmt
                .query_map(params![server_id], |row| {
                    Ok(BackupInfo {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        filename: row.get(2)?,
                        size: row.get::<_, i64>(3)?.max(0) as u64,
                        created_at: row.get(4)?,
                        entries: row.get::<_, i64>(5)?.max(0) as u32,
                        includes: Vec::new(),
                    })
                })
                .map_err(|e| format!("Could not load backups: {e}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Could not read backups: {e}"))?
        };
        let mut out = Vec::with_capacity(records.len());
        let mut inc_stmt = conn
            .prepare("SELECT item FROM backup_includes WHERE server_id = ?1 AND backup_id = ?2 ORDER BY rowid ASC")
            .map_err(|e| format!("Could not load backup details: {e}"))?;
        for mut info in records {
            let items = inc_stmt
                .query_map(params![server_id, &info.id], |row| row.get::<_, String>(0))
                .map_err(|e| format!("Could not load backup details: {e}"))?;
            info.includes = items
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Could not read backup details: {e}"))?;
            out.push(info);
        }
        Ok(out)
    }

    pub fn save_backup(&self, server_id: &str, info: &BackupInfo) -> Result<(), String> {
        let mut conn = self.lock_db();
        let tx = conn
            .transaction()
            .map_err(|e| format!("Could not save backup record: {e}"))?;
        tx.execute(
            "INSERT INTO backups (server_id, id, name, filename, size, created_at, entries)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(server_id, id) DO UPDATE SET
                name = excluded.name,
                filename = excluded.filename,
                size = excluded.size,
                created_at = excluded.created_at,
                entries = excluded.entries",
            params![
                server_id,
                &info.id,
                &info.name,
                &info.filename,
                info.size as i64,
                &info.created_at,
                info.entries as i64,
            ],
        )
        .map_err(|e| format!("Could not save backup record: {e}"))?;
        tx.execute(
            "DELETE FROM backup_includes WHERE server_id = ?1 AND backup_id = ?2",
            params![server_id, &info.id],
        )
        .map_err(|e| format!("Could not save backup details: {e}"))?;
        {
            let mut stmt = tx
                .prepare("INSERT OR IGNORE INTO backup_includes (server_id, backup_id, item) VALUES (?1, ?2, ?3)")
                .map_err(|e| format!("Could not save backup details: {e}"))?;
            for item in &info.includes {
                stmt.execute(params![server_id, &info.id, item])
                    .map_err(|e| format!("Could not save backup details: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Could not save backup record: {e}"))?;
        Ok(())
    }

    pub fn delete_backup_record(&self, server_id: &str, backup_id: &str) -> Result<(), String> {
        let conn = self.lock_db();
        conn.execute(
            "DELETE FROM backups WHERE server_id = ?1 AND id = ?2",
            params![server_id, backup_id],
        )
        .map_err(|e| format!("Could not delete backup record: {e}"))?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // One-time migration from the old JSON metadata files
    // ------------------------------------------------------------------

    /// Imports `.fable/server.json`, `.fable/content.json`, `.fable/tasks.json` and
    /// `backups/<id>.json` sidecars from versions that stored metadata as JSON.
    /// Imported files are renamed with a `.migrated` suffix so they are never
    /// imported twice (even if the server or its record is later deleted).
    pub(crate) fn migrate_legacy_json(&self) {
        let Ok(entries) = fs::read_dir(&self.servers_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(id) = dir
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
            else {
                continue;
            };
            if sanitize_server_id(&id).is_err() {
                continue;
            }
            let fable = dir.join(".fable");

            // 1) Server configuration
            let server_json = fable.join("server.json");
            if server_json.is_file() {
                let parsed = fs::read_to_string(&server_json)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<ServerConfig>(&text).map_err(|e| e.to_string())
                    });
                match parsed {
                    Ok(mut cfg) => {
                        // The folder name is the canonical server id.
                        cfg.id = id.clone();
                        if !self.server_exists(&id) {
                            if let Err(e) = self.save_server(&cfg) {
                                eprintln!("[fable] Could not migrate legacy server '{id}': {e}");
                                continue;
                            }
                        }
                        mark_migrated(&server_json);
                    }
                    Err(e) => {
                        eprintln!("[fable] Could not read legacy server.json for '{id}': {e}")
                    }
                }
            }
            if !self.server_exists(&id) {
                continue;
            }

            // 2) Installed content manifest
            let content_json = fable.join("content.json");
            if content_json.is_file() {
                match fs::read_to_string(&content_json)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<Manifest>(&text).map_err(|e| e.to_string())
                    }) {
                    Ok(manifest) => {
                        let empty = self
                            .load_content_entries(&id)
                            .map(|v| v.is_empty())
                            .unwrap_or(false);
                        if empty && !manifest.entries.is_empty() {
                            if let Err(e) = self.replace_content_entries(&id, &manifest.entries) {
                                eprintln!("[fable] Could not migrate legacy content manifest for '{id}': {e}");
                                continue;
                            }
                        }
                        mark_migrated(&content_json);
                    }
                    Err(e) => {
                        eprintln!("[fable] Could not read legacy content.json for '{id}': {e}")
                    }
                }
            }

            // 3) Scheduled tasks
            let tasks_json = fable.join("tasks.json");
            if tasks_json.is_file() {
                match fs::read_to_string(&tasks_json)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<Vec<TaskDef>>(&text).map_err(|e| e.to_string())
                    }) {
                    Ok(tasks) => {
                        let empty = self.load_tasks(&id).map(|v| v.is_empty()).unwrap_or(false);
                        if empty && !tasks.is_empty() {
                            if let Err(e) = self.replace_tasks(&id, &tasks) {
                                eprintln!("[fable] Could not migrate legacy tasks for '{id}': {e}");
                                continue;
                            }
                        }
                        mark_migrated(&tasks_json);
                    }
                    Err(e) => eprintln!("[fable] Could not read legacy tasks.json for '{id}': {e}"),
                }
            }

            // 4) Backup metadata sidecars
            let backups_dir = dir.join("backups");
            if let Ok(files) = fs::read_dir(&backups_dir) {
                for file in files.flatten() {
                    let path = file.path();
                    if !path.is_file() {
                        continue;
                    }
                    let name = file.file_name().to_string_lossy().to_string();
                    if !name.ends_with(".json") {
                        continue;
                    }
                    let parsed = fs::read_to_string(&path)
                        .ok()
                        .and_then(|text| serde_json::from_str::<BackupInfo>(&text).ok());
                    match parsed {
                        Some(info) => {
                            let exists = self
                                .load_backups(&id)
                                .map(|list| list.iter().any(|b| b.id == info.id))
                                .unwrap_or(false);
                            if !exists {
                                if let Err(e) = self.save_backup(&id, &info) {
                                    eprintln!(
                                        "[fable] Could not migrate backup metadata for '{id}': {e}"
                                    );
                                    continue;
                                }
                            }
                            mark_migrated(&path);
                        }
                        None => eprintln!(
                            "[fable] Skipping unreadable legacy backup metadata {}",
                            path.display()
                        ),
                    }
                }
            }
        }
    }
}

fn mark_migrated(path: &Path) {
    let mut os = path.as_os_str().to_os_string();
    os.push(".migrated");
    let target = PathBuf::from(os);
    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    if let Err(e) = fs::rename(path, &target) {
        eprintln!(
            "[fable] Could not rename migrated file {}: {e}",
            path.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::ContentEntry;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("fable-db-test-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn state_in(dir: &Path) -> std::sync::Arc<AppState> {
        AppState::new(dir.to_path_buf()).unwrap()
    }

    fn sample_server(id: &str, name: &str, port: u16) -> ServerConfig {
        ServerConfig {
            id: id.into(),
            name: name.into(),
            loader: "neoforge".into(),
            loader_version: Some("21.1.200".into()),
            mc_version: "1.21.1".into(),
            java_path: "/usr/lib/jvm/java-21/bin/java".into(),
            java_major: Some(21),
            memory_min_mb: 2048,
            memory_max_mb: 4096,
            port,
            eula_accepted: true,
            jvm_args: "-XX:+UseG1GC".into(),
            jar_file: "run.sh".into(),
            launch_kind: "run_script".into(),
            modpack: Some(ModpackRef {
                project_id: Some("create-ab".into()),
                version_id: "ver-1".into(),
                title: "Create: Above & Beyond".into(),
                version_number: Some("1.4.2".into()),
                icon_url: Some("https://example.invalid/icon.png".into()),
            }),
            created_at: "2026-12-01T10:00:00Z".into(),
            last_started_at: Some("2026-12-02T11:00:00Z".into()),
            auto_start: true,
            auto_restart: true,
            auto_restart_delay_secs: 15,
            notes: "Modded world".into(),
        }
    }

    fn sample_entry(rel: &str, title: &str) -> ContentEntry {
        ContentEntry {
            project_id: format!("pid-{rel}"),
            version_id: "v1".into(),
            project_type: "mod".into(),
            title: title.into(),
            filename: rel.rsplit('/').next().unwrap_or(rel).into(),
            rel_path: rel.into(),
            version_number: "1.0.0".into(),
            installed_at: "2026-12-01T10:05:00Z".into(),
            icon_url: None,
        }
    }

    fn sample_task(id: &str, name: &str) -> TaskDef {
        TaskDef {
            id: id.into(),
            name: name.into(),
            action: "backup".into(),
            value: String::new(),
            schedule: "interval".into(),
            interval_minutes: 360,
            time: "04:00".into(),
            enabled: true,
            next_run: 1_800_000_000,
            last_run: None,
            last_result: None,
        }
    }

    #[test]
    fn servers_are_stored_in_sqlite_not_json_files() {
        let dir = temp_dir("servers");
        {
            let state = state_in(&dir);
            let mut cfg = sample_server("srv-1", "Alpha", 25565);
            state.save_server(&cfg).unwrap();
            assert!(dir.join("fable.db").is_file());
            assert!(
                !dir.join("servers/srv-1/.fable/server.json").exists(),
                "server metadata must not be written as JSON"
            );

            let loaded = state.load_server("srv-1").unwrap();
            assert_eq!(loaded.name, "Alpha");
            assert_eq!(loaded.loader, "neoforge");
            assert_eq!(loaded.loader_version.as_deref(), Some("21.1.200"));
            assert_eq!(loaded.memory_max_mb, 4096);
            assert_eq!(loaded.port, 25565);
            assert!(loaded.auto_restart);
            assert_eq!(loaded.auto_restart_delay_secs, 15);
            let mp = loaded.modpack.expect("modpack should roundtrip");
            assert_eq!(mp.title, "Create: Above & Beyond");
            assert_eq!(mp.version_number.as_deref(), Some("1.4.2"));
            assert_eq!(
                mp.icon_url.as_deref(),
                Some("https://example.invalid/icon.png")
            );

            // Update (upsert) keeps a single row and clears optional values
            cfg.name = "Alpha Renamed".into();
            cfg.port = 25570;
            cfg.modpack = None;
            cfg.auto_start = false;
            state.save_server(&cfg).unwrap();
            state
                .save_server(&sample_server("srv-2", "Beta", 25566))
                .unwrap();

            let list = state.list_servers();
            assert_eq!(list.len(), 2);
            let alpha = state.load_server("srv-1").unwrap();
            assert_eq!(alpha.name, "Alpha Renamed");
            assert_eq!(alpha.port, 25570);
            assert!(alpha.modpack.is_none());
            assert!(!alpha.auto_start);
            assert_eq!(alpha.created_at, "2026-12-01T10:00:00Z");

            assert!(state.load_server("missing").is_err());
            state.delete_server_record("srv-1").unwrap();
            assert!(!state.server_exists("srv-1"));
            assert_eq!(state.list_servers().len(), 1);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_tasks_and_backups_roundtrip_and_cascade() {
        let dir = temp_dir("related");
        {
            let state = state_in(&dir);
            state
                .save_server(&sample_server("srv-1", "Alpha", 25565))
                .unwrap();

            // Content manifest
            state
                .replace_content_entries(
                    "srv-1",
                    &[
                        sample_entry("mods/a.jar", "Mod A"),
                        sample_entry("mods/b.jar", "Mod B"),
                    ],
                )
                .unwrap();
            let entries = state.load_content_entries("srv-1").unwrap();
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].title, "Mod A");
            assert_eq!(entries[1].rel_path, "mods/b.jar");
            state
                .replace_content_entries("srv-1", &[sample_entry("mods/c.jar", "Mod C")])
                .unwrap();
            let entries = state.load_content_entries("srv-1").unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].rel_path, "mods/c.jar");

            // Tasks
            let mut t1 = sample_task("t1", "Nightly backup");
            t1.last_run = Some(1_799_000_000);
            t1.last_result = Some("Backup created".into());
            let mut t2 = sample_task("t2", "Restart");
            t2.action = "restart".into();
            t2.enabled = false;
            t2.schedule = "daily".into();
            t2.time = "04:30".into();
            state.replace_tasks("srv-1", &[t1, t2]).unwrap();
            let tasks = state.load_tasks("srv-1").unwrap();
            assert_eq!(tasks.len(), 2);
            assert_eq!(tasks[0].id, "t1");
            assert_eq!(tasks[0].last_result.as_deref(), Some("Backup created"));
            assert_eq!(tasks[1].action, "restart");
            assert!(!tasks[1].enabled);
            assert_eq!(tasks[1].time, "04:30");

            // Backups
            let backup = BackupInfo {
                id: "b1".into(),
                name: "Nightly backup".into(),
                filename: "b1.zip".into(),
                size: 12_345,
                created_at: "2026-12-02T04:00:00Z".into(),
                entries: 42,
                includes: vec!["world".into(), "mods".into(), "server.properties".into()],
            };
            state.save_backup("srv-1", &backup).unwrap();
            let backups = state.load_backups("srv-1").unwrap();
            assert_eq!(backups.len(), 1);
            assert_eq!(backups[0].size, 12_345);
            assert_eq!(
                backups[0].includes,
                vec!["world", "mods", "server.properties"]
            );
            assert!(
                !dir.join("servers/srv-1/backups/b1.json").exists(),
                "backup metadata must not be written as sidecar JSON"
            );

            // Delete backup record
            state.delete_backup_record("srv-1", "b1").unwrap();
            assert!(state.load_backups("srv-1").unwrap().is_empty());

            // Cascade deletes
            state.save_backup("srv-1", &backup).unwrap();
            state.delete_server_record("srv-1").unwrap();
            assert!(state.load_content_entries("srv-1").unwrap().is_empty());
            assert!(state.load_tasks("srv-1").unwrap().is_empty());
            assert!(state.load_backups("srv-1").unwrap().is_empty());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_json_metadata_is_migrated_once() {
        let dir = temp_dir("migrate");
        let old = sample_server("legacy-1", "Legacy Server", 25580);
        let fable = dir.join("servers/legacy-1/.fable");
        let legacy_backups = dir.join("servers/legacy-1/backups");
        fs::create_dir_all(&fable).unwrap();
        fs::create_dir_all(&legacy_backups).unwrap();
        fs::write(
            fable.join("server.json"),
            serde_json::to_string_pretty(&old).unwrap(),
        )
        .unwrap();
        let manifest = Manifest {
            entries: vec![sample_entry("mods/legacy.jar", "Legacy Mod")],
        };
        fs::write(
            fable.join("content.json"),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
        let tasks = vec![sample_task("task-legacy", "Legacy task")];
        fs::write(
            fable.join("tasks.json"),
            serde_json::to_string_pretty(&tasks).unwrap(),
        )
        .unwrap();
        let backup = BackupInfo {
            id: "20260101-000000-abcd".into(),
            name: "Old backup".into(),
            filename: "20260101-000000-abcd.zip".into(),
            size: 99,
            created_at: "2026-01-01T00:00:00Z".into(),
            entries: 3,
            includes: vec!["world".into()],
        };
        fs::write(legacy_backups.join("20260101-000000-abcd.zip"), b"zip").unwrap();
        fs::write(
            legacy_backups.join("20260101-000000-abcd.json"),
            serde_json::to_string_pretty(&backup).unwrap(),
        )
        .unwrap();

        {
            let state = state_in(&dir);
            let servers = state.list_servers();
            assert_eq!(servers.len(), 1);
            assert_eq!(servers[0].name, "Legacy Server");
            assert_eq!(servers[0].port, 25580);
            assert_eq!(
                state.load_content_entries("legacy-1").unwrap()[0].title,
                "Legacy Mod"
            );
            assert_eq!(state.load_tasks("legacy-1").unwrap()[0].name, "Legacy task");
            let loaded_backups = state.load_backups("legacy-1").unwrap();
            assert_eq!(loaded_backups.len(), 1);
            assert_eq!(loaded_backups[0].includes, vec!["world"]);

            // Legacy files are renamed and no ordinary JSON metadata remains active
            assert!(!fable.join("server.json").exists());
            assert!(fable.join("server.json.migrated").is_file());
            assert!(fable.join("content.json.migrated").is_file());
            assert!(fable.join("tasks.json.migrated").is_file());
            assert!(!legacy_backups.join("20260101-000000-abcd.json").exists());
            assert!(legacy_backups
                .join("20260101-000000-abcd.json.migrated")
                .is_file());
        }

        // Re-opening the same data directory must not duplicate or re-import anything
        {
            let state = state_in(&dir);
            assert_eq!(state.list_servers().len(), 1);
            assert_eq!(state.load_content_entries("legacy-1").unwrap().len(), 1);
            assert_eq!(state.load_tasks("legacy-1").unwrap().len(), 1);
            assert_eq!(state.load_backups("legacy-1").unwrap().len(), 1);
            state.delete_server_record("legacy-1").unwrap();
            assert!(state.list_servers().is_empty());
        }
        {
            let state = state_in(&dir);
            assert!(
                state.list_servers().is_empty(),
                "migrated legacy JSON must not resurrect a deleted server"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
