---
title: server.cfg (FiveM style)
description: Configure a multiSIX server with a FiveM-style server.cfg instead of server.json.
---
# server.cfg (FiveM style)

If you are used to FiveM, you can configure the server with a `server.cfg`. The server reads it, turns it into the same settings as [server.json](/docs/server-json), and turns on the [platform API](/docs/state-and-storage) automatically.

```bash
leonida-server +exec server.cfg
# or
leonida-server --config server.cfg
```

## Example

```bash
# server.cfg
endpoint_add_udp "0.0.0.0:30120"
sv_hostname "My multiSIX server"
sv_maxclients 48
set resources_dir "resources"

# set = server only; setr = also sent to clients (GetConvar in client scripts)
set my_api "http://127.0.0.1:8080"
setr server_language "en"

# permissions (ACE)
add_ace group.admin command allow
add_principal identifier.license:YOUR_LICENSE group.admin

ensure my-gamemode
ensure chat-commands
```

## Supported commands

| Command | Effect |
|---|---|
| `ensure <name>` / `start <name>` | Adds the resource to the start list. |
| `stop <name>` | Removes it from the list. |
| `set`, `sets`, `setr <key> <value>` | Convar. `setr` is also replicated to clients. |
| `sv_hostname`, `sv_projectName` | Server name. |
| `sv_projectDesc` | Description. |
| `sv_maxclients` | `maxPlayers`. |
| `sv_password` | Server password. |
| `sv_master1` | Public server list address. |
| `endpoint_add_udp` / `endpoint_add_tcp` | The port is taken from the address. |
| `resources_dir` | Resources folder. |
| `exec <file>` | Reads another cfg file (up to 4 levels deep). |
| `add_ace`, `remove_ace`, `add_principal`, `remove_principal` | Permissions. See [Administration](/docs/administration). |
| `setr sixm_<key> <value>` | A client option for the whole world, sent to every player on join and whenever it changes (same as the `game` object in `server.json`). |

FiveM commands that do not apply — `sv_licenseKey`, `sv_enforceGameBuild`, `onesync`, `load_server_icon`, `sv_scriptHookAllowed`, `sv_endpointPrivacy`, `sets_tags` — are accepted and ignored, so an existing file does not fail. Anything else is reported with file and line and skipped.
