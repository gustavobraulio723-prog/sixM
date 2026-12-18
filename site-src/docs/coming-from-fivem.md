---
title: Coming from FiveM
description: What carries over from FiveM to multiSIX, and what is different.
---
# Coming from FiveM

If you have written resources or run a server on FiveM, you already know most of multiSIX. The resource format, the event model and the console commands were designed to feel the same. The game underneath is different, so anything that calls game natives is where the work is.

## What works the same

- **Resources**: a folder with `fxmanifest.lua` inside `resources/`. `[bracket]` folders are just categories. `fx_version`, `game`, `client_script(s)`, `server_script(s)`, `shared_script(s)`, `files`, `ui_page`, `dependency`, `stream/` all work.
- **Console**: `ensure`, `start`, `stop`, `restart`, `refresh`, plus your own `RegisterCommand` commands.
- **Events**: `AddEventHandler`, `RegisterNetEvent`, `TriggerEvent`, `TriggerServerEvent`, `TriggerClientEvent` (with `-1` for everyone), `CancelEvent`, the global `source`.
- **Threads**: `CreateThread` / `Citizen.CreateThread`, `Wait`, `SetTimeout`.
- **Exports**: `exports('Name', fn)` and `exports.resource:Name(...)`.
- **Platform features** (with `"platform": true`): state bags (`GlobalState`, `Player(src).state`, `Entity(id).state`), KVP, `SetConvarReplicated`, ACE (`add_ace`, `add_principal`), deferrals on `playerConnecting`, routing buckets.
- **NUI**: `ui_page`, `SendNUIMessage`, `RegisterNUICallback`, `SetNuiFocus`, and `fetch('https://<resource>/<callback>')` from the page.
- **Identifiers**: `GetPlayerIdentifiers` returns `license:`, `name:` and `ip:` entries — license first, like FiveM.
- **server.cfg**: you can configure the server with a FiveM-style `server.cfg` instead of `server.json`. See [server.cfg](/docs/server-cfg).

## What is different

| Topic | FiveM | multiSIX |
|---|---|---|
| Game | GTA V | GTA VI. Game natives are different and mostly not exposed to scripts yet. |
| Config | `server.cfg` | `server.json` by default; `server.cfg` also accepted. |
| `game` in the manifest | `'gta5'` | Any value is accepted. Use `'leonida'`. |
| Maps | `.ymap` or Lua | A JSON file declared with `map 'map.json'`. See [Maps & streamed files](/docs/maps-and-streaming). |
| Native calls | `Citizen.InvokeNative`, thousands of natives | `Citizen.InvokeNative` is `nil`. Game features are exposed through a curated set of functions — many start with `Sixm`. See [Client functions](/docs/client-functions). |
| Script languages | Lua, C#, JavaScript | Lua 5.4. |
| Simple screens | NUI only | NUI, or [SetUi](/docs/in-game-ui): a screen described as a Lua table, drawn by the client without a browser. |
| Notifications / text | `SetTextFont` + `DrawText`, or NUI | `ShowNotification(text)` and NUI. |
| Lua sandbox | `io`, `os` available on the server | No `io`, `require`, `dofile`, `os.execute` or bytecode, on either side. Use `LoadResourceFile` / `SaveResourceFile` and KVP for files. |

## Porting a resource

1. Copy the folder into `resources/` and set `game 'leonida'` in the manifest.
2. Keep server logic as it is: events, commands, exports and permissions usually work unchanged.
3. Replace client code that calls game natives with the multiSIX equivalents, or move it into a NUI page.
4. Replace `.ymap` maps with a `map.json`.
5. `ensure` it and read the console: errors show the file and line.

!!! tip
    Never trust the client. Server events from players only arrive if you called `RegisterNetEvent` for them, arguments are limited to 4 KB of JSON, and each player can send at most 60 events per second. Still: check money, permissions and positions on the server.
