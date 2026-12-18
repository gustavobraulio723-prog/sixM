---
title: Built-in events
description: Events raised by the multiSIX server and client — players joining and leaving, chat, resources, combat and vehicles.
---
# Built-in events

Events the server and the client raise by themselves. Listen with `AddEventHandler`.

## Server

| Event | Arguments | When |
|---|---|---|
| `playerConnecting` | `name, setKickReason, deferrals` | A player is joining. With the platform API you can defer and refuse. See [deferrals](/docs/state-and-storage#connection-deferrals). |
| `playerJoining` | — (`source` = the player) | The player entered the server. |
| `playerDropped` | `reason` | The player left. `GetPlayerName(source)` still works here. |
| `chatMessage` | `source, author, text` | A chat line. `CancelEvent()` blocks it. |
| `onResourceStart` / `onServerResourceStart` | `resourceName` | A resource started (raised to every resource). |
| `onResourceStop` / `onServerResourceStop` | `resourceName` | A resource stopped. |
| `lv:playerDamaged` | `victim, attacker, weapon, damage, health, armour, zone` | Validated damage. Zone: 0 body, 1 head, 2 limb. |
| `lv:playerDied` | `victim, killer, weapon, respawnMs` | `killer` is `65535` for no one (a fall, a crash…). |
| `lv:playerRespawned` | `player` | — |
| `lv:playerEnteredVehicle` | `player, vehicle, seat` | A player got into a vehicle. |
| `lv:playerLeftVehicle` | `player, vehicle` | A player got out of a vehicle. |

```lua
AddEventHandler('playerDropped', function(reason)
  print(GetPlayerName(source) .. ' left: ' .. reason)
end)

AddEventHandler('lv:playerDied', function(victim, killer, weapon)
  if killer ~= 65535 then
    TriggerClientEvent('chat:addMessage', -1, { args = { 'Kill', GetPlayerName(killer) .. ' → ' .. GetPlayerName(victim) } })
  end
end)
```

## Client

| Event | Arguments | When |
|---|---|---|
| `onClientResourceStart` | `resourceName` | A resource started on this client. |
| `onClientResourceStop` | `resourceName` | A resource stopped. |
| `6m:voz` | range, name, talking, muted | Voice state changed. Use it to draw a voice HUD. |
| *any server event* | — | Anything the server sends with `TriggerClientEvent`, if you called `RegisterNetEvent`. |

## Events with a meaning

| Event | Direction | Meaning |
|---|---|---|
| `chat:addMessage` | server → client, or local | `{ color = {r,g,b}, args = { 'Author', 'text' } }` writes a line in chat. |
| `multisix:idioma` | client → server | The player's language (`'en'`, `'pt'`, `'fr'`), sent by translated resources. See [Languages](/docs/localization). |

!!! experimental "Combat events"
    `lv:` combat events are raised by the server's combat validation. Inside GTA VI the client currently reports deaths and respawns; damage reporting depends on game values still being measured.
