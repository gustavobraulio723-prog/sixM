---
title: Resources & manifest
description: The fxmanifest.lua format, resource lifecycle, exports between resources and the script sandbox.
---
# Resources & manifest

Every folder inside `resources/` that contains an `fxmanifest.lua` (or the older `__resource.lua`) is a resource. Folders in `[brackets]` are only categories and can be nested.

## fxmanifest.lua

```lua
fx_version 'cerulean'
game 'leonida'                  -- any value is accepted

author 'you'
description 'What the resource does'
version '1.0.0'

shared_script 'config.lua'                -- runs on the server and on clients, before the others
server_scripts { 'server/*.lua' }         -- server only, never sent to players
client_scripts { 'client/main.lua' }      -- downloaded and run by every player

files { 'html/**', 'data/*.meta' }        -- extra files players download
ui_page 'html/index.html'                 -- NUI page (see NUI)
loadscreen 'html/loading.html'            -- loading screen (see Loading screens)
dependency 'other-resource'               -- start that one first

map 'map.json'                            -- JSON map (see Maps)
server_export 'GetBalance'                -- a global function exported to other resources
```

| Directive | Effect |
|---|---|
| `server_script(s)` | Runs only on the server. Never sent to clients, even if a `files` glob matches it. |
| `client_script(s)` | Sent to and run by every player. |
| `shared_script(s)` | Runs on both sides, before the other scripts. |
| `file(s)` | Published for download. |
| `ui_page` | The resource's [NUI](/docs/nui) page. Included in the download automatically. |
| `loadscreen`, `loadscreen_manual_shutdown` | The server's [loading screen](/docs/loading-screens). |
| `stream/` folder | Everything inside is sent to players automatically. |
| `map` | A [JSON map](/docs/maps-and-streaming) with props, vehicles, peds and spawn points. |
| `dependency` / `dependencies` | Start these first. A circular dependency is an error. |
| `server_export 'Name'` | The server global function `Name` becomes an export. |
| `export 'Name'` / `client_export 'Name'` | Same on the client. |
| `version`, `description`, `author`, … | Metadata, readable with `GetResourceMetadata`. |

- Globs: `*` matches names in one folder, `**` matches anything including subfolders.
- Paths with `..` or absolute paths are refused.
- Directives the server does not use (for example `lua54`, `data_file`) are accepted and kept as metadata.
- The manifest is read again on every `start` / `restart`.

## Lifecycle

```text
start shop     -> starts bank (dependency), then shop
stop bank      -> onResourceStop, removes bank's commands and entities, closes its Lua
restart bank   -> stop + start (in-memory state starts over)
ensure x       -> starts it, or restarts it if it is running
refresh        -> looks for new resources
resources      -> lists them, running or stopped
```

On start: a new isolated Lua → `shared_script` → `server_script` → manifest exports → maps → event `onResourceStart(name)` for **every** resource → clients receive the new file index and download only what changed.

On stop: `onResourceStop(name)` → the resource's commands and entities are removed → its Lua is closed.

`StartResource` / `StopResource` called from a script take effect on the next tick, never in the middle of the calling script.

## Exports

```lua
-- in resource "bank" (server.lua)
exports('AddBalance', function(player, amount) ... return true, newBalance end)
exports.RemoveBalance = function(player, amount) ... end    -- same thing
function GetBalance(player) return ... end                  -- plus server_export 'GetBalance' in the manifest

-- in any other resource
local ok, balance = exports.bank:AddBalance(source, 100)
local b = exports['bank'].GetBalance(source)
```

- Calls are **synchronous** and can return several values. Each side only sees the resources of its own side.
- Arguments and results are copied as JSON: tables and `vector3` pass, **functions become `nil`**.
- An error inside the export, a missing export or a stopped resource becomes a Lua error in the caller. Wrap calls in `pcall` when the other resource may be down.
- You cannot `Wait` inside an export. If you need to wait, use an event.
- Chained exports stop at 16 levels with an error instead of hanging.

## Sandbox and errors

- Each resource has its own Lua 5.4 with no `io`, `require`, `dofile`, `os.execute` or bytecode loading.
- Memory is limited per resource (256 MB on the server; less on clients).
- A loop without `Wait` is interrupted ("ran too long without pausing"); only that coroutine dies.
- Every error (script, event, command, export, timeout) is logged with file and line and **does not stop the server or the resource**: other handlers keep running.
- A syntax error in `fxmanifest.lua` stops the resource from starting, and `start` prints why.

## Files from scripts

```lua
local text = LoadResourceFile(GetCurrentResourceName(), 'data/prices.json')
SaveResourceFile(GetCurrentResourceName(), 'data/prices.json', json.encode(prices))  -- server, inside the resource folder
```

For small per-key values, [KVP](/docs/state-and-storage#kvp) is simpler.
