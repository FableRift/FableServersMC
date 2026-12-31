import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const isTauri = typeof window !== "undefined" && !!window.__TAURI_INTERNALS__;

let mockPromise = null;
function getMock() {
  if (!mockPromise) mockPromise = import("./mock.js");
  return mockPromise;
}

async function call(cmd, args = {}) {
  if (isTauri) return invoke(cmd, args);
  const mock = await getMock();
  return mock.mockInvoke(cmd, args);
}

export async function onEvent(name, handler) {
  if (isTauri) {
    return listen(name, (event) => handler(event.payload));
  }
  const mock = await getMock();
  return mock.mockListen(name, handler);
}

export const api = {
  // Meta / loaders
  getMeta: () => call("get_meta"),
  probeJava: (path) => call("probe_java_cmd", { path }),
  getGameVersions: (loader) => call("get_game_versions", { loader }),
  getLoaderBuilds: (loader, mcVersion) => call("get_loader_builds", { loader, mcVersion }),
  suggestPort: () => call("suggest_port"),

  // Servers
  listServers: () => call("list_servers"),
  createServer: (req) => call("create_server", { req }),
  updateServer: (req) => call("update_server", { req }),
  deleteServer: (id) => call("delete_server", { id }),
  startServer: (id) => call("start_server", { id }),
  stopServer: (id) => call("stop_server", { id }),
  killServer: (id) => call("kill_server", { id }),
  restartServer: (id) => call("restart_server", { id }),
  sendCommand: (id, command) => call("send_command", { id, command }),
  getLogs: (id) => call("get_logs", { id }),
  getRuntime: (id) => call("get_runtime", { id }),
  getRuntimes: () => call("get_runtimes"),
  getServerStats: (id) => call("get_server_stats", { id }),
  getDiskUsage: (id) => call("get_disk_usage", { id }),
  openServerPath: (id, relPath = "") => call("open_server_path", { id, relPath }),
  openDataDir: () => call("open_data_dir"),
  openExternal: (url) => call("open_external_url", { url }),

  // Properties
  readProperties: (id) => call("read_properties", { id }),
  writeProperties: (id, entries) => call("write_properties", { id, entries }),

  // Files
  listDir: (id, relPath = "") => call("list_dir", { id, relPath }),
  readTextFile: (id, relPath) => call("read_text_file", { id, relPath }),
  writeTextFile: (id, relPath, content) => call("write_text_file", { id, relPath, content }),
  createDir: (id, relPath) => call("create_dir", { id, relPath }),
  deletePath: (id, relPath) => call("delete_path", { id, relPath }),
  renamePath: (id, fromPath, toPath) => call("rename_path", { id, fromPath, toPath }),
  copyLocalFile: (id, relDir, sourcePath) => call("copy_local_file", { id, relDir, sourcePath }),
  copyFileOut: (id, relPath, destPath) => call("copy_file_out", { id, relPath, destPath }),

  // Modrinth & content
  modrinthSearch: (params) => call("modrinth_search", { params }),
  modrinthProject: (idOrSlug) => call("modrinth_project", { idOrSlug }),
  modrinthVersions: (project, gameVersion = null, loader = null) =>
    call("modrinth_versions", { project, gameVersion, loader }),
  modrinthInstall: (req) => call("modrinth_install", { req }),
  listContent: (id) => call("list_content", { id }),
  toggleContent: (id, relPath) => call("toggle_content", { id, relPath }),
  removeContent: (id, relPath) => call("remove_content", { id, relPath }),
  importLocalContent: (id, sourcePaths, projectType) =>
    call("import_local_content", { id, sourcePaths, projectType }),
  checkUpdates: (id) => call("check_updates", { id }),
  inspectMrpack: (path) => call("inspect_mrpack", { path }),

  // Launcher instance import (Prism Launcher / ATLauncher)
  scanLauncherInstances: () => call("scan_launcher_instances"),
  scanLauncherFolder: (path) => call("scan_launcher_folder", { path }),
  analyzeLauncherInstance: (path) => call("analyze_launcher_instance", { path }),

  // Existing server folder import
  inspectExistingServer: (path, startupScript = null) => call("inspect_existing_server", { path, startupScript }),
  importExistingServer: (req) => call("import_existing_server", { req }),

  // Backups
  createBackup: (id, name = null) => call("create_backup", { id, name }),
  listBackups: (id) => call("list_backups", { id }),
  restoreBackup: (id, backupId) => call("restore_backup", { id, backupId }),
  deleteBackup: (id, backupId) => call("delete_backup", { id, backupId }),
  copyBackupOut: (id, backupId, destPath) => call("copy_backup_out", { id, backupId, destPath }),

  // Automation
  listTasks: (id) => call("list_tasks", { id }),
  saveTask: (id, task) => call("save_task", { id, task }),
  deleteTask: (id, taskId) => call("delete_task", { id, taskId }),
  runTaskNow: (id, taskId) => call("run_task_now", { id, taskId }),

  // Fable Cloud — shared workspaces, forced sync, hosting leases, checkout
  cloudGetAccount: () => call("cloud_get_account"),
  cloudCreateWorkspace: (apiUrl, workspaceName, deviceName) =>
    call("cloud_create_workspace", { apiUrl, workspaceName, deviceName }),
  cloudJoinWorkspace: (apiUrl, inviteCode, deviceName) =>
    call("cloud_join_workspace", { apiUrl, inviteCode, deviceName }),
  cloudGetWorkspace: () => call("cloud_get_workspace"),
  cloudRotateInvite: () => call("cloud_rotate_invite"),
  cloudRevokeDevice: (deviceId) => call("cloud_revoke_device", { deviceId }),
  cloudSignOut: () => call("cloud_sign_out"),
  cloudOverview: () => call("cloud_overview"),
  cloudPublishServer: (serverId) => call("cloud_publish_server", { serverId }),
  cloudDeleteRemoteServer: (cloudServerId) => call("cloud_delete_remote_server", { cloudServerId }),
  cloudServerDetail: (cloudServerId) => call("cloud_server_detail", { cloudServerId }),
  cloudDownloadServer: (cloudServerId) => call("cloud_download_server", { cloudServerId }),
  cloudSyncNow: (serverId) => call("cloud_sync_now", { serverId }),
  cloudResolveConflict: (serverId, keepMine) =>
    call("cloud_resolve_conflict", { serverId, keepMine }),
  cloudUnlinkServer: (serverId) => call("cloud_unlink_server", { serverId }),
  cloudDetectSavesDirs: () => call("cloud_detect_saves_dirs"),
  cloudCheckoutWorld: (serverId, savesDir) =>
    call("cloud_checkout_world", { serverId, savesDir }),
  cloudCheckinWorld: (serverId) => call("cloud_checkin_world", { serverId }),
  cloudCancelCheckout: (serverId) => call("cloud_cancel_checkout", { serverId }),

  // Desktop app updates (standalone executable updater)
  updateCheck: () => call("update_check"),
  updateInstall: () => call("update_install"),
};

// ---------------------------------------------------------------------------
// Native dialogs (with browser fallbacks for the in-browser demo)
// ---------------------------------------------------------------------------

function browserPickFiles(multiple) {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    input.style.display = "none";
    input.onchange = () => {
      const files = Array.from(input.files || []);
      document.body.removeChild(input);
      if (!files.length) return resolve(null);
      const paths = files.map((f) => `mock://${f.name}`);
      resolve(multiple ? paths : paths[0]);
    };
    input.oncancel = () => {
      if (input.parentNode) document.body.removeChild(input);
      resolve(null);
    };
    document.body.appendChild(input);
    input.click();
  });
}

export async function pickFiles({ multiple = false, title = "Select file", filters = [] } = {}) {
  if (!isTauri) return browserPickFiles(multiple);
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple, title, filters });
  if (result == null) return null;
  return result;
}

export async function pickSavePath({ defaultPath = "", title = "Save file", filters = [] } = {}) {
  if (!isTauri) {
    return `mock://${(defaultPath || "export.bin").split("/").pop()}`;
  }
  const { save } = await import("@tauri-apps/plugin-dialog");
  return await save({ defaultPath: defaultPath || undefined, title, filters });
}

let mockExistingDirSeq = 0;
export async function pickDirectory({ title = "Select folder", mockPath = null } = {}) {
  if (!isTauri) {
    if (mockPath === "mock://existing-server") {
      // Browser demo: cycle through sample existing server folders (Paper → Forge → unsupported).
      const samples = ["mock://existing-server", "mock://existing-forge", "mock://existing-custom", "mock://existing-empty"];
      return samples[mockExistingDirSeq++ % samples.length];
    }
    return mockPath || "mock://launcher-folder";
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  return await open({ directory: true, multiple: false, title });
}

export async function openExternal(url) {
  if (!url) return;
  if (isTauri) {
    try {
      await api.openExternal(url);
      return;
    } catch (e) {
      // fall through
    }
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      return ok;
    } catch {
      return false;
    }
  }
}
