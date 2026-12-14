-- O carro add-on ganha um comando próprio e uma vaga fixa no mapa.
local vaga = CreateVehicle('vicecruiser', -40.0, 44.0, 7.3, 90.0, true, false)

RegisterCommand('vicecruiser', function(source)
    local ped = GetPlayerPed(source)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 5.0
    CreateVehicle('vicecruiser', pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
end)

AddEventHandler('onResourceStop', function(nome)
    if nome == GetCurrentResourceName() then print('vicecruiser removido do mapa') end
end)
