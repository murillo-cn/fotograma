#!/bin/sh
# Gera engine/shaders/metal/*.metal a partir do pipeline.hlsl, a única fonte da imagem.
# Precisa de glslang-tools e spirv-cross. Rode depois de mexer no HLSL.
set -e
cd "$(dirname "$0")"
t=$(mktemp -d); trap 'rm -r "$t"' EXIT
for e in vs_main:vert ps_develop:frag ps_y:frag ps_uv:frag; do
  n=${e%%:*}
  glslangValidator -D -V -e "$n" --source-entrypoint "$n" -S "${e##*:}" -o "$t/$n.spv" pipeline.hlsl > /dev/null
  spirv-cross "$t/$n.spv" --msl --msl-version 20100 --msl-decoration-binding --output "metal/$n.metal"
done
