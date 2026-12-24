#!/bin/bash
# App instalado no macOS com celular simulado: descoberta na rede, autorização pela janela e imagem.
cd "$(dirname "$0")/.."; r=0
foto() { screencapture -x -t jpg /tmp/t.jpg; sips -Z 1400 -s formatOptions 60 /tmp/t.jpg --out /tmp/t2.jpg >/dev/null; echo "FOTO $1 $(base64 < /tmp/t2.jpg | tr -d '\n')"; }
ver() { if eval "$2"; then echo "ok   $1"; else echo "FALHA $1"; r=1; fi; }
# Clique em pontos da tela (a janela fica encostada no canto, em posição conhecida).
clica() { osascript -l JavaScript -e "ObjC.import('CoreGraphics'); const p = {x: $1, y: $2}; for (const t of [5, 1, 2]) { \$.CGEventPost(0, \$.CGEventCreateMouseEvent(null, t, p, 0)); delay(.08) }" >/dev/null; }
FG_BIND=0.0.0.0 python3 - <<'P' &
import socket, sys, threading, time; sys.path.insert(0, "tests")
from phone import Phone, encode
p = Phone(encode(1280, 720, 30, mbps=8, src="testsrc2=s=1280x720:r=30"), 1280, 720, 30, port=47800)
u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); u.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); u.bind(("0.0.0.0", 47801))
while True:
    m, a = u.recvfrom(99)
    if m == b"FOTOGRAMA_DISCOVER": u.sendto(f"FOTOGRAMA_V1:47800:{p.fingerprint[:16]}:Celular de Teste".encode(), a)
P
celular=$!; sleep 4
open /Applications/Fotograma.app --env FOTOGRAMA_LOG=/tmp/app.log; sleep 8
foto aberto; clica 570 307; sleep 1 # "Permitir" da rede local
osascript -e 'tell application "System Events" to tell process "Fotograma" to set position of window 1 to {0, 25}'; sleep 1; foto autorizar
ver "celular pede autorização na janela" "grep -q '\"approve\"' /tmp/app.log"
# "Autorizar" é o último botão do aviso.
for x in 900 885 870; do grep -q '"connected"' /tmp/app.log || { clica $x 143; sleep 1; }; done; sleep 5; foto imagem
ver "conecta ao celular da rede" "grep -q '\"connected\"' /tmp/app.log"
ver "vídeo chega" "grep -q '\"stats\"' /tmp/app.log"
osascript -e 'quit app "Fotograma"'; sleep 3
ver "encerra pelo menu" "! pgrep -x fotograma >/dev/null"
grep -v '"stats"' /tmp/app.log | cut -c1-240 | head -30
kill $celular; exit $r
