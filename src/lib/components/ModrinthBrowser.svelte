<script>
  import { onMount, onDestroy, createEventDispatcher } from "svelte";
  import { marked } from "marked";
  import DOMPurify from "dompurify";
  import {
    Search, Download, Heart, SlidersHorizontal, Check, Loader2, AlertTriangle, RefreshCw,
    ExternalLink, X, Package, Boxes, Globe, Clock, Info, CheckCircle2, Plus, Filter, Layers,
    ChevronDown, User, Link2, FileText, ArrowUpRight,
  } from "lucide-svelte";
  import { api, openExternal } from "../api.js";
  import { toast, formatNumber, formatDate, openWizard } from "../stores.js";
  import {
    PROJECT_TYPES, searchLoadersFor, versionCompatible, isProxy, loaderName, supportsMods, supportsPlugins,
  } from "../loaders.js";

  export let server = null; // server config used as install target / compatibility source
  export let projectType = "mod";
  export let showTypeTabs = true;
  export let installed = []; // ContentItem[] of the target server
  export let onInstalled = null;

  const dispatch = createEventDispatcher();
  const TYPE_ORDER = ["mod", "plugin", "modpack", "resourcepack", "datapack"];

  let query = "";
  let hits = [];
  let total = 0;
  let loading = false;
  let loadingMore = false;
  let error = "";
  let offset = 0;
  let sort = "relevance";
  let compatibleOnly = true;
  let serverOnly = true;
  let mounted = false;
  let searchSeq = 0;
  let searchTimer = null;
  let pageSize = 15;

  let actionBusy = {}; // projectId -> bool

  // Detail drawer
  let drawerOpen = false;
  let detailProject = null;
  let detailVersions = [];
  let detailSelectedVersionId = "";
  let detailLoading = true;
  let detailError = "";
  let detailTab = "about";
  let installing = false;
  let detailSeq = 0;

  $: installedProjects = new Map((installed || []).filter((i) => i.projectId).map((i) => [i.projectId, i]));
  $: effectiveProjectType = projectType;
  $: searchLoaders = server ? searchLoadersFor(server.loader, effectiveProjectType) : [];
  $: typeSupported = (() => {
    if (!server) return true;
    if (effectiveProjectType === "modpack") return true;
    if (effectiveProjectType === "mod") return supportsMods(server.loader);
    if (effectiveProjectType === "plugin") return supportsPlugins(server.loader);
    return !isProxy(server.loader);
  })();
  $: supportMessage = (() => {
    if (typeSupported || !server) return "";
    if (effectiveProjectType === "mod") return `${loaderName(server.loader)} doesn't support mods. Use Fabric, Quilt, Forge or NeoForge.`;
    if (effectiveProjectType === "plugin") return `${loaderName(server.loader)} doesn't support plugins. Use Paper, Purpur, Folia or a proxy.`;
    return "Proxies don't use data packs or resource packs.";
  })();
  $: filterKey = [effectiveProjectType, server?.id || "none", compatibleOnly, serverOnly, sort].join("|");

  let lastFilterKey = null;
  $: if (mounted && filterKey !== lastFilterKey) {
    lastFilterKey = filterKey;
    search(true);
  }

  let lastType = null;
  $: if (mounted && effectiveProjectType !== lastType) {
    lastType = effectiveProjectType;
    if (drawerOpen) closeDrawer();
    dispatch("typeChange", effectiveProjectType);
  }

  onMount(() => {
    mounted = true;
    lastFilterKey = filterKey;
    lastType = effectiveProjectType;
    search(true);
  });
  onDestroy(() => {
    if (searchTimer) clearTimeout(searchTimer);
  });

  function buildParams(offsetValue) {
    const params = {
      query: query.trim(),
      projectType: effectiveProjectType,
      sort,
      offset: offsetValue,
      limit: pageSize,
      serverOnly: effectiveProjectType === "modpack" ? true : serverOnly,
    };
    if (compatibleOnly && server && effectiveProjectType !== "modpack") {
      params.gameVersion = server.mcVersion;
      if (searchLoaders.length) params.loaders = searchLoaders;
    }
    return params;
  }

  async function search(reset) {
    if (searchTimer) clearTimeout(searchTimer);
    const seq = ++searchSeq;
    const nextOffset = reset ? 0 : hits.length;
    if (reset) {
      loading = true;
      error = "";
    } else {
      loadingMore = true;
    }
    try {
      const res = await api.modrinthSearch(buildParams(nextOffset));
      if (seq !== searchSeq) return;
      hits = reset ? res.hits : [...hits, ...res.hits];
      total = res.totalHits;
      offset = hits.length;
    } catch (e) {
      if (seq !== searchSeq) return;
      error = String(e?.message || e);
      if (reset) {
        hits = [];
        total = 0;
      }
    } finally {
      if (seq === searchSeq) {
        loading = false;
        loadingMore = false;
      }
    }
  }

  function onQueryInput() {
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => search(true), 350);
  }

  function selectType(t) {
    if (projectType === t) return;
    projectType = t;
    query = "";
    hits = [];
    total = 0;
    compatibleOnly = true;
    serverOnly = true;
    sort = "relevance";
  }

  function setSort(value) {
    sort = value;
  }

  function installedFor(projectId) {
    return installedProjects.get(projectId) || null;
  }

  function canInstall(hit) {
    if (hit.projectType === "modpack") return true;
    return !!server && typeSupported;
  }

  function installDisabledReason(hit) {
    if (hit.projectType === "modpack") return "";
    if (!server) return "Select a target server to install";
    if (!typeSupported) return supportMessage;
    return "";
  }

  async function quickInstall(hit) {
    if (!canInstall(hit)) {
      toast(installDisabledReason(hit) || "Cannot install this project", "warn");
      return;
    }
    if (hit.projectType === "modpack") {
      await quickCreatePack(hit);
      return;
    }
    if (actionBusy[hit.projectId]) return;
    actionBusy = { ...actionBusy, [hit.projectId]: true };
    try {
      const items = await api.modrinthInstall({ serverId: server.id, projectId: hit.projectId, versionId: null, replacePath: null });
      const main = items[0];
      const deps = items.length - 1;
      toast(`${hit.title}${main?.versionNumber ? ` ${main.versionNumber}` : ""} installed${deps > 0 ? ` with ${deps} dependenc${deps === 1 ? "y" : "ies"}` : ""}.`, "success", "Installed");
      if (onInstalled) onInstalled();
      if (drawerOpen && detailProject?.id === hit.projectId) {
        detailSelectedVersionId = main?.versionId || detailSelectedVersionId;
      }
    } catch (e) {
      toast(String(e?.message || e), "error", `Could not install ${hit.title}`, 8000);
    } finally {
      actionBusy = { ...actionBusy, [hit.projectId]: false };
    }
  }

  function packLoaderOf(version) {
    return (version?.loaders || []).find((l) => ["fabric", "quilt", "forge", "neoforge"].includes(l)) || "";
  }

  async function quickCreatePack(hit) {
    if (actionBusy[hit.projectId]) return;
    actionBusy = { ...actionBusy, [hit.projectId]: true };
    try {
      const versions = await api.modrinthVersions(hit.projectId, null, null);
      const v = versions.find((x) => x.versionType === "release" && packLoaderOf(x)) || versions.find((x) => packLoaderOf(x)) || versions[0];
      if (!v) {
        toast("This modpack has no downloadable versions.", "warn");
        return;
      }
      openWizard({
        mode: "modpack",
        projectId: hit.projectId,
        title: hit.title,
        iconUrl: hit.iconUrl,
        description: hit.description,
        author: hit.author,
        versionId: v.id,
        versionNumber: v.versionNumber,
      });
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not load modpack versions");
    } finally {
      actionBusy = { ...actionBusy, [hit.projectId]: false };
    }
  }

  // ---------------- Detail drawer ----------------

  async function openDetail(hit) {
    drawerOpen = true;
    detailProject = {
      id: hit.projectId,
      slug: hit.slug,
      title: hit.title,
      description: hit.description,
      iconUrl: hit.iconUrl,
      author: hit.author,
      downloads: hit.downloads,
      follows: hit.follows,
      categories: hit.categories || [],
      projectType: hit.projectType,
      clientSide: hit.clientSide,
      serverSide: hit.serverSide,
      body: "",
    };
    detailVersions = [];
    detailSelectedVersionId = "";
    detailLoading = true;
    detailError = "";
    detailTab = "about";
    const seq = ++detailSeq;
    try {
      const [proj, versions] = await Promise.all([
        api.modrinthProject(hit.projectId),
        api.modrinthVersions(hit.projectId, null, null),
      ]);
      if (seq !== detailSeq) return;
      detailProject = { ...proj, author: hit.author };
      detailVersions = versions;
      const compat = versions.find((v) => (effectiveProjectType === "modpack" ? packLoaderOf(v) : versionCompatible(v, server, effectiveProjectType)));
      const installedId = installedFor(hit.projectId)?.versionId;
      const installedVer = installedId ? versions.find((v) => v.id === installedId) : null;
      detailSelectedVersionId = compat?.id || installedVer?.id || versions[0]?.id || "";
    } catch (e) {
      if (seq !== detailSeq) return;
      detailError = String(e?.message || e);
    } finally {
      if (seq === detailSeq) detailLoading = false;
    }
  }

  function closeDrawer() {
    drawerOpen = false;
    detailSeq++;
  }

  $: selectedVersion = detailVersions.find((v) => v.id === detailSelectedVersionId) || null;
  $: selectedCompatible = selectedVersion
    ? effectiveProjectType === "modpack"
      ? !!packLoaderOf(selectedVersion)
      : versionCompatible(selectedVersion, server, effectiveProjectType)
    : false;
  $: detailMarkdown = detailProject?.body
    ? DOMPurify.sanitize(marked.parse(detailProject.body, { breaks: false, gfm: true }))
    : "";
  $: changelogHtml = selectedVersion?.changelog
    ? DOMPurify.sanitize(marked.parse(selectedVersion.changelog, { breaks: false, gfm: true }))
    : "";
  $: selectedFile = selectedVersion?.files?.find((f) => f.primary) || selectedVersion?.files?.[0] || null;
  $: requiredDeps = (selectedVersion?.dependencies || []).filter((d) => d.dependencyType === "required");
  $: drawerInstalled = detailProject ? installedProjects.get(detailProject.id) || null : null;
  $: drawerLabel = (() => {
    if (effectiveProjectType === "modpack") return selectedCompatible ? "Create server from this version" : "This version has no supported server loader";
    if (!server) return "Select a target server";
    if (!typeSupported) return "Not supported by this server";
    if (!selectedVersion) return "No version selected";
    if (drawerInstalled && drawerInstalled.versionId === selectedVersion.id) return `Installed · ${selectedVersion.versionNumber}`;
    if (!selectedCompatible) return "Install anyway (incompatible)";
    return drawerInstalled ? "Switch to this version" : "Install to " + server.name;
  })();
  $: drawerDisabled = (() => {
    if (!selectedVersion || installing || detailLoading) return true;
    if (effectiveProjectType === "modpack") return !selectedCompatible;
    if (!server || !typeSupported) return true;
    if (drawerInstalled && drawerInstalled.versionId === selectedVersion.id) return true;
    return false;
  })();

  function onMdClick(e) {
    const a = e.target?.closest ? e.target.closest("a") : null;
    if (a && a.getAttribute("href")) {
      e.preventDefault();
      openExternal(a.getAttribute("href"));
    }
  }

  function versionOptionLabel(v) {
    const compat = effectiveProjectType === "modpack" ? !!packLoaderOf(v) : versionCompatible(v, server, effectiveProjectType);
    const prefix = compat ? "✓ " : server ? "⚠ " : "";
    const date = v.datePublished ? new Date(v.datePublished).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" }) : "";
    return `${prefix}${v.versionNumber} — ${v.name}${date ? ` (${date})` : ""}`;
  }

  async function detailAction() {
    if (!detailProject || !selectedVersion || installing) return;
    if (effectiveProjectType === "modpack") {
      openWizard({
        mode: "modpack",
        projectId: detailProject.id,
        title: detailProject.title,
        iconUrl: detailProject.iconUrl,
        description: detailProject.description,
        author: detailProject.author,
        versionId: selectedVersion.id,
        versionNumber: selectedVersion.versionNumber,
      });
      closeDrawer();
      return;
    }
    if (!server) {
      toast("Select a target server first.", "warn");
      return;
    }
    if (!typeSupported) {
      toast(supportMessage, "warn");
      return;
    }
    installing = true;
    try {
      const items = await api.modrinthInstall({
        serverId: server.id,
        projectId: detailProject.id,
        versionId: selectedVersion.id,
        replacePath: null,
      });
      const deps = items.length - 1;
      toast(`${detailProject.title} ${selectedVersion.versionNumber} installed${deps > 0 ? ` with ${deps} dependenc${deps === 1 ? "y" : "ies"}` : ""}.`, "success", "Installed");
      if (onInstalled) onInstalled();
    } catch (e) {
      toast(String(e?.message || e), "error", `Could not install ${detailProject.title}`, 8000);
    } finally {
      installing = false;
    }
  }

</script>

<svelte:window on:keydown={(e) => e.key === "Escape" && drawerOpen && closeDrawer()} />

<div class="flex min-h-0 flex-col">
  <!-- Type tabs -->
  {#if showTypeTabs}
    <div class="mb-4 flex flex-wrap items-center gap-1.5">
      {#each TYPE_ORDER as t}
        {@const info = PROJECT_TYPES[t]}
        <button
          class="inline-flex items-center gap-2 rounded-lg px-3 py-2 text-[13px] font-medium transition-colors {effectiveProjectType === t ? 'bg-ink-750 text-white shadow-[inset_0_0_0_1px_rgba(255,255,255,0.06)]' : 'text-slate-400 hover:bg-ink-800 hover:text-slate-200'}"
          on:click={() => selectType(t)}
        >
          {info.label}
          {#if t === "modpack"}<span class="rounded bg-violet-400/10 px-1.5 py-0.5 text-[9.5px] font-bold uppercase tracking-wide text-violet-300">New server</span>{/if}
        </button>
      {/each}
    </div>
  {/if}

  <!-- Search & filters -->
  <div class="card mb-4 p-3.5">
    <div class="flex flex-col gap-2.5 lg:flex-row">
      <div class="relative min-w-0 flex-1">
        <Search size={16} class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-500" />
        <input
          class="input py-2.5 pl-10 pr-9"
          placeholder={effectiveProjectType === "modpack" ? "Search server modpacks on Modrinth…" : `Search ${PROJECT_TYPES[effectiveProjectType].label.toLowerCase()} on Modrinth…`}
          bind:value={query}
          on:input={onQueryInput}
        />
        {#if loading}<Loader2 size={16} class="absolute right-3.5 top-1/2 -translate-y-1/2 animate-spin text-fable-400" />{/if}
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <select class="select input-sm w-auto min-w-[140px] !py-2" value={sort} on:change={(e) => setSort(e.currentTarget.value)} aria-label="Sort results">
          <option value="relevance">Most relevant</option>
          <option value="downloads">Most downloaded</option>
          <option value="follows">Most followed</option>
          <option value="newest">Newest</option>
          <option value="updated">Recently updated</option>
        </select>
      </div>
    </div>
    <div class="mt-3 flex flex-wrap items-center gap-2">
      {#if server && effectiveProjectType !== "modpack"}
        <button
          class="chip transition-colors {compatibleOnly ? '!border-fable-500/35 !bg-fable-500/10 !text-fable-300' : 'hover:text-slate-200'}"
          on:click={() => (compatibleOnly = !compatibleOnly)}
          title="Only show content compatible with the selected server"
        >
          {#if compatibleOnly}<Check size={12} />{/if} Compatible with {server.mcVersion} · {server.loader}
        </button>
      {/if}
      {#if effectiveProjectType !== "modpack"}
        <button
          class="chip transition-colors {serverOnly ? '!border-sky-400/30 !bg-sky-400/10 !text-sky-300' : 'hover:text-slate-200'}"
          on:click={() => (serverOnly = !serverOnly)}
          title="Hide client-only projects"
        >
          {#if serverOnly}<Check size={12} />{/if} Server-friendly only
        </button>
      {/if}
      {#if effectiveProjectType === "modpack"}
        <span class="chip !border-violet-400/25 !bg-violet-400/10 !text-violet-300"><Layers size={12} /> Server-capable modpacks only</span>
      {/if}
      <span class="ml-auto text-xs text-slate-600">
        {#if loading}Searching Modrinth…{:else if total}{formatNumber(total)} result{total === 1 ? "" : "s"}{/if}
      </span>
    </div>
  </div>

  {#if server && !typeSupported && showTypeTabs === false}
    <div class="mb-4 flex items-start gap-2.5 rounded-xl border border-amberx-400/25 bg-amberx-400/5 px-4 py-3 text-xs leading-relaxed text-amberx-400">
      <AlertTriangle size={15} class="mt-0.5 shrink-0" />
      <span>{supportMessage} You can still browse, but installing is disabled for this content type.</span>
    </div>
  {/if}

  <!-- Results -->
  {#if error}
    <div class="card flex flex-col items-center px-6 py-14 text-center">
      <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-2xl bg-red-500/10 text-red-400 ring-1 ring-red-500/25"><AlertTriangle size={20} /></div>
      <h3 class="text-sm font-semibold text-slate-200">Could not reach Modrinth</h3>
      <p class="mt-1.5 max-w-md break-words text-xs leading-relaxed text-slate-500">{error}</p>
      <button class="btn btn-secondary btn-sm mt-4" on:click={() => search(true)}><RefreshCw size={13} /> Try again</button>
    </div>
  {:else if loading && hits.length === 0}
    <div class="card divide-y divide-ink-700/60 overflow-hidden">
      {#each Array(6) as _}
        <div class="flex items-center gap-4 p-4">
          <div class="h-12 w-12 skeleton"></div>
          <div class="flex-1 space-y-2"><div class="h-4 w-1/3 skeleton"></div><div class="h-3 w-4/5 skeleton"></div><div class="h-2.5 w-1/2 skeleton"></div></div>
          <div class="h-8 w-24 skeleton"></div>
        </div>
      {/each}
    </div>
  {:else if hits.length === 0}
    <div class="card flex flex-col items-center px-6 py-14 text-center">
      <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-slate-500"><Search size={20} /></div>
      <h3 class="text-sm font-semibold text-slate-200">No results found</h3>
      <p class="mt-1.5 max-w-sm text-xs leading-relaxed text-slate-500">
        {#if compatibleOnly && server}Nothing matches “{query}” with the compatibility filter for {loaderName(server.loader)} {server.mcVersion}. Try turning off “Compatible” or changing the search.{:else}Try a different search term or sort order.{/if}
      </p>
      {#if (compatibleOnly && server) || serverOnly}
        <button class="btn btn-secondary btn-sm mt-4" on:click={() => { compatibleOnly = false; serverOnly = false; }}><Filter size={13} /> Clear filters</button>
      {/if}
    </div>
  {:else}
    <div class="card overflow-hidden {loading ? 'opacity-60 transition-opacity' : ''}">
      <div class="divide-y divide-ink-700/60">
        {#each hits as hit (hit.projectId)}
          {@const inst = installedProjects.get(hit.projectId) || null}
          {@const busy = !!actionBusy[hit.projectId]}
          <div class="group flex flex-col gap-3 p-4 transition-colors hover:bg-ink-800/40 sm:flex-row sm:items-start">
            <button class="flex min-w-0 flex-1 items-start gap-3.5 text-left" on:click={() => openDetail(hit)}>
              {#if hit.iconUrl}
                <img src={hit.iconUrl} alt="" class="h-12 w-12 shrink-0 rounded-xl bg-ink-900 object-cover ring-1 ring-ink-600" loading="lazy" />
              {:else}
                <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl bg-ink-750 text-slate-500 ring-1 ring-ink-600"><Package size={20} /></div>
              {/if}
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-center gap-2">
                  <h3 class="text-sm font-semibold text-slate-100 group-hover:text-white">{hit.title}</h3>
                  {#if inst}<span class="badge bg-fable-500/10 text-fable-400"><CheckCircle2 size={11} /> Installed{inst.versionNumber ? ` · ${inst.versionNumber}` : ""}</span>{/if}
                  {#if hit.serverSide === "unsupported"}<span class="badge bg-amberx-400/10 text-amberx-400">Client only</span>{/if}
                  {#if hit.serverSide === "required"}<span class="badge bg-sky-400/10 text-sky-300">Server required</span>{/if}
                </div>
                <p class="mt-1 line-clamp-2 text-[12.5px] leading-relaxed text-slate-400">{hit.description}</p>
                <div class="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[11px] text-slate-500">
                  <span class="inline-flex items-center gap-1"><User size={11} /> {hit.author}</span>
                  <span class="inline-flex items-center gap-1"><Download size={11} /> {formatNumber(hit.downloads)}</span>
                  <span class="inline-flex items-center gap-1"><Heart size={11} /> {formatNumber(hit.follows)}</span>
                  {#each (hit.displayCategories || hit.categories || []).slice(0, 4) as c}
                    <span class="rounded bg-ink-750 px-1.5 py-0.5 text-[10px] text-slate-400">{c.replace(/-/g, " ")}</span>
                  {/each}
                </div>
              </div>
            </button>
            <div class="flex shrink-0 items-center gap-1.5 sm:flex-col sm:items-end">
              <div class="flex items-center gap-1.5">
                {#if hit.projectType === "modpack"}
                  <button class="btn btn-primary btn-sm" disabled={busy} on:click={() => quickCreatePack(hit)} title="Create a new server from this modpack">
                    {#if busy}<Loader2 size={13} class="animate-spin" />{:else}<Plus size={14} />{/if} Create server
                  </button>
                {:else if inst}
                  <button class="btn btn-secondary btn-sm !text-fable-300" disabled on:click={() => openDetail(hit)}><Check size={13} /> Installed</button>
                {:else}
                  <button
                    class="btn btn-primary btn-sm"
                    disabled={busy || !canInstall(hit)}
                    title={installDisabledReason(hit)}
                    on:click={() => quickInstall(hit)}
                  >
                    {#if busy}<Loader2 size={13} class="animate-spin" />{:else}<Download size={13} />{/if} Install
                  </button>
                {/if}
                <button class="btn btn-secondary btn-sm" on:click={() => openDetail(hit)}>Details</button>
              </div>
              {#if !canInstall(hit) && hit.projectType !== "modpack"}
                <span class="hidden max-w-[200px] text-right text-[10.5px] leading-snug text-slate-600 sm:block">{installDisabledReason(hit)}</span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
      {#if hits.length < total}
        <div class="flex items-center justify-center border-t border-ink-700/60 bg-ink-900/30 px-4 py-3">
          <button class="btn btn-secondary btn-sm" disabled={loadingMore} on:click={() => search(false)}>
            {#if loadingMore}<Loader2 size={13} class="animate-spin" />{:else}<ChevronDown size={13} />{/if}
            Load more ({hits.length} of {formatNumber(total)})
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>

<!-- Detail drawer -->
{#if drawerOpen}
  <div class="fixed inset-0 z-40 flex justify-end">
    <button type="button" tabindex="-1" aria-label="Close details" class="absolute inset-0 h-full w-full cursor-default border-0 bg-black/60 p-0 backdrop-blur-[2px]" on:click={closeDrawer}></button>
    <aside class="relative flex h-full w-full max-w-[600px] animate-slide-left flex-col border-l border-ink-600/80 bg-ink-850 shadow-pop">
      <!-- Drawer header -->
      <div class="shrink-0 border-b border-ink-700/70 px-5 pb-4 pt-4">
        <div class="flex items-start gap-3.5">
          {#if detailProject?.iconUrl}
            <img src={detailProject.iconUrl} alt="" class="h-14 w-14 shrink-0 rounded-2xl bg-ink-900 object-cover ring-1 ring-ink-600" />
          {:else}
            <div class="flex h-14 w-14 shrink-0 items-center justify-center rounded-2xl bg-ink-750 text-slate-500 ring-1 ring-ink-600"><Package size={24} /></div>
          {/if}
          <div class="min-w-0 flex-1">
            <div class="flex items-start justify-between gap-3">
              <div class="min-w-0">
                <h2 class="truncate text-lg font-bold text-white">{detailProject?.title || "Loading…"}</h2>
                <div class="mt-0.5 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[11.5px] text-slate-500">
                  {#if detailProject?.author}<span class="inline-flex items-center gap-1"><User size={11} /> {detailProject.author}</span>{/if}
                  {#if detailProject?.downloads != null}<span class="inline-flex items-center gap-1"><Download size={11} /> {formatNumber(detailProject.downloads)}</span>{/if}
                  {#if detailProject?.follows != null}<span class="inline-flex items-center gap-1"><Heart size={11} /> {formatNumber(detailProject.follows)}</span>{/if}
                  {#if detailProject?.license}<span>{detailProject.license}</span>{/if}
                </div>
              </div>
              <button class="btn-icon -mr-1 -mt-1" on:click={closeDrawer} aria-label="Close details"><X size={18} /></button>
            </div>
            {#if detailProject?.description}<p class="mt-2.5 text-xs leading-relaxed text-slate-400">{detailProject.description}</p>{/if}
            {#if detailProject?.categories?.length || detailProject?.loaders?.length}
              <div class="mt-2.5 flex flex-wrap gap-1.5">
                {#each (detailProject?.categories || []).slice(0, 6) as c}<span class="rounded-md bg-ink-750 px-1.5 py-0.5 text-[10.5px] text-slate-400">{c.replace(/-/g, " ")}</span>{/each}
                {#each (detailProject?.loaders || []).slice(0, 4) as l}<span class="rounded-md bg-ink-750 px-1.5 py-0.5 text-[10.5px] text-slate-500">{l}</span>{/each}
              </div>
            {/if}
            {#if detailProject && !detailLoading}
              <div class="mt-3 flex flex-wrap gap-1.5">
                {#if detailProject.sourceUrl}<button class="chip hover:text-slate-200" on:click={() => openExternal(detailProject.sourceUrl)}><Link2 size={11} /> Source</button>{/if}
                {#if detailProject.issuesUrl}<button class="chip hover:text-slate-200" on:click={() => openExternal(detailProject.issuesUrl)}><ExternalLink size={11} /> Issues</button>{/if}
                {#if detailProject.wikiUrl}<button class="chip hover:text-slate-200" on:click={() => openExternal(detailProject.wikiUrl)}>Wiki</button>{/if}
                {#if detailProject.discordUrl}<button class="chip hover:text-slate-200" on:click={() => openExternal(detailProject.discordUrl)}>Discord</button>{/if}
              </div>
            {/if}
          </div>
        </div>
      </div>

      <!-- Drawer tabs -->
      <div class="flex shrink-0 gap-1 border-b border-ink-700/70 px-5 pt-2">
        <button class="tab-btn {detailTab === 'about' ? 'tab-btn-active' : ''}" on:click={() => (detailTab = "about")}><FileText size={13} /> About</button>
        <button class="tab-btn {detailTab === 'versions' ? 'tab-btn-active' : ''}" on:click={() => (detailTab = "versions")}><Layers size={13} /> Versions {#if detailVersions.length}<span class="rounded bg-ink-750 px-1.5 py-0.5 text-[10px] text-slate-400">{detailVersions.length}</span>{/if}</button>
      </div>

      <!-- Drawer body -->
      <div class="scroll-area px-5 py-4">
        {#if detailError}
          <div class="rounded-xl border border-red-500/25 bg-red-500/5 p-5 text-center">
            <AlertTriangle size={20} class="mx-auto mb-2 text-red-400" />
            <p class="text-sm text-slate-200">Could not load project details</p>
            <p class="mt-1 break-words text-xs text-slate-500">{detailError}</p>
          </div>
        {:else if detailLoading}
          <div class="space-y-3">
            <div class="h-4 w-2/3 skeleton"></div>
            <div class="h-3 w-full skeleton"></div>
            <div class="h-3 w-11/12 skeleton"></div>
            <div class="h-3 w-4/5 skeleton"></div>
            <div class="h-28 w-full skeleton"></div>
          </div>
        {:else if detailTab === "about"}
          {#if detailMarkdown}
            <!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
            <div class="md-body" on:click={onMdClick}>{@html detailMarkdown}</div>
          {:else}
            <p class="text-sm text-slate-500">No description was provided for this project.</p>
          {/if}
        {:else}
          {#if !detailVersions.length}
            <p class="py-8 text-center text-sm text-slate-500">No versions published yet.</p>
          {:else}
            <div class="space-y-2">
              {#each detailVersions as v (v.id)}
                {@const compat = effectiveProjectType === "modpack" ? !!packLoaderOf(v) : versionCompatible(v, server, effectiveProjectType)}
                <button
                  class="flex w-full items-start gap-3 rounded-xl border px-3.5 py-3 text-left transition-colors {detailSelectedVersionId === v.id ? 'border-fable-500/50 bg-fable-500/[0.06]' : 'border-ink-700 bg-ink-900/40 hover:border-ink-500 hover:bg-ink-800/60'}"
                  on:click={() => (detailSelectedVersionId = v.id)}
                >
                  <span class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border {detailSelectedVersionId === v.id ? 'border-fable-400 bg-fable-500' : 'border-ink-500'}">
                    {#if detailSelectedVersionId === v.id}<span class="h-1.5 w-1.5 rounded-full bg-ink-950"></span>{/if}
                  </span>
                  <div class="min-w-0 flex-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <span class="text-[13px] font-semibold text-slate-100">{v.versionNumber}</span>
                      <span class="badge {v.versionType === 'release' ? 'bg-fable-500/10 text-fable-400' : v.versionType === 'beta' ? 'bg-amberx-400/10 text-amberx-400' : 'bg-red-500/10 text-red-300'}">{v.versionType}</span>
                      {#if server || effectiveProjectType === "modpack"}
                        {#if compat}<span class="badge bg-fable-500/10 text-fable-400"><Check size={10} /> Compatible</span>{:else}<span class="badge bg-amberx-400/10 text-amberx-400">Incompatible</span>{/if}
                      {/if}
                    </div>
                    <p class="mt-0.5 truncate text-xs text-slate-400">{v.name}</p>
                    <div class="mt-1.5 flex flex-wrap gap-x-2.5 gap-y-1 text-[10.5px] text-slate-500">
                      <span>{formatDate(v.datePublished, false)}</span>
                      <span>{formatNumber(v.downloads)} downloads</span>
                      <span>{v.gameVersions?.slice(0, 3).join(", ")}{v.gameVersions?.length > 3 ? ` +${v.gameVersions.length - 3}` : ""}</span>
                      <span>{v.loaders?.join(", ")}</span>
                    </div>
                  </div>
                </button>
              {/each}
            </div>
          {/if}
        {/if}
      </div>

      <!-- Install bar -->
      <div class="shrink-0 border-t border-ink-700/70 bg-ink-900/60 px-5 py-4">
        {#if detailLoading}
          <div class="h-8 skeleton"></div>
        {:else if detailError}
          <p class="text-center text-xs text-slate-500">Unable to install until project details load.</p>
        {:else}
          <div class="mb-2.5">
            <label class="label" for="detail-version">Version to install</label>
            <select id="detail-version" class="select input-sm" bind:value={detailSelectedVersionId}>
              {#each detailVersions as v (v.id)}
                <option value={v.id}>{versionOptionLabel(v)}</option>
              {/each}
            </select>
          </div>
          {#if selectedVersion}
            <div class="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-slate-500">
              {#if selectedFile}<span class="inline-flex items-center gap-1"><FileText size={11} /> {selectedFile.filename}</span>{/if}
              {#if requiredDeps.length}<span class="inline-flex items-center gap-1 text-sky-300"><Boxes size={11} /> {requiredDeps.length} required dependenc{requiredDeps.length === 1 ? "y" : "ies"} auto-installed</span>{/if}
              {#if server && effectiveProjectType !== "modpack" && selectedVersion && !selectedCompatible && !drawerInstalled}
                <span class="inline-flex items-center gap-1 text-amberx-400"><AlertTriangle size={11} /> Not marked compatible with {server.mcVersion} / {server.loader}</span>
              {/if}
            </div>
          {/if}
          {#if server && effectiveProjectType !== "modpack"}
            <div class="mb-2.5 flex items-center justify-between gap-2 rounded-lg border border-ink-700/70 bg-ink-850 px-3 py-2 text-xs">
              <span class="min-w-0 truncate text-slate-400">Target: <span class="font-medium text-slate-200">{server.name}</span> <span class="text-slate-600">· {loaderName(server.loader)} {server.mcVersion}</span></span>
              {#if selectedCompatible}<span class="shrink-0 text-[11px] font-medium text-fable-400">Compatible</span>{/if}
            </div>
          {/if}
          {#if effectiveProjectType === "modpack" && selectedVersion}
            <div class="mb-2.5 rounded-lg border border-ink-700/70 bg-ink-850 px-3 py-2 text-[11.5px] leading-relaxed text-slate-400">
              Creates a new server with <span class="font-medium text-slate-200">{loaderName(packLoaderOf(selectedVersion))} {packLoaderOf(selectedVersion) ? `(${selectedVersion.gameVersions?.[0] || "?"})` : ""}</span>. You can pick memory, Java and the server name in the next step.
            </div>
          {/if}
          <button class="btn btn-primary w-full" disabled={drawerDisabled} on:click={detailAction}>
            {#if installing}<Loader2 size={15} class="animate-spin" />{:else if effectiveProjectType === "modpack"}<Plus size={15} />{:else}<Download size={15} />{/if}
            {drawerLabel}
          </button>
        {/if}
      </div>
    </aside>
  </div>
{/if}
