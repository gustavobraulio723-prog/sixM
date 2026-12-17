-- /anuncio <texto>  (só quem tem command.anuncio: add_ace group.admin command.anuncio allow)
RegisterCommand('anuncio', function(source, args)
    local texto = table.concat(args, ' ')
    local n = GetResourceKvpInt('anuncios') + 1
    SetResourceKvpInt('anuncios', n)
    GlobalState.ultimoAnuncio = texto
    TriggerClientEvent('chat:addMessage', -1, { args = { 'Anúncio #' .. n, texto } })
end, true)
