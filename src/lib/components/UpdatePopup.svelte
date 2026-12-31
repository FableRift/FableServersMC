<script>
  import { Sparkles, Download, Loader2, X, AlertTriangle, RefreshCw } from "lucide-svelte";
  import { updateState, installUpdate, dismissUpdate } from "../updater.js";
  import { formatBytes } from "../stores.js";

  $: st = $updateState;
  $: up = st.update;
  $: visible = !!up && ["available", "downloading", "installing", "error"].includes(st.status);
  $: busy = st.status === "downloading" || st.status === "installing";

  function onKey(e) {
    if (e.key === "Escape" && visible && !busy) dismissUpdate();
  }
</script>

<svelte:window on:keydown={onKey} />

{#if visible}
  <div class="fixed inset-0 z-[95] flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="Software update available" on:click={(e) => { if (e.target === e.currentTarget && !busy) dismissUpdate(); }}>
    <div class="w-full max-w-lg overflow-hidden rounded-2xl border border-ink-600 bg-ink-850 shadow-2xl">
      <div class="relative overflow-hidden border-b border-ink-700/70 bg-gradient-to-br from-fable-500/15 via-ink-850 to-ink-850 px-5 py-4">
        <div class="pointer-events-none absolute -right-10 -top-12 h-36 w-36 rounded-full bg-fable-500/15 blur-2xl"></div>
        <div class="relative flex items-start gap-3">
          <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-fable-500/15 text-fable-400 ring-1 ring-fable-500/30">
            {#if st.status === "downloading" || st.status === "installing"}<Loader2 size={19} class="animate-spin" />{:else}<Sparkles size={19} />{/if}
          </div>
          <div class="min-w-0 flex-1">
            <h2 class="text-base font-bold text-white">
              {#if st.status === "downloading"}Downloading update…{:else if st.status === "installing"}Installing update…{:else}Update available{/if}
            </h2>
            <p class="mt-0.5 text-xs text-slate-400">
              Fable Servers <span class="font-mono text-slate-300">{up.version}</span> is ready to install
              {#if up.currentVersion}<span class="text-slate-600">·</span> you have <span class="font-mono">{up.currentVersion}</span>{/if}
            </p>
          </div>
          {#if !busy}
            <button class="btn-icon !h-7 !w-7" on:click={dismissUpdate} title="Later" aria-label="Close update popup"><X size={15} /></button>
          {/if}
        </div>
      </div>

      <div class="px-5 py-4">
        {#if st.status === "error"}
          <div class="mb-3 flex items-start gap-2 rounded-xl border border-red-500/25 bg-red-500/5 px-3 py-2.5 text-xs leading-relaxed text-red-300">
            <AlertTriangle size={14} class="mt-0.5 shrink-0" />
            <span><span class="font-semibold">Update failed.</span> {st.error || "Something went wrong while updating."}</span>
          </div>
        {/if}
        {#if up.body}
          <div class="mb-1 text-[10.5px] font-semibold uppercase tracking-wider text-slate-600">Release notes</div>
          <div class="scroll-area max-h-56 whitespace-pre-wrap rounded-xl border border-ink-700/70 bg-ink-900/50 px-3.5 py-3 text-xs leading-relaxed text-slate-300">{up.body}</div>
        {/if}

        {#if busy || st.status === "error"}
          <div class="mt-4">
            <div class="mb-1.5 flex items-center justify-between text-[11px] text-slate-500">
              <span>{#if st.status === "installing"}Finishing installation…{:else if st.status === "downloading"}Downloading and verifying…{:else}Ready to install{/if}</span>
              {#if st.status === "downloading"}
                <span class="font-mono">{st.total ? `${formatBytes(st.downloaded)} / ${formatBytes(st.total)}` : formatBytes(st.downloaded)} · {st.progress}%</span>
              {/if}
            </div>
            <div class="h-2 overflow-hidden rounded-full bg-ink-700">
              <div class="h-full rounded-full bg-fable-400 transition-all duration-200" style="width:{Math.max(2, st.progress || (busy ? 4 : 0))}%"></div>
            </div>
          </div>
        {/if}
      </div>

      <div class="flex flex-wrap items-center justify-end gap-2 border-t border-ink-700/70 bg-ink-900/40 px-5 py-3.5">
        {#if st.status === "error"}
          <button class="btn btn-secondary" on:click={dismissUpdate}>Close</button>
          <button class="btn btn-primary" on:click={installUpdate}><RefreshCw size={14} /> Try again</button>
        {:else if busy}
          <span class="text-[11px] text-slate-500">Keep Fable Servers open while the new executable downloads and replaces itself.</span>
        {:else}
          <button class="btn btn-secondary" on:click={dismissUpdate}>Later</button>
          <button class="btn btn-primary" on:click={installUpdate}><Download size={14} /> Install &amp; restart</button>
        {/if}
      </div>
    </div>
  </div>
{/if}
