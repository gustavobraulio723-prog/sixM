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
