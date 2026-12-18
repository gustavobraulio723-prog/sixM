---
title: Server functions
description: Reference of every Lua function available to multiSIX server scripts.
---
# Server functions

Functions available in `server_script` and `shared_script` on the server. Ids are numbers; `GetPlayers()` returns them as strings, like FiveM.

## Basics

These also exist on the client.

| Function | Notes |
|---|---|
| `print(...)` | Console, as `[resource] …`. |
| `CreateThread(fn)` / `Citizen.CreateThread(fn)` | Runs `fn` in a coroutine. |
| `Wait(ms)` / `Citizen.Wait(ms)` | Pauses the coroutine. Event handlers and commands can wait too. |
| `SetTimeout(ms, fn)` | Calls `fn` later. |
| `GetGameTimer()` | Milliseconds since start. |
| `GetCurrentResourceName()` | — |
| `vector3(x, y, z)` | Supports `+`, `-`, `*`, `#(a - b)` for distance, `tostring`. |
| `json.encode(t)` / `json.decode(s)` | — |
| `exports(name, fn)`, `exports.res:Name(...)` | See [Exports](/docs/resources#exports). |

The global `source` holds the player id that caused the current event or command (`0` for the console).

## Events and commands

| Function | Notes |
|---|---|
| `AddEventHandler(name, fn)` → id | — |
| `RemoveEventHandler(id)` | — |
| `RegisterNetEvent(name [, fn])` / `RegisterServerEvent` | Allows the event to come from players. |
| `TriggerEvent(name, ...)` | Local, to every server resource. |
| `TriggerClientEvent(name, target, ...)` | `target` = player id or `-1`. |
| `CancelEvent()`, `WasEventCanceled()` | — |
| `RegisterCommand(name, fn(source, args, raw) [, restricted])` | `restricted = true`: console and players with `command.<name>` only. |
| `ExecuteCommand(line)` | Runs a console command, for example `'restart mymap'`. |

`TriggerClientEvent('chat:addMessage', target, { color = {r, g, b}, args = { 'Author', 'text' } })` writes in chat. Chat lines are limited to 200 bytes and a flood limit applies.

## Players

| Function | Notes |
|---|---|
| `GetPlayers()` | List of ids (strings). |
| `GetNumPlayerIndices()` | How many players are online. |
| `GetPlayerName(id)` | Also works inside `playerDropped` and during `playerConnecting`. |
| `GetPlayerPing(id)`, `GetPlayerEndpoint(id)` | — |
| `GetPlayerIdentifiers(id)` | `{ 'license:…', 'name:…', 'ip:…' }` — license first when the player has one. |
| `GetNumPlayerIdentifiers(id)`, `GetPlayerIdentifier(id, i)` | — |
| `GetPlayerIdentifierByType(id, 'license')` | `nil` if the player has none of that type. |
| `GetPlayerPed(id)` | The player's ped (same number as the id). |
| `DropPlayer(id, reason)` | Kick. |
| `IsPlayerAceAllowed(id, permission)` | `true` if the player's groups grant it. |
| `IsPrincipalAceAllowed(principal, ace)` | With the platform API. |
| `SetPlayerVoiceMuted(id, bool)` / `MumbleSetPlayerMuted` | Nobody hears that player. |
| `IsPlayerTalking(id)` | — |
| `SetPlayerRoutingBucket(id, n)`, `GetPlayerRoutingBucket(id)` | With the platform API. |

## Entities

Server entities sync to every player within the sync radius and disappear when the resource that created them stops.

| Function | Notes |
|---|---|
| `CreateVehicle(model, x, y, z, heading, ...)` → entity | `model` is a name or a hash. |
| `CreateObject(model, x, y, z, ...)`, `CreateObjectNoOffset(...)` | Props. |
| `CreatePed(type, model, x, y, z, heading, ...)` | — |
| `DeleteEntity(e)`, `DoesEntityExist(e)` | — |
| `GetEntityCoords(e)` → vector3, `SetEntityCoords(e, x, y, z)` | On a player, teleports them. |
| `GetEntityHeading(e)`, `SetEntityHeading(e, h)` | Degrees, 0 = north. |
| `GetEntityRotation(e)`, `SetEntityRotation(e, pitch, roll, yaw)` | — |
| `GetEntityForwardVector(e)` → vector3 | — |
| `GetEntityModel(e)`, `GetEntityType(e)` | Type: 1 ped, 2 vehicle, 3 object. |
| `GetAllVehicles()`, `GetAllObjects()`, `GetAllPeds()` | — |
| `GetVehiclePedIsIn(ped)`, `GetPedInVehicleSeat(vehicle, seat)` | — |
| `SetEntityRoutingBucket(e, n)`, `GetEntityRoutingBucket(e)` | With the platform API. |

## Health and combat

The server owns health and armour. See `combat` in [server.json](/docs/server-json#combat).

| Function | Notes |
|---|---|
| `GetEntityHealth(ped)`, `GetEntityMaxHealth(ped)` | — |
| `SetEntityHealth(ped, value)` | Heal or damage; `0` kills. |
| `GetPedArmour(ped)`, `SetPedArmour(ped, value)` | Armour absorbs damage before health. |
| `ApplyDamageToPed(ped, damage [, attacker])` | Scripted damage. |
| `IsEntityDead(ped)` | — |
| `GetSelectedPedWeapon(ped)` | Hash in hand; `4294967295` while the client cannot read it yet. |

## Resources and config

| Function | Notes |
|---|---|
| `GetConvar(name, default)`, `GetConvarInt`, `GetConvarFloat`, `GetConvarBool` | From `"convars"` or `server.cfg`. |
| `SetConvar(name, value)`, `SetConvarReplicated(name, value)`, `SetConvarServerInfo(name, value)` | — |
| `GetResourceState(name)` | `'started'`, `'stopped'`, … |
| `GetNumResources()`, `GetResourceByFindIndex(i)` | — |
| `GetResourceMetadata(resource, key, i)` | Values from the manifest. |
| `LoadResourceFile(resource, path)` | Read a file from a resource. |
| `SaveResourceFile(resource, path, text)` | Write inside the resource folder; returns `true` / `false`. |
| `StartResource(name)`, `StopResource(name)` | Applied on the next tick. |

## Platform API

With `"platform": true` (see [State, storage & buckets](/docs/state-and-storage)):

| Group | Functions |
|---|---|
| State bags | `GlobalState`, `Player(id).state`, `Entity(e).state`, `GetStateBagValue`, `SetStateBagValue`, `AddStateBagChangeHandler`, `RemoveStateBagChangeHandler`, `GetPlayerFromStateBagName`, `GetEntityFromStateBagName` |
| KVP | `SetResourceKvp`, `SetResourceKvpInt`, `SetResourceKvpFloat` (+ `…NoSync`), `GetResourceKvpString`, `GetResourceKvpInt`, `GetResourceKvpFloat`, `DeleteResourceKvp`, `StartFindKvp`, `FindKvp`, `EndFindKvp` |
| HTTP | `PerformHttpRequest`, `SetHttpHandler` |
| Deferrals | `AddEventHandler('playerConnecting', function(name, setKickReason, deferrals) … end)` |
