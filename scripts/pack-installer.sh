#!/usr/bin/env bash
# Prepara o que o 6M-Setup.exe baixa: copia os binários para hosting/setup/ e gera hosting/setup-manifest.json
# (tamanho + SHA-256 de cada arquivo). Depois é só commitar e dar push (raw.githubusercontent.com serve).
# Uso: scripts/pack-installer.sh <pasta 6M-windows (vodka.exe, vodka-launcher.exe, sixm-play.exe, mods/)> <sixm-core.bin novo> [pasta do launcher, padrão build-mingw]
# Limite do GitHub: 100 MB por arquivo (o script recusa); acima de 50 MB o push só avisa.
set -euo pipefail
cd "$(dirname "$0")/.."
VODKA=${1:?pasta do VODKA do 6M (artifact 6M-windows)}
CORE=${2:?sixm-core.bin (ex.: core-v40.bin)}
LAUNCHER=${3:-build-mingw}
OUT=hosting/setup
BASE=https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/setup/
rm -rf "$OUT"; mkdir -p "$OUT/mods" "$OUT/6M-launcher"
cp "$VODKA"/vodka.exe "$VODKA"/vodka-launcher.exe "$VODKA"/sixm-play.exe "$OUT/"
for f in LICENSE-VODKA.txt LEIA-ME-6M.txt; do [[ -f $VODKA/$f ]] && cp "$VODKA/$f" "$OUT/"; done
cp "$VODKA"/mods/sixm_client.dll "$VODKA"/mods/sixm_voice.dll "$VODKA"/mods/sixm.ini "$OUT/mods/"
cp "$CORE" "$OUT/mods/sixm-core.bin"
cp "$LAUNCHER"/6M.exe "$OUT/6M-launcher/"
cp third_party/webview2/x64/WebView2Loader.dll "$OUT/6M-launcher/"
cp launcher.config.json "$OUT/6M-launcher/"
python3 -I - "$OUT" "$BASE" > hosting/setup-manifest.json <<'PY'
import hashlib, json, os, sys, time
root, base = sys.argv[1], sys.argv[2]
keep = {"mods/sixm.ini", "6M-launcher/launcher.config.json"}  # do jogador: nunca sobrescreve
files = []
for d, _, names in sorted(os.walk(root)):
    for n in sorted(names):
        p = os.path.join(d, n); rel = os.path.relpath(p, root).replace(os.sep, "/")
        size = os.path.getsize(p)
        if size >= 100 * 1024 * 1024: sys.exit(f"{rel} tem {size} bytes: passa do limite de 100 MB do GitHub (use Releases)")
        e = {"path": rel, "size": size, "sha256": hashlib.sha256(open(p, "rb").read()).hexdigest()}
        if rel in keep: e["keep"] = True
        files.append(e)
print(json.dumps({"version": time.strftime("%Y.%m.%d.%H%M"), "baseUrl": base, "launcher": "6M-launcher/6M.exe",
                  "gameExecutable": "game_scarlett_master.exe", "files": files}, indent=2))
PY
echo "ok: $(grep -c '"path"' hosting/setup-manifest.json) arquivos em $OUT, total $(du -sh "$OUT" | cut -f1)"
