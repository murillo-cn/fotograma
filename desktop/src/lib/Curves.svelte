<script>
  let { curves, onchange } = $props();
  let ch = $state(0), svg;
  const names = ["Mestre", "R", "G", "B"], colors = ["#e4e4e1", "#d0574f", "#5fae69", "#5b86dd"];
  const pts = $derived(curves[ch].length >= 2 ? curves[ch] : [[0, 0], [1, 1]]);
  // Mesma cúbica monotônica do motor, para a linha mostrar o que é aplicado.
  function path(p) {
    const n = p.length, d = [], m = [];
    for (let i = 0; i < n - 1; i++) d.push((p[i + 1][1] - p[i][1]) / Math.max(1e-6, p[i + 1][0] - p[i][0]));
    m[0] = d[0]; m[n - 1] = d[n - 2];
    for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : (2 * d[i - 1] * d[i]) / (d[i - 1] + d[i]);
    for (let i = 0; i < n - 1; i++) { if (!d[i]) { m[i] = m[i + 1] = 0; continue; } const a = m[i] / d[i], b = m[i + 1] / d[i], s = a * a + b * b; if (s > 9) { const t = 3 / Math.sqrt(s); m[i] = t * a * d[i]; m[i + 1] = t * b * d[i]; } }
    const f = (x, y) => `${(x * 200).toFixed(2)} ${((1 - y) * 200).toFixed(2)}`;
    let s = `M0 ${(1 - p[0][1]) * 200}L${f(...p[0])}`;
    for (let i = 0; i < n - 1; i++) { const h = (p[i + 1][0] - p[i][0]) / 3; s += `C${f(p[i][0] + h, p[i][1] + m[i] * h)} ${f(p[i + 1][0] - h, p[i + 1][1] - m[i + 1] * h)} ${f(...p[i + 1])}`; }
    return s + `L200 ${(1 - p[n - 1][1]) * 200}`;
  }
  const put = (p) => onchange(curves.map((c, i) => (i === ch ? p : c)));
  function down(e) {
    const r = svg.getBoundingClientRect(), at = (m) => [Math.min(1, Math.max(0, (m.clientX - r.left) / r.width)), Math.min(1, Math.max(0, 1 - (m.clientY - r.top) / r.height))];
    let p = pts.map((x) => [...x]); const [x, y] = at(e);
    let i = p.findIndex((q) => Math.hypot(q[0] - x, q[1] - y) < 0.06);
    if (e.button === 2 || e.detail === 2) { if (i > 0 && i < p.length - 1) put(p.toSpliced(i, 1)); return; }
    if (i < 0) { if (p.length >= 12) return; i = p.findIndex((q) => q[0] > x); if (i < 0) i = p.length; p.splice(i, 0, [x, y]); put(p); }
    svg.setPointerCapture(e.pointerId);
    const move = (m) => { const [a, b] = at(m); p[i] = [Math.min((p[i + 1]?.[0] ?? 1.01) - 0.01, Math.max((p[i - 1]?.[0] ?? -0.01) + 0.01, a)), b]; put(p.map((q) => [...q])); };
    svg.addEventListener("pointermove", move);
    svg.addEventListener("lostpointercapture", () => svg.removeEventListener("pointermove", move), { once: true });
  }
</script>
<div class="tabs">{#each names as n, i}<button class:on={ch === i} style:color={ch === i ? colors[i] : null} onclick={() => (ch = i)}>{n}</button>{/each}
  <button class="text end" disabled={!curves[ch].length} onclick={() => put([])}>Zerar</button></div>
<svg bind:this={svg} viewBox="0 0 200 200" role="application" aria-label="Curva {names[ch]}. Clique para criar um ponto, clique duplo para remover" onpointerdown={down} oncontextmenu={(e) => e.preventDefault()}>
  <path class="grid" d="M50 0V200M100 0V200M150 0V200M0 50H200M0 100H200M0 150H200M0 200L200 0" />
  {#each curves as c, i}{#if i !== ch && c.length >= 2}<path class="line" d={path(c)} stroke={colors[i]} opacity=".35" />{/if}{/each}
  <path class="line" d={path(pts)} stroke={colors[ch]} />
  {#each pts as p}<circle cx={p[0] * 200} cy={(1 - p[1]) * 200} r="3.6" fill={colors[ch]} />{/each}
</svg>
<style>
  .tabs { display: flex; gap: 2px; } .tabs button { height: 24px; padding: 0 9px; border-radius: 3px; color: var(--mid); } .tabs .on { background: var(--raise); } .end { margin-left: auto; }
  svg { width: 100%; aspect-ratio: 1.25; background: var(--deep); border-radius: 3px; touch-action: none; cursor: crosshair; overflow: visible; }
  svg { aspect-ratio: 1; max-height: 300px; }
  .grid { stroke: #2b2b2a; fill: none; vector-effect: non-scaling-stroke; } .line { fill: none; stroke-width: 1.4; vector-effect: non-scaling-stroke; }
</style>
