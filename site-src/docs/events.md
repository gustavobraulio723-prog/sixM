---
title: Events
description: How server and client scripts talk in multiSIX — local events, net events, limits and patterns.
---
# Events

Events are how resources talk: to each other on the same side, and between the server and players.

## The four directions

| From → to | Sender | Receiver |
|---|---|---|
| server → server | `TriggerEvent(name, ...)` | `AddEventHandler(name, fn)` in any server resource |
| client → server | `TriggerServerEvent(name, ...)` | Only if the server called `RegisterNetEvent(name)`. `source` = the player's id. |
| server → client | `TriggerClientEvent(name, target, ...)` — target is a player id, or `-1` for everyone | `RegisterNetEvent(name, fn)` on the client |
| client → client (same player) | `TriggerEvent(name, ...)` | `AddEventHandler(name, fn)` |

```lua
-- server
RegisterNetEvent('shop:buy', function(item)
  local src = source                       -- save it before any Wait
  if not Prices[item] then return end      -- never trust the client
  if exports.bank:RemoveBalance(src, Prices[item]) then
    TriggerClientEvent('shop:bought', src, item)
  end
end)

-- client
RegisterNetEvent('shop:bought', function(item)
  ShowNotification('You bought ' .. item)
end)

RegisterCommand('buy', function(_, args)
  TriggerServerEvent('shop:buy', args[1])
end)
```

## Arguments and limits

- Arguments travel as JSON. Tables, strings, numbers and booleans pass; `vector3` becomes `{x, y, z}` and comes back as a `vector3`; functions do not cross.
- Net events from players are limited in size (a few KB of JSON) and to **60 per second per player**.
- Client events with no `RegisterNetEvent` on the server are ignored and logged.

## Cancelling

Handlers run in registration order. `CancelEvent()` marks the event as cancelled and `WasEventCanceled()` lets the sender check it — for example, cancelling `chatMessage` blocks a chat line.

```lua
AddEventHandler('chatMessage', function(src, author, text)
  if text:find('badword') then CancelEvent() end
end)
```

## Removing handlers

`AddEventHandler` returns an id. Pass it to `RemoveEventHandler(id)`.

## Request / response

There is no built-in server callback (like `lib.callback`). Use a pair of events with a request id:

```lua
-- client: ask and wait (call it from a thread, a command or an event handler)
local answers, nextId = {}, 0
RegisterNetEvent('bank:balanceAnswer', function(id, value) answers[id] = value end)

function GetMyBalance()
  nextId = nextId + 1
  local id = nextId
  TriggerServerEvent('bank:balanceAsk', id)
  local waited = 0
  while answers[id] == nil and waited < 5000 do Wait(50); waited = waited + 50 end
  local v = answers[id]; answers[id] = nil
  return v
end

-- server
RegisterNetEvent('bank:balanceAsk', function(id)
  local src = source
  TriggerClientEvent('bank:balanceAnswer', src, id, Balances[src] or 0)
end)
```

## Built-in events

See [Built-in events](/docs/event-reference) for everything the server and client raise by themselves: `playerConnecting`, `playerJoining`, `playerDropped`, `chatMessage`, `onResourceStart`, combat and vehicle events, and more.
