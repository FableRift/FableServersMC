<script>
  import { onMount, onDestroy, tick } from "svelte";
  import {
    Package, Download, RefreshCw, Upload, Trash2, CheckCircle2, AlertTriangle, Loader2,
    Puzzle, Boxes, FileArchive, FolderOpen, ArrowUpCircle, Info, Globe, Search, Layers,
  } from "lucide-svelte";
  import ModrinthBrowser from "./ModrinthBrowser.svelte";
  import EmptyState from "../components/EmptyState.svelte";
  import { api, onEvent, pickFiles } from "../api.js";
  import { toast, askConfirm, formatBytes, formatDate, runtimes } from "../stores.js";
  import { PROJECT_TYPES, contentCategoriesFor, loaderName, isProxy } from "../loaders.js";

  export let server;

  let subtab = "installed";
  let category = "";
  let items = [];
  let loadingItems = true;
  let itemsError = "";
  let updates = [];
  let checkingUpdates = false;
  let updatingId = null;
  let updatingAll = false;
  let importing = false;
  let initialized = false;
  let destroyed = false;
  let unlistenContent = null;

  $: categories = contentCategoriesFor(server.loader);
  $: if (!initialized && categories.length) {
    initialized = true;
    category = categories[0];
  }
  $: running = ["starting", "running", "stopping"].includes($runtimes[server.id]?.status);
  $: filteredItems = category ? items.filter((i) => i.projectType === category) : items;
  $: categoryUpdates = updates.filter((u) => {
    const item = items.find((i) => i.relPath === u.relPath);
    return !category || !item || item.projectType === category;
  });

  onMount(() => {
    reloadAll(true);
    onEvent("content-changed", (p) => {
      if (p.serverId === server.id) reloadAll(false);
    }).then((un) => {
      if (destroyed) un();
      else unlistenContent = un;
    });
  });
  onDestroy(() => {
    destroyed = true;
    if (unlistenContent) unlistenContent();
  });

  async function loadItems(silent = false) {
    if (!silent) loadingItems = items.length === 0;
    try {
      items = await api.listContent(server.id);
      itemsError = "";
    } catch (e) {
      itemsError = String(e?.message || e);
    } finally {
      loadingItems = false;
    }
  }

  async function reloadAll(checkUpdatesAfter = false) {
    await loadItems(false);
    if (checkUpdatesAfter) checkUpdates(true);
    else {
      // Drop updates whose files no longer exist
      const paths = new Set(items.map((i) => i.relPath));
      updates = updates.filter((u) => paths.has(u.relPath));
    }
  }

  async function checkUpdates(silent = false) {
    if (checkingUpdates) return;
    checkingUpdates = true;
    try {
      const found = await api.checkUpdates(server.id);
      updates = found || [];
      if (!silent) {
        if (updates.length) toast(`${updates.length} update${updates.length === 1 ? "" : "s"} available.`, "info", "Update check complete");
        else toast("Everything is up to date.", "success", "No updates found");
      }
    } catch (e) {
      if (!silent) toast(String(e?.message || e), "error", "Update check failed");
    } finally {
      checkingUpdates = false;
    }
  }

  async function toggleItem(item) {
    try {
      const enabled = await api.toggleContent(server.id, item.relPath);
      items = items.map((i) => (i.relPath === item.relPath ? { ...i, enabled } : i));
      if (running) toast(`${item.title} ${enabled ? "enabled" : "disabled"} — restart the server to apply the change.`, "info");
    } catch (e) {
      toast(String(e?.message || e), "error");
    }
  }

  async function removeItem(item) {
    const ok = await askConfirm({
      title: `Remove ${item.title}?`,
      message: `This deletes ${item.filename} from your server's ${PROJECT_TYPES[item.projectType]?.folder || "content"} folder. This cannot be undone.`,
      confirmText: "Remove file",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.removeContent(server.id, item.relPath);
      items = items.filter((i) => i.relPath !== item.relPath);
      updates = updates.filter((u) => u.relPath !== item.relPath);
      toast(`${item.title} was removed.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error");
    }
  }

  async function addLocalFiles() {
    if (importing) return;
    const ext = category === "datapack" || category === "resourcepack" ? ["zip"] : ["jar"];
    const filterName = category === "datapack" ? "Data pack (.zip)" : category === "resourcepack" ? "Resource pack (.zip)" : `${PROJECT_TYPES[category]?.singular || "File"} (.jar)`;
    try {
      const picked = await pickFiles({ title: `Add ${PROJECT_TYPES[category]?.label || "content"} from your computer`, multiple: true, filters: [{ name: filterName, extensions: ext }] });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      importing = true;
      const added = await api.importLocalContent(server.id, paths, category);
      toast(`${added.length} file${added.length === 1 ? "" : "s"} added${added.some((a) => a.tracked) ? " and identified on Modrinth" : ""}.`, "success");
      await reloadAll(false);
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not add file", 8000);
    } finally {
      importing = false;
    }
  }

  async function applyUpdate(update) {
    if (updatingId || updatingAll) return;
    updatingId = update.relPath;
    try {
      await api.modrinthInstall({ serverId: server.id, projectId: update.projectId, versionId: update.newVersionId, replacePath: update.relPath });
      updates = updates.filter((u) => u.relPath !== update.relPath);
      toast(`${update.title} updated to ${update.newVersionNumber}.${running ? " Restart the server to apply." : ""}`, "success");
      await reloadAll(false);
    } catch (e) {
      toast(String(e?.message || e), "error", `Could not update ${update.title}`, 8000);
    } finally {
      updatingId = null;
    }
  }

  async function updateAll() {
    if (updatingAll || !categoryUpdates.length) return;
    updatingAll = true;
    let done = 0;
    let failed = 0;
    const todo = categoryUpdates.slice();
    for (const u of todo) {
      updatingId = u.relPath;
      try {
        await api.modrinthInstall({ serverId: server.id, projectId: u.projectId, versionId: u.newVersionId, replacePath: u.relPath });
        updates = updates.filter((x) => x.relPath !== u.relPath);
        done++;
      } catch (e) {
        failed++;
        toast(String(e?.message || e), "error", `Could not update ${u.title}`, 7000);
      }
    }
    updatingId = null;
    updatingAll = false;
    await reloadAll(false);
    toast(`${done} of ${todo.length} update${todo.length === 1 ? "" : "s"} installed${failed ? `, ${failed} failed` : ""}.${running && done ? " Restart the server to apply." : ""}`, failed ? "warn" : "success", "Updates complete");
  }

  async function afterInstalled() {
    await reloadAll(false);
  }

  function folderFor(cat) {
    if (cat === "mod") return "mods";
    if (cat === "plugin") return "plugins";
    if (cat === "resourcepack") return "resourcepacks";
    return "";
  }

  async function openFolder() {
    const rel = folderFor(category);
    if (!rel) return;
    try {
      await api.openServerPath(server.id, rel);
    } catch (e) {
      toast(String(e?.message || e), "warn");
    }
  }

  function switchCategory(cat) {
    if (category === cat) return;
    category = cat;
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1440px] px-5 py-5">
  <div class="flex min-h-0 flex-col">
  <!-- Header row -->
  <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
    <div class="inline-flex rounded-lg border border-ink-700 bg-ink-900 p-0.5">
      <button class="inline-flex items-center gap-2 rounded-md px-3.5 py-1.5 text-xs font-medium transition-colors {subtab === 'installed' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => (subtab = "installed")}>
        <FolderOpen size={14} /> Installed
        <span class="rounded bg-ink-600/70 px-1.5 py-0.5 text-[10px] text-slate-300">{items.length}</span>
      </button>
      <button class="inline-flex items-center gap-2 rounded-md px-3.5 py-1.5 text-xs font-medium transition-colors {subtab === 'browse' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => (subtab = "browse")}>
        <Globe size={14} /> Browse Modrinth
      </button>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      {#if category && folderFor(category)}
        <button class="btn btn-secondary btn-sm" on:click={openFolder} title="Open the content folder in your file manager"><FolderOpen size={13} /> Open folder</button>
      {/if}
      <button class="btn btn-secondary btn-sm" disabled={importing} on:click={addLocalFiles} title="Add a file from your computer">
        {#if importing}<Loader2 size={13} class="animate-spin" />{:else}<Upload size={13} />{/if} Add local file
      </button>
      {#if subtab === "installed"}
        <button class="btn btn-secondary btn-sm" disabled={checkingUpdates || items.length === 0} on:click={() => checkUpdates(false)} title="Check Modrinth for newer compatible versions">
          {#if checkingUpdates}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if} Check updates
        </button>
        {#if categoryUpdates.length > 1}
          <button class="btn btn-primary btn-sm" disabled={updatingAll || updatingId !== null} on:click={updateAll}>
            {#if updatingAll}<Loader2 size={13} class="animate-spin" />{:else}<ArrowUpCircle size={13} />{/if} Update all ({categoryUpdates.length})
          </button>
        {/if}
      {/if}
    </div>
  </div>

  <!-- Category pills -->
  <div class="mb-4 flex flex-wrap items-center gap-1.5">
    {#each categories as cat}
      {@const info = PROJECT_TYPES[cat]}
      {@const count = items.filter((i) => i.projectType === cat).length}
      <button
        class="inline-flex items-center gap-2 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors {category === cat ? 'border-ink-500 bg-ink-750 text-white' : 'border-transparent text-slate-400 hover:bg-ink-800 hover:text-slate-200'}"
        on:click={() => switchCategory(cat)}
      >
        {info.label}
        {#if count}<span class="rounded bg-ink-600/70 px-1.5 py-0.5 text-[10px] text-slate-300">{count}</span>{/if}
        {#if updates.some((u) => { const it = items.find((i) => i.relPath === u.relPath); return it && it.projectType === cat; })}<span class="h-1.5 w-1.5 rounded-full bg-amberx-400"></span>{/if}
      </button>
    {/each}
    <span class="ml-auto text-[11.5px] text-slate-600">
      {#if category === "mod"}Fabric, Quilt, Forge &amp; NeoForge mods from Modrinth
      {:else if category === "plugin"}Paper, Spigot, Purpur, Velocity &amp; BungeeCord plugins
      {:else if category === "datapack"}Data packs are installed into your world's <span class="font-mono text-slate-500">datapacks/</span> folder
      {:else if category === "resourcepack"}Server resource packs are installed to <span class="font-mono text-slate-500">resourcepacks/</span>
      {/if}
    </span>
  </div>

  {#if running}
    <div class="mb-4 flex items-center gap-2 rounded-xl border border-amberx-400/20 bg-amberx-400/5 px-3.5 py-2.5 text-xs text-amberx-400">
      <Info size={14} class="shrink-0" />
      <span>The server is running. Restart it after installing, updating, enabling or disabling content to apply the changes.</span>
    </div>
  {/if}

  {#if subtab === "installed"}
    {#if itemsError}
      <div class="card flex flex-col items-center px-6 py-12 text-center">
        <AlertTriangle size={22} class="mb-2 text-red-400" />
        <p class="text-sm font-medium text-slate-200">Could not read installed content</p>
        <p class="mt-1 break-words text-xs text-slate-500">{itemsError}</p>
        <button class="btn btn-secondary btn-sm mt-3" on:click={() => reloadAll(false)}><RefreshCw size={13} /> Retry</button>
      </div>
    {:else if loadingItems}
      <div class="card divide-y divide-ink-700/60 overflow-hidden">
        {#each Array(4) as _}
          <div class="flex items-center gap-3 p-4"><div class="h-10 w-10 skeleton"></div><div class="flex-1 space-y-2"><div class="h-4 w-1/3 skeleton"></div><div class="h-3 w-1/2 skeleton"></div></div><div class="h-5 w-9 skeleton"></div></div>
        {/each}
      </div>
    {:else if filteredItems.length === 0}
      <div class="card">
        <EmptyState
          icon={category === "datapack" ? Layers : category === "resourcepack" ? FileArchive : category === "plugin" ? Puzzle : Boxes}
          title={`No ${PROJECT_TYPES[category]?.label?.toLowerCase() || "content"} installed yet`}
          description={`Browse Modrinth to install ${PROJECT_TYPES[category]?.label?.toLowerCase()} straight into your server, or add a file from your computer. Dependencies are installed automatically.`}
        >
          <div class="flex flex-wrap justify-center gap-2">
            <button class="btn btn-primary btn-sm" on:click={() => (subtab = "browse")}><Search size={13} /> Browse Modrinth</button>
            <button class="btn btn-secondary btn-sm" disabled={importing} on:click={addLocalFiles}><Upload size={13} /> Add local file</button>
          </div>
        </EmptyState>
      </div>
    {:else}
      <div class="card overflow-hidden">
        <div class="divide-y divide-ink-700/60">
          {#each filteredItems as item (item.relPath)}
            {@const upd = updates.find((u) => u.relPath === item.relPath)}
            {@const busy = updatingId === item.relPath}
            {@const typeInfo = PROJECT_TYPES[item.projectType] || PROJECT_TYPES.mod}
            <div class="flex flex-col gap-3 p-4 transition-colors hover:bg-ink-800/30 sm:flex-row sm:items-center">
              <div class="flex min-w-0 flex-1 items-center gap-3.5">
                {#if item.iconUrl}
                  <img src={item.iconUrl} alt="" class="h-10 w-10 shrink-0 rounded-xl bg-ink-900 object-cover ring-1 ring-ink-600" loading="lazy" />
                {:else}
                  <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-ink-750 ring-1 ring-ink-700" style="color:{typeInfo.color}">
                    {#if item.projectType === "plugin"}<Puzzle size={18} />{:else if item.projectType === "datapack"}<Layers size={18} />{:else if item.projectType === "resourcepack"}<FileArchive size={18} />{:else}<Boxes size={18} />{/if}
                  </div>
                {/if}
                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="truncate text-sm font-semibold {item.enabled ? 'text-slate-100' : 'text-slate-500'}">{item.title}</span>
                    {#if item.versionNumber}<span class="rounded-md bg-ink-750 px-1.5 py-0.5 font-mono text-[10.5px] text-slate-400">{item.versionNumber}</span>{/if}
                    {#if !item.tracked}<span class="badge bg-ink-700 text-slate-400" title="This file was added manually and could not be matched to Modrinth">Local file</span>{/if}
                    {#if !item.enabled}<span class="badge bg-amberx-400/10 text-amberx-400">Disabled</span>{/if}
                    {#if upd}<span class="badge bg-sky-400/10 text-sky-300"><ArrowUpCircle size={11} /> Update {upd.newVersionNumber}</span>{/if}
                  </div>
                  <div class="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11px] text-slate-500">
                    <span class="max-w-[280px] truncate font-mono text-[10.5px] text-slate-600" title={item.relPath}>{item.relPath}</span>
                    <span>·</span>
                    <span>{formatBytes(item.size)}</span>
                    {#if item.installedAt}<span>·</span><span>Installed {formatDate(item.installedAt, false)}</span>{/if}
                    {#if upd && upd.currentVersionNumber}<span>·</span><span class="text-slate-500">{upd.currentVersionNumber} → {upd.newVersionNumber}</span>{/if}
                  </div>
                </div>
              </div>
              <div class="flex shrink-0 items-center justify-end gap-1.5">
                {#if upd}
                  <button class="btn btn-primary btn-sm" disabled={busy || updatingAll} on:click={() => applyUpdate(upd)} title={`Update to ${upd.newVersionNumber}`}>
                    {#if busy}<Loader2 size={13} class="animate-spin" />{:else}<ArrowUpCircle size={13} />{/if} Update
                  </button>
                {/if}
                <button
                  class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors focus-visible:ring-2 focus-visible:ring-fable-400/60 {item.enabled ? 'bg-fable-500' : 'bg-ink-600'}"
                  role="switch"
                  aria-checked={item.enabled}
                  aria-label={item.enabled ? `Disable ${item.title}` : `Enable ${item.title}`}
                  title={item.enabled ? "Disable (rename to .disabled)" : "Enable"}
                  on:click={() => toggleItem(item)}
                >
                  <span class="pointer-events-none inline-block h-3.5 w-3.5 rounded-full bg-white shadow transition-transform {item.enabled ? 'translate-x-[18px]' : 'translate-x-0.5'}"></span>
                </button>
                <button class="btn-icon hover:!bg-red-500/10 hover:!text-red-400" on:click={() => removeItem(item)} title="Remove file" aria-label="Remove file"><Trash2 size={15} /></button>
              </div>
            </div>
          {/each}
        </div>
      </div>
      {#if updatingAll}
        <div class="mt-3 flex items-center gap-2 text-xs text-slate-400"><Loader2 size={13} class="animate-spin text-fable-400" /> Installing updates…</div>
      {/if}
    {/if}
  {:else}
    <ModrinthBrowser
      {server}
      projectType={category || categories[0]}
      showTypeTabs={false}
      installed={items}
      onInstalled={afterInstalled}
    />
  {/if}
  </div>
  </div>
</div>
