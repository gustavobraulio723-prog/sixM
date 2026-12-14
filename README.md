# Leonida VI Online — Launcher (C# / Windows)

Aplicativo para **ver servidores e entrar no modo online**. Ele só libera o jogo se o **GTA VI original estiver instalado no PC e com os arquivos íntegros**.

> Projeto independente, sem arquivos, assets ou marcas de terceiros. Não distribui o jogo original: cada jogador precisa ter a própria cópia.

## Como funciona (ordem de verificação)

1. **Localiza o GTA VI** no PC. Na **primeira vez** que o launcher abre (e o jogo não é achado sozinho), ele pergunta a pasta de instalação e guarda em `game.path` do `launcher.config.json`. Para mudar depois, edite `game.path` na config ou use o botão **Localizar**. A busca usa: `game.path`, Steam (inclui bibliotecas em outros discos), Epic, chaves de registro e pastas definidas na config. Se não achar, pede para o jogador apontar a pasta.
2. **Confere os arquivos** contra o `gamecheck.json`: existência e tamanho de todos os arquivos e **SHA-256** dos que tiverem hash. Se algo estiver ausente ou alterado, mostra quais e **bloqueia o online** (o reparo é feito na Steam/Epic/Rockstar, "verificar integridade").
3. **Instala/atualiza o cliente do Leonida Online** a partir do `manifest.json` (download com resume, SHA-256, retry).
4. **Navegador de servidores** (inspirado no FiveM, em tema neon "Vice City"): busca por nome/IP/tag, **favoritos** (★), ordenação por jogadores/ping/nome, filtros "ocultar offline/vazios", jogadores `48/64`, ping colorido, tags e painel de detalhes. **Duplo clique** ou Enter conecta; também há **conexão direta** por `IP:porta`. Status/ping atualizam a cada 15 s.
5. Antes de abrir, **reconfere** o jogo original (existência/tamanho) e o cliente. Abre o `.exe` do cliente com `-online -connect host:porta -name Jogador -gamepath <pasta do GTA VI>`.

Segurança: só HTTPS (HTTP só em localhost), caminhos com `..` ou absolutos são rejeitados, o jogo abre sem shell.

> O launcher **não injeta nada no jogo** e não altera arquivos do GTA VI. Quem conecta de fato ao servidor é o cliente (`executable` do manifest), que recebe os argumentos acima.

## Rodar

Baixe `LeonidaVI-Online.exe` (Releases ou *Actions → artifact*). É um arquivo único, **não precisa instalar o .NET**. Mantenha o `launcher.config.json` na mesma pasta do `.exe`.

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
    "registryKeys": [{ "hive": "HKLM", "key": "SOFTWARE\\...", "value": "InstallFolder" }]
  }
}
```

- `servers` / `serverListUrl`: lista fixa ou JSON `[ {name, host, port, description, tags, version, infoUrl} ]` hospedado em HTTPS.
- `infoUrl` (opcional, por servidor): endpoint que devolve `{"name","description","players","maxPlayers","tags":[],"version"}` (como o `info.json` do FiveM). O launcher o consulta a cada 15 s para mostrar jogadores e tags ao vivo.
- `game.path`: pasta do GTA VI. Vazio = detecta sozinho ou pergunta na primeira configuração. Se você editar aqui, vale este valor.
- `game.steamFolderName`: nome da pasta em `steamapps/common`. `game.epicDisplayName`: nome no Epic. `registryKeys`/`searchPaths`: Rockstar Launcher ou pastas extras.
- **Preencha esses campos com os valores reais do jogo.** Eu não os inventei: o layout de arquivos e os locais de instalação do GTA VI precisam ser confirmados na sua instalação.

## Preparar o lado do servidor

**1) gamecheck.json** — gerado a partir de uma instalação original e íntegra do jogo:

```bash
dotnet run --project tools/LeonidaTools -c Release -- gamecheck "D:\Jogos\GTA VI" 1.0 NOME_DO_EXE_DO_JOGO.exe --hash exe,dll > gamecheck.json
```

`--hash` escolhe as extensões que terão SHA-256 (padrão `exe,dll`); arquivos grandes ficam só com tamanho para a verificação ser rápida (`--max-hash-mb`). Atualize o arquivo a cada patch do jogo.

**2) manifest.json** — arquivos do cliente do Leonida Online:

```bash
dotnet run --project tools/LeonidaTools -c Release -- manifest ./cliente https://SEU-DOMINIO.com/leonida/cliente/ 1.0.0 LeonidaClient.exe > manifest.json
```

Hospede a pasta do cliente em `baseUrl` (HTTPS, com suporte a `Range` para resume).

## Compilar

```bash
dotnet publish launcher -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true -o out
```

Ou crie uma tag `v0.1.0` e o GitHub Actions gera o `.exe` na Release. Testes: `dotnet run --project tests -c Release`.
