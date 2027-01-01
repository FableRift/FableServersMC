<script>
  import { onMount, onDestroy, tick } from "svelte";
  import { get } from "svelte/store";
  import {
    Terminal, Search, ArrowDown, Trash2, Copy, Send, Loader2, Eraser, Wifi, Info, Square,
  } from "lucide-svelte";
  import { api, copyText } from "../../lib/api.js";
  import { logs, runtimes, stats, toast, formatUptime, flushPendingLogs } from "../../lib/stores.js";

  export let server;

  let command = "";
  let history = [];
  let histIndex = -1;
  let autoScroll = true;
  let filter = "";
  let logEl = null;
  let clearedBefore = 0;
  let prevLen = 0;
  let atBottom = true;
  let newSinceScroll = 0;
  let sending = false;

  $: rt = $runtimes[server.id] || { status: "stopped", players: [], startedAt: null };
  $: st = $stats[server.id] || {};
  $: status = rt.status || "stopped";
  $: canSend = status === "running" || status === "starting";
  $: entries = $logs[server.id] || [];
  $: if (entries.length < clearedBefore) clearedBefore = 0;
  $: visible = entries.slice(clearedBefore);
  $: q = filter.trim().toLowerCase();
  $: display = q ? visible.filter((e) => (e.line || "").toLowerCase().includes(q)) : visible;
  $: if (display.length !== prevLen) {
    const grew = display.length > prevLen;
    prevLen = display.length;
    if (autoScroll && atBottom) {
      newSinceScroll = 0;
      scrollToBottom();
    } else if (grew && prevLen > 0) {
      newSinceScroll++;
    }
  }
  $: if (autoScroll && atBottom && newSinceScroll > 0) {
    newSinceScroll = 0;
    scrollToBottom();
  }

  const QUICK = [
    { label: "save-all", cmd: "save-all", fill: false },
    { label: "list", cmd: "list", fill: false },
    { label: "tps", cmd: "tps", fill: false, paperOnly: true },
    { label: "say …", cmd: "say ", fill: true },
    { label: "whitelist on", cmd: "whitelist on", fill: false },
    { label: "weather clear", cmd: "weather clear", fill: false },
    { label: "stop", cmd: "stop", fill: false, danger: true },
  ];
  $: quickCommands = QUICK.filter((c) => !c.paperOnly || ["paper", "purpur", "folia"].includes(server.loader));

  onMount(async () => {
    try {
      // Live events are already queued in the store; only hydrate from the
      // backend when the in-memory history is empty (e.g. after an app reload
      // while a server was already running).
      flushPendingLogs();
      if ((get(logs)[server.id] || []).length === 0) {
        const fetched = await api.getLogs(server.id);
        const capped = fetched.length > 2500 ? fetched.slice(-2500) : fetched;
        flushPendingLogs();
        logs.update((m) => {
          if ((m[server.id] || []).length > 0) return m;
          return { ...m, [server.id]: capped };
        });
      }
      await tick();
      await scrollToBottom();
    } catch {
      // Console will still show live events.
    }
  });

  onDestroy(() => {});

  async function scrollToBottom() {
    await tick();
    if (logEl) {
      logEl.scrollTop = logEl.scrollHeight;
      atBottom = true;
    }
  }

  function onScroll() {
    if (!logEl) return;
    const near = logEl.scrollHeight - logEl.scrollTop - logEl.clientHeight < 44;
    atBottom = near;
    if (near) newSinceScroll = 0;
  }

  function lineClass(entry) {
    if (entry.stream === "command") return "text-fable-300 font-semibold";
    const line = entry.line || "";
    if (/\b(ERROR|SEVERE|FATAL)\b/.test(line) || /Exception|Caused by:/.test(line)) return "text-red-400";
    if (/\bWARN(ING)?\b/.test(line)) return "text-amberx-400";
    if (line.includes(" joined the game")) return "text-fable-300";
    if (line.includes(" left the game")) return "text-slate-500";
    if (line.includes("Done (") && line.includes("For help")) return "text-fable-300 font-medium";
    if (entry.stream === "system") return line.startsWith("Starting ") ? "text-fable-300" : "text-slate-500";
    if (line.startsWith("Starting minecraft server")) return "text-slate-400";
    return "text-slate-300";
  }

  async function send(cmdText = null) {
    const text = (cmdText != null ? cmdText : command).trim();
    if (!text) return;
    if (!canSend) {
      toast("Start the server before sending commands.", "warn");
      return;
    }
    sending = true;
    try {
      await api.sendCommand(server.id, text);
      if (cmdText == null) {
        if (history[history.length - 1] !== text) history = [...history.slice(-49), text];
        histIndex = -1;
        command = "";
      }
    } catch (e) {
      toast(String(e?.message || e), "error", "Command failed");
    } finally {
      sending = false;
    }
  }

  function onKeydown(e) {
    if (e.key === "ArrowUp") {
      e.preventDefault();
      if (!history.length) return;
      if (histIndex === -1) histIndex = history.length - 1;
      else histIndex = Math.max(0, histIndex - 1);
      command = history[histIndex];
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (histIndex === -1) return;
      if (histIndex < history.length - 1) {
        histIndex++;
        command = history[histIndex];
      } else {
        histIndex = -1;
        command = "";
      }
    }
  }

  function clearView() {
    clearedBefore = entries.length;
    newSinceScroll = 0;
    atBottom = true;
  }

  function focusInput() {
    tick().then(() => {
      const el = document.getElementById("console-command-input");
      if (el) el.focus();
    });
  }

  async function copyVisible() {
    const text = display.map((e) => e.line).join("\n");
    if (!text) {
      toast("There is nothing to copy.", "info");
      return;
    }
    const ok = await copyText(text);
    toast(ok ? `${display.length} lines copied to clipboard.` : "Could not copy to clipboard.", ok ? "success" : "warn");
  }
</script>

<div class="mx-auto flex h-full w-full min-w-0 max-w-[1440px] flex-col gap-3 p-5">
  <div class="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border border-ink-700 bg-[#07090c] shadow-panel">
    <!-- Console toolbar -->
    <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-ink-800 bg-ink-900/80 px-4 py-2.5">
      <div class="flex items-center gap-2">
        <Terminal size={15} class="text-fable-400" />
        <span class="text-[13px] font-semibold text-slate-200">Live console</span>
        {#if status === "running"}
          <span class="ml-1 inline-flex items-center gap-1.5 rounded-full bg-fable-500/10 px-2 py-0.5 text-[10.5px] font-semibold text-fable-300 ring-1 ring-fable-500/20"><span class="h-1.5 w-1.5 animate-pulse-dot rounded-full bg-fable-400"></span> Connected</span>
        {:else if status === "starting"}
          <span class="ml-1 inline-flex items-center gap-1.5 rounded-full bg-amberx-400/10 px-2 py-0.5 text-[10.5px] font-semibold text-amberx-400 ring-1 ring-amberx-400/20"><Loader2 size={10} class="animate-spin" /> Starting</span>
        {:else if status === "stopping"}
          <span class="ml-1 inline-flex items-center gap-1.5 rounded-full bg-orange-400/10 px-2 py-0.5 text-[10.5px] font-semibold text-orange-300 ring-1 ring-orange-400/20">Stopping</span>
        {:else if status === "crashed"}
          <span class="ml-1 inline-flex items-center gap-1.5 rounded-full bg-red-500/10 px-2 py-0.5 text-[10.5px] font-semibold text-red-300 ring-1 ring-red-500/20">Crashed</span>
        {:else}
          <span class="ml-1 inline-flex items-center gap-1.5 rounded-full bg-ink-800 px-2 py-0.5 text-[10.5px] font-semibold text-slate-500 ring-1 ring-ink-600">Offline</span>
        {/if}
      </div>
      <div class="ml-auto flex flex-wrap items-center gap-1.5">
        {#if status === "running"}
          <span class="mr-1 hidden items-center gap-3 text-[11px] text-slate-500 md:inline-flex">
            <span class="inline-flex items-center gap-1"><Wifi size={11} /> {(rt.players || []).length} online</span>
            <span>{formatUptime(st.uptimeSecs ?? rt.uptimeSecs ?? 0)}</span>
          </span>
        {/if}
        <div class="relative">
          <Search size={13} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500" />
          <input class="input input-sm w-[150px] pl-8 lg:w-[200px]" placeholder="Filter output…" bind:value={filter} aria-label="Filter console output" />
        </div>
        <button class="btn btn-ghost btn-sm {autoScroll ? '!text-fable-400' : ''}" on:click={() => { autoScroll = !autoScroll; if (autoScroll) scrollToBottom(); }} title="Automatically scroll to new log lines">
          <ArrowDown size={13} /> Auto-scroll {autoScroll ? "on" : "off"}
        </button>
        <button class="btn-icon" on:click={clearView} title="Clear console view (new output still appears)"><Eraser size={15} /></button>
        <button class="btn-icon" on:click={copyVisible} title="Copy visible log lines"><Copy size={15} /></button>
      </div>
    </div>

    <!-- Log area -->
    <div class="relative min-h-0 flex-1">
      <div bind:this={logEl} on:scroll={onScroll} class="console-scroll h-full overflow-y-auto px-4 py-3 font-mono text-[12px] leading-[1.7]">
        {#if display.length === 0}
          <div class="flex h-full min-h-[220px] flex-col items-center justify-center text-center font-sans">
            {#if q}
              <Search size={22} class="mb-2 text-slate-700" />
              <p class="text-xs text-slate-500">No log lines match “{filter}”.</p>
            {:else if canSend || status === "stopping"}
              <Loader2 size={22} class="mb-2 animate-spin text-slate-700" />
              <p class="text-xs text-slate-500">Waiting for the server to write output…</p>
            {:else}
              <Terminal size={22} class="mb-2 text-slate-700" />
              <p class="text-xs text-slate-500">{status === "crashed" ? "The server crashed. Start it again or check the log files in the Files tab." : "The console is quiet. Start the server to see its output here."}</p>
              {#if clearedBefore > 0 && entries.length > 0}<p class="mt-1 text-[11px] text-slate-600">View cleared — new output will appear here.</p>{/if}
            {/if}
          </div>
        {:else}
          {#each display as entry (entry)}
            <div class="whitespace-pre-wrap break-words px-1 hover:bg-white/[0.025] {lineClass(entry)}">{entry.line}</div>
          {/each}
        {/if}
      </div>

      {#if (!atBottom || !autoScroll) && newSinceScroll > 0}
        <button class="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full border border-fable-500/30 bg-ink-800/95 px-3 py-1.5 text-[11px] font-medium text-fable-300 shadow-pop backdrop-blur transition-colors hover:bg-ink-750" on:click={() => { atBottom = true; newSinceScroll = 0; scrollToBottom(); }}>
          <ArrowDown size={12} class="mr-1 inline" /> {newSinceScroll} new line{newSinceScroll === 1 ? "" : "s"} — jump to latest
        </button>
      {/if}
    </div>

    <!-- Quick commands -->
    {#if canSend}
      <div class="flex shrink-0 items-center gap-1.5 overflow-x-auto border-t border-ink-800 bg-ink-900/50 px-4 py-2">
        <span class="mr-1 shrink-0 text-[10px] font-semibold uppercase tracking-wider text-slate-600">Quick</span>
        {#each quickCommands as qc}
          <button
            class="shrink-0 rounded-md border px-2 py-1 font-mono text-[10.5px] transition-colors {qc.danger ? 'border-red-500/20 bg-red-500/5 text-red-300 hover:bg-red-500/15' : 'border-ink-700 bg-ink-800/70 text-slate-400 hover:border-ink-500 hover:text-slate-200'}"
            on:click={() => (qc.fill ? ((command = qc.cmd), focusInput()) : send(qc.cmd))}
          >{qc.label}</button>
        {/each}
      </div>
    {/if}

    <!-- Command input -->
    <form class="flex shrink-0 items-center gap-2 border-t border-ink-800 bg-ink-900/80 p-2.5" on:submit|preventDefault={() => send()}>
      <div class="flex min-w-0 flex-1 items-center gap-2 rounded-lg border border-ink-700 bg-[#0b0e13] px-3 py-2 transition-colors focus-within:border-fable-500/50 focus-within:ring-2 focus-within:ring-fable-500/10">
        <span class="select-none font-mono text-sm font-semibold {canSend ? 'text-fable-400' : 'text-slate-700'}">&gt;</span>
        <input
          id="console-command-input"
          class="min-w-0 flex-1 bg-transparent font-mono text-[13px] text-slate-100 placeholder:text-slate-600 focus:outline-none disabled:cursor-not-allowed"
          placeholder={canSend ? "Type a command and press Enter…  (↑ ↓ for history)" : "Start the server to run commands…"}
          bind:value={command}
          on:keydown={onKeydown}
          disabled={!canSend}
          autocomplete="off"
          spellcheck="false"
        />
      </div>
      <button type="submit" class="btn btn-primary" disabled={!canSend || !command.trim() || sending}>
        {#if sending}<Loader2 size={14} class="animate-spin" />{:else}<Send size={14} />{/if} Send
      </button>
    </form>
  </div>
  <p class="shrink-0 text-center text-[11px] text-slate-600">
    Commands are sent exactly as typed (without the leading slash, just like the Minecraft server console). Press <span class="kbd">↑</span> to recall previous commands.
  </p>
</div>
