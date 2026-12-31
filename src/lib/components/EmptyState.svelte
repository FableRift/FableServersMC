<script>
  export let icon = null;
  export let title = "Nothing here yet";
  export let description = "";
</script>

<div class="flex flex-col items-center justify-center px-6 py-12 text-center">
  {#if icon}
    <div class="mb-3 flex h-12 w-12 items-center justify-center rounded-2xl border border-ink-600/70 bg-ink-800 text-slate-500">
      <svelte:component this={icon} size={22} />
    </div>
  {/if}
  <h3 class="text-sm font-semibold text-slate-200">{title}</h3>
  {#if description}<p class="mt-1.5 max-w-sm text-[13px] leading-relaxed text-slate-500">{description}</p>{/if}
  {#if $$slots.default}<div class="mt-4"><slot /></div>{/if}
</div>
