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

