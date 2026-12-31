<script>
  import { onMount } from "svelte";
  import {
    Archive, Plus, Loader2, RotateCcw, Download, Trash2, HardDrive, Clock, ShieldCheck,
    Info, AlertTriangle, RefreshCw, FolderOpen, FileArchive,
  } from "lucide-svelte";
  import { api, pickSavePath } from "../../lib/api.js";
  import { runtimes, toast, askConfirm, formatBytes, formatDate } from "../../lib/stores.js";

  export let server;

  let backups = [];
  let loading = true;
  let loadError = "";
  let busyBackup = false;
  let busyId = null; // restore / delete / export in progress
  let lastCreated = null;

  $: rt = $runtimes[server.id] || { status: "stopped" };
  $: active = ["starting", "running", "stopping", "restarting"].includes(rt.status || "stopped");
  $: totalSize = backups.reduce((sum, b) => sum + (b.size || 0), 0);
  $: latest = backups[0] || null;

  onMount(() => {
    load();
  });

  async function load(silent = false) {
    if (!silent) loading = backups.length === 0;
    loadError = "";
    try {
      backups = await api.listBackups(server.id);
    } catch (e) {
      loadError = String(e?.message || e);
    } finally {
      loading = false;
    }
  }

  async function createBackup() {
    if (busyBackup) return;
    busyBackup = true;
    try {
      const info = await api.createBackup(server.id, null);
      lastCreated = info.id;
      toast(`${info.name} · ${formatBytes(info.size)} · ${info.entries} files`, "success", "Backup created");
      await load(true);
    } catch (e) {
      toast(String(e?.message || e), "error", "Backup failed", 8000);
    } finally {
      busyBackup = false;
    }
  }

  async function restoreBackup(b) {
    if (active) {
      toast("Stop the server before restoring a backup.", "warn");
      return;
    }
    const ok = await askConfirm({
      title: `Restore “${b.name}”?`,
      message: "Files from this backup will overwrite the matching files in your server folder (worlds, configs, mods, plugins…).\n\nFable will first create a safety backup of the current files, so you can undo this restore.",
      confirmText: "Create safety backup & restore",
      danger: true,
    });
    if (!ok) return;
    busyId = b.id;
    let safetyName = null;
    try {
      try {
        const safety = await api.createBackup(server.id, `Before restoring ${b.name}`);
        safetyName = safety.name;
      } catch {
        // Nothing to back up or safety backup failed; continue with the restore.
      }
      await api.restoreBackup(server.id, b.id);
      toast(`Restored ${b.name}.${safetyName ? ` A safety backup (${safetyName}) was created first.` : ""} Start the server to use the restored files.`, "success", "Backup restored", 8000);
      await load(true);
    } catch (e) {
      toast(String(e?.message || e), "error", "Restore failed", 8000);
    } finally {
      busyId = null;
    }
  }

  async function exportBackup(b) {
    try {
      const dest = await pickSavePath({ defaultPath: b.filename || `${b.id}.zip`, title: "Export backup", filters: [{ name: "Zip archive", extensions: ["zip"] }] });
      if (!dest) return;
      busyId = b.id;
      await api.copyBackupOut(server.id, b.id, dest);
      toast(`${b.name} was exported.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not export backup");
    } finally {
      busyId = null;
    }
  }

  async function deleteBackup(b) {
    const ok = await askConfirm({
      title: `Delete “${b.name}”?`,
      message: "The backup archive will be permanently deleted from disk. This cannot be undone.",
      confirmText: "Delete backup",
      danger: true,
    });
    if (!ok) return;
    busyId = b.id;
    try {
      await api.deleteBackup(server.id, b.id);
      backups = backups.filter((x) => x.id !== b.id);
      toast("Backup deleted.", "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not delete backup");
    } finally {
      busyId = null;
    }
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1200px] px-5 py-5">
    <!-- Header -->
    <div class="mb-5 flex flex-wrap items-end justify-between gap-4">
      <div>
        <div class="mb-1 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-violet-300"><Archive size={13} /> Backups</div>
        <h2 class="text-xl font-bold tracking-tight text-white">World &amp; config snapshots</h2>
        <p class="mt-1 max-w-2xl text-[13px] text-slate-500">Create complete zip archives of your worlds, mods, plugins and configs. Restores automatically take a safety backup first.</p>
      </div>
      <div class="flex items-center gap-2">
        <button class="btn-icon" on:click={() => load(true)} title="Refresh backup list" disabled={loading}><RefreshCw size={15} class={loading ? "animate-spin" : ""} /></button>
        <button class="btn btn-primary" disabled={busyBackup} on:click={createBackup}>
          {#if busyBackup}<Loader2 size={15} class="animate-spin" />{:else}<Plus size={16} />{/if}
          {busyBackup ? "Creating backup…" : "Backup now"}
        </button>
      </div>
    </div>

    <!-- Stats -->
    <div class="mb-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
      <div class="card flex items-center gap-3 p-3.5">
        <div class="icon-box !h-9 !w-9 text-violet-300"><FileArchive size={16} /></div>
        <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Backups</div><div class="text-lg font-bold text-white">{backups.length}</div></div>
      </div>
      <div class="card flex items-center gap-3 p-3.5">
        <div class="icon-box !h-9 !w-9 text-sky-300"><HardDrive size={16} /></div>
        <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Disk used</div><div class="text-lg font-bold text-white">{formatBytes(totalSize)}</div></div>
      </div>
      <div class="card flex items-center gap-3 p-3.5 sm:col-span-2">
        <div class="icon-box !h-9 !w-9 text-fable-400"><Clock size={16} /></div>
        <div class="min-w-0"><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Latest backup</div><div class="truncate text-sm font-semibold text-white">{latest ? `${latest.name} · ${formatDate(latest.createdAt)}` : "No backups yet"}</div></div>
      </div>
    </div>

    {#if active}
      <div class="mb-4 flex items-start gap-2.5 rounded-xl border border-amberx-400/20 bg-amberx-400/5 px-3.5 py-2.5 text-xs leading-relaxed text-amberx-400">
        <Info size={14} class="mt-0.5 shrink-0" />
        <span>The server is running. New backups automatically pause world saving, flush chunks to disk, take the snapshot and resume saving. Restoring is only available while the server is stopped.</span>
      </div>
    {/if}

    {#if busyBackup}
      <div class="mb-4 flex items-center gap-3 rounded-xl border border-violet-400/25 bg-violet-400/5 px-4 py-3 text-xs text-violet-200">
        <Loader2 size={15} class="animate-spin text-violet-300" />
        <span>Creating backup archive… large worlds can take a moment. You can keep using other tabs while this finishes.</span>
      </div>
    {/if}

    {#if loading}
      <div class="card divide-y divide-ink-700/60 overflow-hidden">
        {#each Array(3) as _}<div class="flex items-center gap-4 p-4"><div class="h-10 w-10 skeleton"></div><div class="flex-1 space-y-2"><div class="h-4 w-1/4 skeleton"></div><div class="h-3 w-1/2 skeleton"></div></div><div class="h-8 w-20 skeleton"></div></div>{/each}
      </div>
    {:else if loadError}
      <div class="card flex flex-col items-center px-6 py-12 text-center">
        <AlertTriangle size={22} class="mb-2 text-red-400" />
        <p class="text-sm font-medium text-slate-200">Could not load backups</p>
        <p class="mt-1 text-xs text-slate-500">{loadError}</p>
        <button class="btn btn-secondary btn-sm mt-3" on:click={() => load()}><RefreshCw size={13} /> Retry</button>
      </div>
    {:else if backups.length === 0}
      <div class="card flex flex-col items-center px-6 py-14 text-center">
        <div class="mb-4 flex h-14 w-14 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-violet-300"><Archive size={26} /></div>
        <h3 class="text-base font-semibold text-white">No backups yet</h3>
        <p class="mt-1.5 max-w-md text-[13px] leading-relaxed text-slate-500">Back up your server before installing big modpacks, changing world settings or updating plugins. Fable archives everything important into a single zip file.</p>
        <button class="btn btn-primary mt-5" disabled={busyBackup} on:click={createBackup}>
          {#if busyBackup}<Loader2 size={15} class="animate-spin" />{:else}<Plus size={16} />{/if} Create your first backup
        </button>
        <div class="mt-6 grid max-w-lg grid-cols-2 gap-x-5 gap-y-1.5 text-left text-[11.5px] text-slate-500 sm:grid-cols-3">
          <span class="inline-flex items-center gap-1.5"><ShieldCheck size={12} class="text-fable-400" /> Worlds &amp; dimensions</span>
          <span class="inline-flex items-center gap-1.5"><ShieldCheck size={12} class="text-fable-400" /> Mods &amp; plugins</span>
          <span class="inline-flex items-center gap-1.5"><ShieldCheck size={12} class="text-fable-400" /> Configs</span>
          <span class="inline-flex items-center gap-1.5"><ShieldCheck size={12} class="text-fable-400" /> server.properties</span>
          <span class="inline-flex items-center gap-1.5"><ShieldCheck size={12} class="text-fable-400" /> Whitelist &amp; ops</span>
          <span class="inline-flex items-center gap-1.5"><ShieldCheck size={12} class="text-fable-400" /> Scripts &amp; data packs</span>
        </div>
      </div>
    {:else}
      <div class="card overflow-hidden">
        <div class="hidden grid-cols-[1fr_150px_90px_70px_220px] items-center gap-3 border-b border-ink-700/70 bg-ink-900/40 px-5 py-2.5 text-[10.5px] font-semibold uppercase tracking-wider text-slate-600 lg:grid">
          <span>Backup</span><span>Created</span><span class="text-right">Size</span><span class="text-right">Files</span><span class="text-right">Actions</span>
        </div>
        <div class="divide-y divide-ink-700/60">
          {#each backups as b (b.id)}
            {@const busy = busyId === b.id}
            <div class="flex flex-col gap-3 px-4 py-4 transition-colors hover:bg-ink-800/30 lg:grid lg:grid-cols-[1fr_150px_90px_70px_220px] lg:items-center lg:gap-3 lg:px-5">
              <div class="flex min-w-0 items-center gap-3">
                <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-violet-400/10 text-violet-300 ring-1 ring-violet-400/20"><Archive size={18} /></div>
                <div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="truncate text-[13px] font-semibold text-slate-100">{b.name}</span>
                    {#if lastCreated === b.id}<span class="badge bg-fable-500/10 text-fable-400">Just created</span>{/if}
                  </div>
                  <div class="mt-0.5 flex flex-wrap gap-x-2 text-[10.5px] text-slate-600">
                    <span class="font-mono">{b.filename}</span>
                    {#if b.includes?.length}<span class="truncate">· {b.includes.slice(0, 4).join(", ")}{b.includes.length > 4 ? ` +${b.includes.length - 4}` : ""}</span>{/if}
                  </div>
                </div>
              </div>
              <div class="text-xs text-slate-400">{formatDate(b.createdAt)}</div>
              <div class="font-mono text-xs text-slate-300 lg:text-right">{formatBytes(b.size)}</div>
              <div class="hidden font-mono text-xs text-slate-500 lg:block lg:text-right">{b.entries || "—"}</div>
              <div class="flex flex-wrap items-center gap-1.5 lg:justify-end">
                <button
                  class="btn btn-secondary btn-sm"
                  disabled={active || busy || !!busyId}
                  title={active ? "Stop the server before restoring a backup" : "Restore this backup (a safety backup is created first)"}
                  on:click={() => restoreBackup(b)}
                >
                  {#if busy}<Loader2 size={12} class="animate-spin" />{:else}<RotateCcw size={12} />{/if} Restore
                </button>
                <button class="btn-icon" disabled={busy || !!busyId} on:click={() => exportBackup(b)} title="Export backup to another folder"><Download size={15} /></button>
                <button class="btn-icon hover:!bg-red-500/10 hover:!text-red-400" disabled={busy || !!busyId} on:click={() => deleteBackup(b)} title="Delete backup"><Trash2 size={15} /></button>
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- What is included -->
    <div class="mt-5 grid gap-3 sm:grid-cols-2">
      <div class="rounded-xl border border-ink-700/70 bg-ink-900/30 p-4">
        <h3 class="mb-2 flex items-center gap-1.5 text-xs font-semibold text-slate-300"><ShieldCheck size={13} class="text-fable-400" /> Included in every backup</h3>
        <p class="text-[11.5px] leading-relaxed text-slate-500">World folders (including Nether and End), <span class="font-mono text-slate-400">mods/</span>, <span class="font-mono text-slate-400">plugins/</span>, <span class="font-mono text-slate-400">config/</span>, <span class="font-mono text-slate-400">defaultconfigs/</span>, scripts, data packs, resource packs, <span class="font-mono text-slate-400">server.properties</span>, whitelist/ops/ban lists and other root configuration files.</p>
      </div>
      <div class="rounded-xl border border-ink-700/70 bg-ink-900/30 p-4">
        <h3 class="mb-2 flex items-center gap-1.5 text-xs font-semibold text-slate-300"><FolderOpen size={13} class="text-slate-500" /> Left out to keep backups fast</h3>
        <p class="text-[11.5px] leading-relaxed text-slate-500">Server jars, <span class="font-mono text-slate-400">libraries/</span>, <span class="font-mono text-slate-400">versions/</span>, caches, logs, crash reports, previous backups and Fable's internal folder. Those can always be reinstalled or regenerated. Automation can schedule backups for you in the Automation tab.</p>
      </div>
    </div>
  </div>
</div>
