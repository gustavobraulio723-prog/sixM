print('hello: servidor pronto')
AddEventHandler('playerJoining', function()
    TriggerClientEvent('hello:oi', source, GetPlayerName(source))
end)
