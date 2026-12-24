<script>
  // Valor editável + trilho. Duplo clique no nome ou no trilho volta ao padrão; Shift nas setas é o passo fino.
  let { label, value, min, max, step = 0.01, neutral = 0, scale = 1, digits = 0, unit = "", log = false, reason = "", disabled = false, tint = "", onchange, format, parse } = $props();
  const off = $derived(disabled || !!reason);
  const to = (v) => (log ? Math.log(v / min) / Math.log(max / min) : (v - min) / (max - min));
  const from = (t) => (log ? min * (max / min) ** t : min + t * (max - min));
  const snap = (v) => Math.min(max, Math.max(min, log ? +v.toPrecision(3) : Math.round(v / step) * step));
  const pos = $derived(Math.min(1, Math.max(0, to(value ?? neutral ?? min))));
  const zero = $derived(neutral == null || neutral < min || neutral > max ? 0 : to(neutral));
  const shown = $derived(value == null ? "–" : format ? format(value) : (value * scale).toFixed(digits).replace(".", ",") + unit);
  const changed = $derived(neutral != null && Math.abs((value ?? neutral) - neutral) > step / 2);
  let track, editing = $state(false), draft = $state("");
  function drag(e) {
    if (off) return;
    track.setPointerCapture(e.pointerId);
    const r = track.getBoundingClientRect();
    let last = e.clientX, t = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    onchange(snap(from(t)));
    const move = (m) => { t += ((m.clientX - last) / r.width) * (m.shiftKey ? 0.1 : 1); last = m.clientX; onchange(snap(from(Math.min(1, Math.max(0, t))))); };
    track.addEventListener("pointermove", move);
    track.addEventListener("lostpointercapture", () => track.removeEventListener("pointermove", move), { once: true });
  }
  function key(e) {
    const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key];
    if (!d || off) return;
    e.preventDefault();
    onchange(log ? snap(value * (e.shiftKey ? 1.02 : 1.12) ** d) : snap(value + d * step * (e.shiftKey ? 1 : 5)));
  }
  const reset = () => !off && neutral != null && onchange(neutral);
  function commit() {
    editing = false;
    const v = parse ? parse(draft) : parseFloat(draft.replace(",", ".")) / scale;
    if (Number.isFinite(v)) onchange(Math.min(max, Math.max(min, v)));
  }
</script>
<div class="row" class:off class:changed title={reason || null}>
  <span class="label" role="presentation" ondblclick={reset}>{label}</span>
  <div class="track" bind:this={track} role="slider" tabindex={off ? -1 : 0} aria-label={label} aria-valuenow={value} aria-valuemin={min} aria-valuemax={max} aria-valuetext={shown} aria-disabled={off} title={off || neutral == null ? null : "Duplo clique volta ao padrão"} onpointerdown={drag} ondblclick={reset} onkeydown={key}>
    <i class="rail" style:background={tint}></i>
    {#if !off}{#if !tint}<i class="fill" style:left="{Math.min(pos, zero) * 100}%" style:width="{Math.abs(pos - zero) * 100}%"></i>{/if}<i class="knob" style:left="{pos * 100}%"></i>{/if}
  </div>
  {#if editing}
    <!-- svelte-ignore a11y_autofocus -->
    <input autofocus bind:value={draft} onblur={commit} onkeydown={(e) => { if (e.key === "Enter") e.target.blur(); if (e.key === "Escape") { draft = "x"; editing = false; } }} onfocus={(e) => e.target.select()} aria-label={label} />
  {:else}
    <button class="num" disabled={off} onclick={() => { draft = shown.replace(/[^\d.,/+-]/g, ""); editing = true; }}>{off ? "–" : shown}</button>
  {/if}
</div>
{#if reason}<p class="why">{reason}</p>{/if}
<style>
  .row { display: grid; grid-template-columns: 92px 1fr 64px; align-items: center; gap: 10px; height: 24px; }
  .label { color: var(--mid); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: default; }
  .changed .label { color: var(--text); }
  .track { position: relative; height: 24px; cursor: ew-resize; touch-action: none; outline-offset: -2px; }
  i { position: absolute; display: block; }
  .rail { left: 0; right: 0; top: 11px; height: 2px; background: var(--rail); border-radius: 1px; }
  .fill { top: 11px; height: 2px; background: var(--mid); }
  .knob { top: 5px; width: 3px; height: 14px; margin-left: -1.5px; background: var(--text); border-radius: 1px; }
  .track:hover .knob, .track:focus-visible .knob { background: #fff; width: 5px; margin-left: -2.5px; }
  .num, input { white-space: nowrap; text-align: right; width: 100%; height: 22px; padding: 0 4px; border-radius: 3px; font-variant-numeric: tabular-nums; }
  .num { color: var(--mid); cursor: text; } .changed .num { color: var(--text); } .num:hover:not(:disabled) { background: var(--raise); }
  input { background: var(--deep); border: 1px solid var(--dim); }
  .off { opacity: .45; } .off .track, .off .num { cursor: default; }
  .why { color: var(--dim); font-size: 11.5px; margin: -4px 0 2px; }
</style>
