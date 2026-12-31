<script>
  import {
    Plus, Play, Square, RotateCw, Terminal, ArrowUpRight, Users, Cpu, MemoryStick, Server,
    FileArchive, Compass, Clock, Loader2, Activity, Layers, ChevronRight, Rocket, Boxes, Laptop, FolderOpen,
  } from "lucide-svelte";
  import LoaderBadge from "../lib/components/LoaderBadge.svelte";
  import StatusPill from "../lib/components/StatusPill.svelte";
  import {
    servers, runtimes, stats, meta, navigate, openWizard, toast, formatUptime, formatBytes,
  } from "../lib/stores.js";
  import { api, pickFiles } from "../lib/api.js";
  import { loaderName, loaderAccent } from "../lib/loaders.js";

  let busy = {};

  $: serverList = [...$servers].sort((a, b) => {
    const ra = rank($runtimes[a.id]?.status);
    const rb = rank($runtimes[b.id]?.status);
    if (ra !== rb) return rb - ra;
    return a.name.localeCompare(b.name);
  });
  $: activeServers = $servers.filter((s) => isActive($runtimes[s.id]?.status));
  $: running = $servers.filter((s) => $runtimes[s.id]?.status === "running");
  $: totalPlayers = activeServers.reduce((sum, s) => sum + ($stats[s.id]?.players?.length ?? $runtimes[s.id]?.players?.length ?? 0), 0);
  $: memUsed = activeServers.reduce((sum, s) => sum + ($stats[s.id]?.memoryBytes ?? 0), 0);
  $: memAllocated = activeServers.reduce((sum, s) => sum + (s.memoryMaxMb || 0), 0);
  $: cpuValues = running.map((s) => $stats[s.id]?.cpuPercent ?? 0);
  $: avgCpu = cpuValues.length ? cpuValues.reduce((a, b) => a + b, 0) / cpuValues.length : 0;
  $: modpackCount = $servers.filter((s) => s.modpack).length;

  function rank(status) {
    return { running: 4, starting: 3, stopping: 3, crashed: 2, stopped: 1 }[status] || 1;
  }
  function isActive(status) {
    return ["starting", "running", "stopping", "restarting"].includes(status);
  }
  function statusOf(s) {
    return $runtimes[s.id]?.status || "stopped";
  }
  function initials(name) {
    const parts = String(name || "?").trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return "?";
    if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
    return (parts[0][0] + parts[1][0]).toUpperCase();
  }
  function barColor(pct, kind = "cpu") {
    if (pct >= 90) return "bg-red-400";
    if (pct >= 70) return "bg-amberx-400";
    return kind === "mem" ? "bg-sky-400" : "bg-fable-400";
  }

  async function act(e, s, action) {
    e.stopPropagation();
    if (busy[s.id]) return;
    busy = { ...busy, [s.id]: true };
    try {
      if (action === "start") await api.startServer(s.id);
      else if (action === "stop") await api.stopServer(s.id);
      else if (action === "restart") await api.restartServer(s.id);
    } catch (err) {
      toast(String(err?.message || err), "error", s.name, 8000);
    } finally {
      busy = { ...busy, [s.id]: false };
    }
  }

  async function importModpack() {
    try {
      const picked = await pickFiles({ title: "Choose a .mrpack modpack", filters: [{ name: "Modrinth modpack", extensions: ["mrpack"] }] });
      if (!picked) return;
      const path = Array.isArray(picked) ? picked[0] : picked;
      openWizard({ mode: "import", path });
    } catch (e) {
      toast(String(e?.message || e), "error");
    }
  }

  function open(s, tab = "overview") {
    navigate({ name: "server", serverId: s.id, tab });
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1440px] px-6 py-7 lg:px-8">
    <!-- Header -->
    <div class="mb-7 flex flex-wrap items-end justify-between gap-4">
      <div>
        <div class="mb-1.5 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.16em] text-fable-400">
          <span class="h-1 w-1 rounded-full bg-fable-400"></span> Command center
        </div>
        <h1 class="text-2xl font-bold tracking-tight text-white sm:text-[28px]">Dashboard</h1>
        <p class="mt-1 text-sm text-slate-500">Manage every server, mod, modpack and backup from one place.</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <button class="btn btn-secondary" on:click={importModpack} title="Import a Modrinth .mrpack file as a new server">
          <FileArchive size={15} /> Import .mrpack
        </button>
        <button class="btn btn-secondary" on:click={() => openWizard({ mode: "launcher" })} title="Import a Prism Launcher or ATLauncher instance, auto-removing server-incompatible mods">
          <Laptop size={15} /> Import instance
        </button>
        <button class="btn btn-secondary" on:click={() => openWizard({ mode: "existing" })} title="Take over an existing Minecraft server folder without re-downloading anything">
          <FolderOpen size={15} /> Import server
        </button>
        <button class="btn btn-secondary" on:click={() => navigate({ name: "discover", tab: "mod" })}>
          <Compass size={15} /> Discover content
        </button>
        <button class="btn btn-primary" on:click={() => openWizard()}>
          <Plus size={16} /> New server
        </button>
      </div>
    </div>

    {#if $servers.length === 0}
      <!-- Onboarding -->
      <div class="card relative mb-6 overflow-hidden">
        <div class="pointer-events-none absolute -right-24 -top-24 h-80 w-80 rounded-full bg-fable-500/10 blur-3xl"></div>
        <div class="pointer-events-none absolute -bottom-32 left-1/3 h-64 w-64 rounded-full bg-amberx-400/5 blur-3xl"></div>
        <div class="relative grid gap-8 p-8 lg:grid-cols-[1.05fr_0.95fr] lg:p-10">
          <div>
            <div class="mb-5 inline-flex items-center gap-2 rounded-full border border-fable-500/25 bg-fable-500/10 px-3 py-1 text-[11px] font-semibold text-fable-300">
              <Rocket size={12} /> Your server, your rules
            </div>
            <h2 class="text-3xl font-bold leading-tight tracking-tight text-white">Run the Minecraft server<br class="hidden sm:block" /> you've always wanted.</h2>
            <p class="mt-3 max-w-lg text-sm leading-relaxed text-slate-400">
              Vanilla, Paper, Fabric, Forge, NeoForge, Quilt or proxies — install any version in one click, then manage mods,
              plugins, modpacks, properties, players and backups without touching a terminal.
            </p>
            <div class="mt-6 flex flex-wrap gap-2">
              <button class="btn btn-primary btn-lg" on:click={() => openWizard()}><Plus size={17} /> Create your first server</button>
              <button class="btn btn-secondary btn-lg" on:click={() => openWizard({ mode: "launcher" })}><Laptop size={16} /> Import from Prism / ATLauncher</button>
              <button class="btn btn-secondary btn-lg" on:click={() => openWizard({ mode: "existing" })}><FolderOpen size={16} /> Import existing server</button>
              <button class="btn btn-secondary btn-lg" on:click={importModpack}><FileArchive size={16} /> Import a .mrpack</button>
            </div>
            <div class="mt-6 flex flex-wrap items-center gap-x-5 gap-y-2 text-xs text-slate-500">
              <span class="inline-flex items-center gap-1.5"><span class="h-1.5 w-1.5 rounded-full bg-fable-400"></span> { $meta?.java?.length || 0 } Java runtime{($meta?.java?.length || 0) === 1 ? "" : "s"} detected</span>
              <span class="inline-flex items-center gap-1.5"><span class="h-1.5 w-1.5 rounded-full bg-amberx-400"></span> { $meta?.totalMemoryMb ? `${($meta.totalMemoryMb / 1024).toFixed(0)} GB RAM` : "RAM detected" }</span>
              <span class="inline-flex items-center gap-1.5"><span class="h-1.5 w-1.5 rounded-full bg-sky-400"></span> { $meta?.os || "desktop" } / { $meta?.arch || "" }</span>
            </div>
          </div>
          <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-1 xl:grid-cols-2">
            {#each [
              { icon: Server, title: "1 · Pick your platform", text: "Vanilla, plugins (Paper, Purpur, Folia), mods (Fabric, Quilt, Forge, NeoForge) or a proxy." },
              { icon: Boxes, title: "2 · Add content", text: "Browse Modrinth, import a .mrpack, or pull in a Prism Launcher / ATLauncher instance — incompatible mods are removed automatically." },
              { icon: Activity, title: "3 · Go live", text: "Live console, CPU/RAM graphs, player controls, scheduled tasks and one-click backups." },
              { icon: Layers, title: "Everything editable", text: "A guided server.properties editor, raw config files, file browser and whitelist/ops tools." },
            ] as f}
              <div class="rounded-xl border border-ink-700/70 bg-ink-900/50 p-4">
                <div class="mb-2 flex h-8 w-8 items-center justify-center rounded-lg bg-ink-800 text-fable-400 ring-1 ring-ink-700"><svelte:component this={f.icon} size={16} /></div>
                <h3 class="text-[13px] font-semibold text-slate-100">{f.title}</h3>
                <p class="mt-1 text-[11.5px] leading-relaxed text-slate-500">{f.text}</p>
              </div>
            {/each}
          </div>
        </div>
      </div>

      <div class="card p-5">
        <div class="mb-3 flex items-center justify-between">
          <h2 class="panel-title">Supported server software</h2>
          <button class="text-xs font-medium text-fable-400 hover:text-fable-300" on:click={() => openWizard()}>Browse all <ChevronRight size={12} class="inline" /></button>
        </div>
        <div class="flex flex-wrap gap-2">
          {#each ["vanilla", "paper", "purpur", "folia", "fabric", "quilt", "forge", "neoforge", "velocity", "waterfall", "bungeecord"] as l}
            <button class="chip !rounded-lg !px-2.5 !py-1.5 transition-colors hover:border-ink-500 hover:text-slate-200" on:click={() => openWizard()}>
              <LoaderBadge loader={l} size="sm" /><span>{loaderName(l)}</span>
            </button>
          {/each}
        </div>
      </div>
    {:else}
      <!-- Stats strip -->
      <div class="mb-6 grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div class="card flex items-center gap-3.5 p-4">
          <div class="icon-box text-fable-400"><Server size={18} /></div>
          <div class="min-w-0">
            <div class="text-[11px] font-medium uppercase tracking-wider text-slate-500">Servers</div>
            <div class="mt-0.5 flex flex-wrap items-baseline gap-x-1.5"><span class="whitespace-nowrap text-xl font-bold text-white">{$servers.length}</span><span class="truncate text-xs text-slate-500">{running.length} running{modpackCount ? ` · ${modpackCount} modpack${modpackCount === 1 ? "" : "s"}` : ""}</span></div>
          </div>
        </div>
        <div class="card flex items-center gap-3.5 p-4">
          <div class="icon-box text-sky-400"><Users size={18} /></div>
          <div class="min-w-0">
            <div class="text-[11px] font-medium uppercase tracking-wider text-slate-500">Players online</div>
            <div class="mt-0.5 flex flex-wrap items-baseline gap-x-1.5"><span class="whitespace-nowrap text-xl font-bold text-white">{totalPlayers}</span><span class="truncate text-xs text-slate-500">across {activeServers.length} active</span></div>
          </div>
        </div>
        <div class="card flex items-center gap-3.5 p-4">
          <div class="icon-box text-violet-400"><MemoryStick size={18} /></div>
          <div class="min-w-0">
            <div class="text-[11px] font-medium uppercase tracking-wider text-slate-500">Memory in use</div>
            <div class="mt-0.5 flex flex-wrap items-baseline gap-x-1.5"><span class="whitespace-nowrap text-xl font-bold text-white">{memUsed ? formatBytes(memUsed) : "0 MB"}</span><span class="truncate text-xs text-slate-500">of {memAllocated ? `${(memAllocated / 1024).toFixed(1)} GB` : "0 GB"}</span></div>
          </div>
        </div>
        <div class="card flex items-center gap-3.5 p-4">
          <div class="icon-box text-amberx-400"><Cpu size={18} /></div>
          <div class="min-w-0">
            <div class="text-[11px] font-medium uppercase tracking-wider text-slate-500">Average CPU</div>
            <div class="mt-0.5 flex flex-wrap items-baseline gap-x-1.5"><span class="whitespace-nowrap text-xl font-bold text-white">{avgCpu.toFixed(1)}%</span><span class="truncate text-xs text-slate-500">{running.length ? `over ${running.length} running` : "no servers running"}</span></div>
          </div>
        </div>
      </div>

      <!-- Server cards -->
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-sm font-semibold text-slate-200">Your servers <span class="ml-1 font-normal text-slate-600">{serverList.length}</span></h2>
        <span class="text-xs text-slate-600">Updates every 2.5 seconds while servers are running</span>
      </div>
      <div class="grid grid-cols-1 gap-4 xl:grid-cols-2">
        {#each serverList as s (s.id)}
          {@const status = statusOf(s)}
          {@const rt = $runtimes[s.id] || {}}
          {@const st = $stats[s.id] || {}}
          {@const active = isActive(status)}
          {@const memMb = st.memoryMb || 0}
          {@const memPct = active ? Math.min(100, (memMb / Math.max(1, s.memoryMaxMb)) * 100) : 0}
          {@const cpuPct = active ? Math.min(100, Math.max(0, st.cpuPercent || 0)) : 0}
          {@const players = st.players || rt.players || []}
          {@const uptime = st.uptimeSecs ?? rt.uptimeSecs ?? 0}
          {@const accent = loaderAccent(s.loader)}
          <div class="card card-hover group relative cursor-pointer overflow-hidden p-5" role="button" tabindex="0" on:click={() => open(s)} on:keydown={(e) => e.key === "Enter" && open(s)}>
            <div class="absolute inset-x-0 top-0 h-[2px] opacity-70" style="background: linear-gradient(90deg, {accent}, transparent 70%);"></div>
            <div class="flex items-start gap-3.5">
              <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl text-base font-bold" style="color:{accent}; background:{accent}16; box-shadow: inset 0 0 0 1px {accent}35;">
                {initials(s.name)}
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-start justify-between gap-2">
                  <div class="min-w-0">
                    <h3 class="truncate text-[15px] font-semibold text-white group-hover:text-white">{s.name}</h3>
                    <div class="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11.5px] text-slate-500">
                      <span class="inline-flex items-center gap-1.5"><LoaderBadge loader={s.loader} size="sm" /> {loaderName(s.loader)}</span>
                      <span class="text-slate-700">•</span>
                      <span>MC {s.mcVersion}</span>
                      {#if s.loaderVersion && s.loaderVersion !== s.mcVersion}<span class="text-slate-700">•</span><span class="max-w-[130px] truncate" title={s.loaderVersion}>{s.loaderVersion}</span>{/if}
                    </div>
                  </div>
                  <StatusPill {status} />
                </div>
              </div>
            </div>

            {#if s.modpack}
              <div class="mt-3.5 flex items-center gap-2 rounded-lg border border-ink-700/70 bg-ink-900/50 px-2.5 py-1.5">
                {#if s.modpack.iconUrl}<img src={s.modpack.iconUrl} alt="" class="h-5 w-5 rounded object-cover" />{:else}<Boxes size={13} class="text-violet-400" />{/if}
                <span class="truncate text-[11.5px] font-medium text-slate-300">{s.modpack.title}</span>
                {#if s.modpack.versionNumber}<span class="ml-auto shrink-0 font-mono text-[10.5px] text-slate-600">{s.modpack.versionNumber}</span>{/if}
              </div>
            {/if}

            <!-- Metrics -->
            <div class="mt-4 grid grid-cols-2 gap-x-5 gap-y-3">
              <div>
                <div class="mb-1 flex items-center justify-between text-[11px]">
                  <span class="inline-flex items-center gap-1 text-slate-500"><Cpu size={11} /> CPU</span>
                  <span class="font-mono text-slate-400">{active ? `${(st.cpuPercent || 0).toFixed(0)}%` : "—"}</span>
                </div>
                <div class="h-1.5 overflow-hidden rounded-full bg-ink-700/80"><div class="h-full rounded-full transition-all duration-500 {barColor(cpuPct)}" style="width:{active ? Math.max(2, cpuPct) : 0}%"></div></div>
              </div>
              <div>
                <div class="mb-1 flex items-center justify-between text-[11px]">
                  <span class="inline-flex items-center gap-1 text-slate-500"><MemoryStick size={11} /> RAM</span>
                  <span class="font-mono text-slate-400">{active ? `${memMb.toFixed(0)} / ${s.memoryMaxMb} MB` : `${s.memoryMaxMb} MB max`}</span>
                </div>
                <div class="h-1.5 overflow-hidden rounded-full bg-ink-700/80"><div class="h-full rounded-full transition-all duration-500 {barColor(memPct, 'mem')}" style="width:{active ? Math.max(2, memPct) : 0}%"></div></div>
              </div>
            </div>

            <div class="mt-4 flex items-center justify-between gap-3 border-t border-ink-700/60 pt-3.5">
              <div class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-[11.5px] text-slate-500">
                <span class="inline-flex items-center gap-1.5"><span class="font-mono text-slate-400">{$meta?.localIp || "127.0.0.1"}:{s.port}</span></span>
                <span class="inline-flex items-center gap-1.5"><Users size={12} /> {players.length}{players.length ? ` · ${players.slice(0, 2).join(", ")}${players.length > 2 ? ` +${players.length - 2}` : ""}` : ""}</span>
                {#if active}<span class="inline-flex items-center gap-1.5"><Clock size={12} /> {formatUptime(uptime)}</span>{/if}
              </div>
              <div class="flex shrink-0 items-center gap-1">
                {#if busy[s.id]}
                  <span class="flex h-8 w-8 items-center justify-center"><Loader2 size={15} class="animate-spin text-slate-400" /></span>
                {:else if status === "running" || status === "starting"}
                  <button class="btn btn-secondary btn-sm" on:click={(e) => act(e, s, "stop")} title="Stop server"><Square size={11} fill="currentColor" /> Stop</button>
                  {#if status === "running"}<button class="btn-icon" on:click={(e) => act(e, s, "restart")} title="Restart server"><RotateCw size={15} /></button>{/if}
                {:else if status === "stopping" || status === "restarting"}
                  <span class="chip"><Loader2 size={11} class="animate-spin" /> {status === "restarting" ? "Restarting" : "Stopping"}…</span>
                {:else}
                  <button class="btn btn-primary btn-sm" on:click={(e) => act(e, s, "start")}><Play size={12} fill="currentColor" /> Start</button>
                {/if}
                <button class="btn-icon" on:click={(e) => { e.stopPropagation(); open(s, "console"); }} title="Open console"><Terminal size={15} /></button>
                <button class="btn-icon" on:click={(e) => { e.stopPropagation(); open(s); }} title="Open server"><ArrowUpRight size={16} /></button>
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>
