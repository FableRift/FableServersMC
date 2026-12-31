//! Built-in updater for standalone executables.
//!
//! Releases are plain executables on GitHub Releases (no `.deb`, `.rpm`,
//! AppImage or MSI wrappers). `latest.json` lists the asset URL + minisign
//! signature for each supported platform. We download the new executable,
//! verify the signature (and that the signature is bound to the announced
//! version), replace the running executable in place, and restart.

use crate::state::AppState;
use crate::util::compare_versions;
use base64::Engine;
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

const UPDATE_ENDPOINT: &str =
    "https://github.com/FableRift/FableServersMC/releases/latest/download/latest.json";
const UPDATE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDNBNkREREI5QTdGMDVBREYKUldUZld2Q251ZDF0T3RDOGVYVllxYi9BZWN2RzljanZEWnFtbTVGejFoaW5uVWtGdXYvcm1oTDQK";
const MAX_UPDATE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Deserialize, Serialize, Clone, Debug)]
struct UpdateManifest {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    pub_date: String,
    #[serde(default)]
    platforms: HashMap<String, UpdatePlatform>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
struct UpdatePlatform {
    url: String,
    signature: String,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: String,
    pub date: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub version: String,
    #[serde(default)]
    pub restart_handled: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    phase: String,
    downloaded: u64,
    total: u64,
    progress: u32,
    message: String,
}

fn platform_key() -> Result<&'static str, String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return Ok("linux-x86_64");
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return Ok("windows-x86_64");
    }
    #[allow(unreachable_code)]
    Err("Automatic updates are only published for Linux x86_64 and Windows x86_64 builds.".into())
}

async fn fetch_manifest(client: &reqwest::Client) -> Result<UpdateManifest, String> {
    let url = format!("{UPDATE_ENDPOINT}?t={}", crate::util::now_ts());
    let resp = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, format!("Fable-Servers/{}", env!("CARGO_PKG_VERSION")))
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .header(reqwest::header::PRAGMA, "no-cache")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub Releases to check for updates: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!(
            "Update server returned HTTP {} while checking for updates.",
            status.as_u16()
        ));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Could not read the update manifest: {e}"))?;
    serde_json::from_str::<UpdateManifest>(&text)
        .map_err(|e| format!("The update manifest from GitHub is invalid: {e}"))
}

fn decode_base64_text(value: &str, label: &str) -> Result<String, String> {
    let cleaned: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .map_err(|e| format!("Could not decode the update {label}: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("The update {label} is not valid UTF-8: {e}"))
}

fn versions_match(a: &str, b: &str) -> bool {
    let a = a.trim().trim_start_matches('v');
    let b = b.trim().trim_start_matches('v');
    a == b || compare_versions(a, b) == Ordering::Equal
}

/// Verifies the Tauri/minisign signature over the downloaded executable and
/// checks that the signature is bound to the announced app version.
fn verify_update_signature(
    data: &[u8],
    release_signature: &str,
    pub_key: &str,
    announced_version: &str,
) -> Result<(), String> {
    let pub_key_decoded = decode_base64_text(pub_key, "public key")?;
    let public_key = PublicKey::decode(&pub_key_decoded)
        .map_err(|e| format!("Could not parse the update public key: {e}"))?;
    let signature_decoded = decode_base64_text(release_signature, "signature")?;
    let signature = Signature::decode(&signature_decoded)
        .map_err(|e| format!("Could not parse the update signature: {e}"))?;
    public_key
        .verify(data, &signature, true)
        .map_err(|_| "The downloaded update failed signature verification. It was not installed.".to_string())?;
    let signed_version = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"));
    match signed_version {
        Some(v) if versions_match(v, announced_version) => Ok(()),
        Some(v) => Err(format!(
            "The update signature is for version {v}, but the manifest announced {announced_version}."
        )),
        None => Err("The update signature is not bound to a version and was rejected.".into()),
    }
}

async fn check_inner(state: &Arc<AppState>) -> Result<Option<UpdateInfo>, String> {
    let manifest = fetch_manifest(&state.client).await?;
    let current = env!("CARGO_PKG_VERSION");
    if compare_versions(&manifest.version, current) != Ordering::Greater {
        return Ok(None);
    }
    let key = platform_key()?;
    let platform = manifest.platforms.get(key).ok_or_else(|| {
        format!(
            "Release {} does not contain a download for {key}.",
            manifest.version
        )
    })?;
    if !platform.url.starts_with("https://") {
        return Err("The update manifest points to an insecure download URL.".into());
    }
    Ok(Some(UpdateInfo {
        version: manifest.version,
        current_version: current.to_string(),
        notes: manifest.notes,
        date: if manifest.pub_date.is_empty() {
            None
        } else {
            Some(manifest.pub_date)
        },
        size_bytes: platform.size,
    }))
}

#[tauri::command]
pub async fn update_check(state: State<'_, Arc<AppState>>) -> Result<Option<UpdateInfo>, String> {
    let state = state.inner().clone();
    check_inner(&state).await
}

fn emit_update(app: &AppHandle, phase: &str, downloaded: u64, total: u64, message: &str) {
    let progress = if total > 0 {
        ((downloaded as f64 / total as f64) * 100.0).min(100.0).round() as u32
    } else {
        0
    };
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            phase: phase.to_string(),
            downloaded,
            total,
            progress,
            message: message.to_string(),
        },
    );
}

#[cfg(unix)]
fn install_binary(exe: &Path, data: &[u8]) -> Result<bool, String> {
    use std::os::unix::fs::PermissionsExt;
    let parent = exe
        .parent()
        .ok_or_else(|| "Could not find the folder of the current executable.".to_string())?;
    let file_name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Could not find the current executable name.".to_string())?;
    let tmp = parent.join(format!(".{file_name}.update-new"));
    fs::write(&tmp, data).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!(
            "Could not write the update next to the current executable in {}. Move Fable Servers to a writable folder (for example your home folder) and try again: {e}",
            parent.display()
        )
    })?;
    let mode = fs::metadata(exe)
        .map(|m| m.permissions().mode() | 0o755)
        .unwrap_or(0o755);
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode));
    if let Err(e) = fs::rename(&tmp, exe) {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Could not replace the executable at {}: {e}",
            exe.display()
        ));
    }
    Ok(false)
}

#[cfg(windows)]
fn install_binary(exe: &Path, data: &[u8]) -> Result<bool, String> {
    use std::process::{Command, Stdio};
    let parent = exe
        .parent()
        .ok_or_else(|| "Could not find the folder of the current executable.".to_string())?;
    let file_name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Could not find the current executable name.".to_string())?;
    let new_path = parent.join(format!("{file_name}.new"));
    let old_path = parent.join(format!("{file_name}.old"));
    let _ = fs::remove_file(&new_path);
    let _ = fs::remove_file(&old_path);
    fs::write(&new_path, data).map_err(|e| {
        let _ = fs::remove_file(&new_path);
        format!(
            "Could not write the update next to the current executable in {}. Move Fable Servers to a writable folder and try again: {e}",
            parent.display()
        )
    })?;

    // Windows allows renaming a running executable, which lets us swap in the new
    // binary; the relaunch then starts the new file from the original path.
    if fs::rename(exe, &old_path).is_ok() {
        match fs::rename(&new_path, exe) {
            Ok(()) => return Ok(false),
            Err(e) => {
                let _ = fs::rename(&old_path, exe);
                let _ = fs::remove_file(&new_path);
                return Err(format!("Could not put the new executable in place: {e}"));
            }
        }
    }

    // Fallback for locked executables: a tiny batch script waits for this process
    // to exit, swaps the files, starts the new version and deletes itself.
    let script = std::env::temp_dir().join(format!(
        "fable-servers-update-{}.cmd",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    let exe_s = exe.to_string_lossy().to_string();
    let new_s = new_path.to_string_lossy().to_string();
    let dir_s = parent.to_string_lossy().to_string();
    let script_body = format!(
        "@echo off\r\nsetlocal\r\nping -n 2 127.0.0.1 >nul\r\n:retry\r\nmove /Y \"{new_s}\" \"{exe_s}\" >nul 2>&1\r\nif errorlevel 1 (\r\n  ping -n 2 127.0.0.1 >nul\r\n  goto retry\r\n)\r\nstart \"\" /D \"{dir_s}\" \"{exe_s}\"\r\ndel \"%~f0\"\r\n"
    );
    fs::write(&script, script_body).map_err(|e| {
        let _ = fs::remove_file(&new_path);
        format!("Could not write the Windows update helper script: {e}")
    })?;
    Command::new("cmd")
        .arg("/C")
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&new_path);
            let _ = fs::remove_file(&script);
            format!("Could not start the Windows update helper: {e}")
        })?;
    Ok(true)
}

#[cfg(not(any(unix, windows)))]
fn install_binary(_exe: &Path, _data: &[u8]) -> Result<bool, String> {
    Err("Automatic updates are only supported on Linux and Windows.".into())
}

async fn install_update_inner(app: &AppHandle, state: &Arc<AppState>) -> Result<InstallResult, String> {
    let manifest = fetch_manifest(&state.client).await?;
    let current = env!("CARGO_PKG_VERSION");
    if compare_versions(&manifest.version, current) != Ordering::Greater {
        return Err("You're already running the latest version.".into());
    }
    let key = platform_key()?;
    let platform = manifest
        .platforms
        .get(key)
        .cloned()
        .ok_or_else(|| format!("Release {} has no build for {key}.", manifest.version))?;
    if !platform.url.starts_with("https://") {
        return Err("Refusing to download an update over an insecure URL.".into());
    }

    emit_update(app, "downloading", 0, platform.size.unwrap_or(0), "Downloading update…");
    let resp = state
        .client
        .get(&platform.url)
        .header(reqwest::header::USER_AGENT, format!("Fable-Servers/{current}"))
        .timeout(Duration::from_secs(900))
        .send()
        .await
        .map_err(|e| format!("Could not download the update: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("The update download returned HTTP {}.", status.as_u16()));
    }
    let total = resp
        .content_length()
        .or(platform.size)
        .unwrap_or(0);
    if total > MAX_UPDATE_BYTES {
        return Err("The update download is unexpectedly large and was rejected.".into());
    }
    let mut data: Vec<u8> = Vec::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("The update download was interrupted: {e}"))?;
        downloaded += chunk.len() as u64;
        if downloaded > MAX_UPDATE_BYTES {
            return Err("The update download exceeded the size limit and was rejected.".into());
        }
        data.extend_from_slice(&chunk);
        if last_emit.elapsed() >= Duration::from_millis(80) || downloaded == total {
            emit_update(app, "downloading", downloaded, total, "Downloading update…");
            last_emit = Instant::now();
        }
    }
    emit_update(app, "downloading", downloaded, total, "Verifying update signature…");

    verify_update_signature(&data, &platform.signature, UPDATE_PUBKEY, &manifest.version)?;

    // Make sure no local server is running when the executable is replaced. Cloud-linked
    // servers are refused instead of stopped so their world finishes syncing to the cloud.
    let active: Vec<crate::models::ServerConfig> = state
        .list_servers()
        .into_iter()
        .filter(|s| state.is_active(&s.id))
        .collect();
    for cfg in &active {
        if crate::cloud::is_cloud_linked(state, &cfg.id) {
            return Err(format!(
                "Stop \"{}\" before installing the update so its world finishes syncing to the cloud.",
                cfg.name
            ));
        }
    }
    for cfg in &active {
        let _ = crate::servers::request_stop(state, &cfg.id);
    }
    for _ in 0..60 {
        if active.iter().all(|cfg| !state.is_active(&cfg.id)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if let Some(still) = active.iter().find(|cfg| state.is_active(&cfg.id)) {
        return Err(format!(
            "Server \"{}\" is still stopping. Wait for it to finish, then try the update again.",
            still.name
        ));
    }

    emit_update(app, "installing", downloaded, total, "Installing update…");
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not locate the running executable: {e}"))?;
    let data_for_install = data;
    let restart_handled = tauri::async_runtime::spawn_blocking(move || install_binary(&exe, &data_for_install))
        .await
        .map_err(|e| format!("The update installer crashed: {e}"))??;

    if restart_handled {
        emit_update(app, "installing", downloaded, total, "Restarting into the new version…");
        let app_exit = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            app_exit.exit(0);
        });
    } else {
        emit_update(app, "installed", downloaded, total, "Update installed — restarting…");
    }
    Ok(InstallResult {
        version: manifest.version,
        restart_handled,
    })
}

#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<InstallResult, String> {
    let state = state.inner().clone();
    install_update_inner(&app, &state).await
}

/// Removes leftovers from a previous executable swap (e.g. `fable-servers.exe.old`
/// on Windows) once the old process has exited.
pub fn cleanup_old_update_files() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(file_name) = exe.file_name().and_then(|n| n.to_str()).map(String::from) else {
        return;
    };
    let Some(parent) = exe.parent().map(PathBuf::from) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        for suffix in [".old", ".new"] {
            let p = parent.join(format!("{file_name}{suffix}"));
            let _ = fs::remove_file(p);
        }
        let temp_new = parent.join(format!(".{file_name}.update-new"));
        let _ = fs::remove_file(temp_new);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // Created with `tauri signer sign --app-version 1.2.3` using the project's
    // release signing key. Signing a fixed test string is safe to commit.
    const TEST_PAYLOAD: &[u8] = b"fable-update-selftest-v1";
    const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUZld2Q251ZDF0T2x0dTgvekJCOFBsbXpyTERzZEpRZGdNVmZZTy9HOTk5WEhnellGWDJKRkl2MytvSy9PZUFhSFZveTRTc1lqc2kwTFVNbkVramFnUHhnbjJSM05TbndVPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NzQ4MTk4CWZpbGU6dXBkYXRlci1zZWxmdGVzdC5iaW4JdmVyc2lvbjoxLjIuMwpGalQ2emZFMDNaVGZNczVaNVhxaGh4SjlFTjdDa3JQaUp4RkJaYkdyTkw1andwRmg0TzVEaUd3V1AyYXpRQmgvdkdFam5oTVhDSUNzWHR3OEJhRHNCUT09Cg==";

    #[test]
    fn verifies_tauri_signed_update_and_version_binding() {
        verify_update_signature(TEST_PAYLOAD, TEST_SIGNATURE, UPDATE_PUBKEY, "1.2.3").unwrap();
        // Tampered payload must be rejected.
        assert!(verify_update_signature(b"tampered", TEST_SIGNATURE, UPDATE_PUBKEY, "1.2.3").is_err());
        // Signature bound to a different version must be rejected.
        assert!(verify_update_signature(TEST_PAYLOAD, TEST_SIGNATURE, UPDATE_PUBKEY, "1.2.4").is_err());
    }

    #[test]
    fn platform_key_matches_build_target() {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        assert_eq!(platform_key().unwrap(), "linux-x86_64");
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        assert_eq!(platform_key().unwrap(), "windows-x86_64");
    }
}
