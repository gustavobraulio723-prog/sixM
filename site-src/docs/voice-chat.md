---
title: Voice chat
description: Proximity voice in multiSIX — ranges, push-to-talk, devices, and the server settings.
---
# Voice chat

multiSIX has 3D proximity voice built in. You hear players near you, louder the closer they are and from the side they are on. The server decides who receives your voice and never sends it to anyone out of range.

## For players

Open **Settings → Audio & voice** and **Keys** in the launcher. Changes apply immediately, even with the game open.

| Option | What it does |
|---|---|
| Voice chat | Turns your microphone and other players' voices on or off. |
| Push to talk / Automatic | Hold a key to talk, or let the microphone open when you speak above the sensitivity. |
| Talk | Push-to-talk key. Default **N**. |
| Change range | Cycles **Whisper (3 m)**, **Normal (8 m)** and **Shout (20 m)**. Default **F11**. |
| Mute microphone | Optional key to mute and unmute. |
| Microphone / Output | Which device to use, or the Windows default. |
| Microphone volume / Voice volume | 0 to 200%. |
| Sensitivity | In automatic mode, drag the marker: above it the microphone opens. A live meter shows your level. |
| Test microphone | Hear yourself on the selected output. Use headphones. |

In the game, a bar at the bottom of the screen shows your range and key and lights up when you talk. Type `voz` in the `F8` console to see the voice state.

## For server owners

In `server.json`:

```json
"voiceEnabled": true,
"voiceRanges": [3, 8, 20]
```

`voiceRanges` are whisper, normal and shout, in metres, for everyone on the server. Each person talking uses about 25 kbps (Opus, 20 ms packets), and only towards players in range.

## For scripts

| Side | Function |
|---|---|
| Server | `SetPlayerVoiceMuted(id, true)` (also `MumbleSetPlayerMuted`) — nobody hears that player. |
| Server | `IsPlayerTalking(id)` — `true` while the player is talking. |
| Client | Local event `'6m:voz'` with range, name, talking and muted — use it to draw your own voice HUD. |
