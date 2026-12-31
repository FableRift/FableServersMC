<script>
  import {
    LayoutDashboard, Compass, Settings, Plus, Play, Square, Loader2, Cpu, Sparkles, Cloud,
  } from "lucide-svelte";
  import { servers, runtimes, meta, route, navigate, openWizard, toast } from "../stores.js";
  import { api } from "../api.js";
  import { loaderName } from "../loaders.js";

  let busy = {};

  $: sortedServers = [...$servers].sort((a, b) => {
    const ra = rank($runtimes[a.id]?.status);
    const rb = rank($runtimes[b.id]?.status);
    if (ra !== rb) return rb - ra;
    return a.name.localeCompare(b.name);
  });
  $: runningCount = $servers.filter((s) => ["running", "starting", "stopping", "restarting"].includes($runtimes[s.id]?.status)).length;

  function rank(status) {
    return { running: 4, starting: 3, stopping: 3, crashed: 2, stopped: 1 }[status] || 1;
  }

  function isActive(id) {
    return ["running", "starting", "stopping", "restarting"].includes($runtimes[id]?.status);
  }

  async function quickToggle(e, s) {
    e.stopPropagation();
    if (busy[s.id]) return;
    const status = $runtimes[s.id]?.status || "stopped";
    busy = { ...busy, [s.id]: true };
    try {
      if (status === "running" || status === "starting") {
        await api.stopServer(s.id);
      } else if (status === "stopped" || status === "crashed") {
        await api.startServer(s.id);
      }
    } catch (err) {
      toast(String(err?.message || err), "error", s.name);
    } finally {
      busy = { ...busy, [s.id]: false };
    }
  }

  function openServer(s) {
    const cur = $route;
    if (cur.name === "server" && cur.serverId === s.id) return;
    navigate({ name: "server", serverId: s.id, tab: "overview" });
  }
</script>

<aside class="flex h-full w-[250px] shrink-0 flex-col border-r border-ink-800 bg-ink-900">
  <!-- Brand -->
  <div class="flex h-16 shrink-0 items-center gap-2.5 px-4">
    <img src="/logo.png" alt="" class="h-9 w-9 rounded-xl shadow-[0_6px_18px_-6px_rgba(69,216,124,0.55)]" />
    <div class="leading-tight">
      <div class="text-[15px] font-bold tracking-tight text-white">Fable <span class="font-medium text-slate-400">Servers</span></div>
      <div class="text-[10px] font-medium uppercase tracking-[0.16em] text-slate-600">Minecraft control</div>
    </div>
  </div>

  <!-- Primary navigation -->
  <nav class="space-y-0.5 px-3 pb-3 pt-1">
    <button class="nav-item {$route.name === 'dashboard' ? 'nav-item-active' : ''}" on:click={() => navigate({ name: "dashboard" })}>
      <LayoutDashboard size={16} /> Dashboard
    </button>
    <button class="nav-item {$route.name === 'cloud' ? 'nav-item-active' : ''}" on:click={() => navigate({ name: "cloud" })}>
      <Cloud size={16} /> Cloud sync
    </button>
    <button class="nav-item {$route.name === 'discover' ? 'nav-item-active' : ''}" on:click={() => navigate({ name: "discover", tab: "mod" })}>
      <Compass size={16} /> Discover content
    </button>
  </nav>

  <!-- Servers -->
  <div class="flex min-h-0 flex-1 flex-col border-t border-ink-800/80 pt-3">
    <div class="flex items-center justify-between px-4 pb-2">
      <span class="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-slate-600">Your servers <span class="ml-0.5 text-slate-700">{ $servers.length }</span></span>
      <button class="flex h-6 w-6 items-center justify-center rounded-md text-slate-500 transition-colors hover:bg-ink-750 hover:text-fable-400" on:click={() => openWizard()} title="Create a new server" aria-label="Create a new server">
        <Plus size={15} />
      </button>
    </div>

    <div class="scroll-area px-2.5 pb-2">
      {#if $servers.length === 0}
        <div class="mx-1.5 mt-1 rounded-xl border border-dashed border-ink-700 px-3 py-4 text-center">
          <p class="text-xs leading-relaxed text-slate-500">No servers yet. Create one and start playing in under a minute.</p>
          <button class="btn btn-secondary btn-sm mt-2.5 w-full" on:click={() => openWizard()}><Plus size={13} /> New server</button>
        </div>
      {:else}
        {#each sortedServers as s (s.id)}
          {@const status = $runtimes[s.id]?.status || "stopped"}
          <div
            class="group relative mb-0.5 flex cursor-pointer items-center gap-2.5 rounded-lg px-2.5 py-2 transition-colors {$route.name === 'server' && $route.serverId === s.id ? 'bg-ink-750' : 'hover:bg-ink-800/70'}"
            role="button"
            tabindex="0"
            on:click={() => openServer(s)}
            on:keydown={(e) => e.key === "Enter" && openServer(s)}
          >
            <span class="relative flex h-2 w-2 shrink-0">
              {#if status === "running"}<span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-fable-400 opacity-30"></span>{/if}
              <span class="relative inline-flex h-2 w-2 rounded-full {status === 'running' ? 'bg-fable-400' : status === 'starting' || status === 'stopping' || status === 'restarting' ? 'animate-pulse-dot bg-amberx-400' : status === 'crashed' ? 'bg-red-400' : 'bg-slate-600'}"></span>
            </span>
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-medium {$route.name === 'server' && $route.serverId === s.id ? 'text-white' : 'text-slate-300 group-hover:text-white'}">{s.name}</div>
              <div class="truncate text-[10.5px] text-slate-600">{loaderName(s.loader)} · {s.mcVersion}</div>
            </div>
            {#if busy[s.id]}
              <Loader2 size={14} class="shrink-0 animate-spin text-slate-500" />
            {:else}
              <button
                class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-slate-500 opacity-0 transition-all hover:bg-ink-700 group-hover:opacity-100 {isActive(s.id) ? 'hover:text-amberx-400' : 'hover:text-fable-400'} {$route.name === 'server' && $route.serverId === s.id ? 'opacity-100' : ''}"
                title={isActive(s.id) ? "Stop server" : "Start server"}
                aria-label={isActive(s.id) ? "Stop server" : "Start server"}
                disabled={status === "stopping"}
                on:click={(e) => quickToggle(e, s)}
              >
                {#if status === "running" || status === "starting"}<Square size={11} fill="currentColor" />{:else}<Play size={13} fill="currentColor" />{/if}
              </button>
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  </div>

  <!-- Footer -->
  <div class="shrink-0 border-t border-ink-800/80 p-3">
    <button class="nav-item mb-1.5 {$route.name === 'settings' ? 'nav-item-active' : ''}" on:click={() => navigate({ name: "settings" })}>
      <Settings size={16} /> Settings
    </button>
    <div class="flex items-center justify-between rounded-lg bg-ink-850/70 px-2.5 py-2 text-[10.5px] text-slate-600">
      <span class="inline-flex items-center gap-1.5"><Cpu size={11} /> {$meta?.java?.length ?? 0} Java runtime{$meta?.java?.length === 1 ? "" : "s"}</span>
      <span class="inline-flex items-center gap-1 {runningCount ? 'text-fable-400' : ''}"><Sparkles size={11} /> {runningCount} running</span>
    </div>
  </div>
</aside>
