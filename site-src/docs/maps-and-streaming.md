---
title: Maps & streamed files
description: Place props, vehicles, peds and spawn points with a JSON map, and send files to players with stream/ and files.
---
# Maps & streamed files

## JSON maps

Add `map 'map.json'` to a resource's manifest. The file accepts `//` comments.

```json
{
  "spawnpoints": [ { "x": -10, "y": 30, "z": 7.5, "heading": 0 } ],
  "objects":  [ { "model": "prop_beach_parasol_01", "x": -60, "y": 70, "z": 6.5, "heading": 0, "pitch": 0, "roll": 0 } ],
  "vehicles": [ { "model": "my_car", "x": -40, "y": 20, "z": 7.2, "heading": 90 } ],
  "peds":     [ { "model": "a_f_y_beach_01", "x": 2, "y": 88, "z": 6.8, "heading": 180 } ]
}
```

- Coordinates are in metres, heading in degrees (0 = north). Use a `/pos` or `/coords` command (both example servers have one) to read where you are.
- Players who join spawn at a random spawn point among the running maps.
- `restart <resource>` recreates everything; `stop <resource>` removes it for everyone.
- Map entities belong to the server and sync to players within the sync radius, like entities created by scripts.

!!! note "Model names"
    Use model names you have confirmed in GTA VI. The names above are placeholders.

## Entities from scripts

```lua
local car = CreateVehicle('my_car', x, y, z, heading)
local cone = CreateObject('prop_cone', x, y, z)
local ped = CreatePed(4, 'a_m_y_example', x, y, z, heading)
SetEntityHeading(car, 90.0)
DeleteEntity(cone)
```

Entities created by a resource disappear when that resource stops. See [Server functions → Entities](/docs/server-functions#entities).

## Sending files to players

- Everything inside a resource's `stream/` folder is sent to players automatically.
- Anything matched by `files { … }` in the manifest is published too (scripts in `server_script` never are).
- Players download into `%LOCALAPPDATA%\LeonidaVI\cache\servers\<ip_port>\<resource>\`, every file checked with **SHA-256**. Next time, only changed files are downloaded.
- The server only serves files that a manifest published.

```text
my-car/
├─ fxmanifest.lua     files { 'data/vehicles.meta' }
├─ data/vehicles.meta
├─ stream/            model files
└─ server.lua         CreateVehicle('my_car', ...)
```

!!! experimental "Custom models"
    Downloading and verifying streamed files works. Loading custom models inside GTA VI depends on game formats that are not public yet.
