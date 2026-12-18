---
title: Loading screens
description: Show your own loading screen while players join — a simple JSON card or a full HTML page from a resource.
---
# Loading screens

Players see your loading screen while they join: in the launcher, and in the game while the server's files download and the world loads. There are two ways to make one.

## 1. A resource with an HTML page (recommended)

Declare the page in a resource's manifest with `loadscreen`. The page is a normal web page shown over the game while the player joins.

```lua
-- fxmanifest.lua
fx_version 'cerulean'
game 'leonida'

loadscreen 'html/loading.html'
files {
  'html/loading.html',
  'html/style.css',
  'html/background.jpg',
}
```

Start the resource first in `server.json` (`"resources": ["my-loadscreen", …]`).

The client sends load progress to the page as a message:

```js
window.addEventListener('message', (e) => {
  const m = e.data;
  if (m.eventName === 'loadProgress') {
    setBar(m.loadFraction); // 0..1
  }
});
```

By default the screen closes when the player has spawned. To close it yourself — for example after a character selection — add `loadscreen_manual_shutdown 'yes'` to the manifest and call `ShutdownLoadingScreenNui()` from a client script. `SixmLoadingScreenActive()` tells you whether it is still on screen.

Without any `loadscreen` resource, the client draws nothing of its own while the world loads.

!!! tip
    Both example servers include one: `ouro-ui` in Base 6M and `rp-base` in Base RP. Copy one and change the image and text.

## 2. A card in server.json

For a quick card without a resource, set `loadingScreen` in `server.json`. It is sent in the server's `info.json`, so the launcher can show it before the game opens.

```json
"loadingScreen": {
  "image": "https://example.com/background.jpg",
  "title": "Leonida Life",
  "text": "Serious roleplay. Read the rules before you start.",
  "color": "#e2b95f",
  "rules": ["Respect other players", "Stay in character", "No cheats"],
  "music": "https://example.com/theme.mp3"
}
```

Instead of the object you can give an `https://` URL that returns it.

| Field | Limit |
|---|---|
| `image` | PNG or JPEG, up to 8 MB and 4096 px per side. |
| `music` | MP3 or WAV, up to 12 MB. |
| `title` | 80 characters. |
| `text` | 1200 characters. |
| `rules` | Up to 12 rules of 200 characters. |
| `color` | `#rrggbb` only. |

Every field is optional. Missing or invalid fields fall back to the default look. Players' launchers cache the files for a day.
