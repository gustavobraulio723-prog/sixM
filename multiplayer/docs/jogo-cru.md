# Jogo cru (mapa vazio, estilo servidor FiveM sem nada)

Objetivo: com `cru = 1` o jogo fica só com o mapa e os jogadores: sem celular, sem missões, sem
ícones no minimapa, sem HUD de missão, sem eventos aleatórios, sem polícia e sem trânsito/pedestres.

Estado em 2026-12-14: **nada disto rodou no jogo.** O código compila, tem testes, e vem desligado
(`cru = 0`). O que está escrito aqui como "confirmado" foi conferido no arquivo
`game_scarlett_master.exe` (SHA-256 `e95020b2...8993`, o mesmo do HANDOFF), não no jogo rodando.

Resumo honesto do que já dá para ligar:

| Parte | Nível 1 (confirmadas) | Nível 2 (mais as incertas) | O que falta |
|---|---|---|---|
| celular | fecha o celular até 250 ms depois de abrir | igual | impedir que ele abra (hoje ele abre e fecha) |
| missões | só lista no log os scripts rodando; encerra os que estiverem em `cru_matar` | igual | saber quais scripts são missão (lista vem vazia) |
| blips | **nada** | **nada** | ícones da história: `blip_esconder`/`blip_minimapa` em `blips.md` (tipos não medidos) |
| hud | apaga o texto de objetivo | fecha o HUD de missão | ajuda flutuante, mensagens |
| eventos | **nada** | 2 chaves globais de nome incerto | o sorteio de eventos é script (entra em `cru_matar`); cutscene não tem nativa de parar |
| polícia | procurado máximo 0, limpa procurado, polícia ignora o jogador, sem policiais aleatórios | mais 4 chaves de supressão | despacho por tipo de crime |
| trânsito | densidade 0 de carros e pedestres todo quadro, sem trens e barcos aleatórios | tetos globais em 0 | apagar o que já estava na rua |

## Chaves no `sixm.ini`

```
cru = 0                # 0 desligado (padrão) | 1 liga todas as partes abaixo no nível 1
# cru_celular = 1      # cada parte: 0 desligado | 1 só nativas confirmadas | 2 também as incertas
# cru_missoes = 1
# cru_blips = 1
# cru_hud = 1
# cru_eventos = 1
# cru_policia = 1      # polícia e trânsito fazem parte do jogo cru: ligam junto com cru = 1
# cru_transito = 1
# cru_matar = story000, 0x1234ABCD    # scripts que cru_missoes pode encerrar (nome ou hash); vazio = nenhum
# cru_matar_modo = 0   # 0 antigo (não funciona) | 1 lista de threads da memória, só se achar o nosso thread | 2 mesmo sem achar
# cru_controles =      # ex.: INPUT_PHONE/1 -> DISABLE_CONTROL_ACTION(0, hash, bool) todo tick; vazio = nada
# Receita de teste: HANDOFF.md, seção "cru v34".
```

Com `cru = 0` nada é chamado, mesmo com as outras chaves escritas. O ini é lido de novo a cada `reload`.

## Como funciona (arquivos)

- `crates/client/src/cru.rs`: tabela das nativas (`TABELA`), configuração, e o `Plano` que decide o
  que chamar e quando. A decisão não tem código de jogo e é testada (`cargo test -p sixm-client cru`).
- `cru::vivo` (no fim do mesmo arquivo): roda o plano dentro do gancho do interpretador de scripts
  (`hook.rs` chama `cru::vivo::script_tick`), no máximo um tick a cada 4 ms.
- `win.rs`: lê o ini, confere as nativas na imagem viva, instala o gancho quando o jogador existe e
  escreve as linhas `cru: ...` no `sixm-client.log`.

Frequência de cada chamada (nunca mais que o necessário):

| Tipo | Frequência |
|---|---|
| nativas "THIS_FRAME" (densidade, incidentes) | todo tick nosso (no máximo 1 a cada 4 ms) |
| chaves que ficam gravadas (procurado máximo, trens, tetos...) | 1 vez a cada 2 s (caso um script do jogo mude de volta) |
| objetivo / HUD de missão | 1 vez por segundo |
| celular (leitura) | 1 vez a cada 250 ms; o fechar só quando a leitura dá "aberto" |
| procurado (leitura) | 1 vez por segundo; o limpar só quando está procurado |
| lista de scripts | 1 vez a cada 5 s; linha no log só quando a lista muda |

Proteções:
1. Antes de começar, cada nativa que vai ser usada é conferida na memória do jogo: o código em
   `base + RVA` tem que conter `48 B9 <hash>` (todo handler grava o próprio hash assim; no arquivo
   isso fica entre +0x2A e +0x7B). Se uma falhar, o módulo não começa.
2. Nada é chamado enquanto o jogador não existe (menu, loading).
3. Primeiro resultado estranho (procurado fora de 0..6, leitura do celular diferente de 0/1,
   iterador de scripts que não termina) → `cru: PARADO (...)` e nada mais é chamado até o próximo reload.
4. O log lista, antes de chamar qualquer coisa, todas as nativas que vão ser usadas
   (`cru: vai chamar: ...`). Se o jogo cair, a culpada está nessa lista; o `crashes.log` dá o endereço.

## O risco "script chamador" (o crash do SET_ENTITY_AS_MISSION_ENTITY)

Medido no arquivo: a função em RVA `0x00A54D90` pega o id do script atual (`0x04F61E80`, que lê o
thread do TLS em +0x1478), acha o thread e devolve `[thread + 0x378]` (o "handler" do script). No
nosso gancho esse valor veio nulo e o jogo caiu duas vezes (HANDOFF).

Para cada nativa da tabela foi feita uma busca automática no arquivo: handler → funções chamadas →
funções chamadas por elas (3 níveis, só chamadas diretas). Resultado:

- **Padrão do crash** (chegam em `0x00A54D90`): `REMOVE_BLIP`, `DOES_BLIP_EXIST`,
  `_SET_OBJECTIVE_BLIP_ACTIVE`, `_REQUEST_THREAD_EXIT` (e, fora deste módulo,
  `SET_ENTITY_AS_MISSION_ENTITY`, `DELETE_PED`, `_REMOVE_BLIP_AND_LINKED_HANDLE`). Nunca são chamadas;
  um teste impede que entrem em uso.
- **Usa o script atual** (leem o id do thread, sem pegar o handler): `GET_ID_OF_THIS_THREAD`,
  `DISABLE_AMBIENT_ROAD_POPULATION`, `ENABLE_AMBIENT_ROAD_POPULATION`, `_SELECT_WORLD_EVENT_ASYNC`,
  `_IS_CUTSCENE_PLAYING`, `_TOGGLE_ROBBERY_EVENTS_FOR_SCRIPT`, `IS_THREAD_EXIT_REQUESTED`. Não devem
  crashar por isso, mas o efeito fica preso ao script em que o gancho cair. Travadas.
- Limite da busca: chamadas indiretas (por ponteiro/vtable) e mais fundas que 3 níveis não aparecem.
  Exemplo conhecido: `SET_ENTITY_VISIBLE` guarda o pedido por script (HANDOFF) e a busca não vê.
  "Sem padrão" quer dizer "não achado", não "garantido".

## Tabela das nativas

Hash e RVA: catálogo VISE (`profiles/natives.1.0.2.1.json`), conferidos por teste. "Células": lidas
por mim do handler no arquivo (cada célula = 8 bytes; Ped/Entity e Vector3 ocupam 2). O nome e o
significado vêm do `ragetools/vi-natives`; onde o nome é fraco o estado é "incerto".

### Base

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| PLAYER_PED_ID (PLAYER) | 0x6471F11FF69D8A77 | 0x04504480 | () -> Ped (2 células) | **confirmado no arquivo** | já chamada no jogo por nós (HANDOFF); dá o ped do jogador para as outras. |

### Celular (`cru_celular`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| _IS_PED_MOBILE_PHONE_ACTIVE (MOBILE) | 0x7030AF245D52AA90 | 0x04C18200 | (Ped: 2 células) -> BOOL | **confirmado no arquivo** | lida a cada 250 ms. |
| _DESTROY_MOBILE_PHONE_FOR_PED (MOBILE) | 0x90BBF18029130F9D | 0x04C12E30 | (Ped: 2 células, BOOL, BOOL) | **confirmado no arquivo** | (jogador, 0, 0) quando a leitura acima dá 1; no arquivo é o mesmo caminho de _SET_MOBILE_PHONE_STATE_FOR_PED(ped, -1). |
| _SET_MOBILE_PHONE_STATE_FOR_PED (MOBILE) | 0xC0E4642E65478112 | 0x04C16E80 | (Ped: 2 células, int estado) | DESCONHECIDO (travada) | não usada: -1 cai no mesmo código da nativa acima; outros estados (0, 5, 7) sem significado medido. |
| _GET_MOBILE_PHONE_STATE_FOR_PED (MOBILE) | 0xA0567FFC02A30D36 | 0x04C135F0 | (Ped: 2 células) -> int | DESCONHECIDO (travada) | valores do estado não medidos. |
| _SET_PLAYER_MOBILE_PHONE_MODE (MOBILE) | 0xFB2F78A04FC0C8EE | 0x04C17990 | (Ped: 2 células, int modo) | DESCONHECIDO (travada) | modo 0..2 sem significado medido. |
| _CLOSE_ALL_UIAPPS (UIAPPS) | 0xDCF3A5ED52848F08 | 0x044BC860 | () -> BOOL | DESCONHECIDO (travada) | nome é palpite de listagem; efeito desconhecido. |
| DISABLE_CONTROL_ACTION (PAD) | 0xF863094301664992 | 0x04BC94F0 | (int, Hash ação, BOOL) | DESCONHECIDO (travada) | falta o hash da ação que abre o celular e o 1º int. |

### Missões e scripts (`cru_missoes`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| SCRIPT_THREAD_ITERATOR_RESET (SCRIPT) | 0x232797B2C6C7D147 | 0x04461FA0 | () | **confirmado no arquivo** | zera um índice global; usada no levantamento de scripts (a cada 5 s). |
| SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID (SCRIPT) | 0x817C8283C31C04E9 | 0x04461F50 | () -> int id (0 = fim) | **confirmado no arquivo** | levantamento de scripts. |
| GET_NAME_OF_SCRIPT_WITH_THIS_ID (SCRIPT) | 0xCA4D7C2F8DB34762 | 0x0445E410 | (int id) -> Hash 32 bits | **confirmado no arquivo** | levantamento de scripts; lê thread+0x2b8. |
| TERMINATE_THREAD (SCRIPT) | 0xBF15E5AD7812AD51 | 0x04468B10 | (int id) | **confirmado no arquivo** | só para scripts cujo nome está em cru_matar (lista vazia por padrão); nunca para o script em que o nosso gancho está rodando. |
| _REQUEST_THREAD_EXIT (SCRIPT) | 0xA8529B93821B9BCE | 0x04461290 | (int id) | DESCONHECIDO (travada) | PERIGO: chega em 0x00A54D90 (handler do script chamador), o mesmo padrão do crash de SET_ENTITY_AS_MISSION_ENTITY. **Padrão do crash.** |
| SET_MISSION_FLAG (MISC) | 0x37A6A63FE57FA549 | 0x03E90DF0 | (BOOL) | DESCONHECIDO (travada) | grava 1 byte global; não se sabe qual valor ajuda (no GTA V, 1 é que segura eventos aleatórios). |
| _MARK_GAME_MODE_FOR_EXIT (MISC) | 0x669E392E14195EE9 | 0x03C0F620 | () | DESCONHECIDO (travada) | efeito no modo história não medido; pode derrubar a sessão. |
| GET_ID_OF_THIS_THREAD (SCRIPT) | 0x9410969FAAADA3CB | 0x04468FF0 | () -> int | DESCONHECIDO (travada) | não usada: o id do script atual é lido direto de thread+0x348. Usa o script atual. |

### Ícones do minimapa (`cru_blips`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| _SET_BLIP_TYPE_ENABLED (MAP) | 0xF2E464A4CC623307 | 0x044C2B70 | (Hash tipo, BOOL) | DESCONHECIDO (travada) | faltam os hashes dos tipos de blip (tabela montada em tempo de execução). |
| _SET_SHOW_MINIMAP_OVERRIDE (MAP) | 0xA1EA197B49682366 | 0x044C3CF0 | (BOOL) | DESCONHECIDO (travada) | grava 1 byte do minimapa (+0x488); não se sabe se 1 mostra ou esconde. |
| _SET_RADAR_CONFIG_TYPE (MAP) | 0x6E0415B22141DB98 | 0x044C3B40 | (Hash config) | DESCONHECIDO (travada) | só se conhece city (0xEEC15169, o normal); falta uma config sem ícones. |
| _GET_RADAR_BLIPS_BY_CATEGORY (MAP) | 0x85C1827BF34DD7A0 | 0x044BF400 | (8 ponteiros para arrays de script) | DESCONHECIDO (travada) | formato do array de script não medido. |
| _CLEAR_BLIP (MAP) | 0xD1E674FEFE46D735 | 0x044BCF00 | (int blip) -> BOOL | DESCONHECIDO (travada) | precisa de ids de blip (não temos como listar). |
| _SET_REGION_BLIP_DISABLED (MAP) | 0x5B5F6F49EEC1A08B | 0x044BCFB0 | (int id da região) | DESCONHECIDO (travada) | ids de região desconhecidos. |
| REMOVE_BLIP (MAP) | 0xB8555AB50D3C3625 | 0x044C2080 | (ponteiro para o blip) | DESCONHECIDO (travada) | PERIGO: chega em 0x00A54D90 (handler do script chamador). **Padrão do crash.** |
| DOES_BLIP_EXIST (MAP) | 0xBF7F4C4E327D05E8 | 0x044BDB20 | (int blip) -> BOOL | DESCONHECIDO (travada) | PERIGO: chega em 0x00A54D90. **Padrão do crash.** |
| _SET_OBJECTIVE_BLIP_ACTIVE (MAP) | 0x08D576189DCC9F68 | 0x044C3790 | (int blip, BOOL) -> BOOL | DESCONHECIDO (travada) | PERIGO: chega em 0x00A54D90. **Padrão do crash.** |

### HUD de missão e ajuda (`cru_hud`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| _CLEAR_CACHED_OBJECTIVE (UILOG) | 0xD884BE07200F2BE8 | 0x044BC7A0 | () | **confirmado no arquivo** | a cada 1 s; apaga o texto de objetivo guardado. |
| _UI_DESTROY_MISSION_HUD (HUD) | 0x450048896ACC781D | 0x044CC2B0 | () | incerto (células confirmadas no arquivo; efeito não) | a cada 1 s; fecha o HUD de missão se existir (no arquivo: não faz nada quando o ponteiro global é nulo). |
| CLEAR_FLOATING_HELP (HUD) | 0xB43236C66B9511CB | 0x04BC7A50 | (int, int) | DESCONHECIDO (travada) | os dois ints sem significado medido. |
| _STOP_ALL_HUD_MESSAGES_OF_TYPE (HUD) | 0xD462AAF772414BFB | 0x044BD000 | (int tipo) | DESCONHECIDO (travada) | tipos desconhecidos (um script passa 4). |
| _SET_MISSION_HUD_OBJECTIVE_VISIBLE (HUD) | 0xCFD6BFD1A35A78BB | 0x044CDBF0 | (BOOL) | DESCONHECIDO (travada) | só vale com o HUD de missão ativo; nome é palpite. |
| _DISABLE_PENDING_ITEMS_THIS_FRAME (HUD) | 0xAEB8E37D5C576D96 | 0x03E83BE0 | () | DESCONHECIDO (travada) | não se sabe o que some da tela. |

### Eventos aleatórios e cutscenes (`cru_eventos`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| _DISABLE_SHOCKING_EVENTS (EVENT) | 0x9E6374B199417259 | 0x03C07420 | (BOOL) | incerto (células confirmadas no arquivo; efeito não) | (1) a cada 2 s; grava 1 byte global. Desliga reação de pedestres a sustos, não é evento aleatório de roteiro. |
| _SET_SUPPRESS_AMBIENT_EVENTS (EVENT) | 0xE2FA57BA011ABD92 | 0x03C16390 | (BOOL) | incerto (células confirmadas no arquivo; efeito não) | (1) a cada 2 s; grava 1 byte global vizinho; nome é estimativa fraca. |
| _SELECT_WORLD_EVENT_ASYNC (MISC) | 0xDA34BB10F77B476C | 0x04A8DB90 | (int, Any, int) -> tarefa | DESCONHECIDO (travada) | é como o story000 sorteia eventos; usa o script atual; não há nativa para desligar o sorteio. Usa o script atual. |
| _CLEAR_FORCED_EVENT (MISC) | 0xD9EAEE483BF333D0 | 0x0445C860 | (Hash evento) | DESCONHECIDO (travada) | hashes de evento desconhecidos. |
| _IS_CUTSCENE_PLAYING (ANIMSCENE) | 0x5729033625EDA6F2 | 0x04BF56C0 | () -> BOOL | DESCONHECIDO (travada) | só leitura (já está no módulo entrada); não existe nativa de parar cutscene no catálogo. Usa o script atual. |

### Polícia e procurado (`cru_policia`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| GET_MAX_WANTED_LEVEL (PLAYER) | 0x1D4867B52FB3052E | 0x03E86760 | () -> int | **confirmado no arquivo** | lida uma vez, antes da primeira troca, e escrita no log (para poder voltar). |
| SET_MAX_WANTED_LEVEL (PLAYER) | 0x11DC91E6D75B42D3 | 0x03E90B70 | (int nível) | **confirmado no arquivo** | (0) a cada 2 s; grava um global. |
| SET_CREATE_RANDOM_COPS (PED) | 0xFDB2AC92EFD1974D | 0x04BD5F60 | (BOOL) | **confirmado no arquivo** | (0) a cada 2 s; grava 2 bytes globais. |
| GET_PLAYER_WANTED_LEVEL (PLAYER) | 0xF6740262543ACD06 | 0x03E885A0 | (Ped: 2 células) -> int | **confirmado no arquivo** | lida a cada 1 s. |
| CLEAR_PLAYER_WANTED_LEVEL (PLAYER) | 0x6D738559B1B46693 | 0x03E83400 | (Ped: 2 células) | **confirmado no arquivo** | só quando a leitura acima dá 1..6. |
| SET_POLICE_IGNORE_PLAYER (PLAYER) | 0x3CDC5451252F7504 | 0x03E90FF0 | (Ped: 2 células, BOOL) | **confirmado no arquivo** | (jogador, 1) a cada 2 s. |
| _SET_WANTED_SUPPRESSED (LAW) | 0xBD98CF676638B3A1 | 0x03E91E30 | (BOOL) | incerto (células confirmadas no arquivo; efeito não) | (1) a cada 2 s; no arquivo: bit 7 do byte de lei 0x0A1E8940. |
| _SET_ALL_POLICE_IGNORE_PED (LAW) | 0xCC94A82A03884C23 | 0x03E8FFC0 | (Ped: 2 células, BOOL) | incerto (células confirmadas no arquivo; efeito não) | (jogador, 1) a cada 2 s. |
| _SET_FORCE_SUPPRESS_INCIDENTS (LAW) | 0xD41C3E867A5D4652 | 0x03E90630 | (BOOL) | incerto (células confirmadas no arquivo; efeito não) | (1) a cada 2 s; bit 5 do mesmo byte. |
| _DISABLE_INCIDENTS_THIS_FRAME (LAW) | 0x6BB683296837DCDB | 0x03E83BA0 | () | incerto (células confirmadas no arquivo; efeito não) | todo quadro. |
| SET_DISPATCH_COPS_FOR_PLAYER (PLAYER) | 0x7042B9CCAD69C9EC | 0x03E90440 | (int, BOOL) | DESCONHECIDO (travada) | o 1º int não é o ped (1 célula só); significado não medido. |
| SUPPRESS_CRIME_THIS_FRAME (LAW) | 0x2A828C7687AE881B | 0x03E926E0 | (Ped: 2 células, Hash crime, int, int, int) | DESCONHECIDO (travada) | hashes de crime desconhecidos. |
| _SET_INVESTIGATIONS_SUPPRESSED (LAW) | 0x17F3890A33BB0E1C | 0x03E90930 | (BOOL) | DESCONHECIDO (travada) | nome é estimativa fraca; os scripts só usam em cutscene. |

### Trânsito e pedestres (`cru_transito`)

| Nativa | Hash | RVA | Células lidas do handler | Estado | Uso / por que está travada |
|---|---|---|---|---|---|
| SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME (VEHICLE) | 0x03D84ECC9F9C8B14 | 0x04A92990 | (float) | **confirmado no arquivo** | (0.0) todo quadro. |
| SET_RANDOM_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME (VEHICLE) | 0x6F1E15F3E06E2BBB | 0x04A90FD0 | (float) | **confirmado no arquivo** | (0.0) todo quadro. |
| SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME (VEHICLE) | 0xC729E2B501205689 | 0x04A908C0 | (float) | **confirmado no arquivo** | (0.0) todo quadro. |
| SET_PED_DENSITY_MULTIPLIER_THIS_FRAME (PED) | 0x20E10293D13ADD21 | 0x04BD8960 | (float) | **confirmado no arquivo** | (0.0) todo quadro. |
| SET_SCENARIO_PED_DENSITY_MULTIPLIER_THIS_FRAME (PED) | 0x5E3FC76785AA9EBC | 0x04BDB5E0 | (float) | **confirmado no arquivo** | (0.0) todo quadro. |
| SET_RANDOM_TRAINS (VEHICLE) | 0x817D5675EEA93911 | 0x04A90F80 | (BOOL) | **confirmado no arquivo** | (0) a cada 2 s. |
| SET_RANDOM_BOATS (VEHICLE) | 0xB1C924780BB2BB92 | 0x04A90F30 | (BOOL) | **confirmado no arquivo** | (0) a cada 2 s. |
| _SET_VEHICLE_DENSITY_MULTIPLIER_ON_ROADS_THIS_FRAME (VEHICLE) | 0x48E24B3273B0167D | 0x04A92940 | (float) | incerto (células confirmadas no arquivo; efeito não) | (0.0) todo quadro. |
| _SET_WANDERING_PED_DENSITY_MULTIPLIER_THIS_FRAME (PED) | 0x1DF591DA54F2AAC0 | 0x04BDBD40 | (float) | incerto (células confirmadas no arquivo; efeito não) | (0.0) todo quadro. |
| _SET_VEHICLE_DENSITY_MULTIPLIER_CAP (VEHICLE) | 0x5500241FDEFFE663 | 0x04A928F0 | (float) | incerto (células confirmadas no arquivo; efeito não) | (0.0) a cada 2 s; no arquivo: grava 2 floats globais (teto dos carros andando e dos estacionados); fica até fechar o jogo. |
| _SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_CAP (VEHICLE) | 0xE0650B81A99AC517 | 0x04A90870 | (float) | incerto (células confirmadas no arquivo; efeito não) | (0.0) a cada 2 s; grava 1 float global; fica até fechar o jogo. |
| _SET_MAX_AMBIENT_PED_DENSITY_MULTIPLIER (POPULATION) | 0x370CEFE995818886 | 0x04506C90 | (float 0..1) | incerto (células confirmadas no arquivo; efeito não) | (0.0) a cada 2 s; fica até fechar o jogo. |
| DISABLE_AMBIENT_ROAD_POPULATION (POPULATION) | 0x577DA37A39233D5C | 0x044FE260 | (BOOL, BOOL) | DESCONHECIDO (travada) | usa o script atual (o pedido fica preso ao script em que o gancho cair); os 2 BOOL sem significado medido. Usa o script atual. |
| _ENABLE_AMBIENT_POPULATION_TYPE (POPULATION) | 0xBEF170AE2373F20A | 0x044FE620 | (BOOL, int tipo 0..3) | DESCONHECIDO (travada) | o que é cada tipo não foi medido. |
| _CLEAR_AMBIENT_VEHICLE_POPULATION (VEHICLE) | 0xDDC1721536129101 | 0x03CCE090 | () | DESCONHECIDO (travada) | apagaria os carros que já existem; não se sabe se pega carros de jogadores. |
| SET_VEHICLE_POPULATION_BUDGET (VEHICLE) | 0x9A7EE6A1D6661AD0 | 0x03CD8BC0 | (int) | DESCONHECIDO (travada) | escala do valor desconhecida. |
| SET_DISABLE_RANDOM_TRAINS_THIS_FRAME (VEHICLE) | 0x178990082BD779FC | 0x04A8EFB0 | () (não lê nenhuma célula) | DESCONHECIDO (travada) | no arquivo o handler está vazio: não faz nada neste build. |
| _CLEAR_ALL_PED_POPULATION (PED) | 0x61911F28A157AEF7 | 0x04BC7700 | (BOOL, BOOL, BOOL) | DESCONHECIDO (travada) | PROIBIDA: apaga todos os peds do pool, inclusive os bonecos dos outros jogadores. |
| CLEAR_AREA_OF_PEDS (MISC) | 0x13EF4B1E67AE2185 | 0x04BC77D0 | (Vector3: 2 células, float raio, BOOL, BOOL, BOOL) | DESCONHECIDO (travada) | PROIBIDA: apaga peds por área, inclusive os bonecos dos outros jogadores. |

O que foi lido a mais no arquivo (além das células):
- `_SET_MOBILE_PHONE_STATE_FOR_PED(ped, -1)` (núcleo `0x04C1A250`) grava -1 no componente do celular
  e pula para `0x04C1A2F0` com (0, 0): o mesmo núcleo que `_DESTROY_MOBILE_PHONE_FOR_PED` chama.
- Iterador de scripts: `RESET` zera um índice global (`0x058856C0`); `GET_NEXT` anda numa lista global
  de threads e devolve o u32 em thread+0x348 (`0x01CD35B0`). Por ser global, a volta inteira é feita
  dentro de um único tick.
- `TERMINATE_THREAD(id)` (`0x03DE0EF0`): acha o thread numa tabela por id e chama o método virtual
  +0x50 dele; id 0 não faz nada. Não usa o script atual.
- `SET_MAX_WANTED_LEVEL`, `_SET_WANTED_SUPPRESSED`, `SET_CREATE_RANDOM_COPS`, `SET_MISSION_FLAG`,
  `_DISABLE_SHOCKING_EVENTS`, `_SET_SUPPRESS_AMBIENT_EVENTS`, os dois `_CAP`: só gravam globais.
- `_UI_DESTROY_MISSION_HUD` (`0x044D1790`): não faz nada se o ponteiro global do HUD é nulo.
- `SET_DISABLE_RANDOM_TRAINS_THIS_FRAME`: handler vazio neste build.

## Pedestres x bonecos dos outros jogadores

Os outros jogadores aparecem como peds criados pelo `puppet.rs`. Desligar pedestres não pode apagá-los.

- O que `cru_transito` usa só mexe em **densidade** (quantos novos o jogo cria). Nenhuma dessas
  nativas apaga ped que já existe. Isso foi lido no arquivo só até o handler e o primeiro nível
  (gravam números globais); **não foi visto no jogo** que um boneco criado sobrevive com densidade 0.
- Nunca usar (e um teste garante que não entram): `_CLEAR_ALL_PED_POPULATION` (percorre o pool
  inteiro apagando peds) e `CLEAR_AREA_OF_PEDS` (apaga por área). As duas apagariam os bonecos.
  `_CLEAR_AMBIENT_VEHICLE_POPULATION` fica travada pelo mesmo motivo (carros de jogadores, no futuro).
- Com `puppets = 1` e `spawn = 0` o client pega pedestres da rua emprestados. Sem pedestres não há
  o que emprestar: use `spawn = 1` (o client avisa no log).
- Os bonecos criados não são "mission entity" (não podemos chamar essa nativa). Se o jogo recolher
  peds sem dono quando a densidade é 0, os bonecos somem. É a primeira coisa a olhar no teste 3.

## O que NÃO volta sozinho

Trocar para `cru = 0` e dar `reload` para as chamadas, mas não desfaz o que ficou gravado: procurado
máximo 0, polícia ignorando o jogador, policiais/trens/barcos aleatórios desligados e (nível 2) os
tetos de densidade e as chaves de supressão. As de "todo quadro" voltam sozinhas em um quadro.
Jeito certo de voltar tudo: fechar e abrir o jogo. O log guarda o procurado máximo antigo
(`cru: policia: nivel maximo de procurado era N`).

## Ordem segura de testar (tudo numa abertura do jogo)

Não precisa fechar o jogo entre os passos: copie o `sixm-core.bin` novo para `VODKA\mods` uma vez,
mude o `sixm.ini` e escreva `NN reload` no `sixm-cmd.txt` (NN maior que o último). Só feche o jogo se
ele cair. Depois de cada passo mande o `sixm-client.log` (e o `crashes.log`, se cair).
Deixe `spawn = 1` e o `sixm-ghost` rodando desde o começo, para ter um boneco na tela.

1. **Só leitura e coisas leves.** `cru = 1`, `cru_missoes = 1`, `cru_celular = 1`, `cru_hud = 1`,
   e `cru_blips = 0`, `cru_eventos = 0`, `cru_policia = 0`, `cru_transito = 0`.
   Esperado no log: `cru: N nativas conferidas`, `cru: vai chamar: ...`, `cru: scripts rodando: ...`.
   No jogo: abrir o celular → fecha sozinho (`cru: celular aberto -> ...`). Ande 1 minuto.
   Guarde a linha `scripts rodando`: é a lista de onde saem os candidatos do passo 5.
2. **Polícia.** `cru_policia = 1` + reload. Atire na rua: não deve ganhar estrela. Log:
   `cru: policia: nivel maximo de procurado era N`.
3. **Trânsito.** `cru_transito = 1` + reload. Carros e pedestres novos param de aparecer (os que já
   estão perto podem ficar; ande ou dirija 2 quarteirões). **Olhe o boneco do outro jogador: tem
   que continuar lá e andando.** Se sumir: `cru_transito = 0`, reload, e avise.
4. **Incertas.** Uma parte por reload, nesta ordem: `cru_hud = 2`, `cru_policia = 2`,
   `cru_transito = 2`, `cru_eventos = 2`. Se algo estranho aparecer, a culpada é uma das nativas
   novas daquele reload (a linha `cru: primeira chamada de ...` diz quais).
5. **Encerrar scripts.** Só agora. Pegue UM nome/hash da lista do passo 1 (comece por um que só
   aparece quando há evento/missão por perto, nunca por `story000`, `gamemodes` ou `shared`, que
   parecem ser a base do jogo), ponha em `cru_matar`, reload. Um por vez. Se o jogo cair ou travar,
   esse script fica marcado como "não matar".
6. **Experimentos pelo console** (não precisam de reload; ver Receitas): minimapa e blips.

## Receitas: como medir o que está DESCONHECIDO

Console: `NN native <rva hex> <vezes> <hz> [células em hex]`; o resultado sai em `sixm-out-NN.txt`.

**Minimapa / blips**
1. `NN native 44c3cf0 1 1 1` (`_SET_SHOW_MINIMAP_OVERRIDE(1)`) e olhar o minimapa; depois
   `NN native 44c3cf0 1 1 0`. Se um dos dois esconde o minimapa ou os ícones, a nativa vira
   "confirmada" com esse valor.
2. Tipos de blip: segundo o vi-natives (não medido por nós) a tabela de tipos pertence a um
   gerenciador ligado ao global em RVA `0x074F8B28`. Ponto de partida: `NN rva 74f8b28 40`, seguir os
   ponteiros com `NN read <endereço> 400` até achar a tabela de hashes de 32 bits. Com a lista:
   `NN native 44c2b70 1 1 <hash> 0` (`_SET_BLIP_TYPE_ENABLED(tipo, 0)`) um por um, olhando qual
   ícone some. Nomes citados pelo vi-natives como exemplo: restrictedarea, wanted (hash não conferido).
3. Config do radar: segundo o vi-natives, `_SET_RADAR_CONFIG_TYPE` procura o hash numa tabela do
   singleton em RVA `0x074FC260` (tabela em +0x48, contagem em +0x50, itens de 0x48 bytes). Ler com
   `NN rva 74fc260 60` e seguir. Testar cada config com `NN native 44c3b40 1 1 <hash>`; voltar com
   `eec15169` (city).

**Celular não abrir (em vez de abrir e fechar)**
- Com o celular aberto, dar reload com `cru_missoes = 1` e comparar a linha `scripts rodando` com a
  de celular fechado: o script novo é o do celular → candidato a `cru_matar`.
- `_SET_PLAYER_MOBILE_PHONE_MODE(ped, modo)`: ler `_GET_PLAYER_MOBILE_PHONE_MODE` com o celular
  fechado/aberto/câmera para saber o que é 0, 1, 2 (precisa das 2 células do ped: usar o valor de
  `PLAYER_PED_ID`, `NN native 4504480 1 1`, como as duas primeiras células).

**Quais scripts são missão**
- A lista do passo 1 em três momentos: parado na rua, com um evento aleatório acontecendo, e dentro
  de uma missão. O que só aparece no 2º/3º momento é evento/missão.
- `SET_MISSION_FLAG`: o byte global fica em RVA `0x09E40E38` (`NN rva 9e40e38 1`). Ler parado e
  dentro de missão para saber qual valor é "sem missão".

**HUD**
- `_STOP_ALL_HUD_MESSAGES_OF_TYPE(tipo)`: com uma mensagem na tela, `NN native 44bd000 1 1 <número>` (os números das `_PLAY_HUD_MESSAGE_00..12`)
  e anotar qual tipo apaga qual mensagem. `CLEAR_FLOATING_HELP(a, b)`: idem com `4bc7a50`.

**Polícia / trânsito**
- `SET_DISPATCH_COPS_FOR_PLAYER(int, BOOL)`: com 1 estrela, `NN native 3e90440 1 1 0 0` e ver se a
  polícia para de chegar.
- `_ENABLE_AMBIENT_POPULATION_TYPE(0, tipo)`: `NN native 44fe620 1 1 0 <0..3>`, um tipo por vez,
  olhando o que some (carros, barcos, aviões, pedestres); religar com `... 1 <tipo>`.

**Cutscene**: continua como em `docs/entrada-direta.md` (não existe nativa de parar no catálogo).

## Sem história: o que o story000 manda e como barrar as missões (15/12, cru v38) — NADA rodou no jogo

### O que foi medido no arquivo (exe e95020b2...8993, objdump)
- **Toda largada de script passa por UM ponteiro** em `.data`, RVA `0x06C32278`. Usam esse ponteiro:
  `START_NEW_SCRIPT_WITH_NAME_HASH` (núcleo 0x03DDF4F0, `call [rip]` em 0x03DDF5CD),
  `_START_NEW_SCRIPT_WITH_DELEGATE` (0x02098C60; aqui o hash é o do PRÓPRIO script que chama, `[thread+0x2B8]`)
  e um caminho do motor (0x0362F000 → 0x03DEC100 `jmp [slot]`). Entrada: ecx = hash do nome, rdx = descritor
  de 0x28 bytes (+0 tipo 0 nome / 1 delegate). Saída: id do thread novo, **0 = não começou**.
- No arquivo o ponteiro vale 0x00004810 (`xor eax,eax; ret`); na partida o jogo grava a função real
  **0x029DE990** (0x029DEF3F). Ela mesma devolve 0 quando o script não existe ou não está carregado — então
  devolver 0 é um resultado que os chamadores já tratam.
- Fora do ponteiro: 0x02F5A23A chama a função real direto (objeto do motor com o hash em +0x1C). Não é barrado.
- `SET_MISSION_FLAG` (0x03E90DF0 → 0x03E95DE0) grava só 1 byte: RVA **0x09E40E38**; 30 lugares do código leem.
- `_REQUEST_THREAD_EXIT` (0x04461290 → 0x044815E0) grava thread+0x3A8 = 3 e +0x39D = 0. **Não** chama 0x00A54D90:
  a marca antiga de perigo era da função seguinte (0x04481650), que a busca antiga lia junto (não parava no `ret`).
  Agora está liberada (Confirmado).
- Thread: +0x410 (16 bytes) e +0x420 (u32) = GUID do programa (lidos pelo handler 0x03E921F0). VISE (não medido
  por nós): lançador e missão têm o mesmo GUID e +0x420 é o id da missão.
- Quem lança missão (VISE, testado por eles, não por nós): cada missão tem um script "lançador" que espera o
  jogador num gatilho; o **script principal da história** (story000) é quem começa a missão depois que o lançador
  chama um método dele. Os scripts (bytecode) não estão aqui, então os nomes exatos dos lançadores vêm do log.

### Chaves novas (todas desligadas por padrão)
```
# cru_matar_jeito = 0   # 0 TERMINATE_THREAD (antigo) | 1 só pede para sair (_REQUEST_THREAD_EXIT) | 2 pede, e encerra 5 s depois se não saiu
# cru_bloquear = 0      # 0 confere a lista a cada 5 s | 1 a cada tick | 2 + registra TODA largada de script no log | 3 + recusa largada dos nomes de cru_matar
# cru_missao_flag = 0   # 1 escreve no log o byte de missão | 2 também põe SET_MISSION_FLAG(1) a cada 1 s quando está 0
```
- `cru_bloquear` 1 precisa de `cru_matar` e `cru_matar_modo >= 1`. 2/3 trocam o ponteiro só depois de conferir na
  imagem viva: o `call [rip]` aponta para o slot, a função real começa com `56 48 83 EC 20 4C 8B 05`, e o slot tem a
  função real (se tiver outra coisa, não mexe). O `reload` devolve a função do jogo ao slot.
- Linhas novas no log: `cru: largada: <hash>(<nome>) [nome|delegate] -> thread id N`, `cru: largada RECUSADA: ...`,
  `cru: _REQUEST_THREAD_EXIT id N ...`, `... saiu N ms depois do pedido`, `... nao saiu em 5000 ms -> TERMINATE_THREAD`,
  `cru: missao: flag (RVA 0x09E40E38) = 0|1`, e na tabela `threads do jogo` aparecem `guid` e `saida` quando ≠ 0.

### Teste de UMA sessão (do mais seguro ao mais arriscado). Copiar `sixm-core.bin` novo; depois de cada troca no `sixm.ini`, `N reload`.
1. **Só olhar.** Acrescentar `cru_bloquear = 2` e `cru_missao_flag = 1`. Jogar 2 minutos e passar perto de um
   ícone de missão. Mandar o log: linhas `largada:` (quem começa script) e `missao: flag`.
2. **Pedir para sair.** `cru_bloquear = 1` + `cru_matar_jeito = 1` (lista de sempre). Ver se aparecem
   `saiu N ms depois do pedido`. Se nada sai, é porque esses scripts não olham o pedido.
3. **Pedir e depois encerrar.** `cru_matar_jeito = 2`. Esperado: `nao saiu em 5000 ms -> TERMINATE_THREAD` para os
   que não saíram. Andar, atirar, entrar num carro.
4. **Recusar na largada.** `cru_bloquear = 3`. Pôr em `cru_matar` os nomes/hashes que o passo 1 mostrou começando
   perto da missão (NUNCA `story000`, `regions`, `shared`, `gamemodes`). Esperado: `largada RECUSADA` e o ícone/
   missão não começa. Se cair: `crashes.log`, voltar para `cru_bloquear = 1`.
5. **Por último (pode mudar coisas do jogo):** `cru_missao_flag = 2`. Ver se missões e eventos param de começar
   (no GTA V esse byte = "tem missão rodando"). Se o celular, salvar ou o mapa pararem: voltar para 1.
Se o jogo cair em qualquer passo: mandar `crashes.log` + `sixm-client.log` e dizer em qual passo.
