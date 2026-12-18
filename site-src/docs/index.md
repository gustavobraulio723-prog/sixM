---
title: What is multiSIX
description: multiSIX is a multiplayer platform for GTA VI — launcher, dedicated server and Lua resources. Start here.
---
# What is multiSIX

multiSIX is a multiplayer platform for GTA VI. Players use the **launcher** to find a server and join it. Server owners run the **dedicated server** on their own PC or a VPS. Developers write **resources** in Lua — game modes, jobs, menus, HUDs — in the same format FiveM uses.

!!! note "Status"
    multiSIX is in active development and the launcher is **not public yet**. These docs describe what exists today and mark experimental parts as such. Join the [Discord](https://discord.gg/T4jbvQJPBG) to follow releases.

<div class="cardgrid">
<a href="/docs/getting-started"><b>Play</b><span>Install the launcher, pick a server and join.</span></a>
<a href="/docs/server-setup"><b>Host</b><span>Run a server on Windows or Linux and open it to your friends.</span></a>
<a href="/docs/scripting"><b>Script</b><span>Write your first resource in Lua in five minutes.</span></a>
<a href="/docs/server-functions"><b>Reference</b><span>Every server and client function, and the built-in events.</span></a>
</div>

## The pieces

| Piece | Runs on | What it does |
|---|---|---|
| **Launcher** (`6M.exe`) | The player's PC | Finds and verifies GTA VI, keeps the multiSIX client up to date, lists servers, and starts the game connected to the one you chose. Installed and updated by `6M-Setup.exe`. |
| **Game client** | The player's PC, inside the game | Talks to the server, shows other players, runs the server's client scripts and draws its screens. |
| **Server** (`leonida-server`) | Your PC or a VPS, Windows or Linux | Accepts players, syncs them, runs your resources, and answers the launcher's server browser. Does not need the game or a graphics card. |
| **Resources** | The server (and the players, for client scripts) | Folders with an `fxmanifest.lua` and Lua scripts. Everything a server does on top of the base sync is a resource. |

## How a session works

1. The player opens the launcher. It checks the game files and the client version.
2. The launcher asks each server for `/info.json` (name, players, tags) and pings it.
3. The player picks a server. The launcher starts GTA VI with the server address.
4. The client connects over UDP, downloads the server's client scripts and files (checked with SHA-256), shows the loading screen, and spawns the player.
5. From here, the server is in charge: it syncs players and entities within range and runs your resources.

## Where to go next

- New player? [Getting started](/docs/getting-started).
- Coming from FiveM? Read [Coming from FiveM](/docs/coming-from-fivem) first — most of what you know applies.
- Want a working server in ten minutes? Start from one of the [example servers](/docs/example-servers).
