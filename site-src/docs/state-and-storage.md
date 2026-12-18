---
title: State, storage & buckets
description: State bags, KVP storage, convars, ACE, HTTP, connection deferrals and routing buckets in multiSIX.
---
# State, storage & buckets

These FiveM-style platform features are turned on with `"platform": true` in `server.json`, or automatically when the server runs from a [server.cfg](/docs/server-cfg). None of them is gameplay; they are the building blocks server owners use.

## State bags

Shared key/value data attached to the server, a player or an entity.

```lua
-- server
GlobalState.weather = 'rain'
Player(src).state.job = 'police'
Entity(vehicle).state.fuel = 0.8

-- client
print(GlobalState.weather)
print(LocalPlayer.state.job)

AddStateBagChangeHandler('job', nil, function(bagName, key, value)
  local player = GetPlayerFromStateBagName(bagName)   -- 0 if the bag is not a player
  print(('player %d is now %s'):format(player, value))
end)
```

- Bag names: `global`, `player:<id>`, `entity:<id>`. Helpers: `GetPlayerFromStateBagName`, `GetEntityFromStateBagName`.
- `AddStateBagChangeHandler(key, bagName, fn)` — `nil` or `''` for key or bag means "any". Returns an id for `RemoveStateBagChangeHandler`.
- Values are JSON, up to 16 KB per key and 256 keys per bag.
- Server: `GetStateBagValue(bag, key)` and `SetStateBagValue(bag, key, value, replicated)` also exist.

## KVP

Per-resource key/value storage, saved to `<kvpDir>/<resource>.json` on the server (default folder `kvp`). On the client, KVP is local to the player's PC.

```lua
SetResourceKvp('motd', 'Welcome back')
SetResourceKvpInt('visits', GetResourceKvpInt('visits') + 1)
SetResourceKvpFloat('tax', 0.12)

print(GetResourceKvpString('motd'), GetResourceKvpInt('visits'), GetResourceKvpFloat('tax'))
DeleteResourceKvp('motd')

local h = StartFindKvp('player:')
while true do
  local key = FindKvp(h)
  if not key then break end
  print(key)
end
EndFindKvp(h)
```

Values are limited to 64 KB each. The `…NoSync` variants exist for compatibility.

## Convars

```lua
local lang = GetConvar('idioma', 'en')
local max = GetConvarInt('my_max', 10)
local rate = GetConvarFloat('my_rate', 1.5)
local on = GetConvarBool('my_flag', false)     -- server
SetConvar('my_flag', 'true')                   -- server only
SetConvarReplicated('server_language', 'en')   -- also sent to clients
```

Convars come from `"convars"` in `server.json`, or `set` / `setr` in `server.cfg`.

## ACE permissions

`add_ace`, `remove_ace`, `add_principal` and `remove_principal` work in the console, in `server.cfg` and through `ExecuteCommand`. Check with `IsPlayerAceAllowed(src, 'command.x')` or `IsPrincipalAceAllowed(principal, ace)`. See [Administration](/docs/administration).

## Connection deferrals

Hold a player at the door while you check something:

```lua
AddEventHandler('playerConnecting', function(name, setKickReason, deferrals)
  local src = source
  deferrals.defer()
  deferrals.update('Checking your whitelist…')
  local ids = GetPlayerIdentifiers(src)
  if not IsAllowed(ids) then
    deferrals.done('You are not on the whitelist.')
  else
    deferrals.done()
  end
end)
```

The launcher shows `update` messages while the player waits. Deferrals time out after two minutes. `presentCard` is accepted but shows a placeholder.

## HTTP

```lua
-- outgoing (http:// only)
PerformHttpRequest('http://127.0.0.1:8080/score', function(status, body, headers, err)
  print(status, body)
end, 'POST', json.encode({ id = 1 }), { ['Content-Type'] = 'application/json' })

-- incoming: http://<server-ip>:<port>/<resource>/...
SetHttpHandler(function(req, res)
  res.writeHead(200, { ['Content-Type'] = 'text/plain' })
  res.send('ok')
end)
```

Outgoing requests: up to 16 at the same time, responses up to 4 MB.

## Routing buckets

Split the world into separate instances. Players and entities only see others in the same bucket.

```lua
SetPlayerRoutingBucket(src, 5)          -- put the player in bucket 5
SetEntityRoutingBucket(vehicle, 5)
print(GetPlayerRoutingBucket(src), GetEntityRoutingBucket(vehicle))
```

Bucket `0` is the default world. Use buckets for interiors, races, character creation or tutorials.
