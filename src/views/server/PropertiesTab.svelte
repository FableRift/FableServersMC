<script>
  import { onMount } from "svelte";
  import {
    SlidersHorizontal, Search, Save, Undo2, Eye, EyeOff, RotateCcw, Loader2, AlertTriangle,
    Info, FileCode2, Check, Filter, RefreshCw, Settings2,
  } from "lucide-svelte";
  import { api } from "../../lib/api.js";
  import { toast, runtimes, askConfirm } from "../../lib/stores.js";
  import { PROPERTY_CATALOG, PROPERTY_BY_KEY, PROPERTY_CATEGORIES } from "../../lib/properties.js";

  export let server;

  let mode = "form"; // form | raw
  let values = {};
  let baseValues = {};
  let rawText = "";
  let baseRaw = "";
  let loading = true;
  let loadError = "";
  let saving = false;
  let search = "";
  let activeCategory = "all";
  let showModifiedOnly = false;
  let showSecrets = {};
  let collapsed = {};

  $: entries = (() => {
    const known = PROPERTY_CATALOG.map((d) => values[d.key] ?? d.default);
    const extras = Object.keys(values).filter((k) => !PROPERTY_BY_KEY[k]);
    return { known, extras };
  })();
  $: formDirty = JSON.stringify(values) !== JSON.stringify(baseValues);
  $: rawDirty = rawText !== baseRaw;
  $: dirty = formDirty || rawDirty;
  $: changedCount = PROPERTY_CATALOG.filter((d) => String(values[d.key] ?? d.default) !== String(d.default)).length
    + Object.keys(values).filter((k) => !PROPERTY_BY_KEY[k]).length;
  $: categoryCounts = (() => {
    const counts = {};
    for (const d of PROPERTY_CATALOG) {
      if (String(values[d.key] ?? d.default) !== String(d.default)) {
        counts[d.category] = (counts[d.category] || 0) + 1;
      }
    }
    counts.other = Object.keys(values).filter((k) => !PROPERTY_BY_KEY[k]).length;
    return counts;
  })();
  $: running = ["starting", "running", "stopping"].includes($runtimes[server.id]?.status);

  $: filterActive = !!search.trim() || showModifiedOnly || activeCategory !== "all";
  $: sections = (() => {
    const q = search.trim().toLowerCase();
    const out = [];
    for (const cat of PROPERTY_CATEGORIES) {
      let fields;
      if (cat.id === "other") {
        fields = Object.keys(values).filter((k) => !PROPERTY_BY_KEY[k]).map((key) => ({
          key,
          label: key,
          description: "Custom option found in server.properties. It is preserved when you save.",
          type: "text",
          default: baseValues[key] ?? "",
          category: "other",
          custom: true,
        }));
      } else {
        fields = PROPERTY_CATALOG.filter((d) => d.category === cat.id);
      }
      fields = fields.filter((f) => {
        if (showModifiedOnly) {
          const base = PROPERTY_CATALOG.find((d) => d.key === f.key)?.default;
          const isMod = f.custom ? true : String(values[f.key] ?? f.default) !== String(base ?? f.default);
          if (!isMod) return false;
        }
        if (!q) return true;
        const hay = `${f.key} ${f.label} ${f.description} ${values[f.key] ?? ""}`.toLowerCase();
        return hay.includes(q);
      });
      if (!fields.length) continue;
      out.push({ ...cat, fields });
    }
    return out;
  })();

  $: totalVisible = sections.reduce((n, s) => n + s.fields.length, 0);

  onMount(() => {
    reload();
  });

  async function reload() {
    loading = true;
    loadError = "";
    try {
      await loadFromBackend();
    } catch (e) {
      loadError = String(e?.message || e);
    } finally {
      loading = false;
    }
  }

  async function loadFromBackend() {
    const [props, file] = await Promise.all([
      api.readProperties(server.id),
      api.readTextFile(server.id, "server.properties").catch(() => null),
    ]);
    const loaded = {};
    for (const e of props || []) loaded[e.key] = e.value;
    const merged = {};
    for (const d of PROPERTY_CATALOG) merged[d.key] = loaded[d.key] ?? d.default;
    for (const k of Object.keys(loaded)) if (!PROPERTY_BY_KEY[k]) merged[k] = loaded[k];
    values = merged;
    baseValues = { ...merged };
    rawText = file?.content ?? serializeValues(merged);
    baseRaw = rawText;
  }

  function serializeValues(vals) {
    const lines = ["#Minecraft server properties", "#Managed by Fable Servers"];
    const keys = [...PROPERTY_CATALOG.map((d) => d.key), ...Object.keys(vals).filter((k) => !PROPERTY_BY_KEY[k])];
    for (const k of keys) {
      if (vals[k] === undefined) continue;
      lines.push(`${k}=${String(vals[k]).replace(/[\r\n]/g, " ")}`);
    }
    return lines.join("\n") + "\n";
  }

  function parseRaw(text) {
    const out = {};
    for (const raw of String(text || "").split(/\r?\n/)) {
      const line = raw.trim();
      if (!line || line.startsWith("#") || line.startsWith("!")) continue;
      const idx = line.search(/[=:]/);
      if (idx === -1) {
        out[line] = "";
      } else {
        const k = line.slice(0, idx).trim();
        const v = line.slice(idx + 1).trim();
        if (k) out[k] = v;
      }
    }
    return out;
  }

  function setValue(key, val) {
    values = { ...values, [key]: val };
  }

  function toggleBool(d) {
    setValue(d.key, String(values[d.key] ?? d.default) === "true" ? "false" : "true");
  }

  function resetField(d) {
    setValue(d.key, d.default);
  }

  function discardAll() {
    values = { ...baseValues };
    rawText = baseRaw;
  }

  async function confirmDiscardIfNeeded() {
    if (!dirty) return true;
    return await askConfirm({ title: "Discard unsaved changes?", message: "Your edits to server.properties have not been saved yet.", confirmText: "Discard changes", cancelText: "Keep editing", danger: true });
  }

  async function switchMode(next) {
    if (next === mode) return;
    if (next === "raw") {
      if (formDirty) rawText = serializeValues(values);
      mode = "raw";
    } else {
      if (rawDirty) {
        const parsed = parseRaw(rawText);
        const merged = { ...baseValues };
        for (const k of Object.keys(parsed)) merged[k] = parsed[k];
        values = merged;
      }
      rawText = baseRaw;
      mode = "form";
    }
  }

  async function save() {
    if (!dirty || saving) return;
    saving = true;
    try {
      if (mode === "raw") {
        await api.writeTextFile(server.id, "server.properties", rawText);
      } else {
        const keys = [...PROPERTY_CATALOG.map((d) => d.key), ...Object.keys(values).filter((k) => !PROPERTY_BY_KEY[k])];
        const entries = keys.filter((k) => values[k] !== undefined).map((k) => ({ key: k, value: String(values[k]) }));
        await api.writeProperties(server.id, entries);
      }
      await loadFromBackend();
      toast(`server.properties saved${running ? " — restart the server to apply the changes" : ""}.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not save server.properties", 7000);
    } finally {
      saving = false;
    }
  }

  function onKeydown(e) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      if (dirty) save();
    }
  }

  function isModified(d) {
    return String(values[d.key] ?? d.default) !== String(d.default);
  }

</script>

<svelte:window on:keydown={onKeydown} />

<div class="scroll-area">
  <div class="mx-auto max-w-[1240px] px-5 py-5">
    <!-- Toolbar -->
    <div class="card mb-4 flex flex-wrap items-center gap-2.5 p-3">
      <div class="inline-flex rounded-lg border border-ink-700 bg-ink-900 p-0.5">
        <button class="inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors {mode === 'form' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("form")}><SlidersHorizontal size={13} /> Guided editor</button>
        <button class="inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors {mode === 'raw' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("raw")}><FileCode2 size={13} /> Raw file</button>
      </div>
      {#if mode === "form"}
        <div class="relative min-w-[180px] flex-1">
          <Search size={14} class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-slate-500" />
          <input class="input input-sm py-2 pl-9" placeholder="Search settings, e.g. “view distance”, “pvp”, “port”…" bind:value={search} />
        </div>
        <button class="chip !py-2 transition-colors {showModifiedOnly ? '!border-amberx-400/30 !bg-amberx-400/10 !text-amberx-400' : 'hover:text-slate-200'}" on:click={() => (showModifiedOnly = !showModifiedOnly)} title="Show only settings that differ from their default values">
          {#if showModifiedOnly}<Check size={12} />{/if} Changed only
        </button>
      {:else}
        <div class="flex-1 text-xs text-slate-500">Raw <span class="font-mono text-slate-400">server.properties</span> — comments and ordering are kept exactly as you write them.</div>
      {/if}
      <div class="ml-auto flex items-center gap-2">
        {#if dirty}
          <button class="btn btn-ghost btn-sm" disabled={saving} on:click={discardAll}><Undo2 size={13} /> Discard</button>
        {/if}
        <button class="btn btn-primary btn-sm" disabled={!dirty || saving || loading} on:click={save}>
          {#if saving}<Loader2 size={13} class="animate-spin" />{:else}<Save size={13} />{/if}
          Save changes{#if dirty} <span class="ml-0.5 rounded bg-ink-950/20 px-1.5 py-0.5 text-[10px] font-bold">{mode === "raw" ? 1 : changedCount}</span>{/if}
        </button>
      </div>
    </div>

    {#if running}
      <div class="mb-4 flex items-center gap-2.5 rounded-xl border border-amberx-400/20 bg-amberx-400/5 px-3.5 py-2.5 text-xs text-amberx-400">
        <Info size={14} class="shrink-0" />
        <span>The server is running. Most changes to server.properties only take effect after a restart.</span>
      </div>
    {/if}

    {#if loading}
      <div class="card space-y-3 p-5">
        <div class="h-5 w-1/3 skeleton"></div>
        <div class="grid gap-3 md:grid-cols-2"><div class="h-24 skeleton"></div><div class="h-24 skeleton"></div><div class="h-24 skeleton"></div><div class="h-24 skeleton"></div></div>
      </div>
    {:else if loadError}
      <div class="card flex flex-col items-center px-6 py-12 text-center">
        <AlertTriangle size={22} class="mb-2 text-red-400" />
        <p class="text-sm font-medium text-slate-200">Could not load server.properties</p>
        <p class="mt-1 break-words text-xs text-slate-500">{loadError}</p>
        <button class="btn btn-secondary btn-sm mt-3" on:click={reload}><RefreshCw size={13} /> Retry</button>
      </div>
    {:else if mode === "raw"}
      <div class="card overflow-hidden">
        <textarea
          class="console-scroll block h-[calc(100vh-300px)] min-h-[420px] w-full resize-none bg-[#07090c] p-4 font-mono text-[12.5px] leading-[1.75] text-slate-200 focus:outline-none"
          spellcheck="false"
          wrap="off"
          bind:value={rawText}
          aria-label="Raw server.properties editor"
        ></textarea>
        <div class="flex items-center justify-between border-t border-ink-700/60 bg-ink-900/40 px-4 py-2 text-[11px] text-slate-500">
          <span>{rawText.split("\n").length} lines{rawText !== baseRaw ? " · modified" : ""}</span>
          <span>Press <span class="kbd">Ctrl</span> + <span class="kbd">S</span> to save · changes apply after a server restart</span>
        </div>
      </div>
    {:else}
      <!-- Category pills -->
      <div class="mb-4 flex flex-wrap items-center gap-1.5">
        <button class="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors {activeCategory === 'all' ? 'bg-ink-750 text-white' : 'text-slate-400 hover:bg-ink-800 hover:text-slate-200'}" on:click={() => (activeCategory = "all")}>
          All settings <span class="rounded bg-ink-700/80 px-1.5 py-0.5 text-[10px] text-slate-400">{PROPERTY_CATALOG.length}</span>
        </button>
        {#each PROPERTY_CATEGORIES as cat}
          {#if cat.id !== "other" || (categoryCounts.other || 0) > 0}
            {@const count = categoryCounts[cat.id] || 0}
            <button class="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors {activeCategory === cat.id ? 'bg-ink-750 text-white' : 'text-slate-400 hover:bg-ink-800 hover:text-slate-200'}" on:click={() => (activeCategory = cat.id)}>
              {cat.label}
              {#if count}<span class="h-1.5 w-1.5 rounded-full bg-amberx-400" title="{count} changed from default"></span>{/if}
            </button>
          {/if}
        {/each}
        <span class="ml-auto text-[11px] text-slate-600">{changedCount} of {PROPERTY_CATALOG.length} settings changed from default</span>
      </div>

      {#if sections.length === 0}
        <div class="card flex flex-col items-center px-6 py-14 text-center">
          <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-slate-500"><Search size={20} /></div>
          <h3 class="text-sm font-semibold text-slate-200">No settings match</h3>
          <p class="mt-1.5 max-w-sm text-xs leading-relaxed text-slate-500">Try a different search term, or clear the filters to see all server properties.</p>
          <button class="btn btn-secondary btn-sm mt-4" on:click={() => { search = ""; showModifiedOnly = false; activeCategory = "all"; }}><Filter size={13} /> Clear filters</button>
        </div>
      {:else}
        <div class="space-y-5">
          {#each sections as sec (sec.id)}
            {@const secChanged = sec.fields.filter((f) => f.custom || isModified(f)).length}
            <section class="card overflow-hidden">
              <button class="flex w-full items-center justify-between gap-3 px-5 py-3.5 text-left" on:click={() => (collapsed = { ...collapsed, [sec.id]: !collapsed[sec.id] })}>
                <div class="flex items-center gap-2.5">
                  <h2 class="text-sm font-semibold text-white">{sec.label}</h2>
                  {#if secChanged}<span class="badge bg-amberx-400/10 text-amberx-400">{secChanged} changed</span>{/if}
                  <span class="hidden text-xs text-slate-500 sm:inline">{sec.description}</span>
                </div>
                <span class="flex items-center gap-2 text-[11px] text-slate-600">{sec.fields.length} option{sec.fields.length === 1 ? "" : "s"} <span class="text-slate-500 transition-transform {collapsed[sec.id] ? '-rotate-90' : ''}">▾</span></span>
              </button>
              {#if !collapsed[sec.id]}
                <div class="grid gap-3 border-t border-ink-700/60 p-4 md:grid-cols-2">
                  {#each sec.fields as d (d.key)}
                    {@const current = String(values[d.key] ?? d.default ?? "")}
                    {@const modified = d.custom || isModified(d)}
                    <div class="flex flex-col rounded-xl border p-3.5 transition-colors {modified ? 'border-amberx-400/25 bg-amberx-400/[0.035]' : 'border-ink-700/70 bg-ink-900/35'}">
                      <div class="flex items-start justify-between gap-2">
                        <div class="min-w-0">
                          <div class="flex flex-wrap items-center gap-1.5">
                            <label class="text-[13px] font-semibold text-slate-100" for={`prop-${d.key}`}>{d.label}</label>
                            {#if modified}<span class="h-1.5 w-1.5 rounded-full bg-amberx-400" title="Changed from default ({d.default})"></span>{/if}
                          </div>
                          <div class="mt-0.5 font-mono text-[10.5px] text-slate-600">{d.key}</div>
                        </div>
                        {#if modified && !d.custom}
                          <button class="inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-1 text-[10.5px] font-medium text-slate-500 transition-colors hover:bg-ink-750 hover:text-slate-200" on:click={() => resetField(d)} title="Reset to default ({d.default})">
                            <RotateCcw size={11} /> Default
                          </button>
                        {/if}
                      </div>

                      <div class="mt-3">
                        {#if d.type === "bool"}
                          {@const on = current === "true"}
                          <div class="flex items-center gap-2.5">
                            <button
                              id={`prop-${d.key}`}
                              class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors focus-visible:ring-2 focus-visible:ring-fable-400/60 {on ? 'bg-fable-500' : 'bg-ink-600'}"
                              role="switch"
                              aria-checked={on}
                              aria-label={d.label}
                              on:click={() => toggleBool(d)}
                            >
                              <span class="pointer-events-none inline-block h-3.5 w-3.5 rounded-full bg-white shadow transition-transform {on ? 'translate-x-[18px]' : 'translate-x-0.5'}"></span>
                            </button>
                            <span class="text-xs font-medium {on ? 'text-fable-300' : 'text-slate-500'}">{on ? "Enabled" : "Disabled"}</span>
                            <span class="ml-auto font-mono text-[10.5px] text-slate-600">default: {d.default}</span>
                          </div>
                        {:else if d.type === "select"}
                          <select id={`prop-${d.key}`} class="select input-sm" value={current} on:change={(e) => setValue(d.key, e.currentTarget.value)}>
                            {#if !d.options.some(([v]) => String(v) === current) && current !== ""}
                              <option value={current}>{current} (current)</option>
                            {/if}
                            {#each d.options as [val, label]}
                              <option value={val}>{label}</option>
                            {/each}
                          </select>
                        {:else if d.type === "password"}
                          <div class="flex gap-1.5">
                            <input id={`prop-${d.key}`} class="input input-sm flex-1 font-mono text-[12px]" type={showSecrets[d.key] ? "text" : "password"} value={current} placeholder="(empty)" autocomplete="new-password" on:input={(e) => setValue(d.key, e.currentTarget.value)} />
                            <button type="button" class="btn-icon !h-8 !w-8 shrink-0" on:click={() => (showSecrets = { ...showSecrets, [d.key]: !showSecrets[d.key] })} title={showSecrets[d.key] ? "Hide value" : "Show value"}>
                              {#if showSecrets[d.key]}<EyeOff size={14} />{:else}<Eye size={14} />{/if}
                            </button>
                          </div>
                        {:else if d.type === "number"}
                          <input id={`prop-${d.key}`} class="input input-sm font-mono text-[12px]" type="number" min={d.min ?? undefined} max={d.max ?? undefined} value={current} on:input={(e) => setValue(d.key, e.currentTarget.value)} />
                        {:else}
                          <input id={`prop-${d.key}`} class="input input-sm" type="text" value={current} placeholder={d.default || "(empty)"} spellcheck="false" autocomplete="off" on:input={(e) => setValue(d.key, e.currentTarget.value)} />
                        {/if}
                      </div>

                      <p class="mt-2 text-[11.5px] leading-relaxed text-slate-500">{d.description}</p>
                    </div>
                  {/each}
                </div>
              {/if}
            </section>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</div>
