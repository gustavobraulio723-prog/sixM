---
title: The launcher
description: Screens, settings and files of the multiSIX launcher (6M.exe) and its installer (6M-Setup.exe).
---
# The launcher

The launcher (`6M.exe`) is where players find servers and where multiSIX keeps itself up to date. It is a single window with a few screens.

## Screens

### Home
A featured server with a large **Play** button, your last server, a rail of servers you can filter by mode (Roleplay, Racing, Freeroam, PVP) and the news feed.

### Servers
The full list. Each row shows the name, tags, players (with how full the server is) and ping. You can:

- search by name, IP or `#tag`;
- filter and sort;
- open a server's details: description, who is playing now, and **Connect**;
- connect directly with **Connect by IP** (`host:port`).

The launcher refreshes each server's status every 15 seconds.

### Favorites and History
Servers you starred, and servers you joined.

### Settings

| Section | What is there |
|---|---|
| Account | Player name, your characters on the selected server, and whether Discord shows what you are playing. |
| Game | GTA VI folder, the multiSIX client folder and version, **Repair files** (checks every client file and downloads anything missing or modified). |
| Audio & voice | Voice on/off, push-to-talk or automatic, microphone and output device, volumes, sensitivity. |
| Keys | Talk, change range, mute microphone, starting range. |
| Graphics | Launcher animations, moving background, film grain. The game's own graphics are set in GTA VI. |
| Language | English (default), Português, Français. Applies to the launcher immediately and to the game the next time you join. |
| About | Versions, refresh the server list, run a server on this PC. |

## Joining a server

When you press **Play**, the launcher runs these steps and shows each one:

1. **Checking the game** — quick check of the GTA VI files.
2. **Server version** — if the server requires a different client build, the launcher downloads it (resumable, every file checked with SHA-256, three retries).
3. **Opening GTA VI**.
4. **Connecting to the server** and **Joining**.

If anything fails, the launcher tells you why and offers **Try again**.

## Discord presence

With Discord's desktop app open, your profile can show *Playing multiSIX* with the server name, players (for example *15 of 64*), time played, and buttons to the server's website and Discord. While you are in the launcher it shows that you are choosing a server. Turn it off in **Settings → Account → Show on Discord**.

## Files on your PC

| Path | What it is |
|---|---|
| `launcher.config.json` (next to `6M.exe`) | Launcher configuration: server list URL, game path, client manifest. |
| `%APPDATA%\LeonidaVIOnline\settings.json` | Your preferences, including `"language"`. |
| `%APPDATA%\LeonidaVIOnline\license.key` | Your PC's license key. **Keep it private** — it is how servers recognise you. |
| `%APPDATA%\LeonidaVIOnline\cache\loading` | Cached server loading screens (refreshed after 1 day, deleted after 30). |
| `%LOCALAPPDATA%\LeonidaVI\voice.json` | Voice settings. |
| `%LOCALAPPDATA%\LeonidaVI\cache\servers\<ip_port>\` | Files downloaded from each server's resources. |

!!! note
    Some folder names still use the project's earlier working name (*Leonida VI Online*). They are correct as written.
