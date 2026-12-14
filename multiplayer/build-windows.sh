#!/bin/sh
# Builds the Windows files of the in-game client into bin/ (run from multiplayer/).
# Needs: rustup target x86_64-pc-windows-gnu, cargo-zigbuild, zig (pip install ziglang cargo-zigbuild).
set -e
SIXM_BUILD_TAG="${1:-$(date -u +%Y%m%d-%H%M)}" cargo zigbuild --release -p sixm-client -p sixm-loader -p sixm-play --target x86_64-pc-windows-gnu
out=target/x86_64-pc-windows-gnu/release
cp "$out/sixm_loader.dll" bin/sixm_client.dll   # what VODKA loads; stays loaded for the whole game session
cp "$out/sixm_client.dll" bin/sixm-core.bin     # the client itself; can be replaced while the game runs
cp "$out/sixm-ghost.exe" "$out/sixm-play.exe" bin/
echo "bin/ updated"
# What the launcher downloads on Connect (hosting/, served by raw.githubusercontent.com).
cp bin/sixm-play.exe ../hosting/cliente/sixm-play.exe
python3 ../tools/leonida_tools.py manifest ../hosting/cliente https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/cliente/ "$(date -u +%Y.%m.%d.%H%M)" sixm-play.exe > ../hosting/manifest.json
echo "hosting/ updated"
