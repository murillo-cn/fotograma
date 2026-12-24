#!/usr/bin/env python3
"""Celular simulado parado em uma porta: phone_serve.py <porta> <w> <h> <fps> [filtro ou imagem]"""
import os, sys, time; sys.path.insert(0, os.path.dirname(__file__))
from phone import Phone, encode
port, w, h, fps = map(int, sys.argv[1:5]); s = sys.argv[5] if len(sys.argv) > 5 else f"testsrc2=s={w}x{h}:r={fps}"
if os.path.isfile(s): s = f"movie={s},scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1,format=yuv444p,loop={fps*2}:1,setpts=N/{fps}/TB,fps={fps}"
Phone(encode(w, h, fps, mbps=20, src=s), w, h, fps, port=port); print("pronto", flush=True)
while True: time.sleep(1)
