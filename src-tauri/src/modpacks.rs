use crate::content::{load_manifest, save_manifest, ContentEntry};
use crate::models::*;
use crate::modrinth;
use crate::state::AppState;
use crate::util::*;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use tauri::AppHandle;
use zip::ZipArchive;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct MrpackEnv {
    #[serde(default)]
    #[allow(dead_code)]
    client: String,
    #[serde(default)]
    server: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct MrpackFile {
    path: String,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<MrpackEnv>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    file_size: u64,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct MrpackIndex {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    files: Vec<MrpackFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

fn server_supported(file: &MrpackFile) -> bool {
    match &file.env {
        Some(env) => env.server != "unsupported",
        None => true,
    }
}

fn detect_loader(deps: &HashMap<String, String>) -> (Option<String>, Option<String>) {
    let mc = deps.get("minecraft").cloned().unwrap_or_default();
    let pick = |key: &str, loader: &str| -> Option<(String, Option<String>)> {
        deps.get(key).map(|ver| {
            let cleaned = if !mc.is_empty() {
                ver.strip_prefix(&format!("{mc}-"))
                    .unwrap_or(ver)
                    .to_string()
            } else {
                ver.clone()
            };
            (loader.to_string(), Some(cleaned))
        })
    };
    if let Some(v) = pick("fabric-loader", "fabric") {
        return (Some(v.0), v.1);
    }
    if let Some(v) = pick("quilt-loader", "quilt") {
        return (Some(v.0), v.1);
    }
    if let Some(v) = pick("neoforge", "neoforge") {
        return (Some(v.0), v.1);
    }
    if let Some(v) = pick("forge", "forge") {
        return (Some(v.0), v.1);
    }
    (None, None)
}

fn read_index_from_zip(path: &Path) -> Result<(MrpackIndex, bool, u64), String> {
    let meta = fs::metadata(path).map_err(|e| format!("Could not open modpack: {e}"))?;
    let file = File::open(path).map_err(|e| format!("Could not open modpack: {e}"))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Not a valid .mrpack archive: {e}"))?;
    let mut has_overrides = false;
    {
        let mut index_text = String::new();
        {
            let mut entry = archive.by_name("modrinth.index.json").map_err(|_| {
                "Not a valid Modrinth modpack: modrinth.index.json is missing".to_string()
            })?;
            entry
                .read_to_string(&mut index_text)
                .map_err(|e| format!("Could not read modrinth.index.json: {e}"))?;
        }
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                let name = entry.name();
                if name.starts_with("overrides/") || name.starts_with("server-overrides/") {
                    has_overrides = true;
                }
            }
        }
        let index: MrpackIndex = serde_json::from_str(&index_text)
            .map_err(|e| format!("Invalid modrinth.index.json: {e}"))?;
        Ok((index, has_overrides, meta.len()))
    }
}

fn info_from_index(index: &MrpackIndex, has_overrides: bool, size_bytes: u64) -> MrpackInfo {
    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .unwrap_or_default();
    let (loader, loader_version) = detect_loader(&index.dependencies);
    MrpackInfo {
        name: index.name.clone().unwrap_or_else(|| "Modpack".into()),
        version_id: index.version_id.clone().unwrap_or_else(|| "1.0.0".into()),
        summary: index.summary.clone(),
        mc_version,
        loader,
        loader_version,
        dependencies: index.dependencies.clone(),
        file_count: index.files.len() as u32,
        server_file_count: index.files.iter().filter(|f| server_supported(f)).count() as u32,
        has_overrides,
        size_bytes,
    }
}

#[tauri::command]
pub fn inspect_mrpack(path: String) -> Result<MrpackInfo, String> {
    let (index, has_overrides, size) = read_index_from_zip(Path::new(&path))?;
    Ok(info_from_index(&index, has_overrides, size))
}

/// Downloads/validates a modpack and adapts `cfg` to the loader and version it needs.
pub async fn prepare_pack(
    app: &AppHandle,
    state: &Arc<AppState>,
    cfg: &mut ServerConfig,
    req: &CreateServerRequest,
) -> Result<(), String> {
    let dir = state.server_dir(&cfg.id)?;
    fs::create_dir_all(dir.join(".fable"))
        .map_err(|e| format!("Could not prepare modpack folder: {e}"))?;
    let stage_path = dir.join(".fable").join("pack.mrpack");

    let mut project_id = req.modpack_project_id.clone().filter(|s| !s.is_empty());
    let mut title = req.modpack_title.clone().filter(|s| !s.is_empty());
    let mut version_number = req.modpack_version_number.clone().filter(|s| !s.is_empty());
    let mut icon_url = req.modpack_icon_url.clone().filter(|s| !s.is_empty());
    let version_id = req.modpack_version_id.clone().filter(|s| !s.is_empty());

    if let Some(local) = req.local_modpack_path.clone().filter(|s| !s.is_empty()) {
        emit_progress(
            app,
            &cfg.id,
            2,
            "modpack",
            "Reading local modpack archive…",
            false,
        );
        fs::copy(&local, &stage_path).map_err(|e| format!("Could not read modpack file: {e}"))?;
    } else if let Some(vid) = version_id.clone() {
        emit_progress(
            app,
            &cfg.id,
            2,
            "modpack",
            "Fetching modpack information…",
            false,
        );
        let ver = modrinth::version(&state.client, &vid).await?;
        project_id = Some(ver.project_id.clone());
        if version_number.is_none() {
            version_number = Some(ver.version_number.clone());
        }
        if title.is_none() || icon_url.is_none() {
            if let Ok(project) = modrinth::project(&state.client, &ver.project_id).await {
                title = Some(project.title.clone());
                icon_url = project.icon_url.clone();
            }
        }
        let file = ver
            .files
            .iter()
            .find(|f| f.filename.to_lowercase().ends_with(".mrpack"))
            .or_else(|| ver.files.iter().find(|f| f.primary))
            .or_else(|| ver.files.first())
            .ok_or("This modpack version has no downloadable file")?
            .clone();
        if file.url.is_empty() {
            return Err("Modpack file has no download URL".into());
        }
        emit_progress(app, &cfg.id, 3, "modpack", "Downloading modpack…", false);
        let sha512 = file.hashes.get("sha512").cloned();
        let app_cb = app.clone();
        let sid = cfg.id.clone();
        download_to_path(
            &state.client,
            &file.url,
            &stage_path,
            sha512.as_deref(),
            None,
            |done, total| {
                let total = total.unwrap_or(file.size.max(1));
                let pct = 3 + (done.min(total) * 5 / total.max(1)) as u32;
                emit_progress(
                    &app_cb,
                    &sid,
                    pct.min(8),
                    "modpack",
                    "Downloading modpack…",
                    false,
                );
            },
        )
        .await?;
    } else {
        return Ok(());
    }

    let (index, has_overrides, size) = read_index_from_zip(&stage_path)?;
    let info = info_from_index(&index, has_overrides, size);
    if info.mc_version.is_empty() {
        return Err("The modpack does not specify a Minecraft version".into());
    }
    let Some(loader) = info.loader.clone() else {
        return Err("This modpack does not specify a supported mod loader (Fabric, Quilt, Forge or NeoForge)".into());
    };
    cfg.loader = loader.clone();
    cfg.loader_version = info.loader_version.clone();
    cfg.mc_version = info.mc_version.clone();
    cfg.modpack = Some(ModpackRef {
        project_id,
        version_id: version_id.unwrap_or_else(|| "local".into()),
        title: title.unwrap_or_else(|| info.name.clone()),
        version_number: version_number.or(Some(info.version_id.clone())),
        icon_url,
    });
    emit_progress(
        app,
        &cfg.id,
        8,
        "modpack",
        &format!(
            "Modpack requires {} {} ({})",
            loader,
            info.mc_version,
            info.loader_version
                .clone()
                .unwrap_or_else(|| "latest".into())
        ),
        false,
    );
    Ok(())
}

fn copy_zip_entry<R: Read>(
    entry: &mut zip::read::ZipFile<'_, R>,
    dest: &Path,
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create folder for override: {e}"))?;
    }
    let mut out = File::create(dest)
        .map_err(|e| format!("Could not write override {}: {e}", dest.display()))?;
    io::copy(entry, &mut out).map_err(|e| format!("Could not extract override: {e}"))?;
    out.flush().ok();
    Ok(())
}

/// Applies `.fable/pack.mrpack` to the server directory: files, overrides, and content tracking.
pub async fn apply_staged_pack(
    app: &AppHandle,
    state: &Arc<AppState>,
    cfg: &ServerConfig,
) -> Result<(), String> {
    let dir = state.server_dir(&cfg.id)?;
    let stage_path = dir.join(".fable").join("pack.mrpack");
    if !stage_path.exists() {
        return Ok(());
    }
    let (index, _has_overrides, _size) = read_index_from_zip(&stage_path)?;
    let files: Vec<MrpackFile> = index
        .files
        .iter()
        .filter(|f| server_supported(f))
        .cloned()
        .collect();
    let total = files.len().max(1);
    let mut downloaded_jars: Vec<(String, String, String)> = Vec::new(); // rel_path, filename, sha512
    let mut overridden: HashSet<String> = HashSet::new();

    for (i, file) in files.iter().enumerate() {
        let rel = to_rel(&dir, &safe_join(&dir, &file.path)?);
        if rel.is_empty() || rel == ".fable" || rel.starts_with(".fable/") {
            return Err(format!(
                "Modpack tried to write to a protected path: {}",
                file.path
            ));
        }
        let url = file
            .downloads
            .first()
            .cloned()
            .ok_or_else(|| format!("Modpack file {} has no download URL", file.path))?;
        let dest = safe_join(&dir, &rel)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create directory: {e}"))?;
        }
        let filename = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel.clone());
        let app_cb = app.clone();
        let sid = cfg.id.clone();
        let display = filename.clone();
        let idx = i;
        let sha512 = file.hashes.get("sha512").cloned();
        download_to_path(
            &state.client,
            &url,
            &dest,
            sha512.as_deref(),
            None,
            |done, t| {
                let t = t.unwrap_or(file.file_size.max(1)).max(1);
                let frac = (done.min(t) as f64) / (t as f64);
                let pct = 88.0 + ((idx as f64 + frac) / (total as f64)) * 8.0;
                emit_progress(
                    &app_cb,
                    &sid,
                    pct.min(96.0) as u32,
                    "modpack",
                    &format!(
                        "Downloading modpack files ({}/{}) — {}",
                        idx + 1,
                        total,
                        display
                    ),
                    t <= 1,
                );
            },
        )
        .await
        .map_err(|e| format!("Could not download modpack file {}: {e}", file.path))?;
        // Verify optional SHA-1 hash for files that did not carry a SHA-512 hash.
        if file.hashes.get("sha512").is_none() {
            if let Some(expected_sha1) = file.hashes.get("sha1") {
                let bytes =
                    fs::read(&dest).map_err(|e| format!("Could not verify {}: {e}", file.path))?;
                if !sha1_bytes(&bytes).eq_ignore_ascii_case(expected_sha1) {
                    let _ = fs::remove_file(&dest);
                    return Err(format!(
                        "SHA-1 checksum mismatch for modpack file {}",
                        file.path
                    ));
                }
            }
        }
        if rel.ends_with(".jar") && (rel.starts_with("mods/") || rel.starts_with("plugins/")) {
            if let Ok(hash) = sha512_file(&dest) {
                downloaded_jars.push((rel.clone(), filename, hash));
            }
        }
    }

    // Extract overrides, with server-overrides taking precedence.
    emit_progress(
        app,
        &cfg.id,
        96,
        "modpack",
        "Applying modpack overrides…",
        false,
    );
    let mut archive = ZipArchive::new(File::open(&stage_path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Could not reopen modpack archive: {e}"))?;
    for prefix in ["overrides/", "server-overrides/"] {
        for i in 0..archive.len() {
            let mut entry = match archive.by_index(i) {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.name().to_string();
            if !name.starts_with(prefix) {
                continue;
            }
            let rel_raw = &name[prefix.len()..];
            if rel_raw.is_empty() {
                continue;
            }
            let dest = safe_join(&dir, rel_raw)?;
            let rel = to_rel(&dir, &dest);
            if rel.is_empty() || rel == ".fable" || rel.starts_with(".fable/") || rel == "eula.txt"
            {
                continue;
            }
            if entry.is_dir() || name.ends_with('/') {
                fs::create_dir_all(&dest)
                    .map_err(|e| format!("Could not create override directory: {e}"))?;
                continue;
            }
            copy_zip_entry(&mut entry, &dest)?;
            overridden.insert(rel);
        }
    }

    // Identify downloaded mod jars on Modrinth so updates work for modpack content too.
    let jars: Vec<(String, String, String)> = downloaded_jars
        .into_iter()
        .filter(|(rel, _, _)| !overridden.contains(rel))
        .collect();
    let mut manifest = load_manifest(state, &cfg.id);
    if !jars.is_empty() {
        let mut lookup: HashMap<String, ContentVersion> = HashMap::new();
        let hashes: Vec<String> = jars.iter().map(|(_, _, h)| h.clone()).collect();
        for chunk in hashes.chunks(100) {
            if let Ok(map) = modrinth::version_files_lookup(&state.client, chunk).await {
                lookup.extend(map);
            }
        }
        for (rel, filename, hash) in &jars {
            if let Some(ver) = lookup.get(hash) {
                manifest
                    .entries
                    .retain(|e| e.rel_path != *rel && e.project_id != ver.project_id);
                manifest.entries.push(ContentEntry {
                    project_id: ver.project_id.clone(),
                    version_id: ver.id.clone(),
                    project_type: if rel.starts_with("plugins/") {
                        "plugin".into()
                    } else {
                        "mod".into()
                    },
                    title: if ver.name.is_empty() {
                        filename.clone()
                    } else {
                        ver.name.clone()
                    },
                    filename: filename.clone(),
                    rel_path: rel.clone(),
                    version_number: ver.version_number.clone(),
                    installed_at: now_iso(),
                    icon_url: None,
                });
            }
        }
        save_manifest(state, &cfg.id, &manifest)?;
    }
    let _ = fs::remove_file(&stage_path);
    emit_progress(app, &cfg.id, 98, "modpack", "Modpack applied", false);
    emit_content_changed(app, &cfg.id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn make_mrpack(name: &str, index: &str, extra: &[(&str, &str)]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("fable-test-{}.mrpack", name));
        let file = File::create(&path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        zip.start_file("modrinth.index.json", opts).unwrap();
        zip.write_all(index.as_bytes()).unwrap();
        for (entry_name, content) in extra {
            zip.start_file(*entry_name, opts).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn reads_mrpack_index_and_environment() {
        let index = r#"{
          "formatVersion": 1,
          "game": "minecraft",
          "versionId": "1.2.3",
          "name": "Demo Pack",
          "summary": "A test pack",
          "files": [
            {"path":"mods/a.jar","hashes":{"sha1":"aa"},"env":{"client":"required","server":"required"},"downloads":["https://example.invalid/a.jar"],"fileSize":10},
            {"path":"mods/client.jar","hashes":{},"env":{"client":"required","server":"unsupported"},"downloads":["https://example.invalid/c.jar"],"fileSize":5},
            {"path":"config/x.toml","hashes":{},"downloads":["https://example.invalid/x.toml"],"fileSize":3}
          ],
          "dependencies": {"minecraft": "1.20.1", "forge": "1.20.1-47.2.0"}
        }"#;
        let path = make_mrpack(
            "basic",
            index,
            &[
                ("overrides/config/a.txt", "a"),
                ("server-overrides/config/a.txt", "b"),
            ],
        );
        let (parsed, has_overrides, size) = read_index_from_zip(&path).unwrap();
        let info = info_from_index(&parsed, has_overrides, size);
        assert_eq!(info.name, "Demo Pack");
        assert_eq!(info.mc_version, "1.20.1");
        assert_eq!(info.loader.as_deref(), Some("forge"));
        assert_eq!(info.loader_version.as_deref(), Some("47.2.0"));
        assert_eq!(info.file_count, 3);
        assert_eq!(info.server_file_count, 2);
        assert!(info.has_overrides);
        assert!(size > 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn detects_supported_loaders() {
        let deps = |k: &str, v: &str| {
            let mut m = HashMap::new();
            m.insert("minecraft".to_string(), "1.21.1".to_string());
            m.insert(k.to_string(), v.to_string());
            m
        };
        assert_eq!(
            detect_loader(&deps("fabric-loader", "0.16.9")),
            (Some("fabric".into()), Some("0.16.9".into()))
        );
        assert_eq!(
            detect_loader(&deps("quilt-loader", "0.27.0")),
            (Some("quilt".into()), Some("0.27.0".into()))
        );
        assert_eq!(
            detect_loader(&deps("neoforge", "21.1.200")),
            (Some("neoforge".into()), Some("21.1.200".into()))
        );
        assert_eq!(
            detect_loader(&deps("forge", "1.21.1-52.0.1")),
            (Some("forge".into()), Some("52.0.1".into()))
        );
        assert_eq!(detect_loader(&HashMap::new()), (None, None));
    }

    #[test]
    fn rejects_non_mrpack_files() {
        let path = std::env::temp_dir().join("fable-test-junk.mrpack");
        std::fs::write(&path, "not a zip").unwrap();
        assert!(read_index_from_zip(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
