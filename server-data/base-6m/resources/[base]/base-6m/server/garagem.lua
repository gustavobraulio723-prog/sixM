-- Garagem: só DADOS (modelo, placa). /retirar cria o veículo no mundo do servidor (CreateVehicle);
-- se o cliente do jogo ainda não mostra veículos de rede, ele existe só no servidor.
-- Ligação: 'base6m:veiculoRetirado' (src, entidade, dados) para o recurso de veículos (agente/resources).
local fora = {} -- [src] = entidade

RegisterCommand('garagem', function(src)
    local p = Base.personagem(src); if not p then return end
    local l = {}
    for i, v in ipairs(p.garagem) do l[#l + 1] = ('%d) %s [%s]'):format(i, v.modelo, v.placa) end
    Base.avisar(src, #l > 0 and ('Garagem: ' .. table.concat(l, ' | ') .. ' — /retirar n') or 'Garagem vazia.')
end)
RegisterCommand('retirar', function(src, args)
    local p = Base.personagem(src); if not p then return end
    local v = p.garagem[tonumber(args[1]) or 0]
    if not v then return Base.avisar(src, 'Uso: /retirar n') end
    if fora[src] then DeleteEntity(fora[src]) end
    local ped = GetPlayerPed(src)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 5.0
    fora[src] = CreateVehicle(v.modelo, pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
    TriggerEvent('base6m:veiculoRetirado', src, fora[src], v)
    Base.avisar(src, ('Retirou %s [%s].'):format(v.modelo, v.placa))
end)
RegisterCommand('guardar', function(src)
    if not fora[src] then return Base.avisar(src, 'Nenhum veículo fora.') end
    DeleteEntity(fora[src]); fora[src] = nil
    Base.avisar(src, 'Veículo guardado.')
end)
function Base.darVeiculo(src, modelo)
    local p = Base.personagem(src); if not p then return false end
    p.garagem[#p.garagem + 1] = { modelo = modelo, placa = ('%s%02d'):format(p.registro:sub(1, 3), #p.garagem + 1) }
    DB.marcar('personagens'); return true
end
AddEventHandler('playerDropped', function() local s = source; if fora[s] then DeleteEntity(fora[s]); fora[s] = nil end end)
