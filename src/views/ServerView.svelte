<script>
  import {
    LayoutDashboard, Terminal, Boxes, FolderOpen, SlidersHorizontal, Users, Archive, CalendarClock,
    Settings, Play, Square, RotateCw, Skull, Copy, Check, ChevronRight, AlertTriangle, Loader2, Power,
  } from "lucide-svelte";
  import { servers, runtimes, meta, route, navigate, toast, appReady, formatUptime } from "../lib/stores.js";
  import { api, copyText } from "../lib/api.js";
  import { loaderName, loaderAccent } from "../lib/loaders.js";
  import LoaderBadge from "../lib/components/LoaderBadge.svelte";
  import StatusPill from "../lib/components/StatusPill.svelte";
  import OverviewTab from "./server/OverviewTab.svelte";
  import ConsoleTab from "./server/ConsoleTab.svelte";
  import ContentTab from "../lib/components/ContentTab.svelte";
  import FilesTab from "./server/FilesTab.svelte";
  import PropertiesTab from "./server/PropertiesTab.svelte";
  import PlayersTab from "./server/PlayersTab.svelte";
  import BackupsTab from "./server/BackupsTab.svelte";
  import AutomationTab from "./server/AutomationTab.svelte";
  import SettingsTab from "./server/SettingsTab.svelte";

  const TABS = [
    { id: "overview", label: "Overview", icon: LayoutDashboard },
    { id: "console", label: "Console", icon: Terminal },
    { id: "content", label: "Content", icon: Boxes },
    { id: "files", label: "Files", icon: FolderOpen },
    { id: "properties", label: "Properties", icon: SlidersHorizontal },
    { id: "players", label: "Players", icon: Users },
    { id: "backups", label: "Backups", icon: Archive },
    { id: "automation", label: "Automation", icon: CalendarClock },
    { id: "settings", label: "Settings", icon: Settings },
  ];

  let busy = false;
  let copied = false;
  let copyTimer = null;

  $: server = $servers.find((s) => s.id === $route.serverId) || null;
  $: tab = TABS.some((t) => t.id === $route.tab) ? $route.tab : "overview";
  $: rt = server ? $runtimes[server.id] || { status: "stopped", players: [], uptimeSecs: 0 } : { status: "stopped" };
  $: status = rt.status || "stopped";
  $: active = ["starting", "running", "stopping", "restarting"].includes(status);
  $: canStart = status === "stopped" || status === "crashed";
  $: address = server ? `${$meta?.localIp || "127.0.0.1"}:${server.port}` : "";
  $: accent = server ? loaderAccent(server.loader) : "#45d87c";
  $: initials = server ? initialsOf(server.name) : "?";

  function initialsOf(name) {
    const parts = String(name || "?").trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return "?";
    if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
    return (parts[0][0] + parts[1][0]).toUpperCase();
  }

  function setTab(id) {
    if (!server) return;
    navigate({ name: "server", serverId: server.id, tab: id });
  }

  async function start() {
    if (busy || !server) return;
    busy = true;
    try {
      await api.startServer(server.id);
    } catch (e) {
      toast(String(e?.message || e), "error", `${server.name} could not start`, 9000);
    } finally {
      busy = false;
    }
  }

  async function stop() {
    if (busy || !server) return;
    busy = true;
    try {
      await api.stopServer(server.id);
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not stop server", 7000);
    } finally {
      busy = false;
    }
  }

  async function restart() {
    if (busy || !server) return;
    busy = true;
    try {
      await api.restartServer(server.id);
      toast("Restart requested. The server will be back shortly.", "info", server.name);
      setTimeout(() => (busy = false), 1600);
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not restart server", 7000);
      busy = false;
    }
  }

  async function forceKill() {
    if (!server) return;
    try {
      await api.killServer(server.id);
      toast("Server process was force killed.", "warn");
    } catch (e) {
      toast(String(e?.message || e), "error");
    }
  }

  async function copyAddress() {
    const ok = await copyText(address);
    if (ok) {
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 1600);
    } else {
      toast("Could not copy to clipboard.", "warn");
    }
  }
</script>

{#if !server}
  {#if !$appReady}
    <div class="flex h-full items-center justify-center text-slate-500"><Loader2 size={22} class="animate-spin" /></div>
  {:else}
    <div class="flex h-full flex-col items-center justify-center px-6 text-center">
      <div class="flex h-12 w-12 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-slate-500"><AlertTriangle size={22} /></div>
      <h2 class="mt-4 text-lg font-semibold text-white">Server not found</h2>
      <p class="mt-1 max-w-sm text-sm text-slate-500">This server doesn't exist anymore or was removed.</p>
      <button class="btn btn-primary mt-4" on:click={() => navigate({ name: "dashboard" })}>Back to dashboard</button>
    </div>
  {/if}
{:else}
  <div class="flex h-full min-h-0 flex-col">
    <!-- Server header -->
    <div class="shrink-0 border-b border-ink-800 bg-ink-900/60 px-6 pb-0 pt-5">
      <div class="mx-auto max-w-[1440px]">
        <div class="mb-3 flex items-center gap-1.5 text-[11.5px] text-slate-600">
          <button class="transition-colors hover:text-slate-400" on:click={() => navigate({ name: "dashboard" })}>Dashboard</button>
          <ChevronRight size={12} />
          <span class="text-slate-400">{server.name}</span>
        </div>
        <div class="flex flex-wrap items-start justify-between gap-4">
          <div class="flex min-w-0 items-start gap-3.5">
            <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl text-base font-bold" style="color:{accent}; background:{accent}16; box-shadow: inset 0 0 0 1px {accent}35;">
              {initials}
            </div>
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
                <h1 class="truncate text-xl font-bold tracking-tight text-white">{server.name}</h1>
                <StatusPill {status} />
              </div>
              <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-xs text-slate-500">
                <span class="inline-flex items-center gap-1.5"><LoaderBadge loader={server.loader} size="sm" /> {loaderName(server.loader)}{#if server.loaderVersion}<span class="text-slate-600">·</span><span class="max-w-[160px] truncate">{server.loaderVersion}</span>{/if}</span>
                <span class="text-slate-700">|</span>
                <span>Minecraft <span class="text-slate-300">{server.mcVersion}</span></span>
                <span class="text-slate-700">|</span>
                <button class="group inline-flex items-center gap-1.5 rounded-md px-1.5 py-0.5 font-mono text-[11.5px] text-slate-300 transition-colors hover:bg-ink-750 hover:text-white" on:click={copyAddress} title="Copy server address">
                  {address}
                  {#if copied}<Check size={12} class="text-fable-400" />{:else}<Copy size={11} class="text-slate-600 group-hover:text-slate-300" />{/if}
                </button>
                {#if active}
                  <span class="text-slate-700">|</span>
                  <span class="inline-flex items-center gap-1.5"><Users size={12} /> {rt.players?.length || 0} online</span>
                  {#if status === "running"}<span class="text-slate-700">|</span><span>{formatUptime(rt.uptimeSecs || 0)}</span>{/if}
                {/if}
              </div>
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            {#if busy || status === "stopping" || status === "starting"}
              <span class="inline-flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-800 px-3.5 py-2 text-[13px] font-medium text-slate-300">
                <Loader2 size={14} class="animate-spin text-fable-400" />
                {#if status === "starting"}Starting…{:else if status === "stopping"}Stopping…{:else if busy}Working…{/if}
              </span>
            {:else if canStart}
              <button class="btn btn-primary" on:click={start}><Play size={15} fill="currentColor" /> Start server</button>
            {:else if status === "running" || status === "restarting"}
              <button class="btn btn-amber" on:click={stop}><Square size={13} fill="currentColor" /> Stop</button>
              <button class="btn btn-secondary" on:click={restart} title="Gracefully restart the server"><RotateCw size={14} /> Restart</button>
            {/if}
            {#if active && status !== "stopping"}
              <button class="btn-icon hover:!bg-red-500/10 hover:!text-red-400" on:click={forceKill} title="Force kill (use if the server won't stop)"><Skull size={16} /></button>
            {/if}
          </div>
        </div>

        <!-- Tabs -->
        <div class="mt-4 flex items-center gap-1 overflow-x-auto">
          {#each TABS as t}
            <button class="tab-btn {tab === t.id ? 'tab-btn-active' : ''}" on:click={() => setTab(t.id)}>
              <svelte:component this={t.icon} size={14} />
              {t.label}
            </button>
          {/each}
        </div>
      </div>
    </div>

    <!-- Tab content -->
    <div class="flex min-h-0 flex-1 flex-col">
      {#key server.id + ":" + tab}
        {#if tab === "overview"}
          <OverviewTab {server} />
        {:else if tab === "console"}
          <ConsoleTab {server} />
        {:else if tab === "content"}
          <ContentTab {server} />
        {:else if tab === "files"}
          <FilesTab {server} />
        {:else if tab === "properties"}
          <PropertiesTab {server} />
        {:else if tab === "players"}
          <PlayersTab {server} />
        {:else if tab === "backups"}
          <BackupsTab {server} />
        {:else if tab === "automation"}
          <AutomationTab {server} />
        {:else if tab === "settings"}
          <SettingsTab {server} />
        {/if}
      {/key}
    </div>
  </div>
{/if}
