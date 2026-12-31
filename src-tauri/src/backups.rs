use crate::models::*;
use crate::servers::{request_stop, restart_server_inner, send_command_inner, start_server_inner};
use crate::state::AppState;
use crate::util::*;
use chrono::{Duration as ChronoDuration, Local, NaiveTime, TimeZone, Utc};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const EXCLUDED_TOP_LEVEL: &[&str] = &[
    ".fable",
    "logs",
    "backups",
    "libraries",
    "versions",
    "cache",
    "crash-reports",
    "tmp",
    "run.sh",
    "run.bat",
    "user_jvm_args.txt",
];

fn backup_zip_path(dir: &Path, backup_id: &str) -> PathBuf {
    dir.join("backups").join(format!("{backup_id}.zip"))
}

fn select_backup_entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    let mut items: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let path = e.path();
            if EXCLUDED_TOP_LEVEL.contains(&name.as_str()) {
                return None;
            }
            if path.is_file() && name.to_lowercase().ends_with(".jar") {
                return None;
            }
            if name.ends_with(".zip.part") {
                return None;
            }
            Some((name, path))
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in items {
        out.push((name.clone(), path.clone()));
    }
    out
}

fn add_file_to_zip<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    dir: &Path,
    path: &Path,
    entries: &mut u32,
) -> Result<(), String> {
    let rel = to_rel(dir, path);
    if rel.is_empty() || rel.starts_with(".fable/") || rel.ends_with(".zip.part") {
        return Ok(());
    }
    let Ok(mut src) = File::open(path) else {
        return Ok(());
    };
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    if zip.start_file(rel, options).is_err() {
        return Ok(());
    }
    match io::copy(&mut src, zip) {
        Ok(_) => {
            *entries += 1;
            Ok(())
        }
        Err(e) => Err(format!(
            "Failed while adding {} to backup: {e}",
            path.display()
        )),
    }
}

fn build_backup_zip(
    dir: &Path,
    selection: &[(String, PathBuf)],
    zip_path: &Path,
) -> Result<(u64, u32, Vec<String>), String> {
    let part = zip_path.with_extension("zip.part");
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create backups folder: {e}"))?;
    }
    let file = File::create(&part).map_err(|e| format!("Could not create backup archive: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let mut entries: u32 = 0;
    let mut includes: Vec<String> = Vec::new();
    for (label, path) in selection {
        includes.push(label.clone());
        if path.is_file() {
            add_file_to_zip(&mut zip, dir, path, &mut entries)?;
        } else if path.is_dir() {
            for entry in WalkDir::new(path)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                let p = entry.path();
                if !entry.file_type().is_file() {
                    continue;
                }
                add_file_to_zip(&mut zip, dir, p, &mut entries)?;
            }
        }
    }
    let mut inner = zip
        .finish()
        .map_err(|e| format!("Could not finish backup archive: {e}"))?;
    inner.flush().ok();
    drop(inner);
    let size = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    fs::rename(&part, zip_path).map_err(|e| format!("Could not finalize backup archive: {e}"))?;
    Ok((size, entries, includes))
}

pub async fn create_backup_inner(
    app: &AppHandle,
    state: &Arc<AppState>,
    id: &str,
    name: Option<String>,
) -> Result<BackupInfo, String> {
    let _ = state.load_server(id)?;
    let dir = state.server_dir(id)?;
    let selection = select_backup_entries(&dir);
    if selection.is_empty() {
        return Err("There is nothing to back up yet".into());
    }
    let now = Utc::now();
    let backup_id = format!(
        "{}-{}",
        now.format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().simple().to_string()[..4]
    );
    let zip_path = backup_zip_path(&dir, &backup_id);
    let running = state.is_active(id);
    if running {
        let _ = send_command_inner(app, state, id, "save-off");
        let _ = send_command_inner(app, state, id, "save-all flush");
        tokio::time::sleep(Duration::from_millis(1300)).await;
    }
    let dir_clone = dir.clone();
    let zip_clone = zip_path.clone();
    let built =
        tokio::task::spawn_blocking(move || build_backup_zip(&dir_clone, &selection, &zip_clone))
            .await
            .map_err(|e| format!("Backup task failed: {e}"))?;
    if running {
        let _ = send_command_inner(app, state, id, "save-on");
    }
    let (size, entries_count, includes) = built?;
    let info = BackupInfo {
        id: backup_id.clone(),
        name: name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Backup {}", now.format("%b %d, %H:%M"))),
        filename: format!("{backup_id}.zip"),
        size,
        created_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        entries: entries_count,
        includes,
    };
    state.save_backup(id, &info)?;
    Ok(info)
}

#[tauri::command]
pub async fn create_backup(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    name: Option<String>,
) -> Result<BackupInfo, String> {
    let state = state.inner().clone();
    create_backup_inner(&app, &state, &id, name).await
}

fn list_backups_inner(state: &AppState, id: &str) -> Vec<BackupInfo> {
    let Ok(dir) = state.server_dir(id) else {
        return vec![];
    };
    let backups_dir = dir.join("backups");
    let records = state.load_backups(id).unwrap_or_default();
    let mut known: std::collections::HashSet<String> =
        records.iter().map(|b| b.id.clone()).collect();
    let mut out: Vec<BackupInfo> = Vec::new();

    // Keep records whose archive still exists; drop records for removed archives.
    for mut info in records {
        let path = backups_dir.join(&info.filename);
        if path.is_file() {
            info.size = fs::metadata(&path).map(|m| m.len()).unwrap_or(info.size);
            out.push(info);
        } else {
            let _ = state.delete_backup_record(id, &info.id);
            known.remove(&info.id);
        }
    }

    // Adopt archive files that were copied into backups/ manually or predate metadata tracking.
    if let Ok(entries) = fs::read_dir(&backups_dir) {
        for entry in entries.flatten() {
            let filename = entry.file_name().to_string_lossy().to_string();
            if !filename.ends_with(".zip") {
                continue;
            }
            let backup_id = filename.trim_end_matches(".zip").to_string();
            if known.contains(&backup_id) {
                continue;
            }
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let created = meta
                .and_then(|m| m.modified().ok())
                .map(|t| {
                    chrono::DateTime::<Utc>::from(t)
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                })
                .unwrap_or_default();
            let info = BackupInfo {
                id: backup_id.clone(),
                name: backup_id,
                filename,
                size,
                created_at: created,
                entries: 0,
                includes: vec![],
            };
            if state.save_backup(id, &info).is_ok() {
                known.insert(info.id.clone());
                out.push(info);
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

#[tauri::command]
pub fn list_backups(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<BackupInfo>, String> {
    let _ = state.load_server(&id)?;
    Ok(list_backups_inner(&state, &id))
}

fn check_backup_id(backup_id: &str) -> Result<(), String> {
    if backup_id.is_empty()
        || !backup_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid backup id".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn restore_backup(
    state: State<'_, Arc<AppState>>,
    id: String,
    backup_id: String,
) -> Result<(), String> {
    check_backup_id(&backup_id)?;
    if state.is_active(&id) {
        return Err("Stop the server before restoring a backup".into());
    }
    let dir = state.server_dir(&id)?;
    let zip_path = backup_zip_path(&dir, &backup_id);
    if !zip_path.exists() {
        return Err("Backup file not found".into());
    }
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let file = File::open(&zip_path).map_err(|e| format!("Could not open backup: {e}"))?;
        let mut archive =
            ZipArchive::new(file).map_err(|e| format!("Backup archive is corrupted: {e}"))?;
        let mut restored = 0u32;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Could not read backup: {e}"))?;
            let name = entry.name().to_string();
            if name.is_empty() {
                continue;
            }
            let dest = safe_join(&dir, &name)?;
            let rel = to_rel(&dir, &dest);
            if rel.is_empty() || rel.starts_with(".fable/") || rel == ".fable" {
                continue;
            }
            if entry.is_dir() || name.ends_with('/') {
                fs::create_dir_all(&dest).map_err(|e| format!("Could not create folder: {e}"))?;
                continue;
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
            }
            let mut out =
                File::create(&dest).map_err(|e| format!("Could not restore {}: {e}", rel))?;
            io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Could not restore {}: {e}", rel))?;
            restored += 1;
        }
        if restored == 0 {
            return Err("The backup archive was empty".into());
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Restore task failed: {e}"))??;
    Ok(())
}

#[tauri::command]
pub fn delete_backup(
    state: State<'_, Arc<AppState>>,
    id: String,
    backup_id: String,
) -> Result<(), String> {
    check_backup_id(&backup_id)?;
    let dir = state.server_dir(&id)?;
    let zip = backup_zip_path(&dir, &backup_id);
    if !zip.exists() {
        return Err("Backup not found".into());
    }
    fs::remove_file(&zip).map_err(|e| format!("Could not delete backup: {e}"))?;
    state.delete_backup_record(&id, &backup_id)?;
    Ok(())
}

#[tauri::command]
pub fn copy_backup_out(
    state: State<'_, Arc<AppState>>,
    id: String,
    backup_id: String,
    dest_path: String,
) -> Result<(), String> {
    check_backup_id(&backup_id)?;
    let dir = state.server_dir(&id)?;
    let zip = backup_zip_path(&dir, &backup_id);
    if !zip.exists() {
        return Err("Backup not found".into());
    }
    if let Some(parent) = Path::new(&dest_path).parent() {
        fs::create_dir_all(parent).ok();
    }
    fs::copy(&zip, &dest_path).map_err(|e| format!("Could not export backup: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Scheduled tasks / automation
// ---------------------------------------------------------------------------

pub fn compute_next_run(schedule: &str, interval_minutes: u32, time: &str) -> i64 {
    let now = Local::now();
    if schedule == "daily" {
        let parsed = NaiveTime::parse_from_str(time.trim(), "%H:%M")
            .unwrap_or_else(|_| NaiveTime::from_hms_opt(4, 0, 0).unwrap());
        let today = now.date_naive();
        let candidate = today.and_time(parsed);
        let mut target = match Local.from_local_datetime(&candidate) {
            chrono::LocalResult::Single(dt) => dt,
            chrono::LocalResult::Ambiguous(a, _) => a,
            chrono::LocalResult::None => now + ChronoDuration::hours(24),
        };
        if target <= now {
            let next_day = today + ChronoDuration::days(1);
            let candidate = next_day.and_time(parsed);
            target = match Local.from_local_datetime(&candidate) {
                chrono::LocalResult::Single(dt) => dt,
                chrono::LocalResult::Ambiguous(a, _) => a,
                chrono::LocalResult::None => target + ChronoDuration::days(1),
            };
        }
        target.timestamp()
    } else {
        now.timestamp() + (interval_minutes.max(1) as i64) * 60
    }
}

fn validate_time(time: &str) -> Result<(), String> {
    let t = time.trim();
    if NaiveTime::parse_from_str(t, "%H:%M").is_err() {
        return Err("Daily time must use 24-hour HH:MM format (for example 04:30)".into());
    }
    Ok(())
}

#[tauri::command]
pub fn list_tasks(state: State<'_, Arc<AppState>>, id: String) -> Result<Vec<TaskDef>, String> {
    let _ = state.load_server(&id)?;
    state.load_tasks(&id)
}

#[tauri::command]
pub fn save_task(
    state: State<'_, Arc<AppState>>,
    id: String,
    task: TaskInput,
) -> Result<Vec<TaskDef>, String> {
    let _ = state.load_server(&id)?;
    if task.name.trim().is_empty() {
        return Err("Task name is required".into());
    }
    if !matches!(
        task.action.as_str(),
        "backup" | "restart" | "start" | "stop" | "command"
    ) {
        return Err("Unknown task action".into());
    }
    if task.action == "command" && task.value.trim().is_empty() {
        return Err("Enter the console command this task should run".into());
    }
    if task.schedule != "interval" && task.schedule != "daily" {
        return Err("Schedule must be interval or daily".into());
    }
    if task.schedule == "interval" && (task.interval_minutes < 1 || task.interval_minutes > 10080) {
        return Err("Interval must be between 1 minute and 7 days".into());
    }
    if task.schedule == "daily" {
        validate_time(&task.time)?;
    }
    let mut tasks = state.load_tasks(&id)?;
    let next_run = compute_next_run(&task.schedule, task.interval_minutes, &task.time);
    if let Some(existing_id) = task.id.clone().filter(|s| !s.is_empty()) {
        if let Some(existing) = tasks.iter_mut().find(|t| t.id == existing_id) {
            existing.name = task.name.trim().to_string();
            existing.action = task.action.clone();
            existing.value = task.value.trim().to_string();
            existing.schedule = task.schedule.clone();
            existing.interval_minutes = task.interval_minutes.clamp(1, 10080);
            existing.time = task.time.trim().to_string();
            existing.enabled = task.enabled;
            existing.next_run = next_run;
        } else {
            return Err("Task not found".into());
        }
    } else {
        tasks.push(TaskDef {
            id: uuid::Uuid::new_v4().to_string(),
            name: task.name.trim().to_string(),
            action: task.action.clone(),
            value: task.value.trim().to_string(),
            schedule: task.schedule.clone(),
            interval_minutes: task.interval_minutes.clamp(1, 10080),
            time: task.time.trim().to_string(),
            enabled: task.enabled,
            next_run,
            last_run: None,
            last_result: None,
        });
    }
    state.replace_tasks(&id, &tasks)?;
    Ok(tasks)
}

#[tauri::command]
pub fn delete_task(
    state: State<'_, Arc<AppState>>,
    id: String,
    task_id: String,
) -> Result<Vec<TaskDef>, String> {
    let _ = state.load_server(&id)?;
    let mut tasks = state.load_tasks(&id)?;
    tasks.retain(|t| t.id != task_id);
    state.replace_tasks(&id, &tasks)?;
    Ok(tasks)
}

async fn run_task_action(
    app: &AppHandle,
    state: &Arc<AppState>,
    server_id: &str,
    task: &TaskDef,
) -> (bool, String) {
    match task.action.as_str() {
        "backup" => match create_backup_inner(app, state, server_id, Some(task.name.clone())).await
        {
            Ok(info) => (true, format!("Backup created ({})", info.name)),
            Err(e) => (false, e),
        },
        "command" => match send_command_inner(app, state, server_id, &task.value) {
            Ok(_) => (true, format!("Sent /{}", task.value)),
            Err(e) => (false, e),
        },
        "start" => {
            if state.is_active(server_id) {
                (true, "Server was already running".into())
            } else {
                match start_server_inner(app.clone(), state.clone(), server_id.to_string()) {
                    Ok(_) => (true, "Server started".into()),
                    Err(e) => (false, e),
                }
            }
        }
        "stop" => {
            if state.is_active(server_id) {
                match request_stop(state, server_id) {
                    Ok(_) => {
                        emit_status(app, server_id, "stopping", None);
                        (true, "Stop requested".into())
                    }
                    Err(e) => (false, e),
                }
            } else {
                (true, "Server was not running".into())
            }
        }
        "restart" => {
            match restart_server_inner(app.clone(), state.clone(), server_id.to_string()).await {
                Ok(_) => (true, "Server restarted".into()),
                Err(e) => (false, e),
            }
        }
        other => (false, format!("Unknown action: {other}")),
    }
}

#[tauri::command]
pub async fn run_task_now(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    task_id: String,
) -> Result<Vec<TaskDef>, String> {
    let state = state.inner().clone();
    let _ = state.load_server(&id)?;
    let mut tasks = state.load_tasks(&id)?;
    let Some(idx) = tasks.iter().position(|t| t.id == task_id) else {
        return Err("Task not found".into());
    };
    let task = tasks[idx].clone();
    let (success, message) = run_task_action(&app, &state, &id, &task).await;
    tasks[idx].last_run = Some(now_ts());
    tasks[idx].last_result = Some(message.clone());
    state.replace_tasks(&id, &tasks)?;
    emit_task_ran(&app, &id, &task.id, &task.name, success, &message);
    Ok(tasks)
}

pub fn spawn_scheduler(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(6)).await;
        loop {
            let servers = state.list_servers();
            let now = now_ts();
            for cfg in servers {
                let Ok(mut tasks) = state.load_tasks(&cfg.id) else {
                    continue;
                };
                let mut any_changed = false;
                let mut any_due = false;
                for i in 0..tasks.len() {
                    if !tasks[i].enabled || tasks[i].next_run <= 0 || tasks[i].next_run > now {
                        continue;
                    }
                    any_due = true;
                    let task = tasks[i].clone();
                    let (success, message) = run_task_action(&app, &state, &cfg.id, &task).await;
                    tasks[i].last_run = Some(now_ts());
                    tasks[i].last_result = Some(message.clone());
                    tasks[i].next_run =
                        compute_next_run(&task.schedule, task.interval_minutes, &task.time);
                    any_changed = true;
                    emit_task_ran(&app, &cfg.id, &task.id, &task.name, success, &message);
                    if success {
                        let msg = if task.action == "backup" {
                            format!("Scheduled backup \"{}\" completed", task.name)
                        } else {
                            format!("Scheduled task \"{}\": {}", task.name, message)
                        };
                        let _ = app.emit(
                            "task-notice",
                            TaskRanEvent {
                                server_id: cfg.id.clone(),
                                task_id: task.id.clone(),
                                name: task.name.clone(),
                                success,
                                message: msg,
                            },
                        );
                    }
                }
                if any_due && any_changed {
                    let _ = state.replace_tasks(&cfg.id, &tasks);
                }
            }
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    });
}
