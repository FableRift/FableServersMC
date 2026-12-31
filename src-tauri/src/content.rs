use crate::models::*;
use crate::modrinth;
use crate::properties::read_property_pairs;
use crate::state::AppState;
use crate::util::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, State};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ContentEntry {
    pub project_id: String,
    pub version_id: String,
    pub project_type: String,
    pub title: String,
    pub filename: String,
    pub rel_path: String,
    pub version_number: String,
    pub installed_at: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Manifest {
    #[serde(default)]
    pub entries: Vec<ContentEntry>,
}

/// Loads the installed-content manifest for a server from SQLite.
pub fn load_manifest(state: &AppState, server_id: &str) -> Manifest {
    Manifest {
        entries: state.load_content_entries(server_id).unwrap_or_default(),
    }
}

/// Replaces the installed-content manifest for a server in SQLite.
pub fn save_manifest(state: &AppState, server_id: &str, manifest: &Manifest) -> Result<(), String> {
    state.replace_content_entries(server_id, &manifest.entries)
}

pub fn is_proxy_loader(loader: &str) -> bool {
    matches!(loader, "velocity" | "waterfall" | "bungeecord")
}

pub fn level_name(dir: &Path) -> String {
    let pairs = read_property_pairs(&dir.join("server.properties"));
    if let Some((_, v)) = pairs.iter().find(|(k, _)| k == "level-name") {
        let trimmed = v.trim();
        if !trimmed.is_empty()
            && !trimmed.contains('/')
            && !trimmed.contains('\\')
            && trimmed != "."
            && trimmed != ".."
        {
            return trimmed.to_string();
        }
    }
    "world".to_string()
}

pub fn supports_project(cfg: &ServerConfig, project_type: &str) -> Result<(), String> {
    match project_type {
        "mod" => {
            if matches!(
                cfg.loader.as_str(),
                "fabric" | "quilt" | "forge" | "neoforge"
            ) {
                Ok(())
            } else {
                Err(format!(
                    "{} does not support mods. Use Fabric, Quilt, Forge or NeoForge for modded servers.",
                    cfg.loader
                ))
            }
        }
        "plugin" => {
            if matches!(
                cfg.loader.as_str(),
                "paper" | "purpur" | "folia" | "velocity" | "waterfall" | "bungeecord"
            ) {
                Ok(())
            } else {
                Err(format!(
                    "{} does not support plugins. Use Paper, Purpur, Folia or a proxy for plugins.",
                    cfg.loader
                ))
            }
        }
        "datapack" | "resourcepack" => {
            if is_proxy_loader(&cfg.loader) {
                Err("Proxies do not load datapacks or resource packs".into())
            } else {
                Ok(())
            }
        }
        other => Err(format!("Unsupported content type: {other}")),
    }
}

pub fn category_rel_dir(
    cfg: &ServerConfig,
    dir: &Path,
    project_type: &str,
) -> Result<String, String> {
    supports_project(cfg, project_type)?;
    Ok(match project_type {
        "mod" => "mods".to_string(),
        "plugin" => "plugins".to_string(),
        "datapack" => format!("{}/datapacks", level_name(dir)),
        "resourcepack" => "resourcepacks".to_string(),
        _ => return Err("Unsupported content type".into()),
    })
}

pub fn compatible_loaders(loader: &str, project_type: &str) -> Vec<String> {
    let list: &[&str] = match project_type {
        "mod" => match loader {
            "fabric" => &["fabric"],
            "quilt" => &["quilt", "fabric"],
            "forge" => &["forge"],
            "neoforge" => &["neoforge"],
            _ => &[],
        },
        "plugin" => match loader {
            "paper" => &["paper", "spigot", "bukkit"],
            "purpur" => &["purpur", "paper", "spigot", "bukkit"],
            "folia" => &["folia"],
            "velocity" => &["velocity"],
            "waterfall" => &["waterfall", "bungeecord"],
            "bungeecord" => &["bungeecord"],
            _ => &[],
        },
        _ => &[],
    };
    list.iter().map(|s| s.to_string()).collect()
}

fn category_dirs(cfg: &ServerConfig, dir: &Path) -> Vec<(String, String)> {
    let mut out = vec![("mod".to_string(), "mods".to_string())];
    if matches!(
        cfg.loader.as_str(),
        "paper" | "purpur" | "folia" | "velocity" | "waterfall" | "bungeecord"
    ) {
        out.push(("plugin".to_string(), "plugins".to_string()));
    }
    if !is_proxy_loader(&cfg.loader) {
        out.push((
            "datapack".to_string(),
            format!("{}/datapacks", level_name(dir)),
        ));
        out.push(("resourcepack".to_string(), "resourcepacks".to_string()));
    }
    out
}

fn trim_base(filename: &str) -> String {
    let base = filename.strip_suffix(".disabled").unwrap_or(filename);
    let lower = base.to_lowercase();
    for ext in [".jar", ".zip", ".mcpack", ".mcaddon"] {
        if lower.ends_with(ext) {
            return base[..base.len() - ext.len()].to_string();
        }
    }
    base.to_string()
}

fn pretty_title(filename: &str) -> String {
    let base = trim_base(filename);
    let base = base.replace(['_', '-'], " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    if base.is_empty() {
        filename.to_string()
    } else {
        base
    }
}

fn scan_category(
    dir: &Path,
    category: &str,
    rel_dir: &str,
    manifest: &Manifest,
    out: &mut Vec<ContentItem>,
) {
    let cat_dir = dir.join(rel_dir);
    let Ok(entries) = fs::read_dir(&cat_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let actual = entry.file_name().to_string_lossy().to_string();
        if actual.starts_with('.') {
            continue;
        }
        let enabled = !actual.ends_with(".disabled");
        let canonical_name = actual
            .strip_suffix(".disabled")
            .unwrap_or(&actual)
            .to_string();
        let rel_path = format!("{rel_dir}/{canonical_name}");
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if let Some(me) = manifest.entries.iter().find(|e| e.rel_path == rel_path) {
            out.push(ContentItem {
                filename: canonical_name,
                rel_path,
                title: me.title.clone(),
                project_id: Some(me.project_id.clone()),
                version_id: Some(me.version_id.clone()),
                version_number: Some(me.version_number.clone()),
                project_type: me.project_type.clone(),
                category: category.to_string(),
                enabled,
                size,
                icon_url: me.icon_url.clone(),
                tracked: true,
                installed_at: Some(me.installed_at.clone()),
            });
        } else {
            out.push(ContentItem {
                filename: canonical_name.clone(),
                rel_path,
                title: pretty_title(&canonical_name),
                project_id: None,
                version_id: None,
                version_number: None,
                project_type: category.to_string(),
                category: category.to_string(),
                enabled,
                size,
                icon_url: None,
                tracked: false,
                installed_at: None,
            });
        }
    }
}

pub fn list_content_inner(
    state: &AppState,
    cfg: &ServerConfig,
) -> Result<Vec<ContentItem>, String> {
    let dir = state.server_dir(&cfg.id)?;
    let manifest = load_manifest(state, &cfg.id);
    let mut out: Vec<ContentItem> = Vec::new();
    for (category, rel_dir) in category_dirs(cfg, &dir) {
        scan_category(&dir, &category, &rel_dir, &manifest, &mut out);
    }
    out.sort_by(|a, b| {
        b.tracked
            .cmp(&a.tracked)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    Ok(out)
}

#[tauri::command]
pub fn list_content(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<ContentItem>, String> {
    let cfg = state.load_server(&id)?;
    list_content_inner(&state, &cfg)
}

async fn install_recursive(
    app: &AppHandle,
    state: &Arc<AppState>,
    cfg: &ServerConfig,
    project_ref: Option<&str>,
    version_id: Option<&str>,
    replace_path: Option<&str>,
    visited: &mut HashSet<String>,
    depth: usize,
    out: &mut Vec<ContentItem>,
) -> Result<(), String> {
    if depth > 12 {
        return Err("Dependency chain is too deep".into());
    }
    let dir = state.server_dir(&cfg.id)?;
    let client = &state.client;

    let (project, mut chosen_version): (ProjectDetail, Option<ContentVersion>) =
        match (project_ref, version_id) {
            (Some(pid), Some(vid)) => {
                let project = modrinth::project(client, pid).await?;
                if visited.contains(&project.id) {
                    return Ok(());
                }
                let ver = modrinth::version(client, vid).await?;
                if ver.project_id != project.id {
                    return Err(format!(
                        "Version {vid} does not belong to {}",
                        project.title
                    ));
                }
                (project, Some(ver))
            }
            (Some(pid), None) => {
                let project = modrinth::project(client, pid).await?;
                if visited.contains(&project.id) {
                    return Ok(());
                }
                (project, None)
            }
            (None, Some(vid)) => {
                let ver = modrinth::version(client, vid).await?;
                let project = modrinth::project(client, &ver.project_id).await?;
                if visited.contains(&project.id) {
                    return Ok(());
                }
                (project, Some(ver))
            }
            (None, None) => return Err("Either a project or a version is required".into()),
        };
    visited.insert(project.id.clone());
    let project_type = project.project_type.clone();
    if !matches!(
        project_type.as_str(),
        "mod" | "plugin" | "datapack" | "resourcepack"
    ) {
        return Err(format!(
            "{} is a {} and cannot be installed as server content",
            project.title, project_type
        ));
    }
    let rel_dir = category_rel_dir(cfg, &dir, &project_type)?;
    let loaders = compatible_loaders(&cfg.loader, &project_type);

    if chosen_version.is_none() {
        let all = modrinth::versions(client, &project.id, None, None).await?;
        let compatible = all.into_iter().find(|v| {
            let gv_ok = v.game_versions.iter().any(|g| g == &cfg.mc_version);
            let loader_ok = loaders.is_empty() || v.loaders.iter().any(|l| loaders.contains(l));
            gv_ok && loader_ok
        });
        chosen_version = compatible;
        if chosen_version.is_none() {
            return Err(format!(
                "{} has no compatible version for Minecraft {} on {}",
                project.title, cfg.mc_version, cfg.loader
            ));
        }
    }
    let version = chosen_version.unwrap();
    let file = version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| version.files.first())
        .ok_or_else(|| {
            format!(
                "{} {} has no downloadable files",
                project.title, version.version_number
            )
        })?;
    if file.url.is_empty() {
        return Err("The selected version has no download URL".into());
    }
    let filename = sanitize_filename(&file.filename);
    let rel_path = format!("{rel_dir}/{filename}");
    let dest = safe_join(&dir, &rel_path)?;

    let mut manifest = load_manifest(state, &cfg.id);
    // Explicitly replace an older file (used by updates of untracked files).
    if let Some(old_rel) = replace_path.filter(|p| !p.is_empty()) {
        let old_canonical = old_rel
            .strip_suffix(".disabled")
            .unwrap_or(old_rel)
            .to_string();
        if let Ok(old_path) = safe_join(&dir, &old_canonical) {
            if old_path.is_file() {
                let _ = fs::remove_file(&old_path);
            }
            let disabled = format!("{}.disabled", old_path.to_string_lossy());
            let _ = fs::remove_file(disabled);
        }
        manifest.entries.retain(|e| e.rel_path != old_canonical);
    }
    // Remove previously installed files for this project.
    let old_entries: Vec<ContentEntry> = manifest
        .entries
        .iter()
        .filter(|e| e.project_id == project.id)
        .cloned()
        .collect();
    for old in &old_entries {
        if old.rel_path != rel_path {
            if let Ok(p) = safe_join(&dir, &old.rel_path) {
                let _ = fs::remove_file(&p);
                let _ = fs::remove_file(format!("{}.disabled", p.to_string_lossy()));
            }
        }
    }
    manifest.entries.retain(|e| e.project_id != project.id);

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create content directory: {e}"))?;
    }
    let sha512 = file.hashes.get("sha512").map(|s| s.as_str());
    download_to_path(client, &file.url, &dest, sha512, None, |_, _| {})
        .await
        .map_err(|e| format!("Could not download {}: {e}", file.filename))?;

    let entry = ContentEntry {
        project_id: project.id.clone(),
        version_id: version.id.clone(),
        project_type: project_type.clone(),
        title: project.title.clone(),
        filename: filename.clone(),
        rel_path: rel_path.clone(),
        version_number: version.version_number.clone(),
        installed_at: now_iso(),
        icon_url: project.icon_url.clone(),
    };
    manifest.entries.push(entry);
    save_manifest(state, &cfg.id, &manifest)?;
    out.push(ContentItem {
        filename: filename.clone(),
        rel_path: rel_path.clone(),
        title: project.title.clone(),
        project_id: Some(project.id.clone()),
        version_id: Some(version.id.clone()),
        version_number: Some(version.version_number.clone()),
        project_type: project_type.clone(),
        category: project_type.clone(),
        enabled: true,
        size: file.size,
        icon_url: project.icon_url.clone(),
        tracked: true,
        installed_at: Some(now_iso()),
    });

    // Install required dependencies.
    for dep in &version.dependencies {
        if dep.dependency_type != "required" {
            continue;
        }
        let dep_pid = if let Some(pid) = dep.project_id.clone() {
            pid
        } else if let Some(vid) = dep.version_id.clone() {
            match modrinth::version(client, &vid).await {
                Ok(v) => v.project_id,
                Err(_) => continue,
            }
        } else {
            continue;
        };
        if visited.contains(&dep_pid) {
            continue;
        }
        let already = load_manifest(state, &cfg.id)
            .entries
            .iter()
            .any(|e| e.project_id == dep_pid);
        if already {
            continue;
        }
        if let Err(e) = Box::pin(install_recursive(
            app,
            state,
            cfg,
            Some(&dep_pid),
            dep.version_id.as_deref(),
            None,
            visited,
            depth + 1,
            out,
        ))
        .await
        {
            return Err(format!(
                "Dependency for {} could not be installed: {e}",
                project.title
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn modrinth_install(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    req: InstallRequest,
) -> Result<Vec<ContentItem>, String> {
    let state = state.inner().clone();
    let _guard = state.install_lock.lock().await;
    let cfg = state.load_server(&req.server_id)?;
    let mut visited = HashSet::new();
    let mut out = Vec::new();
    install_recursive(
        &app,
        &state,
        &cfg,
        req.project_id.as_deref(),
        req.version_id.as_deref(),
        req.replace_path.as_deref(),
        &mut visited,
        0,
        &mut out,
    )
    .await?;
    emit_content_changed(&app, &req.server_id);
    Ok(out)
}

#[tauri::command]
pub async fn modrinth_search(
    state: State<'_, Arc<AppState>>,
    params: SearchParams,
) -> Result<SearchResult, String> {
    modrinth::search(&state.client, &params).await
}

#[tauri::command]
pub async fn modrinth_project(
    state: State<'_, Arc<AppState>>,
    id_or_slug: String,
) -> Result<ProjectDetail, String> {
    modrinth::project(&state.client, &id_or_slug).await
}

#[tauri::command]
pub async fn modrinth_versions(
    state: State<'_, Arc<AppState>>,
    project: String,
    game_version: Option<String>,
    loader: Option<String>,
) -> Result<Vec<ContentVersion>, String> {
    modrinth::versions(
        &state.client,
        &project,
        game_version.as_deref(),
        loader.as_deref(),
    )
    .await
}

#[tauri::command]
pub fn toggle_content(
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<bool, String> {
    let dir = state.server_dir(&id)?;
    let canonical_rel = rel_path
        .strip_suffix(".disabled")
        .unwrap_or(&rel_path)
        .to_string();
    let canonical = safe_join(&dir, &canonical_rel)?;
    let disabled = safe_join(&dir, &format!("{canonical_rel}.disabled"))?;
    if canonical.is_file() {
        fs::rename(&canonical, &disabled).map_err(|e| format!("Could not disable file: {e}"))?;
        Ok(false)
    } else if disabled.is_file() {
        fs::rename(&disabled, &canonical).map_err(|e| format!("Could not enable file: {e}"))?;
        Ok(true)
    } else {
        Err("That file no longer exists".into())
    }
}

#[tauri::command]
pub fn remove_content(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<(), String> {
    let dir = state.server_dir(&id)?;
    let canonical_rel = rel_path
        .strip_suffix(".disabled")
        .unwrap_or(&rel_path)
        .to_string();
    let canonical = safe_join(&dir, &canonical_rel)?;
    let disabled = safe_join(&dir, &format!("{canonical_rel}.disabled"))?;
    if !canonical.exists() && !disabled.exists() {
        return Err("That file no longer exists".into());
    }
    if canonical.exists() {
        fs::remove_file(&canonical).map_err(|e| format!("Could not remove file: {e}"))?;
    }
    if disabled.exists() {
        fs::remove_file(&disabled).map_err(|e| format!("Could not remove file: {e}"))?;
    }
    let mut manifest = load_manifest(&state, &id);
    let before = manifest.entries.len();
    manifest.entries.retain(|e| e.rel_path != canonical_rel);
    if manifest.entries.len() != before {
        save_manifest(&state, &id, &manifest)?;
    }
    emit_content_changed(&app, &id);
    Ok(())
}

#[tauri::command]
pub async fn import_local_content(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    source_paths: Vec<String>,
    project_type: String,
) -> Result<Vec<ContentItem>, String> {
    let state = state.inner().clone();
    let _guard = state.install_lock.lock().await;
    let cfg = state.load_server(&id)?;
    let dir = state.server_dir(&id)?;
    let rel_dir = category_rel_dir(&cfg, &dir, &project_type)?;
    let target_dir = dir.join(&rel_dir);
    fs::create_dir_all(&target_dir).map_err(|e| format!("Could not create folder: {e}"))?;

    let mut imported: Vec<(String, String, String, String)> = Vec::new(); // (rel_path, filename, sha512, source)
    for source in &source_paths {
        let src = Path::new(source);
        if !src.is_file() {
            return Err(format!("File not found: {source}"));
        }
        let filename = sanitize_filename(&src.file_name().unwrap_or_default().to_string_lossy());
        let dest = target_dir.join(&filename);
        fs::copy(src, &dest).map_err(|e| format!("Could not copy {}: {e}", src.display()))?;
        let rel_path = format!("{rel_dir}/{filename}");
        let hash = sha512_file(&dest)?;
        imported.push((rel_path, filename, hash, source.clone()));
    }
    let hashes: Vec<String> = imported.iter().map(|(_, _, h, _)| h.clone()).collect();
    let lookup = modrinth::version_files_lookup(&state.client, &hashes)
        .await
        .unwrap_or_default();

    let mut manifest = load_manifest(&state, &id);
    let mut out: Vec<ContentItem> = Vec::new();
    for (rel_path, filename, hash, _) in &imported {
        manifest.entries.retain(|e| e.rel_path != *rel_path);
        if let Some(ver) = lookup.get(hash) {
            let pid = ver.project_id.clone();
            let old: Vec<ContentEntry> = manifest
                .entries
                .iter()
                .filter(|e| e.project_id == pid)
                .cloned()
                .collect();
            for o in old {
                if o.rel_path != *rel_path {
                    if let Ok(p) = safe_join(&dir, &o.rel_path) {
                        let _ = fs::remove_file(&p);
                        let _ = fs::remove_file(format!("{}.disabled", p.to_string_lossy()));
                    }
                }
            }
            manifest.entries.retain(|e| e.project_id != pid);
            manifest.entries.push(ContentEntry {
                project_id: pid.clone(),
                version_id: ver.id.clone(),
                project_type: project_type.clone(),
                title: ver.name.clone(),
                filename: filename.clone(),
                rel_path: rel_path.clone(),
                version_number: ver.version_number.clone(),
                installed_at: now_iso(),
                icon_url: None,
            });
            let size = fs::metadata(target_dir.join(filename))
                .map(|m| m.len())
                .unwrap_or(0);
            out.push(ContentItem {
                filename: filename.clone(),
                rel_path: rel_path.clone(),
                title: ver.name.clone(),
                project_id: Some(pid),
                version_id: Some(ver.id.clone()),
                version_number: Some(ver.version_number.clone()),
                project_type: project_type.clone(),
                category: project_type.clone(),
                enabled: true,
                size,
                icon_url: None,
                tracked: true,
                installed_at: Some(now_iso()),
            });
        } else {
            let size = fs::metadata(target_dir.join(filename))
                .map(|m| m.len())
                .unwrap_or(0);
            out.push(ContentItem {
                filename: filename.clone(),
                rel_path: rel_path.clone(),
                title: pretty_title(filename),
                project_id: None,
                version_id: None,
                version_number: None,
                project_type: project_type.clone(),
                category: project_type.clone(),
                enabled: true,
                size,
                icon_url: None,
                tracked: false,
                installed_at: None,
            });
        }
    }
    save_manifest(&state, &id, &manifest)?;
    emit_content_changed(&app, &id);
    Ok(out)
}

#[derive(Clone)]
struct ScanTarget {
    rel_path: String,
    filename: String,
}

fn collect_targets(cfg: &ServerConfig, dir: &Path) -> Vec<ScanTarget> {
    let mut out = Vec::new();
    for (_category, rel_dir) in category_dirs(cfg, dir) {
        let cat_dir = dir.join(&rel_dir);
        let Ok(entries) = fs::read_dir(&cat_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let actual = entry.file_name().to_string_lossy().to_string();
            if actual.starts_with('.') {
                continue;
            }
            let canonical = actual
                .strip_suffix(".disabled")
                .unwrap_or(&actual)
                .to_string();
            out.push(ScanTarget {
                rel_path: format!("{rel_dir}/{canonical}"),
                filename: canonical,
            });
        }
    }
    out
}

#[tauri::command]
pub async fn check_updates(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<UpdateInfo>, String> {
    let cfg = state.load_server(&id)?;
    let dir = state.server_dir(&id)?;
    let targets = collect_targets(&cfg, &dir);
    if targets.is_empty() {
        return Ok(vec![]);
    }
    let targets_for_hash = targets.clone();
    let dir_for_hash = dir.clone();
    let hashed: Vec<(String, String)> = tokio::task::spawn_blocking(move || {
        targets_for_hash
            .iter()
            .filter_map(|t| {
                let path = dir_for_hash.join(&t.rel_path);
                sha512_file(&path).ok().map(|h| (t.rel_path.clone(), h))
            })
            .collect()
    })
    .await
    .map_err(|e| format!("Could not hash installed files: {e}"))?;
    if hashed.is_empty() {
        return Ok(vec![]);
    }
    let mut loaders: Vec<String> = Vec::new();
    for pt in ["mod", "plugin", "datapack", "resourcepack"] {
        for l in compatible_loaders(&cfg.loader, pt) {
            if !loaders.contains(&l) {
                loaders.push(l);
            }
        }
    }
    if !is_proxy_loader(&cfg.loader) {
        if !loaders.contains(&"datapack".to_string()) {
            loaders.push("datapack".into());
        }
        if !loaders.contains(&"minecraft".to_string()) {
            loaders.push("minecraft".into());
        }
    }
    if loaders.is_empty() {
        return Ok(vec![]);
    }
    let hashes: Vec<String> = hashed.iter().map(|(_, h)| h.clone()).collect();
    let game_versions = vec![cfg.mc_version.clone()];
    let updates_map =
        modrinth::version_files_update(&state.client, &hashes, &loaders, &game_versions).await?;
    let manifest = load_manifest(&state, &id);
    let target_by_hash: HashMap<String, ScanTarget> = hashed
        .iter()
        .filter_map(|(rel, hash)| {
            targets
                .iter()
                .find(|t| &t.rel_path == rel)
                .cloned()
                .map(|t| (hash.clone(), t))
        })
        .collect();
    let mut out: Vec<UpdateInfo> = Vec::new();
    let mut seen_projects: HashSet<String> = HashSet::new();
    for (hash, new_ver) in updates_map {
        let Some(target) = target_by_hash.get(&hash) else {
            continue;
        };
        let entry = manifest
            .entries
            .iter()
            .find(|e| e.rel_path == target.rel_path);
        if let Some(e) = entry {
            if e.version_id == new_ver.id {
                continue;
            }
        }
        if !seen_projects.insert(new_ver.project_id.clone()) {
            continue;
        }
        let new_filename = new_ver
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| new_ver.files.first())
            .map(|f| sanitize_filename(&f.filename))
            .unwrap_or_else(|| target.filename.clone());
        out.push(UpdateInfo {
            project_id: new_ver.project_id.clone(),
            title: entry
                .map(|e| e.title.clone())
                .unwrap_or_else(|| pretty_title(&target.filename)),
            rel_path: target.rel_path.clone(),
            current_version_id: entry.map(|e| e.version_id.clone()),
            current_version_number: entry.map(|e| e.version_number.clone()),
            new_version_id: new_ver.id.clone(),
            new_version_number: new_ver.version_number.clone(),
            new_filename,
        });
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ServerConfig;

    fn cfg(loader: &str, mc: &str) -> ServerConfig {
        ServerConfig {
            id: "test-server".into(),
            name: "Test".into(),
            loader: loader.into(),
            loader_version: None,
            mc_version: mc.into(),
            java_path: "java".into(),
            java_major: None,
            memory_min_mb: 1024,
            memory_max_mb: 1024,
            port: 25565,
            eula_accepted: true,
            jvm_args: String::new(),
            jar_file: "server.jar".into(),
            launch_kind: "jar".into(),
            modpack: None,
            created_at: now_iso(),
            last_started_at: None,
            auto_start: false,
            auto_restart: false,
            auto_restart_delay_secs: 10,
            notes: String::new(),
        }
    }

    #[test]
    fn content_support_depends_on_loader() {
        let dir = std::env::temp_dir();
        let paper = cfg("paper", "1.21.4");
        assert!(supports_project(&paper, "plugin").is_ok());
        assert!(supports_project(&paper, "mod").is_err());
        assert!(supports_project(&paper, "datapack").is_ok());
        let fabric = cfg("fabric", "1.21.4");
        assert!(supports_project(&fabric, "mod").is_ok());
        assert!(supports_project(&fabric, "plugin").is_err());
        let velocity = cfg("velocity", "4.4.1");
        assert!(supports_project(&velocity, "plugin").is_ok());
        assert!(supports_project(&velocity, "datapack").is_err());
        assert!(category_rel_dir(&paper, &dir, "plugin").unwrap() == "plugins");
        assert!(category_rel_dir(&fabric, &dir, "mod").unwrap() == "mods");
    }

    #[test]
    fn compatibility_lists_make_sense() {
        assert_eq!(compatible_loaders("quilt", "mod"), vec!["quilt", "fabric"]);
        assert_eq!(compatible_loaders("neoforge", "mod"), vec!["neoforge"]);
        assert!(compatible_loaders("paper", "plugin").contains(&"spigot".to_string()));
        assert!(compatible_loaders("paper", "mod").is_empty());
        assert!(compatible_loaders("purpur", "plugin").contains(&"purpur".to_string()));
    }

    #[test]
    fn manifest_roundtrip_in_sqlite() {
        let dir =
            std::env::temp_dir().join(format!("fable-manifest-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(dir.clone()).unwrap();
        let server = cfg("fabric", "1.21.4");
        state.save_server(&server).unwrap();

        let mut manifest = Manifest::default();
        manifest.entries.push(ContentEntry {
            project_id: "abc".into(),
            version_id: "v1".into(),
            project_type: "mod".into(),
            title: "Test Mod".into(),
            filename: "test-mod.jar".into(),
            rel_path: "mods/test-mod.jar".into(),
            version_number: "1.0.0".into(),
            installed_at: now_iso(),
            icon_url: None,
        });
        save_manifest(&state, "test-server", &manifest).unwrap();
        let loaded = load_manifest(&state, "test-server");
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].title, "Test Mod");
        assert!(
            !dir.join("servers/test-server/.fable/content.json").exists(),
            "content manifest must not be written as JSON"
        );
        drop(state);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
