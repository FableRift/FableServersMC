<script>
  import { onMount } from "svelte";
  import {
    Cpu, MemoryStick, Activity, Terminal, ArrowUpRight, Copy, Check, FolderOpen, HardDrive,
    Users, Globe, Play, RotateCw, Shield, ShieldOff, UserX, Ban, Archive, Boxes, SlidersHorizontal,
    Loader2, RefreshCw, Info, Clock, Rocket, Zap, CalendarClock, ChevronRight, Server as ServerIcon,
    Cloud, CloudUpload, CloudDownload, Gamepad2, ShieldAlert, CheckCircle2, XCircle, Unlink,
    ArrowRight, Lock, WifiOff, Download,
  } from "lucide-svelte";
  import Sparkline from "../../lib/components/Sparkline.svelte";
  import LoaderBadge from "../../lib/components/LoaderBadge.svelte";
  import { api, copyText, pickDirectory } from "../../lib/api.js";
  import {
    runtimes, stats, logs, meta, toast, navigate, askConfirm, formatBytes, formatUptime, formatDate,
  } from "../../lib/stores.js";
  import { cloudOverview, cloudProgress, refreshCloud } from "../../lib/cloudStore.js";
  import { loaderName, isProxy, importSourceInfo } from "../../lib/loaders.js";

  export let server;

  let disk = null;
  let diskLoading = true;
  let backupBusy = false;
  let copied = false;
  let copyTimer = null;
  let cpuHist = [];
  let memHist = [];
  let lastStatRef = null;
  let commandBusy = null;
  let cloudBusy = "";
  let showCheckout = false;
  let savesDirs = [];
  let selectedSaves = "";

  $: rt = $runtimes[server.id] || { status: "stopped", players: [], uptimeSecs: 0 };
  $: st = $stats[server.id] || {};
  $: status = rt.status || "stopped";
  $: active = ["starting", "running", "stopping", "restarting"].includes(status);
  $: running = status === "running";
  $: players = st.players || rt.players || [];
  $: memMb = st.memoryMb || 0;
  $: memPct = active ? Math.min(100, (memMb / Math.max(1, server.memoryMaxMb)) * 100) : 0;
  $: cpuPct = active ? Math.max(0, st.cpuPercent || 0) : 0;
  $: uptime = st.uptimeSecs ?? rt.uptimeSecs ?? 0;
  $: address = `${$meta?.localIp || "127.0.0.1"}:${server.port}`;
  $: recentLogs = ($logs[server.id] || []).slice(-7);
  $: cloudLink = ($cloudOverview.links || []).find((l) => l.serverId === server.id) || null;
  $: cloudRemote = cloudLink ? ($cloudOverview.servers || []).find((s) => s.id === cloudLink.cloudServerId) || null : null;
  $: cloudAcct = $cloudOverview.account;
  $: cloudProg = $cloudProgress[server.id] || (cloudLink ? $cloudProgress[cloudLink.cloudServerId] : null) || null;
  $: cloudLock = cloudRemote?.lock || null;
  $: foreignLock = cloudLock && (!cloudAcct || cloudLock.deviceId !== cloudAcct.deviceId) ? cloudLock : null;
  $: cloudSt = cloudLink ? cloudStateMeta(cloudLink.state) : null;
  $: packSource = importSourceInfo(server.modpack);
  $: if (st !== lastStatRef) {
    lastStatRef = st;
    if (active && st.status) {
      cpuHist = [...cpuHist.slice(-39), Math.min(100, cpuPct)];
      memHist = [...memHist.slice(-39), memPct];
    }
  }

  onMount(() => {
    loadDisk();
    if (($logs[server.id] || []).length === 0) {
      api.getLogs(server.id).then((list) => {
        logs.update((m) => ((m[server.id] || []).length > list.length ? m : { ...m, [server.id]: list }));
      }).catch(() => {});
    }
  });

  async function loadDisk() {
    diskLoading = true;
    try {
      disk = await api.getDiskUsage(server.id);
    } catch {
      disk = null;
    } finally {
      diskLoading = false;
    }
  }

  async function copyAddress() {
    const ok = await copyText(address);
    if (ok) {
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 1600);
    } else toast("Could not copy to clipboard.", "warn");
  }

  async function openFolder() {
    try {
      await api.openServerPath(server.id, "");
    } catch (e) {
      toast(String(e?.message || e), "warn");
    }
  }

  function cloudStateMeta(state) {
    switch (state) {
      case "synced":
        return { label: "Synced", cls: "bg-fable-500/10 text-fable-400", Icon: CheckCircle2 };
      case "uploading":
        return { label: "Uploading…", cls: "bg-sky-400/10 text-sky-300", Icon: Loader2 };
      case "downloading":
        return { label: "Downloading…", cls: "bg-sky-400/10 text-sky-300", Icon: Loader2 };
      case "needs_sync":
        return { label: "Needs sync", cls: "bg-amberx-400/10 text-amberx-400", Icon: AlertTriangle };
      case "conflict":
        return { label: "Conflict", cls: "bg-red-500/10 text-red-300", Icon: ShieldAlert };
      case "checked_out":
        return { label: "Singleplayer checkout", cls: "bg-violet-400/10 text-violet-300", Icon: Gamepad2 };
      default:
        return { label: state || "Unknown", cls: "bg-ink-750 text-slate-400", Icon: Cloud };
    }
  }

  async function publishCloud() {
    if (cloudBusy) return;
    const ok = await askConfirm({
      title: "Publish this server to the cloud?",
      message: `"${server.name}" will be uploaded to your workspace and stays cloud-linked from then on. The world, mods, plugins, configs, jars and libraries are uploaded; logs, caches and local backups are skipped.`,
      confirmText: "Publish to cloud",
    });
    if (!ok) return;
    cloudBusy = "publish";
    try {
      await api.cloudPublishServer(server.id);
      await refreshCloud();
      toast("Published. This server now stays synced with the cloud and requires the hosting lease to start.", "success", "Published to cloud", 7000);
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not publish server", 9000);
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function cloudSyncNow() {
    if (cloudBusy) return;
    cloudBusy = "sync";
    try {
      await api.cloudSyncNow(server.id);
      await refreshCloud();
      toast("This server is up to date with the cloud.", "success", "Sync complete");
    } catch (e) {
      toast(String(e?.message || e), "error", "Cloud sync failed", 9000);
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function resolveCloud(keepMine) {
    if (cloudBusy) return;
    const ok = await askConfirm(
      keepMine
        ? {
            title: "Keep this PC's copy?",
            message: "This PC's files are uploaded as the newest cloud revision and become the shared copy. The previous cloud revision stays in history.",
            confirmText: "Keep this PC's copy",
          }
        : {
            title: "Use the cloud copy?",
            message: "Local changes since the last sync are replaced by the cloud snapshot. A local safety backup is created in Backups first.",
            confirmText: "Use cloud copy",
            danger: true,
          }
    );
    if (!ok) return;
    cloudBusy = keepMine ? "keep" : "cloudcopy";
    try {
      await api.cloudResolveConflict(server.id, keepMine);
      await refreshCloud();
      loadDisk();
      toast(
        keepMine ? "This PC's copy was uploaded as the newest cloud revision." : "Local files now match the cloud copy. A safety backup was saved in Backups.",
        "success",
        "Conflict resolved",
        7000
      );
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not resolve conflict", 9000);
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function unlinkCloud() {
    if (cloudBusy) return;
    const ok = await askConfirm({
      title: "Unlink from cloud?",
      message: "This server stops syncing and becomes a normal local server. Local files are kept, but the cloud copy stays in the workspace until deleted there, and changes from other PCs will no longer arrive. This is destructive for the shared setup.",
      confirmText: "Unlink server",
      danger: true,
    });
    if (!ok) return;
    cloudBusy = "unlink";
    try {
      await api.cloudUnlinkServer(server.id);
      await refreshCloud();
      toast("Server unlinked. It is now a local-only server again.", "info");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not unlink server");
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function toggleCheckoutPanel() {
    showCheckout = !showCheckout;
    if (showCheckout) {
      try {
        savesDirs = await api.cloudDetectSavesDirs();
        if (!selectedSaves && savesDirs.length) selectedSaves = savesDirs[0];
      } catch {
        savesDirs = [];
      }
    }
  }

  async function browseSaves() {
    const picked = await pickDirectory({ title: "Select your Minecraft saves folder", mockPath: savesDirs[0] || "mock://saves" });
    if (picked) {
      selectedSaves = picked;
      if (!savesDirs.includes(picked)) savesDirs = [picked, ...savesDirs];
    }
  }

  async function checkoutCloud() {
    if (cloudBusy) return;
    const dir = (selectedSaves || "").trim();
    if (!dir) {
      toast("Choose or browse to a Minecraft saves folder first.", "warn");
      return;
    }
    cloudBusy = "checkout";
    try {
      await api.cloudCheckoutWorld(server.id, dir);
      await refreshCloud();
      showCheckout = false;
      toast("World copied into your singleplayer saves. The cloud is locked until you check it back in.", "success", "Checked out world", 8000);
    } catch (e) {
      toast(String(e?.message || e), "error", "Checkout failed", 9000);
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function checkinCloud() {
    if (cloudBusy) return;
    const ok = await askConfirm({
      title: "Upload singleplayer world changes?",
      message: "Your singleplayer save is uploaded as a new cloud revision and copied back into the server folder. The cloud unlocks and other devices can pull the new world on their next start or sync.",
      confirmText: "Upload world changes",
    });
    if (!ok) return;
    cloudBusy = "checkin";
    try {
      await api.cloudCheckinWorld(server.id);
      await refreshCloud();
      loadDisk();
      toast("World checked in. The cloud and local server folder now have your singleplayer changes.", "success", "Check-in complete", 8000);
    } catch (e) {
      toast(String(e?.message || e), "error", "Check-in failed", 9000);
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function cancelCheckoutCloud() {
    if (cloudBusy) return;
    const ok = await askConfirm({
      title: "Cancel singleplayer checkout?",
      message: "The cloud lock is released and singleplayer changes in the copied save are NOT uploaded. The copied save stays in your saves folder.",
      confirmText: "Cancel checkout",
      danger: true,
    });
    if (!ok) return;
    cloudBusy = "cancel";
    try {
      await api.cloudCancelCheckout(server.id);
      await refreshCloud();
      toast("Checkout cancelled; the cloud is unlocked.", "info");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not cancel checkout");
      await refreshCloud();
    } finally {
      cloudBusy = "";
    }
  }

  async function backupNow() {
    if (backupBusy) return;
    backupBusy = true;
    try {
      const info = await api.createBackup(server.id, null);
      toast(`${info.name} · ${formatBytes(info.size)}`, "success", "Backup created");
      loadDisk();
    } catch (e) {
      toast(String(e?.message || e), "error", "Backup failed", 7000);
    } finally {
      backupBusy = false;
    }
  }

  async function playerAction(p, action) {
    if (action === "ban") {
      const ok = await askConfirm({ title: `Ban ${p}?`, message: `${p} will be banned from ${server.name}. You can pardon them later from the Players tab.`, confirmText: "Ban player", danger: true });
      if (!ok) return;
    }
    commandBusy = `${action}:${p}`;
    try {
      const cmd = action === "op" ? `op ${p}` : action === "deop" ? `deop ${p}` : action === "kick" ? `kick ${p}` : `ban ${p}`;
      await api.sendCommand(server.id, cmd);
      toast(`/${cmd} sent to the server.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error");
    } finally {
      commandBusy = null;
    }
  }

  function go(tab) {
    navigate({ name: "server", serverId: server.id, tab });
  }

  function previewClass(entry) {
    if (entry.stream === "command") return "text-fable-300";
    const line = entry.line || "";
    if (/\b(ERROR|SEVERE|FATAL)\b/.test(line) || /Exception|Caused by:/.test(line)) return "text-red-400";
    if (/\bWARN(ING)?\b/.test(line)) return "text-amberx-300";
    if (line.includes(" joined the game")) return "text-fable-300";
    if (line.includes(" left the game")) return "text-slate-500";
    if (line.includes("Done (")) return "text-fable-300";
    return "text-slate-400";
  }

  const DISK_COLORS = ["#45d87c", "#38bdf8", "#c084fc", "#f6c453", "#fb923c", "#64748b", "#f472b6", "#94a3b8"];
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1440px] space-y-5 p-5">
    <div class="grid gap-5 xl:grid-cols-[1.55fr_1fr]">
      <!-- LEFT COLUMN -->
      <div class="space-y-5">
        <!-- Performance -->
        <div class="card p-5">
          <div class="mb-4 flex items-center justify-between">
            <div class="flex items-center gap-2">
              <Activity size={16} class="text-fable-400" />
              <h2 class="panel-title">Performance</h2>
              {#if running}<span class="badge bg-fable-500/10 text-fable-400">Live · every 2.5s</span>{:else}<span class="badge bg-ink-700 text-slate-500">{status === "starting" ? "Starting" : "Idle"}</span>{/if}
            </div>
            <span class="text-[11px] text-slate-500">Uptime <span class="text-slate-300">{active ? formatUptime(uptime) : "—"}</span></span>
          </div>
          <div class="grid gap-5 sm:grid-cols-2">
            <div>
              <div class="flex items-end justify-between">
                <div>
                  <div class="flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-slate-500"><Cpu size={12} /> Processor</div>
                  <div class="mt-1 flex items-baseline gap-1"><span class="text-2xl font-bold text-white">{active ? cpuPct.toFixed(1) : "0.0"}</span><span class="text-sm text-slate-500">%</span></div>
                </div>
                <span class="text-[11px] text-slate-600">process CPU</span>
              </div>
              <div class="mt-3"><Sparkline values={cpuHist.length ? cpuHist : [0]} color="#45d87c" height={56} max={Math.max(10, ...cpuHist) * 1.1} /></div>
              <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-ink-700"><div class="h-full rounded-full bg-fable-400 transition-all duration-500" style="width:{active ? Math.max(2, Math.min(100, cpuPct)) : 0}%"></div></div>
            </div>
            <div>
              <div class="flex items-end justify-between">
                <div>
                  <div class="flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-slate-500"><MemoryStick size={12} /> Memory</div>
                  <div class="mt-1 flex items-baseline gap-1"><span class="text-2xl font-bold text-white">{active ? memMb.toFixed(0) : "0"}</span><span class="text-sm text-slate-500">/ {server.memoryMaxMb} MB</span></div>
                </div>
                <span class="text-[11px] text-slate-600">{memPct.toFixed(0)}% of heap</span>
              </div>
              <div class="mt-3"><Sparkline values={memHist.length ? memHist : [0]} color="#38bdf8" height={56} max={100} /></div>
              <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-ink-700"><div class="h-full rounded-full bg-sky-400 transition-all duration-500" style="width:{active ? Math.max(2, memPct) : 0}%"></div></div>
            </div>
          </div>
          <div class="mt-4 grid grid-cols-2 gap-3 border-t border-ink-700/60 pt-3.5 sm:grid-cols-4">
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Players</div><div class="mt-0.5 text-sm font-semibold text-slate-200">{players.length} <span class="text-xs font-normal text-slate-600">online</span></div></div>
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Heap min</div><div class="mt-0.5 text-sm font-semibold text-slate-200">{server.memoryMinMb} MB</div></div>
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Java</div><div class="mt-0.5 truncate text-sm font-semibold text-slate-200" title={server.javaPath}>{server.javaMajor ? `Java ${server.javaMajor}` : server.javaPath}</div></div>
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">PID</div><div class="mt-0.5 font-mono text-sm font-semibold text-slate-200">{active && rt.pid ? rt.pid : "—"}</div></div>
          </div>
        </div>

        <!-- Console preview -->
        <div class="card overflow-hidden">
          <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
            <div class="flex items-center gap-2"><Terminal size={15} class="text-fable-400" /><h2 class="panel-title">Console</h2></div>
            <button class="btn btn-ghost btn-sm" on:click={() => go("console")}>Open console <ChevronRight size={13} /></button>
          </div>
          <button class="block w-full bg-[#07090c] px-5 py-3.5 text-left font-mono text-[11.5px] leading-[1.7] transition-colors hover:bg-[#090c11]" on:click={() => go("console")}>
            {#if recentLogs.length === 0}
              <div class="py-5 text-center font-sans text-xs text-slate-600">{running ? "No output yet." : "Start the server to see live output here."}</div>
            {:else}
              {#each recentLogs as entry, i (i + "-" + (entry.line || "").slice(0, 16))}
                <div class="truncate {previewClass(entry)}">{entry.line}</div>
              {/each}
            {/if}
          </button>
        </div>

        <!-- Disk usage -->
        <div class="card p-5">
          <div class="mb-4 flex items-center justify-between">
            <div class="flex items-center gap-2"><HardDrive size={15} class="text-violet-400" /><h2 class="panel-title">Disk usage</h2></div>
            <div class="flex items-center gap-2">
              {#if disk}<span class="text-lg font-bold text-white">{formatBytes(disk.totalBytes)}</span>{/if}
              <button class="btn-icon" on:click={loadDisk} title="Recalculate disk usage"><RefreshCw size={14} class={diskLoading ? "animate-spin" : ""} /></button>
            </div>
          </div>
          {#if diskLoading && !disk}
            <div class="space-y-2.5"><div class="h-3 w-full skeleton"></div><div class="h-3 w-4/5 skeleton"></div><div class="h-3 w-2/3 skeleton"></div></div>
          {:else if !disk || disk.totalBytes === 0}
            <p class="text-xs text-slate-500">No files measured yet.</p>
          {:else}
            <div class="mb-4 flex h-2.5 w-full overflow-hidden rounded-full bg-ink-700">
              {#each disk.breakdown.slice(0, 8) as d, i}
                <div class="h-full transition-all" style="width:{Math.max(0.7, (d.bytes / disk.totalBytes) * 100)}%; background:{DISK_COLORS[i % DISK_COLORS.length]}" title="{d.name}: {formatBytes(d.bytes)}"></div>
              {/each}
            </div>
            <div class="grid grid-cols-2 gap-x-5 gap-y-2 sm:grid-cols-3">
              {#each disk.breakdown.slice(0, 6) as d, i}
                <div class="flex items-center justify-between gap-2 text-xs">
                  <span class="flex min-w-0 items-center gap-1.5 text-slate-400"><span class="h-2 w-2 shrink-0 rounded-sm" style="background:{DISK_COLORS[i % DISK_COLORS.length]}"></span><span class="truncate">{d.name}</span></span>
                  <span class="shrink-0 font-mono text-[11px] text-slate-500">{formatBytes(d.bytes)}</span>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      </div>

      <!-- RIGHT COLUMN -->
      <div class="space-y-5">
        <!-- Connection -->
        <div class="card relative overflow-hidden p-5">
          <div class="pointer-events-none absolute -right-10 -top-10 h-36 w-36 rounded-full bg-fable-500/10 blur-2xl"></div>
          <div class="relative">
            <div class="mb-3 flex items-center justify-between">
              <div class="flex items-center gap-2"><Globe size={15} class="text-fable-400" /><h2 class="panel-title">Connection</h2></div>
              <span class="badge {running ? 'bg-fable-500/10 text-fable-400' : 'bg-ink-700 text-slate-500'}">{running ? "Online" : "Offline"}</span>
            </div>
            <div class="flex items-center justify-between gap-3 rounded-xl border border-ink-700 bg-ink-900/70 px-3.5 py-3">
              <div class="min-w-0">
                <div class="text-[10.5px] uppercase tracking-wider text-slate-600">Server address</div>
                <div class="mt-0.5 truncate font-mono text-base font-semibold text-white">{address}</div>
              </div>
              <button class="btn btn-secondary btn-sm shrink-0" on:click={copyAddress}>{#if copied}<Check size={13} class="text-fable-400" /> Copied{:else}<Copy size={13} /> Copy{/if}</button>
            </div>
            <div class="mt-2 flex items-center justify-between gap-2 text-[11.5px] text-slate-500">
              <span>Local IP <span class="font-mono text-slate-400">{$meta?.localIp || "127.0.0.1"}</span> · Port <span class="font-mono text-slate-400">{server.port}</span></span>
              <button class="inline-flex items-center gap-1 text-slate-400 transition-colors hover:text-white" on:click={openFolder}><FolderOpen size={12} /> Open folder</button>
            </div>
            {#if isProxy(server.loader)}
              <p class="mt-3 rounded-lg border border-sky-400/20 bg-sky-400/5 px-3 py-2 text-[11px] leading-relaxed text-sky-300">Proxy listeners and backend servers are configured in the proxy config files (Files tab).</p>
            {/if}
          </div>
        </div>

        <!-- Cloud sync -->
        <div class="card relative overflow-hidden p-5" id="cloud-card">
          <div class="pointer-events-none absolute -right-12 -top-12 h-32 w-32 rounded-full bg-sky-400/10 blur-2xl"></div>
          <div class="relative">
            <div class="mb-3 flex items-center justify-between gap-2">
              <div class="flex items-center gap-2"><Cloud size={15} class="text-sky-300" /><h2 class="panel-title">Cloud sync</h2></div>
              {#if cloudLink}
                <span class="badge {cloudSt.cls}">
                  {#if cloudLink.state === "uploading" || cloudLink.state === "downloading"}<Loader2 size={10} class="animate-spin" />{:else}<svelte:component this={cloudSt.Icon} size={10} />{/if}
                  {cloudSt.label}
                </span>
              {:else}
                <span class="badge bg-ink-750 text-slate-500"><Lock size={10} /> Local only</span>
              {/if}
            </div>

            {#if !cloudLink}
              <p class="text-xs leading-relaxed text-slate-500">
                {#if cloudAcct}
                  Share this server with your friend. Publishing uploads the full portable server once; every PC that downloads it stays forced-synced with the cloud.
                {:else}
                  Not connected to a workspace yet. Set up Fable Cloud to share servers, hand off hosting and sync worlds between PCs.
                {/if}
              </p>
              {#if cloudAcct}
                <button class="btn btn-primary btn-sm mt-3 w-full" disabled={cloudBusy === "publish"} on:click={publishCloud}>
                  {#if cloudBusy === "publish"}<Loader2 size={13} class="animate-spin" /> Uploading to cloud…{:else}<CloudUpload size={13} /> Publish to cloud{/if}
                </button>
              {:else}
                <button class="btn btn-secondary btn-sm mt-3 w-full" on:click={() => navigate({ name: "cloud" })}><Cloud size={13} /> Set up Cloud sync <ArrowRight size={13} /></button>
              {/if}
            {:else}
              <div class="space-y-2.5 text-[11.5px]">
                <div class="flex items-center justify-between gap-2 rounded-lg border border-ink-700/70 bg-ink-900/40 px-3 py-2">
                  <div class="min-w-0">
                    <div class="text-[10px] uppercase tracking-wider text-slate-600">Cloud server</div>
                    <div class="truncate font-medium text-slate-200">{cloudLink.cloudName}</div>
                  </div>
                  <div class="shrink-0 text-right">
                    <div class="text-[10px] uppercase tracking-wider text-slate-600">Revision</div>
                    <div class="font-mono text-xs font-semibold text-slate-200">rev {cloudLink.baseRevision}{#if cloudRemote && cloudRemote.headRevision > cloudLink.baseRevision}<span class="text-amberx-400"> → {cloudRemote.headRevision}</span>{/if}</div>
                  </div>
                </div>
                <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 px-0.5 text-[11px] text-slate-500">
                  <span>Last sync: <span class="text-slate-400">{cloudLink.lastSyncAt ? formatDate(cloudLink.lastSyncAt) : "Never"}</span></span>
                  {#if cloudRemote}<span>Cloud updated {formatDate(new Date(cloudRemote.updatedAt * 1000).toISOString())}</span>{/if}
                </div>

                {#if foreignLock}
                  <div class="flex items-start gap-2 rounded-lg border border-amberx-400/25 bg-amberx-400/[0.045] px-3 py-2 text-amberx-400">
                    <Lock size={13} class="mt-0.5 shrink-0" />
                    <span>{foreignLock.mode === "edit" ? "Checked out for singleplayer" : "Hosted"} by <span class="font-semibold">{foreignLock.deviceName}</span>. You can't start or change it until they finish and release the cloud lock.</span>
                  </div>
                {/if}

                {#if cloudProg && cloudProg.phase !== "done"}
                  <div class="rounded-lg border border-sky-400/20 bg-sky-400/[0.04] px-3 py-2">
                    <div class="flex items-center gap-2 text-[11px] text-sky-300"><Loader2 size={12} class="shrink-0 animate-spin" /><span class="truncate">{cloudProg.message || cloudProg.phase}</span></div>
                    <div class="mt-1.5 h-1.5 overflow-hidden rounded-full bg-ink-700">
                      <div class="h-full rounded-full bg-sky-400 transition-all duration-200" style="width:{Math.min(100, Math.max(4, cloudProg.bytesTotal ? (cloudProg.bytesDone / cloudProg.bytesTotal) * 100 : cloudProg.total ? (cloudProg.done / cloudProg.total) * 100 : 15))}%"></div>
                    </div>
                    {#if cloudProg.bytesTotal > 0}<div class="mt-1 text-right font-mono text-[10px] text-slate-500">{formatBytes(cloudProg.bytesDone)} / {formatBytes(cloudProg.bytesTotal)}</div>{/if}
                  </div>
                {/if}

                {#if cloudLink.state === "conflict"}
                  <div class="rounded-xl border border-red-500/25 bg-red-500/[0.04] px-3 py-3">
                    <div class="flex items-start gap-2 text-xs leading-relaxed text-red-200">
                      <ShieldAlert size={14} class="mt-0.5 shrink-0" />
                      <span>This server changed on this PC <span class="font-semibold">and</span> in the cloud. Starting is blocked until you choose which copy wins — nothing is overwritten silently.</span>
                    </div>
                    <div class="mt-2.5 grid gap-2 sm:grid-cols-2">
                      <button class="btn btn-secondary btn-sm" disabled={!!cloudBusy} on:click={() => resolveCloud(true)}>
                        {#if cloudBusy === "keep"}<Loader2 size={13} class="animate-spin" /> Uploading…{:else}<CloudUpload size={13} /> Keep this PC's copy{/if}
                      </button>
                      <button class="btn btn-secondary btn-sm !text-slate-300" disabled={!!cloudBusy} on:click={() => resolveCloud(false)}>
                        {#if cloudBusy === "cloudcopy"}<Loader2 size={13} class="animate-spin" /> Downloading…{:else}<CloudDownload size={13} /> Use cloud copy{/if}
                      </button>
                    </div>
                    <p class="mt-1.5 text-[10.5px] leading-relaxed text-slate-500">Using the cloud copy makes a local safety backup first. Keeping this PC's copy uploads it as the newest cloud revision.</p>
                  </div>
                {:else if cloudLink.checkoutPath}
                  <div class="rounded-xl border border-violet-400/25 bg-violet-400/[0.045] px-3 py-3">
                    <div class="flex items-start gap-2 text-xs leading-relaxed text-violet-200">
                      <Gamepad2 size={14} class="mt-0.5 shrink-0" />
                      <div class="min-w-0">
                        <div class="font-semibold">Singleplayer checkout active</div>
                        <div class="mt-0.5 break-all font-mono text-[10.5px] text-slate-400">{cloudLink.checkoutPath}</div>
                        <div class="mt-1 text-[11px] text-slate-500">Play in singleplayer, then upload the world changes. The cloud stays locked to this PC until you check in or cancel.</div>
                      </div>
                    </div>
                    {#if cloudLink.lastError}
                      <div class="mt-2 flex items-start gap-1.5 text-[11px] leading-relaxed text-amberx-400"><AlertTriangle size={12} class="mt-0.5 shrink-0" /><span>{cloudLink.lastError}</span></div>
                    {/if}
                    <div class="mt-2.5 flex flex-wrap gap-2">
                      <button class="btn btn-primary btn-sm flex-1" disabled={!!cloudBusy || cloudLink.state === "uploading"} on:click={checkinCloud}>
                        {#if cloudBusy === "checkin" || cloudLink.state === "uploading"}<Loader2 size={13} class="animate-spin" /> Checking in…{:else}<CloudUpload size={13} /> Upload world changes{/if}
                      </button>
                      <button class="btn btn-secondary btn-sm" disabled={!!cloudBusy} on:click={cancelCheckoutCloud}><XCircle size={13} /> Cancel</button>
                    </div>
                  </div>
                {:else}
                  {#if cloudLink.lastError}
                    <div class="flex items-start gap-2 rounded-lg border border-amberx-400/25 bg-amberx-400/[0.045] px-3 py-2 text-[11px] leading-relaxed text-amberx-400">
                      <AlertTriangle size={13} class="mt-0.5 shrink-0" />
                      <div class="min-w-0 flex-1">
                        <div class="font-semibold">Sync didn't finish</div>
                        <div class="mt-0.5 break-words">{cloudLink.lastError}</div>
                      </div>
                    </div>
                  {/if}
                  <div class="flex flex-wrap gap-2">
                    <button class="btn btn-secondary btn-sm flex-1" disabled={!!cloudBusy || active} on:click={cloudSyncNow} title={active ? "Stop the server to upload changes manually; it also syncs automatically every few minutes and on stop" : "Pull and push changes now"}>
                      {#if cloudBusy === "sync" || cloudLink.state === "uploading" || cloudLink.state === "downloading"}<Loader2 size={13} class="animate-spin" /> Syncing…{:else}<RefreshCw size={13} /> Sync now{/if}
                    </button>
                    <button class="btn btn-secondary btn-sm flex-1" disabled={!!cloudBusy || active} on:click={toggleCheckoutPanel} title={active ? "Stop the server before checking out the world" : "Copy the world into a Minecraft saves folder for singleplayer"}>
                      <Gamepad2 size={13} /> Check out world
                    </button>
                  </div>
                  {#if active}
                    <p class="text-[10.5px] leading-relaxed text-slate-600">While running, this server holds the cloud hosting lease and auto-uploads changes every ~5 minutes and when it stops.</p>
                  {/if}
                  {#if showCheckout && !active}
                    <div class="rounded-xl border border-ink-700/70 bg-ink-900/50 px-3 py-3">
                      <label class="label" for="overview-saves">Minecraft saves folder</label>
                      <div class="flex gap-1.5">
                        <select id="overview-saves" class="input min-w-0 flex-1 text-[11px]" bind:value={selectedSaves}>
                          {#if savesDirs.length === 0}<option value="">No saves folder detected — browse…</option>{/if}
                          {#each savesDirs as dir (dir)}<option value={dir}>{dir}</option>{/each}
                        </select>
                        <button class="btn btn-secondary btn-sm shrink-0" on:click={browseSaves} title="Browse for a saves folder"><FolderOpen size={13} /></button>
                      </div>
                      <p class="mt-1.5 text-[10.5px] leading-relaxed text-slate-600">The world (<span class="font-mono text-slate-500">world</span>) is copied to <span class="font-mono text-slate-500">&lt;saves folder&gt;/{server.name}</span>. Only the main world folder is copied; Paper-style Nether/End folders stay on the server.</p>
                      <button class="btn btn-primary btn-sm mt-2 w-full" disabled={!!cloudBusy} on:click={checkoutCloud}>
                        {#if cloudBusy === "checkout"}<Loader2 size={13} class="animate-spin" /> Copying world…{:else}<Download size={13} /> Copy world to saves folder{/if}
                      </button>
                    </div>
                  {/if}
                  <div class="flex items-center justify-between gap-2 border-t border-ink-700/60 pt-2.5 text-[10.5px] text-slate-600">
                    <button class="inline-flex items-center gap-1 text-slate-500 transition-colors hover:text-red-300" disabled={!!cloudBusy || active} on:click={unlinkCloud} title={active ? "Stop the server before unlinking" : "Destructive: make this server local-only again"}>
                      {#if cloudBusy === "unlink"}<Loader2 size={11} class="animate-spin" />{:else}<Unlink size={11} />{/if} Unlink from cloud
                    </button>
                    <button class="inline-flex items-center gap-1 text-slate-500 transition-colors hover:text-sky-300" on:click={() => navigate({ name: "cloud" })}>Cloud sync page <ArrowRight size={11} /></button>
                  </div>
                {/if}
              </div>
              <p class="mt-2.5 text-[10.5px] leading-relaxed text-slate-600">
                Starting this server requires internet, the hosting lease and the newest cloud revision. Changes upload when you stop it (and every ~5 minutes while hosting).
              </p>
            {/if}
          </div>
        </div>

        <!-- Server details -->
        <div class="card p-5">
          <div class="mb-3 flex items-center gap-2"><ServerIcon size={15} class="text-slate-400" /><h2 class="panel-title">Server details</h2></div>
          <dl class="space-y-2.5 text-xs">
            <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Software</dt><dd class="flex items-center gap-1.5 text-right font-medium text-slate-200"><LoaderBadge loader={server.loader} size="sm" /> {loaderName(server.loader)}</dd></div>
            <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Minecraft</dt><dd class="font-medium text-slate-200">{server.mcVersion}</dd></div>
            {#if server.loaderVersion}<div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Loader / build</dt><dd class="max-w-[200px] truncate text-right font-mono text-[11.5px] text-slate-300" title={server.loaderVersion}>{server.loaderVersion}</dd></div>{/if}
            <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Java runtime</dt><dd class="max-w-[210px] truncate text-right font-medium text-slate-200" title={server.javaPath}>{server.javaMajor ? `Java ${server.javaMajor}` : "Custom"} <span class="font-normal text-slate-500">· {server.javaPath.split(/[\\/]/).pop()}</span></dd></div>
            <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Memory</dt><dd class="font-medium text-slate-200">{server.memoryMinMb}–{server.memoryMaxMb} MB</dd></div>
            {#if server.modpack}
              <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">{packSource.isLauncher ? "Imported from" : "Modpack"}</dt><dd class="max-w-[220px] text-right"><span class="inline-flex items-center gap-1.5 font-medium text-slate-200">{#if server.modpack.iconUrl}<img src={server.modpack.iconUrl} alt="" class="h-4 w-4 rounded object-cover" />{/if}<span class="truncate">{server.modpack.title}</span></span>{#if server.modpack.versionNumber}<div class="mt-0.5 font-mono text-[10.5px] text-slate-500">{packSource.isLauncher ? packSource.label : server.modpack.versionNumber}</div>{/if}</dd></div>
            {/if}
            <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Created</dt><dd class="text-slate-300">{formatDate(server.createdAt, false)}</dd></div>
            <div class="flex items-start justify-between gap-3"><dt class="text-slate-500">Last started</dt><dd class="text-slate-300">{server.lastStartedAt ? formatDate(server.lastStartedAt) : "Never"}</dd></div>
            <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
              <dt class="text-slate-500">Launch behaviour</dt>
              <dd class="flex flex-wrap justify-end gap-1.5">
                <span class="badge {server.autoStart ? 'bg-fable-500/10 text-fable-400' : 'bg-ink-750 text-slate-500'}">Auto-start {server.autoStart ? "on" : "off"}</span>
                <span class="badge {server.autoRestart ? 'bg-fable-500/10 text-fable-400' : 'bg-ink-750 text-slate-500'}">Crash restart {server.autoRestart ? "on" : "off"}</span>
              </dd>
            </div>
          </dl>
        </div>

        <!-- Players online -->
        <div class="card p-5">
          <div class="mb-3 flex items-center justify-between">
            <div class="flex items-center gap-2"><Users size={15} class="text-sky-400" /><h2 class="panel-title">Players online</h2><span class="badge bg-ink-750 text-slate-400">{players.length}</span></div>
            <button class="text-[11px] font-medium text-fable-400 hover:text-fable-300" on:click={() => go("players")}>Manage <ChevronRight size={11} class="inline" /></button>
          </div>
          {#if players.length === 0}
            <p class="rounded-lg border border-dashed border-ink-700 px-3 py-4 text-center text-xs text-slate-500">{running ? "No players online right now. Share your address to invite friends!" : "Players will appear here when the server is running."}</p>
          {:else}
            <div class="space-y-1.5">
              {#each players as p (p)}
                <div class="flex items-center justify-between gap-2 rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-1.5">
                  <div class="flex min-w-0 items-center gap-2">
                    <div class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md bg-sky-400/10 text-[10px] font-bold text-sky-300 ring-1 ring-sky-400/20">{p.slice(0, 2).toUpperCase()}</div>
                    <span class="truncate text-xs font-medium text-slate-200">{p}</span>
                  </div>
                  <div class="flex shrink-0 items-center gap-0.5">
                    {#if commandBusy === `op:${p}` || commandBusy === `kick:${p}` || commandBusy === `ban:${p}`}
                      <Loader2 size={13} class="animate-spin text-slate-500" />
                    {:else}
                      <button class="btn-icon !h-6 !w-6" title="Make operator" on:click={() => playerAction(p, "op")}><Shield size={12} /></button>
                      <button class="btn-icon !h-6 !w-6" title="Kick player" on:click={() => playerAction(p, "kick")}><UserX size={12} /></button>
                      <button class="btn-icon !h-6 !w-6 hover:!bg-red-500/10 hover:!text-red-400" title="Ban player" on:click={() => playerAction(p, "ban")}><Ban size={12} /></button>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <!-- Quick actions -->
        <div class="card p-5">
          <h2 class="panel-title mb-3">Quick actions</h2>
          <div class="grid grid-cols-2 gap-2">
            <button class="flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-800/50 px-3 py-2.5 text-left text-xs font-medium text-slate-300 transition-colors hover:border-ink-500 hover:bg-ink-800 hover:text-white" on:click={backupNow} disabled={backupBusy}>
              {#if backupBusy}<Loader2 size={15} class="animate-spin text-violet-400" />{:else}<Archive size={15} class="text-violet-400" />{/if} {backupBusy ? "Backing up…" : "Backup now"}
            </button>
            <button class="flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-800/50 px-3 py-2.5 text-left text-xs font-medium text-slate-300 transition-colors hover:border-ink-500 hover:bg-ink-800 hover:text-white" on:click={() => go("content")}>
              <Boxes size={15} class="text-fable-400" /> Mods &amp; plugins
            </button>
            <button class="flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-800/50 px-3 py-2.5 text-left text-xs font-medium text-slate-300 transition-colors hover:border-ink-500 hover:bg-ink-800 hover:text-white" on:click={() => go("properties")}>
              <SlidersHorizontal size={15} class="text-amberx-400" /> Server properties
            </button>
            <button class="flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-800/50 px-3 py-2.5 text-left text-xs font-medium text-slate-300 transition-colors hover:border-ink-500 hover:bg-ink-800 hover:text-white" on:click={() => go("automation")}>
              <CalendarClock size={15} class="text-sky-400" /> Scheduled tasks
            </button>
          </div>
          {#if running}
            <div class="mt-3 flex flex-wrap gap-1.5 border-t border-ink-700/60 pt-3">
              <button class="chip transition-colors hover:border-fable-500/40 hover:text-fable-300" on:click={() => api.sendCommand(server.id, "save-all").catch((e) => toast(String(e?.message || e), "error"))}>Save world</button>
              <button class="chip transition-colors hover:border-fable-500/40 hover:text-fable-300" on:click={() => api.sendCommand(server.id, "list").catch((e) => toast(String(e?.message || e), "error"))}>List players</button>
              <button class="chip transition-colors hover:border-fable-500/40 hover:text-fable-300" on:click={() => go("console")}>Send command…</button>
            </div>
          {/if}
        </div>
      </div>
    </div>
  </div>
</div>
