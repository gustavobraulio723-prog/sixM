# Leonida VI Online — Launcher (C++)

Launcher no estilo FiveM, com cores de Vice City, para **ver servidores e entrar no modo online**. Ele só libera o jogo se o **GTA VI original estiver instalado no PC e com os arquivos íntegros**.

> Projeto independente, sem arquivos, assets ou marcas de terceiros. Não distribui o jogo original: cada jogador precisa ter a própria cópia. O launcher não injeta nada no jogo e não altera arquivos do GTA VI.

![Início](docs/1-Inicio.png)
![Servidores ao vivo](docs/7-Servidores_ao_vivo.png)

**Como abrir um servidor e entrar para jogar: [docs/TUTORIAL.md](docs/TUTORIAL.md).**
**Scripts Lua, comandos, mapas e props (estilo FiveM): [docs/SCRIPTS.md](docs/SCRIPTS.md).**

## Online (servidor + sincronização)

- `leonida-server` (Windows e Linux): servidor dedicado com sincronização no estilo do OneSync: autoritativo, 30 ticks/s, culling por raio (424 m), snapshots delta, chat, anti-teleporte, `status`/`say`/`kick` no console e `/info.json` e `/players.json` para o launcher.
- Biblioteca do cliente com interpolação e o `IGameAdapter`, o ponto de integração com o jogo.
- `LeonidaClient.exe`: cliente **de teste** (mapa 2D, sem o jogo) que o launcher abre já conectado. `leonida-bots`: jogadores falsos para teste de carga.
- **Recursos estilo FiveM**: pastas com `fxmanifest.lua` em `resources/`, scripts Lua 5.4 no servidor e no cliente (`RegisterCommand`, eventos, `TriggerClientEvent`/`TriggerServerEvent`, `Citizen.CreateThread`/`Wait`), `CreateVehicle`/`CreateObject`/`CreatePed` sincronizados por proximidade, mapas em JSON com props/veículos/spawnpoints, `stream/` e `files` baixados pelos jogadores com SHA-256, `ensure/start/stop/restart/refresh` no console. Exemplos em `online/server/resources/[exemplos]` ([docs/SCRIPTS.md](docs/SCRIPTS.md)).
- **NUI (HTML/CSS/JS)** como no FiveM: `ui_page`, `SendNUIMessage`, `RegisterNUICallback`, `SetNuiFocus`, `fetch`/`$.post` para `https://<recurso>/...`, via WebView2 com fundo transparente (exemplo `garagem-nui`).
- **Chat de voz 3D** (proximidade, estilo pma-voice): Opus, alcance sussurrar/normal/gritar, esquerda/direita e volume pela distância, o servidor só repassa para quem está perto; configuração no launcher (push-to-talk ou automático, teclas, microfone/saída, volumes, sensibilidade com medidor, mutar/ensurdecer, teste do microfone).
- **Console F8** no launcher e no cliente: `connect ip:porta`, `disconnect`, `name`, `quit` e os comandos dos scripts.
- **Presença no Discord** (como o FiveM): "Jogando Leonida VI Online" com servidor, jogadores (ex.: 15 de 64), tempo e botões para o Discord/site do servidor; no launcher, "Escolhendo servidor". Configure `discord.applicationId` no `launcher.config.json` ([tutorial, 2.5](docs/TUTORIAL.md)); logo pronto em `res/discord-logo.png`.
- Detalhes do protocolo em [online/README.md](online/README.md). A parte de dentro do GTA VI não está incluída.

![Cliente de teste](docs/6-Cliente_de_teste.png)

## O que tem

- **Início**: banner, "Jogar agora" no último servidor, status do GTA VI, do cliente e dos servidores, e servidores em destaque.
- **Servidores**: abas Todos / Favoritos / Recentes, busca por nome, IP ou #tag, filtros (ocultar offline/vazios), ordenação, jogadores com barra de lotação, ping com sinal, painel de detalhes e **Conectar**. Duplo clique também conecta. Há conexão direta por `IP:porta`.
- **Primeira configuração**: se o GTA VI não for achado sozinho (Steam, Epic, registro ou pastas da config), o launcher pergunta a pasta e grava em `game.path` do `launcher.config.json`. Para mudar depois: Configurações → Localizar, ou edite `game.path`.
- **Verificação do GTA VI**: confere existência, tamanho e SHA-256 contra o `gamecheck.json`. Com problema, mostra quais arquivos e bloqueia o online. A conferência completa só roda de novo se a pasta mudar ou se você clicar em Verificar; antes de abrir o jogo há uma conferência rápida.
- **Cliente online**: download com retomada (Range), SHA-256 por arquivo, 3 tentativas, progresso com velocidade e tempo restante.
- **Abrir o jogo**: `CreateProcess` sem shell, com `-online -connect host:porta -name Jogador -gamepath <pasta do GTA VI>` (configurável).

## Desempenho

- `.exe` único de ~2,6 MB, sem instalar nada (DirectX 11 já vem no Windows 10/11).
- Só desenha a tela quando algo muda: parado, o uso de CPU fica praticamente em zero.
- Rede, hash e ping rodam em threads separadas; a interface nunca trava.
- APIs nativas do Windows: WinHTTP (HTTPS), CNG/BCrypt (SHA-256), Winsock (ping), DWM (janela sem borda com sombra).

## Configuração (`launcher.config.json`, ao lado do .exe)

```json
{
  "name": "Leonida VI Online",
  "manifestUrl": "https://SEU-DOMINIO.com/leonida/manifest.json",
  "serverListUrl": "",
  "servers": [{ "name": "Leonida Online #1", "host": "127.0.0.1", "port": 30120 }],
  "launchArgs": ["-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}", "-password", "{password}", "-charname", "{charactername}"],
  "game": {
    "name": "Grand Theft Auto VI",
    "path": "",
    "checkUrl": "https://SEU-DOMINIO.com/leonida/gamecheck.json",
    "steamFolderName": "",
    "epicDisplayName": "",
    "searchPaths": [],
    "registryKeys": []
  }
}
```

- `servers` ou `serverListUrl` (JSON em HTTPS): `[{ "name", "host", "port", "description", "tags", "version", "infoUrl" }]`.
- `infoUrl` (opcional): devolve `{"name","description","players","maxPlayers","tags":[],"version"}`, como o `info.json` do FiveM. É consultado a cada 15 s.
- `loadingScreen` (opcional, no `info.json` ou na entrada do servidor na lista): tela de carregamento do servidor, como a loadscreen do FiveM. Um objeto `{"image":"https://.../fundo.jpg","title":"Nome","text":"Mensagem","color":"#33ccff","rules":["Regra 1","Regra 2"],"music":"https://.../musica.mp3"}` ou uma URL HTTPS que devolve esse objeto. Todos os campos são opcionais; o que faltar (ou for inválido) usa o visual padrão. Limites: imagem PNG/JPEG até 8 MB e 4096 px de lado; música MP3/WAV até 12 MB; título 80 letras, texto 1200, até 12 regras de 200 letras; cor só no formato `#rrggbb`. Os arquivos ficam em cache em `%APPDATA%\LeonidaVIOnline\cache\loading` (renova depois de 1 dia, apaga depois de 30).
  - No servidor, basta pôr `"loadingScreen": { ... }` (ou a URL) no `server.json`: ele vai no `info.json`.
- `launchArgs`: argumentos para o cliente do jogo. Além de `{host}`, `{port}`, `{player}` e `{gamepath}`, aceita
  `{license}` (licença deste PC, criada pelo launcher em `%APPDATA%\LeonidaVIOnline\license.key`; é segredo),
  `{password}` (senha do servidor, perguntada quando o `info.json` diz `"password": true`; não é gravada),
  `{character}` e `{charactername}` (personagem escolhido na aba Personagens). Se um desses ficar vazio, o
  argumento some junto com a opção antes dele. Exemplo: `"-license", "{license}", "-password", "{password}"`.
  O padrão já manda `-password {password}` e `-charname {charactername}` (o `sixm-play.exe` v27 aceita os quatro;
  versões antigas recusam argumentos que não conhecem). A licença não precisa ir no argumento: o cliente do jogo e o
  `LeonidaClient.exe` leem o `license.key` sozinhos. No F8 do cliente de teste: `connect ip:porta senha`.
- `game.path`: pasta do GTA VI. Vazio = detecta sozinho ou pergunta na primeira abertura.
- `steamFolderName`, `epicDisplayName`, `registryKeys` e `searchPaths`: onde procurar o jogo. **Preencha com os valores reais**; não inventei nomes de pasta nem de arquivos do GTA VI.
- Só HTTPS (HTTP apenas em `localhost`, para testes).

## Lado do servidor

**gamecheck.json** (gerado a partir de uma instalação original e íntegra do jogo):

```json
{ "gameVersion": "1.0", "executable": "NOME_DO_EXE.exe",
  "files": [{ "path": "NOME_DO_EXE.exe", "size": 123, "sha256": "…" }, { "path": "x64/arquivo.rpf", "size": 456 }] }
```

Arquivos sem `sha256` são conferidos só por existência e tamanho (mais rápido para arquivos enormes).

**manifest.json** (cliente do Leonida Online):

```json
{ "version": "1.0.0", "executable": "LeonidaClient.exe", "baseUrl": "https://SEU-DOMINIO.com/leonida/cliente/1.0.0/",
  "files": [{ "path": "LeonidaClient.exe", "size": 123, "sha256": "…" }] }
```

Hospede os arquivos em `baseUrl` (HTTPS, com suporte a `Range` para retomar downloads).

## Compilar

**Windows (Visual Studio 2022):**

```bat
cmake -B build -A x64
cmake --build build --config Release
```

**Linux → Windows (MinGW-w64):** `./build-mingw.sh` (gera launcher, cliente de teste, servidor e bots em `build-mingw/`).

**Servidor para Linux:** `./build-linux.sh` (ou CMake: `cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build`).

O GitHub Actions compila Windows e Linux e roda todos os testes a cada push (arquivos em Actions → Artifacts); com uma tag `v*` ele publica tudo na Release.

## Multiplayer (pasta `multiplayer/`)

O servidor e o cliente que entra no jogo ficam em `multiplayer/` (Rust). Detalhes técnicos em [`multiplayer/README.md`](multiplayer/README.md) e o estado atual em [`multiplayer/HANDOFF.md`](multiplayer/HANDOFF.md).

- **`multiplayer/bin/sixm-server.exe`** — servidor. Escuta em UDP **30120** (jogo) e TCP **30120** (ping do launcher e `http://IP:30120/info.json` com nome, jogadores e lotação). Configuração opcional em `sixm-server.ini` ao lado do `.exe`.
- **`multiplayer/bin/sixm_client.dll`** — cliente. Vai na pasta `mods` do VODKA junto com o `sixm.ini` (endereço do servidor e nome do jogador). Hoje ele lê a posição do jogador, envia ao servidor e, de forma experimental, mostra outro jogador movendo um personagem do próprio jogo.
- Testado só no GTA VI 1.0.2.1 (Xbox Series) rodando pelo VODKA. O cliente confere a build antes de fazer qualquer coisa.

**Como o launcher e o servidor conversam hoje:** o navegador de servidores já enxerga o `sixm-server.exe` (ping e `infoUrl`). **Ainda falta** o botão Conectar abrir o jogo já no servidor escolhido: hoje o endereço é lido do `sixm.ini`, não dos argumentos `-connect`.

Compilar e testar o multiplayer:

```
cd multiplayer
cargo test --release
cargo zigbuild --release -p sixm-client -p sixm-server --target x86_64-pc-windows-gnu
```

## Estrutura

- `src/core/` — núcleo sem interface: download, hash, verificação, localização do jogo, config, ping e abertura do jogo.
- `src/ui.cpp`, `src/art.cpp` — telas, componentes e a arte de Vice City (tudo vetorial, sem imagens).
- `src/main.cpp` — janela Win32 sem borda, DirectX 11 e o loop que só desenha quando precisa.
- `online/` — rede, servidor, cliente de teste, bots e testes da rede (`net_tests`).
- `tools/leonida_tools.py` — gera `gamecheck.json` e `manifest.json`.
- `tests/` — 13 testes do núcleo do launcher (`tests.exe <url> <pasta> <fakegame.exe>` com `tests/server.py`).
- `multiplayer/` — servidor, protocolo e cliente do jogo (Rust). Binários prontos em `multiplayer/bin/`.
- `third_party/` — Dear ImGui 1.91.9 e nlohmann/json (MIT). Fonte Inter (OFL) embutida em `res/`.
