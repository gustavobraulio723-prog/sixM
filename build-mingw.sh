#!/usr/bin/env bash
# Compila o launcher (e os testes) para Windows a partir do Linux, com MinGW-w64.
# Uso: ./build-mingw.sh [release|tests]
set -euo pipefail
cd "$(dirname "$0")"
CXX=x86_64-w64-mingw32-g++-posix
WINDRES=x86_64-w64-mingw32-windres
OUT=build-mingw
mkdir -p "$OUT/obj"
CXXFLAGS="${EXTRA:-} -std=c++20 -O2 -DNDEBUG -DUNICODE -D_UNICODE -D_WIN32_WINNT=0x0A00 -Ithird_party -Ithird_party/imgui -Ithird_party/imgui/backends -Isrc -ffunction-sections -fdata-sections"
LDFLAGS="-static -static-libgcc -static-libstdc++ -s -Wl,--gc-sections"
LIBS="-lwinhttp -lbcrypt -lws2_32 -lole32 -lshell32 -luuid -ladvapi32"

obj() { # compila se o .o estiver desatualizado
  local src=$1 o="$OUT/obj/$(echo "$1" | tr '/' '_').o"
  if [[ ! -f $o || $src -nt $o || src/core/launcher.h -nt $o ]]; then $CXX $CXXFLAGS -c "$src" -o "$o"; fi
  echo "$o"
}

CORE="$(obj src/core/common.cpp) $(obj src/core/net.cpp) $(obj src/core/launcher.cpp)"

if [[ "${1:-release}" == tests ]]; then
  $CXX $CXXFLAGS tests/tests.cpp $CORE -o "$OUT/tests.exe" $LDFLAGS $LIBS
  $CXX $CXXFLAGS tests/fakegame.cpp -o "$OUT/fakegame.exe" $LDFLAGS -mconsole -lshell32
  exit 0
fi

IMGUI=""
for f in third_party/imgui/imgui.cpp third_party/imgui/imgui_draw.cpp third_party/imgui/imgui_tables.cpp \
         third_party/imgui/imgui_widgets.cpp third_party/imgui/backends/imgui_impl_win32.cpp \
         third_party/imgui/backends/imgui_impl_dx11.cpp; do IMGUI="$IMGUI $(obj $f)"; done
APP=""
for f in src/main.cpp src/ui.cpp src/art.cpp src/platform.cpp; do APP="$APP $(obj $f)"; done
(cd res && $WINDRES app.rc -O coff -o "../$OUT/obj/app.res.o")
$CXX $APP $IMGUI $CORE "$OUT/obj/app.res.o" -o "$OUT/LeonidaVI-Online.exe" $LDFLAGS -mwindows -municode \
  $LIBS -ld3d11 -ldxgi -ld3dcompiler_47 -ldwmapi -lgdi32 -limm32 -luser32 -lshcore
ls -la "$OUT/LeonidaVI-Online.exe"
