<script>
  import { onMount } from "svelte";
  import { call, frame, listen, latest, download } from "./lib/api.js";
  import { Monitor, scope } from "./lib/monitor.js";
  import { NEUTRAL, NEUTRAL_FRAME, UI } from "./lib/defaults.js";
  import CameraPanel from "./lib/CameraPanel.svelte";
  import ColorPanel from "./lib/ColorPanel.svelte";
  import FramePanel from "./lib/FramePanel.svelte";
  import Pairing from "./lib/Pairing.svelte";

  let ev = $state({}), grade = $state.raw(NEUTRAL), framing = $state.raw(NEUTRAL_FRAME), monitor = $state.raw({ compare: null, lutOnPreview: true, lutOnOutput: true });
  let presets = $state([]), luts = $state([]), lutPacks = $state.raw([]), ui = $state(UI), tab = $state("color"), pairing = $state(false), notice = $state(null), approve = $state(null), code = $state(null), testing = $state(false);
  let applied = $state(null), saving = $state(null), recording = $state(null), recordDir = $state(""), recMenu = $state(false), saved = $state(null), live = $state(false), cam = $state({}), clock = $state(0);
  let canvas, stage, box = $state({ w: 0, h: 0 }), pic = $state({ w: 16, h: 9 }), scopes = $state([]);
  const hello = $derived(ev.hello?.data), stats = $derived(ev.stats), stream = $derived(stats?.stream ?? ev.decoder?.stream), connected = $derived(ev.connected);
  const say = (text, bad = true) => { notice = { text, bad }; clearTimeout(say.t); say.t = setTimeout(() => (notice = null), 7000); };
  const attempt = (f) => async (...a) => { try { return await f(...a); } catch (e) { say(typeof e === "string" ? e : e.message); } };

  // Envio com o último valor vencendo: arrastar um controle nunca cria fila.
  const sendLook = latest((v) => call("look", v)), sendUi = latest((v) => call("ui", { ui: v }));
  let queued = {}; const sendCam = latest(async () => { const set = queued; queued = {}; if (Object.keys(set).length) await call("control", { set }); });
  const put = (p) => { grade = { ...grade, ...p }; applied = null; sendLook({ grade, framing }); };
  const putFrame = (p) => { framing = { ...framing, ...p }; sendLook({ grade, framing }); };
  const putMonitor = (p) => { monitor = { ...monitor, ...p }; sendLook({ grade, framing, monitor }); };
  const putUi = (p) => { Object.assign(ui, p); sendUi($state.snapshot(ui)); };
  let touched = 0; const setCam = (p) => { Object.assign(cam, p); Object.assign(queued, p); touched = Date.now(); sendCam(); };

  function onEvent(e) {
    const k = e.event;
    if (k === "connected") { for (const x of ["disconnected", "searching", "stats", "decodeError"]) delete ev[x]; approve = code = null; }
    if (k === "disconnected") { for (const x of ["connected", "hello", "state", "stats", "decoder", "decodeError"]) delete ev[x]; approve = code = null; if (!testing) live = false; }
    if (k === "decoder") delete ev.decodeError;
    if (k === "approve") approve = e;
    else if (k === "pairing") code = e;
    else if (k === "look") ({ grade, framing, monitor } = e.data);
    else if (k === "recordError") { say(e.text); }
    else if (k === "status") console.info(e.text);
    else ev[k] = e;
    // Durante um arraste, o valor local vale mais que o eco atrasado do celular.
    if (k === "state" && Date.now() - touched > 400) cam = e.data;
  }

  const applyPreset = (p) => { grade = p.grade; if (p.framing) framing = p.framing; applied = p.id; sendLook({ grade, framing }); };
  const savePreset = attempt(async () => { presets = await call("presetSave", saving); applied = presets.at(-1).id; saving = null; });
  const removePreset = attempt(async (p) => { presets = await call("presetDelete", { id: p.id }); });
  const exportPreset = attempt(async (p) => { const r = await download(p.name + ".fotograma.json", JSON.stringify(await call("presetExport", { id: p.id }), null, 1)); say(`Preset salvo em ${r?.path ?? "Downloads"}`, false); });
  const pick = (accept) => new Promise((ok) => { const i = Object.assign(document.createElement("input"), { type: "file", accept }); i.onchange = () => ok(i.files[0]); i.click(); });
  const importPreset = attempt(async () => { const f = await pick(".json"); if (f) { const r = await call("presetImport", { text: await f.text() }); presets = r.presets; luts = r.luts; } });
  const importLut = attempt(async () => { const f = await pick(".cube"); if (f) { const r = await call("lutImport", { name: f.name, text: await f.text() }); luts = r.luts; put({ lutCreative: r.id }); } });
  const deleteLut = attempt(async (id) => { luts = await call("lutDelete", { id }); put({ ...(grade.lutCreative === id && { lutCreative: null }), ...(grade.lutTechnical === id && { lutTechnical: null }) }); });
  const stamp = () => { const d = new Date(), p = (n) => String(n).padStart(2, "0"); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}-${p(d.getMinutes())}-${p(d.getSeconds())}`; };
  const record = attempt(async () => {
    if (recording) { recording = null; const r = await call("recordStop"); saved = r; if (r.error) say(r.error); else if (r.files.length) say(`Gravado em ${r.files.join(" e ")}${r.dropped ? `. ${r.dropped} quadros descartados` : ""}`, false); else say("Nenhum quadro foi gravado."); return; }
    recMenu = false; await call("recordDir", { path: recordDir }); await call("recordStart", { original: ui.recOriginal, graded: ui.recGraded, stamp: stamp() }); recording = Date.now();
  });
  const toggleTest = async () => { testing = !testing; await call("testPattern", { on: testing }); if (!testing && !connected) live = false; };

  function stagePointer(e) {
    if (e.button || !live) return;
    const r = canvas.getBoundingClientRect(), at = [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
    if (monitor.compare != null && Math.abs(at[0] - monitor.compare) < 0.03) return drag(e, (x) => putMonitor({ compare: Math.min(0.995, Math.max(0.005, (x.clientX - r.left) / r.width)) }));
    const s = [framing.panX, framing.panY]; let moved = false;
    drag(e, (x) => { const dx = (x.clientX - e.clientX) / r.width, dy = (x.clientY - e.clientY) / r.height; if (Math.hypot(x.clientX - e.clientX, x.clientY - e.clientY) > 4) moved = true;
      if (moved && (framing.zoom > 1 || framing.aspect !== "source")) putFrame({ panX: clamp(s[0] - dx * 2 * (framing.mirrorH ? -1 : 1)), panY: clamp(s[1] - dy * 2 * (framing.mirrorV ? -1 : 1)) }); },
      () => { if (!moved && hello?.caps?.focus && cam.af !== "manual") { focusAt = at; clearTimeout(stagePointer.t); stagePointer.t = setTimeout(() => (focusAt = null), 1200); call("focusPoint", { x: at[0], y: at[1] }); } });
  }
  let focusAt = $state(null);
  const clamp = (v) => Math.min(1, Math.max(-1, v));
  function drag(e, move, up) { stage.setPointerCapture(e.pointerId); stage.addEventListener("pointermove", move); stage.addEventListener("lostpointercapture", () => { stage.removeEventListener("pointermove", move); up?.(); }, { once: true }); }

  onMount(() => {
    const gl = new Monitor(canvas); let stop = false, last = 0, lastScope = 0;
    (async () => {
      await listen(onEvent);
      const s = await call("snapshot"); s.events.forEach(onEvent);
      ({ grade, framing, monitor } = s.look); ({ presets, luts, recordDir } = s); lutPacks = s.lutPacks ?? []; ui = { ...UI, ...s.ui }; if (s.recording != null) recording = Date.now() - s.recording * 1000;
      while (!stop) {
        let f = null; try { f = await frame(last); } catch { await new Promise((ok) => setTimeout(ok, 300)); }
        if (!f) { if (!connected && !testing) live = false; continue; }
        last = f.seq; if (!connected && !testing) continue;
        live = true; if (pic.w !== f.w || pic.h !== f.h) pic = { w: f.w, h: f.h };
        gl.draw(f, ui);
        const t = performance.now();
        if (ui.showScopes && t - lastScope > 90) { lastScope = t; ui.scopes.forEach((k, i) => scopes[i] && scope(k, scopes[i], f)); }
        if (document.hidden) await new Promise((ok) => setTimeout(ok, 500));
      }
    })();
    const ro = new ResizeObserver(([r]) => { box = { w: r.contentRect.width, h: r.contentRect.height }; clearTimeout(ro.t); ro.t = setTimeout(() => call("previewSize", { w: Math.round(box.w * devicePixelRatio), h: Math.round(box.h * devicePixelRatio) }), 120); });
    ro.observe(stage); const tick = setInterval(() => (clock = Date.now()), 500);
    return () => { stop = true; ro.disconnect(); clearInterval(tick); };
  });
  const fit = $derived.by(() => { const a = (pic.w / pic.h) * ui.desqueeze, w = Math.min(box.w, box.h * a); return { w, h: w / a, a }; });
  const mark = $derived.by(() => { if (!ui.marker) return null; const [a, b] = ui.marker.split(":").map(Number), t = a / b; return t > fit.a ? { x: 0, y: (1 - fit.a / t) / 2 } : { x: (1 - t / fit.a) / 2, y: 0 }; });
  const elapsed = $derived.by(() => { if (!recording) return ""; const s = Math.max(0, Math.floor((clock - recording) / 1000)); return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`; });
  const quality = $derived(!stats ? null : (stats.latencyMs ?? 0) > 150 || (stats.jitterMs ?? 0) > 60 || stats.fps < (stream?.fps ?? 30) * 0.8 ? ["Instável", "warn"] : (stats.jitterMs ?? 0) > 25 ? ["Boa", ""] : ["Ótima", ""]);
  const SCOPES = { histogram: "Histograma", waveform: "Waveform", parade: "RGB Parade", vector: "Vetorscópio" };
  const nf = (v, d = 0) => (v == null ? "–" : v.toFixed(d).replace(".", ","));
</script>

<svelte:window onkeydown={(e) => { if (/INPUT|SELECT/.test(e.target.tagName) || e.ctrlKey) return; if (e.key === "\\") putMonitor({ compare: monitor.compare == null ? 0.5 : null }); if (e.key === "f") putUi({ falseColor: !ui.falseColor }); if (e.key === "z") putUi({ zebra: !ui.zebra }); if (e.key === "p") putUi({ peaking: !ui.peaking }); }} />
<div class="app">
  <header>
    <h1>Fotograma</h1>
    <dl class="stats">
      {#if stream}
        <div><dt>Captura</dt><dd>{stream.width}×{stream.height}</dd></div>
        <div><dt>FPS</dt><dd class:warn={stats && stats.fps < stream.fps * 0.8}>{nf(stats?.fps, 1)}</dd></div>
        <div><dt>Bitrate</dt><dd>{nf(stats?.mbps, 1)} Mbps</dd></div>
        <div><dt>Latência</dt><dd class:warn={stats?.latencyMs > 150} title="Da captura no celular até a webcam virtual">{stats?.latencyMs == null ? "–" : nf(stats.latencyMs) + " ms"}</dd></div>
        <div><dt>Sinal</dt><dd>{stream.codec} {stream.bits} bits {stream.gamut}{stream.transfer === "SDR" ? "" : " " + stream.transfer}</dd></div>
        <div><dt>Perdidos</dt><dd>{(stats?.dropped ?? 0) + (cam.dropped ?? 0)}</dd></div>
        {#if quality}<div><dt>Conexão</dt><dd class={quality[1]}>{quality[0]}</dd></div>{/if}
      {/if}
    </dl>
    <div class="rec">
      {#if recording}<button class="btn stop" onclick={record}><i></i>{elapsed}</button>
      {:else}<button class="btn" disabled={!live} aria-expanded={recMenu} onclick={() => (recMenu = !recMenu)}>Gravar</button>{/if}
      {#if recMenu}<div class="menu">
        <label class="check"><input type="checkbox" checked={ui.recOriginal} disabled={!connected} onchange={(e) => putUi({ recOriginal: e.target.checked })} />Original da câmera, sem recompressão</label>
        <label class="check"><input type="checkbox" checked={ui.recGraded} onchange={(e) => putUi({ recGraded: e.target.checked })} />Com cor e enquadramento</label>
        <label>Pasta<input type="text" bind:value={recordDir} /></label>
        <button class="btn main" disabled={!ui.recOriginal && !ui.recGraded} onclick={record}>Iniciar gravação</button></div>{/if}
    </div>
  </header>

  <aside class="left">
    <div class="block">
      <h2>Celular</h2>
      {#if connected}
        <p class="phone">{connected.name}</p>
        <p class="meta">{connected.via}{cam.battery != null ? `, bateria ${cam.battery}%${cam.charging ? " carregando" : ""}` : ""}{cam.thermal ? `, temperatura ${String(cam.thermal).toLowerCase()}` : ""}</p>
        {#if cam.charging === false}<p class="meta low">Deixe o celular carregando: a câmera gasta muita bateria{cam.height >= 2160 || cam.width >= 3840 ? ", ainda mais em 4K" : ""}.</p>{/if}
        <div class="lenses">{#each hello?.lenses ?? [] as l}<button class:on={cam.lens === l.id} title={l.label} onclick={() => setCam({ lens: l.id })}>{l.label}</button>{/each}</div>
      {:else}<p class="meta">{ev.disconnected ? ev.disconnected.reason + "." : ""} Procurando na rede…</p>{/if}
      <div class="acts"><button class="btn" class:main={!connected} onclick={() => (pairing = true)}>{connected ? "Conexões" : "Conectar celular"}</button>{#if !connected}<button class="text" onclick={toggleTest}>{testing ? "Parar teste" : "Imagem de teste"}</button>{/if}</div>
    </div>
    {#if ev.camera?.mac && (!ev.camera.ready || ev.camera.state > 2)}<div class="block">
      <h2>Webcam</h2>
      {#if ev.camera.state === 3}<p class="meta">Falta a permissão de câmera para o Fotograma, em Ajustes do Sistema.</p>
      {:else if ev.camera.ready}<p class="meta">O macOS recusou a câmera do OBS. Feche o OBS e reabra o Fotograma.</p>
      {:else if ev.camera.obs}<p class="meta">Clique abaixo e autorize a extensão de câmera do OBS quando o macOS pedir, em Ajustes do Sistema, Geral, Itens de Início e Extensões. É uma vez só; depois feche o OBS.</p>
      {:else}<p class="meta">No Mac, a imagem chega ao Meet e ao Zoom pela câmera do OBS, que é gratuito. Instale na pasta Aplicativos e volte aqui.</p>{/if}
      <div class="acts"><button class="btn" onclick={attempt(() => call("systemSetup"))}>{ev.camera.ready ? "Abrir Ajustes" : ev.camera.obs ? "Ativar câmera" : "Baixar o OBS"}</button></div>
    </div>{/if}
    <div class="block grow">
      <h2>Presets</h2>
      <ul>{#each presets as p (p.id)}<li class:on={applied === p.id}><button class="name" onclick={() => applyPreset(p)}>{p.name}</button>{#if p.device}<span class="tag">deste celular</span>{/if}
        <span class="tools"><button class="text" title="Salvar {p.name} em arquivo" aria-label="Exportar {p.name}" onclick={() => exportPreset(p)}><svg viewBox="0 0 14 14"><path d="M7 9V1.5M4 4.3 7 1.4l3 2.9M2 8.5v4h10v-4" /></svg></button>{#if !p.builtin}<button class="text" title="Excluir {p.name}" aria-label="Excluir {p.name}" onclick={() => removePreset(p)}><svg viewBox="0 0 14 14"><path d="m3 3 8 8M11 3l-8 8" /></svg></button>{/if}</span></li>{/each}</ul>
      {#if saving}<form onsubmit={(e) => { e.preventDefault(); savePreset(); }}>
        <!-- svelte-ignore a11y_autofocus -->
        <input type="text" autofocus placeholder="Nome do preset" aria-label="Nome do preset" bind:value={saving.name} />
        <label class="check"><input type="checkbox" bind:checked={saving.withFraming} />Incluir enquadramento</label>
        <label class="check"><input type="checkbox" disabled={!connected} bind:checked={saving.perDevice} />Só para este celular</label>
        <div class="acts"><button class="btn main" disabled={!saving.name.trim()}>Salvar</button><button type="button" class="text" onclick={() => (saving = null)}>Cancelar</button></div></form>
      {:else}<div class="acts"><button class="btn" onclick={() => (saving = { name: "", withFraming: false, perDevice: false })}>Salvar atual</button><button class="text" onclick={importPreset}>Importar</button></div>{/if}
    </div>
    <div class="block"><button class="text" onclick={() => { put(structuredClone(NEUTRAL)); putFrame({ ...NEUTRAL_FRAME }); applied = "neutral"; }}>Restaurar padrões</button></div>
  </aside>

  <main>
    <div class="stage" bind:this={stage} role="presentation" onpointerdown={stagePointer}>
      <div class="pic" class:hide={!live} style:width="{fit.w}px" style:height="{fit.h}px">
        <canvas bind:this={canvas}></canvas>
        {#if live}<svg class="guides" viewBox="0 0 {fit.w} {fit.h}">
          {#if mark}<path class="mask" fill-rule="evenodd" d="M0 0H{fit.w}V{fit.h}H0ZM{mark.x * fit.w} {mark.y * fit.h}V{(1 - mark.y) * fit.h}H{(1 - mark.x) * fit.w}V{mark.y * fit.h}Z" />{/if}
          {#if ui.thirds}<path d="M{fit.w / 3} 0V{fit.h}M{(fit.w * 2) / 3} 0V{fit.h}M0 {fit.h / 3}H{fit.w}M0 {(fit.h * 2) / 3}H{fit.w}" />{/if}
          {#if ui.safe}{#each [0.05, 0.1] as m}<rect x={fit.w * m} y={fit.h * m} width={fit.w * (1 - 2 * m)} height={fit.h * (1 - 2 * m)} />{/each}{/if}
          {#if ui.center}<path d="M{fit.w / 2 - 14} {fit.h / 2}h28M{fit.w / 2} {fit.h / 2 - 14}v28" />{/if}
          {#if focusAt}<rect class="focus" x={focusAt[0] * fit.w - 26} y={focusAt[1] * fit.h - 26} width="52" height="52" />{/if}
          {#if monitor.compare != null}<path class="split" d="M{monitor.compare * fit.w} 0V{fit.h}" /><text x={monitor.compare * fit.w - 10} y="22" text-anchor="end">Antes</text><text x={monitor.compare * fit.w + 10} y="22">Depois</text>{/if}
        </svg>{/if}
      </div>
      {#if !live}<div class="empty">
        {#if ev.fatal}<p>{ev.fatal.text}</p>{:else if ev.decodeError}<p>{ev.decodeError.text}</p>{#if hello?.codecs?.includes("h264")}<button class="btn main" onclick={() => setCam({ codec: "h264" })}>Usar H.264</button>{/if}
        {:else if connected}<p>Aguardando a imagem do celular…</p>{:else}<p>Nenhuma imagem ainda</p><span>Conecte um celular por QR Code, no mesmo Wi-Fi.</span>{/if}</div>{/if}
      {#if notice}<p class="notice selectable" class:bad={notice.bad} role="status">{notice.text}</p>{/if}
    </div>
    <div class="tools-bar">
      <button class="tg" class:on={monitor.compare != null} title="Antes/depois (\)" onclick={() => putMonitor({ compare: monitor.compare == null ? 0.5 : null })}>Comparar</button><i></i>
      <button class="tg" class:on={ui.falseColor} title="F" onclick={() => putUi({ falseColor: !ui.falseColor })}>False color</button>
      <button class="tg" class:on={ui.zebra} title="Z" onclick={() => putUi({ zebra: !ui.zebra })}>Zebra</button>{#if ui.zebra}<label class="mini">de<input type="number" min="0" max="100" value={ui.zebraLow} onchange={(e) => putUi({ zebraLow: +e.target.value })} aria-label="Zebra a partir de" />a<input type="number" min="0" max="100" value={ui.zebraHigh} onchange={(e) => putUi({ zebraHigh: +e.target.value })} aria-label="Zebra até" />%</label>{/if}
      <button class="tg" class:on={ui.peaking} title="P" onclick={() => putUi({ peaking: !ui.peaking })}>Peaking</button>{#if ui.peaking}<input class="mini-r" type="range" min="0" max="1" step="0.01" value={ui.peakGain} oninput={(e) => putUi({ peakGain: +e.target.value })} aria-label="Intensidade do peaking" /><input type="color" value={ui.peakColor} oninput={(e) => putUi({ peakColor: e.target.value })} aria-label="Cor do peaking" />{/if}
      <button class="tg" class:on={ui.clipping} onclick={() => putUi({ clipping: !ui.clipping })}>Clipping</button><i></i>
      <button class="tg" class:on={ui.thirds} onclick={() => putUi({ thirds: !ui.thirds })}>Terços</button>
      <button class="tg" class:on={ui.safe} onclick={() => putUi({ safe: !ui.safe })}>Áreas seguras</button>
      <button class="tg" class:on={ui.center} onclick={() => putUi({ center: !ui.center })}>Centro</button>
      <select value={ui.marker} onchange={(e) => putUi({ marker: e.target.value })} aria-label="Marcador de proporção"><option value="">Sem marcador</option>{#each ["2.39:1", "1.85:1", "16:9", "4:3", "1:1", "4:5", "9:16"] as r}<option value={r}>{r.replace(".", ",")}</option>{/each}</select>
      <button class="tg end" class:on={ui.showScopes} onclick={() => putUi({ showScopes: !ui.showScopes })}>Scopes</button>
    </div>
    {#if ui.showScopes}<div class="scopes">{#each ui.scopes as k, i}<figure class:sq={k === "vector"}>
      <select value={k} aria-label="Scope {i + 1}" onchange={(e) => putUi({ scopes: ui.scopes.with(i, e.target.value) })}>{#each Object.entries(SCOPES) as [v, n]}<option value={v}>{n}</option>{/each}</select>
      <div class="plot {k}"><canvas bind:this={scopes[i]} class:hide={!live}></canvas>{#if k === "vector"}<svg viewBox="-128 -128 256 256"><circle r="96" /><path d="M-128 0H128M0-128V128" /><path class="skin" d="M0 0-54-104" /></svg>{/if}</div></figure>{/each}</div>{/if}
  </main>

  <aside class="right">
    <nav>{#each [["camera", "Câmera"], ["color", "Imagem"], ["frame", "Quadro"]] as [k, n]}<button class:on={tab === k} onclick={() => (tab = k)}>{n}</button>{/each}</nav>
    <div class="scroll">
      {#if tab === "camera"}{#if hello}{#key hello.device}<CameraPanel {hello} {cam} set={setCam} />{/key}{:else}<p class="hint">Os controles físicos (ISO, obturador, foco, branco) aparecem aqui quando um celular conecta, conforme o que a câmera dele permite.</p>{/if}
      {:else if tab === "color"}<ColorPanel {grade} {monitor} {luts} {lutPacks} {stream} {put} {putMonitor} {importLut} {deleteLut} />
      {:else}<FramePanel {framing} put={putFrame} {ui} {putUi} />{/if}
    </div>
  </aside>
</div>
{#if pairing}<Pairing connected={connected?.fingerprint} listening={ev.listening} camera={ev.camera} close={() => (pairing = false)} />{/if}
{#if approve}<div class="ask" role="alertdialog" aria-label="Autorizar celular"><div><p><b>{approve.name}</b> quer ser sua webcam</p><p class="meta">Código <b class="num">{approve.code}</b>. Confira se é o mesmo no celular.</p></div><button class="btn" onclick={() => { call("approve", { ok: false }); approve = null; }}>Recusar</button><button class="btn main" onclick={() => { call("approve", { ok: true }); approve = null; }}>Autorizar</button></div>
{:else if code}<div class="ask"><div><p>Confirme no celular</p><p class="meta">{#if code.mismatch}Os códigos não batem. Não confirme.{:else}Código <b class="num">{code.code}</b>{/if}</p></div></div>{/if}

<style>
  .app { height: 100%; display: grid; grid-template: 44px minmax(0, 1fr) / clamp(210px, 14vw, 300px) minmax(0, 1fr) clamp(306px, 19vw, 420px); background: var(--bg); }
  header { grid-column: 1 / -1; display: flex; align-items: center; gap: 28px; padding: 0 14px; background: var(--panel); border-bottom: 1px solid var(--line); }
  h1 { font-size: 15px; font-weight: 650; letter-spacing: -.01em; } h2 { font-size: 13px; font-weight: 600; margin-bottom: 6px; }
  .stats { display: flex; gap: 20px; flex: 1; justify-content: center; font-variant-numeric: tabular-nums; min-width: 0; overflow: hidden; } .stats div { display: flex; gap: 6px; white-space: nowrap; } dt { color: var(--dim); } dd { margin: 0; } .warn { color: var(--warn); }
  .rec { position: relative; } .stop { display: flex; align-items: center; gap: 8px; font-variant-numeric: tabular-nums; } .stop i { width: 9px; height: 9px; border-radius: 5px; background: var(--rec); }
  .menu { position: absolute; right: 0; top: 36px; z-index: 5; width: 320px; padding: 14px; display: grid; gap: 10px; background: var(--panel); border: 1px solid var(--rail); border-radius: 6px; } .menu input[type="text"] { margin-top: 4px; }
  aside { background: var(--panel); min-height: 0; display: flex; flex-direction: column; } .left { border-right: 1px solid var(--line); } .right { border-left: 1px solid var(--line); }
  .meta.low { color: var(--warn); margin-top: 4px; }
  .block { padding: 14px; border-bottom: 1px solid var(--line); } .block:last-child { border: 0; } .grow { flex: 1; overflow-y: auto; min-height: 0; } .phone { font-size: 14px; } .meta { color: var(--mid); } .acts { display: flex; flex-wrap: wrap; gap: 8px 14px; align-items: center; white-space: nowrap; margin-top: 12px; }
  .lenses { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 10px; } .lenses button { min-width: 40px; max-width: 100%; height: 28px; padding: 0 9px; border-radius: 4px; background: var(--deep); color: var(--mid); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .lenses .on { background: var(--text); color: #141414; font-weight: 600; }
  ul { list-style: none; padding: 0; margin: 0 -8px; } li { display: flex; align-items: center; height: 28px; border-radius: 4px; padding-right: 8px; } li:hover { background: #222221; } li.on { background: var(--raise); } .name { flex: 1; text-align: left; height: 100%; padding-left: 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .tag { color: var(--dim); font-size: 11.5px; }
  .tools { display: flex; gap: 8px; opacity: 0; } li:hover .tools, li:focus-within .tools { opacity: 1; } .tools svg { width: 13px; display: block; fill: none; stroke: currentColor; stroke-width: 1.3; } form { display: grid; gap: 6px; margin-top: 10px; }
  .check { display: flex; gap: 8px; align-items: center; min-height: 22px; color: var(--mid); }
  main { display: flex; flex-direction: column; min-width: 0; min-height: 0; } .stage { flex: 1; min-height: 0; position: relative; display: grid; place-items: center; margin: 14px; touch-action: none; overflow: hidden; }
  .pic { position: relative; } .pic canvas { width: 100%; height: 100%; display: block; } .hide { visibility: hidden; } .guides { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; fill: none; stroke: rgba(255, 255, 255, .5); } .mask { fill: rgba(0, 0, 0, .62); stroke: none; } .split { stroke: #fff; stroke-width: 1.5; } .guides text { fill: #fff; stroke: none; font-size: 12px; paint-order: stroke; } .focus { stroke: #fff; stroke-width: 1.5; }
  .empty { position: absolute; text-align: center; max-width: 46ch; color: var(--mid); display: grid; gap: 8px; justify-items: center; } .empty p { font-size: 16px; color: var(--text); }
  .notice { position: absolute; bottom: 10px; max-width: 80%; padding: 8px 14px; background: var(--raise); border-radius: 4px; overflow-wrap: anywhere; } .bad { color: var(--warn); }
  .tools-bar { display: flex; align-items: center; flex-wrap: wrap; gap: 2px; min-height: 38px; padding: 4px 12px; border-top: 1px solid var(--line); } .tools-bar > i { width: 1px; height: 16px; background: var(--rail); margin: 0 8px; } .tg { height: 26px; padding: 0 9px; border-radius: 4px; color: var(--mid); white-space: nowrap; } .tg:hover { color: var(--text); } .tg.on { background: var(--raise); color: var(--text); } .end { margin-left: auto; }
  .tools-bar select { width: auto; height: 26px; border: 0; background: none; color: var(--mid); } .mini { display: flex; gap: 4px; align-items: center; color: var(--dim); } .mini input { width: 44px; height: 22px; background: var(--deep); border: 1px solid var(--rail); border-radius: 3px; text-align: center; } .mini-r { width: 72px; accent-color: #cfcfca; } input[type="color"] { width: 24px; height: 20px; padding: 0; border: 0; background: none; }
  .scopes { display: flex; gap: 10px; padding: 0 14px 14px; height: clamp(140px, 19vh, 300px); } figure { flex: 1 1 0; min-width: 0; margin: 0; display: flex; flex-direction: column; } .sq { flex: 0 0 auto; aspect-ratio: .86; } figure select { border: 0; background: none; padding: 0; height: 24px; color: var(--mid); width: auto; align-self: flex-start; }
  .plot { flex: 1; min-height: 0; position: relative; background: var(--deep) linear-gradient(#2424239e, #2424239e) 0 25% / 100% 1px no-repeat; border-radius: 3px; overflow: hidden; } .plot canvas { position: absolute; inset: 0; width: 100%; height: 100%; mix-blend-mode: screen; } .waveform, .parade { background: linear-gradient(#2a2a29 0 0) 0 25% / 100% 1px, linear-gradient(#2a2a29 0 0) 0 50% / 100% 1px, linear-gradient(#2a2a29 0 0) 0 75% / 100% 1px, var(--deep); background-repeat: no-repeat; } .histogram { background: linear-gradient(#2a2a29 0 0) 25% 0 / 1px 100%, linear-gradient(#2a2a29 0 0) 50% 0 / 1px 100%, linear-gradient(#2a2a29 0 0) 75% 0 / 1px 100%, var(--deep); background-repeat: no-repeat; } .vector { background: var(--deep); } .plot svg { position: absolute; inset: 0; width: 100%; height: 100%; fill: none; stroke: #333331; } .skin { stroke: #6b5f4d; }
  nav { display: flex; border-bottom: 1px solid var(--line); } nav button { flex: 1; height: 38px; color: var(--mid); } nav .on { color: var(--text); font-weight: 600; box-shadow: inset 0 -2px var(--text); } .scroll { flex: 1; overflow-y: auto; min-height: 0; } .hint { padding: 18px 14px; color: var(--mid); }
  .ask { position: fixed; left: 50%; top: 58px; transform: translateX(-50%); z-index: 9; display: flex; gap: 12px; align-items: center; padding: 14px 16px; background: var(--panel); border: 1px solid var(--dim); border-radius: 6px; } .ask div { margin-right: 14px; } .num { font-variant-numeric: tabular-nums; letter-spacing: .06em; }
  :global(.seg) { display: flex; background: var(--deep); border-radius: 4px; padding: 2px; } :global(.seg button) { flex: 1; height: 24px; border-radius: 3px; color: var(--mid); white-space: nowrap; } :global(.seg .on) { background: var(--raise); color: var(--text); }
  @media (max-width: 1500px) { .tools-bar { padding: 4px 8px; } .tg { padding: 0 6px; } .tools-bar > i { margin: 0 4px; } .stats { gap: 14px; } .stats div:nth-child(6) { display: none; } }
</style>
