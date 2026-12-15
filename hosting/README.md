# Arquivos que o launcher baixa

O launcher lê estes arquivos direto do GitHub (`raw.githubusercontent.com`), então não precisa de site próprio:

- `manifest.json`: o "cliente" que o launcher baixa e roda ao clicar em Conectar. Hoje é só o
  `cliente/sixm-play.exe`, que anota o servidor escolhido e abre o jogo pelo 6M (VODKA) já instalado
  em `%LOCALAPPDATA%\VODKA`.
- `gamecheck.json`: confere o `game_scarlett_master.exe` (versão 1.0.2.1, só tamanho e SHA-256 desse arquivo).

`multiplayer/build-windows.sh` atualiza `cliente/sixm-play.exe` e o `manifest.json` (com `tools/leonida_tools.py`).
Os endereços estão em `launcher.config.json` (`manifestUrl` e `game.checkUrl`).

## Auto-atualização do launcher (6M.exe)

O workflow "Instalador do 6M" (`.github/workflows/installer.yml`) gera, no artifact `6M-Setup`,
o instalador `6M-Setup-<versão>.exe`, o `6M.exe` e `launcher-update.json`. Para os jogadores receberem
um launcher novo: suba `kVersion` em `src/ui.cpp`, rode o workflow, copie `6M.exe` para `hosting/cliente/`
e cole o bloco `"launcher"` de `launcher-update.json` em `manifest.json` (`url` relativa ao `baseUrl`).
O launcher só troca o .exe se a versão for maior e o tamanho e o SHA-256 baterem.
