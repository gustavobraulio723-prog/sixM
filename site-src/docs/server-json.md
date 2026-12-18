---
title: server.json reference
description: Every setting in the multiSIX server's server.json file, with defaults.
---
# server.json reference

`server.json` sits next to the server program. If it does not exist, the server creates it with the defaults on first start. Edit it and restart the server. If the JSON is invalid, the server prints the error and tells you which field is wrong.

You can pass another file with `--config path/to/server.json`. To use a FiveM-style config instead, see [server.cfg](/docs/server-cfg).

## A complete example

```json
{
  "name": "My multiSIX server",
  "description": "Serious roleplay. English.",
  "motd": "Welcome! Read the rules with /rules.",
  "tags": ["roleplay", "en"],
  "website": "https://example.com",
  "discord": "https://discord.gg/your-invite",
  "port": 30120,
  "maxPlayers": 64,
  "resourcesDir": "resources",
  "resources": ["base-6m"],
  "convars": { "idioma": "en" },
  "voiceEnabled": true,
  "voiceRanges": [3, 8, 20],
  "sync": 2,
  "platform": true
}
```

## Server listing

| Key | Default | Description |
|---|---|---|
| `name` | `"Meu servidor Leonida VI"` | Name in the launcher's server list. |
| `description` | — | Text in the server details panel. |
| `motd` | — | Message shown to players when they join. |
| `tags` | `["freeroam","pt-br"]` | Up to 8 tags; players search them with `#tag`. |
| `version` | `"1.0.0"` | Your server's own version string, shown in the browser. |
| `website` | `""` | `https://` only. Becomes a button in players' Discord presence. |
| `discord` | `""` | `https://discord.gg/…` invite. Also a Discord presence button. |
| `master` | `""` | `host:port` of a public server list. Empty = the server is not announced (players can still join by IP). |
| `loadingScreen` | — | Your loading screen. See [Loading screens](/docs/loading-screens). |
| `requiredClient` | `""` | Client build players must run. The launcher compares it before starting the game and updates itself. Empty = any build. |

## Network and sync

| Key | Default | Description |
|---|---|---|
| `port` | `30120` | UDP (game) and TCP (status, `/info.json`, `/players.json`, resource downloads). |
| `maxPlayers` | `64` | Player limit (1–1024). |
| `tickRate` | `30` | Snapshots per second sent to each player (5–120). |
| `cullRadius` | `424` | Metres. Players only receive what is within this radius. |
| `maxEntitiesPerPlayer` | `512` | Most entities sent to one player: players first, then vehicles, props and peds. |
| `nearRadius` | `100` | Metres. Inside it, players get full-rate updates; farther ones are sent less often when the server is crowded. |
| `alwaysNearest` | `8` | The nearest N players always get full-rate updates. |
| `rateBudget` | `24` | Adaptive rate: how many players at full rate per snapshot before slowing down the far ones. `0` = off. |
| `maxSpeed` | `150` | m/s. Faster movement is rejected (anti-teleport). |
| `timeoutSeconds` | `15` | Silence before a player is dropped. |
| `chatBurst`, `chatRefillMs` | `5`, `1500` | Chat flood limit: messages in a row, then one more every N ms. |
| `sync` | `1` | `2` turns on server-authoritative movement (and OneSync). Also accepts an object with tuning values such as `footSpeed` and `vehicleSpeed`. |
| `onesync` | off | `true`, or an object (`radius`, `bytesPerSecond`, …) for entity ownership and culling. |

!!! experimental "Experimental"
    `sync` and `onesync` tuning values change between versions. Keep the values from the example servers unless you are testing.

## Resources and scripts

| Key | Default | Description |
|---|---|---|
| `resourcesDir` | `"resources"` | Folder with your resources. |
| `resources` | example list | Resources to `ensure` on start, in order — like `ensure` lines in FiveM's `server.cfg`. |
| `convars` | `{}` | Values your scripts read with `GetConvar`. The convar `idioma` sets the server's default language (`en`, `pt`, `fr`). |
| `platform` | `false` | Turns on the FiveM-style platform API: state bags, KVP, replicated convars, ACE, HTTP, deferrals and routing buckets. See [State, storage & buckets](/docs/state-and-storage). |
| `kvpDir` | `"kvp"` | Where KVP data is saved: `<kvpDir>/<resource>.json`. |
| `game` | `{…}` | Client options sent to every player on join. They override the player's local client settings, so the world is the same for everyone. Start from the values in the [example servers](/docs/example-servers). |

## Accounts

| Key | Default | Description |
|---|---|---|
| `accountsFile` | `"accounts.json"` | Where accounts are stored. `""` keeps them in memory only. |
| `saveIntervalSeconds` | `60` | How often positions and accounts are saved (also on leave and shutdown). |
| `requireLicense` | `false` | `true` refuses players who do not send a license key (anyone not using the launcher). |
| `maxCharacters` | `5` | Characters per account. |
| `startMoney` | `500` | Money for new characters. |

## Voice

| Key | Default | Description |
|---|---|---|
| `voiceEnabled` | `true` | Proximity voice on or off. |
| `voiceRanges` | `[3, 8, 20]` | Whisper, normal and shout ranges in metres. |

## Admin and access

| Key | Default | Description |
|---|---|---|
| `password` | `""` | Server password. Empty = open. |
| `whitelist` | off | `{ "enabled": true, "identifiers": ["license:…", "ip:…"] }`. |
| `admin` | groups `user`, `moderator`, `admin` | Groups, principals, staff logins, ban and audit files. See [Administration](/docs/administration). |
| `admins` | `[]` | Legacy: names that become `admin`. Prefer `admin.principals`. |

## Combat

The server owns every player's health and armour and validates each reported shot.

```json
"combat": {
  "enabled": true,
  "maxHealth": 200, "maxArmor": 100,
  "respawnSeconds": 5, "spawnProtectionSeconds": 3,
  "maxDamagePerShot": 150,
  "fallback": { "damage": 25, "rpm": 600, "range": 150, "headMult": 2, "limbMult": 0.75 },
  "weapons": { "0x1B06D571": { "damage": 40, "rpm": 300, "range": 60 } }
}
```

`weapons` is keyed by the weapon hash. Weapons not in the list use `fallback`.

!!! experimental "Experimental"
    Reading health, armour and shots inside GTA VI is still being measured. Today the in-game client reports deaths and handles respawn; the rest of the validation runs on the server and in tests.
