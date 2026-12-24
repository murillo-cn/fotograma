<script>
  import Section from "./Section.svelte";
  import Slider from "./Slider.svelte";
  let { hello, cam, set } = $props();
  let byAngle = $state(true);
  const caps = $derived(hello?.caps ?? {});
  const why = (k) => (caps[k] ? "" : hello?.unavailable?.[k] ?? hello?.unavailable?.["*"] ?? "Este aparelho não informa suporte a este controle.");
  const sizes = $derived(hello?.sizes ?? []);
  const size = $derived(sizes.find((s) => s.w === cam.width && s.h === cam.height));
  const angle = $derived(cam.shutterNs ? (cam.shutterNs * cam.fps * 360) / 1e9 : null);
  const speed = (ns) => (ns >= 5e8 ? (ns / 1e9).toFixed(1) + " s" : "1/" + Math.round(1e9 / ns));
  const NAMES = { h264: "H.264", hevc: "HEVC" }, PROFILES = { sdr: "SDR (Rec.709)", hlg: "HDR HLG 10 bits", log: "Apple Log 10 bits" };
  const profiles = $derived(["sdr", ...(caps.hlg ? ["hlg"] : []), ...(caps.log ? ["log"] : [])]);
  const maxNs = $derived(caps.shutterNs ? Math.min(caps.shutterNs[1], 1e9 / cam.fps) : 0);
</script>
{#snippet lock(key, name)}
  <label class="lock" title={caps.locks === false ? hello?.unavailable?.locks : null}><input type="checkbox" disabled={caps.locks === false} checked={cam[key]} onchange={(e) => set({ [key]: e.target.checked })} />Travar {name}</label>
{/snippet}
{#snippet mode(key, options)}
  <div class="seg">{#each options as [v, n, dis]}<button class:on={cam[key] === v} disabled={dis} onclick={() => set({ [key]: v })}>{n}</button>{/each}</div>
{/snippet}

<Section title="Captura">
  <label class="field">Resolução<select value="{cam.width}x{cam.height}" onchange={(e) => { const [width, height] = e.target.value.split("x").map(Number); const s = sizes.find((x) => x.w === width && x.h === height); set({ width, height, ...(s.fps.includes(cam.fps) ? {} : { fps: s.fps.includes(30) ? 30 : s.fps[0] }) }); }}>
    {#each sizes as s}<option value="{s.w}x{s.h}">{s.w} × {s.h}{s.w >= 3840 ? "  (4K)" : ""}</option>{/each}</select></label>
  <label class="field">Quadros/s<select value={cam.fps} onchange={(e) => set({ fps: +e.target.value })}>{#each [...new Set([...(size?.fps ?? []), cam.fps])].sort((a, b) => a - b) as f}<option value={f}>{f}</option>{/each}</select></label>
  <label class="field">Codec<select value={cam.codec} onchange={(e) => set({ codec: e.target.value })}>{#each hello?.codecs ?? [] as c}<option value={c}>{NAMES[c]}</option>{/each}</select></label>
  <label class="field">Perfil<select value={cam.profile} disabled={profiles.length < 2} onchange={(e) => set({ profile: e.target.value })}>{#each profiles as p}<option value={p}>{PROFILES[p]}</option>{/each}</select></label>
  {#if !caps.hlg}<p class="note">{why("hlg")}</p>{/if}
  {#if !caps.log}<p class="note">{why("log")}</p>{/if}
  <Slider label="Bitrate" value={cam.bitrate} min={4} max={120} step={1} neutral={null} unit=" Mbps" onchange={(bitrate) => set({ bitrate })} />
</Section>
<Section title="Exposição">
  {@render mode("ae", [["auto", "Automática"], ["manual", "Manual", !caps.iso && !caps.shutterNs]])}
  {#if caps.iso}<Slider label="ISO" value={cam.iso} min={caps.iso[0]} max={caps.iso[1]} neutral={null} log onchange={(v) => set({ ae: "manual", iso: Math.round(v) })} />{:else}<Slider label="ISO" min={0} max={1} reason={why("iso")} />{/if}
  {#if caps.shutterNs}
    {#if byAngle}<Slider label="Obturador" value={angle} min={1} max={360} step={1} neutral={null} digits={angle < 10 ? 1 : 0} unit="°" onchange={(a) => set({ ae: "manual", shutterNs: Math.round(Math.min(maxNs, Math.max(caps.shutterNs[0], (a / 360) * (1e9 / cam.fps)))) })} />
    {:else}<Slider label="Obturador" value={cam.shutterNs} min={caps.shutterNs[0]} max={maxNs} neutral={null} log format={speed} parse={(t) => (t.includes("/") ? (parseFloat(t.split("/")[0]) || 1) / parseFloat(t.split("/")[1]) : 1 / parseFloat(t)) * 1e9} onchange={(v) => set({ ae: "manual", shutterNs: Math.round(v) })} />{/if}
    <div class="between"><span class="note">{speed(cam.shutterNs ?? 1e9 / 60)}, {(angle ?? 180).toFixed(0)}°</span><button class="text" onclick={() => (byAngle = !byAngle)}>{byAngle ? "Usar velocidade" : "Usar ângulo"}</button></div>
  {:else}<Slider label="Obturador" min={0} max={1} reason={why("shutterNs")} />{/if}
  {#if caps.ev}<Slider label="Compensação" value={cam.ev} min={caps.ev[0]} max={caps.ev[1]} step={caps.ev[2] || 0.1} digits={1} unit=" EV" disabled={cam.ae === "manual"} onchange={(ev) => set({ ev })} />{:else}<Slider label="Compensação" min={0} max={1} reason={why("ev")} />{/if}
  {@render lock("aeLock", "exposição")}
</Section>
<Section title="Balanço de branco">
  {@render mode("wb", [["auto", "Automático"], ["manual", "Manual", !caps.kelvin]])}
  {#if caps.kelvin}<Slider label="Temperatura" value={cam.kelvin} min={caps.kelvin[0]} max={caps.kelvin[1]} step={50} neutral={null} unit=" K" tint="linear-gradient(90deg,#e0913f,#d8d4cc 45%,#6f9ad8)" onchange={(kelvin) => set({ wb: "manual", kelvin })} />{:else}<Slider label="Temperatura" min={0} max={1} reason={why("kelvin")} />{/if}
  {#if caps.tint}<Slider label="Tint" value={cam.tint} min={-100} max={100} step={1} tint="linear-gradient(90deg,#5b9a62,#a3a39f,#b0619d)" onchange={(tint) => set({ wb: "manual", tint })} />{:else}<Slider label="Tint" min={0} max={1} reason={why("tint")} />{/if}
  {@render lock("awbLock", "branco")}
</Section>
<Section title="Foco e zoom">
  {@render mode("af", [["continuous", "Contínuo"], ["manual", "Manual", !caps.focus]])}
  {#if caps.focus}<Slider label="Distância" value={cam.focus} min={0} max={1} step={0.002} neutral={null} digits={3} onchange={(focus) => set({ af: "manual", focus })} /><div class="ends"><span>Perto</span><span>Infinito</span></div>{:else}<Slider label="Distância" min={0} max={1} reason={why("focus")} />{/if}
  {#if cam.af !== "manual"}<p class="note">Clique na imagem para focar naquele ponto.</p>{/if}
  {@render lock("afLock", "foco")}
  {#if caps.zoom}<Slider label="Zoom" value={cam.zoom} min={caps.zoom[0]} max={caps.zoom[1]} step={0.01} neutral={1} log digits={2} unit="×" onchange={(zoom) => set({ zoom })} />{:else}<Slider label="Zoom" min={0} max={1} reason={why("zoom")} />{/if}
</Section>
<Section title="Estabilização e luz">
  {#each [["ois", "Estabilização óptica"], ["eis", "Estabilização digital"], ["torch", "Lanterna"]] as [k, n]}
    <label class="lock"><input type="checkbox" disabled={!caps[k]} checked={!!cam[k]} onchange={(e) => set({ [k]: e.target.checked })} />{n}</label>
    {#if !caps[k]}<p class="note">{why(k)}</p>{/if}
  {/each}
</Section>
<style>
  .field { display: grid; grid-template-columns: 92px 1fr; gap: 10px; align-items: center; color: var(--mid); } .field select { color: var(--text); }
  .lock { display: flex; gap: 8px; align-items: center; min-height: 24px; color: var(--mid); }
  .note { color: var(--dim); font-size: 11.5px; } .between, .ends { display: flex; justify-content: space-between; } .ends { margin: -6px 74px 0 102px; color: var(--dim); font-size: 11.5px; }
</style>
