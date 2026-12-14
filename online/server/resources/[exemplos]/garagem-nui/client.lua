local aberto = false

local function abrir()
    aberto = true
    SetNuiFocus(true, true) -- mouse e teclado vão para a página
    SendNUIMessage({ action = 'abrir', jogador = GetPlayerName(PlayerId()), carros = Garagem })
end

local function fechar()
    aberto = false
    SetNuiFocus(false, false)
    SendNUIMessage({ action = 'fechar' })
end

RegisterCommand('garagem', function()
    if aberto then fechar() else abrir() end
end)

-- chamados pela página com fetch(`https://${GetParentResourceName()}/spawn`, ...)
RegisterNUICallback('spawn', function(data, cb)
    TriggerServerEvent('garagem:spawn', data.modelo)
    fechar()
    cb({ ok = true })
end)

RegisterNUICallback('fechar', function(_, cb)
    fechar()
    cb('ok')
end)

-- HUD em HTML: atualizado 4x por segundo, sempre visível e sem pegar o mouse
Citizen.CreateThread(function()
    while true do
        Wait(250)
        local p = GetEntityCoords(PlayerPedId())
        SendNUIMessage({ action = 'hud', x = p.x, y = p.y, perto = #GetActivePlayers(), carros = #GetGamePool('CVehicle') })
    end
end)

AddEventHandler('onClientResourceStart', function(nome)
    if nome == GetCurrentResourceName() then
        TriggerEvent('chat:addMessage', { args = { 'Garagem', 'Digite /garagem (ou garagem no F8) para escolher um carro.' } })
    end
end)
