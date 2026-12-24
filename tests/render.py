#!/usr/bin/env python3
"""Valida o pipeline de imagem comparando pixels do motor real com valores esperados."""
import json, os, struct, subprocess, sys, tempfile
CLI = sys.argv[1]; WINE = sys.platform == "linux"; RUN = ["wine"] if WINE else []
tmp = tempfile.mkdtemp(); W, H = 64, 48; fails = 0; n = 0

def yuv(rgb, bits=8, kr=.2126, kb=.0722):
    r, g, b = rgb; y = kr*r + (1-kr-kb)*g + kb*b
    k = 2 ** (bits - 8)
    return ((16+219*y)*k, (128+224*(b-y)/(2*(1-kb)))*k, (128+224*(r-y)/(2*(1-kr)))*k)

def frame(fn, bits=8, k=(.2126, .0722)):
    ys, uvs = [], []
    for y in range(H):
        for x in range(W):
            a, u, v = yuv(fn(x, y), bits, *k); ys.append(a)
            if x % 2 == 0 and y % 2 == 0: uvs += [u, v]
    if bits == 10: return struct.pack("<%dH" % (len(ys)+len(uvs)), *[int(round(v)) << 6 for v in ys+uvs])
    return bytes(int(round(v)) for v in ys+uvs)

engine = subprocess.Popen(RUN+[CLI, "render"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
wpath = lambda p: "Z:"+p if WINE else p
def render(data, look, bits=8, transfer="sdr"):
    i, o = os.path.join(tmp, "i"), os.path.join(tmp, "o"); open(i, "wb").write(data)
    engine.stdin.write(json.dumps([wpath(i), W, H, bits, transfer, look, wpath(o)])+"\n"); engine.stdin.flush()
    info = json.loads(engine.stdout.readline())
    if "error" in info: raise SystemExit("render falhou: "+info["error"])
    return info, open(o, "rb").read()

def px(info, d, u, v):
    w, h = info["width"], info["height"]; x, y = int(u*w), int(v*h)
    l = (d[y*w+x]-16)/219; c = w*h + (y//2)*w + (x//2)*2
    cb, cr = (d[c]-128)/224, (d[c+1]-128)/224
    r = l+cr*2*(1-.2126); b = l+cb*2*(1-.0722); return (r, (l-.2126*r-.0722*b)/.7152, b)

def check(name, got, want, tol=.015):
    global fails, n; n += 1
    ok = all(abs(a-b) <= tol for a, b in zip(got, want)); fails += not ok
    print("ok  " if ok else "FALHA", name, "" if ok else f"obtido {[round(g,3) for g in got]} esperado {[round(w,3) for w in want]}")
def true(name, c, extra=""):
    global fails, n; n += 1; fails += not c; print("ok  " if c else "FALHA", name, extra if not c else "")

flat = lambda c: frame(lambda x, y: c)
G = lambda **k: {"grade": k}
one = lambda c, look, **kw: px(*render(flat(c), look, **kw), .5, .5)

for c in [(0,0,0), (1,1,1), (.5,.5,.5), (.8,.3,.2), (.1,.4,.9)]:
    check(f"neutro preserva {c}", one(c, {}), c, .01)
info, d = render(flat((.5,.5,.5)), {}); true("neutro idêntico no Y", d[0] in (125,126), d[0])

quad = lambda x, y: ((1,0,0) if x < W/2 else (0,1,0)) if y < H/2 else ((0,0,1) if x < W/2 else (1,1,1))
Q = frame(quad); R, Gr, B, Wh = (1,0,0), (0,1,0), (0,0,1), (1,1,1)
def corners(look): 
    i, d = render(Q, look); return i, [px(i, d, u, v) for u, v in [(.2,.2),(.8,.2),(.2,.8),(.8,.8)]]
for name, look, want in [
    ("sem rotação", {}, [R,Gr,B,Wh]),
    ("celular 90° horário", {"rotation": 90}, [B,R,Wh,Gr]),
    ("180°", {"framing": {"quarterTurns": 2}}, [Wh,B,Gr,R]),
    ("270°", {"framing": {"quarterTurns": 3}}, [Gr,Wh,R,B]),
    ("espelho H", {"framing": {"mirrorH": True}}, [Gr,R,Wh,B]),
    ("espelho V", {"framing": {"mirrorV": True}}, [B,Wh,R,Gr]),
]:
    i, got = corners(look)
    for k, (a, b) in enumerate(zip(got, want)): check(f"{name} canto {k}", a, b, .03)
i, _ = corners({"rotation": 90}); true("90° troca dimensões", (i["width"], i["height"]) == (H, W), i)
i, got = corners({"framing": {"zoom": 2, "panX": -1, "panY": -1}}); check("zoom+pan canto", got[3], R, .03)
i, _ = corners({"framing": {"aspect": "1:1"}}); true("corte 1:1", i["width"] == i["height"] == H, i)

mid = one((.5,)*3, {})[1]
true("exposição + clareia", one((.5,)*3, G(exposure=1))[1] > mid+.1)
true("exposição - escurece", one((.5,)*3, G(exposure=-1))[1] < mid-.1)
r = one((.5,)*3, G(temperature=.5)); true("temperatura + esquenta", r[0] > r[2]+.05, r)
r = one((.5,)*3, G(tint=.5)); true("tint + magenta", r[0] > r[1]+.02 and r[2] > r[1]+.02, r)
r = one((.8,.3,.2), G(saturation=0)); true("saturação 0 = cinza", max(r)-min(r) < .012, r)
true("gamma > 1 clareia meios", one((.5,)*3, G(gamma=1.5))[1] > mid+.03)
check("gamma preserva branco", one((1,1,1), G(gamma=1.5)), (1,1,1))
true("contraste abre faixa", one((.75,)*3, G(contrast=.6))[1]-one((.25,)*3, G(contrast=.6))[1] > .53)
true("sombras só nas sombras", one((.12,)*3, G(shadows=1))[1] > .14 and abs(one((.95,)*3, G(shadows=1))[1]-.95) < .02)
true("realces só nos realces", one((.85,)*3, G(highlights=-1))[1] < .83 and abs(one((.08,)*3, G(highlights=-1))[1]-.08) < .02)
check("curva mestre", one((.5,)*3, G(curves=[[[0,0],[.5,.7],[1,1]],[],[],[]])), (.7,)*3)
check("curva do vermelho", one((.5,)*3, G(curves=[[],[[0,0],[.5,.3],[1,1]],[],[]])), (.3,.5,.5), .02)
hsl = [[0,0,0] for _ in range(8)]; hsl[0] = [0,-1,0]
r = one((.8,.2,.2), G(hsl=hsl)); true("HSL dessatura vermelho", max(r)-min(r) < .15, r)
check("HSL não toca azul", one((.2,.3,.8), G(hsl=hsl)), (.2,.3,.8), .02)
ii, d = render(flat((.6,)*3), G(vignette=1)); true("vinheta escurece borda e poupa centro", px(ii,d,.02,.02)[1] < .45 and px(ii,d,.5,.5)[1] > .58)
step = frame(lambda x, y: (.35,)*3 if x < W/2 else (.65,)*3)
ii, d = render(step, G(sharpness=1)); true("nitidez realça borda", max(d[:W*H]) > 16+219*.67, max(d[:W*H]))
import random; random.seed(1); noise = frame(lambda x, y: (max(0,min(1,random.gauss(.5,.03))),)*3)
sd = lambda d: (lambda v: (sum((a-sum(v)/len(v))**2 for a in v)/len(v))**.5)(d[:W*H])
a, b = sd(render(noise, {})[1]), sd(render(noise, G(denoise=1))[1]); true("redução de ruído", b < a*.7, (a, b))
ii, d = render(step, G(denoise=1)); check("ruído preserva borda", px(ii,d,.1,.5), (.35,)*3, .02)

cube = os.path.join(tmp, "inv.cube"); N = 17
open(cube, "w").write(f"LUT_3D_SIZE {N}\n"+"".join(f"{1-r/(N-1)} {1-g/(N-1)} {1-b/(N-1)}\n" for b in range(N) for g in range(N) for r in range(N)))
wp = wpath(cube)
check("LUT .cube criativa", one((.8,.3,.2), G(lutCreative=wp)), (.2,.7,.8))
check("LUT intensidade 50%", one((.8,.3,.2), G(lutCreative=wp, lutIntensity=.5)), (.5,.5,.5))
check("LUT técnica", one((.8,.3,.2), G(lutTechnical=wp)), (.2,.7,.8))

K = (.2627, .0593)
ten = lambda c, look, t: px(*render(frame(lambda x, y: c, 10, K), look, 10, t), .5, .5)
g8, g10 = one((.5,)*3, {}), px(*render(frame(lambda x, y: (.5,)*3, 10), {}, 10), .5, .5); check("10 bits = 8 bits em cinza", g10, g8, .006)
steps = [ten((v,)*3, {}, "hlg")[1] for v in (0, .25, .5, .75, .9, 1)]
true("HLG→SDR monotônico e sem estouro", all(b > a for a, b in zip(steps, steps[1:])) and steps[0] < .01 and steps[-1] <= 1.01, steps)
true("HLG cinza neutro", max(ten((.5,)*3, {}, "hlg"))-min(ten((.5,)*3, {}, "hlg")) < .015)
true("HLG branco de referência (75%) em 0,7–0,95", .7 < steps[3] < .95, steps[3])
steps = [ten((v,)*3, {}, "applelog")[1] for v in (.1505, .3, .4883, .7, .95)]
true("Apple Log→709: preto e cinza 18%", abs(steps[0]) < .03 and .36 < steps[2] < .5 and all(b > a for a, b in zip(steps, steps[1:])), steps)
r = ten((.4883,)*3, {"grade": {"autoConvert": False}}, "applelog"); check("Log sem conversão fica plano", r, (.4883,)*3, .02)
engine.stdin.close(); engine.wait()
print(f"{n-fails}/{n} passaram"); sys.exit(bool(fails))
