RegisterNetEvent('loja:resultado', function(ok, texto)
    TriggerEvent('chat:addMessage', { color = ok and { 120, 220, 120 } or { 255, 90, 90 }, args = { 'Loja', texto } })
end)

-- comando local: lista os itens (Config vem do shared_script) sem ir ao servidor
RegisterCommand('loja', function()
    for nome, item in pairs(Config.itens) do
        TriggerEvent('chat:addMessage', { args = { 'Loja', ('%s — $%d'):format(nome, item.preco) } })
    end
end)
