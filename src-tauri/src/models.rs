use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub fn default_java() -> String {
    "java".to_string()
}

pub fn default_mem() -> u32 {
    2048
}

pub fn default_launch() -> String {
    "jar".to_string()
}

pub fn default_restart_delay() -> u32 {
    10
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModpackRef {
    #[serde(default)]
    pub project_id: Option<String>,
    pub version_id: String,
    pub title: String,
    #[serde(default)]
    pub version_number: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    pub id: String,
    pub name: String,
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    pub mc_version: String,
    #[serde(default = "default_java")]
    pub java_path: String,
    #[serde(default)]
    pub java_major: Option<u32>,
    #[serde(default)]
    pub memory_min_mb: u32,
    #[serde(default = "default_mem")]
    pub memory_max_mb: u32,
    pub port: u16,
    #[serde(default)]
    pub eula_accepted: bool,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub jar_file: String,
    #[serde(default = "default_launch")]
    pub launch_kind: String,
    #[serde(default)]
    pub modpack: Option<ModpackRef>,
    pub created_at: String,
    #[serde(default)]
    pub last_started_at: Option<String>,
    #[serde(default)]
    pub auto_start: bool,
    #[serde(default)]
    pub auto_restart: bool,
    #[serde(default = "default_restart_delay")]
    pub auto_restart_delay_secs: u32,
    #[serde(default)]
    pub notes: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CreateServerRequest {
    pub id: String,
    pub name: String,
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    pub mc_version: String,
    #[serde(default = "default_java")]
    pub java_path: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub java_major: Option<u32>,
    pub memory_min_mb: u32,
    pub memory_max_mb: u32,
    pub port: u16,
    pub eula_accepted: bool,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub modpack_version_id: Option<String>,
    #[serde(default)]
    pub modpack_project_id: Option<String>,
    #[serde(default)]
    pub modpack_title: Option<String>,
    #[serde(default)]
    pub modpack_version_number: Option<String>,
    #[serde(default)]
    pub modpack_icon_url: Option<String>,
    #[serde(default)]
    pub local_modpack_path: Option<String>,
    /// Path to a Prism Launcher or ATLauncher instance directory.
    #[serde(default)]
    pub launcher_instance_path: Option<String>,
    /// Explicit list of mod jar filenames chosen in the review step. When absent
    /// the backend applies its automatic filtering rules.
    #[serde(default)]
    pub launcher_selected_mods: Option<Vec<String>>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateServerRequest {
    pub id: String,
    pub name: String,
    pub java_path: String,
    #[serde(default)]
    pub java_major: Option<u32>,
    pub memory_min_mb: u32,
    pub memory_max_mb: u32,
    pub port: u16,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub auto_start: bool,
    #[serde(default)]
    pub auto_restart: bool,
    #[serde(default = "default_restart_delay")]
    pub auto_restart_delay_secs: u32,
    #[serde(default)]
    pub notes: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoaderBuild {
    pub id: String,
    pub label: String,
    pub stable: bool,
    pub recommended_java: Option<u32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GameVersion {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub java_min: Option<u32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JavaInfo {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppMeta {
    pub app_name: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,
    pub servers_dir: String,
    pub java: Vec<JavaInfo>,
    pub total_memory_mb: u64,
    pub local_ip: String,
    pub default_port: u16,
    pub demo_mode: bool,
    pub database_engine: String,
    pub database_path: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub ts: i64,
    pub line: String,
    pub stream: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeView {
    pub server_id: String,
    pub status: String,
    pub pid: Option<u32>,
    pub started_at: Option<i64>,
    pub uptime_secs: u64,
    pub players: Vec<String>,
    pub exit_code: Option<i32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerStats {
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub memory_mb: f64,
    pub uptime_secs: u64,
    pub players: Vec<String>,
    pub status: String,
    pub pid: Option<u32>,
    pub started_at: Option<i64>,
    pub exit_code: Option<i32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DirUsage {
    pub name: String,
    pub bytes: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsage {
    pub total_bytes: u64,
    pub breakdown: Vec<DirUsage>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: Option<i64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub content: String,
    pub size: u64,
    pub truncated: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PropertyEntry {
    pub key: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub size: u64,
    pub created_at: String,
    pub entries: u32,
    pub includes: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TaskDef {
    pub id: String,
    pub name: String,
    pub action: String,
    #[serde(default)]
    pub value: String,
    pub schedule: String,
    #[serde(default = "default_interval")]
    pub interval_minutes: u32,
    #[serde(default = "default_time")]
    pub time: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub next_run: i64,
    #[serde(default)]
    pub last_run: Option<i64>,
    #[serde(default)]
    pub last_result: Option<String>,
}

pub fn default_interval() -> u32 {
    360
}
pub fn default_time() -> String {
    "04:00".to_string()
}
pub fn default_true() -> bool {
    true
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TaskInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub action: String,
    #[serde(default)]
    pub value: String,
    pub schedule: String,
    #[serde(default = "default_interval")]
    pub interval_minutes: u32,
    #[serde(default = "default_time")]
    pub time: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchParams {
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_project_type")]
    pub project_type: String,
    #[serde(default)]
    pub game_version: Option<String>,
    #[serde(default)]
    pub loader: Option<String>,
    #[serde(default)]
    pub loaders: Option<Vec<String>>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub offset: Option<u32>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub server_only: Option<bool>,
}

pub fn default_project_type() -> String {
    "mod".to_string()
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub follows: u64,
    pub project_type: String,
    pub categories: Vec<String>,
    pub display_categories: Vec<String>,
    pub versions: Vec<String>,
    pub date_updated: String,
    pub client_side: String,
    pub server_side: String,
    pub license: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub offset: u32,
    pub limit: u32,
    pub total_hits: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImage {
    pub url: String,
    pub featured: bool,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetail {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub icon_url: Option<String>,
    pub project_type: String,
    pub downloads: u64,
    pub follows: u64,
    pub categories: Vec<String>,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub client_side: String,
    pub server_side: String,
    pub license: String,
    pub source_url: Option<String>,
    pub issues_url: Option<String>,
    pub wiki_url: Option<String>,
    pub discord_url: Option<String>,
    pub published: String,
    pub updated: String,
    pub gallery: Vec<GalleryImage>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VersionFile {
    pub filename: String,
    pub url: String,
    pub primary: bool,
    pub size: u64,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VersionDependency {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub dependency_type: String,
    #[serde(default)]
    pub file_name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ContentVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub date_published: String,
    pub downloads: u64,
    pub changelog: Option<String>,
    pub dependencies: Vec<VersionDependency>,
    pub files: Vec<VersionFile>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub server_id: String,
    pub project_id: Option<String>,
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub replace_path: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ContentItem {
    pub filename: String,
    pub rel_path: String,
    pub title: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub version_number: Option<String>,
    pub project_type: String,
    pub category: String,
    pub enabled: bool,
    pub size: u64,
    pub icon_url: Option<String>,
    pub tracked: bool,
    pub installed_at: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub project_id: String,
    pub title: String,
    pub rel_path: String,
    pub current_version_id: Option<String>,
    pub current_version_number: Option<String>,
    pub new_version_id: String,
    pub new_version_number: String,
    pub new_filename: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MrpackInfo {
    pub name: String,
    pub version_id: String,
    pub summary: Option<String>,
    pub mc_version: String,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub dependencies: HashMap<String, String>,
    pub file_count: u32,
    pub server_file_count: u32,
    pub has_overrides: bool,
    pub size_bytes: u64,
}
