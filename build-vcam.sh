#!/bin/sh
# Compila a webcam virtual (64 e 32 bits) com MinGW-w64, no Linux ou no MSYS2.
set -e
cd "$(dirname "$0")/vcam"; mkdir -p out
for a in x86_64:64 i686:32; do
  ${a%:*}-w64-mingw32-g++ -shared -static -s -O2 -Wall -Wno-unused-function -DUNICODE -D_UNICODE FotogramaCam.cpp FotogramaCam.def \
    -o out/FotogramaCam${a#*:}.dll -lole32 -loleaut32 -luuid -lstrmiids -ladvapi32 -luser32 -lgdi32
done
ls -l out
