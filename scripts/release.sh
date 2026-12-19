#!/usr/bin/env bash
# Um comando = uma versão do multiSIX publicada (como o FiveM publica no canal).
#   scripts/release.sh [stable|beta] [--vodka PASTA] [--local-core] [--no-build]
# 1. compila: launcher 6M.exe, 6M-Setup.exe e sixm_voice.dll (build-mingw.sh); loader sixm_client.dll e sixm-play.exe (cargo zigbuild)
# 2. cliente do jogo sixm-core.bin: o compilado aqui (SIXM_BUILD_TAG). A lista assinada é a ÚNICA fonte da versão:
#    o 6M-Setup, a versão obrigatória dentro do jogo e o sixm-play seguem ela; o servidor exige o requiredClient dela.
#    --ci-core usa o do release core-latest antigo (não recomendado).
# 3. vodka.exe / vodka-launcher.exe: de --vodka PASTA (artifact 6M-windows) ou os que já estão em hosting/setup.
# 4. gera hosting/setup[-beta]/, hosting/setup-manifest[-beta].json + .sig (ECDSA P-256), hosting/manifest.json
#    e imprime o "requiredClient" para o server.json do dono do servidor.
# Chave privada: $SIXM_RELEASE_KEY (padrão /home/claude/.sixm-keys/release-p256.pem). Fica FORA do repositório.
# Depois: git add hosting && git commit && git push (raw.githubusercontent.com serve os arquivos).
set -euo pipefail
cd "$(dirname "$0")/.."
CHANNEL=stable; VODKA=""; LOCAL_CORE=1; BUILD=1
while [[ $# -gt 0 ]]; do
  case $1 in
    stable|beta) CHANNEL=$1 ;;
    --vodka) VODKA=$2; shift ;;
    --local-core) LOCAL_CORE=1 ;;
    --ci-core) LOCAL_CORE=0 ;;
    --no-build) BUILD=0 ;;
    *) echo "argumento desconhecido: $1"; exit 2 ;;
  esac
  shift
done
KEY=${SIXM_RELEASE_KEY:-/home/claude/.sixm-keys/release-p256.pem}
[[ -f $KEY ]] || { echo "falta a chave de assinatura $KEY"; exit 1; }
TAG=${SIXM_BUILD_TAG:-$(date -u +%Y%m%d-%H%M)}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/multiplayer/target}
SUF=$([[ $CHANNEL == stable ]] && echo "" || echo "-$CHANNEL")
OUT=hosting/setup$SUF
OLD=hosting/setup   # de onde vêm vodka*.exe se --vodka não for dado
BASE=https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/$OUT/
WIN=$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release

if [[ $BUILD == 1 ]]; then
  echo "== launcher, setup, voz (build-mingw.sh)"
  SIXM_BUILD_TAG=$TAG ./build-mingw.sh release >/tmp/sixm-release-mingw.log 2>&1 || { tail -30 /tmp/sixm-release-mingw.log; exit 1; }
  echo "== loader, play, cliente (cargo zigbuild, tag $TAG)"
  (cd multiplayer && SIXM_BUILD_TAG=$TAG cargo zigbuild --release -p sixm-client -p sixm-loader -p sixm-play -p sixm-nuicap --target x86_64-pc-windows-gnu)
fi

STAGE=$(mktemp -d); trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/mods" "$STAGE/6M-launcher"
SRC=${VODKA:-$OLD}
cp "$SRC/vodka.exe" "$SRC/vodka-launcher.exe" "$STAGE/"
# v167: os shaders de substituição do VODKA andam junto com o vodka.exe (o 0.8 confere o pacote; um vodka.exe novo
# com os shaders antigos dá "Fix needed" e imagem errada). Vêm do artifact (--vodka) ou do que já está publicado.
if [[ -d $SRC/shader-replace ]]; then cp -r "$SRC/shader-replace" "$STAGE/"; elif [[ -d $OLD/shader-replace ]]; then cp -r "$OLD/shader-replace" "$STAGE/"; fi
for f in LICENSE-VODKA.txt LEIA-ME-6M.txt; do [[ -f $SRC/$f ]] && cp "$SRC/$f" "$STAGE/" || { [[ -f $OLD/$f ]] && cp "$OLD/$f" "$STAGE/"; }; done
cp "$WIN/sixm-play.exe" "$STAGE/"
cp "$WIN/sixm_loader.dll" "$STAGE/mods/sixm_client.dll"
cp build-mingw/sixm_voice.dll "$STAGE/mods/"
cp build-mingw/multisix-nui.exe "$STAGE/mods/"                     # NUI em HTML (WebView2), entra na lista assinada
cp "$WIN/multisix_nuicap.dll" "$STAGE/mods/"                       # v140: captura WGC das páginas (sem ela: CapturePreview)
cp third_party/webview2/x64/WebView2Loader.dll "$STAGE/mods/"
cp hosting/setup/mods/sixm.ini "$STAGE/mods/sixm.ini"   # só configuração local do jogador (keep: nunca sobrescreve)
cp build-mingw/6M.exe "$STAGE/6M-launcher/"
cp third_party/webview2/x64/WebView2Loader.dll "$STAGE/6M-launcher/"
cp launcher.config.json "$STAGE/6M-launcher/"
cp -r build-mingw/ui "$STAGE/6M-launcher/ui"   # interface HTML do launcher (plus-a)
cp build-mingw/6M-Setup.exe "$STAGE/"
if [[ $LOCAL_CORE == 1 ]]; then
  cp "$WIN/sixm_client.dll" "$STAGE/mods/sixm-core.bin"
else
  echo "== sixm-core.bin do release core-latest"
  U=https://github.com/gustavobraulio723-prog/sixM/releases/download/core-latest
  curl -fsSL -m 60 "$U/core-update.json" -o "$STAGE/core-update.json"
  curl -fsSL -m 600 "$U/sixm-core.bin" -o "$STAGE/mods/sixm-core.bin"
  python3 -I - "$STAGE" <<'PY'
import hashlib, json, sys
d = sys.argv[1]; m = json.load(open(d + "/core-update.json")); b = open(d + "/mods/sixm-core.bin", "rb").read()
if len(b) != m["size"] or hashlib.sha256(b).hexdigest() != m["sha256"]: sys.exit("core-latest baixado não bate com o core-update.json")
print("core-latest build", m["build"])
PY
  rm "$STAGE/core-update.json"
fi

rm -rf "$OUT"; mkdir -p "$OUT"; cp -r "$STAGE"/. "$OUT/"
MAN=hosting/setup-manifest$SUF.json
python3 -I - "$OUT" "$BASE" "$CHANNEL" > "$MAN" <<'PY'
import hashlib, json, os, sys, time
root, base, channel = sys.argv[1:4]
keep = {"mods/sixm.ini", "6M-launcher/launcher.config.json"}  # do jogador: nunca sobrescreve
files = []
for d, _, names in sorted(os.walk(root)):
    for n in sorted(names):
        p = os.path.join(d, n); rel = os.path.relpath(p, root).replace(os.sep, "/")
        size = os.path.getsize(p)
        if size >= 100 * 1024 * 1024: sys.exit(f"{rel}: passa de 100 MB (limite do GitHub)")
        e = {"path": rel, "size": size, "sha256": hashlib.sha256(open(p, "rb").read()).hexdigest()}
        if rel in keep: e["keep"] = True
        files.append(e)
core = next(f for f in files if f["path"] == "mods/sixm-core.bin")
print(json.dumps({"manifestVersion": 2, "channel": channel, "version": time.strftime("%Y.%m.%d.%H%M", time.gmtime()),
                  "baseUrl": base, "launcher": "6M-launcher/6M.exe", "bootstrapper": "6M-Setup.exe",
                  "gameExecutable": "game_scarlett_master.exe", "clientBuild": core["sha256"][:12], "files": files}, indent=2))
PY
python3 -I - "$KEY" "$MAN" > "$MAN.sig" <<'PY'
import sys
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature
k = serialization.load_pem_private_key(open(sys.argv[1], "rb").read(), None)
r, s = decode_dss_signature(k.sign(open(sys.argv[2], "rb").read(), ec.ECDSA(hashes.SHA256())))
print("%064x%064x" % (r, s))
PY
# lista antiga do launcher (só sixm-play.exe), mantida para quem ainda usa hosting/manifest.json
if [[ $CHANNEL == stable ]]; then
  cp "$OUT/sixm-play.exe" hosting/cliente/sixm-play.exe
  python3 tools/leonida_tools.py manifest hosting/cliente https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/cliente/ "$(date -u +%Y.%m.%d.%H%M)" sixm-play.exe > hosting/manifest.json
  cp "$OUT/6M-Setup.exe" hosting/6M-Setup.exe
fi
CB=$(python3 -I -c "import json,sys;print(json.load(open(sys.argv[1]))['clientBuild'])" "$MAN")
echo "ok: canal $CHANNEL, $(grep -c '"path"' "$MAN") arquivos em $OUT ($(du -sh "$OUT" | cut -f1)), lista $MAN assinada"
# servidor de exemplo já sai exigindo esta versão (o dono não precisa fazer nada)
if [[ $CHANNEL == stable ]]; then
  for SJ in server-data/*/server.json; do # base-6m, base-rp e outras bases de exemplo
  python3 -I - "$SJ" "$CB" <<'PY'
import collections, json, sys
p, cb = sys.argv[1:3]
j = json.load(open(p, encoding="utf-8"), object_pairs_hook=collections.OrderedDict)
j["requiredClient"] = cb
open(p, "w", encoding="utf-8").write(json.dumps(j, indent=2, ensure_ascii=False) + "\n")
PY
  done
fi
echo "requiredClient = $CB (gravado em server-data/*/server.json no canal stable)"
