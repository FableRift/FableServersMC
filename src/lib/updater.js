// Desktop app self-update via Tauri's official updater plugin + GitHub Releases.
// In the browser preview there is no updater; set localStorage "fable.demoUpdate"
// to "1" (or use the preview button in Settings) to simulate an update popup.
import { writable, get } from "svelte/store";
import { isTauri } from "./api.js";

const IDLE = { status: "idle", update: null, progress: 0, downloaded: 0, total: 0, error: null, checkedAt: null };
export const updateState = writable({ ...IDLE });

let pendingUpdate = null;
let checking = false;

function makeMockUpdate() {
  return {
    version: "0.2.0",
    currentVersion: "0.1.0",
    body:
      "What's new in Fable Servers 0.2.0\n\n" +
      "• Fable Cloud sync with shared workspaces and hosting leases\n" +
      "• Singleplayer world checkout & check-in\n" +
      "• Automatic desktop updates from GitHub Releases\n" +
      "• Various fixes and polish",
    date: new Date().toISOString(),
    async downloadAndInstall(onEvent) {
      const chunks = 12;
      onEvent?.({ event: "Started", data: { contentLength: 24 * 1024 * 1024 } });
      await new Promise((r) => setTimeout(r, 150));
      for (let i = 1; i <= chunks; i++) {
        onEvent?.({ event: "Progress", data: { chunkLength: 2 * 1024 * 1024 } });
        await new Promise((r) => setTimeout(r, 90));
      }
      onEvent?.({ event: "Finished" });
    },
  };
}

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
  updateState.update((s) => ({ ...s, status: "checking", error: null }));
  try {
    let update = null;
    if (isTauri) {
      const { check } = await import("@tauri-apps/plugin-updater");
      update = await check();
    } else if (hasDemoUpdateFlag()) {
      update = makeMockUpdate();
    }
    if (update) {
      pendingUpdate = update;
      updateState.set({
        status: "available",
        update: {
          version: update.version,
          currentVersion: update.currentVersion,
          body: update.body || "",
          date: update.date || null,
        },
        progress: 0,
        downloaded: 0,
        total: 0,
        error: null,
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
  updateState.update((s) => ({ ...s, status: "downloading", progress: 0, downloaded: 0, total: 0, error: null }));
  try {
    await pendingUpdate.downloadAndInstall((event) => {
      const kind = event?.event || event?.event?.event;
      const data = event?.data || event?.event?.data || {};
      if (kind === "Started") {
        updateState.update((s) => ({ ...s, total: data.contentLength || 0, downloaded: 0, progress: 0 }));
      } else if (kind === "Progress") {
        updateState.update((s) => {
          const downloaded = s.downloaded + (data.chunkLength || 0);
          const progress = s.total ? Math.min(100, Math.round((downloaded / s.total) * 100)) : 0;
          return { ...s, downloaded, progress };
        });
      } else if (kind === "Finished") {
        updateState.update((s) => ({ ...s, progress: 100 }));
      }
    });
    updateState.update((s) => ({ ...s, status: "installing", progress: 100 }));
    if (isTauri) {
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } else {
      // Demo mode: pretend the app restarted on the new version.
      const cur = get(updateState).update;
      if (cur) cur.currentVersion = cur.version;
      pendingUpdate = null;
      updateState.set({ ...IDLE, status: "up-to-date", checkedAt: Date.now() });
    }
  } catch (e) {
    updateState.update((s) => ({ ...s, status: "error", error: String(e?.message || e) }));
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
