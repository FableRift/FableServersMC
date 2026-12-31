<script>
  export let status = "stopped";
  export let compact = false;

  const MAP = {
    running: { label: "Running", text: "text-fable-300", bg: "bg-fable-500/10", ring: "ring-fable-500/25", dot: "bg-fable-400" },
    starting: { label: "Starting", text: "text-amberx-400", bg: "bg-amberx-400/10", ring: "ring-amberx-400/25", dot: "bg-amberx-400" },
    stopping: { label: "Stopping", text: "text-orange-300", bg: "bg-orange-400/10", ring: "ring-orange-400/25", dot: "bg-orange-400" },
    restarting: { label: "Restarting", text: "text-amberx-400", bg: "bg-amberx-400/10", ring: "ring-amberx-400/25", dot: "bg-amberx-400" },
    crashed: { label: "Crashed", text: "text-red-300", bg: "bg-red-500/10", ring: "ring-red-500/25", dot: "bg-red-400" },
    stopped: { label: "Stopped", text: "text-slate-400", bg: "bg-ink-700/60", ring: "ring-ink-500/40", dot: "bg-slate-500" },
  };
  $: info = MAP[status] || MAP.stopped;
  $: pulse = ["starting", "stopping", "restarting"].includes(status);
</script>

<span class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-semibold ring-1 {info.bg} {info.text} {info.ring}">
  <span class="h-1.5 w-1.5 rounded-full {info.dot} {pulse ? 'animate-pulse-dot' : ''} {status === 'running' ? 'shadow-[0_0_8px_2px_rgba(69,216,124,0.5)]' : ''}"></span>
  {#if !compact}{info.label}{/if}
</span>
