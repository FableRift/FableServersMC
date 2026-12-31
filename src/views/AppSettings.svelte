<script>
  import {
    Settings, Cpu, FolderOpen, Copy, Check, RefreshCw, Globe, HardDrive, Info, ExternalLink,
    Coffee, CheckCircle2, AlertTriangle, Server, MemoryStick, ShieldCheck, Sparkles, BookOpen,
    Terminal, Layers, Loader2, Database, Download, BellRing, WifiOff,
  } from "lucide-svelte";
  import { meta, servers, toast, formatBytes } from "../lib/stores.js";
  import { api, copyText, openExternal, isTauri } from "../lib/api.js";
  import { updateState, checkForUpdates, setDemoUpdateFlag } from "../lib/updater.js";

  let refreshing = false;
  let copiedKey = "";
  let copyTimer = null;
  let checkingUpdate = false;

  $: javaList = $meta?.java || [];
  $: updateSt = $updateState;

  async function checkUpdates() {
    if (checkingUpdate) return;
    checkingUpdate = true;
    try {
      const res = await checkForUpdates({ silent: false });
      const st = $updateState;
      if (res) {
        toast(`Version ${res.version} is available. Use the update popup to install it.`, "info", "Update found", 6500);
      } else if (st.status === "up-to-date") {
        toast(
          isTauri ? "You're running the latest version." : "You're running the latest version (browser preview).",
          "success",
          "Up to date"
        );
      } else if (st.status === "error") {
        toast(st.error || "Could not check for updates", "error", "Update check failed", 8000);
      }
    } finally {
      checkingUpdate = false;
    }
  }

  async function previewUpdate() {
    setDemoUpdateFlag(true);
    const res = await checkForUpdates({ silent: false });
    if (res) toast("Demo update popup opened.", "info");
  }

  function updateStatusText(st) {
    if (st.status === "checking") return "Checking GitHub Releases…";
    if (st.status === "available") return `Version ${st.update?.version} is ready to install.`;
    if (st.status === "downloading") return `Downloading update… ${st.progress || 0}%`;
    if (st.status === "installing") return "Installing update…";
    if (st.status === "up-to-date") return "You're on the latest version.";
    if (st.status === "error") return st.error || "Update check failed.";
    return isTauri ? "Fable checks GitHub Releases automatically a few seconds after launch." : "Desktop builds check GitHub Releases automatically. Browser preview simulates the popup.";
  }
  $: totalRamGb = $meta?.totalMemoryMb ? ($meta.totalMemoryMb / 1024).toFixed(1) : "Unknown";

  async function refreshMeta() {
    if (refreshing) return;
    refreshing = true;
    try {
      const m = await api.getMeta();
      meta.set(m);
      toast(`Detected ${m.java?.length || 0} Java runtime${m.java?.length === 1 ? "" : "s"}.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not refresh system information");
    } finally {
      refreshing = false;
    }
  }

  async function copyValue(key, value) {
    const ok = await copyText(value);
    if (!ok) {
      toast("Could not copy to clipboard.", "warn");
      return;
    }
    copiedKey = key;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copiedKey = ""), 1600);
  }

  async function openData() {
    try {
      await api.openDataDir();
    } catch (e) {
      toast(String(e?.message || e), "warn");
    }
  }

  const LINKS = [
    { name: "Modrinth", url: "https://modrinth.com", desc: "Mods, plugins, modpacks, data packs and resource packs" },
    { name: "PaperMC", url: "https://papermc.io", desc: "Paper, Folia, Velocity and Waterfall downloads & docs" },
    { name: "Fabric", url: "https://fabricmc.net", desc: "Fabric loader and mod ecosystem" },
    { name: "NeoForge", url: "https://neoforged.net", desc: "Modern Forge successor for 1.20.2+" },
    { name: "Quilt", url: "https://quiltmc.org", desc: "Community-driven Fabric-compatible mod loader" },
    { name: "Minecraft EULA", url: "https://aka.ms/MinecraftEULA", desc: "The license you agree to when running a server" },
  ];
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1100px] px-6 py-7 lg:px-8">
    <div class="mb-6">
      <div class="mb-1.5 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.16em] text-slate-400"><Settings size={13} /> Application</div>
      <h1 class="text-2xl font-bold tracking-tight text-white">Settings &amp; system</h1>
      <p class="mt-1 text-sm text-slate-500">Everything Fable knows about your computer, Java installations and data folders.</p>
    </div>

    {#if !isTauri}
      <div class="mb-5 flex items-start gap-2.5 rounded-xl border border-amberx-400/25 bg-amberx-400/5 px-4 py-3 text-xs leading-relaxed text-amberx-400">
        <Info size={15} class="mt-0.5 shrink-0" />
        <span><span class="font-semibold">Browser preview mode.</span> You're viewing Fable in a regular browser tab, so a built-in demo backend simulates servers and files. Run <span class="font-mono">npm run app:dev</span> (or install a built release) to use the real Rust backend with actual Java processes, downloads and file system access.</span>
      </div>
    {/if}

    <div class="grid gap-5 xl:grid-cols-[1.25fr_0.75fr]">
      <div class="space-y-5">
        <!-- Java runtimes -->
        <section class="card overflow-hidden">
          <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
            <div class="flex items-center gap-2"><Coffee size={15} class="text-amberx-400" /><h2 class="panel-title">Java runtimes</h2><span class="badge bg-ink-750 text-slate-400">{javaList.length} detected</span></div>
            <button class="btn btn-secondary btn-sm" disabled={refreshing} on:click={refreshMeta}>{#if refreshing}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if} Scan again</button>
          </div>
          {#if javaList.length === 0}
            <div class="px-5 py-8 text-center">
              <div class="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-2xl bg-amberx-400/10 text-amberx-400 ring-1 ring-amberx-400/25"><AlertTriangle size={20} /></div>
              <h3 class="text-sm font-semibold text-slate-200">No Java runtime detected</h3>
              <p class="mx-auto mt-1.5 max-w-md text-xs leading-relaxed text-slate-500">Fable couldn't find <span class="font-mono text-slate-400">java</span> on your PATH, in <span class="font-mono text-slate-400">JAVA_HOME</span> or in common install folders. Install a JDK (Java 21 for Minecraft 1.20.5–1.21.x, Java 25 for 26.x, Java 17 for older modded versions), then scan again. You can always point a server directly at a custom Java executable in its Settings tab.</p>
            </div>
          {:else}
            <div class="divide-y divide-ink-700/60">
              {#each javaList as j, i (j.path)}
                <div class="flex flex-col gap-3 px-5 py-3.5 sm:flex-row sm:items-center">
                  <div class="flex min-w-0 flex-1 items-center gap-3.5">
                    <div class="flex h-10 w-11 shrink-0 flex-col items-center justify-center rounded-xl bg-amberx-400/10 text-amberx-400 ring-1 ring-amberx-400/20">
                      <span class="text-[13px] font-bold leading-none">{j.major}</span>
                      <span class="mt-0.5 text-[8px] font-semibold uppercase tracking-wide">java</span>
                    </div>
                    <div class="min-w-0">
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="text-[13px] font-semibold text-slate-100">Java {j.major} · {j.vendor}</span>
                        {#if i === 0}<span class="badge bg-fable-500/10 text-fable-400"><CheckCircle2 size={10} /> Newest</span>{/if}
                        {#if j.major === 21}<span class="badge bg-sky-400/10 text-sky-300">Most compatible</span>{/if}
                      </div>
                      <div class="mt-1 truncate font-mono text-[11px] text-slate-500" title={j.path}>{j.path}</div>
                      <div class="mt-0.5 text-[10.5px] text-slate-600">Version {j.version} · {j.arch} · {j.vendor}</div>
                    </div>
                  </div>
                  <button class="btn btn-secondary btn-sm shrink-0" on:click={() => copyValue(j.path, j.path)}>
                    {#if copiedKey === j.path}<Check size={13} class="text-fable-400" /> Copied{:else}<Copy size={13} /> Copy path{/if}
                  </button>
                </div>
              {/each}
            </div>
          {/if}
          <div class="border-t border-ink-700/60 bg-ink-900/30 px-5 py-3 text-[11.5px] leading-relaxed text-slate-500">
            <span class="font-medium text-slate-400">Which Java do I need?</span> Minecraft 26.x needs Java 25; 1.20.5–1.21.x need Java 21; 1.18–1.20.4 need Java 17; 1.17 needs Java 16; older versions run on Java 8. Fable checks this automatically before every launch and picks the right runtime for new servers.
          </div>
        </section>

        <!-- Useful links -->
        <section class="card p-5">
          <div class="mb-3 flex items-center gap-2"><BookOpen size={15} class="text-fable-400" /><h2 class="panel-title">Useful links</h2></div>
          <div class="grid gap-2 sm:grid-cols-2">
            {#each LINKS as link}
              <button class="group flex items-start justify-between gap-3 rounded-xl border border-ink-700/70 bg-ink-900/35 px-3.5 py-3 text-left transition-colors hover:border-ink-500 hover:bg-ink-800/60" on:click={() => openExternal(link.url)}>
                <div class="min-w-0">
                  <div class="flex items-center gap-1.5 text-[13px] font-semibold text-slate-200 group-hover:text-white">{link.name} <ExternalLink size={12} class="text-slate-600 group-hover:text-fable-400" /></div>
                  <p class="mt-0.5 text-[11.5px] leading-relaxed text-slate-500">{link.desc}</p>
                </div>
              </button>
            {/each}
          </div>
        </section>
      </div>

      <!-- Right column -->
      <div class="space-y-5">
        <!-- App updates -->
        <section class="card p-5">
          <div class="mb-3 flex items-center justify-between">
            <div class="flex items-center gap-2"><BellRing size={15} class="text-fable-400" /><h2 class="panel-title">App updates</h2></div>
            <span class="badge bg-ink-750 text-slate-400">v{$meta?.version || "0.1.0"}</span>
          </div>
          <p class="text-[11.5px] leading-relaxed text-slate-500">
            Fable Servers ships as a single standalone executable per platform. When a new version is published on GitHub Releases, a popup appears on launch with release notes and an <span class="font-medium text-slate-400">Install &amp; restart</span> button; the signed new executable downloads and replaces the current one in place.
          </p>
          <div class="mt-3 flex items-start gap-2 rounded-xl border border-ink-700/70 bg-ink-900/40 px-3 py-2.5 text-[11.5px] leading-relaxed {updateSt.status === 'error' ? 'border-red-500/25 text-red-300' : updateSt.status === 'available' ? 'border-fable-500/25 text-fable-300' : 'text-slate-400'}">
            {#if updateSt.status === "checking" || updateSt.status === "downloading" || updateSt.status === "installing"}
              <Loader2 size={14} class="mt-0.5 shrink-0 animate-spin text-fable-400" />
            {:else if updateSt.status === "error"}
              <AlertTriangle size={14} class="mt-0.5 shrink-0" />
            {:else if updateSt.status === "available"}
              <Sparkles size={14} class="mt-0.5 shrink-0" />
            {:else}
              <Download size={14} class="mt-0.5 shrink-0 text-slate-500" />
            {/if}
            <span class="min-w-0">{updateStatusText(updateSt)}</span>
          </div>
          <div class="mt-3 flex flex-wrap gap-2">
            <button class="btn btn-secondary btn-sm flex-1" disabled={checkingUpdate || updateSt.status === "downloading" || updateSt.status === "installing"} on:click={checkUpdates}>
              {#if checkingUpdate || updateSt.status === "checking"}<Loader2 size={13} class="animate-spin" /> Checking…{:else}<RefreshCw size={13} /> Check for updates{/if}
            </button>
            {#if !isTauri}
              <button class="btn btn-secondary btn-sm" on:click={previewUpdate} title="Browser preview only"><Sparkles size={13} /> Preview popup</button>
            {/if}
          </div>
          <p class="mt-2.5 text-[10.5px] leading-relaxed text-slate-600">
            Keep the executable in a folder your user can write to (for example your home folder or a dedicated apps folder) so it can replace itself. If it is in a read-only location, the update popup explains what to move. Cloud-linked servers must be stopped first so their worlds finish syncing; local servers are stopped and saved automatically before restarting.
          </p>
        </section>

        <!-- About -->
        <section class="card relative overflow-hidden p-5">
          <div class="pointer-events-none absolute -right-12 -top-12 h-36 w-36 rounded-full bg-fable-500/10 blur-2xl"></div>
          <div class="relative flex items-center gap-3">
            <img src="/logo.png" alt="" class="h-12 w-12 rounded-2xl shadow-[0_8px_24px_-8px_rgba(69,216,124,0.6)]" />
            <div>
              <div class="text-base font-bold text-white">Fable Servers</div>
              <div class="text-xs text-slate-500">Version {$meta?.version || "0.1.0"} · Tauri + Svelte + Rust</div>
            </div>
          </div>
          <p class="relative mt-3 text-xs leading-relaxed text-slate-500">A local-first Minecraft server manager. No account, no telemetry and no cloud — your servers, worlds and configs stay on your computer, with server/content/task/backup metadata kept in a local SQLite database. Online features call official APIs (Mojang, PaperMC, Purpur, Fabric, Quilt, Forge, NeoForge and Modrinth) only when needed.</p>
          <div class="relative mt-4 grid grid-cols-2 gap-2 text-[11px]">
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><div class="text-[10px] uppercase tracking-wider text-slate-600">Platform</div><div class="mt-0.5 font-medium capitalize text-slate-300">{$meta?.os || "—"} / {$meta?.arch || "—"}</div></div>
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><div class="text-[10px] uppercase tracking-wider text-slate-600">System memory</div><div class="mt-0.5 font-medium text-slate-300">{totalRamGb} GB</div></div>
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><div class="text-[10px] uppercase tracking-wider text-slate-600">Local IP</div><div class="mt-0.5 font-mono font-medium text-slate-300">{$meta?.localIp || "127.0.0.1"}</div></div>
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><div class="text-[10px] uppercase tracking-wider text-slate-600">Servers</div><div class="mt-0.5 font-medium text-slate-300">{$servers.length}</div></div>
          </div>
        </section>

        <!-- Data folder -->
        <section class="card p-5">
          <div class="mb-3 flex items-center gap-2"><HardDrive size={15} class="text-violet-300" /><h2 class="panel-title">Data &amp; storage</h2><span class="badge ml-auto bg-fable-500/10 text-fable-400"><Database size={10} /> {$meta?.databaseEngine || "SQLite"} metadata</span></div>
          <div class="space-y-3">
            <div>
              <div class="mb-1 flex items-center justify-between">
                <span class="text-[10.5px] font-semibold uppercase tracking-wider text-slate-600">Metadata database</span>
                <span class="text-[10px] text-slate-600">servers · content · tasks · backups</span>
              </div>
              <div class="flex items-center gap-2 rounded-lg border border-fable-500/25 bg-fable-500/[0.045] px-3 py-2">
                <Database size={13} class="shrink-0 text-fable-400" />
                <span class="min-w-0 flex-1 truncate font-mono text-[11px] text-slate-200" title={$meta?.databasePath}>{$meta?.databasePath || "fable.db"}</span>
                <button class="btn-icon !h-6 !w-6" on:click={() => copyValue("db", $meta?.databasePath || "")} title="Copy database path">{#if copiedKey === "db"}<Check size={12} class="text-fable-400" />{:else}<Copy size={12} />{/if}</button>
              </div>
            </div>
            <div>
              <div class="mb-1 text-[10.5px] font-semibold uppercase tracking-wider text-slate-600">App data folder</div>
              <div class="flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-900/60 px-3 py-2">
                <span class="min-w-0 flex-1 truncate font-mono text-[11px] text-slate-300" title={$meta?.dataDir}>{$meta?.dataDir || "—"}</span>
                <button class="btn-icon !h-6 !w-6" on:click={() => copyValue("data", $meta?.dataDir || "")} title="Copy path">{#if copiedKey === "data"}<Check size={12} class="text-fable-400" />{:else}<Copy size={12} />{/if}</button>
              </div>
            </div>
            <div>
              <div class="mb-1 text-[10.5px] font-semibold uppercase tracking-wider text-slate-600">Servers folder</div>
              <div class="flex items-center gap-2 rounded-lg border border-ink-700 bg-ink-900/60 px-3 py-2">
                <span class="min-w-0 flex-1 truncate font-mono text-[11px] text-slate-300" title={$meta?.serversDir}>{$meta?.serversDir || "—"}</span>
                <button class="btn-icon !h-6 !w-6" on:click={() => copyValue("servers", $meta?.serversDir || "")} title="Copy path">{#if copiedKey === "servers"}<Check size={12} class="text-fable-400" />{:else}<Copy size={12} />{/if}</button>
              </div>
            </div>
            <button class="btn btn-secondary w-full" on:click={openData}><FolderOpen size={15} /> Open data folder</button>
            <p class="text-[11.5px] leading-relaxed text-slate-500">Servers, installed content, scheduled tasks and backup records are stored in the SQLite database <span class="font-mono text-slate-400">fable.db</span> (WAL mode, foreign keys enabled). Each server's worlds and game files remain standard files in their own folder, and backups are ordinary zip archives you can open without Fable.</p>
          </div>
        </section>

        <!-- Security note -->
        <section class="rounded-2xl border border-ink-700/70 bg-ink-900/30 p-5">
          <div class="mb-2 flex items-center gap-2"><ShieldCheck size={15} class="text-fable-400" /><h2 class="panel-title">Good to know</h2></div>
          <ul class="space-y-2 text-[11.5px] leading-relaxed text-slate-500">
            <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Downloads from official sources are checksum-verified when hashes are published.</li>
            <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Port forwarding is still up to you: forward each server's TCP port on your router for players outside your network.</li>
            <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Never expose RCON to the internet. Use a strong password and firewall rules if you enable it.</li>
            <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Always keep backups before changing loader versions or installing large modpacks.</li>
          </ul>
        </section>
      </div>
    </div>
  </div>
</div>
