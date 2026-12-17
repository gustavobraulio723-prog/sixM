-- loadscreen_manual_shutdown 'yes': a tela fica até o script mandar sair
AddEventHandler('onClientResourceStart', function(nome)
    if nome == GetCurrentResourceName() then
        SetTimeout(2000, function() ShutdownLoadingScreenNui() end)
    end
end)
