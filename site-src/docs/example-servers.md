---
title: Example servers
description: Base 6M and Base RP — two ready-made multiSIX servers to start from.
---
# Example servers

Two complete servers come with multiSIX. Start one, play on it, then change it into your own.

| | Base 6M | Base RP |
|---|---|---|
| Style | Light roleplay, command based (like a vRP base) | Full roleplay with its own screens |
| Characters | Created with a command | Selection and creation screen, up to 3 per account |
| Screens | Loading screen and notices (`ouro-ui`) | Loading screen, HUD, inventory, bank, character selection |
| Whitelist | Off | On |
| Data | JSON files in the resource folder | JSON files in the resource folder |

!!! note
    Command names in both bases are in Portuguese, the language they were first written in. Messages follow each player's language where a translation exists.

## Base 6M

Folder: `server-data/base-6m`. Start it with `LIGAR-SERVIDOR.bat` (Windows) or run the server from that folder. Make yourself admin by putting your player name in `"admins"` in `server.json`.

**Player commands**

| Command | What it does |
|---|---|
| `/registrar First Last Age` | Create your character (first time only). |
| `/rg` | Your id, name, age, ID number, phone and job. |
| `/saldo` | Wallet and bank. |
| `/depositar 100`, `/sacar 100` | Wallet ⇄ bank. |
| `/pix <id> 100` | Bank transfer to another character. |
| `/emprego` | Your job. |
| `/inv`, `/usar agua`, `/daritem <id> agua 1` | Inventory. |
| `/garagem`, `/retirar 1`, `/guardar` | Your vehicles. |
| `/me`, `/do` | Roleplay text, seen by players nearby. |
| `/ooc` | Out-of-character chat, seen by everyone. |
| `/multar <id> 100` | Police only: fine a player. |

**Admin commands:** `/tp x y z` or `/tp <player>`, `/car <model>`, `/money <player> 500 [banco]`, `/group <player> policia`, `/item <player> agua 2`, `/kick <player> <reason>`, `/salvar`.

**Configuration:** everything is in `resources/[base]/base-6m/config.lua` — starting money, salaries, jobs, items, backpack weight, chat distance, and the spawn point.

!!! warning "Set a spawn point"
    `Config.spawn` is empty on purpose. Measure a good position in the game (`/pos` or `/coords`), paste it into `config.lua` as `{ x = …, y = …, z = …, heading = … }`, and restart.

**Accounts:** characters are keyed by the player's license (`license:<sha256>`), falling back to the name for players without one. `Config.migrarPorNome = true` moves an old name-based character to the license the first time its owner joins with the launcher. `Config.exigirLicenca = true` refuses players without a license.

**Hooks for your resources** (server events):

| Event | When | Arguments |
|---|---|---|
| `base6m:personagemCriado` | New character | `src, character` |
| `base6m:nasceu` | Player spawned | `src, character` |
| `base6m:grupoMudou` | Job changed | `src, group` |
| `base6m:usouItem` | Item used | `src, item` |
| `base6m:veiculoRetirado` | Vehicle taken out | `src, entity, {modelo, placa}` |
| `base6m:chatRP` | `/me`, `/do`, `/ooc` | `src, type, text, playersNearby` |
| `base6m:salvarTabela` | Every save | `name, jsonText` |

Convars: `base6m_chat_externo = "1"` lets another resource draw the RP chat; `base6m_db_externo = "1"` lets another resource store the data (listen to `base6m:salvarTabela`).

Notices from any resource: `TriggerClientEvent('ouro:aviso', src, { titulo = 'Bank', texto = 'Deposit done', tipo = 'ok' })`.

## Base RP

Folder: `server-data/base-rp`. Resources: `rp-base`, `rp-personagens`, `rp-emotes`, `rp-roupas`, `rp-exemplo`.

- **Whitelist** is on. New players are refused with a request number. Approve the first one in the server console with `aprovar 1`; after that, staff use `/aprovar <n>` in game. Turn it off with `Config.whitelist = false` in `rp-base/config.lua`.
- **Characters**: choose or create (name, surname, age, sex), up to 3 per account. You spawn where you left.
- **HUD**: health, armour, hunger, thirst, wallet, bank, time and voice.
- **Hunger and thirst** drop over time; at zero they cost health.
- **Inventory** (`I`): use, drop, pick up, give; items have weight; drag items to the quick slots (`1`–`5`).
- **Bank** (`E` near a bank): deposit, withdraw, transfer, statement.
- **Chat**: `/me`, `/do`, `/ooc`.

**Admin commands:** `/pendentes`, `/aprovar`, `/reprovar`, `/expulsar`, `/banir <id> <hours> <reason>`, `/desbanir`, `/banidos`, `/daritem`, `/dardinheiro`, `/grupo`, `/tp`, `/tpaqui`, `/car`, `/dv`, `/curar`, `/reviver`, `/anunciar`, `/a` (staff chat), `/coords`, `/salvarbase`.

!!! experimental "Tested with test clients"
    Both bases are tested end to end with the real server and test players. Parts that depend on game functions still being measured — such as applying clothes from the clothing shop — are marked in their config files.
