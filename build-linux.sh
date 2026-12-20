#!/usr/bin/env bash
# Compila o servidor dedicado (e os bots/testes) para Linux. Uso: ./build-linux.sh
set -euo pipefail
cd "$(dirname "$0")"
OUT=build-linux
mkdir -p "$OUT/obj/lua"
CXX="${CXX:-g++}"
FLAGS="-std=c++20 -O2 -DNDEBUG -Ithird_party -Ithird_party/lua -Ithird_party/opus/include -pthread -Wno-deprecated-declarations"
# Lua 5.4 compilado como C++ (erros viram exceções e não pulam destrutores)
LUA_OBJS=()
for f in third_party/lua/*.c; do
  o="$OUT/obj/lua/$(basename "${f%.c}").o"
  if [ ! -f "$o" ] || [ "$f" -nt "$o" ]; then $CXX -x c++ -O2 -DNDEBUG -DLUA_USE_POSIX -c "$f" -o "$o"; fi
  LUA_OBJS+=("$o")
done
# Opus (C) para o chat de voz
mkdir -p "$OUT/obj/opus"
OPUS_OBJS=()
for f in third_party/opus/celt/*.c third_party/opus/silk/*.c third_party/opus/silk/float/*.c third_party/opus/src/*.c; do
  o="$OUT/obj/opus/$(echo "${f#third_party/opus/}" | tr '/' '_').o"
  if [ ! -f "$o" ] || [ "$f" -nt "$o" ]; then ${CC:-gcc} -O2 -DNDEBUG -DOPUS_BUILD -DUSE_ALLOCA -Ithird_party/opus/include -Ithird_party/opus/celt -Ithird_party/opus/silk -Ithird_party/opus/silk/float -c "$f" -o "$o"; fi
  OPUS_OBJS+=("$o")
done
# SQLite (C) para o banco embutido do servidor
SQLITE_O="$OUT/obj/sqlite3-lim.o" # -lim: UPDATE/DELETE ... LIMIT (nome novo para recompilar com a flag)
rm -f "$OUT/obj/sqlite3.o"
if [ ! -f "$SQLITE_O" ] || [ third_party/sqlite/sqlite3.c -nt "$SQLITE_O" ]; then ${CC:-gcc} -O2 -DNDEBUG -DSQLITE_ENABLE_MATH_FUNCTIONS -DSQLITE_ENABLE_UPDATE_DELETE_LIMIT -DSQLITE_OMIT_LOAD_EXTENSION -DSQLITE_THREADSAFE=1 -c third_party/sqlite/sqlite3.c -o "$SQLITE_O"; fi
NET="online/net/protocol.cpp online/net/socket.cpp online/net/client.cpp online/net/discord.cpp"
SCRIPT="online/script/runtime.cpp"
SERVER="online/server/server.cpp online/server/resources.cpp online/server/platform.cpp online/server/accounts.cpp online/server/admin.cpp online/server/combat.cpp online/server/database.cpp online/server/bots.cpp"
MASTER="online/master/master.cpp"
$CXX $FLAGS -Ithird_party/sqlite $NET $SCRIPT $SERVER online/server/main.cpp "${LUA_OBJS[@]}" "$SQLITE_O" -ldl -o "$OUT/leonida-server"
$CXX $FLAGS $NET $MASTER online/master/main.cpp -o "$OUT/leonida-master"
$CXX $FLAGS $NET online/sim/bots.cpp -o "$OUT/leonida-bots"
$CXX $FLAGS $NET $SCRIPT $SERVER $MASTER online/tests/net_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/net_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/script/client_resources.cpp online/tests/script_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/script_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/voice/voice_settings.cpp online/voice/voice_codec.cpp online/tests/voice_tests.cpp "${LUA_OBJS[@]}" "${OPUS_OBJS[@]}" -o "$OUT/voice_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/tests/base6m_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/base6m_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/tests/baserp_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/baserp_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/tests/platform_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/platform_tests"
$CXX $FLAGS online/tests/chat_tests.cpp -o "$OUT/chat_tests"
$CXX $FLAGS online/tests/onesync_tests.cpp online/net/protocol.cpp -o "$OUT/onesync_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/tests/authority_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/authority_tests"
$CXX $FLAGS $NET $SCRIPT $SERVER online/tests/bots_tests.cpp "${LUA_OBJS[@]}" -o "$OUT/bots_tests"
# recursos de exemplo ao lado do servidor
rm -rf "$OUT/resources" && cp -r online/server/resources "$OUT/resources"
ls -la "$OUT"
