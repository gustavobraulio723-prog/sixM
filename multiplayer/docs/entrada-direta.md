# Entrada direta no mapa (sem save, sem cutscene)

Objetivo: abrir o 6M e cair direto no mapa, como no FiveM: sem menu de save, sem intro da história,
sem cutscene, com o jogador num ponto escolhido pelo servidor.

Estado em 2026-12-14: **nada disto foi rodado no jogo.** O código existe, compila, e está desligado.
A rodada 2 (análise do executável, fim deste documento) é "medido no arquivo, não testado no jogo".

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
| Começar sem carregar save / sem menu | **Analisado no arquivo (rodada 2, abaixo).** O pedido de "novo jogo" está implementado em `entrada_sessao` (desligado). O que os scripts do jogo fazem depois do pedido continua DESCONHECIDO: os scripts não estão no executável. |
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

---

# Rodada 2 — como o jogo começa a sessão (análise estática do executável)

**Medido no arquivo, não testado no jogo.** Tudo abaixo saiu do disassembly (capstone 5) do
`game_scarlett_master.exe` que está neste computador em
`/mnt/user-data/uploads/GTA VI +Executavel by The Fox/` (120 181 760 bytes, SHA-256
`e95020b2...5a08993`, o mesmo do `hosting/gamecheck.json`). Base 0x140000000; os números são RVAs.
Os scripts do jogo (`story000`, `gamemodes`, a tela inicial) e os arquivos de dados NÃO estão neste
computador: só o executável.

## O que ficou comprovado

### 1. O jogo começa conteúdo por "deeplink"
Strings no executável (seis URIs completas, comparadas uma a uma em 0x02930C9D..0x02930D1B; quando o tipo
da ação não é 3, 5, 6 ou 7, a URI recebida tem de ser igual a uma delas; a tabela nome -> tipo é montada
com o jogo rodando, em 0x07BB4F28, e não foi lida):

```
americas://Story000/startContent?MODE=Story000#Code           continuar
americas://Story000/startContent?MODE=Story000&NEWGAME#Code   jogo novo
americas://Story000/startContent?MODE=Current#Code
americas://Story000/startContent?MODE=Current&NEWGAME#Code
americas://Current/startContent?MODE=Current#Code
americas://Current/startContent?MODE=Current&NEWGAME#Code
```

- 0x02AFD3E0 monta `americas://%s/startContent?MODE=%s` + `&NEWGAME` (se pedido) + `#Code`.
- 0x02930890 lê a URI: esquema `americas`, 1º pedaço = conteúdo (hash joaat), 2º = ação
  (`startContent`), argumentos `CHAVE=VALOR` viram um mapa por hash.
- Hashes (joaat em minúsculas, função 0x04FC2180, conferidos): `story000` 0x5B5EEFFE, `mode`
  0x68155C83, `newgame` 0x2B57C86D, `current` 0xA2976DEC, `startcontent` 0x9B0A2850.

### 2. Gerenciador de deeplink (ponteiro global em 0x07BB4F18)
| Campo | O que é | Prova |
|---|---|---|
| +0x00 | pedido ativo | `_IS_PENDING_DEEPLINK` (0x0154C980) testa `!= 0` |
| +0x08 | pedido na fila | `_HAS_QUEUED_DEEPLINK` (0x03CE16A0) |
| +0x10 | byte "aguardando"; com 1, pedido novo é recusado | `_IS_AWAITING_DEEPLINK` / `_SET_AWAITING_DEEPLINK`; recusa em 0x02931870 |
| pedido (0x28 bytes) | +0 contexto (u32), +4 hash do conteúdo, +8 mapa de argumentos, +0x18 texto | 0x02931C20, `_GET_DEEPLINK_CONTEXT` (0x03CE2CF0) |

Envio: 0x02931C20(gerenciador, &hash, &texto, &mapa) -> 0x02931860 -> 0x0292FE50. O envio confere se o
hash do conteúdo existe na tabela de modos de jogo (0x0292FEF0 -> 0x02AFCA30), torna o pedido "ativo",
põe +0x10 = 1 e avisa um ouvinte (0x02930010). **Quem lê o pedido e carrega o mundo são os scripts**,
pelas nativas `_GET_DEEPLINK_CONTEXT`, `_GET_DEEPLINK_ARG_*`, `_RELEASE_DEEPLINK`. Isso não está no executável.

### 3. As duas nativas da pista
| Nativa | RVA | Protótipo comprovado | O que faz |
|---|---|---|---|
| `_START_NEW_STORY_MODE` 0x0AA7656EB23C0C68 | 0x03CD9150 (corpo 0x03CDC210) | `void f()`: não lê argumento, não escreve resultado | envia deeplink `story000` com `{mode="Story000", newgame=""}` |
| `_CONTINUE_STORY_MODE` 0x5A927AB28C7653A7 | 0x03CCF820 (corpo 0x03CE9BA0) | `void f()` | igual, sem `newgame` |
| `_LAUNCH_GAME_MODE` 0xEC53DB2D723600CC | 0x03C0F4D0 (corpo 0x02AFE990) | `f(Hash)` | só age se o hash for `STORY000_RESUME` (0x1DE05EB0): envia a URI "continuar" |
| `_PROCESS_GAME_MODE_REQUEST` 0x505C1435D0F8B556 | 0x03C0FE80 | `int f(Hash modo, BOOL)` | chama 0x02AFC890 no gerenciador de modos. Valores de estado não entendidos; NÃO usada |

- 0x02931C20 só tem esses dois chamadores no executável inteiro (busca por `call`/`jmp` diretos).
- As duas nativas não leem o "script que chama" (TLS +0x1478): árvore de chamadas conferida 5 níveis.
  O único TLS usado é o do alocador (+0x13A8). É o motivo de ser aceitável chamar pelo nosso hook; o
  crash do `SET_ENTITY_AS_MISSION_ENTITY` veio justamente desse ponteiro.
- A string `Story000` do argumento é a de RVA 0x067896CC.

### 4. Gerenciador de modos de jogo (ponteiro global em 0x0AAE3B70, objeto de 0x1E8 bytes)
| Campo | O que é | Prova |
|---|---|---|
| +0x30 / +0x38 | tabela de modos: nº de grupos / ponteiro. Grupo = 0x290 bytes: 16 bytes de controle + 16 vagas de 0x28; hash do modo em 0x10 + i*0x28 | busca em 0x02AFCA30 |
| +0x40 / +0x44 | modo atual / anterior (hash) | `_GET_CURRENT_GAME_MODE_HASH` (0x03C313E0); troca em 0x02AFCAE0 |
| +0x48 | modo escolhido na partida do jogo | 0x01B6B790 |
| +0x50 | texto da URI de partida | 0x01B6B6DD |
| +0x70..+0x7C | 4 inteiros da máquina de estados do pedido | 0x02AFC890 (significado dos valores NÃO entendido) |
| +0x1B1 | 1 se havia save quando o jogo partiu | 0x01B6B700 |

### 5. O que o jogo faz sozinho ao partir (0x01B6B6B0, chamada por 0x0586E500)
1. Lê o nº de saves em 0x09DF77D0 (arquivos `SARC%04d`, contados em 0x028954E0).
2. Se for > 0: marca +0x1B1 = 1 e monta a URI **continuar**. Se for 0: monta a URI com **`&NEWGAME`**.
3. Lê a URI (modo = `story000`) e chama o pedido de modo 0x02AFC890(gerenciador, story000, tem_save, 0).

Ou seja: **sem nenhum save, o próprio jogo já parte pedindo "jogo novo"**. O que aparece na tela nesse
caso (menu, intro, cutscene) depende dos scripts: não dá para afirmar daqui.

Neste executável a constante de build em 0x0694A030 vale 1. Com outro valor o código aceitaria seis
outros modos de partida e cairia em `Basic` (0xFF2E93E0) quando o modo não fosse um deles; dois nomes
foram achados por hash: `basic` e `tools` (0x609AE393). Os outros quatro (0x8D3A6A32, 0xA4F76795,
0xC4986FCD, 0x62C09CC6) não têm nome conhecido. **Não se sabe se os dados do jogo trazem um modo
`basic`**; o modo 1 abaixo responde isso (lista `modes=[...]` no log).

## O que foi implementado (`entrada_sessao`, desligado por padrão)

`sixm.ini`:
```
# 0 desligado (padrão) | 1 só lê e escreve no log | 2 pede "jogo novo" uma vez, só sem save | 3 igual ao 2 mesmo com save
entrada_sessao = 0
```

- **1**: a cada 500 ms lê da memória (sem chamar nada do jogo) os dois gerenciadores e o nº de saves, e
  escreve quando muda:
  `sessao: mode=5b5eeffe(story000) prev=.. boot=.. state=[a, b, c, d] saves=N save_at_boot=0|1 deeplink active=.. queued=.. awaiting=0|1 modes=[...]`
- **2**: além disso chama `_START_NEW_STORY_MODE` **uma vez**, e só se tudo isto for verdade: o jogador
  ainda não existe no mundo; não há save; `story000` está na tabela de modos; não há deeplink ativo nem
  na fila; o byte "aguardando" é 0. Enquanto algo impedir, o log diz o motivo (`sessao: waiting, ...`).
- **3**: igual, mas também com save. Um jogo novo pode gravar autosave por cima: **copiar a pasta de
  saves antes**.
- Validações de leitura: ponteiros plausíveis, nº de grupos potência de 2 e <= 64, byte de controle
  igual aos 7 bits baixos do hash, nº de saves <= 64. Se algo não bater, nada é lido nem chamado.

Arquivos: `game.rs` (`mod session`: RVAs, offsets, `read_state`), `entrada.rs` (`SessionMode`,
`SessionPlan`), `win.rs` (`session_tick`), `net.rs` (chave do ini).

## O que continua DESCONHECIDO
| Peça | Por quê |
|---|---|
| O que acontece depois do deeplink `NEWGAME` (intro? cutscene? missão inicial?) | decidido pelos scripts `story000`/`gamemodes`, que não estão aqui |
| Pular a tela inicial (landing) | não achei nada no executável que a nomeie; os nomes são hashes e a tela é script/dados |
| Jogador controlável no mapa sem a missão inicial | idem; `SET_PLAYER_CONTROL` continua sem argumentos conhecidos |
| Existe modo sem história (`basic`)? | a tabela vem dos dados do jogo; o modo 1 lista os hashes |
| Significado de +0x70..+0x7C | só anotado, não entendido |

## Receita de teste (na ordem)
1. **Só ler, com o save de sempre**: `entrada_sessao = 1` (e `entrada = 1`). Abrir o jogo, ir até o
   mapa, mandar o `sixm-client.log`. Dá: os valores de `mode`/`state` em cada tela, a lista `modes=[...]`,
   e se `saves` e `save_at_boot` batem com a realidade (confere os offsets).
2. **Só ler, sem save**: copiar a pasta de saves para outro lugar, deixar o jogo sem save, mesmo ini.
   Anotar o que aparece na tela (menu? intro? cutscene?) e mandar o log. Responde se "sem save" já entra
   direto em jogo novo.
3. **Pedir jogo novo**: só se no passo 2 o jogo parar num menu: `entrada_sessao = 2`. Log esperado pela análise (não visto ainda):
   `sessao: _START_NEW_STORY_MODE -> called`, depois `deeplink active=ctx0:5b5eeffe(story000)`.
   Se o jogo fechar, mandar também o `crashes.log`.
4. Com o jogador no mapa, o `entrada = 2` + `entrada_pos` (rodada 1) leva para o ponto escolhido.

## O que o dono precisa fornecer para ir além (lista exata)
1. Os `sixm-client.log` dos passos 1, 2 e 3 (e `crashes.log` se houver).
2. Os scripts compilados do jogo, tirados dos arquivos de dados: os de nome `story000`, `gamemodes` e
   o da tela inicial. É neles que está o caminho menu -> mundo e a chamada das nativas de deeplink.
   Alternativa: a pasta com os scripts já decompilados (`story000.cs`, `gamemodes.cs`) que o projeto
   vi-natives cita; aqui só veio a pasta `natives/` dele.
3. O arquivo de dados com a definição dos modos de jogo (a tabela de +0x30/+0x38), se o passo 1 mostrar
   mais de um modo.
4. Um dump da memória do processo (minidump completo) com o jogo parado na tela inicial e outro já no
   mapa: permite ler os scripts carregados e os 4 inteiros de estado sem o item 2.
