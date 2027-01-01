//! Fable Cloud — shared workspaces, content-addressed snapshots, hosting leases
//! and singleplayer world checkout/check-in.
//!
//! The Cloudflare Worker + D1 + R2 backend lives in `cloudflare/`. This module
//! is the desktop sync engine and enforces the "forced sync" rules:
//!  * a cloud-linked server can only start while this device holds the hosting
//!    lease (which requires internet) and is at the cloud head revision;
//!  * stopping/periodic ticks upload changes as a new revision and only then
//!    release the lease;
//!  * local + cloud divergence is surfaced as an explicit conflict we never
//!    overwrite silently.

use crate::content::ContentEntry;
use crate::models::{ModpackRef, ServerConfig, TaskDef};
use crate::servers::{request_stop, send_command_inner, start_server_inner, suggest_port_inner};
use crate::state::AppState;
use crate::util::*;
use serde::{Deserialize, Serialize};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};
use walkdir::WalkDir;

const HOST_LEASE_TTL_SECS: i64 = 180;
const HOST_LEASE_RENEW_SECS: u64 = 60;
const HOST_SYNC_EVERY_TICKS: u64 = 5; // push while hosting every ~5 minutes
const EDIT_LEASE_TTL_SECS: i64 = 12 * 60 * 60;
const EXCLUDED_TOP_LEVEL: &[&str] = &[
    ".fable",
    "logs",
    "crash-reports",
    "cache",
    "tmp",
    "backups",
    "backup",
    ".git",
];

// ---------------------------------------------------------------------------
// Wire + local data types
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudWorkspace {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub invite_code: String,
    #[serde(default)]
    pub owner_device_id: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudDevice {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_seen: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudLock {
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub acquired_at: i64,
    #[serde(default)]
    pub expires_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudSnapshot {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub file_count: u64,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub created_by_name: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub base_revision: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudServer {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub loader: String,
    #[serde(default)]
    pub mc_version: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub head_revision: i64,
    #[serde(default)]
    pub current_snapshot_id: Option<String>,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub snapshot_count: Option<u32>,
    #[serde(default)]
    pub lock: Option<CloudLock>,
    #[serde(default)]
    pub latest_snapshot: Option<CloudSnapshot>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudFile {
    pub path: String,
    pub hash: String,
    pub size: u64,
    #[serde(default)]
    pub executable: bool,
}

fn manifest_format() -> u32 {
    1
}
fn manifest_mode() -> String {
    "full".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudMeta {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub loader: String,
    #[serde(default)]
    pub mc_version: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub java_major: Option<u32>,
    #[serde(default)]
    pub memory_min_mb: u32,
    #[serde(default)]
    pub memory_max_mb: u32,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub jar_file: String,
    #[serde(default)]
    pub launch_kind: String,
    #[serde(default)]
    pub modpack: Option<ModpackRef>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub eula_accepted: bool,
    #[serde(default)]
    pub content: Vec<ContentEntry>,
    #[serde(default)]
    pub tasks: Vec<TaskDef>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloudManifest {
    #[serde(default = "manifest_format")]
    pub format: u32,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub message: String,
    #[serde(default = "manifest_mode")]
    pub mode: String,
    #[serde(default)]
    pub base_revision: i64,
    #[serde(default)]
    pub meta: CloudMeta,
    #[serde(default)]
    pub files: Vec<CloudFile>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct CreateJoinResponse {
    workspace: CloudWorkspace,
    device: CloudDevice,
    device_token: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceResponse {
    pub workspace: CloudWorkspace,
    pub device: CloudDevice,
    #[serde(default)]
    pub devices: Vec<CloudDevice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServersResponse {
    #[serde(default)]
    servers: Vec<CloudServer>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerDetailResponse {
    pub server: CloudServer,
    #[serde(default)]
    pub snapshots: Vec<CloudSnapshot>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotResponse {
    snapshot: CloudSnapshot,
    manifest: CloudManifest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareResponse {
    #[serde(default)]
    missing: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitResponse {
    snapshot: CloudSnapshot,
    #[allow(dead_code)]
    #[serde(default)]
    head_revision: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LockResponse {
    #[serde(default)]
    #[allow(dead_code)]
    lock: Option<CloudLock>,
    #[serde(default)]
    head_revision: Option<i64>,
}

#[derive(Clone, Debug)]
struct CloudAccount {
    api_url: String,
    workspace_id: String,
    workspace_name: String,
    invite_code: String,
    device_id: String,
    device_name: String,
    device_token: String,
    created_at: i64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloudAccountView {
    pub api_url: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub invite_code: String,
    pub device_id: String,
    pub device_name: String,
    pub created_at: i64,
}

impl CloudAccount {
    fn view(&self) -> CloudAccountView {
        CloudAccountView {
            api_url: self.api_url.clone(),
            workspace_id: self.workspace_id.clone(),
            workspace_name: self.workspace_name.clone(),
            invite_code: self.invite_code.clone(),
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            created_at: self.created_at,
        }
    }
}

#[derive(Clone, Debug)]
struct CloudLink {
    server_id: String,
    cloud_server_id: String,
    cloud_name: String,
    base_revision: i64,
    state: String,
    last_sync_at: Option<String>,
    last_error: Option<String>,
    checkout_path: Option<String>,
    checkout_level_name: Option<String>,
    checkout_at: Option<i64>,
    created_at: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloudLinkView {
    pub server_id: String,
    pub cloud_server_id: String,
    pub cloud_name: String,
    pub base_revision: i64,
    pub state: String,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
    pub checkout_path: Option<String>,
    pub checkout_level_name: Option<String>,
    pub checkout_at: Option<i64>,
    pub created_at: String,
}

impl CloudLink {
    fn view(&self) -> CloudLinkView {
        CloudLinkView {
            server_id: self.server_id.clone(),
            cloud_server_id: self.cloud_server_id.clone(),
            cloud_name: self.cloud_name.clone(),
            base_revision: self.base_revision,
            state: self.state.clone(),
            last_sync_at: self.last_sync_at.clone(),
            last_error: self.last_error.clone(),
            checkout_path: self.checkout_path.clone(),
            checkout_level_name: self.checkout_level_name.clone(),
            checkout_at: self.checkout_at,
            created_at: self.created_at.clone(),
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloudOverview {
    pub account: Option<CloudAccountView>,
    pub links: Vec<CloudLinkView>,
    pub servers: Vec<CloudServer>,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloudProgress {
    pub server_id: Option<String>,
    pub cloud_server_id: Option<String>,
    pub operation: String,
    pub phase: String,
    pub message: String,
    pub done: u64,
    pub total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

fn emit_progress(app: &AppHandle, p: CloudProgress) {
    let _ = app.emit("cloud-progress", p);
}

fn notify(app: &AppHandle) {
    let _ = app.emit("cloud-changed", ());
}

// ---------------------------------------------------------------------------
// SQLite helpers
// ---------------------------------------------------------------------------

fn load_account(state: &AppState) -> Result<Option<CloudAccount>, String> {
    let conn = state.lock_db();
    conn.query_row(
        "SELECT api_url, workspace_id, workspace_name, invite_code, device_id, device_name, device_token, created_at
         FROM cloud_account WHERE id = 1",
        [],
        |row| {
            Ok(CloudAccount {
                api_url: row.get(0)?,
                workspace_id: row.get(1)?,
                workspace_name: row.get(2)?,
                invite_code: row.get(3)?,
                device_id: row.get(4)?,
                device_name: row.get(5)?,
                device_token: row.get(6)?,
                created_at: row.get(7)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Could not load cloud account: {e}"))
}

pub(crate) fn is_cloud_linked(state: &AppState, server_id: &str) -> bool {
    matches!(load_link(state, server_id), Ok(Some(_)))
}

fn require_account(state: &AppState) -> Result<CloudAccount, String> {
    load_account(state)?.ok_or_else(|| {
        "Fable Cloud isn't connected on this PC. Open Cloud sync in the sidebar and create or join a workspace first.".into()
    })
}

fn save_account(state: &AppState, acct: &CloudAccount) -> Result<(), String> {
    let conn = state.lock_db();
    conn.execute(
        "INSERT INTO cloud_account (id, api_url, workspace_id, workspace_name, invite_code, device_id, device_name, device_token, created_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
            api_url = excluded.api_url, workspace_id = excluded.workspace_id, workspace_name = excluded.workspace_name,
            invite_code = excluded.invite_code, device_id = excluded.device_id, device_name = excluded.device_name,
            device_token = excluded.device_token, created_at = excluded.created_at",
        rusqlite::params![
            &acct.api_url,
            &acct.workspace_id,
            &acct.workspace_name,
            &acct.invite_code,
            &acct.device_id,
            &acct.device_name,
            &acct.device_token,
            acct.created_at,
        ],
    )
    .map_err(|e| format!("Could not save cloud account: {e}"))?;
    Ok(())
}

fn link_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CloudLink> {
    Ok(CloudLink {
        server_id: row.get(0)?,
        cloud_server_id: row.get(1)?,
        cloud_name: row.get(2)?,
        base_revision: row.get(3)?,
        state: row.get(4)?,
        last_sync_at: row.get(5)?,
        last_error: row.get(6)?,
        checkout_path: row.get(7)?,
        checkout_level_name: row.get(8)?,
        checkout_at: row.get(9)?,
        created_at: row.get(10)?,
    })
}

const LINK_COLUMNS: &str = "server_id, cloud_server_id, cloud_name, base_revision, state, last_sync_at, last_error, checkout_path, checkout_level_name, checkout_at, created_at";

fn load_link(state: &AppState, server_id: &str) -> Result<Option<CloudLink>, String> {
    let conn = state.lock_db();
    let sql = format!("SELECT {LINK_COLUMNS} FROM cloud_links WHERE server_id = ?1");
    conn.query_row(&sql, rusqlite::params![server_id], link_from_row)
        .optional()
        .map_err(|e| format!("Could not load cloud link: {e}"))
}

fn load_link_by_cloud(state: &AppState, cloud_server_id: &str) -> Result<Option<CloudLink>, String> {
    let conn = state.lock_db();
    let sql = format!("SELECT {LINK_COLUMNS} FROM cloud_links WHERE cloud_server_id = ?1");
    conn.query_row(&sql, rusqlite::params![cloud_server_id], link_from_row)
        .optional()
        .map_err(|e| format!("Could not load cloud link: {e}"))
}

fn load_all_links(state: &AppState) -> Result<Vec<CloudLink>, String> {
    let conn = state.lock_db();
    let sql = format!("SELECT {LINK_COLUMNS} FROM cloud_links ORDER BY created_at ASC");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Could not load cloud links: {e}"))?;
    let rows = stmt
        .query_map([], link_from_row)
        .map_err(|e| format!("Could not load cloud links: {e}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Could not read cloud links: {e}"))
}

fn insert_link(state: &AppState, link: &CloudLink) -> Result<(), String> {
    let conn = state.lock_db();
    conn.execute(
        "INSERT INTO cloud_links (server_id, cloud_server_id, cloud_name, base_revision, state, last_sync_at, last_error, checkout_path, checkout_level_name, checkout_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(server_id) DO UPDATE SET
            cloud_server_id = excluded.cloud_server_id, cloud_name = excluded.cloud_name, base_revision = excluded.base_revision,
            state = excluded.state, last_sync_at = excluded.last_sync_at, last_error = excluded.last_error,
            checkout_path = excluded.checkout_path, checkout_level_name = excluded.checkout_level_name, checkout_at = excluded.checkout_at",
        rusqlite::params![
            &link.server_id,
            &link.cloud_server_id,
            &link.cloud_name,
            link.base_revision,
            &link.state,
            link.last_sync_at.as_deref(),
            link.last_error.as_deref(),
            link.checkout_path.as_deref(),
            link.checkout_level_name.as_deref(),
            link.checkout_at,
            &link.created_at,
        ],
    )
    .map_err(|e| format!("Could not save cloud link: {e}"))?;
    Ok(())
}

fn delete_link(state: &AppState, server_id: &str) -> Result<(), String> {
    let conn = state.lock_db();
    conn.execute(
        "DELETE FROM cloud_links WHERE server_id = ?1",
        rusqlite::params![server_id],
    )
    .map_err(|e| format!("Could not remove cloud link: {e}"))?;
    Ok(())
}

fn persist_link(app: &AppHandle, state: &AppState, link: &CloudLink) {
    if let Err(e) = insert_link(state, link) {
        eprintln!("[fable] {e}");
    }
    notify(app);
}

fn set_link_state(
    app: &AppHandle,
    state: &AppState,
    server_id: &str,
    new_state: &str,
    last_error: Option<String>,
) {
    if let Ok(Some(mut link)) = load_link(state, server_id) {
        link.state = new_state.to_string();
        link.last_error = last_error;
        if new_state == "synced" {
            link.last_sync_at = Some(now_iso());
        }
        persist_link(app, state, &link);
    }
}

struct OpGuard<'a> {
    state: &'a AppState,
    id: String,
}

impl Drop for OpGuard<'_> {
    fn drop(&mut self) {
        let mut set = self.state.cloud_ops.lock().unwrap_or_else(|e| e.into_inner());
        set.remove(&self.id);
    }
}

fn begin_op<'a>(state: &'a AppState, server_id: &str) -> Result<OpGuard<'a>, String> {
    let mut set = state.cloud_ops.lock().unwrap_or_else(|e| e.into_inner());
    if !set.insert(server_id.to_string()) {
        return Err("A cloud sync is already running for this server. Wait for it to finish and try again.".into());
    }
    Ok(OpGuard {
        state,
        id: server_id.to_string(),
    })
}

// ---------------------------------------------------------------------------
// HTTP helpers
// ---------------------------------------------------------------------------

async fn api_call(
    client: &reqwest::Client,
    api_url: &str,
    method: reqwest::Method,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Result<(u16, Value), String> {
    let url = format!("{}{}", api_url.trim_end_matches('/'), path);
    let mut req = client.request(method, &url).timeout(Duration::from_secs(120));
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    if let Some(b) = body {
        req = req.json(b);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Could not reach Fable Cloud at {api_url}: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Could not read the Fable Cloud response: {e}"))?;
    let value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).unwrap_or(Value::String(text))
    };
    Ok((status, value))
}

fn api_error(status: u16, value: &Value) -> String {
    if status == 401 {
        return "Cloud session expired or this device was removed from the workspace. Reconnect in Cloud sync.".into();
    }
    if status == 429 {
        return "Fable Cloud is temporarily rate limiting requests (HTTP 429). Wait a minute and try again.".into();
    }
    let code = value.get("error").and_then(|v| v.as_str()).unwrap_or("");
    let Some(msg) = value.get("message").and_then(|v| v.as_str()) else {
        // Edge/HTML responses (for example a Cloudflare error page) have no JSON body.
        return if code.is_empty() {
            format!("Fable Cloud request failed (HTTP {status})")
        } else {
            format!("Fable Cloud request failed ({code}, HTTP {status})")
        };
    };
    if code == "locked" {
        // The worker message already names the device and mode.
        return msg.to_string();
    }
    if code == "conflict" {
        if let Some(head) = value.get("headRevision").and_then(|v| v.as_i64()) {
            return format!("{msg} (cloud revision {head})");
        }
    }
    msg.to_string()
}

fn require_ok(status: u16, value: &Value) -> Result<Value, String> {
    if (200..300).contains(&status) {
        Ok(value.clone())
    } else {
        Err(api_error(status, value))
    }
}

fn normalize_api_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err("Enter the URL of your Fable Cloud Worker (for example https://fable-cloud.example.workers.dev).".into());
    }
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("The Cloud URL must start with https:// (or http:// for a local test server).".into());
    }
    Ok(trimmed)
}

async fn fetch_manifest(
    client: &reqwest::Client,
    acct: &CloudAccount,
    cloud_server_id: &str,
    rev: Option<i64>,
) -> Result<(CloudSnapshot, CloudManifest), String> {
    let path = match rev {
        Some(r) => format!("/servers/{cloud_server_id}/snapshots/{r}"),
        None => format!("/servers/{cloud_server_id}/snapshots/head"),
    };
    let (status, val) = api_call(
        client,
        &acct.api_url,
        reqwest::Method::GET,
        &path,
        Some(&acct.device_token),
        None,
    )
    .await?;
    let val = require_ok(status, &val)?;
    let resp: SnapshotResponse = serde_json::from_value(val)
        .map_err(|e| format!("Unexpected Fable Cloud snapshot response: {e}"))?;
    Ok((resp.snapshot, resp.manifest))
}

async fn acquire_lock(
    client: &reqwest::Client,
    acct: &CloudAccount,
    cloud_server_id: &str,
    mode: &str,
    ttl_secs: i64,
) -> Result<LockResponse, String> {
    let (status, val) = api_call(
        client,
        &acct.api_url,
        reqwest::Method::POST,
        &format!("/servers/{cloud_server_id}/lock"),
        Some(&acct.device_token),
        Some(&json!({ "mode": mode, "ttlSecs": ttl_secs })),
    )
    .await?;
    let val = require_ok(status, &val)?;
    serde_json::from_value(val).map_err(|e| format!("Unexpected Fable Cloud lock response: {e}"))
}

async fn release_lock(
    client: &reqwest::Client,
    acct: &CloudAccount,
    cloud_server_id: &str,
    mode: Option<&str>,
) -> Result<(), String> {
    let body = match mode {
        Some(m) => json!({ "mode": m }),
        None => json!({}),
    };
    let (status, val) = api_call(
        client,
        &acct.api_url,
        reqwest::Method::POST,
        &format!("/servers/{cloud_server_id}/lock/release"),
        Some(&acct.device_token),
        Some(&body),
    )
    .await?;
    require_ok(status, &val)?;
    Ok(())
}

enum RenewOutcome {
    Ok(LockResponse),
    LockLost(String),
    Network(String),
}

async fn renew_lock(
    client: &reqwest::Client,
    acct: &CloudAccount,
    cloud_server_id: &str,
    mode: &str,
    ttl_secs: i64,
) -> RenewOutcome {
    match api_call(
        client,
        &acct.api_url,
        reqwest::Method::POST,
        &format!("/servers/{cloud_server_id}/lock/renew"),
        Some(&acct.device_token),
        Some(&json!({ "mode": mode, "ttlSecs": ttl_secs })),
    )
    .await
    {
        Err(e) => RenewOutcome::Network(e),
        Ok((status, val)) => {
            if (200..300).contains(&status) {
                match serde_json::from_value::<LockResponse>(val) {
                    Ok(r) => RenewOutcome::Ok(r),
                    Err(e) => RenewOutcome::Network(format!("Unexpected Fable Cloud lock response: {e}")),
                }
            } else if status == 409 {
                RenewOutcome::LockLost(api_error(status, &val))
            } else {
                RenewOutcome::Network(api_error(status, &val))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Hashing + snapshot scanning
// ---------------------------------------------------------------------------

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn mtime_secs(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn hash_file_cached(state: &AppState, path: &Path, meta: &fs::Metadata) -> Result<String, String> {
    let key = path.to_string_lossy().to_string();
    let size = meta.len();
    let mtime = mtime_secs(meta);
    {
        let cache = state.cloud_hash_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((s, m, h)) = cache.get(&key) {
            if *s == size && *m == mtime {
                return Ok(h.clone());
            }
        }
    }
    let hash = sha256_file(path)?;
    let mut cache = state.cloud_hash_cache.lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(key, (size, mtime, hash.clone()));
    Ok(hash)
}

fn invalidate_hash(state: &AppState, path: &Path) {
    let key = path.to_string_lossy().to_string();
    let mut cache = state.cloud_hash_cache.lock().unwrap_or_else(|e| e.into_inner());
    cache.remove(&key);
}

fn invalidate_hash_prefix(state: &AppState, dir: &Path) {
    let prefix = dir.to_string_lossy().to_string();
    let mut cache = state.cloud_hash_cache.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|k, _| !k.starts_with(&prefix));
}

fn file_name_excluded(name: &str) -> bool {
    name == "session.lock"
        || name == ".DS_Store"
        || name == "Thumbs.db"
        || name.ends_with(".zip.part")
        || name.starts_with(".fable-dl-")
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}
#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    false
}

/// Scans a directory into a deterministic list of hashed files. Paths are
/// relative to `root` (POSIX separators) and optionally prefixed.
fn scan_dir_files(
    state: &AppState,
    root: &Path,
    exclude_top_level: bool,
    prefix: &str,
) -> Result<Vec<CloudFile>, String> {
    struct Pending {
        rel: String,
        path: PathBuf,
    }
    let mut pending: Vec<Pending> = Vec::new();
    for entry in WalkDir::new(root).follow_links(false).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path().to_path_buf();
        let rel = to_rel(root, &path);
        if rel.is_empty() {
            continue;
        }
        let first = rel.split('/').next().unwrap_or("");
        if exclude_top_level && EXCLUDED_TOP_LEVEL.contains(&first) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if file_name_excluded(&name) {
            continue;
        }
        pending.push(Pending { rel, path });
    }
    pending.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut out = Vec::with_capacity(pending.len());
    for item in pending {
        let meta = fs::metadata(&item.path)
            .map_err(|e| format!("Could not read {}: {e}", item.path.display()))?;
        let hash = hash_file_cached(state, &item.path, &meta)?;
        out.push(CloudFile {
            path: format!("{prefix}{}", item.rel),
            hash,
            size: meta.len(),
            executable: is_executable(&meta),
        });
    }
    Ok(out)
}

fn scan_server_files(state: &AppState, dir: &Path) -> Result<Vec<CloudFile>, String> {
    scan_dir_files(state, dir, true, "")
}

fn files_equal(a: &[CloudFile], b: &[CloudFile]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b.iter()).all(|(x, y)| {
        x.path == y.path && x.hash == y.hash && x.size == y.size && x.executable == y.executable
    })
}

// ---------------------------------------------------------------------------
// Manifest cache
// ---------------------------------------------------------------------------

fn cloud_cache_dir(state: &AppState, cloud_server_id: &str) -> PathBuf {
    state.data_dir.join("cloud").join(cloud_server_id)
}

fn cache_manifest(state: &AppState, manifest: &CloudManifest) -> Result<(), String> {
    let dir = cloud_cache_dir(state, &manifest.server_id);
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create cloud cache folder: {e}"))?;
    let path = dir.join(format!("manifest-{}.json", manifest.revision));
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string(manifest).map_err(|e| format!("Could not encode manifest: {e}"))?;
    fs::write(&tmp, text).map_err(|e| format!("Could not save cloud manifest cache: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| format!("Could not save cloud manifest cache: {e}"))?;
    Ok(())
}

fn load_cached_manifest(state: &AppState, cloud_server_id: &str, rev: i64) -> Option<CloudManifest> {
    if rev <= 0 {
        return None;
    }
    let path = cloud_cache_dir(state, cloud_server_id).join(format!("manifest-{rev}.json"));
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<CloudManifest>(&text).ok()
}

// ---------------------------------------------------------------------------
// Progress helpers
// ---------------------------------------------------------------------------

fn progress(
    app: &AppHandle,
    server_id: Option<&str>,
    cloud_id: Option<&str>,
    operation: &str,
    phase: &str,
    message: &str,
    done: u64,
    total: u64,
    bytes_done: u64,
    bytes_total: u64,
) {
    emit_progress(
        app,
        CloudProgress {
            server_id: server_id.map(String::from),
            cloud_server_id: cloud_id.map(String::from),
            operation: operation.into(),
            phase: phase.into(),
            message: message.into(),
            done,
            total,
            bytes_done,
            bytes_total,
        },
    );
}

// ---------------------------------------------------------------------------
// Blob transfer + pull / push primitives
// ---------------------------------------------------------------------------

async fn upload_missing_blobs(
    app: &AppHandle,
    state: &Arc<AppState>,
    acct: &CloudAccount,
    server_id: &str,
    cloud_id: &str,
    files: &[CloudFile],
    missing: &[String],
    operation: &str,
) -> Result<(), String> {
    if missing.is_empty() {
        return Ok(());
    }
    let dir = state.server_dir(server_id)?;
    let mut by_hash: HashMap<&str, &CloudFile> = HashMap::new();
    for f in files {
        by_hash.entry(f.hash.as_str()).or_insert(f);
    }
    let total = missing.len() as u64;
    let mut bytes_total = 0u64;
    for h in missing {
        if let Some(f) = by_hash.get(h.as_str()) {
            bytes_total += f.size;
        }
    }
    let mut bytes_done = 0u64;
    for (i, hash) in missing.iter().enumerate() {
        let f = by_hash
            .get(hash.as_str())
            .ok_or_else(|| "Cloud asked for a file that is not part of the local snapshot.".to_string())?;
        let path = safe_join(&dir, &f.path)?;
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|e| format!("Could not read {} for upload: {e}", f.path))?;
        if sha256_bytes(&bytes) != *hash {
            return Err(format!(
                "{} changed while syncing. Try again once the server is idle.",
                f.path
            ));
        }
        let url = format!("{}/blobs/{}", acct.api_url.trim_end_matches('/'), hash);
        let resp = state
            .client
            .put(&url)
            .bearer_auth(&acct.device_token)
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .body(bytes)
            .send()
            .await
            .map_err(|e| format!("Upload failed for {}: {e}", f.path))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        let value = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            return Err(format!("Upload failed for {}: {}", f.path, api_error(status, &value)));
        }
        bytes_done += f.size;
        progress(
            app,
            Some(server_id),
            Some(cloud_id),
            operation,
            "uploading",
            &format!("Uploading {} ({} of {})", f.path, i + 1, total),
            (i + 1) as u64,
            total,
            bytes_done,
            bytes_total,
        );
    }
    Ok(())
}

async fn download_blob_to(
    client: &reqwest::Client,
    acct: &CloudAccount,
    hash: &str,
    dest: &Path,
    executable: bool,
) -> Result<u64, String> {
    let url = format!("{}/blobs/{}", acct.api_url.trim_end_matches('/'), hash);
    let resp = client
        .get(&url)
        .bearer_auth(&acct.device_token)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    let status = resp.status().as_u16();
    if status != 200 {
        let text = resp.text().await.unwrap_or_default();
        let value = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
        return Err(format!("Download failed: {}", api_error(status, &value)));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if sha256_bytes(&bytes) != hash {
        return Err("A downloaded file failed its SHA-256 checksum. Try syncing again.".into());
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Could not create folder {}: {e}", parent.display()))?;
    }
    let tmp = dest.with_file_name(format!(".fable-dl-{}.tmp", &hash[..12.min(hash.len())]));
    tokio::fs::write(&tmp, &bytes)
        .await
        .map_err(|e| format!("Could not write {}: {e}", dest.display()))?;
    if dest.exists() {
        let _ = tokio::fs::remove_file(dest).await;
    }
    tokio::fs::rename(&tmp, dest)
        .await
        .map_err(|e| format!("Could not write {}: {e}", dest.display()))?;
    #[cfg(unix)]
    if executable {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(dest) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = fs::set_permissions(dest, perms);
        }
    }
    let _ = acct;
    Ok(bytes.len() as u64)
}

#[allow(clippy::too_many_arguments)]
async fn pull_manifest(
    app: &AppHandle,
    state: &Arc<AppState>,
    acct: &CloudAccount,
    server_id: &str,
    cfg: &ServerConfig,
    cloud_id: &str,
    manifest: &CloudManifest,
    baseline: Option<&CloudManifest>,
    purge_extra: bool,
    operation: &str,
) -> Result<(), String> {
    let dir = state.server_dir(server_id)?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create server folder: {e}"))?;

    // Figure out which files actually need downloading.
    let mut needed: Vec<CloudFile> = Vec::new();
    let mut bytes_total = 0u64;
    for f in &manifest.files {
        let target = safe_join(&dir, &f.path)?;
        let mut up_to_date = false;
        if let Ok(meta) = fs::metadata(&target) {
            if meta.is_file() && meta.len() == f.size {
                if let Ok(h) = hash_file_cached(state, &target, &meta) {
                    if h == f.hash {
                        up_to_date = true;
                    }
                }
            }
        }
        if !up_to_date {
            needed.push(f.clone());
            bytes_total += f.size;
        }
    }

    let total = manifest.files.len() as u64;
    let mut done = manifest.files.len().saturating_sub(needed.len()) as u64;
    let mut bytes_done = 0u64;
    let need_total = needed.len() as u64;
    progress(
        app,
        Some(server_id),
        Some(cloud_id),
        operation,
        "downloading",
        &format!("Downloading {need_total} changed file{}", if need_total == 1 { "" } else { "s" }),
        done,
        total,
        0,
        bytes_total,
    );
    for f in &needed {
        let target = safe_join(&dir, &f.path)?;
        let n = download_blob_to(&state.client, acct, &f.hash, &target, f.executable).await?;
        invalidate_hash(state, &target);
        bytes_done += n;
        done += 1;
        progress(
            app,
            Some(server_id),
            Some(cloud_id),
            operation,
            "downloading",
            &format!("Downloading {}", f.path),
            done,
            total,
            bytes_done,
            bytes_total,
        );
    }

    // Remove files that were tracked in the base revision but no longer exist.
    let target_paths: HashSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    if let Some(base) = baseline {
        for b in &base.files {
            if !target_paths.contains(b.path.as_str()) {
                if let Ok(p) = safe_join(&dir, &b.path) {
                    if p.is_file() {
                        let _ = fs::remove_file(&p);
                    }
                    invalidate_hash(state, &p);
                }
            }
        }
    }
    if purge_extra {
        // Explicit "use cloud copy": drop locally tracked files that are not in the cloud snapshot.
        let local_files = scan_server_files(state, &dir)?;
        for f in local_files {
            if !target_paths.contains(f.path.as_str()) {
                if let Ok(p) = safe_join(&dir, &f.path) {
                    if p.is_file() {
                        let _ = fs::remove_file(&p);
                    }
                    invalidate_hash(state, &p);
                }
            }
        }
    }

    // Portable metadata (installed content manifest + scheduled tasks).
    if !manifest.meta.loader.is_empty() {
        let _ = state.replace_content_entries(&cfg.id, &manifest.meta.content);
        let mut tasks = manifest.meta.tasks.clone();
        let now = now_ts();
        for t in tasks.iter_mut() {
            if t.enabled && (t.next_run <= 0 || t.next_run <= now) {
                t.next_run = crate::backups::compute_next_run(&t.schedule, t.interval_minutes, &t.time);
            }
        }
        let _ = state.replace_tasks(&cfg.id, &tasks);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn upload_snapshot(
    app: &AppHandle,
    state: &Arc<AppState>,
    acct: &CloudAccount,
    server_id: &str,
    cloud_id: &str,
    base_revision: i64,
    files: Vec<CloudFile>,
    meta: &CloudMeta,
    message: &str,
    operation: &str,
) -> Result<(CloudSnapshot, CloudManifest), String> {
    progress(
        app,
        Some(server_id),
        Some(cloud_id),
        operation,
        "preparing",
        "Comparing files with the cloud…",
        0,
        files.len() as u64,
        0,
        0,
    );
    let prepare_body = json!({ "baseRevision": base_revision, "files": files });
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::POST,
        &format!("/servers/{cloud_id}/sync/prepare"),
        Some(&acct.device_token),
        Some(&prepare_body),
    )
    .await?;
    let val = require_ok(status, &val)?;
    let prepared: PrepareResponse = serde_json::from_value(val)
        .map_err(|e| format!("Unexpected Fable Cloud prepare response: {e}"))?;
    upload_missing_blobs(app, state, acct, server_id, cloud_id, &files, &prepared.missing, operation).await?;

    let commit_body = json!({
        "baseRevision": base_revision,
        "message": message,
        "files": files,
        "meta": meta,
        "mode": "full",
    });
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::POST,
        &format!("/servers/{cloud_id}/snapshots/commit"),
        Some(&acct.device_token),
        Some(&commit_body),
    )
    .await?;
    let val = require_ok(status, &val)?;
    let committed: CommitResponse = serde_json::from_value(val)
        .map_err(|e| format!("Unexpected Fable Cloud commit response: {e}"))?;
    let manifest = CloudManifest {
        format: 1,
        server_id: cloud_id.to_string(),
        revision: committed.snapshot.revision,
        created_at: committed.snapshot.created_at,
        message: message.to_string(),
        mode: "full".into(),
        base_revision,
        meta: meta.clone(),
        files,
    };
    cache_manifest(state, &manifest)?;
    progress(
        app,
        Some(server_id),
        Some(cloud_id),
        operation,
        "done",
        &format!("Saved cloud revision {}", committed.snapshot.revision),
        manifest.files.len() as u64,
        manifest.files.len() as u64,
        0,
        0,
    );
    Ok((committed.snapshot, manifest))
}

// ---------------------------------------------------------------------------
// Core sync
// ---------------------------------------------------------------------------

fn meta_from_local(state: &AppState, cfg: &ServerConfig) -> CloudMeta {
    CloudMeta {
        name: cfg.name.clone(),
        loader: cfg.loader.clone(),
        mc_version: cfg.mc_version.clone(),
        loader_version: cfg.loader_version.clone(),
        java_major: cfg.java_major,
        memory_min_mb: cfg.memory_min_mb,
        memory_max_mb: cfg.memory_max_mb,
        jvm_args: cfg.jvm_args.clone(),
        jar_file: cfg.jar_file.clone(),
        launch_kind: cfg.launch_kind.clone(),
        modpack: cfg.modpack.clone(),
        notes: cfg.notes.clone(),
        eula_accepted: cfg.eula_accepted,
        content: state.load_content_entries(&cfg.id).unwrap_or_default(),
        tasks: state.load_tasks(&cfg.id).unwrap_or_default(),
    }
}

async fn ensure_baseline(
    state: &Arc<AppState>,
    acct: &CloudAccount,
    cloud_id: &str,
    rev: i64,
) -> Result<CloudManifest, String> {
    if let Some(m) = load_cached_manifest(state, cloud_id, rev) {
        if m.revision == rev {
            return Ok(m);
        }
    }
    let (_snap, manifest) = fetch_manifest(&state.client, acct, cloud_id, Some(rev)).await?;
    cache_manifest(state, &manifest)?;
    Ok(manifest)
}

/// Bidirectional sync. Assumes the caller holds the per-server op guard.
async fn sync_server_locked(
    app: &AppHandle,
    state: &Arc<AppState>,
    acct: &CloudAccount,
    server_id: &str,
    link: &CloudLink,
    operation: &str,
) -> Result<CloudLink, String> {
    let cfg = state.load_server(server_id)?;
    let dir = state.server_dir(server_id)?;
    let cloud_id = link.cloud_server_id.clone();
    let mut link = link.clone();

    progress(
        app,
        Some(server_id),
        Some(&cloud_id),
        operation,
        "checking",
        "Checking the cloud for changes…",
        0,
        0,
        0,
        0,
    );
    let (head_snap, head_manifest) = match fetch_manifest(&state.client, acct, &cloud_id, None).await {
        Ok(v) => v,
        Err(e) => {
            link.state = if link.state == "checked_out" { "checked_out".into() } else { "needs_sync".into() };
            link.last_error = Some(e.clone());
            persist_link(app, state, &link);
            return Err(e);
        }
    };
    if head_snap.revision < 1 {
        return Err("This cloud server has no snapshot yet. Publish it from the device that created it.".into());
    }
    let baseline = match ensure_baseline(state, acct, &cloud_id, link.base_revision).await {
        Ok(m) => m,
        Err(e) => {
            link.state = "needs_sync".into();
            link.last_error = Some(e.clone());
            persist_link(app, state, &link);
            return Err(e);
        }
    };

    progress(
        app,
        Some(server_id),
        Some(&cloud_id),
        operation,
        "scanning",
        "Hashing local server files…",
        0,
        0,
        0,
        0,
    );
    let state_scan = state.clone();
    let dir_scan = dir.clone();
    let local_files = tauri::async_runtime::spawn_blocking(move || scan_server_files(&state_scan, &dir_scan))
        .await
        .map_err(|e| format!("Could not scan server folder: {e}"))??;
    let local_dirty = !files_equal(&local_files, &baseline.files);

    if head_snap.revision < link.base_revision {
        let msg = "The cloud revision is older than this PC's last synced revision. Unlink and re-publish if this workspace was reset.".to_string();
        link.state = "conflict".into();
        link.last_error = Some(msg.clone());
        persist_link(app, state, &link);
        return Err(msg);
    }

    if head_snap.revision == link.base_revision {
        if !local_dirty {
            let settled_state = if link.checkout_path.is_some() { "checked_out" } else { "synced" };
            if link.state != settled_state || link.last_error.is_some() {
                link.state = settled_state.into();
                link.last_error = None;
                link.last_sync_at = Some(now_iso());
                persist_link(app, state, &link);
            }
            return Ok(link);
        }
        // Local changes -> upload as revision base+1.
        link.state = "uploading".into();
        link.last_error = None;
        persist_link(app, state, &link);
        let meta = meta_from_local(state, &cfg);
        let message = format!("Changes from {}", acct.device_name);
        match upload_snapshot(app, state, acct, server_id, &cloud_id, link.base_revision, local_files, &meta, &message, operation).await {
            Ok((snap, _manifest)) => {
                link.base_revision = snap.revision;
                link.state = if link.checkout_path.is_some() { "checked_out".into() } else { "synced".into() };
                link.last_error = None;
                link.last_sync_at = Some(now_iso());
                persist_link(app, state, &link);
                Ok(link)
            }
            Err(e) => {
                let is_conflict = e.contains("newer revision");
                link.state = if is_conflict { "conflict".into() } else { "needs_sync".into() };
                link.last_error = Some(e.clone());
                persist_link(app, state, &link);
                Err(e)
            }
        }
    } else {
        // Cloud has newer revisions.
        if local_dirty {
            let msg = "This server changed both on this PC and in the cloud. Open Cloud sync and choose whether to keep this PC's copy or use the cloud copy.".to_string();
            link.state = "conflict".into();
            link.last_error = Some(msg.clone());
            persist_link(app, state, &link);
            return Err(msg);
        }
        link.state = "downloading".into();
        link.last_error = None;
        persist_link(app, state, &link);
        if let Err(e) = pull_manifest(
            app,
            state,
            acct,
            server_id,
            &cfg,
            &cloud_id,
            &head_manifest,
            Some(&baseline),
            false,
            operation,
        )
        .await
        {
            link.state = "needs_sync".into();
            link.last_error = Some(e.clone());
            persist_link(app, state, &link);
            return Err(e);
        }
        let _ = cache_manifest(state, &head_manifest);
        link.base_revision = head_snap.revision;
        link.state = if link.checkout_path.is_some() { "checked_out".into() } else { "synced".into() };
        link.last_error = None;
        link.last_sync_at = Some(now_iso());
        persist_link(app, state, &link);
        progress(
            app,
            Some(server_id),
            Some(&cloud_id),
            operation,
            "done",
            &format!("Synced to cloud revision {}", head_snap.revision),
            head_manifest.files.len() as u64,
            head_manifest.files.len() as u64,
            0,
            0,
        );
        Ok(link)
    }
}

// ---------------------------------------------------------------------------
// Hosting lease: start / periodic / stop flows
// ---------------------------------------------------------------------------

/// Cloud-aware entry point used everywhere a server is started (buttons,
/// auto-start, restart, auto-restart, scheduler).
pub async fn start_server_checked(app: AppHandle, state: Arc<AppState>, id: String) -> Result<(), String> {
    let link = match load_link(&state, &id)? {
        Some(l) => l,
        None => return start_server_inner(app, state, id),
    };
    let _guard = begin_op(&state, &id)?;
    let acct = require_account(&state)?;
    if state.is_active(&id) {
        return Err("Server is already running".into());
    }
    if link.checkout_path.is_some() {
        return Err("You have an active singleplayer checkout on this server. Check it in or cancel it before hosting.".into());
    }
    let cloud_id = link.cloud_server_id.clone();
    progress(
        &app,
        Some(&id),
        Some(&cloud_id),
        "host",
        "checking",
        "Checking the hosting lease…",
        0,
        0,
        0,
        0,
    );
    match acquire_lock(&state.client, &acct, &cloud_id, "host", HOST_LEASE_TTL_SECS).await {
        Ok(resp) => {
            if let Some(head) = resp.head_revision {
                if head < link.base_revision {
                    let _ = release_lock(&state.client, &acct, &cloud_id, Some("host")).await;
                    return Err("The cloud server is older than this PC's copy. Open Cloud sync to resolve before hosting.".into());
                }
            }
        }
        Err(e) => return Err(e),
    }
    // While we own the host lease, pull latest or push local changes.
    let synced = match load_link(&state, &id)? {
        Some(l) => sync_server_locked(&app, &state, &acct, &id, &l, "host").await,
        None => {
            let _ = release_lock(&state.client, &acct, &cloud_id, Some("host")).await;
            return start_server_inner(app, state.clone(), id);
        }
    };
    if let Err(e) = synced {
        let _ = release_lock(&state.client, &acct, &cloud_id, Some("host")).await;
        return Err(e);
    }
    match start_server_inner(app.clone(), state.clone(), id.clone()) {
        Ok(()) => {
            drop(_guard);
            spawn_lease_task(app, state, id);
            Ok(())
        }
        Err(e) => {
            let _ = release_lock(&state.client, &acct, &cloud_id, Some("host")).await;
            Err(e)
        }
    }
}

fn spawn_lease_task(app: AppHandle, state: Arc<AppState>, server_id: String) {
    tauri::async_runtime::spawn(async move {
        let mut tick: u64 = 0;
        let mut failures: u32 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(HOST_LEASE_RENEW_SECS)).await;
            if !state.is_active(&server_id) {
                return;
            }
            let Ok(Some(link)) = load_link(&state, &server_id) else {
                return;
            };
            let Ok(acct) = require_account(&state) else {
                let _ = request_stop(&state, &server_id);
                set_link_state(
                    &app,
                    &state,
                    &server_id,
                    "conflict",
                    Some("Fable Cloud is no longer connected on this PC, so the server was stopped.".into()),
                );
                emit_error(&app, Some(&server_id), "Fable Cloud disconnected — stopping the hosted server to protect the world.");
                return;
            };
            match renew_lock(&state.client, &acct, &link.cloud_server_id, "host", HOST_LEASE_TTL_SECS).await {
                RenewOutcome::Ok(resp) => {
                    failures = 0;
                    tick += 1;
                    if let Some(head) = resp.head_revision {
                        if head > link.base_revision {
                            let _ = request_stop(&state, &server_id);
                            set_link_state(
                                &app,
                                &state,
                                &server_id,
                                "conflict",
                                Some("The cloud revision advanced while this PC was hosting. Server stopped to protect the world.".into()),
                            );
                            emit_error(&app, Some(&server_id), "Cloud changed while hosting — server stopped. Resolve the conflict in Cloud sync.");
                            return;
                        }
                    }
                    if tick % HOST_SYNC_EVERY_TICKS == 0 {
                        push_while_running(app.clone(), state.clone(), server_id.clone()).await;
                    }
                    if !state.is_active(&server_id) {
                        return;
                    }
                }
                RenewOutcome::LockLost(msg) => {
                    let _ = request_stop(&state, &server_id);
                    set_link_state(&app, &state, &server_id, "conflict", Some(msg.clone()));
                    emit_error(
                        &app,
                        Some(&server_id),
                        &format!("Hosting lease was lost — server stopped to prevent two copies running at once. {msg}"),
                    );
                    return;
                }
                RenewOutcome::Network(e) => {
                    failures += 1;
                    if failures >= 3 {
                        let _ = request_stop(&state, &server_id);
                        let msg = format!("Could not renew the hosting lease (no internet?). Server stopped to prevent split-brain: {e}");
                        set_link_state(&app, &state, &server_id, "needs_sync", Some(msg.clone()));
                        emit_error(&app, Some(&server_id), &msg);
                        return;
                    }
                    emit_error(
                        &app,
                        Some(&server_id),
                        &format!("Could not renew the cloud hosting lease (attempt {failures}/3): {e}"),
                    );
                }
            }
        }
    });
}

async fn push_while_running(app: AppHandle, state: Arc<AppState>, server_id: String) {
    let Ok(_guard) = begin_op(&state, &server_id) else {
        return;
    };
    if !state.is_active(&server_id) {
        return;
    }
    let Ok(acct) = require_account(&state) else {
        return;
    };
    let Ok(Some(link)) = load_link(&state, &server_id) else {
        return;
    };
    let _ = send_command_inner(&app, &state, &server_id, "save-off");
    let _ = send_command_inner(&app, &state, &server_id, "save-all flush");
    tokio::time::sleep(Duration::from_millis(800)).await;
    if let Err(e) = sync_server_locked(&app, &state, &acct, &server_id, &link, "sync").await {
        emit_error(&app, Some(&server_id), &format!("Cloud sync while hosting failed: {e}"));
    }
    if state.is_active(&server_id) {
        let _ = send_command_inner(&app, &state, &server_id, "save-on");
    }
}

/// Called by the process monitor whenever a server process exits.
pub fn on_server_stopped(app: AppHandle, state: Arc<AppState>, id: String) {
    if !matches!(load_link(&state, &id), Ok(Some(_))) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(700)).await;
            if !matches!(load_link(&state, &id), Ok(Some(_))) {
                return;
            }
            let Ok(_guard) = begin_op(&state, &id) else {
                continue;
            };
            if state.is_active(&id) {
                // Restarted already; the new start flow holds/acquires the lease.
                return;
            }
            let acct = match require_account(&state) {
                Ok(a) => a,
                Err(e) => {
                    set_link_state(&app, &state, &id, "needs_sync", Some(e));
                    return;
                }
            };
            let Ok(Some(link)) = load_link(&state, &id) else {
                return;
            };
            match sync_server_locked(&app, &state, &acct, &id, &link, "sync").await {
                Ok(updated) => {
                    if !state.is_active(&id) {
                        let _ = release_lock(&state.client, &acct, &updated.cloud_server_id, Some("host")).await;
                    }
                    notify(&app);
                    return;
                }
                Err(e) => {
                    // sync_server_locked already recorded conflict/needs_sync; keep the lease
                    // alive and retry uploads until they succeed.
                    if let Ok(Some(mut cur)) = load_link(&state, &id) {
                        if cur.state != "conflict" {
                            cur.state = "needs_sync".into();
                            cur.last_error = Some(e.clone());
                            persist_link(&app, &state, &cur);
                        }
                    }
                    drop(_guard);
                    retry_stop_sync(app.clone(), state.clone(), id.clone()).await;
                    return;
                }
            }
        }
    });
}

async fn retry_stop_sync(app: AppHandle, state: Arc<AppState>, id: String) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        if state.is_active(&id) {
            return;
        }
        let Ok(Some(link)) = load_link(&state, &id) else {
            return;
        };
        if link.state == "conflict" || link.state == "checked_out" {
            return;
        }
        let Ok(_guard) = begin_op(&state, &id) else {
            continue;
        };
        if state.is_active(&id) {
            return;
        }
        let Ok(acct) = require_account(&state) else {
            set_link_state(&app, &state, &id, "needs_sync", Some("Fable Cloud isn't connected on this PC.".into()));
            return;
        };
        // Keep the lease alive while retrying so the friend cannot pull a stale revision.
        match renew_lock(&state.client, &acct, &link.cloud_server_id, "host", HOST_LEASE_TTL_SECS).await {
            RenewOutcome::LockLost(msg) => {
                set_link_state(&app, &state, &id, "conflict", Some(msg.clone()));
                emit_error(&app, Some(&id), &format!("Cloud sync failed and the hosting lease was lost: {msg}"));
                return;
            }
            RenewOutcome::Network(_) => {
                // Try uploading anyway; the lease may still be valid.
            }
            RenewOutcome::Ok(_) => {}
        }
        match sync_server_locked(&app, &state, &acct, &id, &link, "sync").await {
            Ok(updated) => {
                if !state.is_active(&id) {
                    let _ = release_lock(&state.client, &acct, &updated.cloud_server_id, Some("host")).await;
                }
                notify(&app);
                return;
            }
            Err(_) => {
                if let Ok(Some(cur)) = load_link(&state, &id) {
                    if cur.state == "conflict" {
                        return;
                    }
                }
                // keep retrying every 30s
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Local helpers for download / checkout
// ---------------------------------------------------------------------------

fn slug_from_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "server".into()
    } else {
        out
    }
}

fn pick_local_id(state: &AppState, name: &str) -> String {
    let base = slug_from_name(name);
    let mut candidate = base.clone();
    let mut n = 2;
    while state.server_exists(&candidate) || state.servers_dir.join(&candidate).exists() {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

fn build_config_from_meta(state: &AppState, local_id: &str, meta: &CloudMeta, server: &CloudServer) -> ServerConfig {
    let mc_version = if meta.mc_version.is_empty() {
        server.mc_version.clone()
    } else {
        meta.mc_version.clone()
    };
    let loader = if meta.loader.is_empty() {
        server.loader.clone()
    } else {
        meta.loader.clone()
    };
    let loader_version = meta.loader_version.clone().or_else(|| server.loader_version.clone());
    let name = if meta.name.is_empty() {
        server.name.clone()
    } else {
        meta.name.clone()
    };
    let detected = crate::java::detect_java();
    let needed = recommended_java(&mc_version).unwrap_or(0);
    let java = detected.iter().find(|j| j.major >= needed).or_else(|| detected.first());
    let memory_max = if meta.memory_max_mb >= 256 { meta.memory_max_mb } else { 2048 };
    let memory_min = if meta.memory_min_mb >= 128 && meta.memory_min_mb <= memory_max {
        meta.memory_min_mb
    } else {
        memory_max.min(1024)
    };
    ServerConfig {
        id: local_id.to_string(),
        name,
        loader,
        loader_version,
        mc_version,
        java_path: java.map(|j| j.path.clone()).unwrap_or_else(|| "java".into()),
        java_major: java.map(|j| j.major).or(meta.java_major),
        memory_min_mb: memory_min,
        memory_max_mb: memory_max,
        port: suggest_port_inner(state),
        eula_accepted: true,
        jvm_args: meta.jvm_args.clone(),
        jar_file: if meta.jar_file.is_empty() { "server.jar".into() } else { meta.jar_file.clone() },
        launch_kind: if meta.launch_kind.is_empty() { "jar".into() } else { meta.launch_kind.clone() },
        modpack: meta.modpack.clone(),
        created_at: now_iso(),
        last_started_at: None,
        auto_start: false,
        auto_restart: false,
        auto_restart_delay_secs: 10,
        notes: meta.notes.clone(),
    }
}

fn choose_launch(dir: &Path, cfg: &mut ServerConfig) {
    let exists = |name: &str| !name.is_empty() && dir.join(name).is_file();
    let scripts: &[&str] = if cfg!(windows) {
        &["run.bat", "start.bat", "run.cmd", "start.cmd"]
    } else {
        &["run.sh", "start.sh", "run.command"]
    };
    let native_script = |name: &str| {
        if cfg!(windows) {
            name.ends_with(".bat") || name.ends_with(".cmd")
        } else {
            name.ends_with(".sh") || name.ends_with(".command")
        }
    };
    // A launch script written for another OS (e.g. run.sh from a Linux upload on
    // Windows) cannot be executed directly; prefer a native equivalent if present.
    if cfg.launch_kind == "run_script" && exists(&cfg.jar_file) && native_script(&cfg.jar_file) {
        return;
    }
    if let Some(s) = scripts.iter().find(|s| exists(s)) {
        cfg.launch_kind = "run_script".into();
        cfg.jar_file = (*s).to_string();
        return;
    }
    if cfg.launch_kind == "jar" && exists(&cfg.jar_file) {
        return;
    }
    if dir.join("server.jar").is_file() {
        cfg.launch_kind = "jar".into();
        cfg.jar_file = "server.jar".into();
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        let mut jars: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                if e.path().is_file() && n.ends_with(".jar") {
                    Some(n)
                } else {
                    None
                }
            })
            .collect();
        jars.sort();
        if let Some(jar) = jars.into_iter().next() {
            cfg.launch_kind = "jar".into();
            cfg.jar_file = jar;
        }
    }
}

fn read_level_name(server_dir: &Path) -> String {
    let prop = server_dir.join("server.properties");
    if let Ok(text) = fs::read_to_string(prop) {
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "level-name" {
                    let v = v.trim();
                    if !v.is_empty() && !v.contains('/') && !v.contains('\\') && v != ".." && v != "." {
                        return v.to_string();
                    }
                }
            }
        }
    }
    "world".into()
}

fn copy_dir_skip(src: &Path, dest: &Path, skip_names: &[&str]) -> Result<u32, String> {
    fs::create_dir_all(dest).map_err(|e| format!("Could not create folder {}: {e}", dest.display()))?;
    let mut count = 0u32;
    for entry in WalkDir::new(src).follow_links(false).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if skip_names.contains(&name.as_str()) || file_name_excluded(&name) {
            continue;
        }
        let rel = to_rel(src, entry.path());
        let target = safe_join(dest, &rel)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create folder {}: {e}", parent.display()))?;
        }
        fs::copy(entry.path(), &target).map_err(|e| format!("Could not copy {}: {e}", entry.path().display()))?;
        count += 1;
    }
    Ok(count)
}

#[cfg(unix)]
fn detect_saves_dirs() -> Vec<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut out: Vec<String> = Vec::new();
    let mut push = |p: PathBuf| {
        if p.is_dir() {
            let s = p.to_string_lossy().to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    };
    let Some(home) = home else {
        return out;
    };
    push(home.join(".minecraft/saves"));
    push(home.join(".var/app/com.mojang.Minecraft/.minecraft/saves"));
    let launchers = [
        (home.join(".local/share/PrismLauncher/instances"), "minecraft/saves"),
        (home.join(".local/share/PrismLauncher/instances"), ".minecraft/saves"),
        (home.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances"), "minecraft/saves"),
        (home.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances"), ".minecraft/saves"),
        (home.join(".local/share/ATLauncher/instances"), "minecraft/saves"),
        (home.join(".local/share/multimc/instances"), ".minecraft/saves"),
        (home.join(".local/share/ModrinthApp/profiles"), "saves"),
    ];
    for (root, sub) in launchers {
        if let Ok(rd) = fs::read_dir(&root) {
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path().join(sub))
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for d in dirs {
                push(d);
            }
        }
    }
    out
}

#[cfg(windows)]
fn detect_saves_dirs() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |p: PathBuf| {
        if p.is_dir() {
            let s = p.to_string_lossy().to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    };
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        push(appdata.join(".minecraft").join("saves"));
        let roots = [
            appdata.join("PrismLauncher").join("instances"),
            appdata.join("ATLauncher").join("instances"),
            appdata.join("ModrinthApp").join("profiles"),
            appdata.join("MultiMC").join("instances"),
        ];
        for root in roots {
            if let Ok(rd) = fs::read_dir(&root) {
                let mut dirs: Vec<PathBuf> = rd
                    .flatten()
                    .flat_map(|e| {
                        let base = e.path();
                        vec![base.join(".minecraft").join("saves"), base.join("minecraft").join("saves"), base.join("saves")]
                    })
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort();
                for d in dirs {
                    push(d);
                }
            }
        }
    }
    out
}

#[cfg(not(any(unix, windows)))]
fn detect_saves_dirs() -> Vec<String> {
    let mut out = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let p = home.join("Library/Application Support/minecraft/saves");
        if p.is_dir() {
            out.push(p.to_string_lossy().to_string());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tauri commands: workspace/account
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn cloud_get_account(state: State<'_, Arc<AppState>>) -> Result<Option<CloudAccountView>, String> {
    Ok(load_account(&state)?.map(|a| a.view()))
}

async fn create_or_join(
    state: &Arc<AppState>,
    api_url: String,
    body: Value,
    path: &str,
) -> Result<CloudAccountView, String> {
    if load_account(state)?.is_some() {
        return Err("This PC is already connected to a workspace. Disconnect first in Cloud sync.".into());
    }
    let api_url = normalize_api_url(&api_url)?;
    let (status, val) = api_call(&state.client, &api_url, reqwest::Method::POST, path, None, Some(&body)).await?;
    let val = require_ok(status, &val)?;
    let resp: CreateJoinResponse =
        serde_json::from_value(val).map_err(|e| format!("Unexpected Fable Cloud response: {e}"))?;
    let acct = CloudAccount {
        api_url,
        workspace_id: resp.workspace.id,
        workspace_name: resp.workspace.name,
        invite_code: resp.workspace.invite_code,
        device_id: resp.device.id,
        device_name: resp.device.name,
        device_token: resp.device_token,
        created_at: resp.workspace.created_at,
    };
    save_account(state, &acct)?;
    Ok(acct.view())
}

#[tauri::command]
pub async fn cloud_create_workspace(
    state: State<'_, Arc<AppState>>,
    api_url: String,
    workspace_name: String,
    device_name: String,
) -> Result<CloudAccountView, String> {
    let state = state.inner().clone();
    create_or_join(
        &state,
        api_url,
        json!({ "name": workspace_name, "deviceName": device_name }),
        "/workspaces",
    )
    .await
}

#[tauri::command]
pub async fn cloud_join_workspace(
    state: State<'_, Arc<AppState>>,
    api_url: String,
    invite_code: String,
    device_name: String,
) -> Result<CloudAccountView, String> {
    let state = state.inner().clone();
    create_or_join(
        &state,
        api_url,
        json!({ "inviteCode": invite_code, "deviceName": device_name }),
        "/workspaces/join",
    )
    .await
}

#[tauri::command]
pub async fn cloud_get_workspace(_app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<WorkspaceResponse, String> {
    let state = state.inner().clone();
    let acct = require_account(&state)?;
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::GET,
        "/me",
        Some(&acct.device_token),
        None,
    )
    .await?;
    let val = require_ok(status, &val)?;
    let resp: WorkspaceResponse =
        serde_json::from_value(val).map_err(|e| format!("Unexpected Fable Cloud response: {e}"))?;
    // Keep local workspace name / invite code fresh.
    let mut updated = acct.clone();
    updated.workspace_name = resp.workspace.name.clone();
    updated.invite_code = resp.workspace.invite_code.clone();
    updated.device_name = resp.device.name.clone();
    let _ = save_account(&state, &updated);
    // Read-only refresh: do NOT emit "cloud-changed" here. The frontend refreshes
    // this endpoint in response to cloud-changed, so emitting it would create an
    // endless request loop (and get the Worker rate limited).
    Ok(resp)
}

#[tauri::command]
pub async fn cloud_rotate_invite(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<CloudWorkspace, String> {
    let state = state.inner().clone();
    let acct = require_account(&state)?;
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::POST,
        "/workspace/invite/rotate",
        Some(&acct.device_token),
        None,
    )
    .await?;
    let val = require_ok(status, &val)?;
    let workspace: CloudWorkspace = serde_json::from_value(
        val.get("workspace").cloned().unwrap_or(Value::Null),
    )
    .map_err(|e| format!("Unexpected Fable Cloud response: {e}"))?;
    let mut updated = acct;
    updated.invite_code = workspace.invite_code.clone();
    saved_invite(&state, &updated)?;
    notify(&app);
    Ok(workspace)
}

fn saved_invite(state: &AppState, acct: &CloudAccount) -> Result<(), String> {
    let conn = state.lock_db();
    conn.execute(
        "UPDATE cloud_account SET invite_code = ?1, workspace_name = ?2 WHERE id = 1",
        rusqlite::params![&acct.invite_code, &acct.workspace_name],
    )
    .map_err(|e| format!("Could not update cloud account: {e}"))?;
    Ok(())
}

#[tauri::command]
pub async fn cloud_revoke_device(app: AppHandle, state: State<'_, Arc<AppState>>, device_id: String) -> Result<(), String> {
    let state = state.inner().clone();
    let acct = require_account(&state)?;
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::DELETE,
        &format!("/workspace/devices/{device_id}"),
        Some(&acct.device_token),
        None,
    )
    .await?;
    require_ok(status, &val)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
pub async fn cloud_sign_out(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let state = state.inner().clone();
    let links = load_all_links(&state)?;
    if links.iter().any(|l| state.is_active(&l.server_id)) {
        return Err("Stop your cloud-hosted servers before disconnecting from the workspace.".into());
    }
    if let Ok(Some(acct)) = load_account(&state) {
        for l in &links {
            let mode = if l.checkout_path.is_some() { Some("edit") } else { Some("host") };
            let _ = release_lock(&state.client, &acct, &l.cloud_server_id, mode).await;
        }
    }
    {
        let conn = state.lock_db();
        conn.execute("DELETE FROM cloud_account WHERE id = 1", [])
            .map_err(|e| format!("Could not disconnect cloud account: {e}"))?;
    }
    notify(&app);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri commands: overview, publish, download
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn cloud_overview(state: State<'_, Arc<AppState>>) -> Result<CloudOverview, String> {
    let state = state.inner().clone();
    let account = load_account(&state)?;
    let links = load_all_links(&state)?;
    let mut servers: Vec<CloudServer> = Vec::new();
    let mut error: Option<String> = None;
    if let Some(acct) = &account {
        match api_call(
            &state.client,
            &acct.api_url,
            reqwest::Method::GET,
            "/servers",
            Some(&acct.device_token),
            None,
        )
        .await
        {
            Ok((status, val)) if (200..300).contains(&status) => {
                match serde_json::from_value::<ServersResponse>(val) {
                    Ok(resp) => servers = resp.servers,
                    Err(e) => error = Some(format!("Unexpected Fable Cloud response: {e}")),
                }
            }
            Ok((status, val)) => error = Some(api_error(status, &val)),
            Err(e) => error = Some(e),
        }
    }
    Ok(CloudOverview {
        account: account.map(|a| a.view()),
        links: links.iter().map(|l| l.view()).collect(),
        servers,
        error,
    })
}

#[tauri::command]
pub async fn cloud_publish_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
) -> Result<CloudLinkView, String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let acct = require_account(&state)?;
    if load_link(&state, &server_id)?.is_some() {
        return Err("This server is already linked to the cloud.".into());
    }
    let cfg = state.load_server(&server_id)?;
    let dir = state.server_dir(&server_id)?;
    progress(
        &app,
        Some(&server_id),
        None,
        "publish",
        "scanning",
        "Hashing server files…",
        0,
        0,
        0,
        0,
    );
    let state_scan = state.clone();
    let dir_scan = dir.clone();
    let files = tauri::async_runtime::spawn_blocking(move || scan_server_files(&state_scan, &dir_scan))
        .await
        .map_err(|e| format!("Could not scan server folder: {e}"))??;
    if files.is_empty() {
        return Err("The server folder is empty, so there is nothing to publish.".into());
    }
    let meta = meta_from_local(&state, &cfg);

    // Create the cloud server first (head revision 0), then upload revision 1.
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::POST,
        "/servers",
        Some(&acct.device_token),
        Some(&json!({
            "name": cfg.name,
            "loader": cfg.loader,
            "mcVersion": cfg.mc_version,
            "loaderVersion": cfg.loader_version,
        })),
    )
    .await?;
    let val = require_ok(status, &val)?;
    let cloud_server: CloudServer = serde_json::from_value(
        val.get("server").cloned().unwrap_or(Value::Null),
    )
    .map_err(|e| format!("Unexpected Fable Cloud response: {e}"))?;
    let cloud_id = cloud_server.id.clone();
    let message = format!("Initial upload from {}", acct.device_name);
    let uploaded = upload_snapshot(
        &app,
        &state,
        &acct,
        &server_id,
        &cloud_id,
        0,
        files,
        &meta,
        &message,
        "publish",
    )
    .await;
    match uploaded {
        Ok((snap, _manifest)) => {
            let link = CloudLink {
                server_id: server_id.clone(),
                cloud_server_id: cloud_id,
                cloud_name: cfg.name.clone(),
                base_revision: snap.revision,
                state: "synced".into(),
                last_sync_at: Some(now_iso()),
                last_error: None,
                checkout_path: None,
                checkout_level_name: None,
                checkout_at: None,
                created_at: now_iso(),
            };
            insert_link(&state, &link)?;
            notify(&app);
            Ok(link.view())
        }
        Err(e) => {
            // Best-effort cleanup of the empty cloud server record.
            let _ = api_call(
                &state.client,
                &acct.api_url,
                reqwest::Method::DELETE,
                &format!("/servers/{cloud_id}"),
                Some(&acct.device_token),
                None,
            )
            .await;
            notify(&app);
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn cloud_delete_remote_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    cloud_server_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    let acct = require_account(&state)?;
    if let Some(link) = load_link_by_cloud(&state, &cloud_server_id)? {
        return Err(format!(
            "This cloud server is linked to the local server \"{}\". Unlink it first.",
            state.load_server(&link.server_id).map(|c| c.name).unwrap_or_else(|_| link.server_id.clone())
        ));
    }
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::DELETE,
        &format!("/servers/{cloud_server_id}"),
        Some(&acct.device_token),
        None,
    )
    .await?;
    require_ok(status, &val)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
pub async fn cloud_server_detail(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    cloud_server_id: String,
) -> Result<ServerDetailResponse, String> {
    let state = state.inner().clone();
    let acct = require_account(&state)?;
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::GET,
        &format!("/servers/{cloud_server_id}"),
        Some(&acct.device_token),
        None,
    )
    .await?;
    let val = require_ok(status, &val)?;
    let detail: ServerDetailResponse =
        serde_json::from_value(val).map_err(|e| format!("Unexpected Fable Cloud response: {e}"))?;
    let _ = app;
    Ok(detail)
}

#[tauri::command]
pub async fn cloud_download_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    cloud_server_id: String,
) -> Result<ServerConfig, String> {
    let state = state.inner().clone();
    let acct = require_account(&state)?;
    if load_link_by_cloud(&state, &cloud_server_id)?.is_some() {
        return Err("This cloud server is already linked on this PC. Open it and press Sync now to get the latest revision.".into());
    }
    progress(
        &app,
        None,
        Some(&cloud_server_id),
        "download",
        "checking",
        "Fetching the latest cloud snapshot…",
        0,
        0,
        0,
        0,
    );
    let (status, val) = api_call(
        &state.client,
        &acct.api_url,
        reqwest::Method::GET,
        &format!("/servers/{cloud_server_id}"),
        Some(&acct.device_token),
        None,
    )
    .await?;
    let val = require_ok(status, &val)?;
    let detail: ServerDetailResponse =
        serde_json::from_value(val).map_err(|e| format!("Unexpected Fable Cloud response: {e}"))?;
    let (snap, manifest) = fetch_manifest(&state.client, &acct, &cloud_server_id, None).await?;
    if snap.revision < 1 || manifest.files.is_empty() {
        return Err("This cloud server has no snapshot yet. Publish it from the device that created it.".into());
    }

    let local_id = pick_local_id(&state, &detail.server.name);
    let dir = state.server_dir(&local_id)?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create server folder: {e}"))?;
    let mut cfg = build_config_from_meta(&state, &local_id, &manifest.meta, &detail.server);
    // Server row must exist before pull_manifest writes content_entries/tasks.
    state.save_server(&cfg)?;
    let pull = pull_manifest(
        &app,
        &state,
        &acct,
        &local_id,
        &cfg,
        &cloud_server_id,
        &manifest,
        None,
        false,
        "download",
    )
    .await;
    if let Err(e) = pull {
        let _ = state.delete_server_files(&local_id);
        return Err(e);
    }
    choose_launch(&dir, &mut cfg);
    cfg.eula_accepted = true;
    let _ = fs::write(
        dir.join("eula.txt"),
        "eula=true\n",
    );
    state.save_server(&cfg)?;
    let link = CloudLink {
        server_id: local_id.clone(),
        cloud_server_id: cloud_server_id.clone(),
        cloud_name: detail.server.name.clone(),
        base_revision: snap.revision,
        state: "synced".into(),
        last_sync_at: Some(now_iso()),
        last_error: None,
        checkout_path: None,
        checkout_level_name: None,
        checkout_at: None,
        created_at: now_iso(),
    };
    insert_link(&state, &link)?;
    progress(
        &app,
        Some(&local_id),
        Some(&cloud_server_id),
        "download",
        "done",
        "Server downloaded — it will stay synced with the cloud.",
        manifest.files.len() as u64,
        manifest.files.len() as u64,
        0,
        0,
    );
    notify(&app);
    Ok(cfg)
}

// ---------------------------------------------------------------------------
// Tauri commands: sync / conflict / unlink
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn cloud_sync_now(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
) -> Result<CloudLinkView, String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let acct = require_account(&state)?;
    let link = load_link(&state, &server_id)?
        .ok_or_else(|| "This server is not linked to the cloud. Publish it from Cloud sync first.".to_string())?;
    let updated = sync_server_locked(&app, &state, &acct, &server_id, &link, "sync").await?;
    if !state.is_active(&server_id) {
        let _ = release_lock(&state.client, &acct, &updated.cloud_server_id, Some("host")).await;
    }
    notify(&app);
    Ok(updated.view())
}

#[tauri::command]
pub async fn cloud_resolve_conflict(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
    keep_mine: bool,
) -> Result<CloudLinkView, String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let acct = require_account(&state)?;
    let mut link = load_link(&state, &server_id)?
        .ok_or_else(|| "This server is not linked to the cloud.".to_string())?;
    if state.is_active(&server_id) {
        return Err("Stop the server before resolving a cloud conflict.".into());
    }
    let cfg = state.load_server(&server_id)?;
    let cloud_id = link.cloud_server_id.clone();
    let (head_snap, head_manifest) = fetch_manifest(&state.client, &acct, &cloud_id, None).await?;
    if keep_mine {
        let state_scan = state.clone();
        let dir_scan = state.server_dir(&server_id)?;
        let local_files = tauri::async_runtime::spawn_blocking(move || scan_server_files(&state_scan, &dir_scan))
            .await
            .map_err(|e| format!("Could not scan server folder: {e}"))??;
        link.state = "uploading".into();
        link.last_error = None;
        persist_link(&app, &state, &link);
        let meta = meta_from_local(&state, &cfg);
        let message = format!("Kept local copy from {}", acct.device_name);
        match upload_snapshot(&app, &state, &acct, &server_id, &cloud_id, head_snap.revision, local_files, &meta, &message, "sync").await {
            Ok((snap, _)) => {
                link.base_revision = snap.revision;
                link.state = "synced".into();
                link.last_error = None;
                link.last_sync_at = Some(now_iso());
            }
            Err(e) => {
                link.state = if e.contains("newer revision") { "conflict".into() } else { "needs_sync".into() };
                link.last_error = Some(e.clone());
                persist_link(&app, &state, &link);
                return Err(e);
            }
        }
    } else {
        // Keep a safety backup of this PC's copy before discarding local changes.
        crate::backups::create_backup_inner(&app, &state, &server_id, Some("Before using cloud copy".into()))
            .await
            .map_err(|e| format!("Could not create a safety backup before replacing local files: {e}"))?;
        let baseline = ensure_baseline(&state, &acct, &cloud_id, link.base_revision).await.ok();
        link.state = "downloading".into();
        link.last_error = None;
        persist_link(&app, &state, &link);
        if let Err(e) = pull_manifest(
            &app,
            &state,
            &acct,
            &server_id,
            &cfg,
            &cloud_id,
            &head_manifest,
            baseline.as_ref(),
            true,
            "sync",
        )
        .await
        {
            link.state = "needs_sync".into();
            link.last_error = Some(e.clone());
            persist_link(&app, &state, &link);
            return Err(e);
        }
        let _ = cache_manifest(&state, &head_manifest);
        link.base_revision = head_snap.revision;
        link.state = "synced".into();
        link.last_error = None;
        link.last_sync_at = Some(now_iso());
    }
    persist_link(&app, &state, &link);
    progress(
        &app,
        Some(&server_id),
        Some(&cloud_id),
        "sync",
        "done",
        &format!("Resolved conflict — now at cloud revision {}", link.base_revision),
        0,
        0,
        0,
        0,
    );
    Ok(link.view())
}

#[tauri::command]
pub async fn cloud_unlink_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let link = load_link(&state, &server_id)?
        .ok_or_else(|| "This server is not linked to the cloud.".to_string())?;
    if state.is_active(&server_id) {
        return Err("Stop the server before unlinking it from the cloud.".into());
    }
    if let Ok(acct) = require_account(&state) {
        let mode = if link.checkout_path.is_some() { "edit" } else { "host" };
        let _ = release_lock(&state.client, &acct, &link.cloud_server_id, Some(mode)).await;
    }
    delete_link(&state, &server_id)?;
    notify(&app);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri commands: singleplayer checkout / check-in
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn cloud_detect_saves_dirs() -> Vec<String> {
    detect_saves_dirs()
}

#[tauri::command]
pub async fn cloud_checkout_world(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
    saves_dir: String,
) -> Result<CloudLinkView, String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let acct = require_account(&state)?;
    let link = load_link(&state, &server_id)?
        .ok_or_else(|| "This server is not linked to the cloud.".to_string())?;
    if link.checkout_path.is_some() {
        return Err("A singleplayer checkout is already active for this server. Check it in or cancel it first.".into());
    }
    if state.is_active(&server_id) {
        return Err("Stop the server before checking out the world for singleplayer.".into());
    }
    let cfg = state.load_server(&server_id)?;
    let cloud_id = link.cloud_server_id.clone();
    let saves = PathBuf::from(saves_dir.trim());
    if saves_dir.trim().is_empty() {
        return Err("Choose a Minecraft saves folder first.".into());
    }
    let server_dir = state.server_dir(&server_id)?;
    let level = read_level_name(&server_dir);
    let src_world = safe_join(&server_dir, &level)?;
    if !src_world.is_dir() {
        return Err(format!("The world folder \"{level}\" was not found in the server folder."));
    }
    let save_name = crate::util::sanitize_filename(&cfg.name);
    let dest = saves.join(&save_name);
    if dest.exists() {
        return Err(format!(
            "A singleplayer save named \"{save_name}\" already exists in {}. Rename or remove it first.",
            saves.display()
        ));
    }

    // 1) Take the editing lease (blocks hosting/publishing from other devices).
    match acquire_lock(&state.client, &acct, &cloud_id, "edit", EDIT_LEASE_TTL_SECS).await {
        Ok(_) => {}
        Err(e) => return Err(e),
    }
    // 2) Make sure the local copy is at cloud head (while we own the edit lock).
    let synced = match load_link(&state, &server_id)? {
        Some(l) => sync_server_locked(&app, &state, &acct, &server_id, &l, "checkout").await,
        None => Err("This server is not linked to the cloud.".into()),
    };
    let mut link2 = match synced {
        Ok(l) => l,
        Err(e) => {
            let _ = release_lock(&state.client, &acct, &cloud_id, Some("edit")).await;
            return Err(e);
        }
    };
    // 3) Copy the world folder into the selected saves folder.
    if let Err(e) = fs::create_dir_all(&saves) {
        let _ = release_lock(&state.client, &acct, &cloud_id, Some("edit")).await;
        return Err(format!("Could not open saves folder {}: {e}", saves.display()));
    }
    let copy = copy_dir_skip(&src_world, &dest, &["session.lock"]);
    if let Err(e) = copy {
        let _ = fs::remove_dir_all(&dest);
        let _ = release_lock(&state.client, &acct, &cloud_id, Some("edit")).await;
        return Err(e);
    }
    link2.checkout_path = Some(dest.to_string_lossy().to_string());
    link2.checkout_level_name = Some(level.clone());
    link2.checkout_at = Some(now_ts());
    link2.state = "checked_out".into();
    link2.last_error = None;
    persist_link(&app, &state, &link2);
    progress(
        &app,
        Some(&server_id),
        Some(&cloud_id),
        "checkout",
        "done",
        &format!("World \"{level}\" copied to {} for singleplayer. The cloud is locked until you check it back in.", dest.display()),
        0,
        0,
        0,
        0,
    );
    Ok(link2.view())
}

#[tauri::command]
pub async fn cloud_checkin_world(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
) -> Result<CloudLinkView, String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let acct = require_account(&state)?;
    let mut link = load_link(&state, &server_id)?
        .ok_or_else(|| "This server is not linked to the cloud.".to_string())?;
    if link.checkout_path.is_none() {
        return Err("There is no active singleplayer checkout for this server.".into());
    }
    let saves_world = PathBuf::from(link.checkout_path.clone().unwrap_or_default());
    let level = link.checkout_level_name.clone().unwrap_or_else(|| "world".into());
    if !saves_world.is_dir() {
        return Err(format!(
            "The checked-out singleplayer save was not found at {}. If you deleted it, use Cancel checkout to release the lock.",
            saves_world.display()
        ));
    }
    let cfg = state.load_server(&server_id)?;
    let cloud_id = link.cloud_server_id.clone();

    // 1) Make sure we still own the editing lease.
    match renew_lock(&state.client, &acct, &cloud_id, "edit", EDIT_LEASE_TTL_SECS).await {
        RenewOutcome::Ok(_) => {}
        RenewOutcome::LockLost(_) | RenewOutcome::Network(_) => {
            match acquire_lock(&state.client, &acct, &cloud_id, "edit", EDIT_LEASE_TTL_SECS).await {
                Ok(_) => {}
                Err(e) => return Err(format!("Could not re-acquire the checkout lock: {e}")),
            }
        }
    }

    // 2) Head must still be our base revision.
    let (head_snap, _head_manifest) = fetch_manifest(&state.client, &acct, &cloud_id, None).await?;
    if head_snap.revision != link.base_revision {
        return Err("The cloud copy changed since you checked out the world. Cancel the checkout to get the latest version, or use Keep local copy on the Cloud page.".into());
    }
    let base = ensure_baseline(&state, &acct, &cloud_id, link.base_revision).await?;

    // 3) Build a merged manifest: base files minus the checked-out world folder,
    //    plus the singleplayer world files mapped into that folder.
    let state_scan = state.clone();
    let world_scan = saves_world.clone();
    let world_files = tauri::async_runtime::spawn_blocking(move || scan_dir_files(&state_scan, &world_scan, false, ""))
        .await
        .map_err(|e| format!("Could not scan singleplayer save: {e}"))??;
    let world_prefix = format!("{level}/");
    let mut new_files: Vec<CloudFile> = base
        .files
        .iter()
        .filter(|f| !f.path.starts_with(&world_prefix))
        .cloned()
        .collect();
    for mut wf in world_files {
        wf.path = format!("{world_prefix}{}", wf.path);
        new_files.push(wf);
    }
    new_files.sort_by(|a, b| a.path.cmp(&b.path));

    // 4) Upload + commit as a new revision on top of head.
    link.state = "uploading".into();
    link.last_error = None;
    persist_link(&app, &state, &link);
    let meta = meta_from_local(&state, &cfg);
    let message = format!("World check-in from {}", acct.device_name);
    let uploaded = upload_snapshot(
        &app,
        &state,
        &acct,
        &server_id,
        &cloud_id,
        head_snap.revision,
        new_files.clone(),
        &meta,
        &message,
        "checkin",
    )
    .await;
    let (snap, manifest) = match uploaded {
        Ok(v) => v,
        Err(e) => {
            if let Ok(Some(mut cur)) = load_link(&state, &server_id) {
                cur.last_error = Some(e.clone());
                if cur.state != "checked_out" {
                    cur.state = "checked_out".into();
                }
                persist_link(&app, &state, &cur);
            }
            return Err(e);
        }
    };

    // 5) Apply the checked-in world to the local server folder.
    let server_dir = state.server_dir(&server_id)?;
    let new_paths: HashSet<&str> = new_files.iter().map(|f| f.path.as_str()).collect();
    for f in base.files.iter().filter(|f| f.path.starts_with(&world_prefix)) {
        if !new_paths.contains(f.path.as_str()) {
            if let Ok(p) = safe_join(&server_dir, &f.path) {
                if p.is_file() {
                    let _ = fs::remove_file(&p);
                }
                invalidate_hash(&state, &p);
            }
        }
    }
    let local_world = safe_join(&server_dir, &level)?;
    let copy_res = copy_dir_skip(&saves_world, &local_world, &["session.lock"]);
    // Copied files overwrite existing world files; drop cached hashes for this server.
    invalidate_hash_prefix(&state, &server_dir);
    if let Err(e) = copy_res {
        // Cloud revision is already committed; surface the local copy error.
        let _ = cache_manifest(&state, &manifest);
        link.base_revision = snap.revision;
        link.state = "needs_sync".into();
        link.last_error = Some(format!("Checked in to the cloud, but could not update the local world folder: {e}"));
        persist_link(&app, &state, &link);
        let _ = release_lock(&state.client, &acct, &cloud_id, Some("edit")).await;
        return Err(link.last_error.clone().unwrap_or(e));
    }

    let _ = cache_manifest(&state, &manifest);
    link.base_revision = snap.revision;
    link.state = "synced".into();
    link.last_error = None;
    link.last_sync_at = Some(now_iso());
    link.checkout_path = None;
    link.checkout_level_name = None;
    link.checkout_at = None;
    persist_link(&app, &state, &link);
    let _ = release_lock(&state.client, &acct, &cloud_id, Some("edit")).await;
    progress(
        &app,
        Some(&server_id),
        Some(&cloud_id),
        "checkin",
        "done",
        &format!("World checked in — cloud is now at revision {}", snap.revision),
        0,
        0,
        0,
        0,
    );
    Ok(link.view())
}

#[tauri::command]
pub async fn cloud_cancel_checkout(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    server_id: String,
) -> Result<CloudLinkView, String> {
    let state = state.inner().clone();
    let _guard = begin_op(&state, &server_id)?;
    let mut link = load_link(&state, &server_id)?
        .ok_or_else(|| "This server is not linked to the cloud.".to_string())?;
    if link.checkout_path.is_none() {
        return Err("There is no active singleplayer checkout for this server.".into());
    }
    if let Ok(acct) = require_account(&state) {
        let _ = release_lock(&state.client, &acct, &link.cloud_server_id, Some("edit")).await;
    }
    link.checkout_path = None;
    link.checkout_level_name = None;
    link.checkout_at = None;
    if link.state == "checked_out" {
        link.state = "synced".into();
    }
    link.last_error = None;
    persist_link(&app, &state, &link);
    Ok(link.view())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_database_has_no_account_or_links_without_errors() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "fable-cloud-fresh-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        let state = AppState::new(dir.clone()).unwrap();
        // A fresh install has no cloud account or links yet; these must be Ok(None),
        // never "Could not load ..." errors, or Cloud sync becomes unusable.
        assert!(load_account(&state).unwrap().is_none());
        assert!(load_link(&state, "local-server").unwrap().is_none());
        assert!(load_link_by_cloud(&state, "cloud-server").unwrap().is_none());
        assert!(!is_cloud_linked(&state, "local-server"));
        let err = require_account(&state).unwrap_err();
        assert!(err.contains("isn't connected"), "unexpected error: {err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn slug_and_manifest_equality_helpers() {
        assert_eq!(slug_from_name("Create: Above & Beyond"), "create-above-beyond");
        assert_eq!(slug_from_name("  !!!  "), "server");
        let a = vec![CloudFile { path: "a.txt".into(), hash: "h".into(), size: 3, executable: false }];
        let b = a.clone();
        assert!(files_equal(&a, &b));
        let mut c = a.clone();
        c[0].hash = "other".into();
        assert!(!files_equal(&a, &c));
    }

    #[test]
    fn cloud_files_exclude_transient_paths() {
        assert!(file_name_excluded("session.lock"));
        assert!(file_name_excluded("backup.zip.part"));
        assert!(file_name_excluded(".DS_Store"));
        assert!(!file_name_excluded("level.dat"));
        assert!(!file_name_excluded("server.jar"));
    }

    #[test]
    fn manifest_roundtrips_through_json() {
        let manifest = CloudManifest {
            format: 1,
            server_id: "cloud-1".into(),
            revision: 3,
            created_at: 123,
            message: "Initial upload".into(),
            mode: "full".into(),
            base_revision: 2,
            meta: CloudMeta {
                name: "SMP".into(),
                loader: "paper".into(),
                mc_version: "1.21.4".into(),
                content: vec![],
                tasks: vec![],
                ..Default::default()
            },
            files: vec![CloudFile {
                path: "world/level.dat".into(),
                hash: "a".repeat(64),
                size: 42,
                executable: false,
            }],
        };
        let text = serde_json::to_string(&manifest).unwrap();
        let back: CloudManifest = serde_json::from_str(&text).unwrap();
        assert_eq!(back.revision, 3);
        assert_eq!(back.meta.loader, "paper");
        assert_eq!(back.files[0].path, "world/level.dat");
        assert!(!back.files[0].executable);
    }

    #[test]
    fn scan_and_manifest_cache_skip_transient_files() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "fable-cloud-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        let servers = dir.join("servers/srv-1");
        fs::create_dir_all(servers.join("world")).unwrap();
        fs::create_dir_all(servers.join("logs")).unwrap();
        fs::create_dir_all(servers.join("backups")).unwrap();
        fs::create_dir_all(servers.join(".fable")).unwrap();
        fs::write(servers.join("world/level.dat"), b"level-data").unwrap();
        fs::write(servers.join("world/session.lock"), b"lock").unwrap();
        fs::write(servers.join("server.properties"), b"level-name=world\n").unwrap();
        fs::write(servers.join("logs/latest.log"), b"log").unwrap();
        fs::write(servers.join("backups/old.zip"), b"zip").unwrap();
        fs::write(servers.join(".fable/console.log"), b"console").unwrap();
        fs::write(servers.join("run.sh"), b"#!/bin/sh\n").unwrap();

        let state = AppState::new(dir.clone()).unwrap();
        let files = scan_server_files(&state, &servers).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["run.sh", "server.properties", "world/level.dat"]);
        let level = files.iter().find(|f| f.path == "world/level.dat").unwrap();
        assert_eq!(level.hash, sha256_bytes(b"level-data"));
        assert_eq!(level.size, 10);
        // Second scan uses the hash cache and produces identical results.
        let again = scan_server_files(&state, &servers).unwrap();
        assert!(files_equal(&files, &again));

        // Manifest cache roundtrip.
        let manifest = CloudManifest {
            format: 1,
            server_id: "cloud-x".into(),
            revision: 7,
            created_at: 1,
            message: "test".into(),
            mode: "full".into(),
            base_revision: 6,
            meta: CloudMeta::default(),
            files,
        };
        cache_manifest(&state, &manifest).unwrap();
        let loaded = load_cached_manifest(&state, "cloud-x", 7).unwrap();
        assert_eq!(loaded.revision, 7);
        assert_eq!(loaded.files.len(), 3);

        // launch script detection prefers host-appropriate scripts
        let mut cfg = build_config_from_meta(&state, "srv-1", &CloudMeta {
            name: "Srv".into(),
            loader: "neoforge".into(),
            mc_version: "1.21.1".into(),
            launch_kind: "run_script".into(),
            jar_file: "run.sh".into(),
            ..Default::default()
        }, &CloudServer { name: "Srv".into(), loader: "neoforge".into(), mc_version: "1.21.1".into(), ..Default::default() });
        choose_launch(&servers, &mut cfg);
        if cfg!(windows) {
            assert_eq!(cfg.jar_file, "run.sh"); // only run.sh exists; kept as-is
        } else {
            assert_eq!(cfg.launch_kind, "run_script");
            assert_eq!(cfg.jar_file, "run.sh");
        }
        assert_eq!(read_level_name(&servers), "world");

        let _ = fs::remove_dir_all(&dir);
    }
}
