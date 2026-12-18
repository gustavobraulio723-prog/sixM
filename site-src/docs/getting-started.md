---
title: Getting started
description: Install the multiSIX launcher, point it at GTA VI, pick a server and join.
---
# Getting started

Everything a player needs goes through the launcher: it checks your game, keeps the multiSIX client up to date and connects you to servers.

!!! note "The launcher is not released yet"
    The download opens on [multisix.net](/) when testing is finished. The steps below describe the launcher as it works today, so you know what to expect.

## Requirements

- Windows 10 or 11, 64-bit.
- Your own copy of **GTA VI**, installed and intact. multiSIX does not include the game and does not change its files.
- An internet connection. Servers use UDP and TCP on the port the owner chose (usually `30120`).

## 1. Install

Run `6M-Setup.exe`. It installs the launcher (`6M.exe`) and, every time you open it, checks for updates and downloads only the files that changed. Updates are signed: a tampered file is not installed.

## 2. Tell it where GTA VI is

On first start the launcher looks for the game by itself. If it cannot find it, it asks **"Where is GTA VI?"** — choose the game folder. You can change it later in **Settings → Game**.

The launcher then checks the game files. If something is missing or modified, it tells you which files and blocks online play until they are repaired (verify the game files in your store, then press **Check**). The full check only runs again when the folder changes or you ask for it; before each start there is a quick check.

## 3. Choose a name

Click the player chip at the top, or go to **Settings → Account**. Names have 3 to 20 characters: letters, numbers, space, `-` and `_`. If the name is taken on a server, you join as `Name (2)`.

You do not need an account or a password. The launcher creates a private **license key** for your PC; servers use it to recognise you, keep your characters and apply bans to the person rather than the name.

## 4. Pick a server and play

- **Home** shows a featured server, your last server and the latest news.
- **Servers** lists every server with players, ping and tags. Search by name, IP or `#tag`, filter, sort, and star favourites. **History** keeps the servers you joined.
- Select a server to see its description and who is online, then press **Play** (or double-click).
- To join a server that is not listed, type its address in **Connect by IP** — for example `203.0.113.10:30120`.

If the server has a password, the launcher asks for it. It is only kept in memory.

The launcher then checks the game, makes sure your client matches the server version, opens GTA VI and connects. You see the server's loading screen while its files download.

## In the game

| Key | Action |
|---|---|
| `T` or `Enter` | Open the chat. Commands start with `/`. |
| `F8` | Console. `connect ip:port`, `disconnect`, `quit`, and the server's commands without the `/`. |
| `N` (hold) | Push to talk, if voice is set to push-to-talk. |
| `F11` | Change voice range: whisper, normal, shout. |

Servers can bind their own keys (for example `F2` for a menu or `I` for an inventory). Their keys only work while no screen has focus and the chat is closed.

## Next

- [The launcher](/docs/launcher) — every screen and setting.
- [Voice chat](/docs/voice-chat) — microphone, ranges and keys.
- [Troubleshooting](/docs/troubleshooting) — when something does not work.
