<script>
  import Section from "./Section.svelte";
  import Slider from "./Slider.svelte";
  import { NEUTRAL_FRAME } from "./defaults.js";
  let { framing, put, ui, putUi } = $props();
  const changed = $derived(JSON.stringify(framing) !== JSON.stringify(NEUTRAL_FRAME));
</script>
<Section title="Enquadramento" {changed} onreset={() => put({ ...NEUTRAL_FRAME })}>
  <div class="seg">{#each [["source", "Original"], ["16:9", "16:9"], ["9:16", "9:16"], ["4:3", "4:3"], ["1:1", "1:1"]] as [v, n]}<button class:on={framing.aspect === v} onclick={() => put({ aspect: v })}>{n}</button>{/each}</div>
  <div class="acts">
    <button class="btn" onclick={() => put({ quarterTurns: (framing.quarterTurns + 3) % 4 })}>Girar à esquerda</button>
    <button class="btn" onclick={() => put({ quarterTurns: (framing.quarterTurns + 1) % 4 })}>À direita</button>
  </div>
  <label class="check"><input type="checkbox" checked={framing.mirrorH} onchange={(e) => put({ mirrorH: e.target.checked })} />Espelhar na horizontal</label>
  <label class="check"><input type="checkbox" checked={framing.mirrorV} onchange={(e) => put({ mirrorV: e.target.checked })} />Espelhar na vertical</label>
  <Slider label="Ângulo" value={framing.angle} min={-45} max={45} step={0.1} digits={1} unit="°" onchange={(angle) => put({ angle })} />
  <Slider label="Zoom digital" value={framing.zoom} min={1} max={8} neutral={1} log digits={2} unit="×" onchange={(zoom) => put({ zoom })} />
  <Slider label="Horizontal" value={framing.panX} min={-1} max={1} scale={100} onchange={(panX) => put({ panX })} />
  <Slider label="Vertical" value={framing.panY} min={-1} max={1} scale={100} onchange={(panY) => put({ panY })} />
  <p class="note">Com zoom ou corte, arraste a imagem para reposicionar.</p>
</Section>
<Section title="Saída da webcam">
  <label class="field">Tamanho<select value={framing.maxSize} onchange={(e) => put({ maxSize: +e.target.value })}><option value={0}>Igual à captura</option><option value={2160}>Até 2160 linhas</option><option value={1440}>Até 1440 linhas</option><option value={1080}>Até 1080 linhas</option><option value={720}>Até 720 linhas</option></select></label>
</Section>
<Section title="Anamórfico">
  <div class="seg">{#each [[1, "1×"], [1.33, "1,33×"], [1.55, "1,55×"], [2, "2×"]] as [v, n]}<button class:on={(ui.squeezeOutput ? framing.squeeze : ui.desqueeze) === v} onclick={() => (ui.squeezeOutput ? put({ squeeze: v }) : putUi({ desqueeze: v }))}>{n}</button>{/each}</div>
  <label class="check"><input type="checkbox" checked={ui.squeezeOutput} onchange={(e) => { const v = ui.squeezeOutput ? framing.squeeze : ui.desqueeze; const on = e.target.checked; putUi({ squeezeOutput: on, desqueeze: on ? 1 : v }); put({ squeeze: on ? v : 1 }); }} />Aplicar também na webcam</label>
</Section>
<style>
  .acts { display: flex; gap: 6px; } .acts .btn { flex: 1; } .check { display: flex; gap: 8px; align-items: center; min-height: 22px; color: var(--mid); } .note { color: var(--dim); font-size: 11.5px; }
  .field { display: grid; grid-template-columns: 92px 1fr; gap: 10px; align-items: center; color: var(--mid); } .field select { color: var(--text); }
</style>
