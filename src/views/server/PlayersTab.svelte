<script>
  import { onMount } from "svelte";
  import {
    Users, UserPlus, Shield, ShieldOff, Ban, RefreshCw, Loader2, Megaphone, Save, Info,
    UserX, Crown, ListChecks, Clock, Trash2, Check, Lock, Unlock, AlertTriangle, Send,
  } from "lucide-svelte";
  import { api } from "../../lib/api.js";
  import { runtimes, stats, toast, askConfirm, formatDate } from "../../lib/stores.js";

  export let server;

  let loading = true;
  let loadError = "";
  let whitelist = [];
  let ops = [];
  let banned = [];
  let bannedIps = [];
  let whiteListOn = false;
  let addName = "";
  let broadcast = "";
  let busy = null;
  let refreshing = false;

  $: rt = $runtimes[server.id] || { status: "stopped", players: [] };
  $: st = $stats[server.id] || {};
  $: status = rt.status || "stopped";
  $: online = st.players || rt.players || [];
  $: canModerate = status === "running";
  $: opNames = new Set(ops.map((o) => String(o.name || "").toLowerCase()));

  onMount(() => {
    refresh();
  });

  async function readJson(name) {
    try {
      const file = await api.readTextFile(server.id, name);
      const parsed = JSON.parse(file.content);
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }

  async function refresh(silent = false) {
    if (!silent) loading = true;
    refreshing = true;
    try {
      const [wl, op, ban, banIp, props] = await Promise.all([
        readJson("whitelist.json"),
        readJson("ops.json"),
        readJson("banned-players.json"),
        readJson("banned-ips.json"),
        api.readProperties(server.id).catch(() => []),
      ]);
      whitelist = wl;
      ops = op;
      banned = ban;
      bannedIps = banIp;
      whiteListOn = (props.find((p) => p.key === "white-list")?.value || "false") === "true";
      loadError = "";
    } catch (e) {
      loadError = String(e?.message || e);
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  function sleep(ms) {
    return new Promise((r) => setTimeout(r, ms));
  }

  async function run(key, command, opts = {}) {
    if (busy) return false;
    busy = key;
    try {
      await api.sendCommand(server.id, command);
      if (opts.wait) await sleep(opts.wait);
      if (opts.refresh) await refresh(true);
      return true;
    } catch (e) {
      toast(String(e?.message || e), "error", `Command failed`, 7000);
      return false;
    } finally {
      busy = null;
    }
  }

  function validName(name) {
    return /^[A-Za-z0-9_]{1,16}$/.test(name);
  }

  async function addToWhitelist() {
    const name = addName.trim();
    if (!name) return;
    if (!validName(name)) {
      toast("Minecraft names are 1–16 characters using letters, numbers and underscores.", "warn", "Invalid player name");
      return;
    }
    if (whitelist.some((w) => w.name?.toLowerCase() === name.toLowerCase())) {
      toast(`${name} is already on the whitelist.`, "info");
      return;
    }
    const ok = await run("add-whitelist", `whitelist add ${name}`, { wait: 700, refresh: true });
    if (ok) {
      addName = "";
      toast(`${name} was added to the whitelist.`, "success");
    }
  }

  async function removeFromWhitelist(entry) {
    const ok = await run(`rm-wl:${entry.name}`, `whitelist remove ${entry.name}`, { wait: 700, refresh: true });
    if (ok) toast(`${entry.name} was removed from the whitelist.`, "success");
  }

  async function toggleWhitelist() {
    const next = !whiteListOn;
    const ok = await run("toggle-wl", next ? "whitelist on" : "whitelist off", { wait: 350 });
    if (ok) {
      whiteListOn = next;
      toast(`Whitelist ${next ? "enabled" : "disabled"}.`, "success");
    }
  }

  async function playerAction(name, action) {
    if (action === "ban") {
      const ok = await askConfirm({ title: `Ban ${name}?`, message: `${name} will be removed from the server and blocked from rejoining until pardoned.`, confirmText: "Ban player", danger: true });
      if (!ok) return;
    }
    const cmd = action === "op" ? `op ${name}` : action === "deop" ? `deop ${name}` : action === "kick" ? `kick ${name}` : `ban ${name}`;
    const ok = await run(`${action}:${name}`, cmd, { wait: action === "ban" ? 700 : 350, refresh: true });
    if (ok) toast(`/${cmd} sent.`, "success");
  }

  async function pardon(entry) {
    const ok = await run(`pardon:${entry.name}`, `pardon ${entry.name}`, { wait: 600, refresh: true });
    if (ok) toast(`${entry.name} was pardoned.`, "success");
  }

  async function pardonIp(entry) {
    const ok = await run(`pardon-ip:${entry.ip}`, `pardon-ip ${entry.ip}`, { wait: 500, refresh: true });
    if (ok) toast(`${entry.ip} was unbanned.`, "success");
  }

  async function sendBroadcast() {
    const text = broadcast.trim();
    if (!text) return;
    if (text.length > 256) {
      toast("Keep broadcasts under 256 characters.", "warn");
      return;
    }
    const ok = await run("say", `say ${text}`);
    if (ok) {
      broadcast = "";
      toast("Broadcast sent to all players.", "success");
    }
  }

  async function saveWorld() {
    const ok = await run("save", "save-all");
    if (ok) toast("World save requested.", "success");
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1440px] px-5 py-5">
    {#if !canModerate}
      <div class="mb-4 flex items-start gap-2.5 rounded-xl border border-sky-400/20 bg-sky-400/5 px-3.5 py-2.5 text-xs leading-relaxed text-sky-300">
        <Info size={14} class="mt-0.5 shrink-0" />
        <span>Player lists are read from your server files. Start the server to edit the whitelist, operators and bans from this page — or edit <span class="font-mono">whitelist.json</span> and <span class="font-mono">ops.json</span> directly in the Files tab.</span>
      </div>
    {/if}

    <!-- Quick actions bar -->
    <div class="card mb-5 flex flex-col gap-3 p-3.5 lg:flex-row lg:items-center">
      <div class="flex flex-wrap items-center gap-2 text-xs">
        <span class="chip"><Users size={12} /> {online.length} online</span>
        <span class="chip"><ListChecks size={12} /> {whitelist.length} whitelisted</span>
        <span class="chip"><Crown size={12} /> {ops.length} op{ops.length === 1 ? "" : "s"}</span>
        <span class="chip"><Ban size={12} /> {banned.length} banned</span>
      </div>
      <div class="flex flex-1 flex-wrap items-center gap-2 lg:justify-end">
        <form class="flex min-w-[220px] flex-1 items-center gap-1.5 lg:max-w-md" on:submit|preventDefault={sendBroadcast}>
          <div class="relative flex-1">
            <Megaphone size={13} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500" />
            <input class="input input-sm py-2 pl-8" placeholder={canModerate ? "Broadcast a message to everyone…" : "Start the server to broadcast messages"} bind:value={broadcast} disabled={!canModerate} maxlength="256" />
          </div>
          <button type="submit" class="btn btn-primary btn-sm !py-2" disabled={!canModerate || !broadcast.trim() || !!busy}>{#if busy === "say"}<Loader2 size={13} class="animate-spin" />{:else}<Send size={13} />{/if} Say</button>
        </form>
        <button class="btn btn-secondary btn-sm !py-2" disabled={!canModerate || !!busy} on:click={saveWorld} title="Save all worlds to disk (save-all)">
          {#if busy === "save"}<Loader2 size={13} class="animate-spin" />{:else}<Save size={13} />{/if} Save world
        </button>
        <button class="btn-icon" on:click={() => refresh()} title="Reload player lists from disk" disabled={refreshing}><RefreshCw size={15} class={refreshing ? "animate-spin" : ""} /></button>
      </div>
    </div>

    {#if loading}
      <div class="grid gap-5 lg:grid-cols-[1.4fr_1fr]">
        <div class="space-y-5"><div class="h-64 skeleton"></div><div class="h-64 skeleton"></div></div>
        <div class="space-y-5"><div class="h-48 skeleton"></div><div class="h-48 skeleton"></div></div>
      </div>
    {:else if loadError}
      <div class="card flex flex-col items-center px-6 py-12 text-center">
        <AlertTriangle size={22} class="mb-2 text-red-400" />
        <p class="text-sm font-medium text-slate-200">Could not load player lists</p>
        <p class="mt-1 text-xs text-slate-500">{loadError}</p>
        <button class="btn btn-secondary btn-sm mt-3" on:click={() => refresh()}><RefreshCw size={13} /> Retry</button>
      </div>
    {:else}
      <div class="grid gap-5 xl:grid-cols-[1.35fr_1fr]">
        <!-- LEFT: online + whitelist -->
        <div class="space-y-5">
          <!-- Online players -->
          <div class="card overflow-hidden">
            <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
              <div class="flex items-center gap-2"><Users size={15} class="text-fable-400" /><h2 class="panel-title">Online now</h2><span class="badge {online.length ? 'bg-fable-500/10 text-fable-400' : 'bg-ink-750 text-slate-500'}">{online.length}</span></div>
              {#if canModerate}<span class="text-[11px] text-slate-500">Actions run as console commands</span>{/if}
            </div>
            {#if online.length === 0}
              <div class="px-5 py-9 text-center">
                <div class="mx-auto mb-2.5 flex h-10 w-10 items-center justify-center rounded-xl border border-ink-700 bg-ink-800 text-slate-600"><Users size={18} /></div>
                <p class="text-sm font-medium text-slate-300">No players online</p>
                <p class="mt-1 text-xs text-slate-500">{status === "running" ? "Share your server address — online players will show up here instantly." : "Start the server and join to see online players here."}</p>
              </div>
            {:else}
              <div class="divide-y divide-ink-700/50">
                {#each online as name (name)}
                  {@const isOp = opNames.has(name.toLowerCase())}
                  <div class="flex flex-wrap items-center gap-3 px-5 py-3">
                    <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-sky-400/10 text-xs font-bold text-sky-300 ring-1 ring-sky-400/20">{name.slice(0, 2).toUpperCase()}</div>
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-2">
                        <span class="truncate text-[13px] font-semibold text-slate-100">{name}</span>
                        {#if isOp}<span class="badge bg-amberx-400/10 text-amberx-400"><Crown size={10} /> OP</span>{/if}
                        <span class="inline-flex items-center gap-1 text-[10.5px] text-fable-400"><span class="h-1.5 w-1.5 rounded-full bg-fable-400"></span> online</span>
                      </div>
                      <p class="mt-0.5 text-[11px] text-slate-600">Connected to {server.name}</p>
                    </div>
                    {#if !canModerate}
                      <span class="text-[11px] text-slate-600">Start the server to moderate</span>
                    {:else}
                      <div class="flex shrink-0 flex-wrap items-center gap-1.5">
                        {#if isOp}
                          <button class="btn btn-secondary btn-sm" disabled={!!busy} on:click={() => playerAction(name, "deop")}>{#if busy === `deop:${name}`}<Loader2 size={12} class="animate-spin" />{:else}<ShieldOff size={12} />{/if} Deop</button>
                        {:else}
                          <button class="btn btn-secondary btn-sm" disabled={!!busy} on:click={() => playerAction(name, "op")}>{#if busy === `op:${name}`}<Loader2 size={12} class="animate-spin" />{:else}<Shield size={12} />{/if} OP</button>
                        {/if}
                        <button class="btn btn-secondary btn-sm" disabled={!!busy} on:click={() => playerAction(name, "kick")}>{#if busy === `kick:${name}`}<Loader2 size={12} class="animate-spin" />{:else}<UserX size={12} />{/if} Kick</button>
                        <button class="btn btn-danger btn-sm" disabled={!!busy} on:click={() => playerAction(name, "ban")}>{#if busy === `ban:${name}`}<Loader2 size={12} class="animate-spin" />{:else}<Ban size={12} />{/if} Ban</button>
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <!-- Whitelist -->
          <div class="card overflow-hidden">
            <div class="flex flex-wrap items-center justify-between gap-3 border-b border-ink-700/60 px-5 py-3.5">
              <div class="flex items-center gap-2">
                {#if whiteListOn}<Lock size={15} class="text-fable-400" />{:else}<Unlock size={15} class="text-slate-500" />{/if}
                <h2 class="panel-title">Whitelist</h2>
                <span class="badge {whiteListOn ? 'bg-fable-500/10 text-fable-400' : 'bg-ink-750 text-slate-500'}">{whiteListOn ? "Active" : "Inactive"}</span>
                <span class="text-xs text-slate-600">{whitelist.length} player{whitelist.length === 1 ? "" : "s"}</span>
              </div>
              <button
                class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors focus-visible:ring-2 focus-visible:ring-fable-400/60 disabled:cursor-not-allowed disabled:opacity-40 {whiteListOn ? 'bg-fable-500' : 'bg-ink-600'}"
                role="switch"
                aria-checked={whiteListOn}
                aria-label="Enable whitelist"
                disabled={!canModerate || !!busy}
                on:click={toggleWhitelist}
                title={canModerate ? "Turn whitelist on or off" : "Start the server to change the whitelist"}
              >
                <span class="pointer-events-none inline-block h-3.5 w-3.5 rounded-full bg-white shadow transition-transform {whiteListOn ? 'translate-x-[18px]' : 'translate-x-0.5'}"></span>
              </button>
            </div>
            <div class="border-b border-ink-700/50 px-5 py-3.5">
              <form class="flex gap-2" on:submit|preventDefault={addToWhitelist}>
                <input class="input input-sm flex-1 py-2" placeholder={canModerate ? "Add player by name, e.g. Notch" : "Start the server to add players to the whitelist"} bind:value={addName} disabled={!canModerate} maxlength="16" spellcheck="false" autocomplete="off" />
                <button type="submit" class="btn btn-primary btn-sm !py-2" disabled={!canModerate || !addName.trim() || !!busy}>{#if busy === "add-whitelist"}<Loader2 size={13} class="animate-spin" />{:else}<UserPlus size={13} />{/if} Add</button>
              </form>
              {#if canModerate}<p class="mt-1.5 text-[11px] text-slate-600">Whitelisted players can join even when the whitelist is turned off — toggle it on to enforce it.</p>{/if}
            </div>
            {#if whitelist.length === 0}
              <div class="px-5 py-7 text-center text-xs text-slate-500">Nobody is whitelisted yet. Add a player above and enable the whitelist.</div>
            {:else}
              <div class="max-h-[320px] divide-y divide-ink-700/50 overflow-y-auto">
                {#each whitelist as entry (entry.uuid || entry.name)}
                  <div class="flex items-center gap-3 px-5 py-2.5">
                    <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-ink-750 text-[10px] font-bold text-slate-400 ring-1 ring-ink-600">{(entry.name || "?").slice(0, 2).toUpperCase()}</div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-[13px] font-medium text-slate-200">{entry.name}</div>
                      <div class="truncate font-mono text-[10px] text-slate-600">{entry.uuid || "no UUID yet"}</div>
                    </div>
                    <button class="btn-icon hover:!bg-red-500/10 hover:!text-red-400" disabled={!canModerate || !!busy} on:click={() => removeFromWhitelist(entry)} title={canModerate ? `Remove ${entry.name} from whitelist` : "Start the server to edit the whitelist"}>
                      {#if busy === `rm-wl:${entry.name}`}<Loader2 size={14} class="animate-spin" />{:else}<Trash2 size={14} />{/if}
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        </div>

        <!-- RIGHT: ops + bans -->
        <div class="space-y-5">
          <!-- Operators -->
          <div class="card overflow-hidden">
            <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
              <div class="flex items-center gap-2"><Crown size={15} class="text-amberx-400" /><h2 class="panel-title">Operators</h2><span class="badge bg-ink-750 text-slate-400">{ops.length}</span></div>
              <span class="text-[11px] text-slate-500">/op &amp; /deop</span>
            </div>
            {#if ops.length === 0}
              <div class="px-5 py-8 text-center text-xs text-slate-500">No operators yet. Promote an online player with the <span class="font-medium text-slate-400">OP</span> button, or run <span class="font-mono text-slate-400">op &lt;name&gt;</span> in the console.</div>
            {:else}
              <div class="divide-y divide-ink-700/50">
                {#each ops as o (o.uuid || o.name)}
                  <div class="flex items-center gap-3 px-5 py-2.5">
                    <Crown size={14} class="shrink-0 text-amberx-400" />
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-2"><span class="truncate text-[13px] font-medium text-slate-200">{o.name}</span><span class="badge bg-ink-750 text-slate-400">Level {o.level ?? 4}</span></div>
                      <div class="truncate text-[10.5px] text-slate-600">{o.by ? `By ${o.by}` : ""}{o.by && o.created ? " · " : ""}{o.created ? formatDate(o.created, false) : ""}</div>
                    </div>
                    <button class="btn btn-secondary btn-sm" disabled={!canModerate || !!busy} on:click={() => playerAction(o.name, "deop")} title={canModerate ? "Remove operator status" : "Start the server to edit operators"}>
                      {#if busy === `deop:${o.name}`}<Loader2 size={12} class="animate-spin" />{:else}<ShieldOff size={12} />{/if} Deop
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <!-- Banned players -->
          <div class="card overflow-hidden">
            <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
              <div class="flex items-center gap-2"><Ban size={15} class="text-red-400" /><h2 class="panel-title">Banned players</h2><span class="badge bg-ink-750 text-slate-400">{banned.length}</span></div>
              <span class="text-[11px] text-slate-500">/pardon</span>
            </div>
            {#if banned.length === 0}
              <div class="px-5 py-8 text-center text-xs text-slate-500">Nobody is banned. Bans can be issued from the online players list and reversed here.</div>
            {:else}
              <div class="max-h-[300px] divide-y divide-ink-700/50 overflow-y-auto">
                {#each banned as b (b.uuid || b.name)}
                  <div class="flex items-start gap-3 px-5 py-3">
                    <Ban size={14} class="mt-0.5 shrink-0 text-red-400" />
                    <div class="min-w-0 flex-1">
                      <div class="flex flex-wrap items-center gap-2"><span class="text-[13px] font-medium text-slate-200">{b.name}</span>{#if b.expires && b.expires !== "forever"}<span class="badge bg-ink-750 text-slate-400">Until {formatDate(b.expires, false)}</span>{:else}<span class="badge bg-red-500/10 text-red-300">Permanent</span>{/if}</div>
                      {#if b.reason}<p class="mt-1 text-[11.5px] leading-relaxed text-slate-500">“{b.reason}”</p>{/if}
                      <div class="mt-1 flex flex-wrap gap-x-2.5 text-[10.5px] text-slate-600">
                        {#if b.source}<span>By {b.source}</span>{/if}
                        {#if b.created}<span>{formatDate(b.created, false)}</span>{/if}
                      </div>
                    </div>
                    <button class="btn btn-secondary btn-sm shrink-0" disabled={!canModerate || !!busy} on:click={() => pardon(b)} title={canModerate ? `Pardon ${b.name}` : "Start the server to pardon players"}>
                      {#if busy === `pardon:${b.name}`}<Loader2 size={12} class="animate-spin" />{:else}<Check size={12} />{/if} Pardon
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <!-- Banned IPs -->
          {#if bannedIps.length > 0}
            <div class="card overflow-hidden">
              <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
                <div class="flex items-center gap-2"><Ban size={15} class="text-red-400" /><h2 class="panel-title">Banned IP addresses</h2><span class="badge bg-ink-750 text-slate-400">{bannedIps.length}</span></div>
                <span class="text-[11px] text-slate-500">/pardon-ip</span>
              </div>
              <div class="divide-y divide-ink-700/50">
                {#each bannedIps as ip (ip.ip)}
                  <div class="flex items-center gap-3 px-5 py-2.5">
                    <span class="flex-1 font-mono text-xs text-slate-300">{ip.ip}</span>
                    {#if ip.reason}<span class="hidden flex-1 truncate text-[11px] text-slate-500 sm:block">{ip.reason}</span>{/if}
                    <button class="btn btn-secondary btn-sm" disabled={!canModerate || !!busy} on:click={() => pardonIp(ip)}>
                      {#if busy === `pardon-ip:${ip.ip}`}<Loader2 size={12} class="animate-spin" />{:else}<Check size={12} />{/if} Unban
                    </button>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</div>
