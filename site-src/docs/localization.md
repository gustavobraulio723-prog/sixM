---
title: Languages in resources
description: How multiSIX handles English, Português and Français, and how to translate your own resources.
---
# Languages in resources

English is multiSIX's main language. Players can switch to Português (`pt`) or Français (`fr`). Anything without a translation falls back to English; anything without English shows its key, so text is never empty.

## How the player's language travels

1. The player picks **EN / PT / FR** in the launcher (top bar or **Settings → Language**).
2. The launcher saves it and passes it to the game client.
3. Client scripts read it, and each translated resource tells the server: `TriggerServerEvent('multisix:idioma', 'fr')`.
4. The server sends every player messages in their own language. Until a player's language arrives (right after joining), the server's default applies: convar `idioma` in `server.json` (default `en`).

## Translating a resource

Copy the shared `locale.lua` helper into your resource (the example servers include it) and add a `locales/` folder:

```lua
-- fxmanifest.lua (in this order)
shared_script 'locale.lua'
shared_script 'locales/en.lua'
shared_script 'locales/pt.lua'
shared_script 'locales/fr.lua'
```

```lua
-- locales/en.lua
Locales.en = {
  balance = "Wallet: ${1} | Bank: ${2}",
  not_enough = "You don't have enough money.",
}

-- locales/pt.lua
Locales.pt = {
  balance = "Carteira: ${1} | Banco: ${2}",
  not_enough = "Você não tem dinheiro suficiente.",
}
```

| Function | Where | What it does |
|---|---|---|
| `T('key', ...)` | Client and server | On the client: the player's language. On the server: the server's default. |
| `TP(src, 'key', ...)` | Server | In the language of player `src`. On the client it is the same as `T`. |

`{1}`, `{2}` … are replaced by the extra arguments, in any order the translation needs.

```lua
-- server
RegisterCommand('balance', function(source)
  local w, b = GetWallet(source), GetBank(source)
  TriggerClientEvent('chat:addMessage', source, { args = { 'Bank', TP(source, 'balance', w, b) } })
end)
```

On the client, `__idioma()` returns the player's language code if you need it directly.

## Tips

- Never compare translated text in code. Store a state or a key instead.
- Keep the same keys in every language file and the same `{n}` placeholders.
- Write the English text first; it is what everyone sees when a translation is missing.
