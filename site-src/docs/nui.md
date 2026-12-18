---
title: NUI (HTML pages)
description: Draw menus, HUDs and phones over the game with HTML, CSS and JavaScript, like FiveM's NUI.
---
# NUI (HTML pages)

A resource can have a web page drawn over the game with a transparent background — menus, HUDs, phones, inventories, shops. It works like FiveM's NUI.

!!! note "Two ways to draw screens"
    NUI is full HTML/CSS/JS. For simple menus and HUDs without a browser, see [SetUi screens](/docs/in-game-ui). The two can be mixed.

## Manifest

```lua
fx_version 'cerulean'
game 'leonida'

ui_page 'html/index.html'          -- included in the download automatically
files {
  'html/style.css',
  'html/app.js',
  'html/img/*.png',
}
client_script 'client.lua'
```

## Lua ↔ page

| Lua (client script) | Page (JavaScript) |
|---|---|
| `SendNUIMessage({ action = 'open', cars = list })` | `window.addEventListener('message', (e) => e.data.action)` |
| `RegisterNUICallback('spawn', function(data, cb) ... cb({ ok = true }) end)` | `` fetch(`https://${GetParentResourceName()}/spawn`, { method: 'POST', body: JSON.stringify({ model: 'x' }) }) `` |
| `SetNuiFocus(true, true)` | The page gets keyboard and mouse (cursor visible). |
| `SetNuiFocus(false, false)` | Control goes back to the game. The page stays visible (good for a HUD). |
| `IsNuiFocused()` | — |
| `GetParentResourceName()` | Also available in the page. |

`RegisterNuiCallback` (lower-case *ui*) is the same function.

## Example: a garage menu

```lua
-- client.lua
RegisterCommand('garage', function()
  SendNUIMessage({ action = 'open', cars = { 'car_a', 'car_b' } })
  SetNuiFocus(true, true)
end)

RegisterNUICallback('choose', function(data, cb)
  TriggerServerEvent('garage:spawn', data.model)  -- the server checks the model
  SetNuiFocus(false, false)
  cb({ ok = true })
end)

RegisterNUICallback('close', function(_, cb)
  SetNuiFocus(false, false)
  cb({})
end)
```

```html
<!-- html/index.html -->
<div id="menu" hidden></div>
<script>
  const res = GetParentResourceName();
  const post = (name, body) => fetch(`https://${res}/${name}`, { method: 'POST', body: JSON.stringify(body || {}) }).then(r => r.json());

  addEventListener('message', (e) => {
    if (e.data.action !== 'open') return;
    const menu = document.getElementById('menu');
    menu.innerHTML = e.data.cars.map(c => `<button data-c="${c}">${c}</button>`).join('');
    menu.hidden = false;
  });
  document.addEventListener('click', (e) => {
    const c = e.target.dataset.c;
    if (c) { post('choose', { model: c }); document.getElementById('menu').hidden = true; }
  });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') post('close'); });
</script>
```

## Details

- The callback's `data` arrives as a Lua table (the JSON body). What you pass to `cb(...)` returns to the page as JSON. Callbacks may use `Wait`.
- jQuery's `$.post` (XMLHttpRequest) works too.
- You can load libraries from a CDN, use Vue or React, web fonts, and so on.
- `F8` always gives control back to the game, even if a script forgot to release focus.
- Resources started later are drawn above earlier ones.
- Pages run in Microsoft Edge WebView2, which ships with Windows 10 and 11.
- `SendNuiMessage(jsonText)` sends an already-encoded JSON string.

!!! experimental "Not yet available"
    `SetNuiFocusKeepInput` and `nui://` URLs are not implemented.
