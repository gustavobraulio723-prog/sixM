---
title: Troubleshooting
description: Common problems when joining or hosting a multiSIX server, and how to fix them.
---
# Troubleshooting

## Joining a server

| What you see | Likely cause | What to do |
|---|---|---|
| The server shows **Offline** in the launcher | The server is down, or its TCP port is closed | Ask the owner. Owners: open TCP on the server port and test `http://IP:30120/info.json` in a browser. |
| The server is online but joining times out | The **UDP** port is closed | Owners: allow UDP on the server port in the firewall, at the hosting provider and on the router. |
| **Server full** | `maxPlayers` reached | Try later, or owners raise `maxPlayers`. |
| **Invalid name** | Fewer than 3 characters, or symbols | Change it in **Settings → Account**. |
| **GTA VI has a problem** | Game files missing or modified | Verify the game files in your store, then press **Check** in the launcher. |
| The launcher asks for a client update | The server requires another client build | Let it download; it resumes if your connection drops. |
| **Connection lost** | Your internet dropped, or the server restarted | Join again from the launcher. |
| Asked for a password | The server is private | Ask the owner for the password. |
| Refused with a request number (for example *request #1 is waiting for approval*) | The server uses a whitelist | Send the number to the server staff and join again once approved. |

## Voice

- Nobody hears you: check **Settings → Audio & voice** — the right microphone, push-to-talk key, or automatic sensitivity. Use **Test microphone**.
- You hear nobody: check the output device and voice volume, and that the server has voice enabled.
- Type `voz` in the `F8` console to see the voice state.

## Discord does not show what you are playing

Discord must be open as the desktop app (not in a browser), and *Display current activity* must be on in Discord's activity privacy settings. In the launcher, check **Settings → Account → Show on Discord**.

## Hosting

| What you see | Likely cause | What to do |
|---|---|---|
| Port 30120 **already in use** | Another server or program uses it | Close it, or change `port` in `server.json` and give players the new address. |
| A resource does not start | Error in `fxmanifest.lua` or a script | The console prints the reason with file and line. Fix it and `ensure <name>`. |
| A script "ran too long without pausing" | A loop without `Wait` | Add `Wait(0)` (or more) inside the loop. Only that coroutine is stopped; the server keeps running. |
| Client events never arrive on the server | Missing `RegisterNetEvent` | Register every event that players may trigger. |
| `server.json` is ignored | Invalid JSON | The server prints the error on start. Validate the file and restart. |

## Still stuck?

Ask on the [Discord](https://discord.gg/T4jbvQJPBG). Include what you did, what you expected, and the console or log lines around the problem.
