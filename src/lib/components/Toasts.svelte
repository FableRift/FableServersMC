<script>
  import { fly } from "svelte/transition";
  import { CheckCircle2, AlertTriangle, XCircle, Info, X } from "lucide-svelte";
  import { toasts, dismissToast } from "../stores.js";

  const STYLE = {
    success: { icon: CheckCircle2, ring: "border-fable-500/30", iconColor: "text-fable-400", bar: "bg-fable-400" },
    error: { icon: XCircle, ring: "border-red-500/30", iconColor: "text-red-400", bar: "bg-red-400" },
    warn: { icon: AlertTriangle, ring: "border-amberx-400/30", iconColor: "text-amberx-400", bar: "bg-amberx-400" },
    info: { icon: Info, ring: "border-ink-600", iconColor: "text-sky-400", bar: "bg-sky-400" },
  };
</script>

<div class="pointer-events-none fixed bottom-4 right-4 z-[100] flex w-[360px] max-w-[calc(100vw-2rem)] flex-col gap-2">
  {#each $toasts as t (t.id)}
    {@const s = STYLE[t.type] || STYLE.info}
    <div
      class="pointer-events-auto relative flex items-start gap-3 overflow-hidden rounded-xl border bg-ink-800/95 px-4 py-3 shadow-pop backdrop-blur {s.ring}"
      transition:fly={{ x: 24, duration: 180 }}
      role="status"
    >
      <span class="absolute inset-y-0 left-0 w-0.5 {s.bar}"></span>
      <svelte:component this={s.icon} size={18} class="{s.iconColor} mt-0.5 shrink-0" />
      <div class="min-w-0 flex-1">
        {#if t.title}<p class="text-[13px] font-semibold text-white">{t.title}</p>{/if}
        <p class="break-words text-xs leading-relaxed text-slate-300">{t.message}</p>
      </div>
      <button class="btn-icon -mr-1.5 -mt-1 h-6 w-6" on:click={() => dismissToast(t.id)} aria-label="Dismiss"><X size={14} /></button>
    </div>
  {/each}
</div>
