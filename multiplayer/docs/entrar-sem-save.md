# Entrar no servidor sem save da história (e sem apertar SHIFT)

## O que se sabe (medido)
- Ao abrir, o jogo conta os saves (`SARC%04d`, RVA 0x09DF77D0, função 0x01B6B6B0). Com save: pede `story000`
  "continuar" e vai direto ao mapa (visto no jogo, `saves=2 save_at_boot=1`). Sem save: pede `story000` com
  `&NEWGAME` (prólogo). Não existe modo sem história nos dados (`modes=[defaultgamemode, story000]`), e pedir
  `defaultgamemode` cai num `int3` (0x02AFC890). Ver `entrada-direta.md`.
- O "aperte SHIFT" é o botão A do controle: no `bindings.ini` do VODKA, `A = Shift, Enter`. O `vodka.exe`
  importa `GetAsyncKeyState`, `RegisterRawInputDevices` e `GetRawInputData`; o `SendInput` do Windows aparece
  nos dois caminhos como tecla real.

## O que foi feito (tudo desligado por padrão, nada visto no jogo)
1. **`save_base = 1`** (`sixm.ini`, lido pelo `sixm-play.exe` antes de abrir o jogo): se a pasta de dados do
   VODKA não tem nenhum `SARC*` em `7952987A\saves`, copia `mods\sixm-save\` (mesma árvore da pasta `saves`,
   ex.: `0009000000000001\00000000-0000-0000-0000-00007952987a\SARC0000~...\v1\0`) para lá. Nunca sobrescreve.
   Pasta de dados: `save_base_dados = <pasta>` no ini; senão `LARP_DATA_DIR`, `<VODKA>\data`,
   `%LOCALAPPDATA%\app.skuza.vodka\data`, `%LOCALAPPDATA%\larp\data` — só vale a que já tem `7952987A`.
   Resultado em `mods\sixm-play-save.txt`.
   Assim o jogador sem save cai no caminho medido (com save → mapa), e daí o `cru` (missões/trânsito) e o
   teleporte do servidor (`__lv:teleport`, medido) o põem no spawn. Um save de história 100% (sem missão
   obrigatória) é o melhor save base. O save NÃO vai no repositório: o dono escolhe e copia para `mods\sixm-save`.
2. **`auto_continuar = 1`** (cliente, `continuar.rs`): a cada 1,5 s aperta SHIFT esquerdo (`SendInput`, scan
   0x2A), só com a janela do jogo na frente; começa 5 s depois do cliente; para quando o jogador aparece no
   mundo, depois de 40 toques ou 150 s. Log: `auto_continuar: ...`.

## Não feito / desconhecido
- Ped "freemode": feito em `freemode.md` (ped genérico da lista de modelos do jogo + `_CHANGE_PLAYER_TO_PED`; nascer padrão sem ponto do servidor). Não visto no jogo.
- Sem save e sem `save_base`: o prólogo continua (`entrada_sessao = 2` só pede o mesmo NEWGAME).

## Receita (UMA abertura do jogo)
Antes: copiar a pasta de saves do VODKA para um backup e esvaziá-la; pôr um save base em `mods\sixm-save\`.
`sixm.ini`: `save_base = 1`, `auto_continuar = 1`, `entrada_sessao = 1`, `cru = 1`, `cru_transito = 2`.
1. Abrir pelo launcher 6M. Conferir `mods\sixm-play-save.txt` = `copied N files`.
2. Não tocar no teclado. Anotar se a tela "aperte SHIFT" passou sozinha (log: `auto_continuar: SHIFT mandado`).
3. No mapa: log deve ter `sessao: ... saves=1+ save_at_boot=1` e `server teleport: moved to` o spawn.
4. Mandar `sixm-client.log` e `sixm-play-save.txt`. Depois devolver os saves do backup.
Se o SHIFT não passar a tela: no mesmo jogo, testar Enter na mão (se Enter passa e SHIFT mandado não, o VODKA
filtra tecla injetada — anotar).
