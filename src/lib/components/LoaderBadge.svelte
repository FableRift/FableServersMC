<script>
  import { LOADERS_BY_ID, loaderAccent, loaderName } from "../loaders.js";
  export let loader = "vanilla";
  export let size = "md"; // sm | md | lg
  export let showName = false;

  $: def = LOADERS_BY_ID[loader] || { letter: "?", name: loader || "Unknown" };
  $: accent = loaderAccent(loader);
  $: dims = size === "sm" ? "h-6 w-6 text-[10px] rounded-md" : size === "lg" ? "h-12 w-12 text-lg rounded-2xl" : "h-9 w-9 text-sm rounded-xl";
</script>

<span class="inline-flex items-center gap-2">
  <span
    class="flex shrink-0 items-center justify-center font-extrabold leading-none tracking-tight {dims}"
    style="color:{accent}; background: {accent}18; box-shadow: inset 0 0 0 1px {accent}38;"
    title={loaderName(loader)}
  >
    {def.letter}
  </span>
  {#if showName}<span class="text-sm font-medium text-slate-200">{def.name}</span>{/if}
</span>
