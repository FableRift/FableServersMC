<script>
  import { onMount } from "svelte";
  import { Compass, Server, Plus, Download, Info, ChevronDown, Loader2, Sparkles, CheckCircle2 } from "lucide-svelte";
  import ModrinthBrowser from "../lib/components/ModrinthBrowser.svelte";
  import LoaderBadge from "../lib/components/LoaderBadge.svelte";
  import { servers, meta, route, navigate, openWizard } from "../lib/stores.js";
  import { api } from "../lib/api.js";
  import { loaderName } from "../lib/loaders.js";

  let initialized = false;
  let selectedServerId = "";
  let serverItems = [];
  let loadingInstalled = false;
  let lastTarget = "unset";
  let lastAutoType = null;

  $: targetServer = $servers.find((s) => s.id === selectedServerId) || null;
  $: activeType = ["mod", "plugin", "modpack", "resourcepack", "datapack"].includes($route.tab) ? $route.tab : "mod";
  $: if (initialized && selectedServerId && !$servers.some((s) => s.id === selectedServerId)) {
    selectedServerId = "";
  }
  $: if (initialized && selectedServerId !== lastTarget) {
    lastTarget = selectedServerId;
    if (selectedServerId) loadInstalled(selectedServerId);
    else serverItems = [];
  }
  $: if (initialized && activeType !== lastAutoType) {
    lastAutoType = activeType;
    ensureTargetForType();
  }

  onMount(() => {
    let saved = "";
    try { saved = localStorage.getItem("fable.discoverTarget") || ""; } catch {}
    const list = $servers;
    const savedServer = list.find((s) => s.id === saved);
    if (savedServer && supportsType(savedServer, activeType) && activeType !== "modpack") selectedServerId = savedServer.id;
    else if (activeType === "modpack" && savedServer) selectedServerId = savedServer.id;
    else {
      const best = list.find((s) => supportsType(s, activeType));
      selectedServerId = best ? best.id : (activeType === "modpack" ? (list[0]?.id || "") : "");
    }
    initialized = true;
    lastAutoType = activeType;
    lastTarget = "unset";
    if (selectedServerId) loadInstalled(selectedServerId);
  });

  function supportsType(server, type) {
    if (!server) return false;
    if (type === "modpack") return true;
    if (type === "mod") return ["fabric", "quilt", "forge", "neoforge"].includes(server.loader);
    if (type === "plugin") return ["paper", "purpur", "folia", "velocity", "waterfall", "bungeecord"].includes(server.loader);
    return !["velocity", "waterfall", "bungeecord"].includes(server.loader);
  }

  // When switching content type, point the installer at a server that actually supports it.
  function ensureTargetForType() {
    if (activeType === "modpack") return;
    const current = $servers.find((s) => s.id === selectedServerId);
    if (current && supportsType(current, activeType)) return;
    const next = $servers.find((s) => supportsType(s, activeType));
    selectedServerId = next ? next.id : "";
    try { localStorage.setItem("fable.discoverTarget", selectedServerId); } catch {}
  }

  async function loadInstalled(serverId) {
    loadingInstalled = true;
    try {
      const items = await api.listContent(serverId);
      if (selectedServerId === serverId) serverItems = items;
    } catch {
      if (selectedServerId === serverId) serverItems = [];
    } finally {
      loadingInstalled = false;
    }
  }

  function chooseServer(e) {
    selectedServerId = e.currentTarget.value;
    try { localStorage.setItem("fable.discoverTarget", selectedServerId); } catch {}
  }

  async function handleInstalled() {
    if (selectedServerId) await loadInstalled(selectedServerId);
  }

  function onTypeChange(e) {
    navigate({ name: "discover", tab: e.detail });
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1320px] px-6 py-7 lg:px-8">
    <!-- Header -->
    <div class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <div class="mb-1.5 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.16em] text-fable-400">
          <span class="h-1 w-1 rounded-full bg-fable-400"></span> Modrinth integration
        </div>
        <h1 class="text-2xl font-bold tracking-tight text-white sm:text-[28px]">Discover content</h1>
        <p class="mt-1 max-w-2xl text-sm text-slate-500">Browse thousands of mods, plugins, server modpacks, data packs and resource packs. Fable picks compatible files, resolves dependencies and installs everything for you.</p>
      </div>
      <button class="btn btn-secondary" on:click={() => openWizard()}>
        <Plus size={15} /> New server
      </button>
    </div>

    <!-- Target server selector -->
    <div class="card relative mb-5 overflow-hidden p-4">
      <div class="pointer-events-none absolute -right-16 -top-16 h-40 w-40 rounded-full bg-fable-500/8 blur-2xl"></div>
      <div class="relative flex flex-col gap-3 lg:flex-row lg:items-center">
        <div class="flex items-center gap-3">
          <div class="icon-box text-fable-400"><Download size={17} /></div>
          <div>
            <div class="text-[13px] font-semibold text-slate-100">Install to server</div>
            <div class="text-[11.5px] text-slate-500">Compatibility filters and one-click installs target this server.</div>
          </div>
        </div>
        <div class="flex flex-1 flex-wrap items-center gap-2 lg:justify-end">
          {#if $servers.length === 0}
            <span class="text-xs text-slate-500">You don't have any servers yet.</span>
            <button class="btn btn-primary btn-sm" on:click={() => openWizard()}><Plus size={13} /> Create a server</button>
          {:else}
            <div class="relative min-w-[240px] flex-1 sm:max-w-xs">
              <select class="select input-sm !py-2.5 pr-9 font-medium" value={selectedServerId} on:change={chooseServer} aria-label="Target server">
                <option value="">Browse only (no target server)</option>
                {#each $servers as s (s.id)}
                  <option value={s.id}>{s.name} — {loaderName(s.loader)} {s.mcVersion}</option>
                {/each}
              </select>
            </div>
            {#if targetServer}
              <div class="flex flex-wrap items-center gap-1.5">
                <span class="chip !border-fable-500/25 !bg-fable-500/[0.07] !text-fable-300"><LoaderBadge loader={targetServer.loader} size="sm" /> {loaderName(targetServer.loader)}</span>
                <span class="chip">MC {targetServer.mcVersion}</span>
                {#if loadingInstalled}<span class="chip"><Loader2 size={11} class="animate-spin" /> Loading installed…</span>{:else if serverItems.length}<span class="chip"><CheckCircle2 size={11} class="text-fable-400" /> {serverItems.length} installed</span>{/if}
              </div>
            {:else}
              <span class="inline-flex items-center gap-1.5 text-xs text-amberx-400"><Info size={13} /> Pick a server above to install content.</span>
            {/if}
          {/if}
        </div>
      </div>
      {#if activeType === "modpack"}
        <div class="relative mt-3 flex items-start gap-2 rounded-lg border border-violet-400/20 bg-violet-400/5 px-3 py-2 text-[11.5px] leading-relaxed text-violet-200">
          <Sparkles size={13} class="mt-0.5 shrink-0 text-violet-300" />
          <span>Modpacks always create a <span class="font-medium">new server</span> — Fable reads the pack manifest, installs the right mod loader and Minecraft version, then adds every server-side mod and override. Your target server selection isn't needed for modpacks.</span>
        </div>
      {/if}
    </div>

    <ModrinthBrowser
      server={targetServer}
      projectType={activeType}
      showTypeTabs={true}
      installed={serverItems}
      onInstalled={handleInstalled}
      on:typeChange={onTypeChange}
    />
  </div>
</div>
