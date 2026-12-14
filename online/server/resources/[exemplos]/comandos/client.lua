-- client_script: roda no PC de cada jogador (baixado do servidor ao entrar)

RegisterNetEvent('comandos:notificar', function(texto)
    ShowNotification('Anúncio: ' .. texto)
end)

RegisterNetEvent('comandos:hora', function(hora)
    TriggerEvent('chat:addMessage', { args = { 'Servidor', 'Hora no servidor: ' .. hora } })
end)

-- comando local: roda só no seu cliente, nem vai para o servidor
RegisterCommand('ajuda', function()
    TriggerEvent('chat:addMessage', { color = { 0, 229, 255 }, args = { 'Ajuda', '/car [modelo]  /dv  /prop [modelo]  /limparprops  /tp x y  /pos  /players  /hora  /hud' } })
end)

RegisterCommand('hora', function()
    TriggerServerEvent('comandos:pedirHora')
end)
