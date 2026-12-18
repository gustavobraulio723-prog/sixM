---
title: Administration
description: Groups and permissions, bans, whitelist, server password, staff logins and the audit log.
---
# Administration

Access control is part of the server. Everything is configured in `server.json` (or with ACE lines in [server.cfg](/docs/server-cfg)), and every admin action is written to an audit log.

## Identifiers

Every player has identifiers. Use them in principals, bans and the whitelist.

| Identifier | Example | Notes |
|---|---|---|
| `license:` | `license:3f9a…` | From the player's launcher license key. Tied to the PC, not the name. **Use this to grant power.** |
| `ip:` | `ip:26.10.20.30` | Where the player connected from. |
| `name:` | `name:Ana` | Anyone can type any name. Fine for bans and whitelists, **never** for admin rights. |

`GetPlayerIdentifiers(src)` returns them in that order, license first.

## Groups and permissions

```json
"admin": {
  "groups": {
    "user":      { "inherits": [], "permissions": [] },
    "moderator": { "inherits": ["user"], "permissions": ["command.kick", "command.ban", "command.unban", "command.bans", "command.players", "command.say", "command.perms"] },
    "admin":     { "inherits": ["moderator"], "permissions": ["*"] }
  },
  "principals": { "license:3f9a…": "admin", "ip:26.10.20.30": "moderator" },
  "logins": [ { "group": "admin", "secretSha256": "<sha256 of the secret>" } ],
  "bansFile": "bans.json",
  "auditFile": "audit.log"
}
```

- Permissions are `command.<name>` for each command — the built-in admin commands and any `RegisterCommand(..., true)`.
- `*` grants everything, `command.*` grants a prefix, and `-command.ban` denies (a deny always wins).
- Everyone is in `user`. `admin.immune` protects a player from kicks and bans by anyone but the console (the `admin` group has it through `*`).
- **Staff logins**: a staff member types `/login <secret>` in chat and gets the group until they leave. Generate the hash with `printf '%s' 'my secret' | sha256sum`. Five wrong secrets in a row kick the player.
- In scripts: `IsPlayerAceAllowed(src, 'command.fix')`.

## Commands

Run them in the console, or in chat with `/` if you have the permission.

| Command | What it does |
|---|---|
| `players` | Ids, names and identifiers. |
| `kick <id> [reason]` | Remove a player. |
| `ban <id\|ip:…\|name:…\|license:…> <30m\|2h\|7d\|1w\|perm> [reason]` | Ban. By id it bans the player's identifiers; offline players by identifier. |
| `unban <#n\|identifier>` | Remove a ban. |
| `bans` | Active bans (saved in `bansFile`). |
| `whitelist on\|off\|add <id>\|remove <id>\|list` | Whitelist (changes last until restart; edit the JSON to keep them). |
| `password <new>\|off` | Change or remove the password until restart. |
| `setgroup <identifier> <group\|none>` | Give a group until restart. Nobody can give a group with more power than their own. |
| `perms [id]` | A player's groups. |
| `audit [n]` | Last admin actions. |
| `say <message>` | Server announcement. |
| `login <secret>` / `logout` | Chat only. |

## Password and whitelist

```json
"password": "",
"whitelist": { "enabled": false, "identifiers": ["license:3f9a…", "ip:26.10.20.30"] }
```

The launcher asks players for the password when a server has one. Five wrong passwords from the same IP within a minute block that IP for a minute.

## FiveM-style ACE

With `"platform": true` or a `server.cfg`, `add_ace`, `remove_ace`, `add_principal` and `remove_principal` work from the console, from `server.cfg` and from `ExecuteCommand`:

```bash
add_ace group.admin command allow
add_principal identifier.license:3f9a… group.admin
```

## Audit log

Every admin action — and every denied attempt — goes to `audit.log` with date, who, action and details. Passwords and secrets are never written.
