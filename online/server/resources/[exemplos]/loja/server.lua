local function responder(jogador, ok, texto)
    TriggerClientEvent('loja:resultado', jogador, ok, texto)
end

local function comprar(jogador, nome)
    local item = Config.itens[nome or '']
    if not item then return responder(jogador, false, 'Item não existe: ' .. tostring(nome)) end

    -- chama o recurso "banco". Se o banco estiver parado, o pcall pega o erro e a loja continua de pé.
    local okChamada, pago, info = pcall(function() return exports.banco:RemoveSaldo(jogador, item.preco) end)
    if not okChamada then return responder(jogador, false, 'Banco fora do ar.') end
    if not pago then return responder(jogador, false, 'Não deu: ' .. tostring(info)) end

    local ped = GetPlayerPed(jogador)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 4.0
    if item.tipo == 'veiculo' then
        CreateVehicle(item.modelo, pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
    else
        CreateObject(item.modelo, pos.x, pos.y, pos.z, true, false, false)
    end
    responder(jogador, true, ('Comprou %s por $%d. Sobrou $%d.'):format(nome, item.preco, info))
end

-- cliente -> servidor
RegisterNetEvent('loja:comprar', function(nome)
    comprar(source, nome)
end)

RegisterCommand('comprar', function(source, args)
    if source == 0 then return print('use /comprar dentro do jogo') end
    comprar(source, args[1])
end)

-- se o banco reiniciar, avisa no console (eventos de ciclo de vida)
AddEventHandler('onResourceStart', function(nome)
    if nome == 'banco' then print('banco voltou; a loja segue funcionando') end
end)
