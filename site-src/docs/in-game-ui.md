---
title: SetUi screens
description: Describe a screen as a Lua table and let the multiSIX client draw it inside the game — no browser needed.
---
# SetUi screens

`SetUi` draws a screen **inside the game** from a Lua table: columns, rows, text, buttons, inputs, lists, icons and images. There is no HTML and no browser, so it is light and starts instantly. The example servers use it for HUDs, the inventory, the bank and the character screen.

!!! experimental "API draft"
    Fields may be added. Names documented here will not change. Field names are in Portuguese (`tipo`, `texto`, `botao`…), the language the API was first written in.

## Minimal example

```lua
-- client.lua
RegisterCommand('menu', function()
  SetUi('mymenu', {
    tipo = 'coluna', posicao = 'centro', largura = 420, padding = 20, espaco = 10,
    fundo = '#000000e6', esc = 'close',
    { tipo = 'texto', texto = 'MY MENU', fonte = 'titulo', tamanho = 34 },
    { tipo = 'entrada', id = 'name', dica = 'Your name' },
    { tipo = 'botao', texto = 'Send', acao = 'send' },
    { tipo = 'botao', texto = 'Close', acao = 'close' },
  })
  SetNuiFocus(true, true)    -- keyboard and mouse go to the screen
end)
RegisterKeyMapping('menu', 'Open my menu', 'keyboard', 'F2')

RegisterNuiCallback('send', function(d)
  TriggerServerEvent('myresource:name', d.valores.name)
end)

RegisterNuiCallback('close', function()
  RemoveUi('mymenu')
  SetNuiFocus(false, false)
end)
```

## Functions

| Function | What it does |
|---|---|
| `SetUi(name, screen)` | Shows (or replaces) this resource's screen `name`. Call again with a new table to update it. |
| `RemoveUi(name)` | Removes the screen. |
| `SetNuiFocus(keyboard, mouse)` | `true` sends keyboard and mouse to the screens (free cursor, game input paused). `false` returns them to the game. |
| `IsNuiFocused()` | Whether screens have focus. |
| `RegisterNuiCallback(action, fn)` | Called when a button or list item with that `acao` is clicked, or Enter is pressed in an input. |

The callback receives `d` with `d.acao` (action), `d.dados` (the button's or item's data), `d.indice` (list index) and `d.valores` (the text of **every** input on the same screen, by `id`).

## The screen table

Sizes are in pixels of a **1920 × 1080** screen; the client scales them. The outer table is the root; children go in the array part: `{ ..., {child1}, {child2} }`.

**Any element:** `largura` (width), `altura` (height), `fundo` (background `'#rrggbb'` or `'#rrggbbaa'`), `raio` (corner radius), `padding`, `visivel` (`false` hides), `borda`, `borda_foco`, `borda_largura`, `brilho` (halo in px, up to 16), `fundo_fim` + `gradiente = 'vertical'` (gradient).

**Root only:** `posicao` = `'centro'` (default), `'esquerda'`, `'direita'`, `'topo'`, `'baixo'`, `'topo-esquerda'`, `'topo-direita'`, `'baixo-esquerda'`, `'baixo-direita'`; `x`, `y` (offset in px); `esc = 'action'` (Esc calls it).

| `tipo` | Meaning | Fields |
|---|---|---|
| `'coluna'` | Column | Children stacked; `espaco` (gap); `alinhar = 'esquerda' / 'centro' / 'direita'`. |
| `'linha'` | Row | Children side by side; `espaco`. |
| `'texto'` | Text | `texto`, `tamanho` (20), `cor`, `fonte = 'normal' / 'titulo'`, `alinhar`, `espacamento`, `contorno`. Wraps by itself. |
| `'botao'` | Button | `texto`, `acao`, `dados` (any table, returned in the callback), `cor`, `fundo`, `desligado` (disabled). |
| `'entrada'` | Text input | `id`, `valor`, `dica` (placeholder), `max` (characters), `acao` (Enter), `rotulo` (small label). |
| `'lista'` | List | `itens = { {texto = '…', dados = …}, … }`, `acao`, `selecionado`, `linhas` (visible rows; scrolls). |
| `'rolagem'` | Scroll area | Fixed `altura`, scrolls with the wheel or by dragging the bar; `id`; `acao` is called near the end (load more). |
| `'camada'` | Layers | Children on top of each other, each with its own `posicao`, `x`, `y`. |
| `'arco'` | Gauge | Speedometer: `largura` (diameter), `valor`, `maximo` (200), `marcas`, `inicio` / `fim` (degrees), `cor`. |
| `'icone'` | Icon | `icone = 'coracao' / 'escudo' / 'mic' / 'seta' / 'comida' / 'bebida' / 'estresse' / 'oxigenio' / 'farol' / 'motor' / 'porta'`, `largura`, `cor`. |
| `'imagem'` | Image | `imagem = 'logo'` (multiSIX logo) or `'rosto:<id>'` (face photo of a catalogue ped); `largura` and/or `altura`. |
| `'diagonal'` | Line | Diagonal stroke across the box; `cor`, `grossura`. |
| `'espaco'` | Spacer | Only takes `largura` / `altura`. |

## Keyboard with focus

Tab moves between inputs; Enter in an input calls its `acao`; ↑ / ↓ change the selected list item; Enter on the list calls its `acao`; Esc calls the root's `esc`.

## Data for HUDs

- `SixmGetHudInfo()` — `{ carro, kmh, motor, porta, oxigenio, submerso }`: in a vehicle, speed, engine, door, breath (0–1), underwater. `nil` before the first reading.
- The local event `'6m:voz'` — voice range, name, talking and muted.
- `SixmLoadingScreenActive()` — whether the loading screen is still on top.

## Limits

No game natives directly from scripts (`Citizen.InvokeNative` is `nil`), no `io`, `os.execute`, `require` or file access. A script stuck in a loop is stopped after 2 seconds of CPU time.
