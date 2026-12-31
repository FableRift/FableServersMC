//! Importing an already-created Minecraft server folder.
//!
//! The folder is taken over as-is: no server software is downloaded and no world,
//! config or mod files are rewritten (apart from setting the chosen port in
//! `server.properties` and accepting the EULA in `eula.txt`). Loader, version and
//! launch method are detected from run scripts, libraries, server jars, logs and
//! `server.properties`, then stored in SQLite.

use crate::java::probe_java;
use crate::models::*;
use crate::properties::read_property_pairs;
use crate::servers::port_free;
use crate::state::AppState;
use crate::util::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tauri::{AppHandle, State};
use walkdir::WalkDir;
use zip::ZipArchive;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExistingServerInfo {
    pub path: String,
    pub name: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub mc_version: String,
    pub port: u16,
    pub motd: Option<String>,
    pub max_players: Option<u32>,
    pub level_name: Option<String>,
    pub eula_accepted: bool,
    pub jar_file: String,
    pub launch_kind: String,
    /// Script files found in the server root that can be selected as a custom startup script.
    pub startup_scripts: Vec<String>,
    pub mods_count: u32,
    pub plugins_count: u32,
    pub worlds: Vec<String>,
    pub total_size_bytes: u64,
    pub supported: bool,
    pub issue: Option<String>,
    pub evidence: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ImportExistingServerRequest {
    pub id: String,
    pub name: String,
    pub source_path: String,
    /// "move" (move the folder into Fable's data directory) or "copy" (keep the original).
    pub mode: String,
    #[serde(default = "default_java")]
    pub java_path: String,
    pub memory_min_mb: u32,
    pub memory_max_mb: u32,
    pub port: u16,
    pub eula_accepted: bool,
    #[serde(default)]
    pub jvm_args: String,
    /// Optional user-selected startup script (relative path, filename, or absolute path inside the server folder).
    #[serde(default)]
    pub startup_script: Option<String>,
}

// ---------------------------------------------------------------------------
// JAR inspection
// ---------------------------------------------------------------------------

#[derive(Default, Debug, Clone)]
struct JarInspection {
    main_class: Option<String>,
    implementation_title: Option<String>,
    implementation_version: Option<String>,
    version_json_id: Option<String>,
    java_version: Option<u32>,
    fabric_loader: Option<String>,
    quilt_loader: Option<String>,
    game_version: Option<String>,
    has_quilt_class: bool,
}

fn read_zip_entry(zip: &mut ZipArchive<File>, name: &str, limit: u64) -> Option<String> {
    let entry = zip.by_name(name).ok()?;
    let mut text = String::new();
    entry.take(limit).read_to_string(&mut text).ok()?;
    Some(text)
}

fn parse_manifest_fields(text: &str) -> HashMap<String, String> {
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut last_key: Option<String> = None;
    for raw in text.lines() {
        if raw.starts_with(' ') {
            if let Some(key) = &last_key {
                if let Some(value) = fields.get_mut(key) {
                    value.push_str(raw.trim());
                }
            }
            continue;
        }
        if let Some((key, value)) = raw.split_once(':') {
            let k = key.trim().to_lowercase();
            fields.insert(k.clone(), value.trim().to_string());
            last_key = Some(k);
        }
    }
    fields
}

fn inspect_jar(path: &Path) -> Option<JarInspection> {
    let file = File::open(path).ok()?;
    let mut zip = ZipArchive::new(file).ok()?;
    let mut insp = JarInspection::default();
    if let Some(manifest) = read_zip_entry(&mut zip, "META-INF/MANIFEST.MF", 128 * 1024) {
        let fields = parse_manifest_fields(&manifest);
        insp.main_class = fields.get("main-class").cloned();
        insp.implementation_title = fields.get("implementation-title").cloned();
        insp.implementation_version = fields.get("implementation-version").cloned();
    }
    if let Some(version_text) = read_zip_entry(&mut zip, "version.json", 128 * 1024) {
        if let Ok(v) = serde_json::from_str::<Value>(&version_text) {
            insp.version_json_id = non_empty(v.get("id").and_then(|x| x.as_str()));
            insp.java_version = v
                .get("java_version")
                .and_then(|x| x.as_u64())
                .map(|x| x as u32);
        }
    }
    if let Some(props) = read_zip_entry(&mut zip, "install.properties", 64 * 1024) {
        for raw in props.lines() {
            let Some((k, v)) = raw.split_once('=') else {
                continue;
            };
            let value = non_empty(Some(v));
            match k.trim() {
                "game-version" => insp.game_version = value,
                "fabric-loader-version" => insp.fabric_loader = value,
                "quilt-loader-version" => insp.quilt_loader = value,
                _ => {}
            }
        }
    }
    insp.has_quilt_class = zip
        .by_name("org/quiltmc/loader/impl/launch/server/QuiltServerLauncher.class")
        .is_ok()
        || zip
            .by_name("org/quiltmc/loader/impl/launch/server/QuiltServerLauncher$1.class")
            .is_ok();
    Some(insp)
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn looks_like_mc_version(token: &str) -> bool {
    let mut has_digit = false;
    for c in token.chars() {
        if c.is_ascii_digit() {
            has_digit = true;
        } else if !matches!(c, '.' | '-' | 'w' | 'a' | 'b' | 'c' | 'e' | 'p' | 'r' | '_')
            && !c.is_ascii_alphabetic()
        {
            return false;
        }
    }
    has_digit && (token.starts_with("1.") || token.starts_with("26.") || token.contains('w'))
}

fn hint_from_name(file_name: &str) -> Option<(String, Option<String>, Option<String>)> {
    let lower = file_name.to_lowercase();
    let base = lower.strip_suffix(".jar").unwrap_or(&lower);
    if base == "server" || base == "minecraft_server" {
        return None;
    }
    if base == "bungeecord" || base.starts_with("bungeecord-") {
        let build = base.strip_prefix("bungeecord-").and_then(|rest| {
            let last = rest.rsplit('-').next().unwrap_or("");
            if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
                Some(last.to_string())
            } else {
                None
            }
        });
        return Some(("bungeecord".into(), build, Some("latest".into())));
    }
    if base == "paper" || base == "purpur" || base == "folia" {
        return Some((base.to_string(), None, None));
    }
    for (prefix, loader) in [
        ("paper-", "paper"),
        ("purpur-", "purpur"),
        ("folia-", "folia"),
    ] {
        if let Some(rest) = base.strip_prefix(prefix) {
            let parts: Vec<&str> = rest.split('-').collect();
            let mc = parts
                .first()
                .filter(|p| looks_like_mc_version(p))
                .map(|p| p.to_string());
            let build = parts
                .get(1)
                .filter(|p| p.chars().all(|c| c.is_ascii_digit()))
                .map(|p| p.to_string());
            return Some((loader.into(), build, mc));
        }
    }
    if let Some(rest) = base.strip_prefix("velocity-") {
        let (version, build) = match rest.rsplit_once('-') {
            Some((v, b)) if !v.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => {
                (v.to_string(), Some(b.to_string()))
            }
            _ => (rest.to_string(), None),
        };
        return Some(("velocity".into(), build, Some(version)));
    }
    if let Some(rest) = base.strip_prefix("waterfall-") {
        let (version, build) = match rest.rsplit_once('-') {
            Some((v, b)) if !v.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => {
                (v.to_string(), Some(b.to_string()))
            }
            _ => (rest.to_string(), None),
        };
        return Some(("waterfall".into(), build, Some(version)));
    }
    if base == "quilt-server-launch" || base.starts_with("quilt-server-launch") {
        return Some(("quilt".into(), None, None));
    }
    if base.starts_with("fabric-server") {
        // fabric-server-mc.1.21.4-loader.0.16.10-launcher.1.1.1
        let mut mc = None;
        let mut loader_version = None;
        if let Some(pos) = rest_after(base, "mc.") {
            if let Some((mc_part, tail)) = pos.split_once("-loader.") {
                if looks_like_mc_version(mc_part) {
                    mc = Some(mc_part.to_string());
                }
                let ver = tail.split("-launcher").next().unwrap_or(tail);
                let ver = ver.split('-').next().unwrap_or(ver);
                if !ver.is_empty() {
                    loader_version = Some(ver.to_string());
                }
            }
        }
        return Some(("fabric".into(), loader_version, mc));
    }
    if let Some(rest) = base.strip_prefix("forge-") {
        let rest = rest.strip_suffix("-universal").unwrap_or(rest);
        if let Some((mc, ver)) = rest.split_once('-') {
            if looks_like_mc_version(mc) {
                return Some(("forge".into(), Some(ver.to_string()), Some(mc.to_string())));
            }
        }
    }
    if let Some(rest) = base.strip_prefix("neoforge-") {
        let rest = rest.strip_suffix("-universal").unwrap_or(rest);
        let mc = crate::loaders::neoforge_mc(rest);
        if mc.is_some() {
            return Some(("neoforge".into(), Some(rest.to_string()), mc));
        }
    }
    if let Some(rest) = base.strip_prefix("minecraft_server.") {
        return Some(("vanilla".into(), None, Some(rest.to_string())));
    }
    if let Some(rest) = base.strip_prefix("server-") {
        if looks_like_mc_version(rest) {
            return Some(("vanilla".into(), None, Some(rest.to_string())));
        }
    }
    None
}

fn rest_after<'a>(text: &'a str, needle: &str) -> Option<&'a str> {
    text.find(needle).map(|idx| &text[idx + needle.len()..])
}

fn inspection_brand(insp: &JarInspection) -> Option<(String, Option<String>, Option<String>)> {
    let main = insp.main_class.clone().unwrap_or_default().to_lowercase();
    let title = insp
        .implementation_title
        .clone()
        .unwrap_or_default()
        .to_lowercase();
    let mc_from_jar = insp
        .version_json_id
        .clone()
        .or_else(|| insp.game_version.clone());

    if let Some(v) = &insp.fabric_loader {
        return Some(("fabric".into(), Some(v.clone()), mc_from_jar));
    }
    if let Some(v) = &insp.quilt_loader {
        return Some(("quilt".into(), Some(v.clone()), mc_from_jar));
    }
    if main.contains("quiltmc") || insp.has_quilt_class {
        return Some(("quilt".into(), None, mc_from_jar));
    }
    if main.contains("fabricmc") || title.contains("fabric") {
        return Some(("fabric".into(), None, mc_from_jar));
    }
    if main.contains("paperclip") {
        return Some(("paper".into(), None, mc_from_jar));
    }
    if main.contains("velocity") || title.contains("velocity") {
        let ver = insp.implementation_version.clone().or(mc_from_jar.clone());
        return Some(("velocity".into(), None, ver));
    }
    if main.contains("waterfall") || title.contains("waterfall") {
        let ver = insp.implementation_version.clone().or(mc_from_jar.clone());
        return Some(("waterfall".into(), None, ver));
    }
    if main.contains("bungeecord") || main.contains("md_5.bungee") || title.contains("bungeecord") {
        let ver = insp.implementation_version.clone();
        return Some(("bungeecord".into(), ver, Some("latest".into())));
    }
    if main.contains("net.minecraft") || main.contains("bundler") {
        let mut mc = mc_from_jar;
        if mc.is_none() {
            // Old vanilla main class: net.minecraft.server.v1_12_R1.MinecraftServer / net.minecraft.server.1_16_5.MinecraftServer
            if let Some(rest) = main.strip_prefix("net.minecraft.server.") {
                let candidate = rest.split('.').next().unwrap_or("");
                if !candidate.is_empty() && !candidate.eq_ignore_ascii_case("main") {
                    mc = Some(candidate.to_string());
                }
            }
        }
        return Some(("vanilla".into(), None, mc));
    }
    None
}

// ---------------------------------------------------------------------------
// Log facts
// ---------------------------------------------------------------------------

#[derive(Default, Debug, Clone)]
struct LogFacts {
    loader: Option<String>,
    loader_version: Option<String>,
    mc_version: Option<String>,
}

fn token_after(s: &str) -> String {
    s.trim_start()
        .split(|c: char| c.is_whitespace() || c == ',' || c == ']' || c == ')' || c == ';')
        .next()
        .unwrap_or("")
        .trim_matches(|c| c == ',' || c == ']' || c == ')' || c == ':' || c == '.')
        .to_string()
}

fn value_after_marker<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    line.find(marker).map(|i| &line[i + marker.len()..])
}

fn parse_log_facts(text: &str) -> LogFacts {
    let mut facts = LogFacts::default();
    for line in text.lines().rev() {
        // Vanilla / Paper / Purpur / Fabric / Quilt startup line
        if facts.mc_version.is_none() {
            if let Some(rest) = value_after_marker(line, "Starting minecraft server version ") {
                let tok = token_after(rest);
                if looks_like_mc_version(&tok) {
                    facts.mc_version = Some(tok);
                }
            }
        }
        if facts.loader.is_none() {
            if let Some(rest) = value_after_marker(line, "Loading Minecraft ") {
                if let Some((mc_part, tail)) = rest.split_once(" with Fabric Loader ") {
                    facts.mc_version =
                        non_empty(Some(mc_part.split_whitespace().next().unwrap_or("")))
                            .or(facts.mc_version);
                    facts.loader = Some("fabric".into());
                    facts.loader_version = non_empty(Some(token_after(tail).as_str()));
                } else if let Some((mc_part, tail)) = rest.split_once(" with Quilt Loader ") {
                    facts.mc_version =
                        non_empty(Some(mc_part.split_whitespace().next().unwrap_or("")))
                            .or(facts.mc_version);
                    facts.loader = Some("quilt".into());
                    facts.loader_version = non_empty(Some(token_after(tail).as_str()));
                }
            }
        }
        if facts.loader.is_none() {
            let lower = line.to_lowercase();
            if lower.contains("this server is running paper version")
                || lower.contains("running paper version")
            {
                facts.loader = Some("paper".into());
                if let Some(rest) = value_after_marker(line, "Paper version ") {
                    let ver = token_after(rest);
                    parse_sw_family_version(&ver, &mut facts, "paper");
                }
            } else if lower.contains("this server is running purpur version")
                || lower.contains("running purpur version")
            {
                facts.loader = Some("purpur".into());
                if let Some(rest) = value_after_marker(line, "Purpur version ") {
                    let ver = token_after(rest);
                    parse_sw_family_version(&ver, &mut facts, "purpur");
                }
            } else if lower.contains("this server is running folia version")
                || lower.contains("running folia version")
            {
                facts.loader = Some("folia".into());
                if let Some(rest) = value_after_marker(line, "Folia version ") {
                    let ver = token_after(rest);
                    parse_sw_family_version(&ver, &mut facts, "folia");
                }
            } else if lower.contains("booting velocity") {
                facts.loader = Some("velocity".into());
                if let Some(rest) = value_after_marker(line, "Booting Velocity ") {
                    let ver = token_after(rest);
                    if !ver.is_empty() {
                        if facts.mc_version.is_none() {
                            facts.mc_version = Some(ver);
                        }
                    }
                }
            } else if lower.contains("starting waterfall") || lower.contains("waterfall version") {
                facts.loader = Some("waterfall".into());
            } else if lower.contains("bungeecord")
                && (lower.contains("starting") || lower.contains("version"))
            {
                facts.loader = Some("bungeecord".into());
                if facts.mc_version.is_none() {
                    facts.mc_version = Some("latest".into());
                }
            }
        }
        // Forge / NeoForge ModLauncher arguments
        if line.contains("--fml.forgeVersion") || line.contains("--fml.neoForgeVersion") {
            if facts.loader.is_none() {
                if line.contains("--fml.neoForgeVersion") && !line.contains("--fml.forgeVersion") {
                    facts.loader = Some("neoforge".into());
                    if let Some(rest) = value_after_marker(line, "--fml.neoForgeVersion") {
                        let ver = token_after(rest.trim_start_matches([',', ' ']));
                        facts.loader_version = non_empty(Some(&ver));
                    }
                } else if line.contains("--fml.forgeVersion") {
                    facts.loader = Some("forge".into());
                    if let Some(rest) = value_after_marker(line, "--fml.forgeVersion") {
                        let ver = token_after(rest.trim_start_matches([',', ' ']));
                        facts.loader_version = non_empty(Some(&ver));
                    }
                }
            }
            if facts.mc_version.is_none() {
                if let Some(rest) = value_after_marker(line, "--fml.mcVersion") {
                    let ver = token_after(rest.trim_start_matches([',', ' ']));
                    if looks_like_mc_version(&ver) {
                        facts.mc_version = Some(ver);
                    }
                }
            }
        } else if line.contains("Forge mod loading, version ") && facts.loader.is_none() {
            if let Some(rest) = value_after_marker(line, "Forge mod loading, version ") {
                let ver = token_after(rest);
                facts.loader = Some("forge".into());
                facts.loader_version = non_empty(Some(&ver));
            }
            if facts.mc_version.is_none() {
                if let Some(rest) = value_after_marker(line, " for MC ") {
                    let mc = token_after(rest);
                    if looks_like_mc_version(&mc) {
                        facts.mc_version = Some(mc);
                    }
                }
            }
        }
    }
    facts
}

fn parse_sw_family_version(ver: &str, facts: &mut LogFacts, _loader: &str) {
    // Paper/Purpur style: 1.21.4-232-master@... — derive MC version and build if possible.
    let clean = ver.split('@').next().unwrap_or(ver);
    if let Some((mc, rest)) = clean.split_once('-') {
        if looks_like_mc_version(mc) {
            if facts.mc_version.is_none() {
                facts.mc_version = Some(mc.to_string());
            }
            let build: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !build.is_empty() && facts.loader_version.is_none() {
                facts.loader_version = Some(build);
            }
            return;
        }
    }
    if clean.chars().all(|c| c.is_ascii_digit()) && facts.loader_version.is_none() {
        facts.loader_version = Some(clean.to_string());
    }
}

fn read_log_facts(dir: &Path) -> LogFacts {
    for rel in ["logs/latest.log", "logs/f2.log"] {
        let path = dir.join(rel);
        if !path.is_file() {
            continue;
        }
        if let Ok(bytes) = fs::read(&path) {
            let start = bytes.len().saturating_sub(300 * 1024);
            let text = String::from_utf8_lossy(&bytes[start..]);
            let facts = parse_log_facts(&text);
            if facts.loader.is_some() || facts.mc_version.is_some() {
                return facts;
            }
        }
    }
    LogFacts::default()
}

// ---------------------------------------------------------------------------
// Loader detection
// ---------------------------------------------------------------------------

fn latest_child_dir(parent: &Path) -> Option<String> {
    let entries = fs::read_dir(parent).ok()?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    if names.is_empty() {
        return None;
    }
    names.sort_by(|a, b| compare_versions(a, b));
    names.pop()
}

struct LibLoader {
    loader: String,
    loader_version: Option<String>,
    mc_version: Option<String>,
    evidence: String,
}

fn lib_loader(dir: &Path, log: &LogFacts) -> Option<LibLoader> {
    let lib = dir.join("libraries");
    if !lib.is_dir() {
        return None;
    }
    let mc_from_libs = || -> Option<String> {
        latest_child_dir(&lib.join("net/minecraft/server"))
            .filter(|v| looks_like_mc_version(v))
            .or_else(|| {
                latest_child_dir(&lib.join("net/fabricmc/intermediary"))
                    .filter(|v| looks_like_mc_version(v))
            })
            .or_else(|| {
                latest_child_dir(&lib.join("org/quiltmc/hashed"))
                    .filter(|v| looks_like_mc_version(v))
            })
    };
    if let Some(ver) = latest_child_dir(&lib.join("net/neoforged/neoforge")) {
        let mc = crate::loaders::neoforge_mc(&ver)
            .filter(|v| looks_like_mc_version(v))
            .or_else(|| log.mc_version.clone());
        return Some(LibLoader {
            loader: "neoforge".into(),
            loader_version: Some(ver.clone()),
            mc_version: mc,
            evidence: format!("NeoForge libraries detected (net.neoforged.neoforge {ver})"),
        });
    }
    if let Some(ver) = latest_child_dir(&lib.join("net/neoforged/forge")) {
        let (mc, lv) = match ver.split_once('-') {
            Some((m, rest)) if looks_like_mc_version(m) => {
                (Some(m.to_string()), Some(rest.to_string()))
            }
            _ => (log.mc_version.clone(), Some(ver.clone())),
        };
        return Some(LibLoader {
            loader: "neoforge".into(),
            loader_version: lv,
            mc_version: mc,
            evidence: format!("NeoForge (1.20.1) libraries detected (net.neoforged.forge {ver})"),
        });
    }
    if let Some(ver) = latest_child_dir(&lib.join("net/minecraftforge/forge")) {
        let (mc, lv) = match ver.split_once('-') {
            Some((m, rest)) if looks_like_mc_version(m) => {
                (Some(m.to_string()), Some(rest.to_string()))
            }
            _ => (log.mc_version.clone(), Some(ver.clone())),
        };
        return Some(LibLoader {
            loader: "forge".into(),
            loader_version: lv,
            mc_version: mc,
            evidence: format!("Forge libraries detected (net.minecraftforge.forge {ver})"),
        });
    }
    if let Some(ver) = latest_child_dir(&lib.join("org/quiltmc/quilt-loader")) {
        return Some(LibLoader {
            loader: "quilt".into(),
            loader_version: Some(ver.clone()),
            mc_version: mc_from_libs().or_else(|| log.mc_version.clone()),
            evidence: format!("Quilt Loader libraries detected (quilt-loader {ver})"),
        });
    }
    if let Some(ver) = latest_child_dir(&lib.join("net/fabricmc/fabric-loader")) {
        return Some(LibLoader {
            loader: "fabric".into(),
            loader_version: Some(ver.clone()),
            mc_version: mc_from_libs().or_else(|| log.mc_version.clone()),
            evidence: format!("Fabric Loader libraries detected (fabric-loader {ver})"),
        });
    }
    None
}

fn first_existing(dir: &Path, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find(|n| dir.join(n).is_file())
        .map(|n| n.to_string())
}

fn loader_label(loader: &str) -> &'static str {
    match loader {
        "paper" => "Paper",
        "purpur" => "Purpur",
        "folia" => "Folia",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "velocity" => "Velocity",
        "waterfall" => "Waterfall",
        "bungeecord" => "BungeeCord",
        _ => "Vanilla",
    }
}

struct Detection {
    loader: String,
    loader_version: Option<String>,
    mc_version: String,
    jar_file: String,
    launch_kind: String,
    evidence: Vec<String>,
    warnings: Vec<String>,
    issue: Option<String>,
}

fn is_script_file_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".sh", ".bat", ".cmd", ".command"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Lists potential startup scripts in the server root, ordered with the usual
/// names first (run.sh, start.sh, run.bat, start.bat, …).
fn list_startup_scripts(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if is_script_file_name(&name) {
                names.push(name);
            }
        }
    }
    let preferred = [
        "run.sh",
        "start.sh",
        "run.bat",
        "start.bat",
        "run.cmd",
        "start.cmd",
        "launch.sh",
        "start-server.sh",
        "startserver.sh",
    ];
    names.sort_by(|a, b| {
        let ra = preferred
            .iter()
            .position(|p| p.eq_ignore_ascii_case(a))
            .unwrap_or(usize::MAX);
        let rb = preferred
            .iter()
            .position(|p| p.eq_ignore_ascii_case(b))
            .unwrap_or(usize::MAX);
        ra.cmp(&rb)
            .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
    });
    names.dedup();
    names
}

/// Normalises a user-selected startup script to a path relative to the server
/// folder. Accepts a plain filename, a relative subpath, or an absolute path
/// that lies inside the server folder.
fn resolve_startup_script_override(root: &Path, input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("No startup script was selected.".into());
    }
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let raw = Path::new(trimmed);
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        safe_join(&root_canon, trimmed)?
    };
    let canon = candidate
        .canonicalize()
        .map_err(|_| format!("Startup script not found: {trimmed}"))?;
    if !canon.is_file() {
        return Err("The selected startup script is not a file.".into());
    }
    let rel = canon
        .strip_prefix(&root_canon)
        .map_err(|_| "The startup script must be inside the server folder.".to_string())?;
    let rel_str = rel.to_string_lossy().replace('\\', "/");
    if rel_str.is_empty() {
        return Err("The startup script must be inside the server folder.".into());
    }
    let ext = canon
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "sh" | "bat" | "cmd" | "command") {
        return Err("Choose a startup script ending in .sh, .bat, .cmd or .command.".into());
    }
    Ok(rel_str)
}

fn detect_existing(dir: &Path, script_override: Option<&str>) -> Detection {
    let log = read_log_facts(dir);
    let lib = lib_loader(dir, &log);
    let mut evidence: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut issue: Option<String> = None;

    // Collect launchable root jars.
    struct RootJar {
        file_name: String,
        inspection: Option<JarInspection>,
        hint: Option<(String, Option<String>, Option<String>)>,
        brand: Option<(String, Option<String>, Option<String>)>,
    }
    let mut jars: Vec<RootJar> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        for file_name in names {
            let lower = file_name.to_lowercase();
            if !lower.ends_with(".jar") {
                continue;
            }
            if lower.contains("installer")
                || lower.ends_with("-shim.jar")
                || lower.contains("sources")
                || lower.contains("javadoc")
            {
                continue;
            }
            let path = dir.join(&file_name);
            let inspection = inspect_jar(&path);
            let hint = hint_from_name(&file_name);
            let mut brand: Option<(String, Option<String>, Option<String>)> = None;
            let insp_brand = inspection.as_ref().and_then(inspection_brand);
            if let Some((h_loader, h_ver, h_mc)) = hint.clone() {
                let mut loader = h_loader.clone();
                let mut lv = h_ver;
                let mut mc = h_mc;
                if let Some((i_loader, i_ver, i_mc)) = insp_brand.clone() {
                    // Paperclip jars are shared by Paper/Purpur/Folia; keep the specific fork from the filename.
                    if !(matches!(h_loader.as_str(), "paper" | "purpur" | "folia")
                        && i_loader == "paper")
                    {
                        if loader.is_empty() {
                            loader = i_loader.clone();
                        }
                    }
                    if lv.is_none()
                        && (i_loader == loader
                            || loader == "paper"
                            || loader == "purpur"
                            || loader == "folia")
                    {
                        lv = i_ver;
                    }
                    if mc.is_none()
                        && (i_loader == loader
                            || matches!(loader.as_str(), "paper" | "purpur" | "folia" | "vanilla")
                            || matches!(i_loader.as_str(), "velocity" | "waterfall"))
                    {
                        mc = i_mc;
                    }
                }
                if mc.is_none() {
                    mc = log.mc_version.clone();
                }
                if lv.is_none() && log.loader.as_deref() == Some(loader.as_str()) {
                    lv = log.loader_version.clone();
                }
                brand = Some((loader, lv, mc));
            } else if let Some((mut loader, mut lv, mut mc)) = insp_brand {
                if loader == "paper" {
                    // Paperclip: refine fork from logs when available.
                    if let Some(log_loader) = log.loader.as_deref() {
                        if matches!(log_loader, "paper" | "purpur" | "folia") {
                            loader = log_loader.to_string();
                        }
                    }
                }
                if mc.is_none() {
                    mc = log.mc_version.clone();
                }
                if lv.is_none() && log.loader.as_deref() == Some(loader.as_str()) {
                    lv = log.loader_version.clone();
                }
                brand = Some((loader, lv, mc));
            }
            jars.push(RootJar {
                file_name,
                inspection,
                hint,
                brand,
            });
        }
    }

    let requested_script: Option<String> = script_override.map(|s| s.to_string());
    let pick_script = || -> Option<String> {
        if cfg!(windows) {
            first_existing(dir, &["run.bat", "start.bat", "run.cmd", "start.cmd"])
        } else {
            first_existing(dir, &["run.sh", "start.sh"])
        }
    };
    let brand_rank = |loader: &str| -> u8 {
        match loader {
            "paper" | "purpur" | "folia" | "velocity" | "waterfall" | "bungeecord" => 5,
            "neoforge" => 4,
            "forge" => 4,
            "fabric" | "quilt" => 4,
            "vanilla" => 2,
            _ => 1,
        }
    };

    let mut loader = String::new();
    let mut loader_version: Option<String> = None;
    let mut mc_version: Option<String> = log.mc_version.clone();
    let mut jar_file = String::new();
    let mut launch_kind = "jar".to_string();

    if let Some(lib) = lib {
        evidence.push(lib.evidence.clone());
        loader = lib.loader.clone();
        loader_version = lib.loader_version.clone();
        if lib.mc_version.is_some() {
            mc_version = lib.mc_version.clone();
        }
        let run_script = requested_script.clone().or_else(pick_script);
        let matching_jar = jars
            .iter()
            .filter(|j| {
                j.brand
                    .as_ref()
                    .map(|(l, _, _)| l == &lib.loader)
                    .unwrap_or(false)
            })
            .max_by_key(|j| brand_rank(&j.brand.as_ref().unwrap().0));
        if matches!(lib.loader.as_str(), "forge" | "neoforge") {
            if let Some(script) = run_script {
                jar_file = script;
                launch_kind = "run_script".into();
                if requested_script.is_some() {
                    evidence.push(format!("Custom startup script selected ({jar_file})"));
                } else {
                    evidence.push(format!("Launch script detected ({jar_file})"));
                }
            } else if let Some(j) = matching_jar {
                jar_file = j.file_name.clone();
                evidence.push(format!("Launch jar detected ({jar_file})"));
            } else if let Some(script) = first_existing(dir, &["run.bat", "run.cmd", "run.sh"]) {
                // Wrong-platform script is still better than refusing the import; launching may need adjustment.
                jar_file = script;
                launch_kind = "run_script".into();
                warnings.push(format!(
                    "Only {jar_file} was found; launching it may require a compatible shell."
                ));
            } else {
                issue = Some(format!(
                    "{} libraries were found, but no run.sh/start.sh launch script or launch jar exists. Select a startup script manually or re-run the {} server installer.",
                    loader_label(&lib.loader),
                    loader_label(&lib.loader)
                ));
            }
        } else {
            // Fabric / Quilt: prefer the dedicated launcher jar.
            let preferred = if lib.loader == "fabric" {
                first_existing(dir, &["fabric-server-launch.jar"]).or_else(|| {
                    jars.iter()
                        .find(|j| j.file_name.to_lowercase().starts_with("fabric-server"))
                        .map(|j| j.file_name.clone())
                })
            } else {
                first_existing(dir, &["quilt-server-launch.jar"])
            };
            if let Some(j) = preferred {
                jar_file = j;
            } else if let Some(j) = matching_jar {
                jar_file = j.file_name.clone();
            } else if let Some(j) = first_existing(dir, &["server.jar"]) {
                jar_file = j;
            }
            if !jar_file.is_empty() {
                evidence.push(format!("Launch jar detected ({jar_file})"));
            } else {
                issue = Some(format!(
                    "{} libraries were found, but no launcher jar was found.",
                    loader_label(&lib.loader)
                ));
            }
        }
    }

    // Refine mc/loader version from a matching jar (e.g. Fabric install.properties may know more).
    if loader.is_empty() {
        // Choose the best brand from root jars.
        let best = jars.iter().filter(|j| j.brand.is_some()).max_by_key(|j| {
            let (l, _, _) = j.brand.as_ref().unwrap();
            let mut rank = brand_rank(l) * 10;
            if j.file_name.eq_ignore_ascii_case("server.jar") {
                rank += 1;
            }
            rank
        });
        if let Some(j) = best {
            let (l, lv, mc) = j.brand.clone().unwrap();
            loader = l;
            loader_version = lv;
            if mc.is_some() {
                mc_version = mc;
            }
            jar_file = j.file_name.clone();
            launch_kind = "jar".into();
            evidence.push(format!("Server jar detected ({jar_file})"));
            if j.brand
                .as_ref()
                .map(|(l, _, _)| l == "paper")
                .unwrap_or(false)
                && j.inspection
                    .as_ref()
                    .map(|i| {
                        i.main_class
                            .clone()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains("paperclip")
                    })
                    .unwrap_or(false)
                && log
                    .loader
                    .as_deref()
                    .map(|l| matches!(l, "purpur" | "folia"))
                    .unwrap_or(false)
                    == false
                && j.hint.is_none()
            {
                warnings.push("Paperclip-based jar detected. If this is actually Purpur or Folia, its logs/filename would identify the fork; Paper settings are used for now.".into());
            }
            if let Some(lv) = &loader_version {
                if !matches!(
                    loader.as_str(),
                    "velocity" | "waterfall" | "bungeecord" | "vanilla"
                ) {
                    let _ = lv;
                }
            }
        }
    }

    // Last resort: logs tell us the software and we have a generic launchable jar.
    if loader.is_empty() {
        if let Some(log_loader) = log.loader.clone() {
            if let Some(j) = first_existing(dir, &["server.jar"])
                .or_else(|| jars.first().map(|j| j.file_name.clone()))
            {
                loader = log_loader;
                loader_version = log.loader_version.clone();
                jar_file = j;
                launch_kind = "jar".into();
                evidence.push(format!(
                    "Software identified from logs/latest.log ({}), launching {jar_file}",
                    loader_label(&loader)
                ));
                warnings.push("The server jar could not be identified by itself; it will be launched as a generic JAR using the identity found in the latest log.".into());
            }
        }
    }

    // Generic fallback: any jar can be launched.
    if loader.is_empty() {
        if let Some(j) =
            first_existing(dir, &["server.jar"]).or(fs::read_dir(dir).ok().and_then(|entries| {
                let mut names: Vec<String> = entries
                    .flatten()
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| {
                        n.to_lowercase().ends_with(".jar")
                            && !n.to_lowercase().contains("installer")
                    })
                    .collect();
                names.sort();
                names.into_iter().next()
            }))
        {
            loader = "vanilla".into();
            jar_file = j.clone();
            launch_kind = "jar".into();
            evidence.push(format!("Generic server jar detected ({j})"));
            warnings.push("Could not identify the server software (Paper, Fabric, Forge, …). It will be launched as a generic JAR; the server's own output in the console will still work normally.".into());
        }
    }

    // A manually selected startup script always wins over auto-detection.
    if let Some(script) = requested_script.clone() {
        jar_file = script.clone();
        launch_kind = "run_script".into();
        issue = None;
        if loader.is_empty() {
            loader = "vanilla".into();
            loader_version = None;
            warnings.push(format!(
                "Server software could not be identified automatically; the selected startup script ({script}) will be launched as a custom script."
            ));
        }
        if !evidence.iter().any(|e| e.contains(&script)) {
            evidence.push(format!("Custom startup script selected ({script})"));
        }
    }

    if loader.is_empty() {
        issue = Some(
            "No launchable server jar or run.sh/start.sh launch script was found in this folder. If your server starts through another script (for example launch.sh), select that startup script manually."
                .into(),
        );
    }

    // Finalize versions.
    let mut mc_final = mc_version.unwrap_or_default();
    if matches!(loader.as_str(), "velocity" | "waterfall") {
        if mc_final.is_empty() {
            mc_final = loader_version.clone().unwrap_or_else(|| "unknown".into());
        }
    } else if loader == "bungeecord" {
        if mc_final.is_empty() {
            mc_final = "latest".into();
        }
    }
    if mc_final.is_empty() && loader == "vanilla" {
        let jar_mc = jars
            .iter()
            .find(|j| j.file_name == jar_file)
            .and_then(|j| j.brand.as_ref().and_then(|(_, _, mc)| mc.clone()));
        mc_final = jar_mc.unwrap_or_default();
    }
    if mc_final.is_empty() && !loader.is_empty() {
        if let Some(j) = jars.iter().find(|j| j.file_name == jar_file) {
            if let Some((_, _, Some(mc))) = &j.brand {
                mc_final = mc.clone();
            }
        }
    }
    if mc_final.is_empty() && !loader.is_empty() {
        mc_final = "unknown".into();
        if issue.is_none() {
            warnings.push("Could not determine the Minecraft version. The server can still be imported and started; select the matching Java runtime manually.".into());
        }
    }
    if loader_version.is_none()
        && !matches!(loader.as_str(), "vanilla" | "bungeecord")
        && loader != "paper"
        && loader != "purpur"
        && loader != "folia"
    {
        if log.loader.as_deref() == Some(loader.as_str()) {
            loader_version = log.loader_version.clone();
        }
    }

    Detection {
        loader,
        loader_version,
        mc_version: if mc_final.is_empty() {
            "unknown".into()
        } else {
            mc_final
        },
        jar_file,
        launch_kind,
        evidence,
        warnings,
        issue,
    }
}

fn count_jars(dir: &Path) -> u32 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            !name.starts_with('.') && name.to_lowercase().ends_with(".jar") && e.path().is_file()
        })
        .count() as u32
}

fn eula_accepted(dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("eula.txt")) else {
        return false;
    };
    text.lines().any(|line| {
        let line = line.trim();
        !line.starts_with('#')
            && line
                .split_once('=')
                .map(|(k, v)| {
                    k.trim().eq_ignore_ascii_case("eula") && v.trim().eq_ignore_ascii_case("true")
                })
                .unwrap_or(false)
    })
}

fn dir_size(path: &Path) -> u64 {
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

#[allow(dead_code)]
pub fn inspect_existing_folder(dir: &Path) -> Result<ExistingServerInfo, String> {
    inspect_existing_folder_with_script(dir, None)
}

pub fn inspect_existing_folder_with_script(
    dir: &Path,
    startup_script: Option<&str>,
) -> Result<ExistingServerInfo, String> {
    if !dir.is_dir() {
        return Err(format!("Server folder not found: {}", dir.display()));
    }
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let script_override = match startup_script.map(str::trim).filter(|s| !s.is_empty()) {
        Some(script) => Some(resolve_startup_script_override(&dir, script)?),
        None => None,
    };
    let startup_scripts = list_startup_scripts(&dir);
    let props = read_property_pairs(&dir.join("server.properties"));
    let prop = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let port = prop("server-port")
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(25565);
    let motd = prop("motd").filter(|v| !v.trim().is_empty());
    let max_players = prop("max-players").and_then(|v| v.trim().parse::<u32>().ok());
    let level_name = prop("level-name").filter(|v| !v.trim().is_empty());
    let eula = eula_accepted(&dir);
    let mods_count = count_jars(&dir.join("mods"));
    let plugins_count = count_jars(&dir.join("plugins"));
    let worlds: Vec<String> = {
        let base = level_name.clone().unwrap_or_else(|| "world".into());
        let mut out: Vec<String> = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if p.join("level.dat").is_file()
                    || name == base
                    || name == format!("{base}_nether")
                    || name == format!("{base}_the_end")
                {
                    out.push(name);
                }
            }
        }
        out.sort();
        out.truncate(8);
        out
    };
    let total_size_bytes = dir_size(&dir);
    let det = detect_existing(&dir, script_override.as_deref());
    let mut warnings = det.warnings;
    let mut evidence = det.evidence;
    if det.loader == "vanilla" && mods_count > 0 {
        // likely a modded loader that could not be identified — keep as warning instead of failing.
        if !warnings.iter().any(|w| w.contains("generic JAR")) {
            warnings.push("Mod jars were found, but no supported mod loader could be identified. If the server uses Forge/Fabric/Quilt/NeoForge, verify its launch script and libraries before starting.".into());
        }
    }
    if evidence.is_empty() {
        evidence.push("No loader metadata found".into());
    }
    let supported = det.issue.is_none() && !det.loader.is_empty() && !det.jar_file.is_empty();
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Imported Server".into());
    Ok(ExistingServerInfo {
        path: dir.to_string_lossy().to_string(),
        name,
        loader: det.loader,
        loader_version: det.loader_version,
        mc_version: det.mc_version,
        port,
        motd,
        max_players,
        level_name,
        eula_accepted: eula,
        jar_file: det.jar_file,
        launch_kind: det.launch_kind,
        startup_scripts,
        mods_count,
        plugins_count,
        worlds,
        total_size_bytes,
        supported,
        issue: det.issue,
        evidence,
        warnings,
    })
}

#[tauri::command]
pub async fn inspect_existing_server(
    path: String,
    startup_script: Option<String>,
) -> Result<ExistingServerInfo, String> {
    tokio::task::spawn_blocking(move || {
        let raw = PathBuf::from(&path);
        if raw.is_file() {
            return Err("Select the server's folder, not a file".into());
        }
        inspect_existing_folder_with_script(&raw, startup_script.as_deref())
    })
    .await
    .map_err(|e| format!("Server inspection failed: {e}"))?
}

// ---------------------------------------------------------------------------
// Importing the folder
// ---------------------------------------------------------------------------

/// Updates `key=value` in a properties-style file while preserving comments and
/// all other lines. Appends the key when it does not exist yet.
fn set_property_line(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let existing = fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = existing.lines().map(|l| l.to_string()).collect();
    let mut found = false;
    for line in lines.iter_mut() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once(['=', ':']) {
            if k.trim() == key {
                *line = format!("{key}={value}");
                found = true;
                break;
            }
        }
    }
    if !found {
        lines.push(format!("{key}={value}"));
    }
    let mut text = lines.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    fs::write(path, text).map_err(|e| format!("Could not update {}: {e}", path.display()))
}

fn copy_dir_with_progress<F: FnMut(u64, u64)>(
    source: &Path,
    dest: &Path,
    mut on_progress: F,
) -> Result<(), String> {
    // Pre-count files and bytes for progress reporting.
    let mut total_bytes: u64 = 0;
    let mut total_files: u64 = 0;
    for entry in WalkDir::new(source)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            total_files += 1;
            total_bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    let total_bytes = total_bytes.max(1);
    let mut copied_bytes: u64 = 0;
    let mut copied_files: u64 = 0;
    let mut last_emit = Instant::now();
    fs::create_dir_all(dest).map_err(|e| format!("Could not create server folder: {e}"))?;
    for entry in WalkDir::new(source)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(source) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dest.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)
                .map_err(|e| format!("Could not create folder {}: {e}", rel.display()))?;
            continue;
        }
        if entry.file_type().is_symlink() {
            #[cfg(unix)]
            {
                if let Ok(link) = fs::read_link(path) {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = std::os::unix::fs::symlink(link, &target);
                }
            }
            continue;
        }
        if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
            }
            fs::copy(path, &target)
                .map_err(|e| format!("Could not copy {}: {e}", rel.display()))?;
            if let Ok(meta) = fs::metadata(path) {
                let _ = fs::set_permissions(&target, meta.permissions());
                copied_bytes += meta.len();
            }
            copied_files += 1;
            if last_emit.elapsed().as_millis() >= 120 || copied_files == total_files {
                last_emit = Instant::now();
                let _ = (copied_bytes.min(total_bytes), total_bytes);
                on_progress(copied_files, total_files);
            }
        }
    }
    Ok(())
}

async fn import_existing_server_inner(
    app: &AppHandle,
    state: &Arc<AppState>,
    req: ImportExistingServerRequest,
) -> Result<ServerConfig, String> {
    let id = req.id.trim().to_string();
    sanitize_server_id(&id)?;
    if state.server_exists(&id) {
        return Err("A server with that id already exists".into());
    }
    if !req.eula_accepted {
        return Err("You must accept the Minecraft EULA to import a server".into());
    }
    if req.name.trim().is_empty() {
        return Err("Server name is required".into());
    }
    if req.port == 0 {
        return Err("Port must be between 1 and 65535".into());
    }
    if req.memory_max_mb < 256 || req.memory_min_mb > req.memory_max_mb {
        return Err("Check the memory allocation values".into());
    }
    if req.mode != "move" && req.mode != "copy" {
        return Err("Import mode must be move or copy".into());
    }
    if state.list_servers().iter().any(|s| s.port == req.port) {
        return Err(format!(
            "Port {} is already assigned to another server",
            req.port
        ));
    }
    let raw = PathBuf::from(req.source_path.trim());
    if !raw.is_dir() {
        return Err(format!("Server folder not found: {}", raw.display()));
    }
    let source = raw.canonicalize().unwrap_or(raw);
    let data_canon = state
        .data_dir
        .canonicalize()
        .unwrap_or_else(|_| state.data_dir.clone());
    if source.starts_with(&data_canon) || data_canon.starts_with(&source) {
        return Err("Choose a server folder outside Fable's data directory.".into());
    }
    let info = inspect_existing_folder_with_script(&source, req.startup_script.as_deref())?;
    if !info.supported {
        return Err(info
            .issue
            .unwrap_or_else(|| "This folder cannot be imported as a server".into()));
    }
    // Safety: if the existing server's port is in use it is probably still running.
    if info.port > 0 && !port_free(info.port) {
        return Err(format!(
            "Port {} from the existing server is already in use. Stop the running server (or the program using that port) before importing.",
            info.port
        ));
    }
    let java_path = if req.java_path.trim().is_empty() {
        "java".into()
    } else {
        req.java_path.trim().to_string()
    };
    let java_info =
        probe_java(&java_path).map_err(|e| format!("{e}. Choose a valid Java installation."))?;
    if let Some(required) = recommended_java(&info.mc_version) {
        if java_info.major < required {
            return Err(format!(
                "This server needs Java {required} or newer, but '{}' is Java {}.",
                java_path, java_info.major
            ));
        }
    }

    let dest = state.server_dir(&id)?;
    if dest.exists() {
        return Err("The destination server folder already exists".into());
    }
    let cfg = ServerConfig {
        id: id.clone(),
        name: req.name.trim().to_string(),
        loader: info.loader.clone(),
        loader_version: info.loader_version.clone(),
        mc_version: info.mc_version.clone(),
        java_path,
        java_major: Some(java_info.major),
        memory_min_mb: if req.memory_min_mb == 0 {
            req.memory_max_mb
        } else {
            req.memory_min_mb
        },
        memory_max_mb: req.memory_max_mb,
        port: req.port,
        eula_accepted: true,
        jvm_args: req.jvm_args.trim().to_string(),
        jar_file: info.jar_file.clone(),
        launch_kind: info.launch_kind.clone(),
        modpack: None,
        created_at: now_iso(),
        last_started_at: None,
        auto_start: false,
        auto_restart: false,
        auto_restart_delay_secs: 10,
        notes: format!(
            "Imported existing server folder ({}). Original location: {}. {}{}",
            req.mode,
            source.display(),
            info.evidence.join("; "),
            if info.warnings.is_empty() {
                String::new()
            } else {
                format!(" Notes: {}", info.warnings.join(" "))
            }
        ),
    };

    emit_progress(
        app,
        &id,
        3,
        "import",
        "Checking existing server folder…",
        false,
    );
    if req.mode == "move" {
        emit_progress(
            app,
            &id,
            8,
            "import",
            "Moving server folder into Fable's data directory…",
            false,
        );
        match fs::rename(&source, &dest) {
            Ok(()) => {}
            Err(e) => {
                return Err(format!(
                    "Could not move the folder into Fable's data directory ({e}). This usually means it is on a different drive. Choose “Copy folder” instead."
                ));
            }
        }
        emit_progress(app, &id, 78, "import", "Server folder moved", false);
    } else {
        emit_progress(
            app,
            &id,
            5,
            "import",
            "Copying server files (the original folder stays untouched)…",
            false,
        );
        let app_cb = app.clone();
        let sid = id.clone();
        let source_cb = source.clone();
        let dest_cb = dest.clone();
        let copy_result = tokio::task::spawn_blocking(move || {
            let mut last_pct = 0u32;
            copy_dir_with_progress(&source_cb, &dest_cb, |copied, total| {
                let pct = 5 + (((copied * 75) / total.max(1)) as u32).min(75);
                if pct != last_pct {
                    last_pct = pct;
                    emit_progress(
                        &app_cb,
                        &sid,
                        pct,
                        "import",
                        &format!("Copying server files ({copied}/{total})…"),
                        false,
                    );
                }
            })
        })
        .await
        .map_err(|e| format!("Import task failed: {e}"))?;
        if let Err(err) = copy_result {
            let _ = fs::remove_dir_all(&dest);
            return Err(err);
        }
        emit_progress(app, &id, 82, "import", "Files copied", false);
    }

    emit_progress(
        app,
        &id,
        86,
        "finalize",
        "Updating server.properties port and eula.txt…",
        false,
    );
    let finalize = (|| -> Result<(), String> {
        set_property_line(&dest.join("eula.txt"), "eula", "true")?;
        set_property_line(
            &dest.join("server.properties"),
            "server-port",
            &req.port.to_string(),
        )?;
        Ok(())
    })();
    if let Err(err) = finalize {
        let _ = rollback_import(&source, &dest, &req.mode);
        return Err(err);
    }
    if let Err(err) = state.save_server(&cfg) {
        let _ = rollback_import(&source, &dest, &req.mode);
        return Err(err);
    }
    emit_progress(
        app,
        &id,
        100,
        "done",
        "Existing server imported successfully",
        false,
    );
    Ok(cfg)
}

fn rollback_import(source: &Path, dest: &Path, mode: &str) -> Result<(), String> {
    if mode == "move" {
        if dest.exists() && !source.exists() {
            fs::rename(dest, source)
                .map_err(|e| format!("Could not move the server folder back: {e}"))?;
        }
    } else if dest.exists() {
        fs::remove_dir_all(dest).map_err(|e| format!("Could not remove partial import: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn import_existing_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    req: ImportExistingServerRequest,
) -> Result<ServerConfig, String> {
    let state = state.inner().clone();
    import_existing_server_inner(&app, &state, req).await
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "fable-existing-test-{label}-{}-{n}",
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

    fn make_jar(path: &Path, entries: &[(&str, &str)]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for (name, content) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn parses_log_facts_for_common_software() {
        let paper = parse_log_facts("[18:02:15] [Server thread/INFO]: Done (4.128s)!\n[18:02:11] [Server thread/INFO]: Starting minecraft server version 1.21.4\n[18:02:11] [Server thread/INFO]: This server is running Paper version 1.21.4-232-master@abc (2025-06-09T09:57:57Z) (Implementing API version 1.21.4-R0.1-SNAPSHOT)\n");
        assert_eq!(paper.mc_version.as_deref(), Some("1.21.4"));
        assert_eq!(paper.loader.as_deref(), Some("paper"));
        assert_eq!(paper.loader_version.as_deref(), Some("232"));

        let purpur = parse_log_facts("[INFO]: Starting minecraft server version 1.20.1\n[INFO]: This server is running Purpur version 1.20.1-2198-master@abc\n");
        assert_eq!(purpur.loader.as_deref(), Some("purpur"));
        assert_eq!(purpur.mc_version.as_deref(), Some("1.20.1"));

        let fabric =
            parse_log_facts("[main/INFO]: Loading Minecraft 1.21.1 with Fabric Loader 0.16.10\n");
        assert_eq!(fabric.loader.as_deref(), Some("fabric"));
        assert_eq!(fabric.loader_version.as_deref(), Some("0.16.10"));
        assert_eq!(fabric.mc_version.as_deref(), Some("1.21.1"));

        let quilt =
            parse_log_facts("[main/INFO]: Loading Minecraft 1.21.1 with Quilt Loader 0.27.0\n");
        assert_eq!(quilt.loader.as_deref(), Some("quilt"));
        assert_eq!(quilt.loader_version.as_deref(), Some("0.27.0"));

        let forge = parse_log_facts("[main/INFO]: ModLauncher running: args [--launchTarget, forgeserver, --fml.forgeVersion, 47.2.0, --fml.mcVersion, 1.20.1, --fml.forgeGroup, net.minecraftforge]\n");
        assert_eq!(forge.loader.as_deref(), Some("forge"));
        assert_eq!(forge.loader_version.as_deref(), Some("47.2.0"));
        assert_eq!(forge.mc_version.as_deref(), Some("1.20.1"));

        let neo = parse_log_facts("[main/INFO]: ModLauncher running: args [--launchTarget, forgeserver, --fml.neoForgeVersion, 21.1.200, --fml.fmlVersion, 4.0.38, --fml.mcVersion, 1.21.1]\n");
        assert_eq!(neo.loader.as_deref(), Some("neoforge"));
        assert_eq!(neo.loader_version.as_deref(), Some("21.1.200"));
        assert_eq!(neo.mc_version.as_deref(), Some("1.21.1"));
    }

    #[test]
    fn inspects_paper_clipboard_jar_and_logs_for_fork() {
        let root = temp_dir("paper");
        write(&root.join("eula.txt"), "eula=true\n");
        write(
            &root.join("server.properties"),
            "server-port=25570\nmotd=Existing Paper Server\nmax-players=30\nlevel-name=myworld\n",
        );
        write(&root.join("logs/latest.log"), "[INFO]: Starting minecraft server version 1.21.4\n[INFO]: This server is running Paper version 1.21.4-232-master@abc\n");
        make_jar(
            &root.join("server.jar"),
            &[
                (
                    "META-INF/MANIFEST.MF",
                    "Manifest-Version: 1.0\nMain-Class: io.papermc.paperclip.Main\n",
                ),
                ("version.json", r#"{"id":"1.21.4","java_version":21}"#),
            ],
        );
        write(&root.join("world/level.dat"), "x");
        write(&root.join("world_nether/level.dat"), "x");
        write(&root.join("plugins/EssentialsX.jar"), "x");
        write(&root.join("plugins/config/ess.yml"), "x");
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "paper");
        assert_eq!(info.mc_version, "1.21.4");
        assert_eq!(info.loader_version.as_deref(), Some("232"));
        assert_eq!(info.jar_file, "server.jar");
        assert_eq!(info.launch_kind, "jar");
        assert_eq!(info.port, 25570);
        assert_eq!(info.motd.as_deref(), Some("Existing Paper Server"));
        assert_eq!(info.max_players, Some(30));
        assert_eq!(info.plugins_count, 1);
        assert!(info.eula_accepted);
        assert!(info.worlds.contains(&"world".to_string()));
        assert!(info.supported, "{:?}", info.issue);
        // Rename the jar and add Purpur logs: fork should be picked up from logs.
        fs::rename(root.join("server.jar"), root.join("purpur-1.21.4-2416.jar")).unwrap();
        write(&root.join("logs/latest.log"), "[INFO]: Starting minecraft server version 1.21.4\n[INFO]: This server is running Purpur version 1.21.4-2416-master@abc\n");
        let info2 = inspect_existing_folder(&root).unwrap();
        assert_eq!(info2.loader, "purpur");
        assert_eq!(info2.loader_version.as_deref(), Some("2416"));
        assert_eq!(info2.jar_file, "purpur-1.21.4-2416.jar");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspects_fabric_server_from_launcher_jar_and_install_properties() {
        let root = temp_dir("fabric");
        write(&root.join("eula.txt"), "eula=true\n");
        write(
            &root.join("server.properties"),
            "server-port=25571\nlevel-name=world\n",
        );
        make_jar(
            &root.join("fabric-server-launch.jar"),
            &[
                ("META-INF/MANIFEST.MF", "Manifest-Version: 1.0\nMain-Class: net.fabricmc.installer.ServerLauncher\nImplementation-Title: FabricInstaller\n"),
                ("install.properties", "fabric-loader-version=0.16.10\ngame-version=1.21.4\n"),
            ],
        );
        write(&root.join("server.jar"), "vanilla server jar");
        write(&root.join("mods/sodium.jar"), "x");
        write(&root.join("mods/lithium.jar"), "x");
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "fabric");
        assert_eq!(info.mc_version, "1.21.4");
        assert_eq!(info.loader_version.as_deref(), Some("0.16.10"));
        assert_eq!(info.jar_file, "fabric-server-launch.jar");
        assert_eq!(info.mods_count, 2);
        assert!(info.supported, "{:?}", info.issue);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspects_modern_forge_run_script_server() {
        let root = temp_dir("forge");
        write(&root.join("eula.txt"), "eula=true\n");
        write(&root.join("run.sh"), "#!/usr/bin/env sh\njava @user_jvm_args.txt @libraries/net/minecraftforge/forge/1.20.1-47.4.32/unix_args.txt \"$@\"\n");
        write(&root.join("user_jvm_args.txt"), "-Xmx4G\n");
        fs::create_dir_all(root.join("libraries/net/minecraftforge/forge/1.20.1-47.4.32")).unwrap();
        fs::create_dir_all(root.join("mods")).unwrap();
        write(&root.join("mods/create.jar"), "x");
        write(&root.join("server.properties"), "server-port=25572\n");
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "forge");
        assert_eq!(info.loader_version.as_deref(), Some("47.4.32"));
        assert_eq!(info.mc_version, "1.20.1");
        assert_eq!(info.launch_kind, "run_script");
        assert_eq!(info.jar_file, "run.sh");
        assert!(info.supported);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspects_modern_neoforge_from_libraries_without_logs() {
        let root = temp_dir("neoforge");
        write(&root.join("run.sh"), "#!/bin/sh\n");
        fs::create_dir_all(root.join("libraries/net/neoforged/neoforge/21.1.200")).unwrap();
        write(&root.join("server.properties"), "server-port=25573\n");
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "neoforge");
        assert_eq!(info.loader_version.as_deref(), Some("21.1.200"));
        assert_eq!(info.mc_version, "1.21.1");
        assert_eq!(info.launch_kind, "run_script");
        assert!(info.supported, "{:?}", info.issue);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspects_named_software_jars_and_falls_back_for_generic_jar() {
        let root = temp_dir("named");
        write(&root.join("server.properties"), "server-port=25574\n");
        // Velocity proxy
        make_jar(
            &root.join("velocity-3.4.0-SNAPSHOT-563.jar"),
            &[(
                "META-INF/MANIFEST.MF",
                "Manifest-Version: 1.0\nMain-Class: com.velocitypowered.proxy.Velocity\n",
            )],
        );
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "velocity");
        assert_eq!(info.mc_version, "3.4.0-snapshot");
        assert_eq!(info.loader_version.as_deref(), Some("563"));
        assert!(info.supported, "{:?}", info.issue);
        let _ = fs::remove_dir_all(&root);

        // Unknown jar with no identifying markers → generic jar fallback with warning
        let root = temp_dir("generic");
        write(&root.join("server.properties"), "server-port=25575\n");
        write(&root.join("server.jar"), "not actually a zip");
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "vanilla");
        assert_eq!(info.jar_file, "server.jar");
        assert!(info.supported);
        assert!(info.warnings.iter().any(|w| w.contains("generic JAR")));
        let _ = fs::remove_dir_all(&root);

        // Empty folder is not importable
        let root = temp_dir("empty");
        let info = inspect_existing_folder(&root).unwrap();
        assert!(!info.supported);
        assert!(info.issue.is_some());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn updates_property_lines_without_dropping_comments() {
        let root = temp_dir("props");
        let file = root.join("server.properties");
        write(&file, "# My comment\nserver-port=25565\nmotd=Hello World\n");
        set_property_line(&file, "server-port", "25599").unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("# My comment"));
        assert!(text.contains("server-port=25599"));
        assert!(text.contains("motd=Hello World"));
        assert!(!text.contains("server-port=25565"));
        set_property_line(&file, "white-list", "true").unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("white-list=true"));
        // eula.txt style update
        let eula = root.join("eula.txt");
        write(&eula, "#By changing this you agree\neula=false\n");
        set_property_line(&eula, "eula", "true").unwrap();
        let text = fs::read_to_string(&eula).unwrap();
        assert!(text.contains("#By changing this you agree"));
        assert!(text.contains("eula=true"));
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn copies_existing_folder_recursively_and_preserves_executable_permissions() {
        let root = temp_dir("copy");
        let src = root.join("source");
        write(&src.join("server.properties"), "server-port=25565\n");
        write(&src.join("world/level.dat"), "world-data");
        write(&src.join("mods/example.jar"), "jar-data");
        write(&src.join("run.sh"), "#!/bin/sh\necho hi\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(src.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let dst = root.join("dest");
        let mut events: Vec<(u64, u64)> = Vec::new();
        copy_dir_with_progress(&src, &dst, |c, t| events.push((c, t))).unwrap();
        assert_eq!(
            fs::read_to_string(dst.join("server.properties")).unwrap(),
            "server-port=25565\n"
        );
        assert_eq!(
            fs::read_to_string(dst.join("world/level.dat")).unwrap(),
            "world-data"
        );
        assert_eq!(
            fs::read_to_string(dst.join("mods/example.jar")).unwrap(),
            "jar-data"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dst.join("run.sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_ne!(mode & 0o111, 0, "launch scripts must stay executable");
        }
        assert_eq!(events.last().copied(), Some((4, 4)));
        // Moving with a rename keeps the source contents intact at the new location.
        let moved = root.join("moved");
        fs::rename(&dst, &moved).unwrap();
        assert!(!dst.exists());
        assert_eq!(
            fs::read_to_string(moved.join("world/level.dat")).unwrap(),
            "world-data"
        );
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn detects_start_sh_and_accepts_user_selected_startup_script() {
        let root = temp_dir("start-script");
        write(&root.join("eula.txt"), "eula=true\n");
        write(&root.join("server.properties"), "server-port=25576\n");
        fs::create_dir_all(root.join("libraries/net/minecraftforge/forge/1.20.1-47.2.0")).unwrap();
        write(&root.join("start.sh"), "#!/usr/bin/env sh\njava @user_jvm_args.txt @libraries/net/minecraftforge/forge/1.20.1-47.2.0/unix_args.txt \"$@\"\n");
        let info = inspect_existing_folder(&root).unwrap();
        assert_eq!(info.loader, "forge");
        assert_eq!(info.launch_kind, "run_script");
        assert_eq!(info.jar_file, "start.sh");
        assert!(info.supported, "{:?}", info.issue);
        assert!(info.startup_scripts.contains(&"start.sh".to_string()));

        // Neither run.sh nor start.sh is present: auto-detection cannot launch it,
        // but the custom script is suggested and can be selected manually.
        fs::remove_file(root.join("start.sh")).unwrap();
        write(
            &root.join("launch-server.sh"),
            "#!/usr/bin/env sh\necho launching\n",
        );
        write(&root.join("notes.txt"), "not a script");
        let auto = inspect_existing_folder(&root).unwrap();
        assert!(
            !auto.supported,
            "no launch script or launch jar should mean unsupported"
        );
        assert_eq!(auto.startup_scripts, vec!["launch-server.sh".to_string()]);
        assert!(auto.issue.is_some());

        let manual = inspect_existing_folder_with_script(&root, Some("launch-server.sh")).unwrap();
        assert!(manual.supported, "{:?}", manual.issue);
        assert_eq!(manual.launch_kind, "run_script");
        assert_eq!(manual.jar_file, "launch-server.sh");
        assert_eq!(manual.loader, "forge");
        assert!(manual
            .evidence
            .iter()
            .any(|e| e.contains("Custom startup script selected")));

        // An absolute path inside the server folder is accepted too.
        let manual_abs = inspect_existing_folder_with_script(
            &root,
            Some(root.join("launch-server.sh").to_str().unwrap()),
        )
        .unwrap();
        assert!(manual_abs.supported);
        assert_eq!(manual_abs.jar_file, "launch-server.sh");

        // Invalid selections are rejected clearly.
        let outside = root
            .parent()
            .unwrap()
            .join(format!("fable-outside-{}.sh", std::process::id()));
        write(&outside, "#!/bin/sh\n");
        assert!(
            inspect_existing_folder_with_script(&root, Some(outside.to_str().unwrap())).is_err()
        );
        let _ = fs::remove_file(&outside);
        assert!(inspect_existing_folder_with_script(&root, Some("notes.txt")).is_err());
        assert!(inspect_existing_folder_with_script(&root, Some("../evil.sh")).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
