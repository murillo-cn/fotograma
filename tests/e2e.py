#!/usr/bin/env python3
"""Ponta a ponta: celular simulado -> motor real -> webcam lida pelo ffmpeg (DirectShow no Windows).
No macOS confere a saída do motor; com FG_CAM="OBS Virtual Camera", lê a webcam de verdade com tests/ler-camera.m."""
import http.client, json, os, pathlib, re, subprocess, sys, threading, time
sys.path.insert(0, os.path.dirname(__file__))
from phone import Phone, encode
CLI, FF = sys.argv[1:3]; WINE, MAC, CAM = sys.platform == "linux", sys.platform == "darwin", os.environ.get("FG_CAM"); RUN = ["wine"] if WINE else []; PORT = 47990; fails = n = flashes = 0
def true(name, c, extra=""):
    global fails, n; n += 1; fails += not c; print("ok  " if c else "FALHA", name, extra, flush=True)
def call(cmd, **a):
    h = http.client.HTTPConnection("127.0.0.1", PORT, timeout=30); h.request("POST", "/"+cmd, json.dumps(a), {"X-Fotograma": "1"}); r = h.getresponse(); b = r.read()
    if r.status == 400: raise RuntimeError(json.loads(b))
    return b if cmd == "frame" else json.loads(b or "null")
seq = 0
def wait(kind, t=20, ok=lambda e: True):
    global seq; end = time.time()+t
    while time.time() < end:
        r = call("events", after=seq); seq = r["seq"]
        for e in r["events"]:
            if e["event"] == kind and ok(e): return e
        time.sleep(.05)
    return None
def last(kind): return next((e for e in call("snapshot")["events"] if e["event"] == kind), None)
def newest():
    c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=30); c.request("POST", "/frame", '{"after": 0}', {"X-Fotograma": "1"}); r = c.getresponse(); r.read()
    return int(r.headers["X-Frame"].split()[0]) if r.status == 200 else 0
def engine_frames(size, frames):
    global fseq; w, h = map(int, size.split("x")); call("previewSize", w=w, h=h); k, last_f, t = 0, None, time.time(); fseq = max(fseq, newest())
    while k < frames and time.time()-t < 4 + frames/15:
        c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=30); c.request("POST", "/frame", json.dumps({"after": fseq}), {"X-Fotograma": "1"}); r = c.getresponse(); b = r.read()
        if r.status != 200: continue
        s, fw, fh = map(int, r.headers["X-Frame"].split()); fseq = s
        if (fw, fh) == (w, h) or min(fw, fh) > 300: k += 1; last_f = (b, fw, fh)
    if not k: return None, 0, "sem quadros"
    b, w, h = last_f
    def px(u, v):
        x, y = int(u*w), int(v*h); l = (b[y*w+x]-16)/219; c = w*h+(y//2)*w+(x//2)*2; cb, cr = (b[c]-128)/224, (b[c+1]-128)/224; r = l+1.5748*cr; bl = l+1.8556*cb
        return tuple(round(max(0, min(1, q))*255) for q in (r, (l-.2126*r-.0722*bl)/.7152, bl))
    return px, k, time.time()-t
fseq = 0
def capture(size="1280x720", frames=30, pix=None):
    if MAC and not CAM: return engine_frames(size, frames)
    t = time.time()
    if MAC: r = subprocess.run([os.environ.get("FG_LEITOR", "./ler-camera"), CAM, str(frames), *size.split("x"), pix or "bgr0"], capture_output=True, timeout=30)
    else: r = subprocess.run(RUN+[FF, "-hide_banner", "-loglevel", "error", "-f", "dshow", "-video_size", size, *(["-pixel_format", pix] if pix else []), "-i", "video=Fotograma", "-frames:v", str(frames), "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], capture_output=True, timeout=40)
    w, h = map(int, size.split("x")); d = r.stdout; k = len(d)//(w*h*3)
    if not k: return None, 0, r.stderr.decode(errors="replace")[-400:]
    global flashes; o = (int(.2*h)*w+int(.2*w))*3; dark = [like(d[i*w*h*3+o:][:3], (8,16,31), 6) for i in range(k)]
    flashes += sum(b and not a for a, b in zip(dark, dark[1:]))  # "sem sinal" no meio de imagem boa
    f = d[(k-1)*w*h*3:]; return (lambda u, v: tuple(f[(int(v*h)*w+int(u*w))*3:][:3])), k, time.time()-t
def like(a, b, tol=30): return a is not None and all(abs(x-y) <= tol for x, y in zip(a, b))
R, G, B, W = (255,0,0), (0,255,0), (0,0,255), (255,255,255); Q = [(.2,.2),(.8,.2),(.2,.8),(.8,.8)]

hd = encode(640, 360, 30)
phone = Phone(hd, 640, 360, 30)
app = subprocess.Popen(RUN+[CLI, "bridge", str(PORT), f"127.0.0.1:{phone.port}"], stdout=subprocess.DEVNULL, stderr=open(os.environ.get("FG_LOG", os.devnull), "w"))
try:
    for _ in range(100):
        try: call("snapshot"); break
        except OSError: time.sleep(.2)
    call("look", grade={}, framing={})
    a = wait("approve"); true("aparelho novo pede autorização no PC", a is not None, a and a["code"])
    px, k, _ = capture(frames=5); true("sem autorização a webcam não mostra o celular", px is None or not like(px(*Q[0]), R))
    call("approve", ok=True); c = wait("connected"); true("conecta", bool(c), c and c["via"]); call("look", grade={}, framing={})  # o aparelho traz o ajuste salvo
    call("previewSize", w=320, h=180); wait("stats", 20); time.sleep(1)  # a primeira imagem espera os shaders
    px, k, dt = capture(); true("webcam entrega quadros ao ffmpeg/dshow", k == 30, dt)
    if not px: raise SystemExit("webcam não abriu")
    for f, alvo in (("uyvy422", "UYVY"), ("nv12", "NV12"), ("bgr0", "RGB")) if MAC else (("yuv420p", "I420, o do Chrome"), ("bgr0", "RGB")):
        q, _, _ = capture(frames=5, pix=f); true(f"cores e orientação em {alvo}", q and all(like(q(*p), c) for p, c in zip(Q, [R,G,B,W])), q and [q(*p) for p in Q])
    true("cores e orientação corretas na webcam", px and all(like(px(*p), c) for p, c in zip(Q, [R,G,B,W])), px and [px(*p) for p in Q])
    s = wait("stats", 5) and wait("stats", 5); print("     ", {k: s[k] for k in s if k not in ("event", "stream")}); soft = last("gpu")["software"]; print("      sem GPU: fps apenas informado", s["fps"]) if soft else true("fps efetivo ~30", 27 <= s["fps"] <= 32, s["fps"]); true("latência medida pelo relógio do celular", s["latencyMs"] is not None and s["latencyMs"] < 300, s["latencyMs"])
    call("look", grade={"saturation": 0}); time.sleep(.6); px, _, _ = capture(frames=8); p = px(*Q[0]); true("cor aplicada na webcam", max(p)-min(p) < 12, p)
    call("look", grade={}, framing={"mirrorH": True}); time.sleep(.6); px, _, _ = capture(frames=8); true("espelhamento na webcam", like(px(*Q[0]), G))
    call("look", framing={}); phone.rotation = 180; time.sleep(.6); px, _, _ = capture(frames=8); true("celular girado", like(px(*Q[0]), W) and like(px(*Q[3]), R)); phone.rotation = 0
    call("control", set={"iso": 400}); time.sleep(.4); true("controle físico chega ao celular e volta no estado", {"set": {"iso": 400}} in phone.controls and last("state")["data"]["iso"] == 400)
    call("previewSize", w=320, h=180); time.sleep(.5); true("preview segue a saída", len(call("frame", after=0)) == 320*180*3//2)
    before = flashes; capture(frames=90); true("sem flashes de \"sem sinal\"", flashes == before, flashes-before)
    call("recordStart", original=True, graded=True, stamp="teste"); time.sleep(4); rec = call("recordStop"); print("     ", rec)
    pre = os.environ.get("WINEPREFIX"); files = [f.replace("\\", "/") for f in rec["files"]]
    for f in files:
        p = pre+"/drive_c"+f[2:] if WINE else f
        i = json.loads(subprocess.run(["ffprobe", "-v", "error", "-count_frames", "-show_entries", "stream=codec_name,nb_read_frames,width,height", "-of", "json", p], capture_output=True, text=True).stdout or "{}").get("streams", [{}])[0]
        true("gravação abre no ffprobe: "+pathlib.Path(p).name, int(i.get("nb_read_frames", 0)) > 80, i); os.remove(p)
    true("gravação original criada", any("original" in f for f in files)); e = wait("recordError", 1); true("gravação com cor criada, ou falha explicada", any("cor" in f for f in files) or bool(e), rec["error"] or e and e["text"])
    for mode in ("drop", "stall"):
        t = time.time(); phone.mode = mode; d = wait("disconnected", 15); px, _, _ = capture(frames=5); true(f"{mode}: detecta e limpa a webcam", d is not None and (px is None or not like(px(*Q[0]), R)), d and d["reason"])
        phone.mode = "normal"; c = wait("connected", 15); time.sleep(1.5); px, _, err = capture(frames=8); true(f"{mode}: reconecta sozinho sem pedir de novo", bool(c) and px and like(px(*Q[0]), R), px and px(*Q[0]))
    phone.frames, phone.meta = encode(640, 360, 30, codec="hevc"), (640, 360, 30, "hevc", 8, 0, 0); time.sleep(3)
    d = last("codecs")["hevc"]; true("HEVC decodifica, ou o PC pede H.264 sozinho", d or any(c.get("set", {}).get("codec") == "h264" for c in phone.controls), f"decoder HEVC: {d}")
    full = encode(1920, 1080, 60, mbps=20); phone.frames, phone.meta = full, (1920, 1080, 60, "h264", 8, 0, 0); time.sleep(3)
    s = wait("stats", 5) and wait("stats", 5); true("troca para 1080p60 sem reconectar", s["stream"]["width"] == 1920, {k: s[k] for k in ("fps", "processMs", "gpuMs", "latencyMs", "dropped")})
except Exception:
    for e in call("events", after=0)["events"][-25:]: print("  evento", json.dumps(e)[:300])
    raise
finally:
    app.terminate(); subprocess.run(["wineserver", "-k"]) if RUN else None
print(f"{n-fails}/{n} passaram"); sys.exit(bool(fails))
