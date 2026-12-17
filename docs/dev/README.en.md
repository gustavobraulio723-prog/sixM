# multiSIX — resource developer manual

multiSIX is the platform. Gameplay scripts (jobs, inventory, shops) belong to the **server owner**; this is
what they write them with, in FiveM's format. Examples: [`docs/examples`](../examples). Game natives: [`docs/NATIVES.md`](../NATIVES.md).

## 1. Server: `server.cfg`
Run `leonida-server +exec server.cfg`. Supported: `endpoint_add_udp`, `sv_hostname`, `sv_maxclients`, `set`/`sets`
(server-only convar), `setr` (replicated to clients, readable with `GetConvar` client-side), `setr sixm_<key> <value>`
(client WORLD settings: any `sixm.ini` key except the player's local ones — keys, voice, graphics, connection; pushed
with `__lv:config` on join and whenever it changes), `ensure`/`start`/`stop`, `add_ace`/`remove_ace`, `add_principal`/`remove_principal`, `exec`.
The same commands work in the server console and through `ExecuteCommand` (`setr` is pushed live). `test_ace` checks a permission.
The old `server.json` keeps working unchanged; the API below is enabled with `"platform": true` (always on with `server.cfg`).

## 2. Resource manifest
`fxmanifest.lua` with `fx_version`/`game` (accepted, ignored), `client_scripts`, `server_scripts`, `shared_scripts`,
`files`, `ui_page`, `dependencies`, `loadscreen`, `loadscreen_manual_shutdown`. Client files are downloaded with a SHA-256 cache.

## 3. API
- Threads: `Citizen.CreateThread/Wait/SetTimeout`, `GetGameTimer`.
- Events: `AddEventHandler`, `RegisterNetEvent`, `TriggerEvent`, `TriggerServerEvent`, `TriggerClientEvent` (-1 = all). 8 KB per event, 60 events/s per player.
- Exports: `exports('Name', fn)`, `exports.other:Name(...)` on both sides.
- State bags: `GlobalState`, `Player(src).state`, `Entity(id).state`, `state:set(k, v, replicated)`, `AddStateBagChangeHandler`, `LocalPlayer.state`. Server-authoritative; client writes are local only. 16 KB per value, 256 keys per bag.
- Convars: `GetConvar/Int/Float/Bool`, `SetConvar`, `SetConvarReplicated`.
- Commands with ACE: `RegisterCommand(name, fn, restricted)`, `IsPlayerAceAllowed`, `IsPrincipalAceAllowed`.
- KVP: `SetResourceKvp(Int/Float)`, `GetResourceKvp*`, `DeleteResourceKvp`, `StartFindKvp/FindKvp/EndFindKvp`.
- HTTP: `PerformHttpRequest` (http:// only, no TLS), `SetHttpHandler` at `http://ip:port/<resource>/...` (request bodies not read yet).
- Deferrals: `playerConnecting(name, setKickReason, deferrals)` with `defer/update/done`; `update` text goes to the server log only; 120 s limit.
- Routing buckets: `Set/GetPlayerRoutingBucket`, `Set/GetEntityRoutingBucket` (implemented by sync v2, `authority.h`).
- Natives (client): `Citizen.InvokeNative(hash, ..., Citizen.ResultAs*())`, only for the measured table; the player enables `scripts_natives = 1|2`. Unknown hashes raise a clear error.
- NUI (client): `SetUi`, `RemoveUi`, `SetNuiFocus`, `RegisterNUICallback`, `SendNUIMessage` → `AddNuiMessageHandler`. No browser in game: pages are declarative.

## 4. Headless test harness
`./build-linux.sh && ./build-linux/platform_tests docs/examples` runs the real server with resources and real network clients (fake game).

## 5. Not verified in game
None of this API has been exercised inside GTA VI yet.

## 6. Loadscreen
Only shown when a resource declares `loadscreen`; otherwise nothing is drawn over the game, and the first-run
brightness/calibration screen is never covered. `.json` loadscreens (`title`, `text`, `rules`, `color`, `image`) are
drawn natively; `.html` is not rendered in game. `loadscreen_manual_shutdown 'yes'` waits for `ShutdownLoadingScreenNui()` (max 120 s).
