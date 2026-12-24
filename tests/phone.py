#!/usr/bin/env python3
"""Celular simulado: fala o protocolo real (TLS + H.264/HEVC) com quadros gerados pelo ffmpeg."""
import hashlib, json, os, queue, socket, ssl, struct, subprocess, tempfile, threading, time

def encode(w, h, fps, codec="h264", seconds=2, bits=8, mbps=12, src=None):
    """Devolve uma lista de (chave, access unit Annex B)."""
    src = src or (f"color=red:s={w//2}x{h//2}:r={fps}[a];color=lime:s={w//2}x{h//2}:r={fps}[b];color=blue:s={w//2}x{h//2}:r={fps}[c];"
                  f"color=white:s={w//2}x{h//2}:r={fps}[d];[a][b]hstack[t];[c][d]hstack[u];[t][u]vstack")
    enc = {"h264": ["-c:v", "libx264", "-x264-params", f"aud=1:keyint={fps}:scenecut=0", "-bsf:v", "h264_metadata=aud=insert"],
           "hevc": ["-c:v", "libx265", "-x265-params", f"aud=1:repeat-headers=1:keyint={fps}:scenecut=0:log-level=none"]}[codec]
    r = subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-filter_complex", src+",scale=out_color_matrix=bt709:out_range=tv", "-t", str(seconds), *enc, "-bf", "0",
        "-preset", "ultrafast", "-tune", "zerolatency", "-b:v", f"{mbps}M", "-pix_fmt", "yuv420p10le" if bits == 10 else "yuv420p", "-f", codec, "-"], capture_output=True, check=True)
    aud = b"\0\0\0\1\x09" if codec == "h264" else b"\0\0\0\1\x46\x01"
    out = []
    for p in r.stdout.split(aud)[1:]:
        au = aud + p
        key = (b"\0\0\1\x65" in au) if codec == "h264" else any(s in au for s in (b"\0\0\1\x26", b"\0\0\1\x28", b"\0\0\1\x2a"))
        out.append((key, au))
    return out

class Phone:
    def __init__(self, frames, w, h, fps, codec="h264", bits=8, transfer=0, gamut=0, rotation=0, pair_code=None, port=0):
        self.frames, self.meta, self.rotation = frames, (w, h, fps, codec, bits, transfer, gamut), rotation
        self.mode, self.sent, self.controls, self.sessions, self.pair_code = "normal", 0, [], 0, pair_code
        d = tempfile.mkdtemp(); self.crt, key = d+"/c.pem", d+"/k.pem"
        subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "30", "-subj", "/CN=Fotograma", "-keyout", key, "-out", self.crt], capture_output=True, check=True)
        self.fingerprint = hashlib.sha256(ssl.PEM_cert_to_DER_cert(open(self.crt).read())).hexdigest()
        self.ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); self.ctx.minimum_version = ssl.TLSVersion.TLSv1_3; self.ctx.load_cert_chain(self.crt, key)
        self.sock = socket.socket(); self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); self.sock.bind((os.environ.get("FG_BIND", "127.0.0.1"), port)); self.port = self.sock.getsockname()[1]; self.sock.listen()
        threading.Thread(target=self.accept, daemon=True).start()
    def accept(self):
        while True:
            try: c, _ = self.sock.accept()
            except OSError: return
            threading.Thread(target=self.guard, args=(c,), daemon=True).start()
    def guard(self, c):
        try: self.serve(c)
        except (OSError, ssl.SSLError, ConnectionError): pass
    def dial(self, port):
        self.guard(socket.create_connection(("127.0.0.1", port)))
    def config(self):
        w, h, fps, codec, bits, tr, g = self.meta
        return struct.pack("<BHHHBBBB", 1 if codec == "h264" else 2, w, h, fps, bits, tr, g, 0)
    def hello(self):
        w, h, fps, codec, *_ = self.meta
        return {"device": "Celular de Teste", "platform": "android", "address": f"127.0.0.1:{self.port}",
            "lenses": [{"id": "0", "label": "1x", "facing": "back"}, {"id": "2", "label": "0,5x", "facing": "back"}, {"id": "3", "label": "3x", "facing": "back"}, {"id": "1", "label": "Frontal", "facing": "front"}],
            "sizes": [{"w": 3840, "h": 2160, "fps": [24, 30, 60]}, {"w": 1920, "h": 1080, "fps": [24, 30, 60]}, {"w": 1280, "h": 720, "fps": [30, 60]}],
            "codecs": ["hevc", "h264"],
            "caps": {"iso": [50, 3200], "shutterNs": [100000, 33333333], "ev": [-2, 2, 0.1], "kelvin": [2300, 10000], "tint": True, "focus": True, "zoom": [1, 8], "torch": True, "ois": True, "eis": True, "hlg": True, "log": False},
            "unavailable": {"log": "Este aparelho não expõe captura Log pela Camera2."}, **getattr(self, "extra", {})}
    def state(self):
        w, h, fps, codec, bits, *_ = self.meta
        return {"lens": "0", "width": w, "height": h, "fps": fps, "codec": codec, "bitrate": 40, "profile": "sdr", "ae": "auto", "iso": 200, "shutterNs": 16666667, "ev": 0, "wb": "auto", "kelvin": 5200, "tint": 0,
            "af": "continuous", "focus": 0.3, "zoom": 1, "torch": False, "ois": True, "eis": False, "aeLock": False, "awbLock": False, "afLock": False, "battery": 82, "charging": False, "thermal": "Normal", "dropped": 0}
    def serve(self, raw):
        self.sessions += 1; raw.settimeout(5); raw.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        c = self.ctx.wrap_socket(raw, server_side=True); q = queue.Queue(); lock = threading.Lock(); alive = [True]; c.settimeout(None); c.sendall(b"FGRM\2\0\0\0")
        def send(kind, body):
            with lock: c.sendall(struct.pack("<BI", kind, len(body))+body)
        clock = lambda: time.monotonic_ns()//1000 + 5_000_000_000   # relógio próprio, defasado do PC
        def reader():
            f = c.makefile("rb")
            try:
                while True:
                    h = f.read(5)
                    if len(h) < 5: break
                    kind, n = struct.unpack("<BI", h); body = f.read(n)
                    if kind == 0x20 and self.mode != "stall": send(0x21, body[:8]+struct.pack("<q", clock()))
                    if kind == 3:
                        m = json.loads(body); self.controls.append(m)
                        if "set" in m: self.live.update(m["set"]); send(2, json.dumps(self.live).encode())
            except (OSError, ValueError): pass
            alive[0] = False
        self.live = self.state()
        if self.pair_code:
            send(4, json.dumps({"code": self.pair_code}).encode()); time.sleep(.3); send(6, b'{"ok":true}')
        send(1, json.dumps(self.hello()).encode()); send(2, json.dumps(self.live).encode()); send(0x10, self.config())
        threading.Thread(target=reader, daemon=True).start()
        fps, i, start, meta = self.meta[2], 0, time.monotonic(), self.meta
        while alive[0]:
            if self.mode == "drop": c.shutdown(socket.SHUT_RDWR); c.close(); return
            if self.mode == "stall": time.sleep(.05); start += .05; continue
            if self.meta != meta: meta = self.meta; send(0x10, self.config()); i, fps, start = 0, meta[2], time.monotonic()
            key, au = self.frames[i % len(self.frames)]
            send(0x11, struct.pack("<BqH", key, clock(), self.rotation)+au); self.sent += 1; i += 1
            time.sleep(max(0, start+i/fps-time.monotonic()))
