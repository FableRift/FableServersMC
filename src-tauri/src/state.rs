use crate::models::{LogLine, RuntimeView};
use crate::util::sanitize_server_id;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::process::{Child, ChildStdin};
use std::sync::{Arc, Mutex};
use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};

pub const MAX_LOG_LINES: usize = 4000;

pub struct Runtime {
    pub child: Option<Child>,
    pub stdin: Option<ChildStdin>,
    pub status: String,
    pub pid: Option<u32>,
    pub started_at: Option<i64>,
    pub stop_requested: bool,
    pub logs: VecDeque<LogLine>,
    pub players: HashSet<String>,
    pub exit_code: Option<i32>,
    pub generation: u64,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            child: None,
            stdin: None,
            status: "stopped".into(),
            pid: None,
            started_at: None,
            stop_requested: false,
            logs: VecDeque::new(),
            players: HashSet::new(),
            exit_code: None,
            generation: 0,
        }
    }
}

impl Runtime {
    pub fn view(&self, server_id: &str) -> RuntimeView {
        let mut players: Vec<String> = self.players.iter().cloned().collect();
        players.sort();
        crate::util::runtime_view(
            server_id,
            &self.status,
            self.pid,
            self.started_at,
            &players,
            self.exit_code,
        )
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub servers_dir: PathBuf,
    pub runtimes: Mutex<HashMap<String, Runtime>>,
    pub sys: Mutex<System>,
    pub client: reqwest::Client,
    pub install_lock: tokio::sync::Mutex<()>,
    /// SQLite connection holding all Fable metadata (servers, content, tasks, backups).
    pub db: Mutex<rusqlite::Connection>,
    pub database_path: PathBuf,
    /// Server ids with an in-flight cloud sync/hosting transition.
    pub cloud_ops: Mutex<HashSet<String>>,
    /// (absolute path) -> (size, mtime secs, sha256) cache used by cloud sync.
    pub cloud_hash_cache: Mutex<HashMap<String, (u64, i64, String)>>,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> Result<Arc<Self>, String> {
        let servers_dir = data_dir.join("servers");
        fs::create_dir_all(&servers_dir)
            .map_err(|e| format!("Could not create data directory: {e}"))?;
        let database_path = data_dir.join("fable.db");
        let conn = crate::db::open_database(&database_path)?;
        let client = crate::util::http_client()?;
        let state = Arc::new(Self {
            data_dir,
            servers_dir,
            runtimes: Mutex::new(HashMap::new()),
            sys: Mutex::new(System::new_with_specifics(
                RefreshKind::new()
                    .with_processes(ProcessRefreshKind::new().with_cpu().with_memory()),
            )),
            client,
            install_lock: tokio::sync::Mutex::new(()),
            db: Mutex::new(conn),
            database_path,
            cloud_ops: Mutex::new(HashSet::new()),
            cloud_hash_cache: Mutex::new(HashMap::new()),
        });
        // Upgrade older installations that stored metadata as JSON files.
        state.migrate_legacy_json();
        Ok(state)
    }

    pub fn lock_db(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn lock_runtimes(&self) -> std::sync::MutexGuard<'_, HashMap<String, Runtime>> {
        self.runtimes.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn server_dir(&self, id: &str) -> Result<PathBuf, String> {
        sanitize_server_id(id)?;
        Ok(self.servers_dir.join(id))
    }

    pub fn delete_server_files(&self, id: &str) -> Result<(), String> {
        let dir = self.server_dir(id)?;
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .map_err(|e| format!("Could not delete server directory: {e}"))?;
        }
        self.lock_runtimes().remove(id);
        // Foreign keys cascade to content_entries, tasks, backups and backup_includes.
        self.delete_server_record(id)
    }

    pub fn runtime_view(&self, id: &str) -> RuntimeView {
        let runtimes = self.lock_runtimes();
        match runtimes.get(id) {
            Some(rt) => rt.view(id),
            None => RuntimeView {
                server_id: id.to_string(),
                status: "stopped".into(),
                pid: None,
                started_at: None,
                uptime_secs: 0,
                players: vec![],
                exit_code: None,
            },
        }
    }

    pub fn is_active(&self, id: &str) -> bool {
        let runtimes = self.lock_runtimes();
        runtimes
            .get(id)
            .map(|rt| crate::util::status_is_active(&rt.status) && rt.child.is_some())
            .unwrap_or(false)
    }

    pub fn disk_path(&self, id: &str, rel: &str) -> Result<PathBuf, String> {
        let dir = self.server_dir(id)?;
        crate::util::safe_join(&dir, rel)
    }
}

pub fn get_process_usage(state: &AppState, pid: Option<u32>) -> (f32, u64) {
    let Some(pid) = pid else {
        return (0.0, 0);
    };
    let mut sys = state.sys.lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_processes_specifics(ProcessRefreshKind::new().with_cpu().with_memory());
    if let Some(proc_) = sys.process(Pid::from_u32(pid)) {
        let cpu = proc_.cpu_usage();
        let mem = proc_.memory();
        (cpu, mem)
    } else {
        (0.0, 0)
    }
}

pub fn runtime_ring_push(rt: &mut Runtime, entry: LogLine) {
    if rt.logs.len() >= MAX_LOG_LINES {
        let excess = rt.logs.len() - MAX_LOG_LINES + 1;
        for _ in 0..excess {
            rt.logs.pop_front();
        }
    }
    rt.logs.push_back(entry);
}
