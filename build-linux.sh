#!/usr/bin/env bash
# Compila o servidor dedicado (e os bots/testes) para Linux. Uso: ./build-linux.sh
set -euo pipefail
cd "$(dirname "$0")"
OUT=build-linux
mkdir -p "$OUT"
CXX="${CXX:-g++}"
FLAGS="-std=c++20 -O2 -DNDEBUG -Ithird_party -pthread"
NET="online/net/protocol.cpp online/net/socket.cpp online/net/client.cpp online/net/discord.cpp"
$CXX $FLAGS $NET online/server/server.cpp online/server/main.cpp -o "$OUT/leonida-server"
$CXX $FLAGS $NET online/sim/bots.cpp -o "$OUT/leonida-bots"
$CXX $FLAGS $NET online/server/server.cpp online/tests/net_tests.cpp -o "$OUT/net_tests"
ls -la "$OUT"
