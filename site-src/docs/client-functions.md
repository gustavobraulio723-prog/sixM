---
title: Client functions
description: Reference of the Lua functions available to multiSIX client scripts inside the game, including the Sixm game functions.
---
# Client functions

Functions available in `client_script` (and `shared_script` on the client). Every resource runs in its own Lua with a memory limit; a script that does not yield for 2 seconds is stopped.

!!! note "Game natives"
    `Citizen.InvokeNative` is `nil`: scripts cannot call arbitrary GTA VI natives. Game features are exposed through the functions on this page. The ones starting with `Sixm` are multiSIX's own; many of them are new and marked **experimental**.

## Basics

| Function | Notes |
|---|---|
| `print(...)` | Written to the client log. |
| `CreateThread(fn)`, `Wait(ms)`, `SetTimeout(ms, fn)` | Also under `Citizen.` |
| `GetGameTimer()`, `GetCurrentResourceName()` | — |
| `vector3(x, y, z)`, `json.encode`, `json.decode` | — |
| `exports(name, fn)`, `exports.res:Name(...)` | Client-side exports. |
| `GetConvar(name, default)`, `GetConvarInt`, `GetConvarFloat` | Replicated convars (`setr` / `SetConvarReplicated`). |

## Events and commands

| Function | Notes |
|---|---|
| `AddEventHandler(name, fn)` → id, `RemoveEventHandler(id)` | — |
| `RegisterNetEvent(name [, fn])` | Required to receive an event from the server. |
| `TriggerEvent(name, ...)` | Local event. `TriggerEvent('chat:addMessage', { args = { 'Author', 'text' } })` writes in chat. |
| `TriggerServerEvent(name, ...)` | The server must have `RegisterNetEvent(name)`. |
| `TriggerLatentServerEvent(name, bps, ...)` | Same as `TriggerServerEvent` (the rate is ignored). |
| `RegisterCommand(name, fn)` | Local command: `/name` in chat runs here before going to the server. |
| `ExecuteCommand(line)` | Runs a local command, or the server's if there is no local one. |
| `RegisterKeyMapping(command, description, 'keyboard', key)` | A key runs the command (for example `'F2'`, `'E'`). Only while no screen has focus and the chat is closed. |

## Players

| Function | Notes |
|---|---|
| `PlayerId()`, `PlayerPedId()`, `GetPlayerPed(-1)` | You. |
| `GetPlayerServerId(id)`, `GetPlayerFromServerId(id)` | — |
| `GetActivePlayers()` | You and the players near you. |
| `GetPlayerName(id)` | — |
| `GetEntityCoords(e)`, `GetEntityHeading(e)`, `DoesEntityExist(e)` | For you and players in range, from the sync data. |
| `ShowNotification(text)` | A notice in chat. |

## Screens

| Function | Notes |
|---|---|
| `SetUi(name, screen)`, `RemoveUi(name)` | [SetUi screens](/docs/in-game-ui). |
| `SendNUIMessage(table)`, `SendNuiMessage(json)` | To the resource's [NUI](/docs/nui) page. |
| `RegisterNUICallback(name, fn)` / `RegisterNuiCallback` | — |
| `AddNuiMessageHandler(fn)` | Receive your own `SendNUIMessage` calls in Lua (for SetUi screens). |
| `SetNuiFocus(keyboard, mouse)`, `IsNuiFocused()` | — |
| `ShutdownLoadingScreenNui()` / `ShutdownLoadingScreen()` | Close the loading screen (with `loadscreen_manual_shutdown 'yes'`). |
| `SetCharacterSelect(on)` | `true` keeps a dark background behind your character screen until you call `false`. |

## State and storage

| Function | Notes |
|---|---|
| `GlobalState`, `LocalPlayer.state`, `Player(id).state`, `Entity(e).state` | Read state bags. |
| `AddStateBagChangeHandler`, `RemoveStateBagChangeHandler` | — |
| `GetPlayerFromStateBagName`, `GetEntityFromStateBagName` | — |
| `SetResourceKvp…`, `GetResourceKvp…`, `DeleteResourceKvp`, `StartFindKvp`, `FindKvp`, `EndFindKvp` | Stored on the player's PC, per resource. |

## Game functions (Sixm)

!!! experimental "Experimental"
    These functions talk to GTA VI directly. They return `nil` (or `false`) when the game value has not been read yet or the feature is not available; check before use. Details of every call are written to the client log.

### Player and HUD

| Function | Returns |
|---|---|
| `SixmGetHealth()` | Health on a 0–200 scale and whether you are dead; `nil` before the first reading. |
| `SixmDamage(n)` | Damage (positive) or heal (negative) on the 0–200 scale. |
| `SixmGetHudInfo()` | `{ carro, kmh, motor, porta, oxigenio, submerso }` — in a vehicle, speed, engine, door, breath 0–1, underwater. |
| `SixmGetProtagonist()` | The protagonist the game is using: `'jason'`, `'lucia'` or a hash. |
| `SixmSetProtagonist(v)` | Ask for `'jason'`/`'M'` or `'lucia'`/`'F'`. |

### Vehicles

| Function | Returns |
|---|---|
| `SixmGetVehicleFuel()` | Fuel fraction 0–1 and tank capacity of your vehicle; `nil` outside one. |
| `SixmSetVehicleFuel(f)` | Fill the tank to fraction `f` (a fuel station). |
| `SixmSetVehicleMinFuel(f)` | Minimum level: `1.0` = infinite fuel, `0` = normal. |

### Weapons

| Function | Returns |
|---|---|
| `SixmWeaponCatalog()` | Weapons the game knows: ids, names, hashes. |
| `SixmGiveWeapon(name, ammo)` | Give a weapon by catalogue id, name or `'0x…'` hash. Equipped only if there is room on the body. |
| `SixmSetWeaponAmmo(name, n)`, `SixmRemoveAllWeapons()` | — |
| `SixmGetWeapons()` | `{ {id, nome, hash, tipo, noCorpo, naMao, balas}, … }` |
| `GiveWeaponToPed(ped, weapon, ammo)`, `SetPedAmmo`, `RemoveAllPedWeapons` | FiveM names; act on your own character. |

### Appearance and characters

| Function | Returns |
|---|---|
| `SixmWearItem(hash, sex)` | Put on a clothing item by item hash (`'0x…'`). Take the old one off first. |
| `SixmRemoveItem(hash)`, `SixmGetWornItems()` | — |
| `SixmPedCatalog()` | Ordinary peds you can play as: `{ {id, label, sexo, hash, foto}, … }`. |
| `SixmStagePed(id)`, `SixmStagePedStatus(id)` | Preview a ped on the character stage: `'ready'`, `'loading'` or `'failed'`. |
| `SixmSetPlayerModel(id)`, `SixmGetPlayerModel()` | Become that ped / which one you are. |
| `SixmPedPhoto(id)`, `SixmPedPhotoStatus(id)`, `SixmPedPhotoAvailable()` | Take a face photo of a catalogue ped, for `imagem = 'rosto:<id>'` in SetUi. |
| `SixmStage(x, y, z, heading)`, `SixmStageRelease(x, y, z, heading)` | Hold your character still for a character screen, then release it (optionally at a spawn point). |

### Camera and scenes

| Function | Returns |
|---|---|
| `SixmCameraAvailable()`, `SixmCameraOnScreen()` | Whether the scripted camera can run / is on screen. |
| `SixmCameraCinematic(x, y, z, { raio, altura, fov, giro, angulo })` | Slow orbit around a point. |
| `SixmCameraSwitchDown(x, y, z, opts)` | Camera coming down from the sky to a point. |
| `SixmCameraStop(ms)` | Back to the normal camera, optionally blending. |
| `SixmPlayScenario(...)` | Play the first animation scenario the game accepts (number or `'0x…'`). |
| `SixmStopScenario()`, `SixmScenarioPlaying()`, `SixmScenarioAvailable()` | — |
| `SixmLoadingScreenActive()` | The loading screen is still on top. |

### Map blips

!!! experimental "In progress"
    Map blips and GPS waypoints (`AddBlipForCoord`, `SetBlipSprite`, `RemoveBlip`, `SetNewWaypoint`…) are being wired into the game client and are off by default. Do not rely on them yet.

## Not available

`Citizen.InvokeNative`, `DrawText2D` (use SetUi), `io`, `os.execute`, `require`, file access.
