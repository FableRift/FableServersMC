import { writable, get } from "svelte/store";
import { api, onEvent } from "./api.js";

export const cloudOverview = writable({
  account: null,
  links: [],
  servers: [],
  error: null,
  loading: true,
  loaded: false,
});
export const cloudWorkspace = writable(null);
export const cloudProgress = writable({});

let bound = false;
let timer = null;
let cloudRefreshInFlight = null;
let workspaceRefreshInFlight = null;

export function refreshCloud() {
  if (cloudRefreshInFlight) return cloudRefreshInFlight;
  cloudRefreshInFlight = (async () => {
    try {
      const ov = await api.cloudOverview();
      cloudOverview.set({ ...ov, loading: false, loaded: true });
      return ov;
    } catch (e) {
      cloudOverview.update((o) => ({ ...o, loading: false, loaded: true, error: String(e?.message || e) }));
      return null;
    } finally {
      cloudRefreshInFlight = null;
    }
  })();
  return cloudRefreshInFlight;
}

export function refreshWorkspace() {
  if (workspaceRefreshInFlight) return workspaceRefreshInFlight;
  const ov = get(cloudOverview);
  if (!ov.account) {
    cloudWorkspace.set(null);
    return Promise.resolve(null);
  }
  workspaceRefreshInFlight = (async () => {
    try {
      const ws = await api.cloudGetWorkspace();
      cloudWorkspace.set(ws);
      return ws;
    } catch {
      // Keep the last known workspace info on transient/network errors.
      return null;
    } finally {
      workspaceRefreshInFlight = null;
    }
  })();
  return workspaceRefreshInFlight;
}

export function bindCloudEvents() {
  if (bound) return;
  bound = true;
  onEvent("cloud-changed", () => {
    refreshCloud();
    refreshWorkspace();
  });
  onEvent("cloud-progress", (p) => {
    const key = p.serverId || p.cloudServerId || "global";
    cloudProgress.update((m) => ({ ...m, [key]: p }));
    if (p.phase === "done") {
      setTimeout(() => {
        cloudProgress.update((m) => {
          if (m[key] !== p) return m;
          const copy = { ...m };
          delete copy[key];
          return copy;
        });
      }, 3000);
    }
  });
  refreshCloud().then(() => refreshWorkspace());
  if (!timer) {
    timer = setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) return;
      refreshCloud();
    }, 30000);
  }
}

export function clearProgress(key) {
  cloudProgress.update((m) => {
    const copy = { ...m };
    if (key) delete copy[key];
    else for (const k of Object.keys(copy)) delete copy[k];
    return copy;
  });
}
