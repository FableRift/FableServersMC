<script>
  import { onMount } from "svelte";
  import {
    Save, Undo2, Cpu, MemoryStick, FolderOpen, Info, AlertTriangle, Loader2, Check, Server,
    Trash2, RotateCw, Play, Clock, FileText, KeyRound, Sparkles, ShieldAlert, RefreshCw,
  } from "lucide-svelte";
  import { api } from "../../lib/api.js";
  import {
    meta, runtimes, toast, askConfirm, askText, upsertServer, removeServerFromStore, navigate,
    formatDate,
  } from "../../lib/stores.js";
  import { loaderName, JAVA_FLAG_PRESETS, importSourceInfo } from "../../lib/loaders.js";

  export let server;

  let initialized = false;
  let form = null;
  let initialJson = "";
  let saving = false;
  let error = "";
  let customJavaPath = "";
  let customJavaInfo = null;
  let customJavaError = "";
  let testingJava = false;
  let deleting = false;

  $: rt = $runtimes[server.id] || { status: "stopped" };
  $: running = ["starting", "running", "stopping", "restarting"].includes(rt.status || "stopped");
  $: javas = $meta?.java || [];
  $: dirty = !!form && JSON.stringify(form) !== initialJson;
  $: totalMem = $meta?.totalMemoryMb || 0;
  $: maxAlloc = Math.max(1024, Math.floor(((totalMem || 16384) - 512) / 256) * 256);
  $: reqJava = recommendedJava(server.mcVersion);
  $: effectiveJava = form ? (form.javaIsCustom ? customJavaInfo : javas.find((j) => j.path === form.javaPath) || null) : null;
  $: packSource = importSourceInfo(server.modpack);
  $: effectiveJavaPath = form ? (form.javaIsCustom ? customJavaPath.trim() : form.javaPath) : "";
  $: javaTooOld = reqJava != null && effectiveJava != null && effectiveJava.major < reqJava;
  $: formValid = !!form && form.name.trim().length > 0 && Number.isInteger(Number(form.port)) && Number(form.port) >= 1 && Number(form.port) <= 65535 && Number(form.memoryMaxMb) >= 256 && Number(form.memoryMinMb) >= 0 && Number(form.memoryMinMb) <= Number(form.memoryMaxMb) && !!effectiveJavaPath;

  onMount(() => {
    initForm();
  });

  // Re-init if metadata arrives after mount and we haven't initialized yet
  $: if (!initialized && server && $meta) {
    initialized = true;
    initForm();
  }

  function recommendedJava(mc) {
    if (!mc) return null;
    if (String(mc).startsWith("26.")) return 25;
    const n = String(mc).split(/[^0-9]+/).filter(Boolean).map(Number);
    if (n.length < 2 || n[0] !== 1) return null;
    const minor = n[1];
    const patch = n[2] || 0;
    if (minor >= 21) return 21;
    if (minor === 20 && patch >= 5) return 21;
    if (minor >= 18) return 17;
    if (minor === 17) return 16;
    return 8;
  }

  function initForm() {
    const list = $meta?.java || [];
    const known = list.find((j) => j.path === server.javaPath);
    customJavaPath = known ? "" : server.javaPath || "";
    customJavaInfo = null;
    customJavaError = "";
    form = {
      name: server.name,
      port: server.port,
      memoryMinMb: server.memoryMinMb,
      memoryMaxMb: server.memoryMaxMb,
      javaIsCustom: !known,
      javaPath: known ? known.path : "__custom__",
      javaMajor: server.javaMajor ?? (known?.major ?? null),
      jvmArgs: server.jvmArgs || "",
      autoStart: !!server.autoStart,
      autoRestart: !!server.autoRestart,
      autoRestartDelaySecs: server.autoRestartDelaySecs || 10,
      notes: server.notes || "",
    };
    initialJson = JSON.stringify(form);
    error = "";
  }

  function discard() {
    initForm();
  }

  function selectJava(value) {
    if (value === "__custom__") {
      form = { ...form, javaIsCustom: true, javaPath: "__custom__" };
    } else {
      const j = javas.find((x) => x.path === value);
      form = { ...form, javaIsCustom: false, javaPath: value, javaMajor: j?.major ?? null };
    }
  }

  async function testCustomJava() {
    testingJava = true;
    customJavaError = "";
    customJavaInfo = null;
    try {
      customJavaInfo = await api.probeJava(customJavaPath.trim());
      form = { ...form, javaMajor: customJavaInfo.major };
    } catch (e) {
      customJavaError = String(e?.message || e);
    } finally {
      testingJava = false;
    }
  }

  function applyMemorySlider(value) {
    const v = Math.round(Number(value) / 256) * 256;
    form = { ...form, memoryMaxMb: Math.max(256, Math.min(maxAlloc, v)) };
    if (form.memoryMinMb > form.memoryMaxMb) form = { ...form, memoryMinMb: form.memoryMaxMb };
  }

  function applyPreset(preset) {
    form = { ...form, jvmArgs: form.jvmArgs.trim() ? `${form.jvmArgs.trim()} ${preset.flags}` : preset.flags };
  }

  async function save() {
    if (!form || saving || !dirty) return;
    if (!formValid) {
      error = "Please fix the highlighted fields before saving.";
      return;
    }
    saving = true;
    error = "";
    try {
      const updated = await api.updateServer({
        id: server.id,
        name: form.name.trim(),
        javaPath: effectiveJavaPath,
        javaMajor: form.javaMajor ?? effectiveJava?.major ?? null,
        memoryMinMb: Number(form.memoryMinMb) || 0,
        memoryMaxMb: Number(form.memoryMaxMb),
        port: Number(form.port),
        jvmArgs: form.jvmArgs.trim(),
        autoStart: !!form.autoStart,
        autoRestart: !!form.autoRestart,
        autoRestartDelaySecs: Number(form.autoRestartDelaySecs) || 10,
        notes: form.notes,
      });
      upsertServer(updated);
      server = updated;
      initForm();
      toast(`Settings saved${running ? " — restart the server to apply memory, Java, port and JVM flag changes" : ""}.`, "success");
    } catch (e) {
      error = String(e?.message || e);
    } finally {
      saving = false;
    }
  }

  async function deleteServer() {
    if (deleting) return;
    const typed = await askText({
      title: `Delete “${server.name}”?`,
      message: "This permanently deletes the server folder — worlds, mods, plugins, configs, logs and backups. It cannot be undone.\n\nType the server name below to continue.",
      label: `Server name`,
      placeholder: server.name,
      confirmText: "Continue",
      mono: true,
      validate: (v) => (v !== server.name ? "The name doesn't match exactly" : null),
    });
    if (typed == null) return;
    const ok = await askConfirm({
      title: "Permanently delete this server?",
      message: `Everything inside the server folder will be erased from disk.${running ? " The running server process will be killed first." : ""}`,
      detail: `${$meta?.serversDir || "servers"}/${server.id}`,
      confirmText: "Delete server forever",
      danger: true,
    });
    if (!ok) return;
    deleting = true;
    try {
      await api.deleteServer(server.id);
      removeServerFromStore(server.id);
      toast(`${server.name} was deleted.`, "success");
      navigate({ name: "dashboard" });
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not delete server", 8000);
    } finally {
      deleting = false;
    }
  }

  async function openFolder() {
    try {
      await api.openServerPath(server.id, "");
    } catch (e) {
      toast(String(e?.message || e), "warn");
    }
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1100px] px-5 py-5">
    <!-- Header -->
    <div class="mb-5 flex flex-wrap items-end justify-between gap-4">
      <div>
        <div class="mb-1 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-slate-400"><Server size={13} /> Server settings</div>
        <h2 class="text-xl font-bold tracking-tight text-white">Configuration</h2>
        <p class="mt-1 text-[13px] text-slate-500">Control how {server.name} launches, how much memory and Java it uses, and how it behaves on crashes.</p>
      </div>
      <div class="flex items-center gap-2">
        {#if dirty}<button class="btn btn-secondary" disabled={saving} on:click={discard}><Undo2 size={15} /> Discard</button>{/if}
        <button class="btn btn-primary" disabled={!dirty || saving || !formValid} on:click={save}>
          {#if saving}<Loader2 size={15} class="animate-spin" />{:else}<Save size={15} />{/if} {saving ? "Saving…" : "Save changes"}
        </button>
      </div>
    </div>

    {#if running}
      <div class="mb-4 flex items-start gap-2.5 rounded-xl border border-amberx-400/20 bg-amberx-400/5 px-3.5 py-2.5 text-xs leading-relaxed text-amberx-400">
        <Info size={14} class="mt-0.5 shrink-0" />
        <span>The server is running. Memory, Java, JVM flags, port and launch behaviour changes apply after a restart. The server name updates everywhere immediately.</span>
      </div>
    {/if}
    {#if error}
      <div class="mb-4 flex items-start gap-2.5 rounded-xl border border-red-500/25 bg-red-500/5 px-3.5 py-2.5 text-xs leading-relaxed text-red-300">
        <AlertTriangle size={14} class="mt-0.5 shrink-0" /><span class="break-words">{error}</span>
      </div>
    {/if}

    {#if !form}
      <div class="card space-y-3 p-5"><div class="h-5 w-1/3 skeleton"></div><div class="h-9 w-full skeleton"></div><div class="h-24 w-full skeleton"></div></div>
    {:else}
      <div class="space-y-5">
        <!-- General -->
        <section class="card p-5">
          <div class="mb-4 flex items-center gap-2"><FileText size={15} class="text-fable-400" /><h3 class="panel-title">General</h3></div>
          <div class="grid gap-4 sm:grid-cols-[1fr_170px]">
            <div>
              <label class="label" for="set-name">Server name</label>
              <input id="set-name" class="input" bind:value={form.name} maxlength="60" placeholder="My Minecraft Server" />
              <p class="hint mt-1.5">Shown in the sidebar, dashboard and window titles. Does not change the server folder.</p>
            </div>
            <div>
              <label class="label" for="set-port">Server port</label>
              <input id="set-port" class="input font-mono" type="number" min="1" max="65535" bind:value={form.port} />
              <p class="hint mt-1.5">Players connect on <span class="font-mono text-slate-400">{$meta?.localIp || "127.0.0.1"}:{form.port}</span></p>
            </div>
          </div>
          <div class="mt-4 grid gap-3 rounded-xl border border-ink-700/70 bg-ink-900/40 p-3.5 text-xs sm:grid-cols-3">
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Software</div><div class="mt-0.5 font-medium text-slate-200">{loaderName(server.loader)} <span class="font-normal text-slate-500">{server.loaderVersion || ""}</span></div></div>
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Minecraft version</div><div class="mt-0.5 font-medium text-slate-200">{server.mcVersion}</div></div>
            <div><div class="text-[10.5px] uppercase tracking-wider text-slate-600">Server folder</div><div class="mt-0.5 flex items-center gap-2"><span class="truncate font-mono text-[11px] text-slate-300" title={server.id}>{server.id}</span><button class="inline-flex items-center gap-1 text-fable-400 hover:text-fable-300" on:click={openFolder}><FolderOpen size={12} /> Open</button></div></div>
          </div>
          {#if server.modpack}
            <div class="mt-3 flex items-center gap-2.5 rounded-xl border border-ink-700/70 bg-ink-900/40 px-3.5 py-2.5">
              {#if server.modpack.iconUrl}<img src={server.modpack.iconUrl} alt="" class="h-8 w-8 rounded-lg object-cover" />{:else}<div class="flex h-8 w-8 items-center justify-center rounded-lg bg-ink-750 text-violet-300"><Sparkles size={15} /></div>{/if}
              <div class="min-w-0 flex-1"><div class="text-[10.5px] uppercase tracking-wider text-slate-600">{packSource.isLauncher ? packSource.sourceLine : "Installed modpack"}</div><div class="truncate text-xs font-medium text-slate-200">{server.modpack.title} <span class="font-normal text-slate-500">· {packSource.isLauncher ? packSource.label : server.modpack.versionNumber || server.modpack.versionId}</span></div></div>
              <span class="text-[11px] text-slate-600">Installed {formatDate(server.createdAt, false)}</span>
            </div>
          {/if}
        </section>

        <!-- Resources & Java -->
        <section class="card p-5">
          <div class="mb-4 flex items-center gap-2"><MemoryStick size={15} class="text-sky-400" /><h3 class="panel-title">Memory &amp; Java runtime</h3></div>
          <div class="grid gap-5 lg:grid-cols-2">
            <div class="rounded-xl border border-ink-700/70 bg-ink-900/40 p-4">
              <div class="mb-3 flex items-center justify-between">
                <span class="text-xs font-semibold text-slate-200">Heap allocation</span>
                <span class="rounded-md bg-ink-750 px-2 py-0.5 font-mono text-xs text-fable-300">{(form.memoryMaxMb / 1024).toFixed(1)} GB max</span>
              </div>
              <input type="range" min="256" max={Math.max(1024, maxAlloc)} step="256" value={form.memoryMaxMb} on:input={(e) => applyMemorySlider(e.currentTarget.value)} class="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-ink-600 accent-fable-500" aria-label="Maximum memory" />
              <div class="mt-1.5 flex justify-between text-[10.5px] text-slate-600"><span>256 MB</span><span>{totalMem ? `${(maxAlloc / 1024).toFixed(1)} GB max on this PC` : "System memory unknown"}</span></div>
              <div class="mt-3 grid grid-cols-2 gap-3">
                <div><label class="label" for="set-memmin">Initial heap (MB)</label><input id="set-memmin" class="input input-sm" type="number" min="0" max={form.memoryMaxMb} step="256" bind:value={form.memoryMinMb} /><p class="mt-1 text-[10.5px] text-slate-600">0 = match maximum</p></div>
                <div><label class="label" for="set-memmax">Maximum heap (MB)</label><input id="set-memmax" class="input input-sm" type="number" min="256" step="256" bind:value={form.memoryMaxMb} /><p class="mt-1 text-[10.5px] text-slate-600">More RAM = more players &amp; mods</p></div>
              </div>
              {#if Number(form.memoryMinMb) > Number(form.memoryMaxMb)}<p class="mt-2 text-[11px] text-red-400">Initial heap cannot be greater than maximum heap.</p>{/if}
            </div>

            <div class="rounded-xl border border-ink-700/70 bg-ink-900/40 p-4">
              <div class="mb-3 flex items-center justify-between">
                <span class="text-xs font-semibold text-slate-200">Java executable</span>
                {#if reqJava}<span class="badge bg-ink-750 text-slate-400">Needs Java {reqJava}+</span>{/if}
              </div>
              {#if javas.length}
                <select class="select input-sm" value={form.javaIsCustom ? "__custom__" : form.javaPath} on:change={(e) => selectJava(e.currentTarget.value)}>
                  {#each javas as j (j.path)}
                    <option value={j.path}>Java {j.major} · {j.vendor} ({j.version}) — {j.path}</option>
                  {/each}
                  <option value="__custom__">Custom Java path…</option>
                </select>
              {:else}
                <p class="mb-2 text-[11.5px] leading-relaxed text-amberx-400">No Java runtime was detected automatically. Enter the path to your Java executable below.</p>
              {/if}
              {#if form.javaIsCustom || javas.length === 0}
                <div class="mt-2 flex gap-1.5">
                  <input class="input input-sm flex-1 font-mono text-[11.5px]" placeholder={$meta?.os === "windows" ? "C:\\Program Files\\Java\\jdk-21\\bin\\java.exe" : "/usr/lib/jvm/java-21/bin/java"} bind:value={customJavaPath} on:input={() => { customJavaInfo = null; customJavaError = ""; }} />
                  <button class="btn btn-secondary btn-sm" disabled={!customJavaPath.trim() || testingJava} on:click={testCustomJava}>{#if testingJava}<Loader2 size={12} class="animate-spin" />{:else}Test{/if}</button>
                </div>
                {#if customJavaError}<p class="mt-1.5 break-words text-[11px] text-red-400">{customJavaError}</p>{/if}
                {#if customJavaInfo}<p class="mt-1.5 text-[11px] text-fable-400">Detected Java {customJavaInfo.major} · {customJavaInfo.vendor} ({customJavaInfo.version})</p>{/if}
              {/if}
              {#if javaTooOld}
                <div class="mt-2.5 flex items-start gap-2 rounded-lg border border-red-500/20 bg-red-500/5 px-2.5 py-2 text-[11px] leading-relaxed text-red-300"><AlertTriangle size={13} class="mt-0.5 shrink-0" /> Java {effectiveJava.major} is older than the required Java {reqJava}. The server will refuse to start with this runtime.</div>
              {:else if effectiveJava}
                <p class="mt-2 text-[11px] text-slate-500">Using Java {effectiveJava.major} · {effectiveJava.vendor} ({effectiveJava.arch}){reqJava ? " — meets the requirement." : "."}</p>
              {:else if effectiveJavaPath}
                <p class="mt-2 text-[11px] text-slate-500">Using custom path <span class="font-mono text-slate-400">{effectiveJavaPath}</span>. Click Test to verify it.</p>
              {/if}
              {#if effectiveJavaPath && reqJava}
                <p class="mt-1.5 text-[10.5px] text-slate-600">Running <span class="font-mono">{effectiveJavaPath}</span> with <span class="font-mono">-Xms{form.memoryMinMb || form.memoryMaxMb}M -Xmx{form.memoryMaxMb}M</span></p>
              {/if}
            </div>
          </div>

          <div class="mt-4">
            <label class="label" for="set-jvm"><Cpu size={12} class="mr-1 inline" /> JVM arguments</label>
            <textarea id="set-jvm" class="input min-h-[84px] resize-y font-mono text-[12px] leading-relaxed" placeholder="-XX:+UseG1GC …" bind:value={form.jvmArgs} spellcheck="false"></textarea>
            <div class="mt-2 flex flex-wrap items-center gap-1.5">
              <span class="mr-1 text-[10.5px] uppercase tracking-wider text-slate-600">Presets</span>
              {#each JAVA_FLAG_PRESETS as preset}
                <button class="chip transition-colors hover:border-fable-500/40 hover:text-fable-300" on:click={() => applyPreset(preset)} title={preset.description}>+ {preset.name}</button>
              {/each}
              {#if form.jvmArgs.trim()}<button class="chip text-red-300 hover:border-red-500/40" on:click={() => (form = { ...form, jvmArgs: "" })}>Clear</button>{/if}
            </div>
            <p class="hint mt-1.5">Passed to Java ahead of <span class="font-mono text-slate-400">-jar</span> (or written to <span class="font-mono text-slate-400">user_jvm_args.txt</span> for Forge/NeoForge). Flags are split on spaces.</p>
          </div>
        </section>

        <!-- Launch behaviour -->
        <section class="card p-5">
          <div class="mb-4 flex items-center gap-2"><RotateCw size={15} class="text-amberx-400" /><h3 class="panel-title">Launch behaviour</h3></div>
          <div class="grid gap-3 lg:grid-cols-2">
            <label class="flex cursor-pointer items-start gap-3 rounded-xl border border-ink-700/70 bg-ink-900/40 p-4">
              <input type="checkbox" class="mt-0.5 h-4 w-4 rounded border-ink-500 bg-ink-900" bind:checked={form.autoStart} />
              <div class="min-w-0">
                <div class="flex items-center gap-1.5 text-[13px] font-semibold text-slate-100"><Play size={13} class="text-fable-400" /> Start with Fable</div>
                <p class="mt-1 text-[11.5px] leading-relaxed text-slate-500">Automatically start this server when you open the app. Handy for a home server that should always be available.</p>
              </div>
            </label>
            <label class="flex cursor-pointer items-start gap-3 rounded-xl border border-ink-700/70 bg-ink-900/40 p-4">
              <input type="checkbox" class="mt-0.5 h-4 w-4 rounded border-ink-500 bg-ink-900" bind:checked={form.autoRestart} />
              <div class="min-w-0">
                <div class="flex items-center gap-1.5 text-[13px] font-semibold text-slate-100"><RotateCw size={13} class="text-amberx-400" /> Restart after a crash</div>
                <p class="mt-1 text-[11.5px] leading-relaxed text-slate-500">If the process exits unexpectedly with an error, start it again automatically. Manual stops and clean exits are never restarted.</p>
              </div>
            </label>
          </div>
          {#if form.autoRestart}
            <div class="mt-3 flex flex-wrap items-center gap-3 rounded-xl border border-ink-700/70 bg-ink-900/40 px-4 py-3">
              <Clock size={14} class="text-slate-500" />
              <label class="text-xs text-slate-300" for="set-delay">Wait before restarting</label>
              <input id="set-delay" class="input input-sm w-24" type="number" min="1" max="3600" bind:value={form.autoRestartDelaySecs} />
              <span class="text-xs text-slate-500">seconds</span>
              <span class="ml-auto text-[11px] text-slate-600">Useful to avoid tight crash loops — try 10–30 seconds.</span>
            </div>
          {/if}
          <div class="mt-3 rounded-xl border border-ink-700/70 bg-ink-900/40 p-4">
            <label class="label" for="set-notes">Private notes</label>
            <textarea id="set-notes" class="input min-h-[70px] resize-y text-[13px]" placeholder="Anything you want to remember about this server — seed, plugins, admin contact…" bind:value={form.notes}></textarea>
            <p class="hint mt-1.5">Stored in the server's configuration file. Never sent anywhere.</p>
          </div>
        </section>

        <!-- Danger zone -->
        <section class="rounded-2xl border border-red-500/25 bg-red-500/[0.03] p-5">
          <div class="mb-2 flex items-center gap-2"><ShieldAlert size={16} class="text-red-400" /><h3 class="text-sm font-semibold text-red-200">Danger zone</h3></div>
          <div class="flex flex-wrap items-center justify-between gap-4">
            <div class="max-w-xl">
              <p class="text-xs font-medium text-slate-200">Delete this server</p>
              <p class="mt-1 text-[11.5px] leading-relaxed text-slate-500">Permanently removes the server folder, including every world, mod, plugin, config, log and backup. This cannot be undone. Export important backups first.</p>
            </div>
            <button class="btn btn-danger" disabled={deleting} on:click={deleteServer}>
              {#if deleting}<Loader2 size={14} class="animate-spin" />{:else}<Trash2 size={14} />{/if} {deleting ? "Deleting…" : "Delete server"}
            </button>
          </div>
        </section>
      </div>
    {/if}
  </div>
</div>
