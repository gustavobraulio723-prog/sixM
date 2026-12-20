#!/usr/bin/env bash
# Compila o launcher (e os testes) para Windows a partir do Linux, com MinGW-w64.
# Uso: ./build-mingw.sh [release|tests|setup]
set -euo pipefail
cd "$(dirname "$0")"
CXX=x86_64-w64-mingw32-g++-posix
WINDRES=x86_64-w64-mingw32-windres
OUT=build-mingw
mkdir -p "$OUT/obj"
CXXFLAGS="${EXTRA:-} -std=c++20 -O2 -DNDEBUG -DUNICODE -D_UNICODE -D_WIN32_WINNT=0x0A00 -Ithird_party -Ithird_party/lua -Ithird_party/sqlite -Ithird_party/webview2 -Ithird_party/miniaudio -Ithird_party/opus/include -Ithird_party/imgui -Ithird_party/imgui/backends -Isrc -ffunction-sections -fdata-sections -Wno-deprecated-declarations"
LDFLAGS="-static -static-libgcc -static-libstdc++ -s -Wl,--gc-sections"
LIBS="-lwinhttp -lbcrypt -lws2_32 -lole32 -lshell32 -luuid -ladvapi32"

obj() { # compila se o .o estiver desatualizado
  local src=$1 o="$OUT/obj/$(echo "$1" | tr '/' '_').o"
  if [[ ! -f $o || $src -nt $o || src/core/launcher.h -nt $o || src/core/i18n_table.inc -nt $o || online/net/client.h -nt $o || online/net/protocol.h -nt $o || online/voice/voice_codec.h -nt $o || online/script/runtime.h -nt $o || online/script/citizen_prelude.inc -nt $o || online/server/database.h -nt $o || online/server/server.h -nt $o || online/server/bots.h -nt $o || online/master/master.h -nt $o || online/net/socket.h -nt $o ]]; then $CXX $CXXFLAGS -c "$src" -o "$o"; fi
  echo "$o"
}

CORE="$(obj src/core/common.cpp) $(obj src/core/net.cpp) $(obj src/core/launcher.cpp) $(obj src/core/i18n.cpp)"

if [[ "${1:-release}" == tests ]]; then
  $CXX $CXXFLAGS tests/tests.cpp $CORE -o "$OUT/tests.exe" $LDFLAGS $LIBS
  $CXX $CXXFLAGS tests/fakegame.cpp -o "$OUT/fakegame.exe" $LDFLAGS -mconsole -lshell32
  exit 0
fi

build_setup() { # instalador pequeno que baixa tudo (hosting/setup-manifest.json)
  python3 scripts/gen-setup-ui.py "$OUT/setup-ui/setup.html"   # página única do instalador (embutida)
  (cd res && $WINDRES setup.rc -O coff -o "../$OUT/obj/setup.res.o")
  $CXX $CXXFLAGS src/setup/setup.cpp src/webui.cpp $CORE "$OUT/obj/setup.res.o" -o "$OUT/6M-Setup.exe" $LDFLAGS -mwindows -municode $LIBS -lcomctl32 -luser32 -lgdiplus -lshlwapi
}
if [[ "${1:-release}" == setup ]]; then build_setup; ls -la "$OUT/6M-Setup.exe"; exit 0; fi

IMGUI=""
for f in third_party/imgui/imgui.cpp third_party/imgui/imgui_draw.cpp third_party/imgui/imgui_tables.cpp \
         third_party/imgui/imgui_widgets.cpp third_party/imgui/backends/imgui_impl_win32.cpp \
         third_party/imgui/backends/imgui_impl_dx11.cpp; do IMGUI="$IMGUI $(obj $f)"; done
APP=""
for f in src/main.cpp src/ui.cpp src/art.cpp src/platform.cpp src/webui.cpp; do APP="$APP $(obj $f)"; done
(cd res && $WINDRES app.rc -O coff -o "../$OUT/obj/app.res.o")

# ---- online: servidor, bots, cliente de teste e testes da rede
NET=""
for f in online/net/protocol.cpp online/net/socket.cpp online/net/client.cpp online/net/discord.cpp; do NET="$NET $(obj $f)"; done
# Lua 5.4 compilado como C++ (erros de script viram exceções)
LUA=""
mkdir -p "$OUT/obj/lua"
for f in third_party/lua/*.c; do
  o="$OUT/obj/lua/$(basename "${f%.c}").o"
  if [[ ! -f $o || $f -nt $o ]]; then $CXX -x c++ -O2 -DNDEBUG -c "$f" -o "$o"; fi
  LUA="$LUA $o"
done
SCRIPT="$(obj online/script/runtime.cpp) $LUA"
# voz: Opus (C) + miniaudio (C)
CC=x86_64-w64-mingw32-gcc-posix
OPUS=""
mkdir -p "$OUT/obj/opus"
for f in third_party/opus/celt/*.c third_party/opus/silk/*.c third_party/opus/silk/float/*.c third_party/opus/src/*.c; do
  o="$OUT/obj/opus/$(echo "${f#third_party/opus/}" | tr '/' '_').o"
  if [[ ! -f $o || $f -nt $o ]]; then $CC -O2 -DNDEBUG -DOPUS_BUILD -DUSE_ALLOCA -Ithird_party/opus/include -Ithird_party/opus/celt -Ithird_party/opus/silk -Ithird_party/opus/silk/float -c "$f" -o "$o"; fi
  OPUS="$OPUS $o"
done
MA="$OUT/obj/miniaudio.o"
if [[ ! -f $MA || online/voice/miniaudio_impl.c -nt $MA ]]; then $CC -O2 -DNDEBUG -Ithird_party/miniaudio -c online/voice/miniaudio_impl.c -o "$MA"; fi
VOICEBASE="$(obj online/voice/voice_settings.cpp) $(obj online/voice/voice_audio.cpp) $MA"
VOICE="$VOICEBASE $(obj online/voice/voice_codec.cpp) $OPUS"
SQLITE_O="$OUT/obj/sqlite3-lim.o" # -lim: UPDATE/DELETE ... LIMIT do MySQL (nome novo para recompilar com a flag)
rm -f "$OUT/obj/sqlite3.o"
if [[ ! -f $SQLITE_O || third_party/sqlite/sqlite3.c -nt $SQLITE_O ]]; then $CC -O2 -DNDEBUG -DSQLITE_ENABLE_MATH_FUNCTIONS -DSQLITE_ENABLE_UPDATE_DELETE_LIMIT -DSQLITE_OMIT_LOAD_EXTENSION -DSQLITE_THREADSAFE=1 -c third_party/sqlite/sqlite3.c -o "$SQLITE_O"; fi
SRV="$(obj online/server/server.cpp) $(obj online/server/resources.cpp) $(obj online/server/platform.cpp) $(obj online/server/accounts.cpp) $(obj online/server/admin.cpp) $(obj online/server/combat.cpp) $(obj online/server/database.cpp) $(obj online/server/bots.cpp) $SQLITE_O $SCRIPT"
CRES="$(obj online/script/client_resources.cpp)"
$CXX $(obj online/server/main.cpp) $SRV $NET -o "$OUT/leonida-server.exe" $LDFLAGS -mconsole -lws2_32 -lwinhttp
$CXX $(obj online/sim/bots.cpp) $NET -o "$OUT/leonida-bots.exe" $LDFLAGS -mconsole -lws2_32
MASTER="$(obj online/master/master.cpp)"
$CXX $(obj online/master/main.cpp) $MASTER $NET -o "$OUT/leonida-master.exe" $LDFLAGS -mconsole -lws2_32
# chat por cima do jogo
(cd res && $WINDRES chat.rc -O coff -o "../$OUT/obj/chat.res.o")
$CXX $CXXFLAGS online/chat/overlay_win.cpp "$OUT/obj/chat.res.o" -o "$OUT/6M-chat.exe" $LDFLAGS -mwindows -municode -lgdi32 -luser32 -lshell32
$CXX $CXXFLAGS online/tests/chat_tests.cpp -o "$OUT/chat_tests.exe" $LDFLAGS -mconsole
$CXX $CXXFLAGS online/tests/onesync_tests.cpp $(obj online/net/protocol.cpp) -o "$OUT/onesync_tests.exe" $LDFLAGS -mconsole
$CXX $(obj online/tests/net_tests.cpp) $SRV $MASTER $NET -o "$OUT/net_tests.exe" $LDFLAGS -mconsole -lws2_32 -lwinhttp
$CXX $(obj online/tests/authority_tests.cpp) $SRV $NET -o "$OUT/authority_tests.exe" $LDFLAGS -mconsole -lws2_32 -lwinhttp
$CXX $(obj online/tests/script_tests.cpp) $SRV $CRES $NET -o "$OUT/script_tests.exe" $LDFLAGS -mconsole -lws2_32 -lwinhttp
$CXX $(obj online/tests/database_tests.cpp) $(obj online/server/database.cpp) $SQLITE_O -o "$OUT/database_tests.exe" $LDFLAGS -mconsole
$CXX $(obj online/tests/voice_tests.cpp) $SRV $NET $VOICE -o "$OUT/voice_tests.exe" $LDFLAGS -mconsole -lws2_32 -lwinhttp -lole32
rm -rf "$OUT/resources" && cp -r online/server/resources "$OUT/resources"
# voz do cliente do jogo (o cliente Rust carrega da pasta mods)
$CXX $CXXFLAGS -shared online/voice/voice_dll.cpp $VOICE -o "$OUT/sixm_voice.dll" $LDFLAGS -lole32
$CXX $(obj online/sim/viewer.cpp) $(obj online/sim/nui_win.cpp) $(obj src/art.cpp) $IMGUI $NET $CRES $SCRIPT $VOICE "$OUT/obj/app.res.o" -o "$OUT/LeonidaClient.exe" $LDFLAGS -mwindows -municode \
  -ldcomp -lole32 -luuid -lws2_32 -ld3d11 -ldxgi -ld3dcompiler_47 -lgdi32 -limm32 -luser32 -lshell32 -ldwmapi -lwindowscodecs
$CXX $APP $IMGUI $CORE $(obj online/net/discord.cpp) $VOICEBASE "$OUT/obj/app.res.o" -o "$OUT/6M.exe" $LDFLAGS -mwindows -municode \
  $LIBS -ld3d11 -ldxgi -ld3dcompiler_47 -ldwmapi -lgdi32 -limm32 -luser32 -lshcore -lwindowscodecs -lwinmm
cp third_party/webview2/x64/WebView2Loader.dll "$OUT/"
# interface HTML do launcher (visual plus-a): <pasta do 6M.exe>\ui
rm -rf "$OUT/ui" && cp -r res/launcher-ui "$OUT/ui" && cp -r design/plus-a "$OUT/ui/plus-a" && rm -f "$OUT/ui/mock.js"
# NUI em HTML dentro do jogo (subprocesso, como o CEF do FiveM): o cliente do jogo abre da pasta mods
$CXX $(obj online/nui/nui_host.cpp) $(obj online/sim/nui_win.cpp) -o "$OUT/multisix-nui.exe" $LDFLAGS -mwindows -municode \
  -ldcomp -lole32 -luuid -luser32 -lshcore -lwindowscodecs -lgdi32 -lwinmm
build_setup
ls -la "$OUT"/*.exe
