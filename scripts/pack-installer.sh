#!/usr/bin/env bash
# Substituido por scripts/release.sh (um comando: compila, monta hosting/setup, gera e assina a lista).
exec "$(dirname "$0")/release.sh" "$@"
