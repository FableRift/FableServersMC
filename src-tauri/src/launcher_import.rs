//! Importing modded client instances from Prism Launcher and ATLauncher.
//!
//! The importer reads launcher metadata (instance.cfg + mmc-pack.json/patches for
//! Prism, instance.json for ATLauncher), identifies mod jars on Modrinth by hash,
//! removes mods that cannot run on a dedicated server (client-only mods, duplicate
//! copies of the same mod, wrong-loader jars), copies the remaining mods and the
//! server-relevant config folders into a new server, and records identified mods
//! in the normal content manifest so updates work later.

use crate::content::{compatible_loaders, load_manifest, save_manifest, ContentEntry};
use crate::models::*;
use crate::modrinth;
use crate::state::AppState;
use crate::util::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use walkdir::WalkDir;
use zip::ZipArchive;

const EXTRA_DIRS: [&str; 4] = ["config", "defaultconfigs", "kubejs", "scripts"];
/// Normalised filename tokens that almost always belong to client-only mods.
/// Only used when a jar cannot be identified on Modrinth.
const CLIENT_ONLY_PATTERNS: &[&str] = &[
    "sodium",
    "sodiumextra",
    "sodiumextras",
    "sodiumdynamiclights",
    "reesessodiumoptions",
    "iris",
    "oculus",
    "optifine",
    "optifabric",
    "embeddium",
    "rubidium",
    "entityculling",
    "immediatelyfast",
    "continuity",
    "indium",
    "okzoomer",
    "zoom",
    "searchables",
    "controlling",
    "betterf3",
    "chatheads",
    "bobby",
    "capes",
    "distanthorizons",
    "dynamicfps",
    "fpsreducer",
    "entitytexturefeatures",
    "freshanimations",
    "3dskinlayers",
    "presencefootsteps",
    "soundphysics",
    "mousetweaks",
    "screenshotviewer",
    "screenshottoclipboard",
    "shulkerboxtooltip",
    "gammautils",
    "fullbright",
];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LauncherInstanceSummary {
    pub launcher: String,
    pub launcher_name: String,
    pub path: String,
    pub game_dir: String,
    pub name: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub mod_count: u32,
    pub supported: bool,
    pub issue: Option<String>,
    pub pack_name: Option<String>,
    pub pack_version: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LauncherScanResult {
    pub instances: Vec<LauncherInstanceSummary>,
    pub searched_paths: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LauncherModDecision {
    pub file_name: String,
    pub title: String,
    pub version: Option<String>,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub icon_url: Option<String>,
    /// "keep", "unverified", "client-only", "duplicate" or "wrong-loader"
    pub decision: String,
    pub remove: bool,
    pub reason: String,
    pub size: u64,
    pub verified: bool,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    /// "modrinth", "filename" or "none"
    pub matched_by: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LauncherInstanceAnalysis {
    pub instance: LauncherInstanceSummary,
    pub mods: Vec<LauncherModDecision>,
    pub keep_count: u32,
    pub remove_count: u32,
    pub client_only_count: u32,
    pub duplicate_count: u32,
    pub wrong_loader_count: u32,
    pub unverified_count: u32,
    pub dirs_to_copy: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct LauncherImportPlan {
    source_launcher: String,
    source_label: String,
    instance_name: String,
    game_dir: String,
    mods_dir: String,
    include_mods: Vec<LauncherModDecision>,
    extra_dirs: Vec<String>,
    total_mods: u32,
    kept_mods: u32,
    removed_mods: u32,
    removed_client_only: u32,
    removed_duplicates: u32,
    removed_wrong_loader: u32,
}

/// Short-lived cache so the analysis performed in the review step does not have
/// to hit Modrinth again a few seconds later when the server is created.
static ANALYSIS_CACHE: OnceLock<Mutex<HashMap<String, (Instant, LauncherInstanceAnalysis)>>> =
    OnceLock::new();

fn cache_analysis(analysis: &LauncherInstanceAnalysis) {
    let cache = ANALYSIS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    map.insert(
        analysis.instance.path.clone(),
        (Instant::now(), analysis.clone()),
    );
    // Keep the cache small; entries expire after five minutes.
    map.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(300));
}

fn cached_analysis(instance_path: &str) -> Option<LauncherInstanceAnalysis> {
    let cache = ANALYSIS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let map = cache.lock().unwrap_or_else(|e| e.into_inner());
    map.get(instance_path).and_then(|(t, a)| {
        if t.elapsed() < Duration::from_secs(300) {
            Some(a.clone())
        } else {
            None
        }
    })
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LauncherScanProgress {
    path: String,
    stage: String,
    message: String,
    percent: u32,
}

fn emit_scan_progress(app: &AppHandle, path: &str, stage: &str, message: &str, percent: u32) {
    let _ = app.emit(
        "launcher-scan-progress",
        LauncherScanProgress {
            path: path.to_string(),
            stage: stage.to_string(),
            message: message.to_string(),
            percent,
        },
    );
}

// ---------------------------------------------------------------------------
// Launcher metadata parsing
// ---------------------------------------------------------------------------

fn parse_ini(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with(';')
            || line.starts_with('[')
        {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_string();
            let mut value = v.trim().to_string();
            if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
                value = value[1..value.len() - 1].to_string();
            }
            out.insert(key, value);
        }
    }
    out
}

fn non_empty(s: Option<&str>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn loader_label(loader: &str) -> &'static str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "vanilla" => "Vanilla",
        _ => "Unknown",
    }
}

fn clean_loader_version(loader: &str, version: &str, mc: &str) -> String {
    let mut v = version.trim().to_string();
    if v.is_empty() {
        return v;
    }
    let lower = v.to_lowercase();
    if loader == "neoforge" {
        if lower.starts_with("neoforge-") {
            v = v["neoforge-".len()..].to_string();
        }
    }
    if !mc.is_empty() {
        let prefix = format!("{mc}-");
        if let Some(rest) = v.strip_prefix(&prefix) {
            v = rest.to_string();
        }
    }
    if loader == "fabric" {
        // Some launchers store fabrication versions as "fabric-loader-0.16.9".
        if let Some(rest) = v.strip_prefix("fabric-loader-") {
            v = rest.to_string();
        }
    }
    if loader == "quilt" {
        if let Some(rest) = v.strip_prefix("quilt-loader-") {
            v = rest.to_string();
        }
    }
    v
}

fn count_jars(mods_dir: &Path) -> u32 {
    let Ok(entries) = fs::read_dir(mods_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            !name.starts_with('.') && lower.ends_with(".jar") && e.path().is_file()
        })
        .count() as u32
}

fn resolve_loader(
    mc: &str,
    components: &[(String, String)],
) -> (String, Option<String>, Option<String>) {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut unsupported: Option<String> = None;
    for (uid, version) in components {
        let uid_l = uid.to_lowercase();
        if uid == "net.minecraft" {
            continue;
        }
        if uid_l == "net.fabricmc.fabric-loader" {
            found.push(("fabric".into(), clean_loader_version("fabric", version, mc)));
        } else if uid_l == "org.quiltmc.quilt-loader" {
            found.push(("quilt".into(), clean_loader_version("quilt", version, mc)));
        } else if uid_l == "net.minecraftforge" {
            found.push(("forge".into(), clean_loader_version("forge", version, mc)));
        } else if uid_l == "net.neoforged"
            || uid_l == "net.neoforged.neoforge"
            || uid_l.starts_with("net.neoforged.")
        {
            found.push((
                "neoforge".into(),
                clean_loader_version("neoforge", version, mc),
            ));
        } else if uid_l.contains("legacyfabric") || uid_l.contains("legacy-fabric") {
            unsupported = Some("Legacy Fabric".into());
        } else if uid_l == "optifine"
            || uid_l == "net.optifine"
            || uid_l == "com.mumfrey.liteloader"
        {
            unsupported = Some(if uid_l.contains("liteloader") {
                "LiteLoader".into()
            } else {
                "OptiFine".into()
            });
        }
    }
    for wanted in ["neoforge", "forge", "quilt", "fabric"] {
        if let Some((_, ver)) = found.iter().find(|(l, _)| l == wanted) {
            return (
                wanted.to_string(),
                if ver.is_empty() {
                    None
                } else {
                    Some(ver.clone())
                },
                None,
            );
        }
    }
    if let Some(name) = unsupported {
        return (
            String::new(),
            None,
            Some(format!("{name} instances are not supported. Fable can only import Fabric, Quilt, Forge, NeoForge or vanilla instances.")),
        );
    }
    ("vanilla".into(), None, None)
}

fn resolve_prism_game_dir(instance_dir: &Path, cfg: &HashMap<String, String>) -> PathBuf {
    let get = |name: &str| {
        cfg.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let override_flag = get("OverrideGameDir")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if override_flag {
        if let Some(gd) = get("GameDir").filter(|v| !v.trim().is_empty()) {
            let p = PathBuf::from(gd.trim());
            return if p.is_absolute() {
                p
            } else {
                instance_dir.join(p)
            };
        }
    }
    for candidate in [".minecraft", "minecraft"] {
        let p = instance_dir.join(candidate);
        if p.is_dir() {
            return p;
        }
    }
    instance_dir.join(".minecraft")
}

fn detect_prism(dir: &Path) -> Option<LauncherInstanceSummary> {
    let cfg_path = dir.join("instance.cfg");
    let pack_path = dir.join("mmc-pack.json");
    if !cfg_path.is_file() && !pack_path.is_file() {
        return None;
    }
    let cfg = fs::read_to_string(&cfg_path)
        .map(|t| parse_ini(&t))
        .unwrap_or_default();
    let folder_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Prism Instance")
        .to_string();
    let name = cfg
        .get("name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(folder_name);

    let mut components: Vec<(String, String)> = Vec::new();
    let mut mc_version = String::new();
    if let Ok(text) = fs::read_to_string(&pack_path) {
        if let Ok(json) = serde_json::from_str::<Value>(&text) {
            if let Some(arr) = json.get("components").and_then(|c| c.as_array()) {
                for comp in arr {
                    let uid = comp
                        .get("uid")
                        .and_then(|u| u.as_str())
                        .unwrap_or("")
                        .to_string();
                    let ver = comp
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if uid == "net.minecraft" && mc_version.is_empty() {
                        mc_version = ver.clone();
                    }
                    if !uid.is_empty() {
                        components.push((uid, ver));
                    }
                }
            }
        }
    }
    // Component patches are used by Prism when components are overridden individually.
    if let Ok(entries) = fs::read_dir(dir.join("patches")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(json) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let uid = json.get("uid").and_then(|u| u.as_str()).unwrap_or("");
            let ver = json.get("version").and_then(|v| v.as_str()).unwrap_or("");
            if uid.is_empty() {
                continue;
            }
            if uid == "net.minecraft" && mc_version.is_empty() && !ver.is_empty() {
                mc_version = ver.to_string();
            }
            if let Some(existing) = components.iter_mut().find(|(u, _)| u == uid) {
                if existing.1.is_empty() && !ver.is_empty() {
                    existing.1 = ver.to_string();
                }
            } else if !ver.is_empty() {
                components.push((uid.to_string(), ver.to_string()));
            }
        }
    }

    let (loader, loader_version, mut issue) = resolve_loader(&mc_version, &components);
    if mc_version.trim().is_empty() {
        issue = Some("Could not determine the Minecraft version from mmc-pack.json.".into());
    }
    let game_dir = resolve_prism_game_dir(dir, &cfg);
    let mod_count = count_jars(&game_dir.join("mods"));
    let supported = issue.is_none() && !loader.is_empty() && !mc_version.trim().is_empty();
    Some(LauncherInstanceSummary {
        launcher: "prism".into(),
        launcher_name: "Prism Launcher".into(),
        path: dir.to_string_lossy().to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        name,
        mc_version,
        loader,
        loader_version,
        mod_count,
        supported,
        issue,
        pack_name: None,
        pack_version: None,
    })
}

fn detect_atlauncher(dir: &Path) -> Option<LauncherInstanceSummary> {
    let json_path = dir.join("instance.json");
    if !json_path.is_file() {
        return None;
    }
    let text = fs::read_to_string(&json_path).ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    let launcher = json.get("launcher")?.as_object()?;
    let folder_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ATLauncher Instance")
        .to_string();
    let name = launcher
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(folder_name);
    let mc_version = json
        .get("id")
        .and_then(|v| v.as_str())
        .or_else(|| json.get("minecraftVersion").and_then(|v| v.as_str()))
        .or_else(|| launcher.get("minecraftVersion").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim()
        .to_string();

    // Modern ATLauncher stores game files directly in the instance folder. Some
    // older/layout variants keep a `minecraft/` directory, so support both.
    let direct_mods = dir.join("mods");
    let nested_game = dir.join("minecraft");
    let game_dir = if !direct_mods.is_dir()
        && nested_game.is_dir()
        && (nested_game.join("mods").is_dir() || nested_game.join("config").is_dir())
    {
        nested_game
    } else {
        dir.to_path_buf()
    };
    let mod_count = count_jars(&game_dir.join("mods"));

    let mut loader = "vanilla".to_string();
    let mut loader_version: Option<String> = None;
    let mut issue: Option<String> = None;
    if let Some(lv) = launcher.get("loaderVersion").and_then(|v| v.as_object()) {
        let raw_type = lv
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let version = lv
            .get("version")
            .and_then(|v| v.as_str())
            .filter(|v| !v.trim().is_empty())
            .or_else(|| lv.get("rawVersion").and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        let mapped = match raw_type.as_str() {
            "fabric" => Some("fabric"),
            "quilt" => Some("quilt"),
            "forge" => Some("forge"),
            "neoforge" => Some("neoforge"),
            "legacyfabric" => {
                issue = Some("Legacy Fabric instances are not supported. Only Fabric, Quilt, Forge, NeoForge or vanilla instances can be imported.".into());
                None
            }
            "paper" | "purpur" => {
                issue = Some(format!("ATLauncher loader type '{raw_type}' is not supported for client-instance import."));
                None
            }
            "" => None,
            other => {
                issue = Some(format!("Unsupported ATLauncher mod loader: {other}"));
                None
            }
        };
        if let Some(l) = mapped {
            loader = l.to_string();
            let cleaned = clean_loader_version(l, &version, &mc_version);
            if cleaned.is_empty() {
                issue = Some(format!(
                    "Could not determine the {} loader version from instance.json.",
                    loader_label(l)
                ));
            } else {
                loader_version = Some(cleaned);
            }
        }
    } else if launcher
        .get("vanillaInstance")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || mod_count == 0
    {
        loader = "vanilla".into();
    } else {
        issue = Some("Could not determine the mod loader from instance.json.".into());
        loader = String::new();
    }

    if mc_version.is_empty() {
        issue = Some("Could not determine the Minecraft version from instance.json.".into());
    }
    let pack_name = non_empty(launcher.get("pack").and_then(|v| v.as_str()));
    let pack_version = non_empty(launcher.get("version").and_then(|v| v.as_str()));
    let supported = issue.is_none() && !loader.is_empty() && !mc_version.is_empty();
    Some(LauncherInstanceSummary {
        launcher: "atlauncher".into(),
        launcher_name: "ATLauncher".into(),
        path: dir.to_string_lossy().to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        name,
        mc_version,
        loader,
        loader_version,
        mod_count,
        supported,
        issue,
        pack_name,
        pack_version,
    })
}

fn detect_instance_auto(dir: &Path) -> Option<LauncherInstanceSummary> {
    if dir.join("instance.cfg").is_file() || dir.join("mmc-pack.json").is_file() {
        if let Some(s) = detect_prism(dir) {
            return Some(s);
        }
    }
    if dir.join("instance.json").is_file() {
        if let Some(s) = detect_atlauncher(dir) {
            return Some(s);
        }
    }
    None
}

fn sort_instances(list: &mut [LauncherInstanceSummary]) {
    list.sort_by(|a, b| {
        a.launcher_name
            .cmp(&b.launcher_name)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn candidate_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let localappdata = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(home) = &home {
        let xdg_data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        // Prism Launcher
        push(xdg_data.join("PrismLauncher/instances"));
        push(home.join(".local/share/PrismLauncher/instances"));
        push(home.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances"));
        push(home.join("snap/prismlauncher/current/.local/share/PrismLauncher/instances"));
        push(home.join("Library/Application Support/PrismLauncher/instances"));
        push(home.join("scoop/persist/prismlauncher/instances"));
        push(home.join("AppData/Roaming/PrismLauncher/instances"));
        // ATLauncher (portable layout is the official one; several common folders are checked)
        push(home.join("ATLauncher/Instances"));
        push(home.join("ATLauncher/instances"));
        push(home.join(".local/share/ATLauncher/Instances"));
        push(home.join(".local/share/ATLauncher/instances"));
        push(home.join(".ATLauncher/Instances"));
        push(home.join(".ATLauncher/instances"));
        push(home.join("Library/Application Support/ATLauncher/Instances"));
        push(home.join("Library/Application Support/ATLauncher/instances"));
        push(home.join("AppData/Roaming/ATLauncher/Instances"));
        push(home.join("AppData/Roaming/.ATLauncher/Instances"));
        push(home.join("Games/ATLauncher/Instances"));
    }
    if let Some(appdata) = &appdata {
        push(appdata.join("PrismLauncher/instances"));
        push(appdata.join("ATLauncher/Instances"));
        push(appdata.join(".ATLauncher/Instances"));
        push(appdata.join("ATLauncher/instances"));
    }
    if let Some(local) = &localappdata {
        push(local.join("ATLauncher/Instances"));
        push(local.join("PrismLauncher/instances"));
        push(local.join("Programs/PrismLauncher/instances"));
    }
    out
}

/// Returns a scan result plus the custom-folder path resolution used by both the
/// Tauri command and tests.
fn scan_known_instances() -> LauncherScanResult {
    let mut instances: Vec<LauncherInstanceSummary> = Vec::new();
    let mut searched_paths: Vec<String> = Vec::new();
    let mut seen_roots: HashSet<PathBuf> = HashSet::new();
    let mut seen_instances: HashSet<PathBuf> = HashSet::new();
    for root in candidate_roots() {
        if !root.is_dir() {
            continue;
        }
        let root = root.canonicalize().unwrap_or(root);
        if !seen_roots.insert(root.clone()) {
            continue;
        }
        searched_paths.push(root.to_string_lossy().to_string());
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            if !child.is_dir() {
                continue;
            }
            if let Some(summary) = detect_instance_auto(&child) {
                let key = PathBuf::from(&summary.path);
                if seen_instances.insert(key) {
                    instances.push(summary);
                }
            }
        }
    }
    sort_instances(&mut instances);
    LauncherScanResult {
        instances,
        searched_paths,
    }
}

fn scan_folder_instances(path: &str) -> Result<Vec<LauncherInstanceSummary>, String> {
    let raw = PathBuf::from(path);
    if !raw.is_dir() {
        return Err(format!("Folder not found: {path}"));
    }
    let p = raw.canonicalize().unwrap_or(raw);
    let mut out: Vec<LauncherInstanceSummary> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut consider = |dir: &Path, out: &mut Vec<LauncherInstanceSummary>| -> bool {
        if let Some(s) = detect_instance_auto(dir) {
            let key = PathBuf::from(&s.path);
            if seen.insert(key) {
                out.push(s);
            }
            true
        } else {
            false
        }
    };
    // The user may have selected the instance folder itself.
    if consider(&p, &mut out) {
        sort_instances(&mut out);
        return Ok(out);
    }
    // …or the game directory inside a Prism/ATLauncher instance.
    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
        if name.eq_ignore_ascii_case(".minecraft") || name.eq_ignore_ascii_case("minecraft") {
            if let Some(parent) = p.parent() {
                if consider(parent, &mut out) {
                    sort_instances(&mut out);
                    return Ok(out);
                }
            }
        }
    }
    // …or a launcher root that contains an instances directory.
    let mut roots = vec![p.clone()];
    for sub in ["instances", "Instances"] {
        let sp = p.join(sub);
        if sp.is_dir() {
            roots.push(sp);
        }
    }
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            if child.is_dir() {
                consider(&child, &mut out);
            }
        }
    }
    if out.is_empty() {
        return Err(format!(
            "No Prism Launcher or ATLauncher instances were found in {}",
            p.display()
        ));
    }
    sort_instances(&mut out);
    Ok(out)
}

fn resolve_instance_dir(path: &str) -> Result<PathBuf, String> {
    let raw = PathBuf::from(path);
    if !raw.is_dir() {
        return Err(format!("Instance folder not found: {path}"));
    }
    let p = raw.canonicalize().unwrap_or(raw);
    if detect_instance_auto(&p).is_some() {
        return Ok(p);
    }
    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
        if name.eq_ignore_ascii_case(".minecraft") || name.eq_ignore_ascii_case("minecraft") {
            if let Some(parent) = p.parent() {
                if detect_instance_auto(parent).is_some() {
                    return Ok(parent.to_path_buf());
                }
            }
        }
    }
    Err("This folder is not a Prism Launcher or ATLauncher instance".into())
}

fn instance_for_path(path: &str) -> Result<LauncherInstanceSummary, String> {
    let dir = resolve_instance_dir(path)?;
    detect_instance_auto(&dir)
        .ok_or_else(|| "This folder is not a Prism Launcher or ATLauncher instance".to_string())
}

#[tauri::command]
pub fn scan_launcher_instances() -> LauncherScanResult {
    scan_known_instances()
}

#[tauri::command]
pub fn scan_launcher_folder(path: String) -> Result<Vec<LauncherInstanceSummary>, String> {
    scan_folder_instances(&path)
}

// ---------------------------------------------------------------------------
// Mod inspection & classification
// ---------------------------------------------------------------------------

struct LocalMod {
    file_name: String,
    size: u64,
    sha512: Option<String>,
    mod_id: Option<String>,
    mod_version: Option<String>,
}

fn extract_quoted_attr(line: &str, key: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix(key)?.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    let val = rest[..end].trim();
    if val.is_empty() || val.starts_with("${") {
        None
    } else {
        Some(val.to_string())
    }
}

fn inspect_jar_meta(path: &Path) -> (Option<String>, Option<String>) {
    let Ok(file) = File::open(path) else {
        return (None, None);
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return (None, None);
    };
    if let Ok(entry) = zip.by_name("fabric.mod.json") {
        let mut text = String::new();
        if entry.take(512 * 1024).read_to_string(&mut text).is_ok() {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let id = non_empty(v.get("id").and_then(|x| x.as_str()));
                let ver = non_empty(v.get("version").and_then(|x| x.as_str()));
                if id.is_some() {
                    return (id, ver);
                }
            }
        }
    }
    if let Ok(entry) = zip.by_name("quilt.mod.json") {
        let mut text = String::new();
        if entry.take(512 * 1024).read_to_string(&mut text).is_ok() {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let ql = v.get("quilt_loader");
                let id = ql
                    .and_then(|q| q.get("id"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                let ver = ql
                    .and_then(|q| q.get("version"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                if id.is_some() {
                    return (id, ver);
                }
            }
        }
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(entry) = zip.by_name(name) {
            let mut text = String::new();
            if entry.take(1024 * 1024).read_to_string(&mut text).is_ok() {
                let mut id: Option<String> = None;
                let mut ver: Option<String> = None;
                for raw in text.lines() {
                    let line = raw.split('#').next().unwrap_or("").trim();
                    if id.is_none() {
                        if let Some(v) = extract_quoted_attr(line, "modId") {
                            id = Some(v);
                        }
                    }
                    if ver.is_none() {
                        if let Some(v) = extract_quoted_attr(line, "version") {
                            ver = Some(v);
                        }
                    }
                }
                if id.is_some() {
                    return (id, ver);
                }
            }
        }
    }
    (None, None)
}

fn strip_jar_extension(name: &str) -> &str {
    if name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".jar") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn pretty_mod_title(file_name: &str) -> String {
    let base = strip_jar_extension(file_name).replace(['_', '-'], " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    if base.is_empty() {
        file_name.to_string()
    } else {
        base
    }
}

/// Matches a jar filename against the known client-only pattern list. Tokens are
/// normalised (`-`, `_`, spaces and symbols become separators) and single tokens
/// as well as 2–3 token compounds are checked to avoid naive substring matches.
fn client_only_hint(file_name: &str) -> Option<String> {
    let lower = strip_jar_extension(file_name).to_lowercase();
    let tokens: Vec<String> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect();
    // Check compounds first so "reeses-sodium-options" reports the specific rule.
    for size in [3usize, 2usize] {
        if tokens.len() >= size {
            for i in 0..=tokens.len() - size {
                let joined = tokens[i..i + size].concat();
                if CLIENT_ONLY_PATTERNS.contains(&joined.as_str()) {
                    return Some(joined);
                }
            }
        }
    }
    for t in &tokens {
        if CLIENT_ONLY_PATTERNS.contains(&t.as_str()) {
            return Some(t.clone());
        }
    }
    None
}

fn list_local_mods(game_dir: &Path) -> Vec<LocalMod> {
    let mods_dir = game_dir.join("mods");
    let Ok(entries) = fs::read_dir(&mods_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<(String, PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if name.starts_with('.') || !lower.ends_with(".jar") {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        paths.push((name, path, size));
    }
    paths.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    paths
        .into_iter()
        .map(|(file_name, path, size)| {
            let sha512 = sha512_file(&path).ok();
            let (mod_id, mod_version) = inspect_jar_meta(&path);
            LocalMod {
                file_name,
                size,
                sha512,
                mod_id,
                mod_version,
            }
        })
        .collect()
}

fn classify_mods(
    instance: &LauncherInstanceSummary,
    locals: &[LocalMod],
    versions: &HashMap<String, ContentVersion>,
    projects: &HashMap<String, ProjectDetail>,
) -> Vec<LauncherModDecision> {
    let loader_compat = compatible_loaders(&instance.loader, "mod");
    let can_load_mods = matches!(
        instance.loader.as_str(),
        "fabric" | "quilt" | "forge" | "neoforge"
    );
    let mut decisions: Vec<LauncherModDecision> = Vec::new();
    let mut version_dates: HashMap<String, String> = HashMap::new();
    for v in versions.values() {
        version_dates.insert(v.id.clone(), v.date_published.clone());
    }

    for lm in locals {
        let mut version: Option<ContentVersion> = None;
        let mut project: Option<&ProjectDetail> = None;
        if let Some(hash) = lm.sha512.as_ref() {
            if let Some(v) = versions.get(hash) {
                version = Some(v.clone());
                project = projects.get(&v.project_id);
            }
        }
        let mut d = LauncherModDecision {
            file_name: lm.file_name.clone(),
            title: lm
                .mod_id
                .clone()
                .map(|id| id.replace(['_', '-'], " "))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| pretty_mod_title(&lm.file_name)),
            version: lm.mod_version.clone(),
            project_id: None,
            version_id: None,
            icon_url: None,
            decision: "unverified".into(),
            remove: false,
            reason: String::new(),
            size: lm.size,
            verified: false,
            client_side: None,
            server_side: None,
            matched_by: "none".into(),
        };

        if let Some(ver) = version.as_ref() {
            d.project_id = Some(ver.project_id.clone());
            d.version_id = Some(ver.id.clone());
            if !ver.version_number.is_empty() {
                d.version = Some(ver.version_number.clone());
            }
            d.matched_by = "modrinth".into();
            d.verified = true;
            if let Some(proj) = project {
                d.title = proj.title.clone();
                d.icon_url = proj.icon_url.clone();
                d.client_side = Some(proj.client_side.clone());
                d.server_side = Some(proj.server_side.clone());
                if proj.project_type != "mod" {
                    d.decision = "wrong-loader".into();
                    d.remove = true;
                    d.reason = format!(
                        "This file is a {} ({}) rather than a mod and cannot run in the server's mods folder.",
                        proj.project_type, proj.title
                    );
                } else if !can_load_mods {
                    d.decision = "wrong-loader".into();
                    d.remove = true;
                    d.reason = format!(
                        "{} does not load mods. Only Fabric, Quilt, Forge and NeoForge instances can use this mod on a server.",
                        loader_label(&instance.loader)
                    );
                } else if proj.server_side == "unsupported" {
                    d.decision = "client-only".into();
                    d.remove = true;
                    d.reason = "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server.".into();
                } else if !ver.loaders.is_empty()
                    && !ver.loaders.iter().any(|l| loader_compat.contains(l))
                {
                    d.decision = "wrong-loader".into();
                    d.remove = true;
                    d.reason = format!(
                        "This build is for {} but the instance uses {}. It would fail to load on the server.",
                        ver.loaders.join(", "),
                        loader_label(&instance.loader)
                    );
                } else {
                    d.decision = "keep".into();
                    d.remove = false;
                    d.reason = if proj.server_side == "optional" {
                        "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries.".into()
                    } else {
                        "Server-compatible — Modrinth marks the server side as required; kept."
                            .into()
                    };
                }
            } else if !can_load_mods {
                d.decision = "wrong-loader".into();
                d.remove = true;
                d.reason = format!(
                    "{} does not load mods on a dedicated server.",
                    loader_label(&instance.loader)
                );
            } else if !ver.loaders.is_empty()
                && !ver.loaders.iter().any(|l| loader_compat.contains(l))
            {
                d.decision = "wrong-loader".into();
                d.remove = true;
                d.reason = format!(
                    "This build is for {} but the instance uses {}; project details could not be checked, but the loader mismatch is clear.",
                    ver.loaders.join(", "),
                    loader_label(&instance.loader)
                );
            } else if let Some(pat) = client_only_hint(&lm.file_name) {
                d.decision = "client-only".into();
                d.remove = true;
                d.matched_by = "filename".into();
                d.verified = false;
                d.reason = format!(
                    "Looks like a client-only mod (matched “{pat}” in its filename). Project details were unavailable from Modrinth, so this was decided by filename."
                );
            } else {
                d.decision = "unverified".into();
                d.remove = false;
                if d.title.trim().is_empty() {
                    d.title = pretty_mod_title(&lm.file_name);
                }
                d.reason = "Identified on Modrinth, but project details could not be loaded; kept so nothing the server needs is lost.".into();
            }
        } else if !can_load_mods {
            d.decision = "wrong-loader".into();
            d.remove = true;
            d.reason = format!(
                "{} does not load mods. Only Fabric, Quilt, Forge and NeoForge instances can use mods on a server.",
                loader_label(&instance.loader)
            );
        } else if let Some(pat) = client_only_hint(&lm.file_name) {
            d.decision = "client-only".into();
            d.remove = true;
            d.matched_by = "filename".into();
            d.reason = format!(
                "Known client-only mod (matched “{pat}” in its filename). Not found on Modrinth for verification."
            );
        } else {
            d.decision = "unverified".into();
            d.remove = false;
            d.reason = "Not identified on Modrinth — kept to avoid removing something the server needs. You can exclude it manually if you know it is client-only.".into();
        }
        decisions.push(d);
    }

    // Duplicate detection: identified mods are grouped by Modrinth project id,
    // unidentified jars by their mod id from fabric.mod.json / mods.toml.
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, d) in decisions.iter().enumerate() {
        if d.remove {
            continue;
        }
        let key = if let Some(pid) = d.project_id.as_ref() {
            Some(format!("project:{pid}"))
        } else {
            locals
                .get(i)
                .and_then(|lm| lm.mod_id.as_ref())
                .map(|id| format!("local:{}", id.to_lowercase()))
        };
        if let Some(key) = key {
            groups.entry(key).or_default().push(i);
        }
    }
    for (_, mut idxs) in groups {
        if idxs.len() < 2 {
            continue;
        }
        idxs.sort_by(|&a, &b| {
            let da = decisions[a]
                .version_id
                .as_ref()
                .and_then(|vid| version_dates.get(vid))
                .cloned()
                .unwrap_or_default();
            let db = decisions[b]
                .version_id
                .as_ref()
                .and_then(|vid| version_dates.get(vid))
                .cloned()
                .unwrap_or_default();
            let va = decisions[a].version.clone().unwrap_or_default();
            let vb = decisions[b].version.clone().unwrap_or_default();
            db.cmp(&da)
                .then_with(|| compare_versions(&vb, &va))
                .then_with(|| decisions[b].size.cmp(&decisions[a].size))
                .then_with(|| decisions[a].file_name.cmp(&decisions[b].file_name))
        });
        let keep_idx = idxs[0];
        let kept_title = decisions[keep_idx].title.clone();
        let kept_file = decisions[keep_idx].file_name.clone();
        for &j in &idxs[1..] {
            decisions[j].decision = "duplicate".into();
            decisions[j].remove = true;
            decisions[j].reason = format!(
                "Duplicate of “{kept_title}” ({kept_file}) — only the newest copy of this mod is included."
            );
        }
    }

    decisions.sort_by(|a, b| {
        a.remove
            .cmp(&b.remove)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
    decisions
}

fn build_analysis(
    instance: &LauncherInstanceSummary,
    mods: Vec<LauncherModDecision>,
    dirs_to_copy: Vec<String>,
    warnings: Vec<String>,
) -> LauncherInstanceAnalysis {
    let count = |name: &str| mods.iter().filter(|m| m.decision == name).count() as u32;
    let remove_count = mods.iter().filter(|m| m.remove).count() as u32;
    let keep_count = mods.len() as u32 - remove_count;
    LauncherInstanceAnalysis {
        instance: instance.clone(),
        keep_count,
        remove_count,
        client_only_count: count("client-only"),
        duplicate_count: count("duplicate"),
        wrong_loader_count: count("wrong-loader"),
        unverified_count: count("unverified"),
        mods,
        dirs_to_copy,
        warnings,
    }
}

pub async fn analyze_instance(
    app: &AppHandle,
    state: &Arc<AppState>,
    path: &str,
) -> Result<LauncherInstanceAnalysis, String> {
    emit_scan_progress(
        app,
        path,
        "metadata",
        "Reading launcher instance metadata…",
        3,
    );
    let instance = instance_for_path(path)?;
    let game_dir = PathBuf::from(&instance.game_dir);
    let dirs_to_copy: Vec<String> = EXTRA_DIRS
        .iter()
        .filter(|d| game_dir.join(d).is_dir())
        .map(|d| d.to_string())
        .collect();
    let mut warnings: Vec<String> = Vec::new();
    if !instance.supported {
        return Err(instance
            .issue
            .clone()
            .unwrap_or_else(|| "This launcher instance cannot be imported into a server".into()));
    }
    let game_for_scan = game_dir.clone();
    emit_scan_progress(
        app,
        path,
        "hashing",
        "Reading mod jars and computing SHA-512 hashes…",
        8,
    );
    let locals = tokio::task::spawn_blocking(move || list_local_mods(&game_for_scan))
        .await
        .map_err(|e| format!("Could not read mods folder: {e}"))?;
    if locals.is_empty() {
        emit_scan_progress(app, path, "done", "No mods found in this instance", 100);
        let analysis = build_analysis(&instance, Vec::new(), dirs_to_copy, warnings);
        cache_analysis(&analysis);
        return Ok(analysis);
    }

    // 1) Identify exact files via Modrinth's hash lookup.
    emit_scan_progress(
        app,
        path,
        "lookup",
        &format!(
            "Identifying {} mod{} on Modrinth…",
            locals.len(),
            if locals.len() == 1 { "" } else { "s" }
        ),
        14,
    );
    let mut hashes: Vec<String> = locals.iter().filter_map(|m| m.sha512.clone()).collect();
    hashes.sort();
    hashes.dedup();
    let mut versions: HashMap<String, ContentVersion> = HashMap::new();
    for (idx, chunk) in hashes.chunks(100).enumerate() {
        match modrinth::version_files_lookup(&state.client, chunk).await {
            Ok(map) => versions.extend(map),
            Err(e) => {
                warnings.push(format!(
                    "Modrinth identification is unavailable ({e}). Client-only mods were detected by filename heuristics only."
                ));
                break;
            }
        }
        let pct = 14 + (((idx + 1) * 100 / hashes.chunks(100).len().max(1)) as u32) * 20 / 100;
        emit_scan_progress(
            app,
            path,
            "lookup",
            &format!(
                "Identified {}/{} mod files on Modrinth…",
                ((idx + 1) * 100).min(hashes.len()),
                hashes.len()
            ),
            pct.min(34),
        );
    }

    // 2) Fetch project details for server_side / client_side / proper titles.
    let mut project_ids: Vec<String> = versions
        .values()
        .map(|v| v.project_id.clone())
        .filter(|id| !id.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    project_ids.sort();
    let mut projects: HashMap<String, ProjectDetail> = HashMap::new();
    let total_projects = project_ids.len().max(1);
    let mut done_projects = 0usize;
    for chunk in project_ids.chunks(25) {
        emit_scan_progress(
            app,
            path,
            "projects",
            &format!(
                "Checking server compatibility for {} mod project{} ({}/{})…",
                project_ids.len(),
                if project_ids.len() == 1 { "" } else { "s" },
                done_projects,
                project_ids.len()
            ),
            36 + ((done_projects * 52 / total_projects) as u32).min(52),
        );
        let map = modrinth::projects(&state.client, chunk).await;
        let before = projects.len();
        projects.extend(map);
        done_projects += chunk.len();
        if projects.len() == before && !chunk.is_empty() {
            warnings.push("Some project details could not be loaded from Modrinth; those mods are kept unless another rule applies.".into());
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    if !versions.is_empty() && projects.is_empty() {
        warnings.push("Could not load project details from Modrinth; client-only detection fell back to filename rules where possible.".into());
    }

    emit_scan_progress(
        app,
        path,
        "classify",
        "Classifying mods and removing client-only, duplicate and wrong-loader jars…",
        94,
    );
    let mods = classify_mods(&instance, &locals, &versions, &projects);
    let analysis = build_analysis(&instance, mods, dirs_to_copy, warnings);
    cache_analysis(&analysis);
    emit_scan_progress(app, path, "done", "Analysis complete", 100);
    Ok(analysis)
}

#[tauri::command]
pub async fn analyze_launcher_instance(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<LauncherInstanceAnalysis, String> {
    let state = state.inner().clone();
    analyze_instance(&app, &state, &path).await
}

// ---------------------------------------------------------------------------
// Server creation integration
// ---------------------------------------------------------------------------

fn ensure_plain_file_name(name: &str) -> Result<(), String> {
    let p = Path::new(name);
    if name.is_empty()
        || p.file_name().and_then(|n| n.to_str()) != Some(name)
        || name.contains(['/', '\\'])
    {
        return Err(format!("Refusing to copy unsafe mod filename: {name}"));
    }
    Ok(())
}

fn copy_dir_recursive(source: &Path, dest_root: &Path) -> Result<u32, String> {
    let mut copied = 0u32;
    for entry in WalkDir::new(source)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(source) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() {
            continue;
        }
        let dest = safe_join(dest_root, &rel_str)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create folder for {rel_str}: {e}"))?;
        }
        fs::copy(path, &dest)
            .map_err(|e| format!("Could not copy {rel_str} from instance: {e}"))?;
        copied += 1;
    }
    Ok(copied)
}

/// Resolves loader/version from a launcher instance, auto-filters its mods and
/// stages an import plan for `apply_launcher_instance`.
pub async fn prepare_launcher_instance(
    app: &AppHandle,
    state: &Arc<AppState>,
    cfg: &mut ServerConfig,
    req: &CreateServerRequest,
) -> Result<(), String> {
    let path = req
        .launcher_instance_path
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or("No launcher instance path was provided")?;
    emit_progress(
        app,
        &cfg.id,
        2,
        "launcher",
        "Reading launcher instance…",
        false,
    );
    let cached = resolve_instance_dir(path)
        .ok()
        .and_then(|dir| cached_analysis(&dir.to_string_lossy()));
    let analysis = match cached {
        Some(analysis) => analysis,
        None => analyze_instance(app, state, path).await?,
    };
    let inst = &analysis.instance;
    if !inst.supported {
        return Err(inst
            .issue
            .clone()
            .unwrap_or_else(|| "This launcher instance cannot be imported".into()));
    }
    cfg.loader = inst.loader.clone();
    cfg.loader_version = if inst.loader == "vanilla" {
        Some(inst.mc_version.clone())
    } else {
        inst.loader_version.clone()
    };
    cfg.mc_version = inst.mc_version.clone();

    let selected: Option<HashSet<String>> = req
        .launcher_selected_mods
        .as_ref()
        .map(|list| list.iter().cloned().collect());
    let include_mods: Vec<LauncherModDecision> = analysis
        .mods
        .iter()
        .filter(|m| match &selected {
            Some(set) => set.contains(&m.file_name),
            None => !m.remove,
        })
        .cloned()
        .collect();

    let source_label = inst.launcher_name.clone();
    let marker = format!("launcher:{}", inst.launcher);
    cfg.modpack = Some(ModpackRef {
        project_id: None,
        version_id: marker,
        title: inst.name.clone(),
        version_number: Some(source_label.clone()),
        icon_url: None,
    });
    if cfg.notes.trim().is_empty() {
        let mut notes = format!(
            "Imported from {source_label} instance \"{}\" ({} {}). {} server mods kept",
            inst.name,
            loader_label(&inst.loader),
            inst.mc_version,
            include_mods.len()
        );
        if analysis.remove_count > 0 {
            let mut parts: Vec<String> = Vec::new();
            if analysis.client_only_count > 0 {
                parts.push(format!("{} client-only", analysis.client_only_count));
            }
            if analysis.duplicate_count > 0 {
                parts.push(format!("{} duplicate", analysis.duplicate_count));
            }
            if analysis.wrong_loader_count > 0 {
                parts.push(format!(
                    "{} loader-incompatible",
                    analysis.wrong_loader_count
                ));
            }
            notes.push_str(&format!("; automatically removed {}", parts.join(", ")));
        }
        if analysis.unverified_count > 0 {
            notes.push_str(&format!(
                "; {} unverified mod(s) kept",
                analysis.unverified_count
            ));
        }
        notes.push('.');
        cfg.notes = notes;
    }

    let plan = LauncherImportPlan {
        source_launcher: inst.launcher.clone(),
        source_label,
        instance_name: inst.name.clone(),
        game_dir: inst.game_dir.clone(),
        mods_dir: PathBuf::from(&inst.game_dir)
            .join("mods")
            .to_string_lossy()
            .to_string(),
        include_mods,
        extra_dirs: analysis.dirs_to_copy.clone(),
        total_mods: analysis.mods.len() as u32,
        kept_mods: analysis.mods.len() as u32 - analysis.remove_count,
        removed_mods: analysis.remove_count,
        removed_client_only: analysis.client_only_count,
        removed_duplicates: analysis.duplicate_count,
        removed_wrong_loader: analysis.wrong_loader_count,
    };
    let fable = state.server_dir(&cfg.id)?.join(".fable");
    fs::create_dir_all(&fable).map_err(|e| format!("Could not stage import plan: {e}"))?;
    let plan_json = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
    fs::write(fable.join("import-plan.json"), plan_json)
        .map_err(|e| format!("Could not stage import plan: {e}"))?;
    emit_progress(
        app,
        &cfg.id,
        8,
        "launcher",
        &format!(
            "Importing from {} — {} {} ({} mods kept, {} removed)",
            plan.source_label,
            loader_label(&cfg.loader),
            cfg.mc_version,
            plan.include_mods.len(),
            plan.removed_mods
        ),
        false,
    );
    Ok(())
}

fn apply_plan_files(
    state: &AppState,
    cfg: &ServerConfig,
    dir: &Path,
    plan: &LauncherImportPlan,
) -> Result<(), String> {
    let mods_src = PathBuf::from(&plan.mods_dir);
    let mods_dest = dir.join("mods");
    fs::create_dir_all(&mods_dest).map_err(|e| format!("Could not create mods folder: {e}"))?;
    let mut manifest = load_manifest(state, &cfg.id);
    for m in &plan.include_mods {
        ensure_plain_file_name(&m.file_name)?;
        let src = mods_src.join(&m.file_name);
        if !src.is_file() {
            return Err(format!(
                "The mod file '{}' is no longer present in the launcher instance. Go back and refresh the instance analysis.",
                m.file_name
            ));
        }
        let dest = mods_dest.join(&m.file_name);
        fs::copy(&src, &dest).map_err(|e| format!("Could not copy {}: {e}", m.file_name))?;
        if let (Some(pid), Some(vid)) = (m.project_id.as_ref(), m.version_id.as_ref()) {
            let rel_path = format!("mods/{}", m.file_name);
            manifest
                .entries
                .retain(|e| e.rel_path != rel_path && e.project_id != *pid);
            manifest.entries.push(ContentEntry {
                project_id: pid.clone(),
                version_id: vid.clone(),
                project_type: "mod".into(),
                title: m.title.clone(),
                filename: m.file_name.clone(),
                rel_path,
                version_number: m.version.clone().unwrap_or_else(|| "unknown".into()),
                installed_at: now_iso(),
                icon_url: m.icon_url.clone(),
            });
        }
    }
    for extra in &plan.extra_dirs {
        if !EXTRA_DIRS.contains(&extra.as_str()) {
            continue;
        }
        let src = PathBuf::from(&plan.game_dir).join(extra);
        if src.is_dir() {
            // Preserve the top-level folder name (config/…, kubejs/…, scripts/…).
            copy_dir_recursive(&src, &dir.join(extra))?;
        }
    }
    save_manifest(state, &cfg.id, &manifest)?;
    Ok(())
}

pub async fn apply_launcher_instance(
    app: &AppHandle,
    state: &Arc<AppState>,
    cfg: &ServerConfig,
) -> Result<(), String> {
    let dir = state.server_dir(&cfg.id)?;
    let plan_path = dir.join(".fable").join("import-plan.json");
    if !plan_path.exists() {
        return Ok(());
    }
    let text = fs::read_to_string(&plan_path)
        .map_err(|e| format!("Could not read staged import plan: {e}"))?;
    let plan: LauncherImportPlan =
        serde_json::from_str(&text).map_err(|e| format!("Invalid staged import plan: {e}"))?;
    emit_progress(
        app,
        &cfg.id,
        89,
        "launcher",
        &format!(
            "Copying {} server-compatible mod(s) and {} config folder(s)…",
            plan.include_mods.len(),
            plan.extra_dirs.len()
        ),
        false,
    );
    apply_plan_files(state, cfg, &dir, &plan)?;
    let _ = fs::remove_file(&plan_path);
    emit_progress(
        app,
        &cfg.id,
        96,
        "launcher",
        &format!(
            "Copied {} mod(s) and {} config folder(s) from {}",
            plan.include_mods.len(),
            plan.extra_dirs.len(),
            plan.source_label
        ),
        false,
    );
    let _ = &plan.source_launcher;
    let _ = &plan.instance_name;
    let _ = (
        plan.total_mods,
        plan.kept_mods,
        plan.removed_mods,
        plan.removed_client_only,
        plan.removed_duplicates,
        plan.removed_wrong_loader,
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "fable-launcher-test-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn make_prism_instance(root: &Path, name: &str, pack: &str) -> PathBuf {
        let inst = root.join(name);
        fs::create_dir_all(inst.join(".minecraft/mods")).unwrap();
        write(
            &inst.join("instance.cfg"),
            &format!("[General]\nInstanceType=OneSix\nname={name}\n"),
        );
        write(&inst.join("mmc-pack.json"), pack);
        inst
    }

    #[test]
    fn parses_prism_forge_instance_with_components() {
        let root = temp_dir("prism-forge");
        let inst = make_prism_instance(
            &root,
            "Create Pack",
            r#"{"formatVersion":1,"components":[
                {"uid":"net.minecraft","version":"1.20.1"},
                {"uid":"net.minecraftforge","version":"1.20.1-47.2.0"},
                {"uid":"org.lwjgl3","version":"3.3.3"}
            ]}"#,
        );
        write(&inst.join(".minecraft/mods/create-1.20.1.jar"), "jar");
        write(&inst.join(".minecraft/mods/disabled.jar.disabled"), "jar");
        write(&inst.join(".minecraft/config/create.toml"), "x=1");
        let s = detect_prism(&inst).expect("prism instance should be parsed");
        assert_eq!(s.launcher, "prism");
        assert_eq!(s.name, "Create Pack");
        assert_eq!(s.mc_version, "1.20.1");
        assert_eq!(s.loader, "forge");
        assert_eq!(s.loader_version.as_deref(), Some("47.2.0"));
        assert_eq!(s.mod_count, 1);
        assert!(s.supported, "{:?}", s.issue);
        assert!(s.game_dir.ends_with(".minecraft"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_prism_patches_fallback_and_custom_game_dir() {
        let root = temp_dir("prism-patches");
        let inst = root.join("Fabric Pack");
        fs::create_dir_all(inst.join("minecraft/mods")).unwrap();
        fs::create_dir_all(inst.join("patches")).unwrap();
        write(
            &inst.join("instance.cfg"),
            "name=Fabric Pack\nOverrideGameDir=true\nGameDir=minecraft\n",
        );
        write(
            &inst.join("mmc-pack.json"),
            r#"{"formatVersion":1,"components":[]}"#,
        );
        write(
            &inst.join("patches/net.minecraft.json"),
            r#"{"uid":"net.minecraft","version":"1.21.1"}"#,
        );
        write(
            &inst.join("patches/net.fabricmc.fabric-loader.json"),
            r#"{"uid":"net.fabricmc.fabric-loader","version":"0.16.9"}"#,
        );
        write(&inst.join("minecraft/mods/sodium-fabric.jar"), "jar");
        let s = detect_prism(&inst).expect("prism instance should be parsed");
        assert_eq!(s.mc_version, "1.21.1");
        assert_eq!(s.loader, "fabric");
        assert_eq!(s.loader_version.as_deref(), Some("0.16.9"));
        assert!(s.game_dir.ends_with("minecraft"));
        assert_eq!(s.mod_count, 1);
        assert!(s.supported);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_atlauncher_instance_json_direct_layout() {
        let root = temp_dir("atlauncher");
        let inst = root.join("ATM Test");
        fs::create_dir_all(inst.join("mods")).unwrap();
        fs::create_dir_all(inst.join("config")).unwrap();
        fs::write(inst.join("mods/jei.jar"), "jar").unwrap();
        write(
            &inst.join("instance.json"),
            r#"{"id":"1.21.1","launcher":{"name":"ATM Test","pack":"All the Mods","version":"2.1.0","loaderVersion":{"type":"NeoForge","version":"21.1.200","rawVersion":"21.1.200"}}}"#,
        );
        let s = detect_atlauncher(&inst).expect("ATLauncher instance should be parsed");
        assert_eq!(s.launcher, "atlauncher");
        assert_eq!(s.launcher_name, "ATLauncher");
        assert_eq!(s.name, "ATM Test");
        assert_eq!(s.mc_version, "1.21.1");
        assert_eq!(s.loader, "neoforge");
        assert_eq!(s.loader_version.as_deref(), Some("21.1.200"));
        assert_eq!(s.mod_count, 1);
        assert_eq!(s.pack_name.as_deref(), Some("All the Mods"));
        assert_eq!(s.pack_version.as_deref(), Some("2.1.0"));
        assert!(s.supported);
        assert_eq!(PathBuf::from(&s.game_dir), inst);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn atlauncher_forge_prefix_and_legacy_fabric_issue() {
        let root = temp_dir("atlauncher2");
        let inst = root.join("Legacy");
        fs::create_dir_all(&inst).unwrap();
        write(
            &inst.join("instance.json"),
            r#"{"id":"1.20.1","launcher":{"name":"Forge Pack","loaderVersion":{"type":"Forge","version":"1.20.1-47.3.0"}}}"#,
        );
        let s = detect_atlauncher(&inst).unwrap();
        assert_eq!(s.loader, "forge");
        assert_eq!(s.loader_version.as_deref(), Some("47.3.0"));
        assert!(s.supported);

        write(
            &inst.join("instance.json"),
            r#"{"id":"1.20.1","launcher":{"name":"Old Fabric","loaderVersion":{"type":"LegacyFabric","version":"0.15.0"}}}"#,
        );
        let s = detect_atlauncher(&inst).unwrap();
        assert!(!s.supported);
        assert!(s.issue.unwrap().to_lowercase().contains("legacy fabric"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scans_container_folder_and_direct_instance() {
        let root = temp_dir("containers");
        let p = make_prism_instance(
            &root,
            "Prism One",
            r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.9"}]}"#,
        );
        let at = root.join("AT One");
        fs::create_dir_all(&at).unwrap();
        write(
            &at.join("instance.json"),
            r#"{"id":"1.20.1","launcher":{"name":"AT One","loaderVersion":{"type":"Forge","version":"47.2.0"}}}"#,
        );
        write(&root.join("not-an-instance.txt"), "x");
        fs::create_dir_all(root.join("random-folder")).unwrap();

        let list = scan_folder_instances(root.to_str().unwrap()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].launcher, "atlauncher");
        assert_eq!(list[1].launcher, "prism");

        let direct = scan_folder_instances(p.to_str().unwrap()).unwrap();
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].name, "Prism One");

        // Selecting the game directory inside a Prism instance resolves the parent.
        let via_game_dir = scan_folder_instances(p.join(".minecraft").to_str().unwrap()).unwrap();
        assert_eq!(via_game_dir.len(), 1);
        assert_eq!(via_game_dir[0].name, "Prism One");

        // Selecting a launcher root containing `instances/` works too.
        let launcher_root = temp_dir("launcher-root");
        make_prism_instance(
            &launcher_root.join("instances"),
            "Nested Prism",
            r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#,
        );
        let nested = scan_folder_instances(launcher_root.to_str().unwrap()).unwrap();
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].name, "Nested Prism");
        assert_eq!(nested[0].loader, "vanilla");

        let empty = temp_dir("empty");
        assert!(scan_folder_instances(empty.to_str().unwrap()).is_err());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&launcher_root);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn client_only_filename_heuristics_are_token_based() {
        assert_eq!(
            client_only_hint("sodium-fabric-0.5.8+mc1.20.1.jar").as_deref(),
            Some("sodium")
        );
        assert_eq!(
            client_only_hint("Iris-1.20.1-1.6.5.jar").as_deref(),
            Some("iris")
        );
        assert_eq!(
            client_only_hint("[1.20.1] EntityCulling-Forge-1.6.6.jar").as_deref(),
            Some("entityculling")
        );
        assert_eq!(
            client_only_hint("reeses-sodium-options-forge-1.7.0.jar").as_deref(),
            Some("reesessodiumoptions")
        );
        assert_eq!(
            client_only_hint("mouse-tweaks-2.25-forge.jar").as_deref(),
            Some("mousetweaks")
        );
        // Server-side / dual-side mods must not match.
        assert_eq!(client_only_hint("lithium-fabric-0.12.1.jar"), None);
        assert_eq!(client_only_hint("ferritecore-6.0.1-forge.jar"), None);
        assert_eq!(client_only_hint("create-1.20.1-0.5.1.f.jar"), None);
        assert_eq!(client_only_hint("jei-1.20.1-forge-15.2.0.27.jar"), None);
    }

    fn decision(file: &str, decision: &str, remove: bool) -> LauncherModDecision {
        LauncherModDecision {
            file_name: file.into(),
            title: file.trim_end_matches(".jar").into(),
            version: Some("1.0.0".into()),
            project_id: Some(format!("pid-{file}")),
            version_id: Some(format!("vid-{file}")),
            icon_url: None,
            decision: decision.into(),
            remove,
            reason: String::new(),
            size: 1000,
            verified: true,
            client_side: None,
            server_side: None,
            matched_by: "modrinth".into(),
        }
    }

    fn version_json(
        id: &str,
        project: &str,
        number: &str,
        published: &str,
        loaders: &[&str],
    ) -> Value {
        serde_json::json!({
            "id": id, "project_id": project, "name": format!("{project} {number}"), "version_number": number,
            "version_type": "release", "game_versions": ["1.20.1"], "loaders": loaders,
            "date_published": published, "downloads": 100, "changelog": null,
            "dependencies": [], "files": [{"filename": format!("{project}-{number}.jar"), "url": "https://example.invalid/x.jar", "primary": true, "size": 1000, "hashes": {}}]
        })
    }

    fn project_json(id: &str, title: &str, kind: &str, client: &str, server: &str) -> Value {
        serde_json::json!({
            "id": id, "slug": id, "title": title, "description": "", "body": "", "icon_url": null,
            "project_type": kind, "downloads": 1, "followers": 1, "categories": [], "loaders": [],
            "game_versions": ["1.20.1"], "client_side": client, "server_side": server
        })
    }

    #[test]
    fn classification_removes_client_only_wrong_loader_and_duplicates() {
        let inst = LauncherInstanceSummary {
            launcher: "prism".into(),
            launcher_name: "Prism Launcher".into(),
            path: "/tmp/inst".into(),
            game_dir: "/tmp/inst/.minecraft".into(),
            name: "Test".into(),
            mc_version: "1.20.1".into(),
            loader: "forge".into(),
            loader_version: Some("47.2.0".into()),
            mod_count: 0,
            supported: true,
            issue: None,
            pack_name: None,
            pack_version: None,
        };
        let locals = vec![
            LocalMod {
                file_name: "create-new.jar".into(),
                size: 500,
                sha512: Some("h-new".into()),
                mod_id: None,
                mod_version: None,
            },
            LocalMod {
                file_name: "create-old.jar".into(),
                size: 500,
                sha512: Some("h-old".into()),
                mod_id: None,
                mod_version: None,
            },
            LocalMod {
                file_name: "sodium.jar".into(),
                size: 900,
                sha512: Some("h-sodium".into()),
                mod_id: None,
                mod_version: None,
            },
            LocalMod {
                file_name: "fabric-only.jar".into(),
                size: 700,
                sha512: Some("h-fabric".into()),
                mod_id: None,
                mod_version: None,
            },
            LocalMod {
                file_name: "searchables-forge.jar".into(),
                size: 300,
                sha512: None,
                mod_id: Some("searchables".into()),
                mod_version: Some("1.0".into()),
            },
            LocalMod {
                file_name: "mystery-server-mod.jar".into(),
                size: 400,
                sha512: Some("h-unknown".into()),
                mod_id: Some("mystery".into()),
                mod_version: Some("2.0".into()),
            },
            LocalMod {
                file_name: "jei-new.jar".into(),
                size: 800,
                sha512: Some("h-jei-new".into()),
                mod_id: None,
                mod_version: None,
            },
            LocalMod {
                file_name: "jei-old.jar".into(),
                size: 800,
                sha512: Some("h-jei-old".into()),
                mod_id: None,
                mod_version: None,
            },
        ];
        let mut versions: HashMap<String, ContentVersion> = HashMap::new();
        for (hash, v) in [
            (
                "h-new",
                version_json(
                    "v-create-new",
                    "create",
                    "0.5.2",
                    "2025-02-01T00:00:00Z",
                    &["forge"],
                ),
            ),
            (
                "h-old",
                version_json(
                    "v-create-old",
                    "create",
                    "0.5.1",
                    "2025-01-01T00:00:00Z",
                    &["forge"],
                ),
            ),
            (
                "h-sodium",
                version_json(
                    "v-sodium",
                    "sodium",
                    "0.6.0",
                    "2025-02-01T00:00:00Z",
                    &["forge"],
                ),
            ),
            (
                "h-fabric",
                version_json(
                    "v-fabric",
                    "fabric-mod",
                    "1.0.0",
                    "2025-02-01T00:00:00Z",
                    &["fabric"],
                ),
            ),
            (
                "h-unknown",
                version_json(
                    "v-unknown",
                    "unknown-proj",
                    "2.0.0",
                    "2025-02-01T00:00:00Z",
                    &["forge"],
                ),
            ),
            (
                "h-jei-new",
                version_json(
                    "v-jei-new",
                    "jei",
                    "15.2.0",
                    "2025-03-01T00:00:00Z",
                    &["forge"],
                ),
            ),
            (
                "h-jei-old",
                version_json(
                    "v-jei-old",
                    "jei",
                    "15.1.0",
                    "2025-02-01T00:00:00Z",
                    &["forge"],
                ),
            ),
        ] {
            versions.insert(hash.into(), modrinth::parse_version(&v));
        }
        let mut projects: HashMap<String, ProjectDetail> = HashMap::new();
        for (id, v) in [
            (
                "create",
                project_json("create", "Create", "mod", "required", "required"),
            ),
            (
                "sodium",
                project_json("sodium", "Sodium", "mod", "required", "unsupported"),
            ),
            (
                "fabric-mod",
                project_json("fabric-mod", "Fabric Mod", "mod", "required", "required"),
            ),
            (
                "jei",
                project_json("jei", "Just Enough Items", "mod", "required", "required"),
            ),
        ] {
            // Build ProjectDetail through a minimal conversion.
            let raw = project_json(
                id,
                v["title"].as_str().unwrap(),
                "mod",
                v["client_side"].as_str().unwrap(),
                v["server_side"].as_str().unwrap(),
            );
            let parsed: ProjectDetail = ProjectDetail {
                id: raw["id"].as_str().unwrap().into(),
                slug: raw["slug"].as_str().unwrap().into(),
                title: raw["title"].as_str().unwrap().into(),
                description: String::new(),
                body: String::new(),
                icon_url: None,
                project_type: "mod".into(),
                downloads: 0,
                follows: 0,
                categories: vec![],
                loaders: vec![],
                game_versions: vec!["1.20.1".into()],
                client_side: raw["client_side"].as_str().unwrap().into(),
                server_side: raw["server_side"].as_str().unwrap().into(),
                license: "MIT".into(),
                source_url: None,
                issues_url: None,
                wiki_url: None,
                discord_url: None,
                published: String::new(),
                updated: String::new(),
                gallery: vec![],
            };
            projects.insert(id.into(), parsed);
        }
        let mods = classify_mods(&inst, &locals, &versions, &projects);
        let by_file = |f: &str| mods.iter().find(|m| m.file_name == f).unwrap();
        assert_eq!(by_file("create-new.jar").decision, "keep");
        assert!(!by_file("create-new.jar").remove);
        assert_eq!(by_file("create-old.jar").decision, "duplicate");
        assert!(by_file("create-old.jar").remove);
        assert_eq!(by_file("sodium.jar").decision, "client-only");
        assert!(by_file("sodium.jar").remove);
        assert_eq!(by_file("fabric-only.jar").decision, "wrong-loader");
        assert!(by_file("fabric-only.jar").remove);
        assert_eq!(by_file("searchables-forge.jar").decision, "client-only");
        assert_eq!(by_file("searchables-forge.jar").matched_by, "filename");
        assert!(by_file("searchables-forge.jar").remove);
        assert_eq!(by_file("mystery-server-mod.jar").decision, "unverified");
        assert!(!by_file("mystery-server-mod.jar").remove);
        assert_eq!(by_file("jei-new.jar").decision, "keep");
        assert_eq!(by_file("jei-old.jar").decision, "duplicate");
        let analysis = build_analysis(&inst, mods, vec!["config".into()], vec![]);
        assert_eq!(analysis.keep_count, 3);
        assert_eq!(analysis.remove_count, 5);
        assert_eq!(analysis.client_only_count, 2);
        assert_eq!(analysis.duplicate_count, 2);
        assert_eq!(analysis.wrong_loader_count, 1);
        assert_eq!(analysis.unverified_count, 1);
    }

    #[test]
    fn optical_zip_metadata_is_read() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;
        let root = temp_dir("jar-meta");
        let fabric_jar = root.join("fabric.jar");
        {
            let mut z = ZipWriter::new(File::create(&fabric_jar).unwrap());
            z.start_file("fabric.mod.json", SimpleFileOptions::default())
                .unwrap();
            z.write_all(br#"{"schemaVersion":1,"id":"examplemod","version":"1.2.3"}"#)
                .unwrap();
            z.finish().unwrap();
        }
        assert_eq!(
            inspect_jar_meta(&fabric_jar),
            (Some("examplemod".into()), Some("1.2.3".into()))
        );

        let forge_jar = root.join("forge.jar");
        {
            let mut z = ZipWriter::new(File::create(&forge_jar).unwrap());
            z.start_file("META-INF/mods.toml", SimpleFileOptions::default())
                .unwrap();
            z.write_all(
                b"modLoader=\"javafml\"\n[[mods]]\nmodId=\"forgeexample\"\nversion=\"4.5.6\"\n",
            )
            .unwrap();
            z.finish().unwrap();
        }
        assert_eq!(
            inspect_jar_meta(&forge_jar),
            (Some("forgeexample".into()), Some("4.5.6".into()))
        );
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn apply_plan_copies_only_selected_mods_configs_and_records_manifest() {
        let root = temp_dir("apply-plan");
        let data_dir = root.join("data");
        let instance = root.join("prism-instance");
        fs::create_dir_all(instance.join(".minecraft/mods")).unwrap();
        write(
            &instance.join(".minecraft/mods/create-new.jar"),
            "new-mod-bytes",
        );
        write(
            &instance.join(".minecraft/mods/sodium.jar"),
            "client-only-bytes",
        );
        write(
            &instance.join(".minecraft/config/create-common.toml"),
            "enabled=true\n",
        );
        write(
            &instance.join(".minecraft/config/sub/nested.toml"),
            "nested=1\n",
        );
        write(
            &instance.join(".minecraft/kubejs/server_scripts/example.js"),
            "console.info('hi');\n",
        );
        write(
            &instance.join(".minecraft/saves/world/level.dat"),
            "should-not-be-copied",
        );
        write(&instance.join(".minecraft/options.txt"), "client option");

        let state = AppState::new(data_dir).unwrap();
        let mut cfg = sample_server_for_apply("imported-1");
        cfg.loader = "forge".into();
        cfg.mc_version = "1.20.1".into();
        state.save_server(&cfg).unwrap();
        let server_dir = state.server_dir("imported-1").unwrap();
        fs::create_dir_all(server_dir.join(".fable")).unwrap();

        let mut keep = decision("create-new.jar", "keep", false);
        keep.project_id = Some("create".into());
        keep.version_id = Some("v-create-052".into());
        keep.title = "Create".into();
        keep.version = Some("0.5.2.f".into());
        let skipped_client = decision("sodium.jar", "client-only", true);
        assert!(
            skipped_client.remove,
            "client-only mods are excluded from include_mods"
        );
        let plan = LauncherImportPlan {
            source_launcher: "prism".into(),
            source_label: "Prism Launcher".into(),
            instance_name: "Test Instance".into(),
            game_dir: instance.join(".minecraft").to_string_lossy().to_string(),
            mods_dir: instance
                .join(".minecraft/mods")
                .to_string_lossy()
                .to_string(),
            include_mods: vec![keep],
            extra_dirs: vec!["config".into(), "kubejs".into(), "../saves".into()],
            total_mods: 2,
            kept_mods: 1,
            removed_mods: 1,
            removed_client_only: 1,
            removed_duplicates: 0,
            removed_wrong_loader: 0,
        };
        apply_plan_files(&state, &cfg, &server_dir, &plan).unwrap();

        assert_eq!(
            fs::read_to_string(server_dir.join("mods/create-new.jar")).unwrap(),
            "new-mod-bytes"
        );
        assert!(
            !server_dir.join("mods/sodium.jar").exists(),
            "client-only mod must not be copied"
        );
        assert_eq!(
            fs::read_to_string(server_dir.join("config/create-common.toml")).unwrap(),
            "enabled=true\n"
        );
        assert_eq!(
            fs::read_to_string(server_dir.join("config/sub/nested.toml")).unwrap(),
            "nested=1\n"
        );
        assert!(server_dir
            .join("kubejs/server_scripts/example.js")
            .is_file());
        assert!(
            !server_dir.join("saves").exists(),
            "world saves must not be copied"
        );
        assert!(
            !server_dir.join("options.txt").exists(),
            "client options must not be copied"
        );

        let manifest = load_manifest(&state, "imported-1");
        assert_eq!(manifest.entries.len(), 1);
        assert_eq!(manifest.entries[0].project_id, "create");
        assert_eq!(manifest.entries[0].rel_path, "mods/create-new.jar");
        assert_eq!(manifest.entries[0].version_number, "0.5.2.f");

        drop(state);
        let _ = fs::remove_dir_all(&root);
    }

    fn sample_server_for_apply(id: &str) -> ServerConfig {
        ServerConfig {
            id: id.into(),
            name: "Imported".into(),
            loader: "forge".into(),
            loader_version: Some("47.2.0".into()),
            mc_version: "1.20.1".into(),
            java_path: "java".into(),
            java_major: Some(17),
            memory_min_mb: 1024,
            memory_max_mb: 2048,
            port: 25599,
            eula_accepted: true,
            jvm_args: String::new(),
            jar_file: "run.sh".into(),
            launch_kind: "run_script".into(),
            modpack: None,
            created_at: now_iso(),
            last_started_at: None,
            auto_start: false,
            auto_restart: false,
            auto_restart_delay_secs: 10,
            notes: String::new(),
        }
    }
}
