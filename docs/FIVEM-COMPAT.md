# Rodar bases do FiveM (ESX, QBCore/Qbox, vRP) no multiSIX

> Estudo feito em 18/12/2026 lendo o código do multiSIX (branch `nui-v112-exato`), o código do FasterMP
> (clone local no commit `f708917`, 19/12/2026) e o código público das bases. Nada de código foi mudado.
> O FasterMP é GPL-3.0: aqui só tem **fatos** sobre como eles fizeram, nenhum código copiado.
> Regra do projeto: nenhuma nativa, hash ou offset foi inventado. O que não foi medido está escrito como
> **"falta medir"**.

---

## 1. Resumo em 10 linhas

1. O multiSIX já fala a "língua" do FiveM no básico: `fxmanifest`, eventos, `exports`, threads, KVP, convars, ACE, state bags, deferrals, HTTP e NUI em HTML.
2. Mas **nenhuma base grande (ESX, QBCore, Qbox, vRP) liga hoje**. Nem o FasterMP roda ESX/QBCore/ox_lib: a própria documentação deles diz "não é possível".
3. Trava nº 1: **funções não passam entre recursos**. `exports['qb-core']:GetCoreObject()` e `exports.es_extended:getSharedObject()` devolvem uma tabela cheia de funções, e no multiSIX as funções viram `nil` no caminho.
4. Trava nº 2: **banco de dados**. As três bases usam `oxmysql` (`MySQL.*`), que é JavaScript (Node). O multiSIX só roda Lua e não tem banco nenhum.
5. Trava nº 3: **o Lua do FiveM tem "palavras a mais"** (`+=`, `?.`, `` `hash` ``, `/* */`). ESX novo, ox_lib e Qbox usam isso e o Lua 5.4 puro do multiSIX dá erro de sintaxe.
6. Trava nº 4: **o manifesto** não entende `'@ox_lib/init.lua'`, `'@oxmysql/lib/MySQL.lua'`, `provide 'qb-core'` nem dependências como `'/onesync'` e `'/server:10731'` (o servidor recusa ligar o recurso).
7. Trava nº 5: faltam peças do "Citizen": `promise`, `Citizen.Await`, `CreateThreadNow`, `msgpack`, `GetInvokingResource`, `IsDuplicityVersion`, `os` no cliente, `LoadResourceFile` no cliente.
8. Trava nº 6: eventos são JSON com limite de 8000 bytes, e tabelas com números como chave (ex.: `table.pack`, inventário por slot) chegam com chaves de texto. Isso quebra o Tunnel do vRP e o inventário.
9. No cliente, o multiSIX tem poucas nativas no nome do FiveM. Muitas já foram medidas e são usadas por dentro (carro, blip, arma, vida), mas os scripts ainda não as recebem com o nome do FiveM. Algumas nem existem no GTA VI (texto na tela, `DrawMarker`, mods de carro por índice, roupa por drawable).
10. Ordem recomendada: (A) funções entre recursos + sintaxe + manifesto + Citizen → (B) MySQL → (C) API de servidor que falta → (D) camada de nativas do cliente → (E) NUI. Com A+B+C, o **servidor** do QBCore e do ESX já sobe. O cliente vem aos poucos, nativa por nativa.

---

## 2. O que o multiSIX já tem (lido no código, não só na documentação)

Onde está: servidor em `online/script/runtime.cpp` (Lua de cada recurso), `online/server/resources.cpp`
(recursos e funções de jogador/entidade) e `online/server/platform.cpp` (state bags, KVP, convars, ACE, deferrals, HTTP).
Cliente em `multiplayer/crates/client/src/scripts.rs` (Lua 5.4 via mlua; `PRELUDE` e `PLATFORM_PRELUDE`).

| Área | Servidor (`server_script`) | Cliente (`client_script`) |
|---|---|---|
| Lua | Lua 5.4 puro (`third_party/lua`). Tem `base, coroutine, table, string, math, utf8, os` (sem `execute/exit/remove/rename/getenv`). **Sem** `io`, `debug`, `require`, `dofile`, `loadfile`, bytecode. | Lua 5.4 (mlua, `vendored`). Só `table, string, math, coroutine, utf8`. **Sem** `os`, `io`, `debug`. |
| Threads | `CreateThread`, `Citizen.CreateThread`, `Wait`, `SetTimeout`, `GetGameTimer`, `Citizen.Trace` | `CreateThread`, `Wait`, `SetTimeout`, `GetGameTimer` |
| Falta (Citizen) | `promise`, `Citizen.Await`, `Citizen.CreateThreadNow`, `ClearTimeout`, `msgpack`, `Citizen.InvokeNative` (dá erro de propósito) | igual ao servidor; `Citizen.InvokeNative` existe só para as nativas medidas |
| Eventos | `AddEventHandler`, `RemoveEventHandler`, `RegisterNetEvent`, `RegisterServerEvent`, `TriggerEvent`, `TriggerClientEvent` (-1 = todos), `TriggerLatentClientEvent` (= normal), `CancelEvent`, `WasEventCanceled`, global `source` | `AddEventHandler`, `RegisterNetEvent`, `TriggerEvent`, `TriggerServerEvent`, `TriggerLatentServerEvent` (= normal) |
| Formato e limite dos eventos | JSON, até **8000 bytes** por evento, 60 eventos/s por jogador | JSON, até 8000 bytes |
| Exports | `exports('x', fn)`, `exports.x = fn`, `exports.outro:x(...)`, `server_export` no manifesto. **Os argumentos e retornos passam por JSON: funções somem.** | `exports` entre recursos do cliente (chamada direta entre Luas, também copia valores) |
| Eventos do sistema | `onResourceStart/Stop`, `onServerResourceStart/Stop`, `playerConnecting` (com `deferrals.defer/update/done`, `setKickReason`), `playerJoining`, `playerDropped` | `onClientResourceStart/Stop` |
| Jogadores | `GetPlayers`, `GetNumPlayerIndices`, `GetPlayerName`, `GetPlayerPing`, `GetPlayerEndpoint`, `GetPlayerIdentifiers`, `GetNumPlayerIdentifiers`, `GetPlayerIdentifier`, `GetPlayerIdentifierByType`, `GetPlayerPed`, `DropPlayer`, routing buckets (`Set/GetPlayerRoutingBucket`, `Set/GetEntityRoutingBucket`) | `PlayerId`, `PlayerPedId`, `GetPlayerPed`, `GetPlayerServerId`, `GetPlayerFromServerId`, `GetActivePlayers`, `GetPlayerName` (todos emulados no Lua, não são nativas) |
| Identificadores | `license:<sha256>` (só quem entra pelo launcher), `name:`, `ip:`. **Não tem** `license2:`, `discord:`, `fivem:`, `steam:` | — |
| Entidades | `CreateVehicle`, `CreatePed`, `CreateObject`, `CreateObjectNoOffset`, `DeleteEntity`, `DoesEntityExist`, `Get/SetEntityCoords`, `Get/SetEntityHeading`, `Get/SetEntityRotation`, `GetEntityForwardVector`, `GetEntityModel`, `GetEntityType`, `GetAllVehicles/Peds/Objects`, `FreezeEntityPosition`, vida/colete (`GetEntityHealth`, `SetEntityHealth`, `GetPedArmour`, `SetPedArmour`, `ApplyDamageToPed`, `IsEntityDead`), `GetSelectedPedWeapon`, `GetVehiclePedIsIn`, `GetPedInVehicleSeat` | `DoesEntityExist`, `GetEntityCoords`, `GetEntityHeading` (só para jogadores) + funções `Sixm*` (carro, arma, roupa, vida, combustível, câmera) |
| State bags | `GlobalState`, `Player(id).state`, `Entity(id).state`, `state:set(k, v, replicado)`, `AddStateBagChangeHandler`, `GetStateBagValue`, `SetStateBagValue`, `GetPlayerFromStateBagName`, `GetEntityFromStateBagName` | cópia do que o servidor replica: `GlobalState`, `Player`, `Entity`, `LocalPlayer.state`, `AddStateBagChangeHandler` |
| KVP | `Set/GetResourceKvp*`, `NoSync`, `DeleteResourceKvp`, `FlushResourceKvp`, `StartFindKvp/FindKvp/EndFindKvp` (arquivo JSON por recurso) | igual, salvo no PC do jogador |
| Convars | `GetConvar`, `GetConvarInt`, `GetConvarFloat`, `GetConvarBool`, `SetConvar`, `SetConvarReplicated`, `SetConvarServerInfo` | `GetConvar*` (só os replicados com `setr`) |
| Permissões | `IsPlayerAceAllowed`, `IsPrincipalAceAllowed`, `add_ace`, `add_principal`, `remove_*`, `test_ace`, `RegisterCommand(..., restrito)`, `ExecuteCommand` | `RegisterCommand`, `ExecuteCommand`, `RegisterKeyMapping` (teclado) |
| Recursos | `GetCurrentResourceName`, `GetResourceState`, `GetNumResources`, `GetResourceByFindIndex`, `GetResourceMetadata`, `LoadResourceFile` (de qualquer recurso), `SaveResourceFile`, `StartResource`, `StopResource` | `GetCurrentResourceName` (sem `LoadResourceFile`) |
| server.cfg | lido: `ensure`, `start`, `exec`, `set`, `sets`, `setr`, `add_ace`, `add_principal`, `sv_*`, `load_server_icon` (os que não fazem nada são aceitos sem erro) | — |
| HTTP | `PerformHttpRequest` (até 16 ao mesmo tempo, resposta até 4 MB), `SetHttpHandler` | — |
| Manifesto | `fx_version`, `game`, `client_script(s)`, `server_script(s)`, `shared_script(s)`, `file(s)` com `*` e `**`, `ui_page`, `loadscreen`, `loadscreen_manual_shutdown`, `dependency/dependencies`, `map`, `server_export`, tudo em `stream/`. Diretivas desconhecidas (`lua54` etc.) ficam em `GetResourceMetadata`. **Não tem**: `@outro/arquivo.lua`, `provide`, dependências com `/` | — |
| NUI | — | `ui_page` em HTML real (WebView2 em processo separado, `multisix-nui.exe`), `SendNUIMessage`, `RegisterNUICallback`, `fetch`/`$.post` para `https://<recurso>/...`, `GetParentResourceName`, `SetNuiFocus`, `IsNuiFocused`, `loadscreen`, `ShutdownLoadingScreen(Nui)`. Falta `SetNuiFocusKeepInput` e `nui://` |
| Vetores | `vector3`/`vec3` (tabela com metatable: `+ - *`, `#`, `==`) | `vector3` (só `+ - #`). **Não tem** `vector2`, `vector4`, `quat` |
| Nativas do jogo | nenhuma (servidor não roda o jogo) | 44 na tabela `natives_table.rs`: 9 medidas no jogo (nível 1), 17 só conferidas no arquivo (nível 2), 18 bloqueadas (nível 0), ver `docs/NATIVES.md` |

---

## 3. Por base

### 3.1 ESX Legacy (`es_extended` 1.16.3)

Fonte: [fxmanifest do es_extended](https://raw.githubusercontent.com/esx-framework/esx_core/main/%5Bcore%5D/es_extended/fxmanifest.lua),
[fxmanifest do esx_lib](https://raw.githubusercontent.com/esx-framework/esx_core/main/%5Bcore%5D/esx_lib/fxmanifest.lua),
repositório [esx-framework/esx_core](https://github.com/esx-framework/esx_core) (clonado e lido).

**O que ela precisa para ligar**

- Recursos: `esx_lib` (novo, obrigatório), `oxmysql`, e no manifesto duas nativas de servidor pelo hash: `'/native:0x6AE51D4B'` e `'/native:0xA61C8FC6'` (o FiveM confere se existem).
- Manifesto: `lua54 'yes'`, `shared_scripts '@esx_lib/imports.lua'`, `server_scripts '@oxmysql/lib/MySQL.lua'` e `'@esx_lib/imports/catalog/bootstrap.lua'`, globs com `**`, `ui_page { ... }`.
- Sintaxe CfxLua: no `esx_core` há arquivos com `?.` (9), `+=` e afins (9) e hashes com crase (29).
- `require` estilo ox_lib (o `esx_lib/imports.lua` lê módulos com `LoadResourceFile` + `load`), `promise`/`Citizen.Await` (12 arquivos), `msgpack` (3 arquivos).
- O jeito de outros recursos pegarem o ESX: `exports['es_extended']:getSharedObject()` → tabela com funções.
- Servidor (mais usadas): `TriggerClientEvent`, `GetPlayerPed`, `DoesEntityExist`, `GetPlayerRoutingBucket`, `Player(src).state`, `Entity(e).state`, `NetworkGetEntityFromNetworkId`, `NetworkGetNetworkIdFromEntity`, `GetPlayerIdentifierByType` (padrão `license`, convar `esx:identifier`), KVP, `SetConvarReplicated`, `CreateVehicleServerSetter`, `SetEntityOrphanMode`, `CreatePedInsideVehicle`, `TaskWarpPedIntoVehicle`, `Set/GetVehicleNumberPlateText`, `GiveWeaponToPed`, `SetPedAmmo`, `SetGameType`, `SetMapName`, `PerformHttpRequest`.
- Cliente (mais usadas): `FreezeEntityPosition`, `IsControlPressed`, `SetEntityCollision`, `SetPedCoordsKeepVehicle`, `GetOffsetFromEntityInWorldCoords`, `RequestCollisionAtCoord`, `DoScreenFadeOut/In`, `AddTextEntry` + `BeginTextCommandDisplayHelp`, `SetDrawOrigin` + `DrawText` (texto 3D), notificações do feed, armas (`GiveWeaponToPed`, componentes, tinta), `NewLoadSceneStart`.

| | Já existe | Falta |
|---|---|---|
| Manifesto | globs, `ui_page`, `files`, `lua54` aceito | `@recurso/arquivo`, dependências `/native:`, carregar `esx_lib` antes |
| Lua | Lua 5.4 | sintaxe CfxLua, `promise`, `Citizen.Await`, `msgpack`, `debug.traceback` |
| Objeto compartilhado | `exports` | **funções atravessando exports** |
| Banco | — | `MySQL.*` (oxmysql) |
| Servidor | jogadores, state bags (inclui `Entity().state`), KVP, convars, ACE, routing bucket | `NetworkGetEntityFromNetworkId/…NetworkId…`, `CreateVehicleServerSetter`, `SetEntityOrphanMode`, `CreatePedInsideVehicle`, placa, `SetGameType/SetMapName`, `GetInvokingResource`, `IsDuplicityVersion` |
| Cliente | NUI HTML, `PlayerPedId`, `GetEntityCoords` | quase todas as nativas de jogo da lista acima (ver seção 6); texto 3D e feed precisam ser refeitos com a tela do multiSIX |
| Conteúdo | — | `skinchanger`/`esx_skin` usam roupa por drawable (não existe no GTA VI); carros e coordenadas do GTA V |

### 3.2 QBCore (`qb-core` 1.3.0) e Qbox (`qbx_core` 1.24.1)

Fontes: [fxmanifest do qb-core](https://raw.githubusercontent.com/qbcore-framework/qb-core/main/fxmanifest.lua),
[fxmanifest do qbx_core](https://raw.githubusercontent.com/Qbox-project/qbx_core/main/fxmanifest.lua),
[fxmanifest do ox_lib](https://raw.githubusercontent.com/communityox/ox_lib/master/fxmanifest.lua),
[init.lua do ox_lib](https://raw.githubusercontent.com/overextended/ox_lib/master/init.lua),
[fxmanifest do ox_inventory](https://raw.githubusercontent.com/overextended/ox_inventory/main/fxmanifest.lua) (repositórios clonados e lidos).

**QBCore precisa**

- Só `oxmysql` como dependência (`'@oxmysql/lib/MySQL.lua'`). É a base **mais fácil**: Lua quase puro (só 2 arquivos com `+=`, 3 com crase).
- Outros recursos fazem `local QBCore = exports['qb-core']:GetCoreObject()` → tabela com funções (trava nº 1).
- Callbacks (`QBCore.Functions.CreateCallback/TriggerCallback`) são feitos com eventos comuns: funcionam.
- Servidor: `TriggerClientEvent` (muito), `GetPlayerPed`, `GetEntityCoords`, `IsPlayerAceAllowed`, `DropPlayer`, `ExecuteCommand`, `GetPlayerIdentifierByType('license')`, `Player(src).state`, `SetPlayerRoutingBucket`, `CreateVehicle`/`CreateVehicleServerSetter`, `NetworkGetNetworkIdFromEntity`, `NetworkGetEntityOwner`, `GetInvokingResource`, `GetAllVehicles/Peds/Objects`. SQL usa `JSON_EXTRACT`/`JSON_UNQUOTE` (MySQL de verdade).
- Cliente: `SetVehicleMod/GetVehicleMod` (QBCore.Functions.Get/SetVehicleProperties, ~100 chamadas), `PlayerPedId`, `GetEntityCoords`, `GetGamePool`, `SetPedCoordsKeepVehicle`, texto 3D (`SetTextFont`… `DrawText`), partículas, `GetStreetNameFromHashKey`, `GetGroundZFor_3dCoord`.
- `PlayerData` (com itens) é mandado inteiro ao cliente num evento: passa fácil de 8000 bytes.

**Qbox precisa (além do que o QBCore precisa)**

- `ox_lib` (obrigatório): `shared_scripts '@ox_lib/init.lua'`, metadado `ox_lib 'locale'`, e o `init.lua` usa `?.`, `msgpack.setoption`, `IsDuplicityVersion`, `GetResourceState`, `exports.ox_lib:hasLoaded()`, `Citizen.CreateThreadNow`, `LoadResourceFile` + `load` (para `lib.xxx` e `require`), `GetNumResourceMetadata`/`GetResourceMetadata(res, chave, índice)`, `GetGameName`, `table.create`, `GetPlayerFromIndex`.
- Dependências `'/server:10731'` e `'/onesync'` (hoje o multiSIX tenta achar um recurso com esse nome e **falha**).
- `provide 'qb-core'`: os scripts antigos chamam `exports['qb-core']` e o Qbox responde no lugar.
- Identificador `license2` (49 usos no `qbx_core`), mais `discord`, `fivem`.
- `require` em 29 arquivos, `?.` em 7, `+=` em 11, crase em 11.
- `ox_inventory` (padrão do Qbox): `ox_lib`, `oxmysql`, `/onesync`, NUI em React (`web/build/**`), `use_experimental_fxv2_oal` (diretiva que só muda desempenho; pode ser ignorada).

| | Já existe | Falta |
|---|---|---|
| Manifesto | globs, `ui_page`, `files` | `@ox_lib/init.lua`, `@oxmysql/lib/MySQL.lua`, `provide`, dependências `/server:`, `/onesync`, `GetNumResourceMetadata` |
| Lua | Lua 5.4 | sintaxe CfxLua (Qbox/ox_lib), `promise`, `Citizen.Await`, `CreateThreadNow`, `msgpack`, `table.create`, `debug.getinfo` |
| Objeto compartilhado | `exports` | funções atravessando exports |
| Banco | — | `MySQL.*` com `JSON_EXTRACT`, `JSON_VALUE` |
| Servidor | quase tudo de jogador/ACE/state bag/routing | `license2`, `GetInvokingResource`, `NetworkGetEntityOwner`, `NetworkGetNetworkIdFromEntity`, `CreateVehicleServerSetter`, `GetPlayerFromIndex`, `DoesPlayerExist` |
| Eventos | JSON | eventos maiores que 8000 bytes; chaves numéricas esparsas |
| Cliente | NUI HTML | mods de carro (não existem assim no GTA VI), texto 3D, `GetGamePool`, partículas, roupas (`qb-clothing`/`illenium-appearance` usam drawables) |

### 3.3 vRP (vRP 2 e bases "creative"/vRPEX do Brasil)

Fontes: [vRP-framework/vRP](https://github.com/vRP-framework/vRP) (README, `vrp/fxmanifest.lua`, `lib/utils.lua`, `lib/Tunnel.lua`, `lib/Proxy.lua`, `base.lua`, lidos no clone),
[resumo de bases Creative v5/vRPEX](https://www.skills.sh/proelias7/fivem-skill/vrp-framework) (Lua 5.4, Proxy entre recursos do servidor e Tunnel entre cliente e servidor).

**O que precisa**

- `module("vrp", "lib/Tunnel")` / `module("vrp", "lib/Proxy")`: lê o arquivo de **outro recurso** com `LoadResourceFile` e roda com `load`, no servidor **e no cliente**. Usa `debug.traceback`.
- Proxy (servidor ↔ servidor) e Tunnel (cliente ↔ servidor) são só eventos + `Citizen.CreateThreadNow` + `Citizen.Await`/`promise`. Mandam `table.pack(...)` (tem o campo `n`): **hoje isso chega do outro lado com chaves em texto** ("1", "2", "n") e o `table.unpack(args, 1, args.n)` quebra.
- Banco: vRP 2 tem "drivers" de banco separados ([vRP-db-drivers](https://github.com/vRP-framework/vRP-db-drivers)); as consultas usam várias instruções numa chamada (`INSERT ...; SELECT LAST_INSERT_ID()`) e `UNHEX`. As creative modernas usam `oxmysql` (não conferido linha a linha aqui).
- Identificadores: `GetPlayerIdentifiers` (vRP 2 guarda todos; muitas bases BR usam `steam:` ou `license:`).
- Cliente (vRP 2): `RequestIpl/RemoveIpl` (~80), `SendNUIMessage`, `DisableControlAction`, `IsControlJustPressed`, `DrawMarker`, blips, `GetDistanceBetweenCoords`, carros (`SetVehicleDoorsLocked`, mods), `NetworkSetTalkerProximity` (voz).
- vRP 2 é Lua quase puro: sem `?.`, sem `+=`, sem crase. O vRP 2 usa `msgpack` em 7 arquivos (salvar dados do usuário).

| | Já existe | Falta |
|---|---|---|
| Lua | Lua 5.4, `load` de texto | `debug.traceback`, `msgpack`, `promise`, `Citizen.Await`, `CreateThreadNow` |
| `module()` | `LoadResourceFile` no servidor (lê outros recursos) | `LoadResourceFile` no **cliente**, com os `files` `.lua` baixados |
| Proxy/Tunnel | eventos | `table.pack` / chaves numéricas chegarem certas |
| Banco | — | MySQL com várias instruções por chamada (`multipleStatements`) |
| Cliente | NUI, `RegisterKeyMapping` | IPLs, marcadores, blips, controles, voz por proximidade (o multiSIX tem voz própria) |

---

## 4. Como o FasterMP fez (só fatos, sem código)

Lido em `/home/claude/ref/FasterMP` (commit `f708917`): `crates/sixm-script/src/fivem.rs`, `fivem/prelude.luau`,
`fivem/manifest.luau`, `mods/sixm/src/fivem.rs`, `apps/sixm-server/src/resources/fivem.rs`,
`apps/sixm-server/src/database/*`, `docs/modding/fivem.md`, `docs/modding/database.md`, `docs/modding/reference.md`.

1. **Lua diferente**: eles rodam **Luau** (não Lua 5.4). Antes de rodar um arquivo do FiveM, um tradutor troca `` `nome` `` pelo hash Jenkins (joaat) e apaga `<const>`/`<close>`; as linhas ficam no mesmo lugar para os erros baterem. **Não** traduzem `+=` nem `?.` (o Luau já tem `+=`; `?.` não).
2. **Camada FiveM em Luau** (`prelude.luau`, ~1700 linhas, escrita a partir da documentação pública do FiveM): vetores 2/3/4, `promise`, `Citizen.Await`, `CreateThreadNow`, `ClearTimeout`, `math.type/tointeger`, um `debug` falso (`traceback`, `getinfo`), `collectgarbage` falso, `GetHashKey`/`joaat`, eventos, comandos, KVP, convars, state bags, deferrals, spawnmanager, `baseevents`, `chat:addMessage`.
3. **Avisa o que falta**: ao ligar o recurso, junta todos os nomes de função que o script chama e que não existem, e escreve numa linha só no console (servidor) e no F9 (cliente).
4. **Manifesto**: lê `fxmanifest.lua`/`__resource.lua` rodando o arquivo num ambiente onde toda palavra vira "diretiva"; plural vira singular; `*` e `**`; até 4096 arquivos. `@outro/arquivo.lua` **não** é carregado ("copie o arquivo").
5. **Banco**: `MySQL.*` (nomes do oxmysql e do mysql-async) e `exports.oxmysql:*`, mas por baixo é **SQLite por recurso** (ou PostgreSQL). Têm um tradutor de SQL do MySQL para SQLite (`translate.rs`, ~1300 linhas) e importam dumps `.sql`. Eles mesmos escrevem: "esses nomes sozinhos não fazem ESX ou QBCore funcionar".
6. **State bags**: `Player(id).state`, `LocalPlayer.state`, `GlobalState` (guardados como "dados do jogador 0"). `Entity(e).state` ainda não existe lá.
7. **Exports**: só entre recursos do mesmo lado, nunca pela rede.
8. **Nativas no cliente**: `Citizen.InvokeNative` é recusado ("funções do jogo não podem ser chamadas pelo hash"). Em vez disso, cada função do FiveM que eles suportam é reescrita por cima da API própria deles (ex.: `SetEntityCoords` do próprio jogador vira o teleporte deles; `SetPedIntoVehicle` vira o "sentar" deles). Entidades viram **números de uma tabela** (nenhum endereço do jogo chega no script); o modelo vira os 53 bits de baixo do hash de 64 bits do GTA VI.
9. **O que eles suportam no cliente** (lista do `mods/sixm/src/fivem.rs` + prelude): consultas (`GetEntityCoords/Heading/Rotation/Speed/Velocity/Health/MaxHealth/Model/Type`, `IsEntityA*`, `GetVehiclePedIsIn/Using/Entering`, `GetPedInVehicleSeat`, `IsVehicleSeatFree`, `GetOffsetFromEntityInWorldCoords`, `HasEntityClearLosToEntity`, shape tests, câmera, relógio, placa/combustível/classe do carro, `NetworkGetNetworkIdFromEntity`/`VehToNet`), blips (`AddBlipForCoord`, `AddBlipForRadius`, `SetBlipSprite/Colour/Scale/Alpha`, `RemoveBlip` — sprites e cores do GTA V **não** são traduzidos), waypoint, IPLs, fade de tela, procurado, animações do próprio jogador, controles (`IsControlJustPressed` e afins mapeados para a tecla do teclado que o GTA V usa, ex. 38 = E), `DisableControlAction` para pular/entrar/atacar/mirar.
10. **O que eles dizem que não dá**: ESX, QBCore, ox_lib; JS e C#; `stream/` (só texturas); `DrawText` (não faz nada); `SetPedComponentVariation`, `CreatePed`, `CreateObject` no cliente ("nada ainda"); modelos e coordenadas do GTA V não existem no GTA VI.
11. **Fonte das nativas**: segundo o contexto deste projeto, o FasterMP usa o Kerosene (MIT). O multiSIX já tem a licença do Kerosene em `multiplayer/crates/client/src/LICENSE-kerosene`, então dá para usar a **mesma fonte** sem copiar código GPL — e mesmo assim medir cada nativa no nosso build.

**Diferença importante para nós**: o multiSIX usa Lua 5.4 de verdade (igual ao FiveM), não Luau. Isso deixa
o caminho **mais curto** que o deles para rodar ESX/QBCore: o que falta é principalmente infraestrutura
(funções entre recursos, banco, manifesto, Citizen), não reescrever a linguagem.

---

## 5. Plano por etapas (o que destrava mais bases primeiro)

Tamanho: **P** = até 1 dia, **M** = 2 a 5 dias, **G** = 1 a 3 semanas. "Medir" = precisa testar algo dentro do jogo.

### Etapa A — Fundação (destrava as 4 bases; nada no jogo)

| # | O que fazer | Onde | Tamanho | Medir? |
|---|---|---|---|---|
| A1 | **Funções atravessando exports e eventos locais.** Quando um valor `function` (ou tabela com funções) sai de um recurso, guardar a função no dono e mandar uma "referência"; do outro lado, criar uma função que chama de volta o dono (no mesmo processo, na hora). Precisa valer para argumentos, retornos e campos dentro de tabelas (`GetCoreObject()`, `getSharedObject()`, `exports.oxmysql:query(sql, p, cb)`). Liberar a referência quando o recurso parar. | `online/script/runtime.cpp` (`toJson`/`pushJson`/`callExport`), `resources.cpp` (`onCallExport`, `trigger`); cliente `scripts.rs` (`__xcall`, `lua_to_json`) | M | não |
| A2 | **Chaves numéricas e buracos**: tabela com chaves inteiras não sequenciais (ex. `table.pack`, slots de inventário, `{[5]=x}`) deve voltar com chave **número**, não texto. Ex.: marcar no JSON as chaves que eram números e reconverter ao receber. | mesmos arquivos de A1 (servidor e cliente) | P | não |
| A3 | **Sintaxe CfxLua.** Duas opções: (1) trocar `third_party/lua` pelo LuaGLM da Cfx ([citizenfx/lua, branch `luaglm-548`](https://github.com/citizenfx/lua/tree/luaglm-548), Lua 5.4 com `+=`, `?.`, `in` unpacking, `/* */`, crase, `defer`, `vector2/3/4`, `quat`, `joaat`, `string.strsplit`) no servidor; no cliente o mlua precisaria compilar esse Lua também. (2) Um **tradutor de texto** antes do `load` (como o FasterMP fez, mas cobrindo `+=`, `-=`, `..=`, `?.`, crase, `/* */`). **Recomendado: (2) agora** (um tradutor só, escrito em Lua, rodando nos dois lados), e (1) depois se quiser os vetores nativos. Conferir a licença do LuaGLM antes (Lua e GLM são MIT; confirmar no repositório). | servidor `runtime.cpp` (`runChunk`, `load`), cliente `scripts.rs` (`exec`) | M | não |
| A4 | **Manifesto**: (a) `'@recurso/arquivo.lua'` em `shared/server/client_script(s)`: carregar o arquivo do outro recurso (e mandar ao cliente); (b) dependências que começam com `/` (`/server:`, `/onesync`, `/native:`, `/gameBuild:`) = tratar como atendidas (com aviso); (c) `provide 'x'` = `GetResourceState('x')`, `exports['x']` e `dependency 'x'` apontam para este recurso; (d) `GetNumResourceMetadata` e `GetResourceMetadata(res, chave, índice)`; (e) listas em `ui_page { ... }` já funcionam. | `online/server/resources.cpp` (`parseManifest`, `safeRelPath`, `startInner`, `onCallExport`), `scripts.rs` (download) | M | não |
| A5 | **Citizen que falta**: `promise` (lua-promises), `Citizen.Await`, `Citizen.CreateThreadNow`, `ClearTimeout`, `SetInterval/ClearInterval` (o ox_lib cria os próprios), `msgpack` (lua-MessagePack 0.3.3, MIT, igual ao FiveM), `json.null`, `debug.traceback`/`debug.getinfo` mínimos, `IsDuplicityVersion`, `GetInvokingResource`, `GetResourcePath`, `GetGameName` (`'fxserver'`/`'fivem'`), `GetHashKey`/`joaat` (ver nota da seção 6), `vector2/vector4/quat`, `table.create`, `os.time/os.date/os.clock` no cliente, `GetPlayerFromIndex`, `DoesPlayerExist`. | prelúdios: `runtime.cpp` (`kPrelude`), `platform.cpp` (`kPlatformPrelude`), `scripts.rs` (`PRELUDE`) | P–M | não |
| A6 | **`LoadResourceFile` no cliente**, lendo do cache os `files` do recurso (também `.lua` e `.json` de `files`, não só scripts) — o ox_lib e o `module()` do vRP precisam. | `scripts.rs` (`sync`, `wanted`, nova função) | P | não |
| A7 | **Eventos grandes**: subir o limite de 8000 bytes (dividir em pedaços na rede) para `TriggerClientEvent`/`TriggerServerEvent`; `TriggerLatent*` mandando aos poucos. | `resources.cpp` (`TriggerClientEvent`), `scripts.rs` (`__send`), `online/net` | M | não |
| A8 | **Relatório de "o que falta"** ao ligar um recurso (igual ao FasterMP): listar funções chamadas que não existem. Ajuda muito a portar. | servidor e cliente | P | não |

Resultado esperado da etapa A: `qb-core` e `ox_lib` carregam sem erro de sintaxe/manifesto; ainda param no banco.

### Etapa B — Banco de dados (`oxmysql` embutido)

| # | O que fazer | Onde | Tamanho | Medir? |
|---|---|---|---|---|
| B1 | Um recurso **`oxmysql` próprio do multiSIX** (em Lua + C++), com `exports.oxmysql:query/single/scalar/insert/update/prepare/rawExecute/transaction/execute/fetch/isReady/awaitConnection` e o arquivo `lib/MySQL.lua` (`MySQL.query`, `.await`, `MySQL.Async.*`, `MySQL.Sync.*`, `MySQL.ready`). O `lib/MySQL.lua` original do oxmysql é LGPL e só chama os exports, então dá para escrever o nosso a partir da documentação. | novo `online/server/mysql.cpp` + `server-data/.../oxmysql/` | G | não |
| B2 | **Motor**: recomendado falar com **MySQL/MariaDB de verdade** (o dono do servidor instala, como no FiveM) via um cliente C (ex. MariaDB Connector/C, LGPL, ligado dinamicamente). Assim os `.sql` das bases e `JSON_EXTRACT`, `ON DUPLICATE KEY`, várias instruções por chamada (vRP) funcionam sem tradutor. Alternativa (FasterMP): SQLite + tradutor de SQL — muito mais trabalho e nunca 100%. | `online/server` (thread própria, fila por recurso, resposta no tick) | G | não |
| B3 | Parâmetros `?`, `@nome`, `:nome`; `insertId`, `affectedRows`; `mysql_connection_string` por convar (`set mysql_connection_string "..."` no server.cfg, como no FiveM). | idem | (dentro de B1/B2) | não |

Resultado: **servidor do QBCore sobe e cria personagem**; servidor do ESX sobe junto com `esx_lib`.

### Etapa C — API de servidor que falta

| # | O que fazer | Onde | Tamanho | Medir? |
|---|---|---|---|---|
| C1 | Identificadores `license2:` (pode ser igual ao `license:`), e `discord:`/`fivem:`/`steam:` quando o launcher souber (senão ausentes). | `online/server/server.cpp` (lista de ids) | P | não |
| C2 | Rede de entidades: `NetworkGetNetworkIdFromEntity`, `NetworkGetEntityFromNetworkId`, `NetworkGetEntityOwner`, `NetworkGetFirstEntityOwner` (o id de entidade do servidor já serve de "net id"). | `resources.cpp` | P | não |
| C3 | Carros do servidor: `CreateVehicleServerSetter`, `SetEntityOrphanMode`, `CreatePedInsideVehicle`, `TaskWarpPedIntoVehicle`/`SetPedIntoVehicle` (manda o cliente sentar — o cliente já sabe, `carro.rs`), `Get/SetVehicleNumberPlateText` (guardar no servidor), `SetVehicleDoorsLocked` (o cliente já tranca). | `resources.cpp` + evento ao cliente | M | sim, placa no carro do GTA VI (falta achar) |
| C4 | `SetGameType`, `SetMapName` (só guardar/mostrar no launcher), `GetPlayerGuid`, `GetNumPlayerTokens`/`GetPlayerToken`. | `platform.cpp` | P | não |
| C5 | `GiveWeaponToPed`/`RemoveWeaponFromPed`/`SetPedAmmo` no servidor → evento para o cliente do jogador (o cliente já tem `armas.rs`). | `resources.cpp` | P | não |

### Etapa D — Camada de nativas do cliente com nomes do FiveM

| # | O que fazer | Onde | Tamanho | Medir? |
|---|---|---|---|---|
| D1 | **Tabela de entidades**: o script vê números; por dentro o número aponta para o handle de 2 células do GTA VI (como o FasterMP faz). Necessário antes de expor qualquer nativa que recebe/devolve entidade. | `scripts.rs` (`__invoke`, `Citizen.InvokeNative`) | M | não |
| D2 | Expor com nome do FiveM o que **já foi medido e é usado por dentro** (seção 6, coluna "usada por dentro"): ex. `FreezeEntityPosition`, `SetEntityHeading`, `SetEntityHealth`, `GetVehiclePedIsIn` (→ `GET_VEHICLE_PED_IS_USING`), `SetPedIntoVehicle`, `SetVehicleDoorsLocked`, `SetVehicleEngineOn`, `SetVehicleFixed`, `GetClosestVehicle`, `SetEntityVelocity`, `GetEntitySpeed`, blips (`AddBlipForCoord` → `BLIP_ADD_FOR_COORDS`), `ClearPedTasks`, `SetCurrentPedWeapon`. Começar só para o **próprio jogador** e carros perto, como o FasterMP. | `scripts.rs` (prelúdio FiveM no cliente) + módulos existentes (`carro.rs`, `veiculo.rs`, `blip.rs`, `armas.rs`) | G | sim, cada uma no nosso build |
| D3 | **Teclas**: `IsControlPressed/JustPressed/JustReleased` e `IsDisabledControl*` mapeando os números de controle do GTA V para teclas do teclado lidas pelo cliente (o cliente já lê teclas para `RegisterKeyMapping`); `DisableControlAction` para pular/atacar/mirar. | `scripts.rs`, `entrada.rs` | M | sim, `DISABLE_CONTROL_ACTION` está "desconhecido" em `cru.rs` |
| D4 | **Texto 3D e marcadores**: `DrawText3D` (helpers das bases), `DrawMarker`, `DrawLine`, `SetDrawOrigin` + `DrawText` não existem no GTA VI (não estão no catálogo). Desenhar pela tela do multiSIX (`tela.rs`) usando a posição na tela (`GET_SCREEN_COORD_FROM_WORLD_COORD`, já usado pelo módulo look). Notificações (`BeginTextCommandThefeedPost`…, `ShowNotification`) → `ShowNotification` do multiSIX. | `tela.rs`, `look.rs`, `scripts.rs` | G | sim, conferir a conversão 3D→tela |
| D5 | `GetGamePool('CVehicle'/'CPed'/'CObject')` e `GetEntitiesInRadius` (o `game.rs` já conhece o pool de peds). | `game.rs`, `scripts.rs` | M | sim |
| D6 | IPLs (`RequestIpl` → `STREAMING::REQUEST_IPL_HASH`, nomes de IPL do GTA V não existem), fade (`DoScreenFadeOut/In` → candidatas `_INITIATE_SCREEN_FADE_OUT`/`_REVOKE_SCREEN_FADE_OUT`), `NetworkResurrectLocalPlayer` (já usada por dentro). | `scripts.rs` + módulo novo | M | sim |
| D7 | `PlayerId()` e `GetHashKey`: **não** chamar `PLAYER_ID` (derruba o jogo nesta build, ver `chao.rs`) nem `GET_HASH_KEY` (devolve 32 bits; modelos do GTA VI são 64). Emular no Lua (`modelo::model_hash` em Lua). | `scripts.rs` | P | não |

### Etapa E — NUI das bases

| # | O que fazer | Onde | Tamanho | Medir? |
|---|---|---|---|---|
| E1 | `SetNuiFocusKeepInput`, `IsNuiFocusKeepingInput`, `nui://recurso/...` e `https://cfx-nui-<recurso>/...` para imagens (o ox_inventory usa `nui://ox_inventory/web/images/`). | `online/nui/nui_host.cpp`, `nui_html.rs` | M | não |
| E2 | Conferir páginas React/Vite (`web/build/**`) do ox_lib/ox_inventory e o `html/` do qb-core/es_extended com globs `**` baixados. | `scripts.rs` (`sync_pages`) | P | não |

### Etapa F — Conteúdo (não é código da plataforma)

As bases trazem listas do GTA V: carros (`sultan`…), coordenadas de Los Santos, armas, roupas por
drawable, mods de carro por índice. Isso **não tem como funcionar igual** no GTA VI: precisa de um pacote de
config para cada base (lista de carros/armas/lojas/garagens do GTA VI). Sugestão: um recurso `multisix-compat-data`
com essas listas e um "patch" de config para `qb-core/shared/vehicles.lua`, `es_extended/shared/config/weapons.lua` etc.

### Ordem que destrava mais rápido

1. A1 + A2 + A5 + A4 → **qb-core** carrega (sem banco).
2. B1 + B2 → **QBCore servidor funciona**; **ESX** junto (com A3 para a sintaxe e `esx_lib`).
3. A3 + A6 → **ox_lib / Qbox / ox_inventory** carregam; **vRP** (`module()` no cliente).
4. A7 + C1–C3 → login, personagem, carros do servidor sem erro.
5. D1–D4 → o lado do jogo (blips, teclas, texto 3D, carros) começa a aparecer de verdade.

---

## 6. Nativas do FiveM mais usadas e o status no GTA VI

Como a lista foi feita: contei as chamadas de função nos `client_script` de `qb-core`, `es_extended`,
`qbx_core`, `vRP 2` e `ox_lib` (coluna "Usos"; "—" = adicionada à mão por ser comum em outros scripts).
Para cada uma: o nome em MAIÚSCULAS foi procurado no catálogo VISE `natives.1.0.2.1.json` (mesmo nome, ignorando
o `_` do começo); depois no multiSIX: **liberada p/ scripts** (está em `natives_table.rs`, nível 1 = medida no
jogo, nível 2 = só conferida no arquivo), **bloqueada** (nível 0), **usada por dentro** (o cliente já chama em
algum módulo, mas o script não tem acesso), **falta medir** (existe no catálogo, ninguém mediu), **não achada no
catálogo** (o nome do GTA V não existe no GTA VI; às vezes há um equivalente com outro nome).

Resumo: das 165 da tabela, **97** existem no catálogo com o mesmo nome e **68** não existem. Só **11** estão
liberadas para scripts hoje; **41** já são usadas por dentro do cliente (é o caminho mais curto: só expor).

Notas que valem para várias linhas:
- O que está como "equivalente/observação" com outro nome (ex. `BLIP_ADD_FOR_COORDS`) foi tirado do próprio
  código do multiSIX ou do catálogo; tudo que diz "candidata" ou "falta medir" **não** foi testado.
- Funções que no FiveM são do runtime (eventos, NUI, KVP, `GetActivePlayers`, `GetPlayerServerId`…) não estão
  aqui: elas são da seção 2.

| FiveM | Usos | No catálogo VISE com o mesmo nome? | Status no multiSIX | Equivalente no GTA VI / observação |
|---|---|---|---|---|
| `SetVehicleMod` | 140 | não (nome não existe) | não achada no catálogo | GTA VI usa peças por item (`REMOVE_MOD_ITEM_FROM_VEHICLE`, `APPLY_VEHICLE_PRESET_BY_HASH`); índice de mod do GTA V não existe |
| `GetVehicleMod` | 95 | não (nome não existe) | não achada no catálogo | mods por índice do GTA V não existem (GTA VI usa peças por item) |
| `GetEntityCoords` | 65 | `ENTITY::GET_ENTITY_COORDS` | liberada p/ scripts (nível 1) |  |
| `GetPlayerPed` | 64 | `PLAYER::GET_PLAYER_PED` | falta medir | emulado no Lua (`GetPlayerPed(-1)` = id do jogador) |
| `RequestIpl` | 47 | não (nome não existe) | não achada no catálogo | `STREAMING::REQUEST_IPL_HASH` (catálogo, falta medir) |
| `DisableControlAction` | 44 | `PAD::DISABLE_CONTROL_ACTION` | usada por dentro (cru.rs, zerado.rs), não exposta |  |
| `PlayerPedId` | 35 | `PLAYER::PLAYER_PED_ID` | liberada p/ scripts (nível 1) |  |
| `RemoveIpl` | 31 | não (nome não existe) | não achada no catálogo | `STREAMING::REMOVE_IPL_HASH` (catálogo, falta medir) |
| `PlayerId` | 24 | `PLAYER::PLAYER_ID` | usada por dentro (primeira.rs), não exposta | PLAYER_ID derruba o jogo nesta build (chao.rs): emular no Lua |
| `DoesEntityExist` | 20 | `ENTITY::DOES_ENTITY_EXIST` | liberada p/ scripts (nível 1) |  |
| `FreezeEntityPosition` | 18 | `ENTITY::FREEZE_ENTITY_POSITION` | usada por dentro (dev.rs, npc.rs, protagonista.rs), não exposta |  |
| `IsDisabledControlJustReleased` | 17 | não (nome não existe) | não achada no catálogo |  |
| `DrawLine` | 17 | não (nome não existe) | não achada no catálogo | sem equivalente no catálogo; overlay |
| `ToggleVehicleMod` | 16 | não (nome não existe) | não achada no catálogo | mods por índice do GTA V não existem (GTA VI usa peças por item) |
| `SetPedCoordsKeepVehicle` | 16 | não (nome não existe) | não achada no catálogo | `ENTITY::_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` (nível 1) |
| `GetEntityHeading` | 15 | `ENTITY::GET_ENTITY_HEADING` | liberada p/ scripts (nível 1) |  |
| `SetEntityHeading` | 14 | `ENTITY::SET_ENTITY_HEADING` | usada por dentro (protagonista.rs), não exposta |  |
| `GetVehiclePedIsIn` | 13 | não (nome não existe) | não achada no catálogo | `PED::GET_VEHICLE_PED_IS_USING` (usada em carro.rs) |
| `SetModelAsNoLongerNeeded` | 11 | `STREAMING::SET_MODEL_AS_NO_LONGER_NEEDED` | falta medir |  |
| `SetEntityHealth` | 11 | `ENTITY::SET_ENTITY_HEALTH` | usada por dentro (dev.rs, game.rs, pvp.rs), não exposta | usada → `SixmDamage` (escala 0..200) |
| `GetEntityModel` | 11 | `ENTITY::GET_ENTITY_MODEL` | liberada p/ scripts (nível 2) |  |
| `IsToggleModOn` | 10 | não (nome não existe) | não achada no catálogo | mods por índice do GTA V não existem (GTA VI usa peças por item) |
| `IsControlPressed` | 10 | `PAD::IS_CONTROL_PRESSED` | falta medir | teclas: hoje só `RegisterKeyMapping` |
| `IsControlJustPressed` | 10 | `PAD::IS_CONTROL_JUST_PRESSED` | usada por dentro (cru.rs), não exposta | catálogo; em cru.rs com estado "desconhecido"; hoje o script usa `RegisterKeyMapping` |
| `SetEntityAsMissionEntity` | 9 | `ENTITY::SET_ENTITY_AS_MISSION_ENTITY` | bloqueada p/ scripts (nível 0) |  |
| `IsEntityAVehicle` | 9 | `ENTITY::IS_ENTITY_A_VEHICLE` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `HasModelLoaded` | 9 | `STREAMING::HAS_MODEL_LOADED` | liberada p/ scripts (nível 2) |  |
| `GetHashKey` | 9 | `MISC::GET_HASH_KEY` | falta medir | GET_HASH_KEY devolve 32 bits e os modelos do GTA VI são 64 bits: calcular no Lua (como `modelo::model_hash`) |
| `DoScreenFadeOut` | 9 | não (nome não existe) | não achada no catálogo | candidata `CAMERA::_INITIATE_SCREEN_FADE_OUT` (falta medir) |
| `GetPedInVehicleSeat` | 8 | `VEHICLE::GET_PED_IN_VEHICLE_SEAT` | usada por dentro (game.rs), não exposta |  |
| `SetVehicleNeonLightEnabled` | 7 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleFuelLevel` | 7 | não (nome não existe) | não achada no catálogo | `SET_PETROL_LEVEL_FRACTION` (combustivel.rs) → `SixmSetVehicleFuel` |
| `SetVehicleDirtLevel` | 7 | `VEHICLE::SET_VEHICLE_DIRT_LEVEL` | falta medir |  |
| `SetVehicleColours` | 7 | não (nome não existe) | não achada no catálogo | falta achar (pintura no GTA VI: ver FasterMP docs/vehicle-paint-sync.md, só como referência) |
| `SetCanAttackFriendly` | 7 | não (nome não existe) | não achada no catálogo |  |
| `NetworkSetFriendlyFireOption` | 7 | não (nome não existe) | não achada no catálogo |  |
| `NetworkGetEntityOwner` | 7 | `NETWORK::_NETWORK_GET_ENTITY_OWNER` | falta medir |  |
| `IsModelInCdimage` | 7 | `STREAMING::IS_MODEL_IN_CDIMAGE` | falta medir |  |
| `HasAnimDictLoaded` | 7 | `STREAMING::HAS_ANIM_DICT_LOADED` | falta medir |  |
| `GetPedBoneIndex` | 7 | `PED::GET_PED_BONE_INDEX` | falta medir |  |
| `GetGameplayCamRot` | 7 | `CAMERA::GET_GAMEPLAY_CAM_ROT` | usada por dentro (dev.rs, pvp.rs), não exposta |  |
| `TaskPlayAnim` | 6 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleNumberPlateText` | 6 | não (nome não existe) | não achada no catálogo |  |
| `SetEntityInvincible` | 6 | `ENTITY::SET_ENTITY_INVINCIBLE` | usada por dentro (dev.rs, game.rs), não exposta |  |
| `SetEntityCollision` | 6 | `ENTITY::SET_ENTITY_COLLISION` | usada por dentro (dev.rs, protagonista.rs), não exposta |  |
| `IsVehicleTyreBurst` | 6 | `VEHICLE::IS_VEHICLE_TYRE_BURST` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `IsVehicleNeonLightEnabled` | 6 | não (nome não existe) | não achada no catálogo |  |
| `IsScreenFadedOut` | 6 | `CAMERA::IS_SCREEN_FADED_OUT` | liberada p/ scripts (nível 2) |  |
| `IsDisabledControlPressed` | 6 | não (nome não existe) | não achada no catálogo |  |
| `GetWorldPositionOfEntityBone` | 6 | `ENTITY::GET_WORLD_POSITION_OF_ENTITY_BONE` | falta medir |  |
| `GetVehicleLivery` | 6 | não (nome não existe) | não achada no catálogo |  |
| `GetVehicleExtraColours` | 6 | não (nome não existe) | não achada no catálogo |  |
| `GetVehicleColours` | 6 | não (nome não existe) | não achada no catálogo |  |
| `GetGroundZFor_3dCoord` | 6 | não (nome não existe) | não achada no catálogo |  |
| `GetEntityHealth` | 6 | `ENTITY::GET_ENTITY_HEALTH` | usada por dentro (dev.rs, game.rs, pvp.rs), não exposta | usada → `SixmGetHealth` |
| `GetEntityBoneIndexByName` | 6 | `ENTITY::GET_ENTITY_BONE_INDEX_BY_NAME` | falta medir |  |
| `DrawMarker` | 6 | não (nome não existe) | não achada no catálogo | sem equivalente no catálogo; desenhar pelo overlay do multiSIX |
| `DoScreenFadeIn` | 6 | não (nome não existe) | não achada no catálogo | candidata `CAMERA::_REVOKE_SCREEN_FADE_OUT` (falta medir) |
| `SetVehicleTyreBurst` | 5 | `VEHICLE::SET_VEHICLE_TYRE_BURST` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `SetVehicleHasBeenOwnedByPlayer` | 5 | `VEHICLE::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER` | falta medir |  |
| `SetVehicleExtraColours` | 5 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleEngineHealth` | 5 | `VEHICLE::SET_VEHICLE_ENGINE_HEALTH` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `SetVehicleDoorsLocked` | 5 | `VEHICLE::SET_VEHICLE_DOORS_LOCKED` | usada por dentro (carro.rs, game.rs, veiculo.rs), não exposta | usada em carro.rs/veiculo.rs → `SixmSetVehicleDoorsLocked` |
| `SetEntityCoordsNoOffset` | 5 | `ENTITY::SET_ENTITY_COORDS_NO_OFFSET` | falta medir | `ENTITY::_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` (nível 1) |
| `RequestCollisionAtCoord` | 5 | `STREAMING::REQUEST_COLLISION_AT_COORD` | falta medir |  |
| `RemoveAnimDict` | 5 | `STREAMING::REMOVE_ANIM_DICT` | falta medir |  |
| `IsPedInAnyVehicle` | 5 | `PED::IS_PED_IN_ANY_VEHICLE` | liberada p/ scripts (nível 1) |  |
| `IsPauseMenuActive` | 5 | não (nome não existe) | não achada no catálogo |  |
| `DoesBlipExist` | 5 | `MAP::DOES_BLIP_EXIST` | usada por dentro (cru.rs), não exposta |  |
| `DeleteVehicle` | 5 | `VEHICLE::DELETE_VEHICLE` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `CreateVehicle` | 5 | não (nome não existe) | não achada no catálogo | `VEHICLE::_CREATE_VEHICLE_FROM_SETUP_ASYNC` (game.rs); no multiSIX o carro nasce pelo servidor |
| `AddTextEntry` | 5 | não (nome não existe) | não achada no catálogo | texto de tela do GTA V: sem equivalente; usar SetUi/NUI |
| `AddTextComponentSubstringPlayerName` | 5 | não (nome não existe) | não achada no catálogo | texto de tela do GTA V: sem equivalente; usar SetUi/NUI |
| `UseParticleFxAssetNextCall` | 4 | não (nome não existe) | não achada no catálogo |  |
| `TaskWarpPedIntoVehicle` | 4 | `TASK::TASK_WARP_PED_INTO_VEHICLE` | falta medir |  |
| `StopParticleFxLooped` | 4 | `GRAPHICS::STOP_PARTICLE_FX_LOOPED` | falta medir |  |
| `SetVehicleWindowTint` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleWheelType` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleTyreSmokeColor` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehiclePetrolTankHealth` | 4 | `VEHICLE::SET_VEHICLE_PETROL_TANK_HEALTH` | falta medir |  |
| `SetVehicleOnGroundProperly` | 4 | `VEHICLE::SET_VEHICLE_ON_GROUND_PROPERLY` | falta medir |  |
| `SetVehicleNumberPlateTextIndex` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleNeonLightsColour` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleModKit` | 4 | `VEHICLE::SET_VEHICLE_MOD_KIT` | falta medir |  |
| `SetVehicleLivery` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleExtra` | 4 | não (nome não existe) | não achada no catálogo |  |
| `SetVehicleDoorsLockedForAllPlayers` | 4 | `VEHICLE::SET_VEHICLE_DOORS_LOCKED_FOR_ALL_PLAYERS` | falta medir |  |
| `SetVehicleDoorBroken` | 4 | `VEHICLE::SET_VEHICLE_DOOR_BROKEN` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `SetTextScale` | 4 | não (nome não existe) | não achada no catálogo | texto de tela do GTA V: sem equivalente; usar SetUi/NUI |
| `SetTextFont` | 4 | não (nome não existe) | não achada no catálogo | sem equivalente (texto de tela do GTA V); usar SetUi/NUI |
| `SetTextColour` | 4 | não (nome não existe) | não achada no catálogo | texto de tela do GTA V: sem equivalente; usar SetUi/NUI |
| `SetPedIntoVehicle` | 4 | `PED::SET_PED_INTO_VEHICLE` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `SetParticleFxNonLoopedColour` | 4 | `GRAPHICS::SET_PARTICLE_FX_NON_LOOPED_COLOUR` | falta medir |  |
| `SetParticleFxNonLoopedAlpha` | 4 | `GRAPHICS::SET_PARTICLE_FX_NON_LOOPED_ALPHA` | falta medir |  |
| `SetParticleFxLoopedColour` | 4 | `GRAPHICS::SET_PARTICLE_FX_LOOPED_COLOUR` | falta medir |  |
| `SetParticleFxLoopedAlpha` | 4 | `GRAPHICS::SET_PARTICLE_FX_LOOPED_ALPHA` | falta medir |  |
| `SetEntityCoords` | 4 | `ENTITY::SET_ENTITY_COORDS` | falta medir | `ENTITY::_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` (nível 1) |
| `RequestModel` | 4 | `STREAMING::REQUEST_MODEL` | liberada p/ scripts (nível 2) |  |
| `RequestAnimDict` | 4 | `STREAMING::REQUEST_ANIM_DICT` | falta medir |  |
| `NetworkIsPlayerConnected` | 4 | não (nome não existe) | não achada no catálogo |  |
| `NetworkIsPlayerActive` | 4 | `NETWORK::NETWORK_IS_PLAYER_ACTIVE` | falta medir |  |
| `NetworkIsInTutorialSession` | 4 | `NETWORK::NETWORK_IS_IN_TUTORIAL_SESSION` | falta medir |  |
| `IsVehicleWindowIntact` | 4 | `VEHICLE::IS_VEHICLE_WINDOW_INTACT` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `IsVehicleDoorDamaged` | 4 | `VEHICLE::IS_VEHICLE_DOOR_DAMAGED` | falta medir |  |
| `HasNamedPtfxAssetLoaded` | 4 | `STREAMING::HAS_NAMED_PTFX_ASSET_LOADED` | falta medir |  |
| `HasCollisionLoadedAroundEntity` | 4 | `ENTITY::HAS_COLLISION_LOADED_AROUND_ENTITY` | falta medir |  |
| `HasAnimSetLoaded` | 4 | não (nome não existe) | não achada no catálogo |  |
| `GetVehiclePedIsUsing` | 4 | `PED::GET_VEHICLE_PED_IS_USING` | usada por dentro (carro.rs, combustivel.rs, game.rs), não exposta |  |
| `GetVehicleNumberPlateText` | 4 | não (nome não existe) | não achada no catálogo |  |
| `GetVehicleModVariation` | 4 | não (nome não existe) | não achada no catálogo | mods por índice do GTA V não existem (GTA VI usa peças por item) |
| `AddBlipForCoord` | — | não (nome não existe) | não achada no catálogo | `MAP::BLIP_ADD_FOR_COORDS` (usada em blip.rs) |
| `SetBlipSprite` | — | `MAP::SET_BLIP_SPRITE` | usada por dentro (blip.rs), não exposta |  |
| `SetBlipColour` | — | não (nome não existe) | não achada no catálogo | `MAP::_BLIP_OVERRIDE_COLOUR` (usada em blip.rs) |
| `SetBlipScale` | — | `HUD::SET_BLIP_SCALE` | usada por dentro (blip.rs, icones.rs), não exposta |  |
| `SetBlipAsShortRange` | — | não (nome não existe) | não achada no catálogo |  |
| `BeginTextCommandSetBlipName` | — | não (nome não existe) | não achada no catálogo | `MAP::_BLIP_SET_TEXT_BY_HASH` (usada em blip.rs) |
| `EndTextCommandSetBlipName` | — | não (nome não existe) | não achada no catálogo | `MAP::_BLIP_SET_TEXT_BY_HASH` (usada em blip.rs) |
| `AddBlipForEntity` | — | não (nome não existe) | não achada no catálogo | `MAP::BLIP_ADD_FOR_ENTITY` (catálogo, falta medir) |
| `SetBlipRoute` | — | não (nome não existe) | não achada no catálogo |  |
| `SetDrawOrigin` | — | não (nome não existe) | não achada no catálogo | sem equivalente; usar `GRAPHICS::GET_SCREEN_COORD_FROM_WORLD_COORD` (look.rs) + desenho do multiSIX |
| `ClearDrawOrigin` | — | não (nome não existe) | não achada no catálogo |  |
| `IsControlJustReleased` | — | `PAD::IS_CONTROL_JUST_RELEASED` | falta medir | teclas: hoje só `RegisterKeyMapping` |
| `NetworkResurrectLocalPlayer` | — | `NETWORK::NETWORK_RESURRECT_LOCAL_PLAYER` | usada por dentro (game.rs), não exposta |  |
| `SetEntityVisible` | — | `ENTITY::SET_ENTITY_VISIBLE` | liberada p/ scripts (nível 2) |  |
| `GetClosestVehicle` | — | `VEHICLE::GET_CLOSEST_VEHICLE` | usada por dentro (carro.rs, game.rs, veiculo.rs), não exposta |  |
| `TaskLeaveVehicle` | — | `TASK::TASK_LEAVE_VEHICLE` | falta medir |  |
| `GiveWeaponToPed` | — | não (nome não existe) | não achada no catálogo | `WEAPON::_GIVE_WEAPON_TO_PED_WITH_OPTIONS` (armas.rs); já existe `GiveWeaponToPed` (só o próprio jogador) |
| `RemoveAllPedWeapons` | — | não (nome não existe) | não achada no catálogo | `WEAPON::_REMOVE_PED_WEAPONS_OF_TYPE` (armas.rs); já existe `RemoveAllPedWeapons` |
| `SetPedComponentVariation` | — | não (nome não existe) | não achada no catálogo | GTA VI não tem drawable/texture; roupa por item (`SixmWearItem`) |
| `SetPedPropIndex` | — | não (nome não existe) | não achada no catálogo | sem drawable/texture no GTA VI; roupa por item (`SixmWearItem`) |
| `ClearPedTasks` | — | `TASK::CLEAR_PED_TASKS` | usada por dentro (cena.rs), não exposta |  |
| `ClearPedTasksImmediately` | — | `TASK::CLEAR_PED_TASKS_IMMEDIATELY` | usada por dentro (historia_save.rs, npc.rs), não exposta |  |
| `SetPedArmour` | — | `PED::SET_PED_ARMOUR` | usada por dentro (game.rs, pvp.rs), não exposta |  |
| `GetPedArmour` | — | não (nome não existe) | não achada no catálogo |  |
| `SetNewWaypoint` | — | não (nome não existe) | não achada no catálogo |  |
| `GetEntityVelocity` | — | `ENTITY::GET_ENTITY_VELOCITY` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `GetEntitySpeed` | — | `ENTITY::GET_ENTITY_SPEED` | usada por dentro (painel.rs), não exposta |  |
| `SetEntityVelocity` | — | `ENTITY::SET_ENTITY_VELOCITY` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `IsPedDeadOrDying` | — | `PED::IS_PED_DEAD_OR_DYING` | usada por dentro (pvp.rs), não exposta |  |
| `SetPlayerInvincible` | — | `PLAYER::SET_PLAYER_INVINCIBLE` | falta medir |  |
| `GetVehicleDoorLockStatus` | — | `VEHICLE::GET_VEHICLE_DOOR_LOCK_STATUS` | usada por dentro (carro.rs, game.rs, veiculo.rs), não exposta |  |
| `SetVehicleEngineOn` | — | `VEHICLE::SET_VEHICLE_ENGINE_ON` | usada por dentro (game.rs, veiculo.rs), não exposta | usada em veiculo.rs → `SixmSetVehicleEngine` |
| `GetIsVehicleEngineRunning` | — | `VEHICLE::GET_IS_VEHICLE_ENGINE_RUNNING` | usada por dentro (painel.rs, veiculo.rs), não exposta |  |
| `StartShapeTestRay` | — | não (nome não existe) | não achada no catálogo |  |
| `GetShapeTestResult` | — | `SHAPETEST::GET_SHAPE_TEST_RESULT` | falta medir |  |
| `PlaySoundFrontend` | — | não (nome não existe) | não achada no catálogo |  |
| `SetPedToRagdoll` | — | não (nome não existe) | não achada no catálogo |  |
| `GetSelectedPedWeapon` | — | `WEAPON::GET_SELECTED_PED_WEAPON` | usada por dentro (game.rs, pvp.rs), não exposta |  |
| `SetCurrentPedWeapon` | — | `WEAPON::SET_CURRENT_PED_WEAPON` | usada por dentro (armas.rs, zerado.rs), não exposta |  |
| `ApplyDamageToPed` | — | `PED::APPLY_DAMAGE_TO_PED` | usada por dentro (game.rs, pvp.rs), não exposta |  |
| `SetEntityRotation` | — | `ENTITY::SET_ENTITY_ROTATION` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `GetEntityRotation` | — | `ENTITY::GET_ENTITY_ROTATION` | usada por dentro (carro.rs, game.rs), não exposta |  |
| `SetEntityAlpha` | — | `ENTITY::SET_ENTITY_ALPHA` | liberada p/ scripts (nível 2) |  |
| `DeleteEntity` | — | `ENTITY::DELETE_ENTITY` | falta medir |  |
| `DeletePed` | — | `PED::DELETE_PED` | bloqueada p/ scripts (nível 0) |  |
| `CreatePed` | — | não (nome não existe) | não achada no catálogo |  |
| `CreateObject` | — | `OBJECT::CREATE_OBJECT` | falta medir |  |
| `PlaceObjectOnGroundProperly` | — | `OBJECT::PLACE_OBJECT_ON_GROUND_PROPERLY` | falta medir |  |
| `AttachEntityToEntity` | — | `ENTITY::ATTACH_ENTITY_TO_ENTITY` | falta medir |  |
| `DetachEntity` | — | `ENTITY::DETACH_ENTITY` | falta medir |  |
| `TaskStartScenarioInPlace` | — | `TASK::TASK_START_SCENARIO_IN_PLACE` | falta medir |  |
| `SetPedDefaultComponentVariation` | — | não (nome não existe) | não achada no catálogo | sem drawable/texture no GTA VI; roupa por item (`SixmWearItem`) |
| `GetPedDrawableVariation` | — | não (nome não existe) | não achada no catálogo | sem drawable/texture no GTA VI; roupa por item (`SixmWearItem`) |
| `DisplayRadar` | — | não (nome não existe) | não achada no catálogo |  |
| `SetRadarZoom` | — | `HUD::SET_RADAR_ZOOM` | falta medir |  |

---

## Fontes

- Código lido: multiSIX (`online/`, `multiplayer/crates/client/src/`, `docs/`), FasterMP (`/home/claude/ref/FasterMP`, commit `f708917`), catálogo VISE (`/home/claude/ref/VISE/profiles/natives.1.0.2.1.json`).
- ESX: https://github.com/esx-framework/esx_core — https://raw.githubusercontent.com/esx-framework/esx_core/main/%5Bcore%5D/es_extended/fxmanifest.lua — https://raw.githubusercontent.com/esx-framework/esx_core/main/%5Bcore%5D/esx_lib/fxmanifest.lua
- QBCore: https://github.com/qbcore-framework/qb-core — https://raw.githubusercontent.com/qbcore-framework/qb-core/main/fxmanifest.lua
- Qbox: https://github.com/Qbox-project/qbx_core — https://raw.githubusercontent.com/Qbox-project/qbx_core/main/fxmanifest.lua
- ox_lib: https://github.com/communityox/ox_lib — https://raw.githubusercontent.com/communityox/ox_lib/master/fxmanifest.lua — https://raw.githubusercontent.com/overextended/ox_lib/master/init.lua
- ox_inventory: https://raw.githubusercontent.com/overextended/ox_inventory/main/fxmanifest.lua
- oxmysql (Node/TypeScript, usa node-mysql2): https://github.com/overextended/oxmysql — https://raw.githubusercontent.com/overextended/oxmysql/main/lib/MySQL.lua
- vRP 2: https://github.com/vRP-framework/vRP — https://github.com/vRP-framework/vRP-db-drivers
- Creative/vRPEX (resumo): https://www.skills.sh/proelias7/fivem-skill/vrp-framework
- Lua do FiveM (json, promise, msgpack 0.3.3, vetores, crase): https://docs.fivem.net/docs/scripting-manual/runtimes/lua/
- Extensões de sintaxe CfxLua: https://www.mintlify.com/Kampfkarren/full-moon/api/versions/cfxlua — LuaGLM: https://github.com/citizenfx/lua/tree/luaglm-548
