import { writable, get, derived } from "svelte/store";
import { api, onEvent, isTauri } from "./api.js";

export const servers = writable([]);
export const meta = writable(null);
export const runtimes = writable({});
export const stats = writable({});
export const logs = writable({});
export const toasts = writable([]);
export const appReady = writable(false);
export const wizard = writable({ open: false, prefill: null });
export const confirmState = writable(null);
export const promptState = writable(null);
export const activeTaskCount = writable(0);

// ---------------------------------------------------------------------------
// Batched log appends
// ---------------------------------------------------------------------------
// A starting Minecraft server can emit hundreds/thousands of log lines per
// second. Updating the logs store (and re-rendering the Console) once per line
// freezes the UI and makes switching tabs laggy, so incoming lines are queued
// and flushed in small batches.
const MAX_LOG_ENTRIES = 2500;
const LOG_TRIM_THRESHOLD = 3000;
const LOG_FLUSH_MS = 40;
const pendingLogs = new Map();
let logFlushTimer = null;

function queueLogEntry(serverId, entry) {
  if (!serverId || !entry) return;
  let list = pendingLogs.get(serverId);
  if (!list) pendingLogs.set(serverId, (list = []));
  list.push(entry);
  if (!logFlushTimer) {
    logFlushTimer = setTimeout(flushPendingLogs, LOG_FLUSH_MS);
  }
}

export function flushPendingLogs() {
  if (logFlushTimer) {
    clearTimeout(logFlushTimer);
    logFlushTimer = null;
  }
  if (pendingLogs.size === 0) return;
  const batches = new Map(pendingLogs);
  pendingLogs.clear();
  logs.update((m) => {
    const next = { ...m };
    for (const [serverId, entries] of batches) {
      let list = next[serverId] ? next[serverId].slice() : [];
      list.push(...entries);
      if (list.length > LOG_TRIM_THRESHOLD) list = list.slice(-MAX_LOG_ENTRIES);
      next[serverId] = list;
    }
    return next;
  });
}

function clearPendingLogs(serverId) {
  pendingLogs.delete(serverId);
}

export function parseHash() {
  const h = (typeof location !== "undefined" ? location.hash : "").replace(/^#\/?/, "");
  const parts = h.split("/").filter(Boolean).map((p) => {
    try {
      return decodeURIComponent(p);
    } catch {
      return p;
    }
  });
  if (parts[0] === "servers" && parts[1]) {
    return { name: "server", serverId: parts[1], tab: parts[2] || "overview" };
  }
  if (parts[0] === "discover") return { name: "discover", tab: parts[1] || "mod" };
  if (parts[0] === "settings") return { name: "settings" };
  if (parts[0] === "cloud") return { name: "cloud" };
  return { name: "dashboard" };
}

export const route = writable(parseHash());

function routeToHash(r) {
  if (r.name === "server") return `#/servers/${encodeURIComponent(r.serverId)}/${r.tab || "overview"}`;
  if (r.name === "discover") return `#/discover/${r.tab || "mod"}`;
  if (r.name === "settings") return "#/settings";
  if (r.name === "cloud") return "#/cloud";
  return "#/dashboard";
}

export function navigate(r) {
  const hash = routeToHash(r);
  if (typeof location !== "undefined" && location.hash !== hash) {
    location.hash = hash;
  }
  route.set(r);
}

export function syncRouteFromHash() {
  route.set(parseHash());
}

export function serverById(id) {
  return get(servers).find((s) => s.id === id) || null;
}

export function runtimeFor(id) {
  return get(runtimes)[id] || { serverId: id, status: "stopped", pid: null, startedAt: null, uptimeSecs: 0, players: [], exitCode: null };
}

export async function refreshServers() {
  const list = await api.listServers();
  servers.set(list);
  return list;
}

export async function refreshRuntimes() {
  const list = await api.getRuntimes();
  const map = {};
  for (const r of list) map[r.serverId] = r;
  runtimes.set(map);
  return map;
}

export async function initData() {
  try {
    const [m] = await Promise.all([api.getMeta(), refreshServers()]);
    meta.set(m);
    await refreshRuntimes();
  } catch (e) {
    toast(String(e?.message || e), "error", "Could not load data");
  } finally {
    appReady.set(true);
  }
}

export function upsertServer(cfg) {
  servers.update((list) => {
    const idx = list.findIndex((s) => s.id === cfg.id);
    if (idx >= 0) {
      const copy = list.slice();
      copy[idx] = cfg;
      return copy;
    }
    return [cfg, ...list];
  });
}

export function removeServerFromStore(id) {
  servers.update((list) => list.filter((s) => s.id !== id));
  clearPendingLogs(id);
  runtimes.update((m) => {
    const copy = { ...m };
    delete copy[id];
    return copy;
  });
  stats.update((m) => {
    const copy = { ...m };
    delete copy[id];
    return copy;
  });
  logs.update((m) => {
    const copy = { ...m };
    delete copy[id];
    return copy;
  });
}

let toastSeq = 1;
export function toast(message, type = "info", title = null, duration = 5200) {
  const id = toastSeq++;
  toasts.update((t) => [...t.slice(-5), { id, message, type, title }]);
  setTimeout(() => {
    toasts.update((t) => t.filter((x) => x.id !== id));
  }, duration);
  return id;
}

export function dismissToast(id) {
  toasts.update((t) => t.filter((x) => x.id !== id));
}

export function askConfirm(options) {
  return new Promise((resolve) => {
    const prev = get(confirmState);
    if (prev?.resolve) prev.resolve(false);
    confirmState.set({
      title: "Are you sure?",
      message: "",
      confirmText: "Confirm",
      cancelText: "Cancel",
      danger: false,
      ...options,
      resolve: (value) => {
        confirmState.set(null);
        resolve(value);
      },
    });
  });
}

export function askText(options) {
  return new Promise((resolve) => {
    const prev = get(promptState);
    if (prev?.resolve) prev.resolve(null);
    promptState.set({
      title: "Enter a value",
      message: "",
      label: "",
      value: "",
      placeholder: "",
      confirmText: "Save",
      allowEmpty: false,
      ...options,
      resolve: (value) => {
        promptState.set(null);
        resolve(value);
      },
    });
  });
}

export function openWizard(prefill = null) {
  wizard.set({ open: true, prefill });
}

export function closeWizard() {
  wizard.set({ open: false, prefill: null });
}

export const runningServers = derived([servers, runtimes], ([$servers, $runtimes]) =>
  $servers.filter((s) => ["starting", "running", "stopping", "restarting"].includes($runtimes[s.id]?.status))
);

const STATUS_RANK = { stopped: 0, crashed: 1, starting: 2, stopping: 2, running: 3 };

export function applyStatusEvent(payload) {
  const { serverId, status, exitCode } = payload;
  let previous = "stopped";
  runtimes.update((map) => {
    const cur = map[serverId] || {
      serverId,
      status: "stopped",
      pid: null,
      startedAt: null,
      uptimeSecs: 0,
      players: [],
      exitCode: null,
    };
    previous = cur.status;
    const next = { ...cur, status, exitCode: exitCode ?? cur.exitCode };
    if (status === "stopped" || status === "crashed") {
      next.pid = null;
      next.startedAt = null;
      next.uptimeSecs = 0;
      next.players = [];
    } else if (status === "starting" && previous !== "starting") {
      next.players = [];
      next.startedAt = Math.floor(Date.now() / 1000);
      next.exitCode = null;
    }
    return { ...map, [serverId]: next };
  });
  if (status === "starting") {
    clearPendingLogs(serverId);
    logs.update((m) => ({ ...m, [serverId]: [] }));
  }
  if (status === "stopped" || status === "crashed") {
    stats.update((m) => ({
      ...m,
      [serverId]: {
        ...(m[serverId] || {}),
        status,
        cpuPercent: 0,
        memoryBytes: 0,
        memoryMb: 0,
        uptimeSecs: 0,
        players: [],
        pid: null,
        startedAt: null,
        exitCode,
      },
    }));
  }
  if (previous === status) return;
  const name = serverById(serverId)?.name || "Server";
  if (status === "crashed") {
    toast(
      `Exit code ${exitCode ?? "unknown"}. Open the console to see what went wrong.`,
      "error",
      `${name} crashed`,
      9000
    );
  } else if (status === "running" && previous === "starting") {
    toast(`${name} is online and ready for players.`, "success", "Server started");
  }
}

export function applyLogEvent(payload) {
  if (!payload) return;
  queueLogEntry(payload.serverId, payload.entry);
}

export function applyLogBatchEvent(payload) {
  if (!payload || !Array.isArray(payload.entries)) return;
  for (const entry of payload.entries) {
    queueLogEntry(payload.serverId, entry);
  }
}

let eventsBound = false;
let stopPolling = null;

export async function bindEvents() {
  if (eventsBound) return;
  eventsBound = true;
  onEvent("server-status", applyStatusEvent);
  onEvent("server-log", applyLogEvent);
  onEvent("server-log-batch", applyLogBatchEvent);
  onEvent("server-error", (p) => {
    const name = p.serverId ? serverById(p.serverId)?.name : null;
    toast(p.message || "Something went wrong", "error", name ? `${name}: action failed` : "Action failed", 8000);
  });
  onEvent("task-ran", (p) => {
    const name = serverById(p.serverId)?.name;
    if (p.success) {
      toast(p.message || `Task "${p.name}" ran`, "success", `Scheduled task · ${p.name}${name ? ` (${name})` : ""}`);
    } else {
      toast(p.message || "The task failed", "error", `Scheduled task failed · ${p.name}`, 8000);
    }
  });
  startPolling();
}

export function startPolling() {
  if (stopPolling) return;
  let inFlight = false;
  const tick = async () => {
    if (inFlight || document.hidden) return;
    inFlight = true;
    try {
      const list = get(servers);
      const rts = get(runtimes);
      const active = list.filter((s) => ["starting", "running", "stopping", "restarting"].includes(rts[s.id]?.status));
      await Promise.allSettled(
        active.map(async (s) => {
          const st = await api.getServerStats(s.id);
          stats.update((m) => ({ ...m, [s.id]: st }));
          runtimes.update((m) => {
            const cur = m[s.id];
            if (!cur) return m;
            const playersChanged = JSON.stringify(cur.players) !== JSON.stringify(st.players || []);
            const uptimeChanged = Math.abs((cur.startedAt || 0) - (st.startedAt || 0)) > 0;
            if (!playersChanged && !uptimeChanged && cur.status === st.status) return m;
            return {
              ...m,
              [s.id]: {
                ...cur,
                players: st.players || [],
                status: st.status || cur.status,
                startedAt: st.startedAt,
                pid: st.pid,
              },
            };
          });
        })
      );
    } catch {
      // Polling errors are non-fatal; the next tick retries.
    } finally {
      inFlight = false;
    }
  };
  tick();
  const timer = setInterval(tick, 2500);
  stopPolling = () => clearInterval(timer);
}

export function formatBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10240 ? 1 : 0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(n < 10 * 1024 * 1024 ? 1 : 0)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export function formatNumber(n) {
  const num = Number(n) || 0;
  if (num >= 1_000_000_000) return `${(num / 1e9).toFixed(1)}B`;
  if (num >= 1_000_000) return `${(num / 1e6).toFixed(1)}M`;
  if (num >= 10_000) return `${(num / 1e3).toFixed(1)}K`;
  return num.toLocaleString();
}

export function formatUptime(secs) {
  const s = Math.max(0, Math.floor(Number(secs) || 0));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (d > 0) return `${d}d ${h}h ${m}m`;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${sec}s`;
  return `${sec}s`;
}

export function formatDate(iso, withTime = true) {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "—";
  const opts = withTime
    ? { month: "short", day: "numeric", year: "numeric", hour: "2-digit", minute: "2-digit" }
    : { month: "short", day: "numeric", year: "numeric" };
  return d.toLocaleString(undefined, opts);
}

export function formatRelative(tsSeconds) {
  if (!tsSeconds) return "—";
  const diff = Math.round(tsSeconds - Date.now() / 1000);
  const abs = Math.abs(diff);
  const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
  if (abs < 60) return rtf.format(diff, "second");
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  return rtf.format(Math.round(diff / 86400), "day");
}
