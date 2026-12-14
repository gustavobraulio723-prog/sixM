#!/usr/bin/env bash
# Compila o servidor dedicado (e os bots/testes) para Linux. Uso: ./build-linux.sh
set -euo pipefail
cd "$(dirname "$0")"
OUT=build-linux
mkdir -p "$OUT/obj/lua"
CXX="${CXX:-g++}"
FLAGS="-std=c++20 -O2 -DNDEBUG -Ithird_party -Ithird_party/lua -pthread -Wno-deprecated-declarations"
# Lua 5.4 compilado como C++ (erros viram exceções e não pulam destrutores)
LUA_OBJS=()
for f in third_party/lua/*.c; do
  o="$OUT/obj/lua/$(basename "${f%.c}").o"
  if [ ! -f "$o" ] || [ "$f" -nt "$o" ]; then $CXX -x c++ -O2 -DNDEBUG -DLUA_USE_POSIX -c "$f" -o "$o"; fi
  LUA_OBJS+=("$o")
done
NET="online/net/protocol.cpp online/net/socket.cpp online/net/client.cpp online/net/discord.cpp"
SCRIPT="online/script/runtime.cpp"
SERVER="online/server/server.cpp online/server/resources.cpp"
$CXX $FLAGS $NET $SCRIPT $SERVER online/server/main.cpp "${LUA_OBJS[@]}" -o "$OUT/leonida-server"
$CXX $FLAGS $NET online/sim/bots.cpp -o "$OUT/leonida-bots"
$CXX $FLAGS $NET $SCRIPT $SERVER online/tests/net_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/net_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/script/client_resources.cpp online/tests/script_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/script_tests"
# recursos de exemplo ao lado do servidor
rm -rf "$OUT/resources" && cp -r online/server/resources "$OUT/resources"
ls -la "$OUT"
