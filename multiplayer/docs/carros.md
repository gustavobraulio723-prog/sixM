# Carros dentro do jogo (`carro.rs`) — NADA disto rodou no jogo ainda

Tudo desligado por padrão: `carros = 0`, `carros_remotos = 0` no `sixm.ini`.

## O que faz
- `N carro <modelo>` — carrega o modelo, cria o carro 5 m na frente do jogador, olhando para o mesmo lado,
  e põe o jogador no banco do motorista. Um carro por vez: pedir outro apaga o anterior.
  `<modelo>` = nome (`akane`, `stanierg2`...) ou `0x` + 16 dígitos hex.
- `N apagarcarro` — tira o jogador de dentro (se estiver) e apaga o carro. Só apaga carro que NÓS criamos.
- `N trancarcarro <n>` — `SET_VEHICLE_DOORS_LOCKED(carro, n)`; o log mostra o status da tranca antes e depois.
  `carro_trancar = n` no ini tranca logo depois de criar. O que cada número quer dizer NÃO foi medido.
- Com `carros = 1` o log diz, a cada mudança, em que carro e assento o jogador está (`carro: jogador num veiculo ...`).
- `carros_remotos = 1`: veículos criados pelo servidor (`CreateVehicle` em Lua; chegam no snapshot lv como
  `EntityKind::Vehicle` com o nome do modelo) aparecem no jogo, mudam de lugar quando o servidor muda, e
  somem quando o servidor apaga. No máximo 16. Jogadores remotos DENTRO de carros: o protocolo lv não diz
  em que carro/assento o jogador está, então isso ainda não existe.

Mudança de comportamento: objetos e peds do servidor não viram mais "boneco de jogador" (antes qualquer
entidade do snapshot ganhava um boneco).

## Medido no arquivo (exe SHA-256 e95020b2...8993, objdump, 2026-12-15)
Tabela em `crates/client/src/game.rs` (`mod carro`): RVA, hash, células lidas por cada handler.
- `_CREATE_VEHICLE_FROM_SETUP_ASYNC` 0x04A80260: 14 células (bloco de 0x60 + 1 + token). Devolve uma tarefa.
  O token vai para o mesmo resolvedor dos bonecos (0x0192D3C0).
- Hash dos nomes de modelo: MurmurHash3_x64_128 em 0x04F66DE0 (constantes conferidas; tabela de minúsculas em
  0x065B23B0). Nosso `carro::model_hash` bate com os 8 hashes que a VISE conferiu no jogo.
- 77 nomes de veículo da tabela da VISE achados no exe (`carro::MODELOS`; `true` = o hash aparece como constante).
- `DELETE_VEHICLE`: recebe PONTEIRO; o caminho que chama o "handler do script atual" só compara e pula, sem ler nulo.

## Vem da VISE (não medido por nós)
Valores do bloco de criação, hash do tipo da tarefa de veículo `0xB160382E3F59FF92`, layout da tarefa
(status +0x12 = 5 pronto, erro +0x20, entidade +0x28). Se a tarefa não mostrar o carro, procuramos com
`GET_CLOSEST_VEHICLE` (8 m, mesmo modelo).

## Teste de UMA sessão (sem fechar o jogo)
Copiar o `sixm-core.bin` novo para `VODKA\mods`. No `sixm.ini`: `carros = 1`. Depois `N reload`.
1. `N carro stanierg2` (sedã). Esperado no `sixm-client.log`: `modelo ... carregado`, `o jogo aceitou o pedido`,
   `novo veiculo ... no mundo`, `jogador DENTRO do carro`. Dizer se apareceu o carro e se está dentro.
   - `nenhum script deixou criar veiculo` = nenhum script tem o tipo da tarefa: mandar o log.
   - Não carregou: tentar `N carro akane`, `N carro sanchez` (moto), `N carro banshee`.
   - Se o jogo cair: mandar `crashes.log` e desligar `carros`.
2. Andar com o carro. Sair e entrar. O log mostra `carro: jogador num veiculo ... assento N` / `a pe`.
3. `N trancarcarro 2`, tentar entrar; depois `N trancarcarro 1`. Mandar as linhas `SET_VEHICLE_DOORS_LOCKED`.
4. Sentado no carro: `N apagarcarro`. Esperado: `_WARP_PED_OUT_OF_VEHICLE`, `DELETE_VEHICLE`, `sumiu (apagado)`.
5. (com o servidor base-6m) `carros_remotos = 1`, `N reload`, no chat `/car akane`. Deve aparecer um carro
   do servidor. Se cair, `crashes.log` e desligar `carros_remotos`.

## Jogador no carro e movimento melhor (`carros_jogadores`, `corpo`, `boneco_pulo`) — NADA rodou no jogo
Protocolo: extensão do estado do jogador (`crates/client/src/estado.rs`): o cliente manda no fim do `State`
(str8) modelo do carro (u64), assento, "motorista", posição/rotação/velocidade do carro e bits do corpo
(pulo 1, queda 2, ragdoll 4, mira 8). O servidor C++ guarda e repassa no snapshot com o bit `kExt` (0x80) só
para quem também manda extensão (clientes antigos não recebem o bit). Teste: `net_tests` (kExt) e
`lv_server::ghost_in_a_car_reaches_the_player_with_vehicle_and_seat` (servidor de verdade).

Medido no arquivo (objdump; busca de 4 níveis sem 0x00A54D90/0x04F61E80/0x04F61F00), tabela em `game.rs`:
GET/SET_ENTITY_ROTATION (radianos, ordem 2), GET_ENTITY_VELOCITY (-1 = corpo inteiro), SET_ENTITY_VELOCITY,
IS_PED_JUMPING/FALLING/RAGDOLL, IS_PLAYER_FREE_AIMING(0), TASK_JUMP. NÃO dá: agachar (IS_PED_DUCKING é stub,
sempre 0), tocar ragdoll ou mira no boneco (não há native no catálogo) — esses só aparecem no log.

Quem recebe: cria o carro do modelo (mesma criação do `N carro`), põe o boneco com SET_PED_INTO_VEHICLE
(motorista = `_GET_DRIVER_SEAT_INDEX` do carro; passageiro = o número que o outro leu), e a cada tick move
o carro 150 ms atrás das amostras (`carro_atraso`), com curva suave (Hermite), SET_ENTITY_ROTATION
(`carro_rot`) e SET_ENTITY_VELOCITY (`carro_vel`). Passageiro perto do carro de outro jogador com o mesmo
modelo entra no mesmo carro. Saiu do carro: `_WARP_PED_OUT_OF_VEHICLE` no boneco e o carro é apagado.
NÃO medido: se o rumo do SET_ENTITY_COORDS_AND_HEADING é o mesmo ângulo da rotação z; se o boneco
motorista tenta dirigir sozinho; se os números de assento do GET e do SET batem para passageiros.

### Teste de UMA sessão, sozinho com o fantasma
Copiar o `sixm-core.bin` novo para `VODKA\mods`. No `sixm.ini`: `puppets = 1`, `spawn = 1`, `walk = 1`,
`carros = 1`, `carros_jogadores = 1`, `corpo = 1`, `boneco_pulo = 1`. `N reload`.
1. Rodar `sixm-ghost.exe --carro akane` (servidor local ligado). No log: `carro: jogador N esta num akane`,
   `o jogo aceitou`, `novo veiculo`, `SET_PED_INTO_VEHICLE boneco`, `boneco ... sentado`. Dizer: o carro
   aparece? O boneco está dentro, no banco do motorista? O carro anda em círculo liso ou dá trancos?
   - Treme ou gira errado: `carro_rot = 0`, `N reload`. Ainda ruim: `carro_vel = 0`. Atrasado: `carro_atraso = 100`.
   - Se cair: `crashes.log`, e `carros_jogadores = 0`.
2. Fechar o fantasma e abrir de novo SEM `--carro` e com `--pulo 3`: o boneco deve sair do carro, o carro sumir,
   e a cada 3 s aparecer `TASK_JUMP no boneco` (dizer se ele pula de verdade).
3. Entrar num carro você mesmo (`N carro stanierg2`), dirigir. No log: `carro: mandando: num stanierg2 assento -1
   (motorista), rot ...`. Pular a pé e mirar: `mandando: a pe, corpo pulo` / `mira`. Mandar o log.


## v140 (2026-12-17): pendentes, sem chave, sem rastreador, combustível, GET_CLOSEST_VEHICLE, estado — NADA rodou no jogo

Fontes: `/home/claude/pesquisa-geral.md` (itens 1, 2, 8, 10 do top 10). ReVIved-MP e VI:MP são GPL: daqui só os fatos.
Tudo conferido por nós no exe e95020b2… (objdump, 2026-12-17); RVA/hash de natives batem na VISE e no NativeDB do ViceHook.

**Tabela de veículos pendentes (`carro_pendentes`, padrão 1).** ReVIved `docs/findings/a106-pending-set-overflow.md`:
gerente `[base+0x99AAD30]`, veículos em +0x3290 `{u32 cap 100, u32 contagem, u32 ids[100]}`; o 101º escreve em cima da
trava e o jogo trava 30 s e fecha. Conferido: 0x03F302F0 grava 0x64 em +0x3290; a pós-criação 0x00EE2BF0 termina com
`remove([0x99AAD30], veículo)` = 0x03F30D40 (22 primeiros bytes conferidos antes de chamar). O que fazemos (como o VI:MP
`pendingguard.h`): não criamos carro com 60+ na tabela (espera, linha a cada 5 s); um carro nosso ainda na tabela 3 s
depois de aparecer, ou antes de apagar, sai com o remove do jogo. **A pós-criação 0x00EE2BF0 NÃO é chamada**: ela recebe os
params do spawner do jogo (lê params+0x264/+0x644/+0x6C4) e nós não temos esse bloco; e o insert (`CREATE_VEHICLE_FROM_PARAMS`
0x02363CB0) só tem um chamador, dentro do spawner do jogo 0x00C2F900, o mesmo caminho que roda a pós-criação. Ou seja: os
nossos carros (async) provavelmente já saem da tabela sozinhos; a guarda é a rede de segurança. Objeto do carro:
0x00C51680(&ref) (bytes conferidos), id em +0x9C (`id & 0x3E0000 == 0x40000`).

**Sem chave / sem rastreador (`carro_sem_chave`, `carro_sem_rastreador`).** Kerosene (MIT) `research/vehicles/NOTES.md:140-204`
(visto no jogo por eles): SET_VEHICLE_DOORS_LOCKED(v,1) + 0xE0EF4FFB6A7C23C7(v,0) + 0xEF7185CF3B34C7C6(v,0) em 0, 1 e 4 s
(com `carro_trancar` escolhido não destrancamos); 0xBAF45734DD937C4E(v, item) com os 5 rastreadores + "tracker" em 0 e 4 s.
Só nos carros nossos e do servidor (não nas cópias dos carros de outros jogadores).

**GET_CLOSEST_VEHICLE (`carro_procurar_perto`).** Kerosene `research/visuals/NOTES.md:33-36`: crash 0xC0000005 logo depois do
load. Nosso uso é só o plano B para achar o carro recém-criado quando a tarefa não diz; agora só 10 s depois do personagem
existir (o relógio volta a zero quando PLAYER_PED_ID some, como num load) e 1 s depois do pedido. Antes disso só a tarefa.

**Combustível (`combustivel.rs`, sem chave de ini).** `SixmGetVehicleFuel()` -> fração 0..1, capacidade (nil fora de carro);
`SixmSetVehicleFuel(f)`; `SixmSetVehicleMinFuel(f)` (1.0 = infinito, 0.0 = normal). Kerosene `src/fuel.cpp` (visto no jogo).

**Estado do carro (`carro_estado`, só com `carros_jogadores = 1`).** O motorista manda, no fim da extensão do estado
(`estado.rs`, 11 bytes depois do bloco do carro, total 48 ≤ 64 = `kMaxExt`), portas abertas/quebradas, pneus, janelas,
lataria e motor (0..250) e o preset (componente de aparência 0x04E68150(id) +0x2E4, VI:MP `vehsync.h:20-25`). O servidor
não lê estes bytes (guarda e repassa): nada muda nele, e clientes v139 ignoram o fim. Quem tem a cópia: preset uma vez logo
depois de criar (Kerosene: só pega num carro novo), e a cada 0,5 s, se mudou, conserta/aplica o que difere (VI:MP `vehsync.h:279-318`).
Portas abertas/fechadas só depois do boneco sentado. Falta (não feito): luzes, sirene, buzina, rádio, peças avulsas (evento 19
do ReVIved), e estado dos veículos do servidor (`carros_remotos`: o protocolo lv não tem campo para isso).

### Linhas do log para olhar
- `carro: pendentes: ligado (...)` e `carro: pendentes: tabela agora N de 100` (no começo).
- `carro: pendentes: N veiculos nao terminados ... espera` / `espaco de novo` / `... tirado com 0x03F30D40`.
- `carro: 0x..:0x.. sem chave: ... ; status da tranca N` — dizer se o carro liga sem "Clone Key" e se some o ícone de rastreador.
- `carro: GET_CLOSEST_VEHICLE adiado: ...`.
- `combustivel: carro com X de Y (Z%)`, `combustivel: _SET_PETROL_LEVEL_FRACTION(...)`.
- `carro: estado do carro que dirigimos: ...`, `carro: _APPLY_VEHICLE_PRESET_BY_HASH(...) ... lido depois`,
  `carro: estado do carro do jogador N: K chamada(s) ...`.

## v157 (2026-12-18): criação pela fila do jogo (sem token de script) — `carro_fila`, `carro_sentar_servidor`

**Causa medida do `/car sultan` que não apareceu (log v156-carro):** `thread_proprio = 1` faz o `carro.rs` rodar só no
NOSSO thread (`hook.rs::modulos`), que não tem programa de script: `program_of` devolve 0 e o caminho antigo
(`token_for` -> `_CREATE_VEHICLE_FROM_SETUP_ASYNC`) nunca chega a olhar programa nenhum — daí
"0 programa(s) de script vistos" (os "TLS igual 10" vieram dos peds/roupa, que rodam no tick do script real).
Mesmo no tick real só rodam story000 e 0xf024c932 (lista branca do `cru`), e não sabemos se têm o tipo veículo.

**Correção:** `carro_fila = 1` (padrão) pede o carro direto na fila de criação 0x04ABE250, como o
`VISE::_CREATE_VEHICLE` (VISE, MIT: `core/src/vehicle_create.cpp`, `profiles/1.0.2.1.json` hooks.vehicle_create).
Medido por nós (capstone, exe e95020b2…): o padrão da VISE casa uma vez em 0x04ABE250; a função NÃO lê TLS nem
programa, faz as mesmas 3 checagens da native (0x04AB85F0/8720/8800, aceitam tarefa nula) e chama a mesma criação
0x007920B0. Status em *r8: 5 tomado; 1 fila ocupada; 2 posição/mundo; 3 modelo; 4 criação devolveu -1 (todos: tenta
de novo a cada 250 ms por 15 s). Pedido de 0xC0 bytes alinhado em 16 (`carro::pedido_fila`), 12 callbacks nulos.
Sem tarefa, o carro é achado por GET_CLOSEST_VEHICLE (8 m, mesmo modelo), ainda só 10 s depois do personagem existir.
Bytes conferidos antes de ligar: prólogo (24) e +0x66 (59, com os rel32 das 3 checagens). O caminho antigo continua
como reserva (`carro_fila = 0` ou bytes diferentes).

**Apagar:** [file] 0x01D291E0 (DELETE_VEHICLE) só apaga quando o dono de script do carro é o script que chama
(0x00A54D90); carro da fila não tem dono. Se depois de 1 s ainda existir: invisível + 200 m para baixo e esquecido
(não medido o que o jogo faz com ele lá). Carro do servidor que some (`/dv`): tira o jogador antes, idem.

**`/car` senta (`carro_sentar_servidor = 1`):** quando o jogador manda `/car` no chat, o primeiro carro do servidor
que aparecer a até 12 m dele em 20 s recebe o jogador no banco do motorista (mesmo `sentar_tick` do `N carro`).

### Linhas do log
- começo: `carro: fila: ligada (0x04ABE250, ...)` (ou `NAO tem os bytes medidos` / `DESLIGADA`).
- `carro: /car mandado; o proximo carro do servidor ...`
- `carro: fila 0x04ABE250 tomou o pedido (id 0x.., status 5) de sultan em x y z; sem tarefa: procurando com GET_CLOSEST_VEHICLE`
- ou `carro: fila 0x04ABE250 nao tomou agora: status N (...)` e, depois de 15 s, `a fila do jogo nao tomou o pedido em 15 s (ultimo: ...)`.
- `carro: novo veiculo 0x..:0x.. no mundo (GET_CLOSEST_VEHICLE, X s, ...)`, `carro: carro do servidor #N a D m depois do /car: pondo o jogador ...`,
  `SET_PED_INTO_VEHICLE assento -1`, `jogador DENTRO do carro`.
- `o carro nao apareceu em 12 s` = a fila tomou mas a busca não achou (mandar o log).

## v189 (2026-12-20): carros dos scripts do FiveM (menu de carros do ZTK) — NADA rodou no jogo

- **Nome do GTA V / addon -> GTA VI** (`carro::candidatos`): os 327 modelos do GTA VI (`carros_gta6.rs`, gerado da pesquisa;
  Kerosene `data/vehicles.txt`, MIT) ficam como estão; 733 nomes do GTA V vão para o parecido (`GTA5_PARA_GTA6`, escolha nossa
  por classe); nome desconhecido (addon do servidor, ex. `x5custom`) é tentado como está, depois a classe pelo pedaço do nome,
  depois o **kamacho** (visto no jogo, v175c). Hash joaat em decimal (servidor `CreateVehicle(joaat(nome))`) volta a nome pelos
  GetHashKey/joaat que os scripts do cliente fizeram, pela tabela do GTA V e pelos 327. O jogo recusou (IS_MODEL_A_VEHICLE = 0):
  próximo da lista. Log: `carro: veiculo do servidor #N modelo '...' -> tentar a, b`.
- **Servidor** (`online/script/citizen_prelude.inc`): `CreateVehicle(joaat('x'))` manda o nome `x` (se joaat/GetHashKey viu o nome);
  `TaskWarpPedIntoVehicle`/`SetPedIntoVehicle(ped, carro, assento)` mandam `__sixm:sentar [carro, assento]` ao jogador.
- **Cliente** (`fivem_cliente.lua`): `CreateVehicle` (handle 0x7E10xxxx; um carro por vez; no ponto pedido; NÃO senta),
  `TaskWarpPedIntoVehicle`/`SetPedIntoVehicle` (carro do script ou id do carro do servidor >= 1024; sempre banco do motorista,
  pelo SET_PED_INTO_VEHICLE já usado), `DeleteVehicle`/`DeleteEntity` (só o carro do script), `DoesEntityExist`/`GetEntityCoords`/
  `GetEntityHeading`/`GetEntityModel`/`IsEntityAVehicle` para carros do servidor (snapshot). Precisa de `carros = 1` (CreateVehicle
  do cliente) e `carros_remotos = 1` (carros do servidor) no `sixm.ini`.
- Não feito: placa/cor (sem nativa), preset de polícia, assento de passageiro, TASK_WARP_PED_INTO_VEHICLE (não medido),
  apagar carro com outra pessoa dentro.
