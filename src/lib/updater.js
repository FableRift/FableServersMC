// Built-in updater for standalone executables (Linux + Windows).
// Releases are plain executables on GitHub Releases; the Rust backend downloads,
// verifies the minisign signature and replaces the running executable.
// In the browser preview there is no real updater; set localStorage
// "fable.demoUpdate" to "1" (or use the preview button in Settings) to simulate one.
import { writable, get } from "svelte/store";
import { api, onEvent, isTauri } from "./api.js";

const IDLE = { status: "idle", update: null, progress: 0, downloaded: 0, total: 0, error: null, message: "", checkedAt: null };
export const updateState = writable({ ...IDLE });

let pendingUpdate = null;
let checking = false;

export function hasDemoUpdateFlag() {
  try {
    return localStorage.getItem("fable.demoUpdate") === "1";
  } catch {
    return false;
  }
}

export function setDemoUpdateFlag(on) {
  try {
    if (on) localStorage.setItem("fable.demoUpdate", "1");
    else localStorage.removeItem("fable.demoUpdate");
  } catch {
    // ignore
  }
}

export async function checkForUpdates({ silent = false } = {}) {
  if (checking) return null;
  checking = true;
  updateState.update((s) => ({ ...s, status: "checking", error: null, message: "" }));
  try {
    const update = await api.updateCheck();
    if (update) {
      pendingUpdate = update;
      updateState.set({
        status: "available",
        update: {
          version: update.version,
          currentVersion: update.currentVersion,
          body: update.notes || "",
          date: update.date || null,
          sizeBytes: update.sizeBytes || 0,
        },
        progress: 0,
        downloaded: 0,
        total: update.sizeBytes || 0,
        error: null,
        message: "",
        checkedAt: Date.now(),
      });
      return update;
    }
    pendingUpdate = null;
    updateState.set({ ...IDLE, status: "up-to-date", checkedAt: Date.now() });
    return null;
  } catch (e) {
    updateState.update((s) => ({ ...s, status: "error", error: String(e?.message || e), checkedAt: Date.now() }));
    return null;
  } finally {
    checking = false;
  }
}

export async function installUpdate() {
  const st = get(updateState);
  if (!pendingUpdate || st.status === "downloading" || st.status === "installing") return;
  updateState.update((s) => ({
    ...s,
    status: "downloading",
    progress: 0,
    downloaded: 0,
    total: pendingUpdate.sizeBytes || s.total || 0,
    error: null,
    message: "Downloading update…",
  }));
  let unlisten = null;
  try {
    unlisten = await onEvent("update-progress", (p) => {
      updateState.update((s) => {
        if (!s.update) return s;
        if (p.phase === "installing" || p.phase === "installed") {
          return { ...s, status: "installing", progress: 100, message: p.message || "Restarting…" };
        }
        return {
          ...s,
          status: "downloading",
          downloaded: p.downloaded ?? s.downloaded,
          total: p.total || s.total,
          progress: p.progress ?? s.progress,
          message: p.message || s.message,
        };
      });
    });
    const res = await api.updateInstall();
    updateState.update((s) => ({ ...s, status: "installing", progress: 100, message: "Restarting…" }));
    if (!isTauri) {
      // Browser demo: pretend the app restarted on the new version.
      const cur = get(updateState).update;
      if (cur) cur.currentVersion = res?.version || cur.version;
      pendingUpdate = null;
      setDemoUpdateFlag(false);
      updateState.set({ ...IDLE, status: "up-to-date", checkedAt: Date.now() });
      return;
    }
    if (res?.restartHandled) {
      // Windows fallback: the Rust side spawned a helper script that swaps the
      // executable after this process exits and starts the new version.
      updateState.update((s) => ({ ...s, status: "installing", progress: 100, message: "Restarting into the new version…" }));
      return;
    }
    const { relaunch } = await import("@tauri-apps/plugin-process");
    await relaunch();
  } catch (e) {
    updateState.update((s) => ({ ...s, status: "error", error: String(e?.message || e) }));
  } finally {
    if (unlisten) unlisten();
  }
}

export function dismissUpdate() {
  const st = get(updateState);
  if (["available", "error", "checking"].includes(st.status)) {
    pendingUpdate = null;
    updateState.set({ ...IDLE, status: "idle" });
  }
}

export function resetUpdateState() {
  pendingUpdate = null;
  updateState.set({ ...IDLE });
}
