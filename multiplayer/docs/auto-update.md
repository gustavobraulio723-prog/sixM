# Auto-update do cliente (`auto_update`)

Objetivo: depois de um push no GitHub, o cliente do jogo (`sixm-core.bin`) se atualiza sozinho no PC, sem baixar exe novo.
Estado 2026-12-16: código compilado e testado em isolado (Linux); **nada rodou no Windows ainda**.
O código agora fica na biblioteca compartilhada `crates/update` (`sixm-update`), usada pelo cliente (`pub use sixm_update as atualizar`) e pelo `sixm-play`.

## O caminho
1. Push em `main` mexendo em `multiplayer/crates/**`, `Cargo.toml`/`Cargo.lock` -> o workflow `.github/workflows/core.yml`
   roda os testes do cliente, compila (mesmo comando do `build-windows.sh`) e publica no release **`core-latest`**
   dois arquivos: `sixm-core.bin` e `core-update.json` (`scripts/core-manifest.py`: build, size, sha256, arquivo).
   O build vira `AAAAMMDD-HHMM-<commit>` e aparece na primeira linha do `sixm-client.log`.
2. No PC, com `auto_update` ligado, o cliente lê o `core-update.json` 20 s depois de abrir e depois a cada
   `auto_update_intervalo` segundos (padrão 300, entre 60 e 3600). Se o SHA-256 do `mods\sixm-core.bin` for outro:
   baixa para `sixm-core.novo`, confere tamanho, SHA-256, cabeçalho PE x64 e o export `sixm_run`, guarda o antigo em
   `sixm-core.anterior.bin` e troca o arquivo.
3. `auto_update = 1`: só troca o arquivo (vale na próxima abertura do jogo ou no próximo `N reload`).
   `auto_update = 2`: depois de trocar, recarrega sozinho (o jogo continua aberto, como o `N reload`).

## Ligar (uma vez)
No `%LOCALAPPDATA%\VODKA\mods\sixm.ini` (desligado por padrão, como toda coisa nova):
```
auto_update = 2
auto_update_intervalo = 300
```
O primeiro `sixm-core.bin` com esse código precisa chegar ao PC de outro jeito (ele não pode se baixar antes de existir):
baixe `sixm-core.bin` do release `core-latest` e ponha em `%LOCALAPPDATA%\VODKA\mods\` (ou `N reload` depois de copiar). Daí em diante é sozinho.

## Segurança contra build ruim
- Download cortado, adulterado ou que não é o cliente: recusado, o arquivo atual fica como está (testado).
- O arquivo novo só é "confirmado" depois de 30 s rodando. Se o jogo cair antes disso, na próxima abertura o cliente devolve
  `sixm-core.anterior.bin`, anota o SHA-256 em `sixm-update.json` (`ruim`) e não tenta esse de novo.
  NÃO cobre um cliente novo que cai antes de chegar a esse código: aí copie `sixm-core.anterior.bin` por cima de `sixm-core.bin` à mão.
- Fechar o jogo nos primeiros 30 s depois de uma atualização conta como queda: volta ao anterior até sair um build diferente.
- Quem pode publicar no release `core-latest` decide o que roda no jogo (mesma confiança do auto-update do launcher).

## O que NÃO é atualizado por aqui
- `sixm_client.dll` (o loader; fica carregado a sessão toda), `vodka*.exe`, `sixm-play.exe`, `6M.exe`: continuam pelos caminhos de antes
  (`hosting/manifest.json`, `6M-Setup.exe`). O cliente do jogo é a parte que muda a cada rodada.
- Se um build novo precisar de loader novo, tem que subir o loader pelo instalador.

## Limites conhecidos
- Rede por WinHTTP (HTTPS, segue redirecionamento do GitHub): compilada, NÃO executada no Windows.
- O workflow nunca rodou: a primeira execução (Actions) é o teste dele. Se falhar, o log do job diz o passo.
- `GITHUB_TOKEN` precisa poder escrever releases (o `permissions: contents: write` do workflow pede isso; se a organização travar, ajustar em
  Settings -> Actions -> General -> Workflow permissions).
- Teste local sem Windows: `cargo test --release -p sixm-update` (18 testes: manifesto, estado, download falso, troca, reversão, versão obrigatória).

## Versão obrigatória (`versao_obrigatoria`, padrão **LIGADA**) — bloqueio total
Pedido do dono (16/12): "não deixar jogar com versão diferente; se não conseguir baixar, não entra em nada". É a única chave nova
que nasce LIGADA (as outras ficam desligadas); desliga com `versao_obrigatoria = 0` no `sixm.ini`.

Regra: só roda quem tem o `sixm-core.bin` com o MESMO SHA-256 do `core-update.json` do release `core-latest`.
- **Dentro do jogo** (`win.rs::portao_versao`, é a PRIMEIRA coisa de `run()`, antes de procurar o jogo, de ler config de rede ou
  de instalar qualquer gancho): lê o manifesto (4 tentativas, esperas 2/4/8 s), compara com o SHA-256 do arquivo em execução
  (`sixm-core-run-<pid>-<n>.bin`). Igual: segue. Diferente: baixa o oficial para `sixm-core.bin` e devolve "recarregar" ao loader
  (até 3 vezes por processo, `sixm-gate.txt`; depois bloqueia, porque o loader não está carregando o arquivo novo).
  Sem internet / GitHub fora / download que não bate: **aviso na tela e o processo do jogo é encerrado em 15 s**
  (`TerminateProcess`; o motivo fica em `sixm-bloqueio.txt` e no `sixm-client.log`). Como o cliente é quem faz a conexão com o servidor,
  isso bloqueia o servidor e tudo.
- **No meio da partida**: a thread do auto-update trabalha em nível 2 (baixa e recarrega sozinha) e ignora a lista de builds "ruins":
  quem manda é o release. Falha de rede no meio da partida só entra no log (o bloqueio vale na entrada).
- **`sixm-play.exe`** (`garantir_versao_oficial`): antes de abrir o VODKA confere/baixa o `sixm-core.bin` da pasta mods; se não der,
  mostra o aviso e NÃO abre o jogo.
- A reversão automática do auto-update fica desligada com a versão obrigatória (o anterior não é mais jogável).

Limites honestos:
- Segurança do lado do cliente é contornável por quem controla o próprio PC (apagar a chave do ini, trocar o loader). Quem impõe de
  verdade é o SERVIDOR recusando builds diferentes (ver a seção do servidor abaixo, se já feita).
- O loader (`sixm_client.dll`) não é conferido por aqui.
- Tudo isso (WinHTTP, `TerminateProcess`, caixa de mensagem) foi compilado e a LÓGICA testada com rede falsa e contra o release real;
  **nunca executado no Windows**. Se travar o jogo por engano: ponha `versao_obrigatoria = 0` no `sixm.ini` (ou apague `sixm-gate.txt`).

## Bootstrapper (6M-Setup.exe) - 17/12
- O atalho "6M" aponta para `%LOCALAPPDATA%\VODKA\6M-Setup.exe`. Toda abertura: baixa `hosting/setup-manifest[-beta].json`,
  confere a assinatura ECDSA P-256 (`.sig`), se atualiza, confere o SHA-256 de cada arquivo e conserta, e abre o `6M.exe --from-setup`.
  O 6M.exe aberto direto (atalho velho) passa pelo setup. Canal: `--channel beta` (fica gravado em `channel.txt`).
- Publicar: `scripts/release.sh [stable|beta]` (compila tudo, pega o sixm-core.bin do core-latest, gera e assina a lista). Commit + push.
- Servidor: `"requiredClient": "<12 hex>"` no server.json (o release.sh imprime). Versão diferente = recusa "atualize o multiSIX";
  o launcher lê `clientVersion` no info.json antes de abrir o jogo, roda o setup `--update --connect host:porta` e reconecta.
- Sem save da história: o launcher explica e oferece abrir o modo história; o sixm-play recusa -connect. Save nunca é copiado.

## Fonte única: a lista assinada (17/12, v83l)
- A versão obrigatória dentro do jogo e o `sixm-play` leem `hosting/setup-manifest[-beta].json` + `.sig` (canal em
  `%LOCALAPPDATA%\VODKA\channel.txt`), conferem a assinatura (mesma chave do 6M-Setup, crate `ring`) e usam a entrada
  `mods/sixm-core.bin`. O release `core-latest` do CI NÃO é mais seguido; o CI (`core.yml`) só compila, testa e guarda artefato.
- `scripts/release.sh stable` compila o cliente aqui, assina a lista e grava o `requiredClient` no `server-data/base-6m/server.json`.
  Servidor sem `requiredClient` aceita todos. Como CI não publica nada, nunca recusa jogador por o CI andar na frente.
