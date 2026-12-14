# Leonida VI Online — Launcher (C++)

Launcher no estilo FiveM, com cores de Vice City, para **ver servidores e entrar no modo online**. Ele só libera o jogo se o **GTA VI original estiver instalado no PC e com os arquivos íntegros**.

> Projeto independente, sem arquivos, assets ou marcas de terceiros. Não distribui o jogo original: cada jogador precisa ter a própria cópia. O launcher não injeta nada no jogo e não altera arquivos do GTA VI.

![Início](docs/1-Inicio.png)
![Servidores](docs/2-Servidores.png)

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
  "launchArgs": ["-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}"],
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

**Linux → Windows (MinGW-w64):** `./build-mingw.sh` (gera `build-mingw/LeonidaVI-Online.exe`).

O GitHub Actions compila e roda os testes a cada push; com uma tag `v*` ele publica o `.exe` na Release.

## Estrutura

- `src/core/` — núcleo sem interface: download, hash, verificação, localização do jogo, config, ping e abertura do jogo.
- `src/ui.cpp`, `src/art.cpp` — telas, componentes e a arte de Vice City (tudo vetorial, sem imagens).
- `src/main.cpp` — janela Win32 sem borda, DirectX 11 e o loop que só desenha quando precisa.
- `tests/` — 13 testes do núcleo (`tests.exe <url> <pasta> <fakegame.exe>` com `tests/server.py`).
- `third_party/` — Dear ImGui 1.91.9 e nlohmann/json (MIT). Fonte Inter (OFL) embutida em `res/`.
