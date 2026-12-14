# Leonida VI Online — Launcher

Launcher e instalador (Windows) que baixa o jogo, mantém atualizado e abre o `.exe` já conectado ao servidor **online**.

> Projeto independente. Sem assets, marcas ou código de terceiros. Não afiliado a nenhuma empresa de jogos.

## O que ele faz

- **Download/instalação:** baixa os arquivos listados num `manifest.json`, com **resume** (pausa e continua de onde parou), **verificação SHA-256** de cada arquivo, retry automático e barra de progresso com velocidade e tempo restante.
- **Atualização e reparo:** compara versão e arquivos; só baixa o que falta ou está corrompido.
- **Launcher (modo online):** abre o `.exe` do jogo com os argumentos do servidor (`-online -connect host:porta -name Jogador`), depois de checar que tudo está instalado.
- **Status do servidor:** mostra online/offline e ping (TCP) a cada 15 s.
- **Segurança:** só HTTPS (HTTP só em localhost para teste), manifest validado, caminhos com `..` ou absolutos são rejeitados, sem shell ao abrir o jogo, janela com `contextIsolation` + CSP.

## Configuração

Edite `launcher.config.json` antes de gerar o instalador:

```json
{
  "name": "Leonida VI Online",
  "manifestUrl": "https://SEU-DOMINIO.com/leonida/manifest.json",
  "server": { "host": "127.0.0.1", "port": 30120 },
  "launchArgs": ["-online", "-connect", "{host}:{port}", "-name", "{player}"]
}
```

- `manifestUrl`: onde o launcher busca a lista de arquivos do jogo.
- `server`: host/porta do servidor online.
- `launchArgs`: argumentos passados ao `.exe` (`{host}`, `{port}` e `{player}` são substituídos). Ajuste para o que o seu jogo espera.

Sem recompilar, dá para sobrescrever em `%APPDATA%/leonida-vi-online-launcher/config.override.json` (mesmo formato, só as chaves que quiser mudar).

## Publicar uma versão do jogo

1. Coloque os arquivos do jogo numa pasta, incluindo o `.exe` principal.
2. Gere o manifest:

```bash
node tools/gen-manifest.js ./pasta-do-jogo https://SEU-DOMINIO.com/leonida/1.0.0/ 1.0.0 Leonida.exe > manifest.json
```

3. Hospede a pasta do jogo em `baseUrl` (qualquer servidor/CDN estático com HTTPS; para resume, que aceite `Range`) e o `manifest.json` em `manifestUrl`.

Formato do manifest:

```json
{
  "version": "1.0.0",
  "executable": "Leonida.exe",
  "baseUrl": "https://SEU-DOMINIO.com/leonida/1.0.0/",
  "files": [{ "path": "Leonida.exe", "size": 123, "sha256": "…" }]
}
```

## Gerar o instalador (.exe)

- **Automático:** crie uma tag `v0.1.0` (ou rode o workflow manualmente em *Actions*). O GitHub gera `Leonida-VI-Online-Setup-<versão>.exe` e anexa na Release.
- **Local (no Windows):** `npm install` e `npm run dist` (saída em `dist/`).

Para testar sem instalar: `npm install` e `npm start`.

## Testes

```bash
npm test
```

Cobrem instalação, resume, servidor que ignora `Range`, arquivo adulterado, path traversal, cancelamento, ping e abertura do exe com os argumentos online.
