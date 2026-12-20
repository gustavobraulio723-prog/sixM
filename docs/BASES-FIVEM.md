# Trazer uma base do FiveM para o multiSIX

> Estado em 20/12/2026 (v168). O que está aqui foi medido rodando o código real das bases no servidor do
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

## O que ainda falta (em ordem de importância)

1. **Nativas do jogo no cliente com o nome do FiveM** (blips, texto na tela, controles, carros, peds...). Só as medidas
   no GTA VI entram (ver `docs/NATIVES.md`); cada uma precisa ser conferida no jogo. Enquanto isso, o script do
   cliente dá erro "attempt to call a nil value" na função que faltar.
2. Eventos maiores que 8000 bytes (o `PlayerData` inteiro do QBCore passa disso com inventário cheio).
3. Funções de servidor que ainda não existem: `NetworkGetEntityFromNetworkId`, `NetworkGetNetworkIdFromEntity`,
   `NetworkGetEntityOwner`, `CreateVehicleServerSetter`, placa do carro, `license2`/`discord`/`fivem` como identificador.
4. Conteúdo do GTA V dentro das bases (lista de carros, armas, roupas, coordenadas de Los Santos): precisa de
   configuração própria para o GTA VI.
5. Banco: funções raras do MySQL podem não existir no SQLite; o erro aparece no console com o SQL.

## Limites conhecidos do que foi feito

- Callback de função entre recursos roda na hora e não pode usar `Wait` dentro (igual a export).
- `a?.b()` quando `a` é nil dá erro (no FiveM devolveria nil); `a?.b` e `a?.b?.c` funcionam.
- O banco é local (SQLite). Não conecta em MariaDB externo.
- No cliente, função passada por `TriggerEvent` local para outro recurso não atravessa (por export, sim).
