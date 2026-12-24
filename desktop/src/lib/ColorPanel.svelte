<script>
  import Section from "./Section.svelte";
  import Slider from "./Slider.svelte";
  import Curves from "./Curves.svelte";
  import { NEUTRAL } from "./defaults.js";
  let { grade, monitor, luts, lutPacks, stream, put, putMonitor, importLut, deleteLut } = $props();
  const pct = { scale: 100, step: 0.01, min: -1, max: 1 };
  const LIGHT = [["highlights", "Realces"], ["shadows", "Sombras"], ["whites", "Brancos"], ["blacks", "Pretos"]];
  const BANDS = [["Vermelhos", "#c2453d"], ["Laranjas", "#cf8135"], ["Amarelos", "#c9b43c"], ["Verdes", "#56a05c"], ["Cianos", "#46a3a3"], ["Azuis", "#4a72c9"], ["Roxos", "#8159c2"], ["Magentas", "#bb4f9d"]];
  let band = $state(0);
  const differs = (...k) => k.some((x) => JSON.stringify(grade[x]) !== JSON.stringify(NEUTRAL[x]));
  const reset = (...k) => put(Object.fromEntries(k.map((x) => [x, structuredClone(NEUTRAL[x])])));
  const hsl = (i, v) => put({ hsl: grade.hsl.map((b, k) => (k === band ? b.map((x, j) => (j === i ? v : x)) : b)) });
  const S = { light: ["exposure", "brightness", "contrast", "gamma", "highlights", "shadows", "whites", "blacks"], color: ["temperature", "tint", "saturation", "vibrance"], detail: ["sharpness", "denoise", "vignette", "vignetteFeather"] };
</script>
<Section title="Luz" changed={differs(...S.light)} onreset={() => reset(...S.light)}>
  <Slider label="Exposição" value={grade.exposure} min={-4} max={4} step={0.01} digits={2} unit=" EV" onchange={(v) => put({ exposure: v })} />
  <Slider label="Brilho" {...pct} value={grade.brightness} onchange={(v) => put({ brightness: v })} />
  <Slider label="Contraste" {...pct} value={grade.contrast} onchange={(v) => put({ contrast: v })} />
  {#each LIGHT as [k, n]}<Slider label={n} {...pct} value={grade[k]} onchange={(v) => put({ [k]: v })} />{/each}
  <Slider label="Gamma" value={grade.gamma} min={0.4} max={2.5} neutral={1} log digits={2} onchange={(v) => put({ gamma: v })} />
</Section>
<Section title="Cor" changed={differs(...S.color)} onreset={() => reset(...S.color)}>
  <Slider label="Temperatura" {...pct} value={grade.temperature} tint="linear-gradient(90deg,#6f9ad8,#a3a39f,#e0913f)" onchange={(v) => put({ temperature: v })} />
  <Slider label="Tint" {...pct} value={grade.tint} tint="linear-gradient(90deg,#5b9a62,#a3a39f,#b0619d)" onchange={(v) => put({ tint: v })} />
  <Slider label="Saturação" value={grade.saturation} min={0} max={2} neutral={1} scale={100} onchange={(v) => put({ saturation: v })} />
  <Slider label="Vibração" {...pct} value={grade.vibrance} onchange={(v) => put({ vibrance: v })} />
</Section>
<Section title="Curvas" changed={differs("curves")} onreset={() => reset("curves")}><Curves curves={grade.curves} onchange={(curves) => put({ curves })} /></Section>
<Section title="HSL" open={false} changed={differs("hsl")} onreset={() => reset("hsl")}>
  <div class="bands">{#each BANDS as [n, c], i}<button aria-label={n} title={n} class:on={band === i} class:mod={grade.hsl[i].some((v) => v)} style:background={c} onclick={() => (band = i)}></button>{/each}</div>
  <p class="name">{BANDS[band][0]}</p>
  {#each ["Matiz", "Saturação", "Luminância"] as n, i}<Slider label={n} {...pct} value={grade.hsl[band][i]} onchange={(v) => hsl(i, v)} />{/each}
</Section>
<Section title="LUT" changed={differs("lutTechnical", "lutCreative", "lutIntensity")} onreset={() => reset("lutTechnical", "lutCreative", "lutIntensity")}>
  {#if stream && stream.transfer !== "SDR"}
    <label class="check"><input type="checkbox" checked={grade.autoConvert} onchange={(e) => put({ autoConvert: e.target.checked })} />Converter {stream.transfer} para Rec.709</label>
  {/if}
  {#each [["lutTechnical", "Técnica"], ["lutCreative", "Criativa"]] as [k, n]}
    <label class="field">{n}<select value={grade[k] ?? ""} onchange={(e) => put({ [k]: e.target.value || null })}><option value="">Nenhuma</option>{#if k === "lutCreative"}{#each lutPacks as p (p.group)}<optgroup label={p.group}>{#each p.items as l}<option value={l}>{l}</option>{/each}</optgroup>{/each}{/if}{#if luts.length}<optgroup label="Importadas">{#each luts as l}<option value={l}>{l}</option>{/each}</optgroup>{/if}</select></label>
  {/each}
  <Slider label="Intensidade" value={grade.lutIntensity} min={0} max={1} neutral={1} scale={100} unit="%" disabled={!grade.lutCreative} onchange={(v) => put({ lutIntensity: v })} />
  <label class="check"><input type="checkbox" checked={monitor.lutOnOutput} onchange={(e) => putMonitor({ lutOnOutput: e.target.checked })} />LUT criativa na webcam</label>
  <label class="check"><input type="checkbox" checked={monitor.lutOnPreview} onchange={(e) => putMonitor({ lutOnPreview: e.target.checked })} />LUT criativa no preview</label>
  <div class="acts"><button class="btn" onclick={importLut}>Importar .cube</button>{#if luts.includes(grade.lutCreative ?? grade.lutTechnical)}<button class="text" onclick={() => deleteLut(grade.lutCreative ?? grade.lutTechnical)}>Excluir a selecionada</button>{/if}</div>
</Section>
<Section title="Detalhe e efeito" changed={differs(...S.detail)} onreset={() => reset(...S.detail)}>
  <Slider label="Nitidez" value={grade.sharpness} min={0} max={1} scale={100} onchange={(v) => put({ sharpness: v })} />
  <Slider label="Menos ruído" value={grade.denoise} min={0} max={1} scale={100} onchange={(v) => put({ denoise: v })} />
  <Slider label="Vinheta" {...pct} value={grade.vignette} onchange={(v) => put({ vignette: v })} />
  <Slider label="Difusão" value={grade.vignetteFeather} min={0} max={1} neutral={0.6} scale={100} disabled={!grade.vignette} onchange={(v) => put({ vignetteFeather: v })} />
</Section>
<style>
  .bands { display: flex; gap: 6px; } .bands button { flex: 1; height: 18px; border-radius: 3px; opacity: .55; position: relative; } .bands .on { opacity: 1; outline: 1.5px solid var(--text); outline-offset: 2px; } .bands .mod::after { content: ""; position: absolute; left: 50%; bottom: -8px; width: 4px; height: 4px; margin-left: -2px; border-radius: 2px; background: var(--text); }
  .name { margin-top: 6px; font-weight: 600; } .field { display: grid; grid-template-columns: 92px 1fr; gap: 10px; align-items: center; color: var(--mid); } .field select { color: var(--text); }
  .check { display: flex; gap: 8px; align-items: center; min-height: 22px; color: var(--mid); } .acts { display: flex; gap: 14px; align-items: center; margin-top: 4px; }
</style>
