# Auto-update do cliente (`auto_update`)

Objetivo: depois de um push no GitHub, o cliente do jogo (`sixm-core.bin`) se atualiza sozinho no PC, sem baixar exe novo.
Estado 2026-12-16: código compilado e testado em isolado (Linux); **nada rodou no Windows ainda**.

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
- Teste local sem Windows: `cargo test --release -p sixm-client atualizar` (10 testes: manifesto, estado, download falso, troca, reversão).
