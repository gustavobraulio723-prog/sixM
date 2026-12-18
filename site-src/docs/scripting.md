---
title: Your first resource
description: Write a multiSIX resource in Lua — a command, a server event and a client notification — in five minutes.
---
# Your first resource

A resource is a folder inside `resources/` with an `fxmanifest.lua`. Server scripts run on the server; client scripts are downloaded and run by every player. Both are **Lua 5.4**.

## 1. Create the folder

```text
resources/
└─ hello/
   ├─ fxmanifest.lua
   ├─ server.lua
   └─ client.lua
```

## 2. The manifest

```lua
-- resources/hello/fxmanifest.lua
fx_version 'cerulean'
game 'leonida'

author 'you'
description 'My first multiSIX resource'
version '1.0.0'

server_script 'server.lua'
client_script 'client.lua'
```

## 3. Server script

```lua
-- resources/hello/server.lua
RegisterCommand('hello', function(source, args)
  local name = GetPlayerName(source)
  print(name .. ' said hello')
  TriggerClientEvent('hello:reply', source, 'Hello, ' .. name .. '!')
end)

AddEventHandler('playerJoining', function()
  local src = source
  TriggerClientEvent('chat:addMessage', -1, {
    args = { 'Server', GetPlayerName(src) .. ' joined' }
  })
end)
```

## 4. Client script

```lua
-- resources/hello/client.lua
RegisterNetEvent('hello:reply', function(text)
  ShowNotification(text)
end)

RegisterKeyMapping('hello', 'Say hello', 'keyboard', 'F6')
```

## 5. Start it

Add `"hello"` to `"resources"` in `server.json`, or type in the server console:

```text
ensure hello
```

Join the server and type `/hello` in chat, or press `F6`. Change a script, save, and run `restart hello`: players get the new version automatically.

## What just happened

- `RegisterCommand` made `/hello` available in chat and in the `F8` console. On the server, `source` is the player's id (`0` for the console).
- `TriggerClientEvent(name, target, ...)` sent an event to one player (`-1` sends to everyone).
- The client accepted it because it called `RegisterNetEvent` for that name. Net events that nobody registered are ignored.
- `RegisterKeyMapping` bound a key to a command.
- `print` on the server goes to the console as `[hello] …`. On the client it goes to the client log.

## Rules worth knowing early

- **Save `source` in a local** before `Wait` or `SetTimeout`. Another event may change it meanwhile.
- **Never loop without `Wait`**. A loop that runs too long is stopped with an error (only that coroutine dies; the server keeps going).
- **Validate everything on the server.** Players can send any event you registered, with any arguments.
- Each resource runs in its own Lua, without `io`, `os.execute`, `require`, `dofile` or bytecode. Memory is limited per resource.
- Errors are logged with resource, file and line and never take the server down.

## Next

- [Resources & manifest](/docs/resources) — every manifest directive, exports, lifecycle.
- [Events](/docs/events) — how server and client talk.
- [NUI](/docs/nui) and [SetUi](/docs/in-game-ui) — screens.
- [Server functions](/docs/server-functions) and [Client functions](/docs/client-functions).
