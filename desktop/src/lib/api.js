// Fala com o motor: IPC do Tauri no app, ou a ponte HTTP no desenvolvimento.
const tauri = "__TAURI_INTERNALS__" in window;
export const PC = /Mac/.test(navigator.userAgent) ? "Mac" : "PC";
const core = tauri ? import("@tauri-apps/api/core") : null;

export async function call(command, args = {}) {
  if (tauri) return (await core).invoke("call", { command, args });
  const r = await fetch("/api/" + command, { method: "POST", body: JSON.stringify(args) });
  const v = await r.json();
  if (!r.ok) throw v;
  return v;
}

/** Próximo quadro do preview, ou null: { seq, w, h, data } em NV12. */
export async function frame(after) {
  if (tauri) {
    const buf = await (await core).invoke("frame", { after });
    if (!buf.byteLength) return null;
    const d = new DataView(buf);
    return { seq: d.getUint32(0, true), w: d.getUint32(4, true), h: d.getUint32(8, true), data: new Uint8Array(buf, 12) };
  }
  const r = await fetch("/api/frame", { method: "POST", body: JSON.stringify({ after }) });
  if (r.status !== 200) return null;
  const [seq, w, h] = r.headers.get("X-Frame").split(" ").map(Number);
  return { seq, w, h, data: new Uint8Array(await r.arrayBuffer()) };
}

export async function listen(handler) {
  if (tauri) return (await import("@tauri-apps/api/event")).listen("engine", (e) => handler(e.payload));
  let after = (await call("events", { after: 1e15 })).seq;
  (async () => {
    for (;;) {
      try {
        const r = await call("events", { after });
        after = r.seq;
        r.events.forEach(handler);
      } catch { /* ponte reiniciando */ }
      await new Promise((ok) => setTimeout(ok, 80));
    }
  })();
}

/** Mantém no máximo um envio em voo e sempre entrega o valor mais recente. */
export function latest(send) {
  let next, busy = false;
  return (v) => {
    next = [v];
    if (busy) return;
    busy = true;
    (async () => {
      while (next) {
        const [x] = next;
        next = null;
        try { await send(x); } catch (e) { console.error(e); }
      }
      busy = false;
    })();
  };
}

/** Baixa o APK pelo navegador do computador. */
export const openApk = (url) => (tauri ? call("openApk") : window.open(url));

export function download(name, text) {
  if (tauri) return call("saveFile", { name, text });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1e4);
}
