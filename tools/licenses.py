#!/usr/bin/env python3
"""Gera THIRD_PARTY_LICENSES.txt com o texto da licença de tudo que vai dentro do instalador."""
import glob, json, os, subprocess
os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-gnu", "--manifest-path", "desktop/src-tauri/Cargo.toml"], capture_output=True, check=True).stdout)
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen, stack = set(), [meta["resolve"]["root"]]
while stack:  # só dependências que entram no programa, sem as de compilação e teste
    i = stack.pop()
    if i in seen: continue
    seen.add(i); stack += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
items = [(p["name"], p["version"], p["license"] or "ver texto", os.path.dirname(p["manifest_path"]), p["repository"] or "") for p in meta["packages"] if p["id"] in seen and p["source"]]
for d in ["desktop/node_modules/svelte"] + glob.glob("desktop/node_modules/@fontsource*/*"):
    j = json.load(open(d + "/package.json")); items.append((j["name"], j["version"], str(j.get("license")), d, ""))
texts = {}
for name, version, lic, folder, repo in sorted(items):
    body = "\n\n".join(open(f, errors="replace").read().strip() for f in sorted(glob.glob(folder + "/*")) if os.path.isfile(f) and os.path.basename(f).upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")))
    texts.setdefault(body or f"Licença {lic}. Texto no repositório: {repo}", []).append(f"{name} {version} ({lic})")
with open("THIRD_PARTY_LICENSES.txt", "w") as f:
    for body, names in sorted(texts.items(), key=lambda t: t[1]): f.write("=" * 78 + "\n" + "\n".join(names) + "\n" + "-" * 78 + "\n" + body + "\n\n")
print(len(items), "componentes;", sum(not t for t in texts), "sem texto;", sorted({i[2] for i in items}))
