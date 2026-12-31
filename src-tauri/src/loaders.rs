use crate::models::{GameVersion, LoaderBuild, ServerConfig};
use crate::state::AppState;
use crate::util::{
    compare_versions, download_to_path, emit_progress, get_json, get_text, recommended_java,
};
use serde_json::Value;
use std::process::Command;
use std::sync::Arc;
use tauri::AppHandle;

const MOJANG_MANIFEST: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
const FILL_BASE: &str = "https://fill.papermc.io/v3";
const PURPUR_BASE: &str = "https://api.purpurmc.org/v2/purpur";
const FABRIC_BASE: &str = "https://meta.fabricmc.net/v2";
const QUILT_BASE: &str = "https://meta.quiltmc.org/v3";
const FORGE_METADATA: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEOFORGE_METADATA: &str =
    "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
const BUNGEE_URL: &str =
    "https://ci.md-5.net/job/BungeeCord/lastSuccessfulBuild/artifact/bootstrap/target/BungeeCord.jar";

pub const KNOWN_LOADERS: [&str; 11] = [
    "vanilla",
    "paper",
    "purpur",
    "folia",
    "fabric",
    "quilt",
    "forge",
    "neoforge",
    "velocity",
    "waterfall",
    "bungeecord",
];

pub fn is_known_loader(loader: &str) -> bool {
    KNOWN_LOADERS.contains(&loader)
}

fn fill_project(loader: &str) -> Option<&'static str> {
    match loader {
        "paper" => Some("paper"),
        "folia" => Some("folia"),
        "velocity" => Some("velocity"),
        "waterfall" => Some("waterfall"),
        _ => None,
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

fn parse_xml_versions(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<version>") {
        let after = &rest[start + "<version>".len()..];
        let Some(end) = after.find("</version>") else {
            break;
        };
        out.push(after[..end].trim().to_string());
        rest = &after[end + "</version>".len()..];
    }
    out
}

fn sorted_unique_versions(set: std::collections::BTreeSet<String>) -> Vec<String> {
    let mut list: Vec<String> = set.into_iter().collect();
    list.sort_by(|a, b| compare_versions(b, a));
    list
}

pub fn neoforge_mc(version: &str) -> Option<String> {
    let core = version.split(['+', '-']).next().unwrap_or(version);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    if parts[0] == "26" {
        if parts.len() >= 3 {
            let s = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
            Some(s.strip_suffix(".0").unwrap_or(&s).to_string())
        } else {
            Some(format!("{}.{}", parts[0], parts[1]))
        }
    } else {
        Some(format!("1.{}.{}", parts[0], parts[1]))
    }
}

fn flatten_fill_game_versions(value: &Value) -> Vec<GameVersion> {
    let mut out = Vec::new();
    let Some(arr) = value.get("versions").and_then(|v| v.as_array()) else {
        return out;
    };
    for item in arr {
        let v = &item["version"];
        let Some(id) = v.get("id").and_then(|x| x.as_str()) else {
            continue;
        };
        let status = v
            .get("support")
            .and_then(|s| s.get("status"))
            .and_then(|s| s.as_str())
            .unwrap_or("SUPPORTED");
        let java_min = v
            .get("java")
            .and_then(|j| j.get("version"))
            .and_then(|j| j.get("minimum"))
            .and_then(|j| j.as_u64())
            .map(|j| j as u32);
        let kind = if status.eq_ignore_ascii_case("SUPPORTED") {
            "release"
        } else {
            "snapshot"
        };
        out.push(GameVersion {
            id: id.to_string(),
            label: capitalize(status),
            kind: kind.into(),
            java_min,
        });
    }
    out
}

pub async fn get_game_versions(
    client: &reqwest::Client,
    loader: &str,
) -> Result<Vec<GameVersion>, String> {
    if let Some(project) = fill_project(loader) {
        let value = get_json(client, &format!("{FILL_BASE}/projects/{project}/versions")).await?;
        let list = flatten_fill_game_versions(&value);
        if list.is_empty() {
            return Err("No versions returned by the PaperMC API".into());
        }
        return Ok(list);
    }
    match loader {
        "vanilla" => {
            let value = get_json(client, MOJANG_MANIFEST).await?;
            let mut out = Vec::new();
            if let Some(arr) = value.get("versions").and_then(|v| v.as_array()) {
                for item in arr {
                    let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let kind = item
                        .get("type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("release");
                    out.push(GameVersion {
                        id: id.to_string(),
                        label: capitalize(kind),
                        kind: kind.to_string(),
                        java_min: recommended_java(id),
                    });
                }
            }
            if out.is_empty() {
                return Err("No Minecraft versions returned by Mojang".into());
            }
            Ok(out)
        }
        "purpur" => {
            let value = get_json(client, PURPUR_BASE).await?;
            let mut list: Vec<String> = value
                .get("versions")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            list.sort_by(|a, b| compare_versions(b, a));
            Ok(list
                .into_iter()
                .map(|id| GameVersion {
                    java_min: recommended_java(&id),
                    label: "Release".into(),
                    kind: "release".into(),
                    id,
                })
                .collect())
        }
        "fabric" | "quilt" => {
            let base = if loader == "fabric" {
                FABRIC_BASE
            } else {
                QUILT_BASE
            };
            let value = get_json(client, &format!("{base}/versions/game")).await?;
            let mut out = Vec::new();
            for item in value.as_array().into_iter().flatten() {
                let Some(id) = item.get("version").and_then(|v| v.as_str()) else {
                    continue;
                };
                let stable = item
                    .get("stable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                out.push(GameVersion {
                    id: id.to_string(),
                    label: if stable {
                        "Release".into()
                    } else {
                        "Snapshot".into()
                    },
                    kind: if stable {
                        "release".into()
                    } else {
                        "snapshot".into()
                    },
                    java_min: recommended_java(id),
                });
            }
            if out.is_empty() {
                return Err("No Minecraft versions returned by the loader meta API".into());
            }
            Ok(out)
        }
        "forge" => {
            let xml = get_text(client, FORGE_METADATA).await?;
            let mut set = std::collections::BTreeSet::new();
            for v in parse_xml_versions(&xml) {
                if let Some((mc, _)) = v.split_once('-') {
                    set.insert(mc.to_string());
                }
            }
            let versions = sorted_unique_versions(set);
            if versions.is_empty() {
                return Err("No Forge versions found".into());
            }
            Ok(versions
                .into_iter()
                .map(|id| GameVersion {
                    java_min: recommended_java(&id),
                    label: "Forge supported".into(),
                    kind: "release".into(),
                    id,
                })
                .collect())
        }
        "neoforge" => {
            let xml = get_text(client, NEOFORGE_METADATA).await?;
            let mut set = std::collections::BTreeSet::new();
            for v in parse_xml_versions(&xml) {
                if let Some(mc) = neoforge_mc(&v) {
                    set.insert(mc);
                }
            }
            let versions = sorted_unique_versions(set);
            if versions.is_empty() {
                return Err("No NeoForge versions found".into());
            }
            Ok(versions
                .into_iter()
                .map(|id| GameVersion {
                    java_min: recommended_java(&id),
                    label: "NeoForge supported".into(),
                    kind: "release".into(),
                    id,
                })
                .collect())
        }
        "bungeecord" => Ok(vec![GameVersion {
            id: "latest".into(),
            label: "Latest build".into(),
            kind: "release".into(),
            java_min: Some(17),
        }]),
        other => Err(format!("Unsupported server software: {other}")),
    }
}

fn fill_builds(value: &Value, mc: &str) -> Vec<LoaderBuild> {
    let mut out = Vec::new();
    let Some(arr) = value.as_array() else {
        return out;
    };
    for item in arr {
        let Some(id) = item.get("id") else {
            continue;
        };
        let id_str = match id {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        let channel = item
            .get("channel")
            .and_then(|c| c.as_str())
            .unwrap_or("STABLE");
        out.push(LoaderBuild {
            id: id_str.clone(),
            label: format!("Build {} · {}", id_str, capitalize(channel)),
            stable: channel.eq_ignore_ascii_case("STABLE"),
            recommended_java: recommended_java(mc),
        });
    }
    out
}

fn desc_names(mut list: Vec<String>) -> Vec<String> {
    list.sort_by(|a, b| compare_versions(b, a));
    list
}

pub async fn get_loader_builds(
    client: &reqwest::Client,
    loader: &str,
    mc_version: &str,
) -> Result<Vec<LoaderBuild>, String> {
    if let Some(project) = fill_project(loader) {
        let url = format!("{FILL_BASE}/projects/{project}/versions/{mc_version}/builds");
        let value = get_json(client, &url).await?;
        let list = fill_builds(&value, mc_version);
        if list.is_empty() {
            return Err(format!("No builds available for {loader} {mc_version}"));
        }
        return Ok(list);
    }
    match loader {
        "vanilla" => Ok(vec![LoaderBuild {
            id: "latest".into(),
            label: format!("Minecraft {mc_version} (latest release)"),
            stable: true,
            recommended_java: recommended_java(mc_version),
        }]),
        "purpur" => {
            let value = get_json(client, &format!("{PURPUR_BASE}/{mc_version}")).await?;
            let latest = value
                .get("builds")
                .and_then(|b| b.get("latest"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut all: Vec<String> = value
                .get("builds")
                .and_then(|b| b.get("all"))
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            all.sort_by(|a, b| compare_versions(b, a));
            let mut out: Vec<LoaderBuild> = Vec::new();
            if let Some(latest) = latest {
                if !all.contains(&latest) {
                    all.insert(0, latest.clone());
                }
                out.push(LoaderBuild {
                    id: latest.clone(),
                    label: format!("Build {latest} · Latest"),
                    stable: true,
                    recommended_java: recommended_java(mc_version),
                });
            }
            for b in all {
                out.push(LoaderBuild {
                    id: b.clone(),
                    label: format!("Build {b}"),
                    stable: true,
                    recommended_java: recommended_java(mc_version),
                });
            }
            out.dedup_by(|a, b| a.id == b.id);
            if out.is_empty() {
                return Err(format!("No Purpur builds available for {mc_version}"));
            }
            Ok(out)
        }
        "fabric" => {
            let value = get_json(client, &format!("{FABRIC_BASE}/versions/loader")).await?;
            let mut out = Vec::new();
            for item in value.as_array().into_iter().flatten() {
                let Some(ver) = item.get("version").and_then(|v| v.as_str()) else {
                    continue;
                };
                out.push(LoaderBuild {
                    id: ver.to_string(),
                    label: format!("Fabric Loader {ver}"),
                    stable: item
                        .get("stable")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    recommended_java: recommended_java(mc_version),
                });
            }
            if out.is_empty() {
                return Err("No Fabric loader versions found".into());
            }
            Ok(out)
        }
        "quilt" => {
            let value = get_json(
                client,
                &format!("{QUILT_BASE}/versions/loader/{mc_version}"),
            )
            .await?;
            let mut out = Vec::new();
            for item in value.as_array().into_iter().flatten() {
                let Some(ver) = item
                    .get("loader")
                    .and_then(|l| l.get("version"))
                    .and_then(|v| v.as_str())
                else {
                    continue;
                };
                let lower = ver.to_lowercase();
                out.push(LoaderBuild {
                    id: ver.to_string(),
                    label: format!("Quilt Loader {ver}"),
                    stable: !(lower.contains("beta")
                        || lower.contains("alpha")
                        || lower.contains("rc")),
                    recommended_java: recommended_java(mc_version),
                });
            }
            if out.is_empty() {
                return Err(format!(
                    "No Quilt loader versions available for {mc_version}"
                ));
            }
            Ok(out)
        }
        "forge" => {
            let xml = get_text(client, FORGE_METADATA).await?;
            let prefix = format!("{mc_version}-");
            let mut list: Vec<String> = parse_xml_versions(&xml)
                .into_iter()
                .filter_map(|v| v.strip_prefix(&prefix).map(|s| s.to_string()))
                .collect();
            list = desc_names(list);
            if list.is_empty() {
                return Err(format!("No Forge builds available for {mc_version}"));
            }
            Ok(list
                .into_iter()
                .map(|v| {
                    let stable = !v.to_lowercase().contains("beta");
                    LoaderBuild {
                        label: format!("Forge {mc_version}-{v}"),
                        id: v,
                        stable,
                        recommended_java: recommended_java(mc_version),
                    }
                })
                .collect())
        }
        "neoforge" => {
            let xml = get_text(client, NEOFORGE_METADATA).await?;
            let mut list: Vec<String> = parse_xml_versions(&xml)
                .into_iter()
                .filter(|v| neoforge_mc(v).as_deref() == Some(mc_version))
                .collect();
            list = desc_names(list);
            if list.is_empty() {
                return Err(format!("No NeoForge builds available for {mc_version}"));
            }
            Ok(list
                .into_iter()
                .map(|v| {
                    let lower = v.to_lowercase();
                    let stable = !(lower.contains("beta")
                        || lower.contains("alpha")
                        || lower.contains("rc")
                        || lower.contains("snapshot"));
                    LoaderBuild {
                        label: format!("NeoForge {v}"),
                        id: v,
                        stable,
                        recommended_java: recommended_java(mc_version),
                    }
                })
                .collect())
        }
        "bungeecord" => Ok(vec![LoaderBuild {
            id: "latest".into(),
            label: "Latest successful build".into(),
            stable: true,
            recommended_java: Some(17),
        }]),
        other => Err(format!("Unsupported server software: {other}")),
    }
}

fn pick_fill_download(build: &Value) -> Option<(String, Option<String>)> {
    let downloads = build.get("downloads")?.as_object()?;
    let chosen = downloads
        .get("server:default")
        .or_else(|| downloads.values().next())?;
    let url = chosen.get("url")?.as_str()?.to_string();
    let sha256 = chosen
        .get("checksums")
        .and_then(|c| c.get("sha256"))
        .and_then(|c| c.as_str())
        .map(|s| s.to_string());
    Some((url, sha256))
}

async fn run_installer(
    _state: &Arc<AppState>,
    java: &str,
    args: Vec<String>,
    workdir: &std::path::Path,
    label: &str,
) -> Result<(), String> {
    let java_bin = java.to_string();
    let cwd = workdir.to_path_buf();
    let args2 = args.clone();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(&java_bin)
            .args(&args2)
            .current_dir(&cwd)
            .output()
    })
    .await
    .map_err(|e| format!("{label} task failed: {e}"))?
    .map_err(|e| format!("Could not run {label} with Java '{java}': {e}"))?;
    if !output.status.success() {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let clean = crate::util::strip_ansi(&combined);
        let tail: Vec<&str> = clean.lines().rev().take(25).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(format!(
            "{label} failed (exit code {:?}).\n{}",
            output.status.code(),
            tail.join("\n")
        ));
    }
    Ok(())
}

fn find_root_launch_jar(dir: &std::path::Path, prefixes: &[&str]) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut candidates: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if !lower.ends_with(".jar") {
            continue;
        }
        if lower.contains("installer") || lower.contains("-shim") || lower == "server.jar" {
            continue;
        }
        if prefixes.iter().any(|p| lower.starts_with(p)) {
            candidates.push(name);
        }
    }
    candidates.sort_by_key(|c| {
        let lower = c.to_lowercase();
        if lower.contains("universal") {
            0
        } else if lower.contains("server") || lower.contains("launch") {
            1
        } else {
            2
        }
    });
    candidates.into_iter().next()
}

fn finish_forge_launch(
    dir: &std::path::Path,
    cfg: &mut ServerConfig,
    prefixes: &[&str],
) -> Result<(), String> {
    if dir.join("run.sh").exists() && !cfg!(windows) {
        cfg.launch_kind = "run_script".into();
        cfg.jar_file = "run.sh".into();
        Ok(())
    } else if dir.join("run.bat").exists() && cfg!(windows) {
        cfg.launch_kind = "run_script".into();
        cfg.jar_file = "run.bat".into();
        Ok(())
    } else if let Some(jar) = find_root_launch_jar(dir, prefixes) {
        cfg.launch_kind = "jar".into();
        cfg.jar_file = jar;
        Ok(())
    } else {
        Err("The installer finished but no launch script or server jar was found".into())
    }
}

/// Downloads/installs the selected server software into the server directory and updates `cfg`.
pub async fn install_loader(
    app: &AppHandle,
    state: &Arc<AppState>,
    cfg: &mut ServerConfig,
) -> Result<(), String> {
    let dir = state.server_dir(&cfg.id)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create server directory: {e}"))?;
    let sid = cfg.id.clone();
    let loader = cfg.loader.clone();
    let mc = cfg.mc_version.clone();

    match loader.as_str() {
        "vanilla" => {
            let client = &state.client;
            let manifest = get_json(client, MOJANG_MANIFEST).await?;
            let url = manifest
                .get("versions")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|v| v.get("id").and_then(|x| x.as_str()) == Some(mc.as_str()))
                })
                .and_then(|v| v.get("url"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    format!("Minecraft version {mc} was not found in Mojang's manifest")
                })?
                .to_string();
            emit_progress(
                app,
                &sid,
                8,
                "download",
                "Resolving Minecraft server download…",
                false,
            );
            let version_json = get_json(client, &url).await?;
            let server = &version_json["downloads"]["server"];
            let server_url = server["url"]
                .as_str()
                .ok_or("Mojang did not provide a server download for this version")?;
            let sha1 = server["sha1"].as_str();
            let dest = dir.join("server.jar");
            download_to_path(client, server_url, &dest, None, None, |done, total| {
                let pct = 10 + (done.saturating_mul(70) / total.unwrap_or(done.max(1))) as u32;
                emit_progress(
                    app,
                    &sid,
                    pct.min(80),
                    "download",
                    "Downloading Vanilla server jar…",
                    total.is_none(),
                );
            })
            .await?;
            let _ = sha1;
            cfg.jar_file = "server.jar".into();
            cfg.launch_kind = "jar".into();
            cfg.loader_version = Some(mc.clone());
        }
        "paper" | "folia" | "velocity" | "waterfall" => {
            let project = fill_project(&loader).ok_or("Unknown PaperMC project")?;
            let client = &state.client;
            emit_progress(
                app,
                &sid,
                4,
                "download",
                "Resolving build from PaperMC…",
                false,
            );
            let builds = get_json(
                client,
                &format!("{FILL_BASE}/projects/{project}/versions/{mc}/builds"),
            )
            .await?;
            let arr = builds.as_array().ok_or("Unexpected PaperMC API response")?;
            let chosen = match &cfg.loader_version {
                Some(want) => arr.iter().find(|b| {
                    b.get("id").map(|i| match i {
                        Value::String(s) => s == want,
                        Value::Number(n) => &n.to_string() == want,
                        _ => false,
                    }) == Some(true)
                }),
                None => arr.first(),
            }
            .ok_or_else(|| format!("No build found for {loader} {mc}"))?;
            let (url, sha256) =
                pick_fill_download(chosen).ok_or("Could not find a server download URL")?;
            let build_id = match chosen.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => "latest".into(),
            };
            let dest = dir.join("server.jar");
            download_to_path(
                client,
                &url,
                &dest,
                None,
                sha256.as_deref(),
                |done, total| {
                    let pct = 8 + (done.saturating_mul(72) / total.unwrap_or(done.max(1))) as u32;
                    emit_progress(
                        app,
                        &sid,
                        pct.min(80),
                        "download",
                        &format!("Downloading {project} build {build_id}…"),
                        total.is_none(),
                    );
                },
            )
            .await?;
            cfg.jar_file = "server.jar".into();
            cfg.launch_kind = "jar".into();
            cfg.loader_version = Some(build_id);
        }
        "purpur" => {
            let client = &state.client;
            emit_progress(app, &sid, 4, "download", "Resolving Purpur build…", false);
            let info = get_json(client, &format!("{PURPUR_BASE}/{mc}")).await?;
            let latest = info["builds"]["latest"]
                .as_str()
                .map(|s| s.to_string())
                .ok_or_else(|| format!("No Purpur builds available for {mc}"))?;
            let build = match &cfg.loader_version {
                Some(want) if !want.is_empty() && want != "latest" => want.clone(),
                _ => latest,
            };
            let url = format!("{PURPUR_BASE}/{mc}/{build}/download");
            let dest = dir.join("server.jar");
            download_to_path(client, &url, &dest, None, None, |done, total| {
                let pct = 8 + (done.saturating_mul(72) / total.unwrap_or(done.max(1))) as u32;
                emit_progress(
                    app,
                    &sid,
                    pct.min(80),
                    "download",
                    &format!("Downloading Purpur build {build}…"),
                    total.is_none(),
                );
            })
            .await?;
            cfg.jar_file = "server.jar".into();
            cfg.launch_kind = "jar".into();
            cfg.loader_version = Some(build);
        }
        "fabric" => {
            let client = &state.client;
            emit_progress(app, &sid, 4, "download", "Resolving Fabric loader…", false);
            let loader_version = match &cfg.loader_version {
                Some(v) if !v.is_empty() => v.clone(),
                _ => {
                    let list = get_json(client, &format!("{FABRIC_BASE}/versions/loader")).await?;
                    list.as_array()
                        .and_then(|a| a.first())
                        .and_then(|v| v.get("version"))
                        .and_then(|v| v.as_str())
                        .ok_or("Could not resolve a Fabric loader version")?
                        .to_string()
                }
            };
            let installers = get_json(client, &format!("{FABRIC_BASE}/versions/installer")).await?;
            let installer_version = installers
                .as_array()
                .and_then(|a| a.first())
                .and_then(|v| v.get("version"))
                .and_then(|v| v.as_str())
                .ok_or("Could not resolve a Fabric installer version")?
                .to_string();
            let url = format!("{FABRIC_BASE}/versions/loader/{mc}/{loader_version}/{installer_version}/server/jar");
            let dest = dir.join("server.jar");
            download_to_path(client, &url, &dest, None, None, |done, total| {
                let pct = 12 + (done.saturating_mul(66) / total.unwrap_or(done.max(1))) as u32;
                emit_progress(
                    app,
                    &sid,
                    pct.min(80),
                    "download",
                    "Downloading Fabric server launcher…",
                    total.is_none(),
                );
            })
            .await?;
            cfg.jar_file = "server.jar".into();
            cfg.launch_kind = "jar".into();
            cfg.loader_version = Some(loader_version);
        }
        "quilt" => {
            let client = &state.client;
            emit_progress(app, &sid, 4, "download", "Resolving Quilt loader…", false);
            let loader_version = match &cfg.loader_version {
                Some(v) if !v.is_empty() => v.clone(),
                _ => {
                    let list =
                        get_json(client, &format!("{QUILT_BASE}/versions/loader/{mc}")).await?;
                    list.as_array()
                        .and_then(|a| a.first())
                        .and_then(|v| v.get("loader"))
                        .and_then(|l| l.get("version"))
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| format!("No Quilt loader versions available for {mc}"))?
                        .to_string()
                }
            };
            let installers = get_json(client, &format!("{QUILT_BASE}/versions/installer")).await?;
            let installer = installers
                .as_array()
                .and_then(|a| a.first())
                .ok_or("Could not resolve Quilt installer")?;
            let inst_url = installer["url"]
                .as_str()
                .ok_or("Quilt installer has no download URL")?;
            emit_progress(
                app,
                &sid,
                10,
                "download",
                "Downloading Quilt installer…",
                true,
            );
            let inst_path = dir.join(".fable").join("quilt-installer.jar");
            download_to_path(client, inst_url, &inst_path, None, None, |_, _| {}).await?;
            emit_progress(
                app,
                &sid,
                30,
                "installer",
                "Running Quilt installer (downloading Minecraft + libraries)…",
                true,
            );
            let args: Vec<String> = vec![
                "-jar".into(),
                inst_path.to_string_lossy().to_string(),
                "install".into(),
                "server".into(),
                mc.clone(),
                loader_version.clone(),
                format!("--install-dir={}", dir.to_string_lossy()),
                "--download-server".into(),
            ];
            run_installer(state, &cfg.java_path, args, &dir, "Quilt installer").await?;
            let _ = std::fs::remove_file(&inst_path);
            cfg.jar_file = if dir.join("quilt-server-launch.jar").exists() {
                "quilt-server-launch.jar".into()
            } else if dir.join("server.jar").exists() {
                "server.jar".into()
            } else {
                return Err("Quilt installed but no launcher jar was found".into());
            };
            cfg.launch_kind = "jar".into();
            cfg.loader_version = Some(loader_version);
        }
        "forge" => {
            let client = &state.client;
            emit_progress(app, &sid, 4, "download", "Resolving Forge build…", false);
            let version_id = match &cfg.loader_version {
                Some(v) if !v.is_empty() => v.clone(),
                _ => get_loader_builds(client, "forge", &mc)
                    .await?
                    .into_iter()
                    .next()
                    .map(|b| b.id)
                    .ok_or_else(|| format!("No Forge builds available for {mc}"))?,
            };
            let full = format!("{mc}-{version_id}");
            let url = format!("{FORGE_MAVEN}/{full}/forge-{full}-installer.jar");
            emit_progress(
                app,
                &sid,
                10,
                "download",
                "Downloading Forge installer…",
                true,
            );
            let inst_path = dir.join(".fable").join("forge-installer.jar");
            download_to_path(client, &url, &inst_path, None, None, |_, _| {}).await?;
            emit_progress(
                app,
                &sid,
                25,
                "installer",
                "Running Forge installer (downloading libraries, this can take a while)…",
                true,
            );
            let args: Vec<String> = vec![
                "-jar".into(),
                inst_path.to_string_lossy().to_string(),
                "--installServer".into(),
            ];
            let result = run_installer(state, &cfg.java_path, args, &dir, "Forge installer").await;
            let _ = std::fs::remove_file(&inst_path);
            let _ = std::fs::remove_file(dir.join("forge-installer.jar.log"));
            result?;
            finish_forge_launch(&dir, cfg, &["forge-"])?;
            cfg.loader_version = Some(version_id);
        }
        "neoforge" => {
            let client = &state.client;
            emit_progress(app, &sid, 4, "download", "Resolving NeoForge build…", false);
            let version_id = match &cfg.loader_version {
                Some(v) if !v.is_empty() => v.clone(),
                _ => get_loader_builds(client, "neoforge", &mc)
                    .await?
                    .into_iter()
                    .next()
                    .map(|b| b.id)
                    .ok_or_else(|| format!("No NeoForge builds available for {mc}"))?,
            };
            let url = format!("{NEOFORGE_MAVEN}/{version_id}/neoforge-{version_id}-installer.jar");
            emit_progress(
                app,
                &sid,
                10,
                "download",
                "Downloading NeoForge installer…",
                true,
            );
            let inst_path = dir.join(".fable").join("neoforge-installer.jar");
            download_to_path(client, &url, &inst_path, None, None, |_, _| {}).await?;
            emit_progress(
                app,
                &sid,
                25,
                "installer",
                "Running NeoForge installer (downloading libraries, this can take a while)…",
                true,
            );
            let args: Vec<String> = vec![
                "-jar".into(),
                inst_path.to_string_lossy().to_string(),
                "--installServer".into(),
            ];
            let result =
                run_installer(state, &cfg.java_path, args, &dir, "NeoForge installer").await;
            let _ = std::fs::remove_file(&inst_path);
            let _ = std::fs::remove_file(dir.join("neoforge-installer.jar.log"));
            result?;
            finish_forge_launch(&dir, cfg, &["neoforge-"])?;
            cfg.loader_version = Some(version_id);
        }
        "bungeecord" => {
            let client = &state.client;
            emit_progress(app, &sid, 8, "download", "Downloading BungeeCord…", false);
            let dest = dir.join("server.jar");
            download_to_path(client, BUNGEE_URL, &dest, None, None, |done, total| {
                let pct = 8 + (done.saturating_mul(72) / total.unwrap_or(done.max(1))) as u32;
                emit_progress(
                    app,
                    &sid,
                    pct.min(80),
                    "download",
                    "Downloading BungeeCord…",
                    total.is_none(),
                );
            })
            .await?;
            cfg.jar_file = "server.jar".into();
            cfg.launch_kind = "jar".into();
            cfg.loader_version = Some("latest".into());
        }
        other => return Err(format!("Unsupported server software: {other}")),
    }
    emit_progress(
        app,
        &sid,
        86,
        "finishing",
        "Server software installed",
        false,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_versions_map_to_minecraft_versions() {
        assert_eq!(neoforge_mc("21.1.268").as_deref(), Some("1.21.1"));
        assert_eq!(neoforge_mc("20.4.237").as_deref(), Some("1.20.4"));
        assert_eq!(neoforge_mc("26.3.0.117").as_deref(), Some("26.3"));
        assert_eq!(neoforge_mc("26.4.1.5-beta").as_deref(), Some("26.4.1"));
        assert_eq!(
            neoforge_mc("26.1.0.0-alpha.1+snapshot-1").as_deref(),
            Some("26.1")
        );
    }

    #[test]
    fn parses_maven_metadata_versions() {
        let xml = r#"<metadata><versioning><versions><version>1.20.1-47.4.0</version><version>1.20.1-47.4.1</version></versions></versioning></metadata>"#;
        assert_eq!(
            parse_xml_versions(xml),
            vec!["1.20.1-47.4.0", "1.20.1-47.4.1"]
        );
    }

    #[test]
    fn only_known_loaders_are_accepted() {
        assert!(is_known_loader("paper"));
        assert!(is_known_loader("neoforge"));
        assert!(!is_known_loader("spigot"));
        assert!(!is_known_loader(""));
    }
}
