# Thread próprio, story000 calado, entrar sem save, primeira entrada, config do dono (v81t) — NADA rodou no jogo

Tudo medido no arquivo `game_scarlett_master.exe` (SHA-256 e95020b2...8993) com capstone + varredura de
referências RIP-relativas e `call rel32` (scripts em `/home/claude/re/`). O cliente confere os bytes na
memória viva antes de escrever qualquer coisa; se não bater, para e escreve no log.

## 1. Como o jogo monta e roda um thread de script (medido)
| O quê | Onde | Prova |
|---|---|---|
| Pool (vetor de ponteiros) / quantidade u16 | `0x09DF7858` / `0x09DF7860` | 0x03DEC056, 0x03DEC041 |
| Criar thread `(hash, descritor)` | `0x03DEC030` | chamada por 0x029DEA27 (largada) e 0x029DF3C6 |
| Slot livre = id 0; `id = [0x06C6A19C]++` -> `+0x348` | 0x03DEC0B3, 0x03DEC0C8..DC | |
| Iniciar = `vtable[+0x08](this, hash, desc)` | 0x03DEC0E8 | |
| Rodar todos (uma volta) | `0x03DEC110`, chamada por 0x029ED097 | |
| Estado 5/6 -> `vtable[+0x50]` (encerrar) | 0x03DEC188..A2 | |
| `[+0x34C] == 0x64` -> o thread é PULADO | 0x03DEC1E0 | |
| Rodar = `vtable[+0x18](this, arg)`, retorno ignorado | 0x03DEC232..3A | |
| Contexto da VM em `[[gs:0x58]] + 0x1478` durante o interpretador | 0x03DE2035..54 | |
| Nome (hash) `+0x2B8`, estado `+0x344` | já em `game::scripts` | |

**Nosso thread (`thread_proprio = 1`)**, igual ao FiveM: no 1º tick de script o cliente pega um slot LIVRE do
pool (sempre deixa outro livre para o jogo), copia a vtable dele para memória nossa, troca só a entrada `+0x18`
pela nossa, grava nome `joaat("multisix")`, e por último o id (do mesmo contador). O laço do jogo passa a nos
chamar a cada volta. No nosso tick pomos o último contexto de VM visto (de qualquer script) em TLS+0x1478 e
devolvemos depois, como o jogo faz. Desde o 1º tick nosso, o gancho do interpretador NÃO roda mais os módulos
(só guarda contexto): os módulos rodam no nosso thread.

## 2. Calar o story000 (`thread_proprio_story`)
Depois de 300 ticks do nosso thread: `1` = grava `0x64` em `+0x34C` do story000 (o laço pula ele; ele continua
vivo; devolvido no reload) | `2` = estado 5 (o próprio laço chama o encerrar dele).

## 3. Entrar sem save (`sem_save = 1`)
0x01B6B6B0 (de 0x0586E500): `cmp [0x09DF77D0],0` (nº de saves) -> com save +0x1B1 = 1 e carrega; depois monta
"Story000" com o flag de jogo novo `r8b = [+0x1B1] xor 1` em **0x01B6B730** (`41 80 F0 01`). O cliente troca
por `41 80 F0 00`: Story000 parte pelo caminho "continuar" (sem `&NEWGAME` = sem prólogo) e sem carregar
save. Nenhum save é copiado. Se o cliente carregar DEPOIS dessa função, o log diz "aplicado" mas só vale numa
nova partida (`entrada_sessao`).

## 4. Largada direta do motor (mundo branco)
0x02F5A200 monta um descritor zerado e faz `call 0x029DE990` em **0x02F5A23A** (`E8 51 47 A8 FF`), fora do slot.
A ponte 0x03DEC100 é `mov rax,[0x06C32278]; jmp rax`. Com `mundo_branco = 1`, depois que o jogo encheu o slot,
o cliente troca o deslocamento do `call` para a ponte (`E8 C1 1E E9 00`): o motor passa pelo mesmo filtro.

## 5. Primeira entrada (`primeira_vez_auto = 1`, padrão)
A tela de brilho/calibração é do jogador: nada nosso aparece nem segura teclado/mouse antes do jogador
existir, e nada aperta tecla por ele. Depois que o ped existe, a cada 500 ms: controle (`IS_PLAYER_CONTROL_ON`),
tela preta, tela de carregamento. Só se a MESMA trava durar 8 s: `SET_PLAYER_CONTROL(player,1,0)`,
`SHUTDOWN_LOADING_SCREEN` + `BUSYSPINNER_OFF`, `_REVOKE_SCREEN_FADE_OUT(0,0,0)` (células sem significado
medido). Para sozinho com 20 s livres ou 5 min. Handlers e células medidos (ver `primeira.rs`).

## 6. O dono do servidor configura
Evento `__lv:config` `["chave=valor", ...]` (só chaves de jogo: mundo, cru_*, trânsito, primeira vez, sem_save,
thread_proprio, pvp, clima, ...). Grava `sixm-servidor.ini`, lido DEPOIS do `sixm.ini` na próxima abertura.
Tempo real: `__lv:transito [0|1|2|-1]` (0 trânsito/pedestres do jogo, 1 zera, 2 zera tudo, -1 volta à config)
e `cru_transito` dentro do `__lv:config`.

## Teste no jogo (uma sessão)
Servidor manda ao jogador entrar:
`__lv:config ["mundo_branco=1","sem_save=1","thread_proprio=1","thread_proprio_story=1","primeira_vez_auto=1"]`.
1. 1ª abertura (sem save): ver a tela de brilho, ajustar e confirmar. Log: `servidor_cfg: N chaves`.
2. Fechar e abrir de novo (config do dono vale na partida). Log: `sem_save: 0x01B6B730 agora`,
   `thread_proprio: slot`, `o jogo chamou NOSSO thread`, `story000 CONGELADO`, `largada direta do motor`.
3. Esperado: sem prólogo, jogador no mapa, anda. Se preso: `primeira_vez: preso ... -> [DarControle]`.
4. Servidor: `__lv:teleport` ao ponto de nascer; `__lv:transito [0]` e `[1]` e ver carros voltarem/sumirem.
5. Se travar: `crashes.log` + `sixm-client.log`; desligar uma chave por vez (`thread_proprio_story=0` primeiro).
