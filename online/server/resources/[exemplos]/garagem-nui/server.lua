local ultimo = {} -- [jogador] = veículo

local function permitido(modelo)
    for _, c in ipairs(Garagem) do
        if c.modelo == modelo then return c end
    end
end

-- o cliente pede; o servidor confere (nunca confie no que vem da página)
RegisterNetEvent('garagem:spawn', function(modelo)
    local src = source
    local carro = permitido(modelo)
    if not carro then return print(('%s pediu um modelo que não está na garagem: %s'):format(GetPlayerName(src), tostring(modelo))) end
    if ultimo[src] and DoesEntityExist(ultimo[src]) then DeleteEntity(ultimo[src]) end
    local ped = GetPlayerPed(src)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 5.0
    ultimo[src] = CreateVehicle(carro.modelo, pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
    TriggerClientEvent('chat:addMessage', src, { color = { 0, 229, 255 }, args = { 'Garagem', carro.nome .. ' entregue na sua frente.' } })
end)

AddEventHandler('playerDropped', function()
    if ultimo[source] then DeleteEntity(ultimo[source]) end
    ultimo[source] = nil
end)
