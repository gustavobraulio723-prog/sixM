# Entrada direta no mapa (sem save, sem cutscene)

Objetivo: abrir o 6M e cair direto no mapa, como no FiveM: sem menu de save, sem intro da história,
sem cutscene, com o jogador num ponto escolhido pelo servidor.

Estado em 2026-12-14: **nada disto foi rodado no jogo.** O código existe, compila, e está desligado.

## O que já está no client (módulo `entrada`)

Arquivos: `crates/client/src/entrada.rs` (decisão, testado), `crates/client/src/win.rs` (`entry_tick`,
chama as nativas), `crates/client/src/game.rs` (`mod entry`: RVAs com proveniência).

`sixm.ini`:

```
# entrada = 0 desligado (padrão) | 1 só observa e escreve no log | 2 observa e age (experimental)
entrada = 0
# entrada_pos = x, y, z  (só com entrada = 2; o jogador é levado para lá uma vez)
# entrada_pos = -1766.4, -4374.5, 1.3
```

A cada 500 ms (quando `entrada` não é 0) o client chama pelo hook do interpretador de scripts, uma
nativa por vez, e escreve no `sixm-client.log` uma linha `entrada: loading=.. initial_loading=..
cutscene=.. faded_in=.. faded_out=.. switch=.. load_scene_loaded=.. first_session=.. player=..`
sempre que algo muda (`?` = nenhum script rodou a chamada em 300 ms). Depois do primeiro `?` as outras
nativas dessa leitura não são chamadas (também saem `?`).

Com `entrada = 2`, cada ação no máximo uma vez por carga do client:
1. tela de loading ativa e o jogador já existe na memória -> `SHUTDOWN_LOADING_SCREEN`
2. troca de personagem (player switch) em andamento -> `STOP_PLAYER_SWITCH`
3. sem loading, sem cutscene, sem switch, e `entrada_pos` definido -> `PLAYER_PED_ID` +
   `_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` (a mesma chamada medida que já moveu o jogador).

Se uma ação dá erro, o módulo para sozinho (`entrada: stopped`).

### Nativas usadas (catálogo VISE `profiles/natives.1.0.2.1.json`)

| Nativa | Hash | RVA | Quem já viu funcionar |
|---|---|---|---|
| GET_IS_LOADING_SCREEN_ACTIVE | 0x6F9A64F38E2B40A7 | 0x03CCE040 | ninguém (só catálogo) |
| GET_IS_INITIAL_LOADING_SCREEN_ACTIVE | 0x24BA3073F323F757 | 0x03CCDFF0 | ninguém |
| _IS_CUTSCENE_PLAYING (ANIMSCENE) | 0x5729033625EDA6F2 | 0x04BF56C0 | ninguém; nome "iter1-medium" |
| IS_SCREEN_FADED_IN / _OUT | 0x0430B50DC8065BD9 / 0x20D007B80AB8D37F | 0x03CD48C0 / 0x03CD4910 | vi-natives: só estado parado |
| IS_PLAYER_SWITCH_IN_PROGRESS | 0xAD6886E212DF34E0 | 0x0445FE00 | vi-natives: só estado parado |
| IS_LOAD_SCENE_LOADED | 0xA3F8F868F6F608E4 | 0x0445FA60 | ninguém |
| _IS_FIRST_GAME_SESSION | 0x16EB5DC7B31C08F6 | 0x03C0EB60 | ninguém; nome "estimate low" |
| SHUTDOWN_LOADING_SCREEN | 0x7779252003E86281 | 0x04462B40 | ninguém |
| STOP_PLAYER_SWITCH | 0xF96536DD12A0B022 | 0x04464E70 | vi-natives: no-op sem switch |
| _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED | 0x8A3BB2FCB3507760 | 0x03CD7220 | **nós**: moveu o jogador |

Risco conhecido: `SET_ENTITY_AS_MISSION_ENTITY` derrubou o jogo porque lê o "handler do script que
chama", que é nulo no nosso hook. Qualquer nativa acima pode ter o mesmo problema; por isso o modo 1
(só leitura) vem primeiro e o `crashes.log` precisa ser lido depois de cada teste.

## DESCONHECIDO (sem código, nada inventado)

| Peça | Situação |
|---|---|
| Começar sem carregar save / sem menu | Não investigado no binário. Pista (vi-natives, não medido por nós): `_CONTINUE_STORY_MODE` (RVA 0x03CCF820) e `_START_NEW_STORY_MODE` (0x03CD9150) montam um mapa de argumentos `{Mode="Story000"}` (+ `newgame`) e lançam `story000` por uma função em 0x142931C20 (RVA 0x02931C20) sobre um "deeplink manager" em 0x147BB4F18 (RVA 0x07BB4F18); chamadas pelos scripts `story000` e `gamemodes`. |
| Parar cutscene que está tocando | Não existe nativa tipo STOP_CUTSCENE no catálogo (6829 entradas). Só há `_IS_CUTSCENE_PLAYING`. |
| Fade in | Não há nativa nomeada de fade in. `_INITIATE_SCREEN_FADE_OUT` (0x03CD38F0, 8 args) e `_REVOKE_SCREEN_FADE_OUT` (0x03CD6350, `(Hash, int, int)`) existem, mas o hash do efeito é desconhecido. |
| Devolver o controle | `SET_PLAYER_CONTROL` (0x04507D60) tem 3 ints sem significado conhecido; não é chamada. |
| Pular missões / flow | `_EMIT_MISSION_FLOW_EVENT` etc. existem, sem argumentos conhecidos. Pesquisa pública relata crash ao pular missões (HANDOFF). |

## Receita do que medir no jogo

Sempre: copiar o `sixm-core.bin` novo para `VODKA\mods` (pode com o jogo aberto), ajustar o `sixm.ini` e
escrever `NN reload` no `sixm-cmd.txt` (NN maior que o último número usado). O ini é lido de novo a cada reload.

### Passo 1 — observar (seguro, só leitura)
1. `sixm.ini`: `entrada = 1`. Abrir o jogo pelo `sixm-play.exe`.
2. Passar por: tela de loading inicial -> menu/save -> loading do save -> cutscene (se houver) -> mapa.
3. Anotar a hora de cada tela (ou print) e mandar o `sixm-client.log` e, se houver, `crashes.log`.
4. O que se quer saber: o hook recebe ticks durante o loading? (`?` = não); qual nativa muda em
   cada tela; `faded_out=1` aparece entre o loading e o mapa?

Também dá pelo console, sem mudar o ini (uma nativa por vez; resultado em `results[0]`):
```
60 native 3cce040 1 1        # GET_IS_LOADING_SCREEN_ACTIVE
61 native 4bf56c0 1 1        # _IS_CUTSCENE_PLAYING
62 native 3cd4910 1 1        # IS_SCREEN_FADED_OUT
```

### Passo 2 — agir (só depois do passo 1 sem crash)
`entrada = 2` e `entrada_pos` com uma posição tirada de uma linha `pos x= y= z=` do log. Ver no log as
linhas `entrada: ShutdownLoadingScreen -> called` / `Teleport -> called` e conferir com print.

### Passo 3 — achar como o jogo começa a sessão (estático, no `game_scarlett_master.exe`)
Imagem base 0x140000000 (VA = base + RVA).
1. **Strings**: procurar ASCII e UTF-16 `story000`, `Story000`, `newgame`, `gamemodes`, `Mode`,
   `deeplink`, `LoadSave`, `autoload`, `-skipintro`, `skip`. Anotar o RVA de cada.
2. **Xrefs**: das strings `story000`/`newgame`, seguir as referências (lea rcx/rdx) até a função que
   as usa; confirmar se é a mesma de 0x143CE9BA0 citada pelo vi-natives a partir do handler
   0x03CCF820. Listar todos os outros chamadores de 0x142931C20: cada um é um "modo" que o menu pode
   lançar. Procurar um que lance o modo livre/online sem `story000`.
3. **Hashes**: os hashes 0x5B5EEFFE (`story000`), 0x68155C83 (`Mode`), 0x2B57C86D (`newgame`) e
   0xFABAC191 (item do menu) aparecem como imediatos (`mov ecx, imm32`). Procurar esses 4 bytes no
   `.text` e no `.data` para achar tabelas de modos.
4. **Breakpoints** (x64dbg anexado ao processo do VODKA, endereços = base real + RVA):
   - handler 0x03CCF820 (`_CONTINUE_STORY_MODE`) e 0x03CD9150 (`_START_NEW_STORY_MODE`): ver quem
     chama e quando (escolher "continuar" no menu);
   - 0x02931C20 (lançador): registrar rcx/rdx/r8 a cada chamada e o hash do script lançado;
   - 0x04462B40 (`SHUTDOWN_LOADING_SCREEN`) e 0x03CD38F0 (`_INITIATE_SCREEN_FADE_OUT`): quem chama ao
     sair do loading e quais argumentos (o hash do fade vira o argumento de `_REVOKE_SCREEN_FADE_OUT`);
   - `START_NEW_SCRIPT_WITH_NAME_HASH` (0x03DDF420): lista dos scripts lançados até o mapa aparecer.
5. Com isso: decidir se o client chama o lançador com um modo próprio (ou bloqueia `story000`) antes
   do save carregar. Só então escrever código; até lá fica DESCONHECIDO.

### Passo 4 — cutscene
Com breakpoint em 0x04BF56C0 (`_IS_CUTSCENE_PLAYING`), achar o objeto/flag que ela lê; depois achar
quem escreve nele (breakpoint de hardware de escrita) durante uma cutscene: essa é a função de parar.
