<script>
  import { fade, fly } from "svelte/transition";
  import { X } from "lucide-svelte";
  import { createEventDispatcher } from "svelte";

  export let show = false;
  export let title = "";
  export let subtitle = "";
  export let size = "md"; // sm | md | lg | xl | full
  export let closable = true;
  export let padding = true;
  export let showFooter = true;
  export let onClose = () => {};

  const dispatch = createEventDispatcher();
  const sizes = { sm: "max-w-md", md: "max-w-xl", lg: "max-w-3xl", xl: "max-w-5xl", full: "max-w-6xl" };

  function close() {
    if (!closable) return;
    onClose();
    dispatch("close");
  }
  function onKey(e) {
    if (show && e.key === "Escape") close();
  }
</script>

<svelte:window on:keydown={onKey} />

{#if show}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-6" role="dialog" aria-modal="true" aria-label={title}>
    <button
      type="button"
      tabindex="-1"
      aria-label="Close dialog"
      class="absolute inset-0 h-full w-full cursor-default border-0 bg-black/70 p-0 backdrop-blur-[2px]"
      transition:fade={{ duration: 120 }}
      on:click={close}
    ></button>
    <div
      class="relative flex max-h-[92vh] w-full flex-col overflow-hidden rounded-2xl border border-ink-600/80 bg-ink-850 shadow-pop {sizes[size] || sizes.md}"
      transition:fly={{ y: 14, duration: 180 }}
    >
      {#if title || $$slots.header}
        <div class="flex shrink-0 items-start justify-between gap-4 border-b border-ink-700/70 px-5 py-4">
          <div class="min-w-0">
            {#if $$slots.header}
              <slot name="header" />
            {:else}
              <h2 class="truncate text-base font-semibold text-white">{title}</h2>
              {#if subtitle}<p class="mt-0.5 text-xs text-slate-500">{subtitle}</p>{/if}
            {/if}
          </div>
          {#if closable}
            <button class="btn-icon -mr-1 -mt-1" on:click={close} aria-label="Close dialog"><X size={17} /></button>
          {/if}
        </div>
      {/if}
      <div class="min-h-0 flex-1 overflow-y-auto {padding ? 'p-5' : ''}">
        <slot />
      </div>
      {#if $$slots.footer && showFooter}
        <div class="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-ink-700/70 bg-ink-900/50 px-5 py-3.5">
          <slot name="footer" />
        </div>
      {/if}
    </div>
  </div>
{/if}
