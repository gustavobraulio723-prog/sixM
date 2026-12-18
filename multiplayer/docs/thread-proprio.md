# Thread próprio, story000 calado, entrar sem save, primeira entrada, config do dono (v81t + v82t) — NADA rodou no jogo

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
v140 (pedido do dono, troca a regra antiga): a tela de brilho da primeira vez e a "aperte SHIFT" NUNCA aparecem.
A tela de carregamento cobre o jogo desde o primeiro quadro e o `auto_continuar` (ligado por padrão) aperta
SHIFT (= botão A no `bindings.ini` do VODKA) por baixo até o jogador existir. Nada nosso segura teclado/mouse
antes disso. Arquivo de configuração com "brilho já calibrado": NÃO achado (ver `docs/entrada-sem-telas.md`). Depois que o ped existe, a cada 500 ms: controle (`IS_PLAYER_CONTROL_ON`),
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
1. 1ª abertura (sem save): a tela de brilho NÃO aparece (fica por baixo da nossa; `auto_continuar` confirma).
   Log: `servidor_cfg: N chaves`, `auto_continuar: parou (jogador no mundo)`.
2. Fechar e abrir de novo (config do dono vale na partida). Log: `sem_save: 0x01B6B730 agora`,
   `thread_proprio: slot`, `o jogo chamou NOSSO thread`, `story000 CONGELADO`, `largada direta do motor`.
3. Esperado: sem prólogo, jogador no mapa, anda. Se preso: `primeira_vez: preso ... -> [DarControle]`.
4. Servidor: `__lv:teleport` ao ponto de nascer; `__lv:transito [0]` e `[1]` e ver carros voltarem/sumirem.
5. Se travar: `crashes.log` + `sixm-client.log`; desligar uma chave por vez (`thread_proprio_story=0` primeiro).

## v82t — o que foi medido a mais
- **Contexto do nosso thread (não emprestado).** A única leitura do "contexto atual" (TLS+0x1478) pelas nativas
  é 0x04F61F00: `[[ctx]+0x08]+0x348` = id do thread atual; 0x04F61E80 troca o id pelo objeto no mapa id->thread
  (0x04F61F30). O cliente agora cria um bloco nosso com `+0x08 = nosso objeto` e põe ele em TLS+0x1478 durante
  o nosso tick (igual a 0x03DE2048). E registra (id -> objeto) no mapa id->thread, sob a trava do jogo:
  capacidade 0x098C1840, quantidade 0x098C1844, tabela 0x098C1848 (entradas {u32 id, u32, u64 thread}),
  posição fmix32(id)&(cap-1) com sondagem +1, trava 0x098C1878 (0x4B40 / 0x04D9DAB0). Sem crescer a tabela
  (desiste com >= 75%, como a regra do jogo em 0x01C18551). O estado do slot fica 0: o estado 1 manda o laço
  para 0x01C18200, que lê o programa em +0x270 (nós não temos).
- **_REVOKE_SCREEN_FADE_OUT.** 0x03CDEE60: célula 0 vai como chave para 0x01DC5300(gerenciador, 3, chave) junto
  com o id do thread que chama (0x04F61E80); células 1/2 vão para o callback. Desfaz só o escuro pedido pelo
  próprio thread com aquela chave. Por isso o cliente NÃO chama (o escuro do prólogo é do story000).
- **Hora da partida.** 0x01B6B6B0 grava +0x48 do gerenciador de modos (0x0AAE3B70) logo no começo (0x01B6B6C1).
  O cliente lê isso ao ligar: 0 = chegou antes (o patch vale nesta partida); != 0 = chegou depois, então pede uma
  vez `_CONTINUE_STORY_MODE` (0x03CCF820, deeplink Story000 sem newgame; hash conferido no handler).
- **Continuar sem save.** No exe: com o patch, a partida não chama o carregamento (0x02AFD480 -> 0x01B45C30 só
  roda com saves > 0, 0x01B6B700..12), então não existe caminho de "falha ao carregar" no motor. O que o story000
  faz com "continuar" é bytecode dentro de `script.rpf`, cujo índice é criptografado (dados-do-jogo.md): não dá
  para ler no exe. O log do teste mostra.
- **Servidor.** `leonida-server.exe` (online/server): `"game": {...}` no `server.json` vira `__lv:config` ao
  entrar (antes do teleporte). Recurso base: `/transito n` e `/mundo chave=valor` (restritos a admin).

## v83t
- **Config do dono AO VIVO.** Ao chegar `__lv:config` diferente da gravada, o cliente grava `sixm-servidor.ini` e se
  RECARREGA no mesmo jogo (mesmo caminho do `N reload`/auto-update): o cliente novo lê a config e liga mundo branco,
  cru, trânsito, primeira vez e thread próprio nesta sessão. Igual = nada. Só `sem_save` depende da partida: se ela
  já passou, vale nesta sessão pelo `_CONTINUE_STORY_MODE` (uma vez por processo, `SIXM_CONTINUAR_PEDIDO`) e pelo
  patch nas próximas. O log diz isso.
- **`N dumpscript <nome|0xhash>`** grava `dumpscript-<hash>.txt` (hex) com o objeto do thread, o programa (+0x270),
  a tabela de entradas (+0x144/+0x148, 0x18 cada) e as páginas apontadas. Para o story000: `N dumpscript story000`.
- **A VM deste build não é o YSC do GTA V** (medido no interpretador 0x03DE2550): opcode u16, despacho
  `[0x06553900 + ((op*0x3315)&0xFFFF)*8]`, operandos ofuscados (xor 0x06178EE0, multiplicação 0x0615957C,
  embaralhamento 0x0615C660). Um desmontador precisa mapear cada manipulador da tabela de despacho; não existe
  ferramenta pronta. Próximo passo: com o dump do story000, decodificar os operandos com as 3 constantes e
  classificar os manipuladores (a tabela tem 65536 entradas de 8 bytes).
- **RPF**: o índice continua criptografado (a chave não está em claro no exe; dados-do-jogo.md). Os dados dos
  arquivos são zlib comum, mas sem nome; o dump da memória (acima) é o caminho para o story000.

## v83u
- **`N dumpscript` despeja o código inteiro** (`[programa+0xE8]`) e o pool (`[programa+0xF0]`) em blocos de 0x1000
  até a primeira página ilegível (máx. 16 MiB). Antes só saíam 0x1000 bytes de cada ponteiro.
- **Desmontador offline da VM**: `tools/vm/` + `docs/script-vm.md`. 530 slots na tabela de despacho (487
  manipuladores), todos classificados por emulação isolada; nativas resolvidas por RVA (chave do programa).
  Correção: `[quadro+0x10]` é a base das locais na pilha da VM, não tabela de constantes.
