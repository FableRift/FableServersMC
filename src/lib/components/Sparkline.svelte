<script>
  export let values = [];
  export let color = "#45d87c";
  export let height = 44;
  export let max = null;
  export let min = 0;

  let uid = Math.random().toString(36).slice(2, 8);
  $: raw = values && values.length ? values : [0];
  $: data = raw.length === 1 ? [raw[0], raw[0]] : raw;
  $: top = max != null ? max : Math.max(1, ...data) * 1.15;
  $: bottom = Math.min(min, ...data);
  $: span = Math.max(1e-6, top - bottom);
  $: step = 100 / Math.max(1, data.length - 1);
  $: pts = data.map((v, i) => [i * step, 30 - ((Number(v) || 0) - bottom) / span * 28 - 1]);
  $: line = pts.map((p, i) => `${i === 0 ? "M" : "L"}${p[0].toFixed(2)},${p[1].toFixed(2)}`).join(" ");
  $: area = `${line} L100,30 L0,30 Z`;
</script>

<svg viewBox="0 0 100 30" preserveAspectRatio="none" style="height:{height}px; width:100%; overflow:visible;" aria-hidden="true">
  <defs>
    <linearGradient id="grad-{uid}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color={color} stop-opacity="0.28" />
      <stop offset="100%" stop-color={color} stop-opacity="0" />
    </linearGradient>
  </defs>
  <!-- baseline -->
  <line x1="0" y1="29" x2="100" y2="29" stroke="#1f2835" stroke-width="1" vector-effect="non-scaling-stroke" />
  <path d={area} fill="url(#grad-{uid})" />
  <path d={line} fill="none" stroke={color} stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
  {#if pts.length}
    <circle cx={pts[pts.length - 1][0]} cy={pts[pts.length - 1][1]} r="2.2" fill={color} stroke="#0c0f14" stroke-width="1" vector-effect="non-scaling-stroke" />
  {/if}
</svg>
