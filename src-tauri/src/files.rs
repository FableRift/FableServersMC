use crate::models::{FileContent, FileEntry};
use crate::state::AppState;
use crate::util::{now_ts, safe_join, sanitize_filename, to_rel};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tauri::State;

const MAX_TEXT_FILE: u64 = 2 * 1024 * 1024;

fn ensure_not_internal(rel: &str) -> Result<(), String> {
    let norm = rel.replace('\\', "/");
    let norm = norm.trim_start_matches("./");
    if norm == ".fable" || norm.starts_with(".fable/") {
        return Err("That folder is managed by Fable Servers and cannot be modified here".into());
    }
    Ok(())
}

#[tauri::command]
pub fn list_dir(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<Vec<FileEntry>, String> {
    let root = state.server_dir(&id)?;
    let target = safe_join(&root, &rel_path)?;
    if !target.is_dir() {
        return Err("Folder not found".into());
    }
    let at_root = to_rel(&root, &target).is_empty();
    let mut out: Vec<FileEntry> = Vec::new();
    let entries = fs::read_dir(&target).map_err(|e| format!("Could not list folder: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if at_root && (name == ".fable" || name == ".DS_Store") {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let is_symlink = meta.file_type().is_symlink();
        let is_dir = meta.is_dir();
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        out.push(FileEntry {
            name,
            path: to_rel(&root, &path),
            is_dir,
            is_symlink,
            size: if is_dir { 0 } else { meta.len() },
            modified,
        });
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

#[tauri::command]
pub fn read_text_file(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<FileContent, String> {
    let root = state.server_dir(&id)?;
    let target = safe_join(&root, &rel_path)?;
    let meta = fs::metadata(&target).map_err(|e| format!("Could not read file: {e}"))?;
    if !meta.is_file() {
        return Err("That is not a file".into());
    }
    let size = meta.len();
    let truncated = size > MAX_TEXT_FILE;
    let bytes = if truncated {
        use std::io::Read;
        let mut f = fs::File::open(&target).map_err(|e| format!("Could not open file: {e}"))?;
        let mut buf = vec![0u8; MAX_TEXT_FILE as usize];
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Could not read file: {e}"))?;
        buf.truncate(n);
        buf
    } else {
        fs::read(&target).map_err(|e| format!("Could not read file: {e}"))?
    };
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err("This looks like a binary file and cannot be edited as text".into());
    }
    if !truncated {
        let content = String::from_utf8(bytes)
            .map_err(|_| "This file is not valid UTF-8 text".to_string())?;
        return Ok(FileContent {
            path: to_rel(&root, &target),
            content,
            size,
            truncated: false,
        });
    }
    let content = String::from_utf8_lossy(&bytes).to_string();
    Ok(FileContent {
        path: to_rel(&root, &target),
        content,
        size,
        truncated: true,
    })
}

#[tauri::command]
pub fn write_text_file(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
    content: String,
) -> Result<(), String> {
    ensure_not_internal(&rel_path)?;
    let root = state.server_dir(&id)?;
    let target = safe_join(&root, &rel_path)?;
    if target.is_dir() {
        return Err("Cannot write text to a folder".into());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create directory: {e}"))?;
    }
    fs::write(&target, content).map_err(|e| format!("Could not save file: {e}"))
}

#[tauri::command]
pub fn create_dir(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<(), String> {
    ensure_not_internal(&rel_path)?;
    let trimmed = rel_path.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Err("Folder name is required".into());
    }
    let root = state.server_dir(&id)?;
    let target = safe_join(&root, trimmed)?;
    if target.exists() {
        return Err("A file or folder with that name already exists".into());
    }
    fs::create_dir_all(&target).map_err(|e| format!("Could not create folder: {e}"))
}

#[tauri::command]
pub fn delete_path(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<(), String> {
    ensure_not_internal(&rel_path)?;
    let root = state.server_dir(&id)?;
    let target = safe_join(&root, &rel_path)?;
    let rel = to_rel(&root, &target);
    if rel.is_empty() {
        return Err("Refusing to delete the server directory".into());
    }
    let meta = fs::symlink_metadata(&target).map_err(|e| format!("Could not find file: {e}"))?;
    if meta.is_dir() {
        fs::remove_dir_all(&target).map_err(|e| format!("Could not delete folder: {e}"))
    } else {
        fs::remove_file(&target).map_err(|e| format!("Could not delete file: {e}"))
    }
}

#[tauri::command]
pub fn rename_path(
    state: State<'_, Arc<AppState>>,
    id: String,
    from_path: String,
    to_path: String,
) -> Result<(), String> {
    ensure_not_internal(&from_path)?;
    ensure_not_internal(&to_path)?;
    let root = state.server_dir(&id)?;
    let from = safe_join(&root, &from_path)?;
    let to = safe_join(&root, &to_path)?;
    if from == to {
        return Ok(());
    }
    if !from.exists() {
        return Err("The original file no longer exists".into());
    }
    if to.exists() {
        return Err("A file or folder with the new name already exists".into());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create directory: {e}"))?;
    }
    fs::rename(&from, &to).map_err(|e| format!("Could not rename: {e}"))
}

#[tauri::command]
pub fn copy_local_file(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_dir: String,
    source_path: String,
) -> Result<String, String> {
    ensure_not_internal(&rel_dir)?;
    let root = state.server_dir(&id)?;
    let dir = safe_join(&root, &rel_dir)?;
    if !dir.is_dir() {
        return Err("The destination folder does not exist".into());
    }
    let src = Path::new(&source_path);
    if !src.is_file() {
        return Err(format!("File not found: {source_path}"));
    }
    let name = sanitize_filename(&src.file_name().unwrap_or_default().to_string_lossy());
    let dest = dir.join(&name);
    if dest.exists() {
        return Err(format!("'{name}' already exists in this folder"));
    }
    fs::copy(src, &dest).map_err(|e| format!("Could not copy file: {e}"))?;
    Ok(to_rel(&root, &dest))
}

#[tauri::command]
pub fn copy_file_out(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
    dest_path: String,
) -> Result<(), String> {
    let root = state.server_dir(&id)?;
    let src = safe_join(&root, &rel_path)?;
    if !src.is_file() {
        return Err("File not found".into());
    }
    if let Some(parent) = Path::new(&dest_path).parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create destination folder: {e}"))?;
    }
    fs::copy(&src, &dest_path).map_err(|e| format!("Could not save file: {e}"))?;
    Ok(())
}

#[allow(dead_code)]
pub fn _unused() -> i64 {
    now_ts()
}
