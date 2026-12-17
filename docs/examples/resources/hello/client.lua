RegisterNetEvent('hello:oi', function(nome)
    print('Olá, ' .. nome .. '!')
    ShowNotification('Bem-vindo, ' .. nome)
end)
