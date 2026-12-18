---
title: Server setup
description: Run a multiSIX server on Windows or Linux, open the port, and manage it from the console.
---
# Server setup

The multiSIX server (`leonida-server`) is a single program. It does not run the game and does not need a graphics card, so a small VPS or the PC you play on is enough.

!!! note "Getting the server"
    Server builds are not published yet. The [example servers](/docs/example-servers) include a ready-to-run Windows build; ask on [Discord](https://discord.gg/T4jbvQJPBG) for access during testing. The launcher's **Settings → About → My server** also starts a server on your PC.

## Folder layout

```text
my-server/
├─ leonida-server.exe        (leonida-server on Linux)
├─ server.json               created with defaults on first start
└─ resources/
   ├─ [base]/                [brackets] = just a category
   │  └─ my-gamemode/
   │     └─ fxmanifest.lua
   └─ my-script/
```

## Windows

1. Put `leonida-server.exe` and `server.json` in a folder, for example `C:\multisix-server`.
2. Open a command prompt in that folder and run:

```bat
leonida-server.exe
```

3. When the console says the server is listening on port 30120, it is up. Keep the window open.

The example servers include a `.bat` file that does this with a double-click.

## Linux (VPS)

```bash
# copy leonida-server and server.json to /opt/leonida, then:
chmod +x /opt/leonida/leonida-server
cd /opt/leonida && ./leonida-server
```

To keep it running 24/7 and start it after a reboot, use the systemd unit shipped with the server (`leonida-server.service`):

```bash
sudo useradd -r -s /usr/sbin/nologin leonida && sudo chown -R leonida /opt/leonida
sudo cp /opt/leonida/leonida-server.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now leonida-server
journalctl -u leonida-server -f      # live log: joins, leaves, chat
```

The unit expects the server in `/opt/leonida`, running as the user `leonida`, with `--config /opt/leonida/server.json`. Edit those lines if you use another folder.

## Open the port

The game uses **UDP** and the launcher's server browser uses **TCP**, both on the same port (`30120` by default).

```bat
:: Windows, command prompt as administrator
netsh advfirewall firewall add rule name="multiSIX UDP" dir=in action=allow protocol=UDP localport=30120
netsh advfirewall firewall add rule name="multiSIX TCP" dir=in action=allow protocol=TCP localport=30120
```

```bash
# Linux with ufw
sudo ufw allow 30120/udp && sudo ufw allow 30120/tcp
```

On a VPS, also allow the port in the provider's firewall panel. At home, forward port 30120 (UDP and TCP) on your router to the PC running the server.

**Quick test:** open `http://YOUR-IP:30120/info.json` in a browser. If you see your server's name, TCP is open. `/players.json` lists who is online.

## Playing with friends over a VPN

If you cannot open ports, a virtual LAN such as Radmin VPN works: everyone joins the same network, the host starts the server, and friends connect to the host's VPN address (for example `26.x.x.x:30120`) with **Connect by IP**.

!!! warning
    Do not give admin rights to `ip:127.0.0.1` if your server sits behind a tunnel or proxy (playit, ngrok…). Every player would arrive with that address.

## Console commands

Type these in the server window.

| Command | What it does |
|---|---|
| `status` | Players online with ping and position. |
| `say <text>` | Message to everyone. |
| `players` | Ids, names and identifiers. |
| `kick <id> [reason]` | Remove a player. |
| `ban …`, `unban …`, `bans` | Bans. See [Administration](/docs/administration). |
| `resources` | Resources found and whether they are running. |
| `ensure <name>` | Start, or restart if already running. |
| `start` / `stop` / `restart <name>` | Resource control. |
| `refresh` | Look for new or changed resources. |
| `entities` | How many vehicles, props and peds exist. |
| `save` | Save accounts and positions now. |
| `help`, `adminhelp` | Lists of commands. |
| `quit` | Shut down, telling players first. |

Any command a resource registers with `RegisterCommand` also works here, without the `/`, with `source = 0`.

## Updating resources live

Edit a script, save, and run `restart <name>`. Connected players download the new version automatically — only the files that changed.

## Load testing

`leonida-bots` connects fake players to see how the server behaves before you invite people:

```bash
leonida-bots --host YOUR-IP --port 30120 --count 20
```

Every two seconds it prints how many are connected, how many each one sees, ping and bandwidth.

## Next

- [server.json reference](/docs/server-json) — every setting.
- [Administration](/docs/administration) — groups, bans, whitelist.
- [Your first resource](/docs/scripting).
