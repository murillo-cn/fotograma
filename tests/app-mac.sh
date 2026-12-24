#!/bin/bash
# App instalado no macOS com celular simulado: descoberta na rede, autorização pela janela e imagem.
cd "$(dirname "$0")/.."; r=0
foto() { screencapture -x -t jpg /tmp/t.jpg; sips -Z 1400 -s formatOptions 60 /tmp/t.jpg --out /tmp/t2.jpg >/dev/null; echo "FOTO $1 $(base64 < /tmp/t2.jpg | tr -d '\n')"; }
ver() { if eval "$2"; then echo "ok   $1"; else echo "FALHA $1"; r=1; fi; }
clica() { perl -e 'alarm 40; exec @ARGV' osascript -e "tell application \"System Events\" to tell process \"$1\"
  repeat with e in (entire contents of window 1)
    try
      if role of e is \"AXButton\" and ((name of e as text) is \"$2\" or (description of e as text) is \"$2\" or (title of e as text) is \"$2\") then
        perform action \"AXPress\" of e
        return \"clicado: $2\"
      end if
    end try
  end repeat
  return \"não achei: $2\"
end tell"; }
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
clica UserNotificationCenter Allow; sleep 6; foto aberto
clica Fotograma Autorizar; sleep 6; foto imagem
clica Fotograma Conexões; sleep 2; foto conexoes
ver "conecta ao celular da rede" "grep -q '\"connected\"' /tmp/app.log"
ver "vídeo chega" "grep -q '\"stats\"' /tmp/app.log"
osascript -e 'quit app "Fotograma"'; sleep 3
ver "encerra pelo menu" "! pgrep -x fotograma >/dev/null"
grep -v '"stats"' /tmp/app.log | cut -c1-240 | head -30
kill $celular; exit $r
