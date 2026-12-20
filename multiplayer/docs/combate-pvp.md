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
| _SET_ENTITY_TARGETTABLE | 0x03C14EB0 | (Entity, BOOL, int **máscara de bits**, v75) — `combate_alvo = 0` NÃO faz nada |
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

## v75 — PvP "por raio": dano sem o jogo deixar mirar no boneco — NADA disto rodou no jogo
Código: `crates/client/src/pvpraio.rs` (matemática pura, testada), `pvp.rs` (nativas, `Plano`, `pvpteste`), `cmd.rs`/`win.rs` (poucas linhas).
Protocolo: NENHUMA mensagem nova. O tiro vai como o `Msg::Shot` que já existe (`lv.rs`, `online/server/combat.cpp` decide arma, cadência, origem
a 4 m, alcance e mira a 2,5 m do centro do alvo) e o dano volta como `__lv:damage`/`__lv:death` para os dois. Com `protocol = sixm` (servidor Rust) não há
dano (o servidor Rust diz "authority (damage) not implemented"): `link.rs::send_shot` devolve `None`. `crates/server` e `crates/proto` NÃO foram tocados.

### Como funciona (tudo com `combate_* = 0` por padrão)
1. Quem atira (`combate_tiro = 1`, precisa `combat = 1`, `puppets = 1`): a cada ~10 ms lê `IS_PED_SHOOTING`; com o tiro ligado lê a câmera
   (`GET_GAMEPLAY_CAM_COORD` + `GET_GAMEPLAY_CAM_ROT(2)`) e a posição de cada boneco, e testa o RAIO da câmera contra a CÁPSULA do boneco
   (`pvpraio::escolher`: morto/protegido fora, alcance, meio campo de visão, margem). Acertou -> `Msg::Shot` com origem = posição do atirador
   (a câmera em terceira pessoa pode estar a mais de 4 m e o servidor recusaria) e direção = do atirador ao ponto de impacto.
2. Limites do lado do cliente: no mínimo `combate_taxa_ms` (150) entre envios, no máximo `combate_max_s` (8) por segundo, alcance
   `combate_alcance` (100 m), nunca em si mesmo (`win.rs`), nunca em quem o servidor diz morto/protegido (`pvp::vivo::vitals`), `u16::MAX`
   (boneco de teste) nunca vai ao servidor. O servidor continua conferindo tudo (e expulsa depois de 30 tiros inválidos: por isso a taxa é conservadora).
3. A vítima (`combate_dano = 1`): `__lv:damage` -> `APPLY_DAMAGE_TO_PED(ped local, dano_bruto, -1, 0 0, 0, -1)`; `__lv:death` -> dano
   maior que a vida (o jogo mata de verdade e cuida do "morto"); nunca age em ped que `IS_ENTITY_DEAD` já mostra morto. `dano_bruto` =
   dano do servidor × vida_max_lida / vida_max_do_servidor (arredonda para cima, no mínimo 1). `combate_colete = 1` também faz `SET_PED_ARMOUR`
   com o colete do servidor (escala 1:1 ASSUMIDA). Respawn: o que já existe em `combat.rs` (teleporte para o ponto do servidor).
   O caminho antigo (`combate_aplicar` + `combate_morto_em`, `SET_ENTITY_HEALTH`) continua igual.

### MEDIDO NO ARQUIVO (v75, capstone, exe e95020b2...8993; árvore de chamadas diretas de 4 níveis das novas NÃO chega a 0x00A54D90 nem ao thread atual 0x04F61E80; só chamadas diretas: virtuais não entram)
| Item | O que o exe mostra |
|---|---|
| Vida é int ou float? | **float** guardado no registro de saúde da entidade (`[reg+0x40]` atual, `[reg+0x38]` máximo; `0x002BA4E0`). `GET_ENTITY_HEALTH` = `vcvttss2si` (trunca) e **devolve 1 se a vida está em (0, 1)** (`0x05DAB190`). Sem escala fixa 100/200: o máximo é por entidade (se não há registro: 1000.0 por padrão, `0x002BA570`). |
| Valor de "morto" | `IS_ENTITY_DEAD` de ped no caminho comum (bit 0x10 de `[ent+0xB0]` desligado; o que esse bit significa NÃO foi medido): morto quando a vida (float) **< 0,001** (`0x00437550`, constante em `0x06159EC4`). Com o truncamento acima, `GET_ENTITY_HEALTH` lê **0** morto e **>= 1** vivo: `combate_morto_em = 0` (e as escalas ficam `vida / max`). `IS_PED_DEAD_OR_DYING` NÃO usa vida: usa um byte de estado de vida por entidade (`0x04E23920`) em {5, 6}. Falta ver no jogo (`pvpteste morte`). |
| `SET_ENTITY_HEALTH` BOOLs | Para ped o jogo **ignora c3..c6** (quem matou e os dois BOOLs só são usados no caminho de VEÍCULO, `0x03C273D0`). Vida negativa é recusada em silêncio. O ped usa só (Entity, int). |
| `SET_ENTITY_HEALTH` absoluto ou soma? | **Indício forte de absoluto, NÃO conclusivo**: o código zera o acumulador de cada camada de saúde e depois distribui o valor a partir da camada 0 (`0x0186A850` -> `0x008DC650`); camadas são ofuscadas (xor/rotações). `pvpteste` mede (`RESUMO SET_ENTITY_HEALTH ... ABSOLUTO/SOMA`). |
| `_SET_ENTITY_TARGETTABLE` 3º arg | **máscara de bits** (bits 0..11 ligam as "classes de quem pode mirar" 5..12, 0x16, 0x17, 0x1B, 0x1D; bit 12 faz outra coisa; `0x01DBF920`). Com BOOL = 0 a máscara diz de quais alvos travados se solta. `0` não liga NADA: use `combate_alvo = 4095`. O nome de cada classe NÃO é conhecido. |
| `SET_RELATIONSHIP_BETWEEN_GROUPS` | `(relação c0, grupo1 c1, grupo2 c2)` (`0x05E8EC60`): relação **> 5 é recusada** (valores 0..5, como no GTA V; que 5 = ódio é CONVENÇÃO, não medida). Grupo `0x252FF97D` e grupos com o bit 0x40 em `+0x148` são recusados. |
| `APPLY_DAMAGE_TO_PED` (NOVA no uso) | 8 células: `(Ped c0 c1, int dano c2, int c3, Entity atacante c4 c5, BOOL c6, int arma c7)` -> `0x04BE15B0`: o dano vai como float, `c3 == -1` pula uma busca, atacante 0 0 = ninguém, `c7 < 0` usa a arma 0x4C9EF866, e depois cria o evento de dano do jogo. Significado de `c3` e `c6`: NÃO medido (mandamos -1 e 0). Não passa por `SET_ENTITY_HEALTH`, então não depende de "absoluto ou soma" nem de "morto_em". |
| `SET_PED_ARMOUR` | `(Ped c0 c1, int c2)` -> `0x04BE2430`; unidade do colete NÃO medida (`_GET_PED_TOTAL_ARMOUR` devolve f32). |
| `IS_PED_SHOOTING` | lê o bit 1 do byte `+0xE58` do registro de estado do ped (`0x02144960`). Se o bit fica ligado 1 quadro ou durante a rajada: NÃO medido (`pvpteste mira` mede). Lemos a cada ~10 ms; o gancho roda 1300-2400 vezes/s. |
| Câmera | `GET_GAMEPLAY_CAM_COORD` () -> Vector3 (16 bytes nas células de resultado, de um bloco da câmera em `0x05073C10 + 0x1B0`); `GET_GAMEPLAY_CAM_FOV` () -> f32 (`+0x1D0`); `GET_GAMEPLAY_CAM_ROT(ordem)` -> Vector3 (radianos com ordem 2). **Qual componente da rotação é o giro: NÃO medido** (a conversão `0x01B4F1D0` é vetorizada; `pvpteste mira` escolhe entre as 24 leituras e o resultado vai em `combate_cam`). |
| `GET_PED_LAST_WEAPON_IMPACT_COORD` | `(Ped c0 c1, int c2 de 32 bits)` -> BOOL (`0x014F1FB0`): o 3º argumento NÃO é um ponteiro de 64 bits como no GTA V; nada chama. Ficou de fora: sem isso não há teste de parede entre atirador e alvo. |

### DESCONHECIDO (precisa do jogo)
Escala/limite do colete; se `APPLY_DAMAGE_TO_PED` mexe na vida 1:1 com o pedido e se o colete absorve; o que são `c3`/`c6` dele;
medidas reais da cápsula (padrão 0,35 m de raio, 1,0 m abaixo e 0,8 m acima da origem do ped: ASSUMIDO); eixo da câmera (acima);
duração do bit de tiro; osso de cabeça/membros (`combate_cabeca` é só altura); parede/obstáculo entre atirador e alvo (nenhuma sonda de
colisão medida); se o boneco morto (`pvpteste morte`) volta a viver; nomes das classes de `_SET_ENTITY_TARGETTABLE`.

### Receita de teste v75 (uma sessão, usuário PARADO ou andando pouco)
`sixm.ini`: `combat = 1`, `puppets = 1`, `spawn = 1`, `combate_teste = 1`, `combate_ler = 1` (todo o resto de `combate_*` em 0). Copiar o `sixm-core.bin`, `N reload`.
1. **`N pvpteste`** (20 s, parado). Cria o boneco de teste sozinho (65535, 2 m de você). Só ESCREVE no boneco, nunca em você. Ler as linhas `pvpteste:` do log:
   - `jogador local: vida A / max B ... IS_ENTITY_DEAD 0 ... IS_PED_DEAD_OR_DYING 0`: confirma int/escala (A e B são a vida do JOGO: se B = 1000 a escala é 1000).
   - `camera rot ordem 0/1/2 ... heading H`: ver qual número bate com o heading (em radianos ou graus).
   - `[set 3/4 do max] ... pedido P, antes X, depois Y` e `RESUMO SET_ENTITY_HEALTH no boneco: ABSOLUTO|SOMA|INDEFINIDO`.
   - `RESUMO APPLY_DAMAGE_TO_PED dano 10: vida 1000 -> 990 (tirou 10, 1.00x ...)`: se "tirou" = pedido, a conversão do servidor é só a regra de três; se 2.00x, dobrar.
   - `[colete 50]` e `[dano 30 com colete]`: o colete do boneco (f32) e se absorveu parte do dano.
2. **`N pvpteste mira`** (25 s): segure a mira (botão direito), gire a câmera devagar (esquerda, direita, cima, baixo) mirando num carro/pedestre/objeto
   (isso dá a verdade 3D) e atire umas 5 vezes. Linhas: `CAMERA melhor leitura da rotacao (ordem 2): combate_cam = 2,0,1,1 (erro medio X graus; melhor com outro yaw Y)`.
   Erro baixo (< 5 graus) e o "outro yaw" bem maior = confiável: copie para `combate_cam`. `IS_PED_SHOOTING: N subidas, duracao ligado min/media/max ms`.
3. **`N pvpteste raio`** (25 s): mire a câmera no boneco de teste e atire; erre de propósito 2 vezes. `tiro por raio acertou o jogador 65535 a X m da camera` nos acertos;
   nos erros `sem acerto ... 65535: Errou(0.8)` (quantos metros faltaram: se acerta "a olho" e o log diz que errou, aumente `combate_margem`/`combate_capsula`).
4. **`N pvpteste morte`** (estraga o boneco: depois `N reload`): linhas `[set 0]` e `[1 s depois do set 0]` dão a vida lida morta e se `IS_ENTITY_DEAD` virou 1
   (esperado: vida lida 0). Anote para `combate_morto_em`.
5. Dois jogadores, servidor `lv`: atirador `combate_tiro = 1`, `combate_ler = 1` (manda a arma na mão; sem ela o servidor usa a arma "desconhecida" com o dano padrão), `combate_cam = <passo 2>`,
   opcional `combate_tiro_log = 1`. Vítima `combate_dano = 1` (`combate_colete = 1` só depois de ver o passo 1). Esperado: atirador `tiro por raio acertou o jogador B`,
   `combate: tiro ao servidor: alvo B (raio)`, `combat: we hit player B for 25; their health 175`; vítima `combat: player A hit us for 25`, `servidor -> dano N`,
   `vida local X -> Y (lida na hora)`; na morte, `__lv:death` -> `Morte` e o jogo mostra o jogador morto; o servidor faz o respawn (já existente).

## Medições de 16/12/2026 (build 1.0.2.1 Xbox, uma sessão com o boneco do Oliveira)

- **Relação entre grupos não resolve.** `GET_RELATIONSHIP_BETWEEN_PEDS` (RVA 0x04BCE450) devolveu 2 nos dois sentidos antes e depois de
  `SET_RELATIONSHIP_BETWEEN_GROUPS`; os setters não mudaram a leitura (não entendido). Não vale insistir por esse caminho.
- **NOP do `jae` em RVA 0x9EC4A4 (6 bytes `0f838a010000`): não ajudou.** Não reaplicar.
- **O que funcionou: `combate_todos_inimigos = 1`** (`inimigos.rs`). A função em RVA 0x04FE0120 é o teste central "A é amigo de B?"
  (usada por `_IS_FRIENDLY_WITH_PED` 0x04BCF7A0 e por muitos outros chamadores). Trocar os 3 primeiros bytes (`41 57 41`) por
  `31 C0 C3` (`xor eax,eax; ret`) fez o jogador poder jogar granada no boneco e depois socar (relato do usuário, em jogo).
  Os 8 bytes originais (`4157415641554154`) são conferidos antes de escrever e devolvidos ao descarregar/recarregar o cliente.
  Não medido: efeito em NPCs da cidade, tiro com arma de fogo e dano em número.
- **Ainda aberto:** mirar com o botão direito no boneco mostra "CONVERSAR / ZOMBAR / JASON" em vez de travar a mira para bater.
  Não resolveram (sem efeito visível): `_BLOCK_ENTITY_INTERACTION` 0x04BC6DC0, `_PREVENT_ENTITY_INTERACTION` 0x03C0FDC0,
  `_SET_PLAYER_GREET_DISABLED_FOR_PED` 0x04BDB1A0 (args 2 e 3 são durações em ms), `_SET_BLOCK_ENTITY_FOR_PLAYER_INTERACTION` 0x04506440,
  `_DISABLE_PED_AMBIENT_INTERACTIONS` 0x044FE320, `_BLOCK_ENTITY_INTERACTIONS` 0x03C05DD0 (global).
- **Armas:** `arma weapon_pistol` foi recusada (nome fora da tabela de 168 entradas; o exe não tem nomes de arma em texto). O jogador tinha
  4 armas (0x25eae03c, 0x5595784f, 0xa120af7b, 0xeba4bbde); qual é pistola não foi medido.

## v190 (20/12/2026) — mata-mata: tiro -> dano -> morte -> crédito, ponta a ponta (testado em rede local, NÃO no jogo)
- Atirador: `combate_tiro` (raio da câmera x cápsula do boneco) -> `Msg::Shot`. Se a arma mudou desde o último loadout, o cliente manda
  o loadout ANTES do tiro (`combat::Local::arma_do_tiro`, `win.rs`): o servidor não recusa mais como "arma diferente" (30 recusas = expulso).
- Vítima (`combate_dano`): `APPLY_DAMAGE_TO_PED(ped, dano, -1, BONECO DO ATACANTE, 0, ARMA)` (layout do FasterMP, fato GPL); o dano é o que
  leva a vida do jogo até a do servidor (sem deriva de arredondamento); sobrou mais vida no jogo -> `SET_ENTITY_HEALTH(vida do servidor)`;
  morte do servidor com o jogo vivo -> `SET_ENTITY_HEALTH(0)`; vida do servidor que SOBE (cura, prêmio de kill, respawn) sobe a do jogo.
  Com `morte_instantanea` (morte.rs) o dano nunca mata no jogo (bloco do agente da morte, intacto).
- Servidor (`combat.cpp`): morte informada pelo jogo da vítima até 10 s depois de um acerto = abate do último atirador (VI:MP/FasterMP fazem
  igual). `announceDeath` (server.cpp) também dispara `baseevents:onPlayerKilled(killerId, {weaponhash, killerpos, ...})` ou
  `baseevents:onPlayerDied(-1, {x,y,z})`, source = vítima, como o baseevents do FiveM (ZTK metas/missões/sobrevivência contam por eles).
- Bonecos: `SET_PED_CAN_RAGDOLL(boneco, 0)` todo tick junto com o invencível (hash conferido na imagem viva): o tiro local não derruba mais o
  boneco que o servidor continua andando (ele não "some e reaparece").
- Testes: `cargo test -p sixm-client --lib pvp` (novos: 8 tiros matam e a vida segue o servidor; correção e morte forçada; cura/respawn);
  `LEONIDA_SERVER=... cargo test --test lv_server pvp_kill_end_to_end_through_the_online_server` (A mata B: 8 acertos, troca AK->M4 no meio,
  killer = A, arma M4, ped de B morto); `net_tests` "combate v190".
- Chaves (todas 0 por padrão; sem elas o comportamento é o de antes): `combate_vida_servidor = 1` (vida do jogo segue a do servidor +
  atacante/arma no APPLY_DAMAGE_TO_PED; precisa `combate_dano`), `combate_boneco_sem_ragdoll = 1` (precisa `boneco_invencivel = 1`),
  `combate_evento_fivem = 1` (`__lv:damage` -> `gameEventTriggered('CEventNetworkEntityDamage', {vítima, atacante, fatal, dano, arma,
  fatal, arma, 0...})` no Lua do cliente; entidade = id do jogador como `PlayerPedId()` do compat). Arma só vai ao jogo se estiver no
  catálogo do GTA VI (`armas_catalogo.rs`), senão -1. O crédito "último tiro em 10 s" e o baseevents do servidor valem sempre.
