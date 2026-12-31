<script>
  import { onMount, onDestroy } from "svelte";
  import {
    CalendarClock, Plus, Archive, RotateCw, Play, Square, Terminal, Loader2, Clock, Pencil,
    Trash2, AlertTriangle, Info, RefreshCw, CheckCircle2, XCircle, Zap, CalendarDays, Timer,
  } from "lucide-svelte";
  import Modal from "../../lib/components/Modal.svelte";
  import { api, onEvent } from "../../lib/api.js";
  import { toast, askConfirm, runtimes, formatDate, formatRelative } from "../../lib/stores.js";

  export let server;

  const ACTIONS = {
    backup: { label: "Create backup", icon: Archive, color: "text-violet-300", bg: "bg-violet-400/10", ring: "ring-violet-400/20", desc: "Archive worlds, mods, plugins and configs into a zip." },
    restart: { label: "Restart server", icon: RotateCw, color: "text-amberx-400", bg: "bg-amberx-400/10", ring: "ring-amberx-400/20", desc: "Gracefully stop the server and start it again." },
    start: { label: "Start server", icon: Play, color: "text-fable-400", bg: "bg-fable-500/10", ring: "ring-fable-500/20", desc: "Start the server if it is currently stopped." },
    stop: { label: "Stop server", icon: Square, color: "text-orange-300", bg: "bg-orange-400/10", ring: "ring-orange-400/20", desc: "Gracefully stop the server with /stop." },
    command: { label: "Run console command", icon: Terminal, color: "text-sky-300", bg: "bg-sky-400/10", ring: "ring-sky-400/20", desc: "Send any command to the server console." },
  };
  const INTERVAL_PRESETS = [
    { label: "30 min", value: 30 },
    { label: "1 hour", value: 60 },
    { label: "6 hours", value: 360 },
    { label: "12 hours", value: 720 },
    { label: "24 hours", value: 1440 },
    { label: "3 days", value: 4320 },
  ];

  let tasks = [];
  let loading = true;
  let loadError = "";
  let modalOpen = false;
  let editingId = null;
  let form = blankForm();
  let formError = "";
  let saving = false;
  let busyId = null;
  let togglingId = null;
  let destroyed = false;
  let unlisten = null;
  let timezone = "local time";
  try { timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "local time"; } catch {}

  $: rt = $runtimes[server.id] || { status: "stopped" };
  $: status = rt.status || "stopped";
  $: enabledCount = tasks.filter((t) => t.enabled).length;
  $: canSave = !!form.name.trim()
    && !!ACTIONS[form.action]
    && (form.action !== "command" || !!form.value.trim())
    && (form.schedule === "daily"
      ? /^\d{2}:\d{2}$/.test(String(form.time || ""))
      : Number.isFinite(Number(form.intervalMinutes)) && Number(form.intervalMinutes) >= 1 && Number(form.intervalMinutes) <= 10080);
  $: summaryText = formSummary(form);

  onMount(() => {
    load();
    onEvent("task-ran", (p) => {
      if (p.serverId === server.id) load(true);
    }).then((un) => {
      if (destroyed) un();
      else unlisten = un;
    });
  });
  onDestroy(() => {
    destroyed = true;
    if (unlisten) unlisten();
  });

  function blankForm() {
    return { name: "", action: "backup", value: "", schedule: "interval", intervalMinutes: 360, time: "04:00", enabled: true };
  }

  async function load(silent = false) {
    if (!silent) loading = tasks.length === 0;
    loadError = "";
    try {
      tasks = await api.listTasks(server.id);
    } catch (e) {
      loadError = String(e?.message || e);
    } finally {
      loading = false;
    }
  }

  function validateForm(showAll = true) {
    if (!form.name.trim()) return "Give the task a name so you can recognize it later.";
    if (!ACTIONS[form.action]) return "Choose an action.";
    if (form.action === "command" && !form.value.trim()) return "Enter the console command to run (without the leading slash).";
    if (form.schedule === "interval") {
      const n = Number(form.intervalMinutes);
      if (!Number.isFinite(n) || n < 1 || n > 10080) return "Interval must be between 1 minute and 7 days (10080 minutes).";
    } else if (!/^\d{2}:\d{2}$/.test(String(form.time || ""))) {
      return "Choose a time of day.";
    }
    return "";
  }

  function openModal(task = null) {
    formError = "";
    if (task) {
      editingId = task.id;
      form = {
        id: task.id,
        name: task.name,
        action: task.action,
        value: task.value || "",
        schedule: task.schedule,
        intervalMinutes: task.intervalMinutes || 360,
        time: task.time || "04:00",
        enabled: task.enabled !== false,
      };
    } else {
      editingId = null;
      form = blankForm();
    }
    modalOpen = true;
  }

  function closeModal() {
    if (saving) return;
    modalOpen = false;
  }

  async function submitForm() {
    if (saving) return;
    formError = validateForm(true);
    if (formError) return;
    saving = true;
    try {
      const payload = {
        id: editingId || null,
        name: form.name.trim(),
        action: form.action,
        value: form.action === "command" ? form.value.trim() : "",
        schedule: form.schedule,
        intervalMinutes: Number(form.intervalMinutes) || 60,
        time: form.time || "04:00",
        enabled: !!form.enabled,
      };
      tasks = await api.saveTask(server.id, payload);
      modalOpen = false;
      toast(editingId ? "Task updated. The next run has been rescheduled." : "Task created and scheduled.", "success");
    } catch (e) {
      formError = String(e?.message || e);
    } finally {
      saving = false;
    }
  }

  async function toggleTask(task) {
    if (togglingId) return;
    togglingId = task.id;
    try {
      tasks = await api.saveTask(server.id, {
        id: task.id,
        name: task.name,
        action: task.action,
        value: task.value || "",
        schedule: task.schedule,
        intervalMinutes: task.intervalMinutes,
        time: task.time,
        enabled: !task.enabled,
      });
    } catch (e) {
      toast(String(e?.message || e), "error");
    } finally {
      togglingId = null;
    }
  }

  async function runNow(task) {
    if (busyId) return;
    busyId = task.id;
    try {
      tasks = await api.runTaskNow(server.id, task.id);
    } catch (e) {
      toast(String(e?.message || e), "error", "Task failed", 7000);
    } finally {
      busyId = null;
    }
  }

  async function removeTask(task) {
    const ok = await askConfirm({ title: `Delete “${task.name}”?`, message: "This scheduled task will be removed. The backup files and other results it already produced are kept.", confirmText: "Delete task", danger: true });
    if (!ok) return;
    try {
      tasks = await api.deleteTask(server.id, task.id);
      toast("Scheduled task deleted.", "success");
    } catch (e) {
      toast(String(e?.message || e), "error");
    }
  }

  function humanInterval(minutes) {
    const m = Number(minutes) || 0;
    if (m < 60) return `${m} minute${m === 1 ? "" : "s"}`;
    const days = Math.floor(m / 1440);
    const hours = Math.floor((m % 1440) / 60);
    const mins = m % 60;
    const parts = [];
    if (days) parts.push(`${days} day${days === 1 ? "" : "s"}`);
    if (hours) parts.push(`${hours} hour${hours === 1 ? "" : "s"}`);
    if (mins) parts.push(`${mins} minute${mins === 1 ? "" : "s"}`);
    return parts.join(" ");
  }

  function scheduleLabel(task) {
    if (task.schedule === "daily") return `Every day at ${task.time}`;
    return `Every ${humanInterval(task.intervalMinutes)}`;
  }

  function formSummary(f) {
    const src = f || form;
    const action = ACTIONS[src.action];
    let actionText = action?.label.toLowerCase() || "run";
    if (src.action === "command" && src.value.trim()) actionText = `run /${src.value.trim()}`;
    const when = src.schedule === "daily" ? `every day at ${src.time || "04:00"}` : `every ${humanInterval(src.intervalMinutes)}`;
    return `${src.name.trim() || "This task"} will ${actionText} ${when}.`;
  }

  function setSchedule(sched) {
    form = { ...form, schedule: sched };
  }
  function setAction(action) {
    form = { ...form, action };
  }
  function setIntervalPreset(v) {
    form = { ...form, intervalMinutes: v };
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1200px] px-5 py-5">
    <!-- Header -->
    <div class="mb-5 flex flex-wrap items-end justify-between gap-4">
      <div>
        <div class="mb-1 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-sky-300"><CalendarClock size={13} /> Automation</div>
        <h2 class="text-xl font-bold tracking-tight text-white">Scheduled tasks</h2>
        <p class="mt-1 max-w-2xl text-[13px] text-slate-500">Automate backups, restarts, starts, stops and console commands. Tasks run automatically while Fable Servers is open.</p>
      </div>
      <div class="flex items-center gap-2">
        <button class="btn-icon" on:click={() => load(true)} title="Refresh tasks"><RefreshCw size={15} class={loading ? "animate-spin" : ""} /></button>
        <button class="btn btn-primary" on:click={() => openModal(null)}><Plus size={16} /> New task</button>
      </div>
    </div>

    <!-- Info strip -->
    <div class="mb-5 flex flex-wrap items-center gap-x-5 gap-y-2 rounded-xl border border-ink-700/70 bg-ink-900/40 px-4 py-3 text-xs text-slate-500">
      <span class="inline-flex items-center gap-1.5"><Zap size={13} class="text-sky-300" /> {enabledCount} active task{enabledCount === 1 ? "" : "s"} of {tasks.length}</span>
      <span class="inline-flex items-center gap-1.5"><Clock size={13} /> Timezone: <span class="text-slate-300">{timezone}</span></span>
      <span class="inline-flex items-center gap-1.5"><Info size={13} /> Overdue tasks run once shortly after Fable starts.</span>
    </div>

    {#if loading}
      <div class="space-y-3">
        {#each Array(3) as _}<div class="card flex items-center gap-4 p-4"><div class="h-10 w-10 skeleton"></div><div class="flex-1 space-y-2"><div class="h-4 w-1/4 skeleton"></div><div class="h-3 w-1/2 skeleton"></div></div><div class="h-6 w-9 skeleton"></div></div>{/each}
      </div>
    {:else if loadError}
      <div class="card flex flex-col items-center px-6 py-12 text-center">
        <AlertTriangle size={22} class="mb-2 text-red-400" />
        <p class="text-sm font-medium text-slate-200">Could not load scheduled tasks</p>
        <p class="mt-1 text-xs text-slate-500">{loadError}</p>
        <button class="btn btn-secondary btn-sm mt-3" on:click={() => load()}><RefreshCw size={13} /> Retry</button>
      </div>
    {:else if tasks.length === 0}
      <div class="card flex flex-col items-center px-6 py-14 text-center">
        <div class="mb-4 flex h-14 w-14 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-sky-300"><CalendarClock size={26} /></div>
        <h3 class="text-base font-semibold text-white">Put your server on autopilot</h3>
        <p class="mt-1.5 max-w-lg text-[13px] leading-relaxed text-slate-500">Create your first scheduled task — for example an automatic backup every night at 04:00, or a friendly broadcast every few hours.</p>
        <button class="btn btn-primary mt-5" on:click={() => openModal(null)}><Plus size={16} /> Create your first task</button>
        <div class="mt-6 grid w-full max-w-xl gap-2 sm:grid-cols-2">
          {#each [
            { icon: Archive, title: "Nightly backups", text: "Backup every day at 04:00 while everyone sleeps." },
            { icon: RotateCw, title: "Scheduled restart", text: "Restart the server every 12 hours to keep it fresh." },
            { icon: Terminal, title: "Timed announcements", text: "Run /say with event reminders every hour." },
            { icon: Play, title: "Start on schedule", text: "Open the server at a set time for a community event." },
          ] as ex}
            <button class="flex items-start gap-2.5 rounded-xl border border-ink-700/70 bg-ink-900/40 p-3 text-left transition-colors hover:border-ink-500 hover:bg-ink-800/60" on:click={() => { form = blankForm(); const preset = ex.title; if (preset === "Nightly backups") { form.name = "Nightly backup"; form.action = "backup"; form.schedule = "daily"; form.time = "04:00"; } else if (preset === "Scheduled restart") { form.name = "Regular restart"; form.action = "restart"; form.schedule = "interval"; form.intervalMinutes = 720; } else if (preset === "Timed announcements") { form.name = "Hourly announcement"; form.action = "command"; form.value = "say Welcome to the server!"; form.schedule = "interval"; form.intervalMinutes = 60; } else { form.name = "Start server"; form.action = "start"; form.schedule = "daily"; form.time = "09:00"; } editingId = null; formError = ""; modalOpen = true; }}>
              <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-ink-800 text-sky-300 ring-1 ring-ink-700"><svelte:component this={ex.icon} size={14} /></div>
              <div><div class="text-xs font-semibold text-slate-200">{ex.title}</div><div class="mt-0.5 text-[11px] leading-relaxed text-slate-500">{ex.text}</div></div>
            </button>
          {/each}
        </div>
      </div>
    {:else}
      <div class="space-y-3">
        {#each tasks as task (task.id)}
          {@const meta = ACTIONS[task.action] || ACTIONS.command}
          {@const busy = busyId === task.id}
          <div class="card card-hover relative overflow-hidden p-4 {!task.enabled ? 'opacity-70' : ''}">
            <div class="flex flex-col gap-4 sm:flex-row sm:items-start">
              <div class="flex min-w-0 flex-1 items-start gap-3.5">
                <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl {meta.bg} {meta.color} ring-1 {meta.ring}">
                  <svelte:component this={meta.icon} size={18} />
                </div>
                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <h3 class="text-[14px] font-semibold text-slate-100">{task.name}</h3>
                    <span class="badge bg-ink-750 text-slate-400">{meta.label}</span>
                    {#if !task.enabled}<span class="badge bg-ink-700 text-slate-400">Paused</span>{/if}
                  </div>
                  {#if task.action === "command" && task.value}
                    <div class="mt-1.5 inline-flex max-w-full items-center rounded-md border border-ink-700 bg-ink-900 px-2 py-1 font-mono text-[11px] text-sky-300"><span class="mr-1 text-slate-600">/</span><span class="truncate">{task.value}</span></div>
                  {:else}
                    <p class="mt-1 text-[11.5px] text-slate-500">{meta.desc}</p>
                  {/if}
                  <div class="mt-2.5 flex flex-wrap items-center gap-x-4 gap-y-1.5 text-[11.5px]">
                    <span class="inline-flex items-center gap-1.5 text-slate-300">
                      {#if task.schedule === "daily"}<CalendarDays size={12} class="text-slate-500" />{:else}<Timer size={12} class="text-slate-500" />{/if}
                      {scheduleLabel(task)}
                    </span>
                    {#if task.enabled}
                      <span class="inline-flex items-center gap-1.5 text-slate-500" title={formatDate(new Date(task.nextRun * 1000).toISOString())}>
                        <Clock size={12} /> Next run <span class="font-medium text-slate-300">{formatRelative(task.nextRun)}</span>
                      </span>
                    {/if}
                    {#if task.lastRun}
                      <span class="inline-flex items-center gap-1.5 text-slate-500">
                        {#if task.lastResult?.toLowerCase().includes("fail") || task.lastResult?.toLowerCase().includes("not found") || task.lastResult?.toLowerCase().includes("error")}<XCircle size={12} class="text-red-400" />{:else}<CheckCircle2 size={12} class="text-fable-400" />{/if}
                        Last run {formatRelative(task.lastRun)}{#if task.lastResult}<span class="max-w-[220px] truncate text-slate-500" title={task.lastResult}> · {task.lastResult}</span>{/if}
                      </span>
                    {:else}
                      <span class="inline-flex items-center gap-1.5 text-slate-600"><Clock size={12} /> Never run yet</span>
                    {/if}
                  </div>
                </div>
              </div>
              <div class="flex shrink-0 flex-wrap items-center gap-1.5 sm:justify-end">
                <button class="btn btn-secondary btn-sm" disabled={busy || !!busyId} on:click={() => runNow(task)} title="Run this task immediately">
                  {#if busy}<Loader2 size={12} class="animate-spin" />{:else}<Zap size={12} />{/if} Run now
                </button>
                <button class="btn-icon" disabled={saving} on:click={() => openModal(task)} title="Edit task"><Pencil size={14} /></button>
                <button class="btn-icon hover:!bg-red-500/10 hover:!text-red-400" disabled={saving} on:click={() => removeTask(task)} title="Delete task"><Trash2 size={14} /></button>
                {#if togglingId === task.id}
                  <span class="flex h-5 w-9 items-center justify-center"><Loader2 size={13} class="animate-spin text-slate-500" /></span>
                {:else}
                  <button
                    class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors focus-visible:ring-2 focus-visible:ring-fable-400/60 {task.enabled ? 'bg-fable-500' : 'bg-ink-600'}"
                    role="switch"
                    aria-checked={task.enabled}
                    aria-label={task.enabled ? `Pause ${task.name}` : `Enable ${task.name}`}
                    title={task.enabled ? "Pause task" : "Enable task"}
                    on:click={() => toggleTask(task)}
                  >
                    <span class="pointer-events-none inline-block h-3.5 w-3.5 rounded-full bg-white shadow transition-transform {task.enabled ? 'translate-x-[18px]' : 'translate-x-0.5'}"></span>
                  </button>
                {/if}
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}

    <p class="mt-5 flex items-start gap-2 text-[11.5px] leading-relaxed text-slate-600">
      <Info size={13} class="mt-0.5 shrink-0" />
      <span>Scheduled tasks live in this server's data folder and are evaluated every 15 seconds. Restarting, starting or stopping the server keeps tasks intact. Backups created by tasks appear in the Backups tab and count toward the backup history.</span>
    </p>
  </div>
</div>

<!-- Task editor -->
<Modal show={modalOpen} title={editingId ? "Edit scheduled task" : "New scheduled task"} subtitle="Tasks run while Fable Servers is open, using your local timezone." size="md" onClose={closeModal} closable={!saving}>
  <form on:submit|preventDefault={submitForm} class="space-y-4">
    <div>
      <label class="label" for="task-name">Task name</label>
      <input id="task-name" class="input" placeholder="e.g. Nightly backup" bind:value={form.name} maxlength="60" autocomplete="off" />
    </div>

    <div>
      <label class="label" for="task-action">Action</label>
      <select id="task-action" class="select" value={form.action} on:change={(e) => setAction(e.currentTarget.value)}>
        {#each Object.entries(ACTIONS) as [id, a]}
          <option value={id}>{a.label}</option>
        {/each}
      </select>
      {#if form.action}<p class="hint mt-1.5">{ACTIONS[form.action].desc}</p>{/if}
    </div>

    {#if form.action === "command"}
      <div>
        <label class="label" for="task-command">Console command</label>
        <div class="flex items-center rounded-lg border border-ink-600 bg-ink-900 transition-colors focus-within:border-fable-500/70 focus-within:ring-2 focus-within:ring-fable-500/15">
          <span class="select-none pl-3 font-mono text-sm text-slate-500">/</span>
          <input id="task-command" class="w-full bg-transparent px-1.5 py-2 font-mono text-[13px] text-slate-100 placeholder:text-slate-600 focus:outline-none" placeholder="say Server restarting in 5 minutes" bind:value={form.value} spellcheck="false" autocomplete="off" />
        </div>
        <p class="hint mt-1.5">The server must be running when the task fires, otherwise the command is reported as failed. Commands work like the server console (no leading slash).</p>
      </div>
    {/if}

    <div>
      <span class="label">Schedule</span>
      <div class="grid grid-cols-2 gap-2">
        <button type="button" class="flex items-center gap-2.5 rounded-xl border p-3 text-left transition-colors {form.schedule === 'interval' ? 'border-fable-500/50 bg-fable-500/[0.06]' : 'border-ink-700 bg-ink-900/40 hover:border-ink-500'}" on:click={() => setSchedule("interval")}>
          <Timer size={16} class={form.schedule === "interval" ? "text-fable-400" : "text-slate-500"} />
          <div><div class="text-xs font-semibold text-slate-100">Repeat interval</div><div class="mt-0.5 text-[11px] text-slate-500">Every N minutes or hours</div></div>
        </button>
        <button type="button" class="flex items-center gap-2.5 rounded-xl border p-3 text-left transition-colors {form.schedule === 'daily' ? 'border-fable-500/50 bg-fable-500/[0.06]' : 'border-ink-700 bg-ink-900/40 hover:border-ink-500'}" on:click={() => setSchedule("daily")}>
          <CalendarDays size={16} class={form.schedule === "daily" ? "text-fable-400" : "text-slate-500"} />
          <div><div class="text-xs font-semibold text-slate-100">Time of day</div><div class="mt-0.5 text-[11px] text-slate-500">Every day at HH:MM</div></div>
        </button>
      </div>
    </div>

    {#if form.schedule === "interval"}
      <div>
        <label class="label" for="task-interval">Repeat every</label>
        <div class="flex items-center gap-2">
          <input id="task-interval" class="input w-28" type="number" min="1" max="10080" bind:value={form.intervalMinutes} />
          <span class="text-sm text-slate-400">minutes</span>
          <span class="ml-auto text-xs text-slate-500">≈ every {humanInterval(form.intervalMinutes)}</span>
        </div>
        <div class="mt-2 flex flex-wrap gap-1.5">
          {#each INTERVAL_PRESETS as p}
            <button type="button" class="chip transition-colors {Number(form.intervalMinutes) === p.value ? '!border-fable-500/40 !bg-fable-500/10 !text-fable-300' : 'hover:text-slate-200'}" on:click={() => setIntervalPreset(p.value)}>{p.label}</button>
          {/each}
        </div>
      </div>
    {:else}
      <div>
        <label class="label" for="task-time">Run every day at</label>
        <input id="task-time" class="input w-40 font-mono" type="time" bind:value={form.time} />
        <p class="hint mt-1.5">Uses your computer's local timezone ({timezone}).</p>
      </div>
    {/if}

    <label class="flex cursor-pointer items-center gap-3 rounded-xl border border-ink-700 bg-ink-900/40 px-3.5 py-3">
      <input type="checkbox" class="h-4 w-4 rounded border-ink-500 bg-ink-900" bind:checked={form.enabled} />
      <span class="text-xs text-slate-300">Task is enabled <span class="text-slate-600">— uncheck to save it paused</span></span>
    </label>

    <div class="flex items-start gap-2.5 rounded-xl border border-sky-400/20 bg-sky-400/5 px-3.5 py-3 text-xs leading-relaxed text-sky-200">
      <Info size={14} class="mt-0.5 shrink-0 text-sky-300" />
      <span>{summaryText}{form.action === "restart" && status !== "running" ? " The server is currently not running — a restart will simply start it." : ""}</span>
    </div>

    {#if formError}
      <div class="flex items-start gap-2 rounded-xl border border-red-500/25 bg-red-500/5 px-3.5 py-2.5 text-xs text-red-300"><AlertTriangle size={14} class="mt-0.5 shrink-0" /><span class="break-words">{formError}</span></div>
    {/if}

    <div class="flex justify-end gap-2 pt-1">
      <button type="button" class="btn btn-secondary" on:click={closeModal} disabled={saving}>Cancel</button>
      <button type="submit" class="btn btn-primary" disabled={!canSave || saving}>
        {#if saving}<Loader2 size={14} class="animate-spin" />{:else}<CheckCircle2 size={14} />{/if}
        {editingId ? "Save changes" : "Create task"}
      </button>
    </div>
  </form>
</Modal>
