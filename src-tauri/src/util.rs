use crate::models::{LogLine, RuntimeView, ServerStats};
use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256, Sha512};
use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

pub const USER_AGENT: &str = "FableServersMC/0.1.0 (Minecraft server manager; local desktop app)";

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if let Some(&next) = chars.peek() {
                if next == '[' {
                    chars.next();
                    for c2 in chars.by_ref() {
                        if ('@'..='~').contains(&c2) {
                            break;
                        }
                    }
                    continue;
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

pub fn sanitize_server_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 72 {
        return Err("Invalid server id".into());
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid server id".into());
    }
    Ok(())
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or(name);
    let cleaned: String = base
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '.' | '_' | '-' | '+' | '(' | ')' | '[' | ']' | ' ' | '@')
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "file".to_string()
    } else if cleaned.chars().count() > 180 {
        cleaned.chars().take(180).collect()
    } else {
        cleaned
    }
}

/// Safely join a client supplied relative path into `root`.
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.replace('\\', "/");
    let mut out = root.to_path_buf();
    for comp in Path::new(&rel).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => return Err("Path escapes the server directory".into()),
        }
    }
    Ok(out)
}

pub fn to_rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

pub fn version_nums(s: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.parse::<u64>().unwrap_or(0));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.parse::<u64>().unwrap_or(0));
    }
    out
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let va = version_nums(a);
    let vb = version_nums(b);
    let len = va.len().max(vb.len());
    for i in 0..len {
        let x = *va.get(i).unwrap_or(&0);
        let y = *vb.get(i).unwrap_or(&0);
        match x.cmp(&y) {
            Ordering::Equal => continue,
            ord => return ord,
        }
    }
    a.cmp(b)
}

/// Best-effort minimum Java major version for a Minecraft version.
pub fn recommended_java(mc: &str) -> Option<u32> {
    if mc.is_empty() {
        return None;
    }
    if mc.starts_with("26.") {
        return Some(25);
    }
    let nums = version_nums(mc);
    if nums.len() < 2 {
        return None;
    }
    let major = nums[0];
    let minor = nums[1];
    let patch = *nums.get(2).unwrap_or(&0);
    if major != 1 {
        return None;
    }
    Some(match (minor, patch) {
        (m, _) if m >= 21 => 21,
        (20, p) if p >= 5 => 21,
        (m, _) if m >= 18 => 17,
        (17, _) => 16,
        (m, _) if m >= 12 => 8,
        _ => 8,
    })
}

pub fn proxy_loaders() -> [&'static str; 3] {
    ["velocity", "waterfall", "bungeecord"]
}

pub fn is_proxy(loader: &str) -> bool {
    proxy_loaders().contains(&loader)
}

pub fn local_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("8.8.8.8:80")?;
            socket.local_addr()
        })
        .map(|addr| addr.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub server_id: String,
    pub percent: u32,
    pub stage: String,
    pub message: String,
    pub indeterminate: bool,
}

pub fn emit_progress(
    app: &AppHandle,
    server_id: &str,
    percent: u32,
    stage: &str,
    message: &str,
    indeterminate: bool,
) {
    let _ = app.emit(
        "install-progress",
        ProgressEvent {
            server_id: server_id.to_string(),
            percent,
            stage: stage.to_string(),
            message: message.to_string(),
            indeterminate,
        },
    );
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatusEvent {
    pub server_id: String,
    pub status: String,
    pub exit_code: Option<i32>,
}

pub fn emit_status(app: &AppHandle, server_id: &str, status: &str, exit_code: Option<i32>) {
    let _ = app.emit(
        "server-status",
        StatusEvent {
            server_id: server_id.to_string(),
            status: status.to_string(),
            exit_code,
        },
    );
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LogEvent {
    pub server_id: String,
    pub entry: LogLine,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LogBatchEvent {
    pub server_id: String,
    pub entries: Vec<LogLine>,
}

/// Server startup (especially Forge/NeoForge modpacks) can print thousands of
/// log lines in a few seconds. Emitting one Tauri event per line floods the
/// WebView IPC queue and freezes the UI, so log lines are funnelled through a
/// small batching thread and emitted as `server-log-batch` (~25 ms windows,
/// capped at 400 lines per event).
static LOG_TX: OnceLock<Sender<(String, LogLine)>> = OnceLock::new();

fn push_pending_log(
    batches: &mut std::collections::HashMap<String, Vec<LogLine>>,
    order: &mut Vec<String>,
    server_id: String,
    entry: LogLine,
) {
    if !batches.contains_key(&server_id) {
        order.push(server_id.clone());
    }
    batches.entry(server_id).or_default().push(entry);
}

pub fn start_log_batcher(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<(String, LogLine)>();
    if LOG_TX.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || {
        const WINDOW: Duration = Duration::from_millis(25);
        const MAX_BATCH: usize = 400;
        loop {
            let Ok((server_id, entry)) = rx.recv() else {
                break;
            };
            let mut batches: std::collections::HashMap<String, Vec<LogLine>> =
                std::collections::HashMap::new();
            let mut order: Vec<String> = Vec::new();
            let mut total = 0usize;
            push_pending_log(&mut batches, &mut order, server_id, entry);
            total += 1;
            let deadline = Instant::now() + WINDOW;
            while total < MAX_BATCH {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                match rx.recv_timeout(deadline - now) {
                    Ok((server_id, entry)) => {
                        push_pending_log(&mut batches, &mut order, server_id, entry);
                        total += 1;
                    }
                    Err(_) => break,
                }
            }
            for server_id in order {
                if let Some(mut entries) = batches.remove(&server_id) {
                    if entries.len() == 1 {
                        let entry = entries.remove(0);
                        let _ = app.emit(
                            "server-log",
                            LogEvent {
                                server_id,
                                entry,
                            },
                        );
                    } else {
                        let _ = app.emit(
                            "server-log-batch",
                            LogBatchEvent {
                                server_id,
                                entries,
                            },
                        );
                    }
                }
            }
        }
    });
}

pub fn emit_log(app: &AppHandle, server_id: &str, entry: &LogLine) {
    if let Some(tx) = LOG_TX.get() {
        if tx.send((server_id.to_string(), entry.clone())).is_ok() {
            return;
        }
    }
    let _ = app.emit(
        "server-log",
        LogEvent {
            server_id: server_id.to_string(),
            entry: entry.clone(),
        },
    );
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEvent {
    pub server_id: Option<String>,
    pub message: String,
}

pub fn emit_error(app: &AppHandle, server_id: Option<&str>, message: &str) {
    let _ = app.emit(
        "server-error",
        ErrorEvent {
            server_id: server_id.map(|s| s.to_string()),
            message: message.to_string(),
        },
    );
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ContentChangedEvent {
    pub server_id: String,
}

pub fn emit_content_changed(app: &AppHandle, server_id: &str) {
    let _ = app.emit(
        "content-changed",
        ContentChangedEvent {
            server_id: server_id.to_string(),
        },
    );
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TaskRanEvent {
    pub server_id: String,
    pub task_id: String,
    pub name: String,
    pub success: bool,
    pub message: String,
}

pub fn emit_task_ran(
    app: &AppHandle,
    server_id: &str,
    task_id: &str,
    name: &str,
    success: bool,
    message: &str,
) {
    let _ = app.emit(
        "task-ran",
        TaskRanEvent {
            server_id: server_id.to_string(),
            task_id: task_id.to_string(),
            name: name.to_string(),
            success,
            message: message.to_string(),
        },
    );
}

pub fn runtime_view(
    server_id: &str,
    status: &str,
    pid: Option<u32>,
    started_at: Option<i64>,
    players: &[String],
    exit_code: Option<i32>,
) -> RuntimeView {
    RuntimeView {
        server_id: server_id.to_string(),
        status: status.to_string(),
        pid,
        started_at,
        uptime_secs: started_at
            .map(|s| (now_ts() - s).max(0) as u64)
            .unwrap_or(0),
        players: players.to_vec(),
        exit_code,
    }
}

pub fn stats_from_view(
    view: &RuntimeView,
    cpu_percent: f32,
    memory_bytes: u64,
    memory_mb: f64,
) -> ServerStats {
    ServerStats {
        cpu_percent,
        memory_bytes,
        memory_mb,
        uptime_secs: view.uptime_secs,
        players: view.players.clone(),
        status: view.status.clone(),
        pid: view.pid,
        started_at: view.started_at,
        exit_code: view.exit_code,
    }
}

pub fn status_is_active(status: &str) -> bool {
    matches!(status, "starting" | "running" | "stopping" | "restarting")
}

pub fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(1800))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

pub async fn get_json(client: &reqwest::Client, url: &str) -> Result<serde_json::Value, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Request failed ({status}) for {url}"));
    }
    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("Invalid JSON response: {e}"))
}

pub async fn get_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Request failed ({status}) for {url}"));
    }
    resp.text()
        .await
        .map_err(|e| format!("Failed to read response: {e}"))
}

/// Stream a URL to a file, optionally verifying sha512/sha256 hashes.
pub async fn download_to_path<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha512: Option<&str>,
    expected_sha256: Option<&str>,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Could not create directory: {e}"))?;
    }
    let mut part_os = dest.as_os_str().to_os_string();
    part_os.push(".part");
    let part = PathBuf::from(part_os);

    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(e) => return Err(format!("Download failed: {e}")),
    };
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Download failed ({status}) for {url}"));
    }
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| format!("Could not write file: {e}"))?;
    let mut stream = resp.bytes_stream();
    let mut hasher = Sha512::new();
    let mut hasher256 = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut stream_error: Option<String> = None;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(chunk) => {
                if let Err(e) = file.write_all(&chunk).await {
                    stream_error = Some(format!("Could not write file: {e}"));
                    break;
                }
                hasher.update(&chunk);
                hasher256.update(&chunk);
                downloaded += chunk.len() as u64;
                on_progress(downloaded, total);
            }
            Err(e) => {
                stream_error = Some(format!("Download interrupted: {e}"));
                break;
            }
        }
    }
    if stream_error.is_none() {
        if let Err(e) = file.flush().await {
            stream_error = Some(format!("Could not finish writing file: {e}"));
        }
    }
    drop(file);
    if let Some(err) = stream_error {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(err);
    }

    let mut ok = true;
    let mut err = String::new();
    if let Some(expected) = expected_sha512 {
        if !expected.is_empty() {
            let got = hex::encode(hasher.finalize());
            if !got.eq_ignore_ascii_case(expected) {
                ok = false;
                err = "SHA-512 checksum mismatch".into();
            }
        }
    }
    if ok {
        if let Some(expected) = expected_sha256 {
            if !expected.is_empty() {
                let got = hex::encode(hasher256.finalize());
                if !got.eq_ignore_ascii_case(expected) {
                    ok = false;
                    err = "SHA-256 checksum mismatch".into();
                }
            }
        }
    }
    if !ok {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(format!("{err} while downloading {url}"));
    }
    tokio::fs::rename(&part, dest)
        .await
        .map_err(|e| format!("Could not finalize downloaded file: {e}"))?;
    Ok(downloaded)
}

pub fn sha512_file(path: &Path) -> Result<String, String> {
    let data =
        std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let mut hasher = Sha512::new();
    hasher.update(&data);
    Ok(hex::encode(hasher.finalize()))
}

pub fn sha1_bytes(data: &[u8]) -> String {
    use sha1::Sha1;
    let mut hasher = Sha1::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_blocks_traversal() {
        let root = Path::new("/srv/server");
        assert!(safe_join(root, "../secret").is_err());
        assert!(safe_join(root, "config/../../secret").is_err());
        assert!(safe_join(root, "/etc/passwd").is_err());
        assert_eq!(
            safe_join(root, "config/a.toml").unwrap(),
            Path::new("/srv/server/config/a.toml")
        );
        assert_eq!(safe_join(root, "").unwrap(), root);
    }

    #[test]
    fn filenames_are_sanitized() {
        assert_eq!(sanitize_filename("../../evil.jar"), "evil.jar");
        assert_eq!(
            sanitize_filename("mod+1.2 (beta).jar"),
            "mod+1.2 (beta).jar"
        );
        assert_eq!(sanitize_filename("..."), "file");
        assert_eq!(sanitize_filename("a/b/c"), "c");
    }

    #[test]
    fn strips_ansi_sequences() {
        assert_eq!(strip_ansi("\u{1b}[31mERROR\u{1b}[0m rest"), "ERROR rest");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn java_recommendations_match_minecraft() {
        assert_eq!(recommended_java("26.4.1"), Some(25));
        assert_eq!(recommended_java("1.21.4"), Some(21));
        assert_eq!(recommended_java("1.20.6"), Some(21));
        assert_eq!(recommended_java("1.20.4"), Some(17));
        assert_eq!(recommended_java("1.18.2"), Some(17));
        assert_eq!(recommended_java("1.17.1"), Some(16));
        assert_eq!(recommended_java("1.16.5"), Some(8));
        assert_eq!(recommended_java("1.12.2"), Some(8));
    }

    #[test]
    fn version_comparison_is_numeric() {
        assert_eq!(compare_versions("1.21.11", "1.21.4"), Ordering::Greater);
        assert_eq!(compare_versions("26.4.1", "26.3"), Ordering::Greater);
        assert_eq!(compare_versions("1.20.1", "1.20.1"), Ordering::Equal);
        assert_eq!(compare_versions("47.4.32", "47.4.5"), Ordering::Greater);
    }

    #[test]
    fn server_ids_are_validated() {
        assert!(sanitize_server_id("abc-123_X").is_ok());
        assert!(sanitize_server_id("../etc").is_err());
        assert!(sanitize_server_id("").is_err());
    }
}
