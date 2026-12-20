# Trazer uma base do FiveM para o multiSIX

> Estado em 20/12/2026 (v169). O que está aqui foi medido rodando o código real das bases no servidor do
> multiSIX (Linux, `leonida-server`). O lado do jogo (cliente) **não foi testado dentro do GTA VI**.

## Como fazer (dono do servidor)

1. Copie as pastas da base para dentro de `resources` do seu servidor (ex.: `resources/[qb]/qb-core`).
2. Ponha o nome dos recursos em `"resources"` no `server.json` (ou `ensure nome` no `server.cfg`).
3. Ligue o servidor. Não precisa instalar MariaDB/MySQL nem importar `.sql`:
   - o recurso `oxmysql` do multiSIX (pasta `[compat]/oxmysql`) já vem na base e usa um banco embutido
     (arquivo `database.sqlite` ao lado da pasta `resources`);
   - arquivos `.sql` na raiz de cada recurso (`qbcore.sql`, `es_extended.sql`...) são importados sozinhos
     na primeira vez. Para importar outro arquivo: `sixm_sql recurso/arquivo.sql` no console.

## O que foi medido no servidor

| Base (código real) | Resultado ao ligar |
|---|---|
| `qb-core` 1.3.0 | liga sem erro; outro recurso pega `exports['qb-core']:GetCoreObject()` e usa `Functions`, `Shared`, `Commands`, callbacks |
| `es_extended` 1.16.3 + `esx_lib` | liga sem erro (SQL importado, catálogo SQL e callbacks registrados) |
| `qbx_core` 1.24.1 + `ox_lib` | o código roda; a própria base para pedindo `ox_inventory` (dependência dela, igual ao FiveM) |

Arquivos `.lua` dessas bases e do vRP 2 (670 arquivos) passam pelo tradutor de sintaxe sem erro de compilação.

## O que o multiSIX passou a entender

- **Funções entre recursos**: `GetCoreObject()`, `getSharedObject()`, callbacks em `exports` e em `TriggerEvent` local.
- **Sintaxe do FiveM (CfxLua)**: `` `hash` ``, `+=` `-=` `*=` `/=` `..=`, `?.` e `?[`, `!=`, `/* */` (servidor, cliente e `load`).
- **Manifesto**: `'@outro/arquivo.lua'`, `provide`, dependências `/onesync`, `/server:N`, `/native:0x..`, `GetNumResourceMetadata`.
- **Citizen**: `promise`, `Citizen.Await`, `CreateThreadNow`, `ClearTimeout`, `SetInterval`, `msgpack`, `vector2/4`, `quat`,
  `joaat`/`GetHashKey`, `GetInvokingResource`, `IsDuplicityVersion`, `debug.traceback/getinfo`, `table.clone/type/create`,
  `string.strsplit/strjoin/strtrim`.
- **Banco**: `MySQL.query/single/scalar/insert/update/prepare/rawExecute/transaction` (+ `.await`), `MySQL.Async/Sync`
  (mysql-async), `exports.oxmysql:*`, `exports.ghmattimysql`. SQL do MySQL é convertido para SQLite
  (AUTO_INCREMENT, ON DUPLICATE KEY UPDATE, ENGINE=, KEY, ENUM, dumps do phpMyAdmin, `information_schema`).
- **Permissões**: `add_ace qbcore.god ...`, `add_principal player.5 qbcore.admin`, `IsPrincipalAceAllowed`.
- **Tabelas com números como chave** (`table.pack`, slots de inventário) chegam certas em eventos e exports.
- **Cliente**: exports com funções entre recursos, `provide`, `LoadResourceFile` (arquivos `.lua`/`.json` de `files`),
  `GetResourceState`, o mesmo Citizen do servidor, `os.time/date/clock`.

## v169: funções do FiveM no cliente (arquivo `multiplayer/crates/client/src/fivem_cliente.lua`)

Feitas em cima do que o multiSIX já mede no GTA VI (nenhuma nativa nova):
- **Carro**: `GetVehiclePedIsIn`, `IsPedInAnyVehicle`, `GetClosestVehicle` (perto de você), `SetVehicleDoorsLocked`,
  `GetVehicleDoorLockStatus`, `SetVehicleEngineOn`, `GetIsVehicleEngineRunning`, `SetVehicleFixed`, portas, vida do
  motor/lataria, combustível (`GetVehicleFuelLevel` 0..100). Só o carro em que você está e o mais perto.
- **Seu personagem**: `GetEntityHealth`/`SetEntityHealth` (0..200), `IsEntityDead`, `GetEntitySpeed`, `IsPedSwimming`.
- **Teclas**: `IsControlPressed/JustPressed/JustReleased` (+ `Disabled`), `DisableControlAction` — teclado padrão do
  FiveM no PC (E=38, G=47, F1=288...), só com a janela do jogo na frente e nenhuma tela com foco.
- **Textos**: avisos (`BeginTextCommandThefeedPost` ... `EndTextCommandThefeedPostTicker`) viram aviso no chat;
  ajuda (`BeginTextCommandDisplayHelp`) e texto 2D (`DrawText`) viram telas do multiSIX, redesenhadas a cada quadro.
- **Mapa**: `AddBlipForCoord`, `SetBlipCoords/Colour/Scale`, `RemoveBlip`, `SetBlipRoute`, `SetNewWaypoint`.
- **Sem efeito** (o multiSIX não tem): polícia/procurado, fade, HUD do GTA, modelos/animações carregam "na hora".
- **Qualquer outra nativa** (lista do GTA VI + as do GTA V que as bases chamam): avisa uma vez no log e devolve nil,
  em vez de derrubar o script com "attempt to call a nil value".

Medido fora do jogo: os 15 `client_script` do `qb-core` real carregam sem erro e outro recurso usa o `GetCoreObject()`.
**Não testado dentro do GTA VI.**

## v169: mensagens grandes

Antes, qualquer evento maior que ~2000 bytes se perdia no caminho (os dois lados leem pacotes de até 2048 bytes).
Agora eventos grandes vão em pedaços de 1200 bytes e são juntados do outro lado: servidor → jogador até 128 KB,
jogador → servidor até 64 KB.

## O que ainda falta (em ordem de importância)

1. Nativas que precisam de medição no GTA VI: texto 3D (posição do mundo na tela), `DrawMarker`, criar/apagar carro e
   ped pelo cliente, roupas por peça (`SetPedComponentVariation`), animações (`TaskPlayAnim`), câmeras de script,
   carros que não são o seu nem o mais perto.
2. Identificadores `discord:` e `fivem:` (não existem no multiSIX); `license2:` é a mesma conta do `license:`.
3. Conteúdo do GTA V dentro das bases (lista de carros, armas, roupas, coordenadas de Los Santos): precisa de
   configuração própria para o GTA VI.
5. Banco: funções raras do MySQL podem não existir no SQLite; o erro aparece no console com o SQL.

## Limites conhecidos do que foi feito

- Callback de função entre recursos roda na hora e não pode usar `Wait` dentro (igual a export).
- `a?.b()` quando `a` é nil dá erro (no FiveM devolveria nil); `a?.b` e `a?.b?.c` funcionam.
- O banco é local (SQLite). Não conecta em MariaDB externo.
- No cliente, função passada por `TriggerEvent` local para outro recurso não atravessa (por export, sim).

## Medido no jogo (v170c–v174c, 20/12/2026)

- Funciona no jogo: texto de ajuda, texto 2D e texto 3D do FiveM; blip criado por script (handle real); GetScreenCoordFromWorldCoord (true, perto do meio da tela); eventos grandes (30.000 letras); GetClosestVehicle + SetVehicleDoorsLocked (tranca 1→2→1) num kamacho.
- Nome de carro do GTA V (ex.: `adder`) não existe no GTA VI: IS_MODEL_A_VEHICLE = 0. Use nomes do GTA VI (kamacho, sanchez, bison…). Desde a v172 o log avisa isso.
- Vida do carro: o GTA VI dá 0..1; desde a v171 GetVehicleEngineHealth/BodyHealth devolvem 0..1000 como no FiveM.
- RESOLVIDO na v175c: carro criado pelo servidor. A busca GET_CLOSEST_VEHICLE com o modelo no filtro devolvia sempre 0 no GTA VI (medido v174c, com o carro a 4 m). Agora busca qualquer carro (flags 70, depois 0) e confere o modelo: o kamacho do servidor foi ligado 0,4 s depois do pedido.
- GetClosestVehicle de script: a primeira chamada liga a busca; o carro aparece alguns segundos depois (medido: ~9 s). Chame em laço (como os scripts do FiveM já fazem), não uma vez só.
