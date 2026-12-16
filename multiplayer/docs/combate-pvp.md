# Combate PvP (cliente `pvp.rs`) — NADA disto rodou no jogo

Servidor é a autoridade (`online/server/combat.cpp`): o cliente avisa o tiro (`Msg::Shot`), o servidor
confere arma, cadência, distância, mira e aplica o dano; manda `__lv:damage` / `__lv:death` / `__lv:respawn`.

## Medido NO ARQUIVO (exe SHA-256 e95020b2...8993, capstone, 15/12)
Células lidas no handler de cada nativa; árvore de chamadas (4 níveis) sem 0x00A54D90 (crash) nem thread atual.

| Nativa | RVA | Células |
|---|---|---|
| GET_ENTITY_HEALTH | 0x03C09F50 | (Entity c0 c1) -> int |
| GET_ENTITY_MAX_HEALTH | 0x03C0A3E0 | (Entity) -> int |
| _GET_PED_TOTAL_ARMOUR | 0x04BCDA20 | (Ped) -> **f32** |
| GET_SELECTED_PED_WEAPON | 0x04A85C40 | (Ped) -> int 32 bits |
| IS_PED_SHOOTING | 0x04BD1930 | (Ped) -> BOOL |
| GET_ENTITY_PLAYER_IS_FREE_AIMING_AT | 0x044FF1E0 | (u8 jogador: **0 = jogador local**, ponteiro p/ Entity 16 bytes) -> BOOL; só ped/veículo/objeto |
| SET_ENTITY_CAN_BE_DAMAGED | 0x03C13310 | (Entity, BOOL) |
| SET_ENTITY_HEALTH | 0x03C13BE0 | (Entity, int vida, Entity quem matou, BOOL, BOOL) — 7 células; BOOLs sem significado medido (mandamos 0) |
| CLEAR_ENTITY_LAST_DAMAGE_ENTITY | 0x03C063A0 | (Entity) |
| HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY | 0x03C0D1A0 | (Entity, Entity, BOOL, BOOL) -> BOOL |
| _SET_ENTITY_TARGETTABLE | 0x03C14EB0 | (Entity, BOOL, int ?) |
| GET_PED_RELATIONSHIP_GROUP_HASH | 0x04BCD6A0 | (Ped) -> Hash |
| SET_RELATIONSHIP_BETWEEN_GROUPS | 0x04BDB410 | (int, Hash, Hash) |

Fora do código (risco): SET_ENTITY_INVINCIBLE e SET_PED_RELATIONSHIP_GROUP_HASH chegam ao "thread atual"
(0x04F61E80) no 3º nível. PLAYER_ID devolve um **ponteiro** (não um número) e lê o thread atual.

Armas pelo servidor: FEITO em `armas.rs` (v48a, ver HANDOFF). Texto antigo: NÃO existe GIVE_WEAPON_TO_PED neste jogo. `_GIVE_WEAPON_TO_PED_WITH_OPTIONS`
(0x04A87F20): (Ped, struct de 48 bytes c2..c7, qword c8, int c9) -> qword — struct DESCONHECIDA.
`_REMOVE_PED_WEAPONS_OF_TYPE` (0x04A8C060): (Ped, int tipo) — tipo DESCONHECIDO. Nenhum código chama.

## Chaves do `sixm.ini` (tudo 0 por padrão; precisa `combat = 1` e `puppets = 1`, `spawn = 1`)
`combate_ler`, `combate_morto_em = N`, `combate_pvp = 0|1|2`, `combate_mira`, `combate_alvo = N`,
`combate_relacao = N`, `combate_aplicar`. Explicação em `crates/client/src/pvp.rs` (topo).
Log: linhas `combate: ...` no `sixm-client.log`.

## Receita — UMA sessão de jogo (copiar `sixm-core.bin`, trocar o ini e `N reload` a cada passo)
1. `combate_ler = 1`. Andar, cair de um lugar alto, pegar colete, trocar de arma 2x, morrer.
   Mandar as linhas `combate: local vida ...`. O valor de `vida` logo depois de morrer = `combate_morto_em`.
   Arma desarmado/arma A/arma B: os números vão para `server.json -> combat.weapons`.
2. `N spawn` (boneco de teste) + `combate_pvp = 1`. Atirar no boneco. Esperado: `boneco 65535 perdeu vida`.
   Se não perde vida: 3.
3. `combate_mira = 1`. Mirar e atirar no boneco: `acerto no boneco de teste (mira)`? Se a mira não "pega":
   `combate_alvo = 0` + reload, depois `= 1`. Anotar qual deixa mirar.
4. Ainda proibido? `combate_relacao = 5` (ódio no GTA V; aqui DESCONHECIDO) + reload. Anotar os grupos logados.
   Testar também pelo console: `N native 4bdb410 5 <grupo boneco> <grupo jogador>`.
5. Com dono + amigo (servidor real): `combate_pvp = 2`, `combate_morto_em = <passo 1>`, `combate_aplicar = 1`.
   Quem leva tiro deve ver a vida cair (`servidor -> vida local X; lida depois Y`) e morrer no 0.
6. Armas (só console, opcional): `N native 4a8c060 <ped c0> <ped c1> 0` e ver se a arma some; tentar 1, 2.

## v73c
Leitura do jogador local e respawn agora rodam no tick do script (`combat::vivo` em `combat.rs`), não mais por
`hook::run_native` com espera de 250 ms. Se o log ainda disser `combat: cannot read the local player: the last
script-tick reading is N s old`, o gancho não está rodando (ver a linha `perf:` -> ticks/s).

## Autosave (`sem_autosave = 0..2`, módulo `autosave.rs`) — candidato medido NO ARQUIVO, NÃO verificado no jogo
Medido no exe (SHA-256 e95020b2...8993): não existe nativa que ligue/desligue autosave. `_SAVEGAME_IS_AUTOSAVE_ENABLED`
(0x04461D20) lê o byte `objeto + 0x410` (função 0x0447F5E0; objeto = método virtual +0x48 de `[[RVA 0x0AAD3CE0]+8]`, só existe
em tempo de execução). `_REQUEST_SCRIPT_SAVE` (0x04461180 -> 0x044817F0) exige esse byte == 1 e o byte 0x09DF77C0 ("carga
pendente", NÃO é de desligar) == 0. `_REQUEST_AUTO_SAVE` (0x04460FB0 -> 0x04481C60) só olha 0x09DF77C0 e NÃO olha +0x410.
Não medido: quem dispara o autosave do próprio motor e se ele consulta +0x410. Detalhes no cabeçalho de `autosave.rs`.
- `sem_autosave = 1`: só log (`autosave: habilitado/enfileirado/pendente/salvando`, quando muda).
- `sem_autosave = 2`: também acha o objeto, loga o RVA do método virtual (+ 24 bytes) e escreve 0 em +0x410; `N reload` devolve o valor.
- Teste (uma sessão): `sem_autosave = 1`, reload, jogar até o ícone de salvar e ver se `salvando 1` aparece; depois `sem_autosave = 2`
  e repetir. Se `salvando`/`enfileirado` ainda aparecerem com o byte em 0, o motor NÃO respeita o byte: o autosave dele vem de outro caminho
  (próximo passo: `N scripts` durante o salvar, receita abaixo). Se o log disser `o jogo religou o byte`, algo reescreve +0x410.
Receita para achar o disparo do motor (se o nível 2 não bastar):
1. `entrada_sessao = 1` e jogar até aparecer o ícone de salvar; anotar a hora no log e o `saves=` das linhas `sessao:`.
2. `N scripts` logo antes e durante o salvar: qual script novo aparece (nome/hash) -> candidato para `cru_matar`.
3. No exe: procurar a string `SARC%04d` (contagem de saves na RVA 0x09DF77D0, já medida) e quem escreve o arquivo;
   pôr ponto de parada/despejo nas chamadas e ver qual nativa (catálogo VISE) chega lá.
Enquanto isso: o amigo deve usar o próprio save (ou copiar também a pasta do perfil), nunca só as pastas SARC.
