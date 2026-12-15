-- Saldo de cada jogador (só em memória: some ao reiniciar o recurso).
local saldos = {}
local SALDO_INICIAL = 500

local function saldo(jogador)
    jogador = tonumber(jogador)
    if not jogador then return 0 end
    saldos[jogador] = saldos[jogador] or SALDO_INICIAL
    return saldos[jogador]
end

local function avisar(jogador)
    TriggerClientEvent('banco:saldo', jogador, saldo(jogador))
end

-- declarado no fxmanifest com server_export 'GetSaldo'
function GetSaldo(jogador)
    return saldo(jogador)
end

-- jeito moderno: exports('Nome', função)
exports('AddSaldo', function(jogador, valor)
    valor = math.floor(tonumber(valor) or 0)
    if valor <= 0 then return false, 'valor inválido' end
    saldos[tonumber(jogador)] = saldo(jogador) + valor
    avisar(jogador)
    return true, saldos[tonumber(jogador)]
end)

exports('RemoveSaldo', function(jogador, valor)
    valor = math.floor(tonumber(valor) or 0)
    if valor <= 0 then return false, 'valor inválido' end
    if saldo(jogador) < valor then return false, 'saldo insuficiente' end
    saldos[tonumber(jogador)] = saldo(jogador) - valor
    avisar(jogador)
    return true, saldos[tonumber(jogador)]
end)

-- o cliente pede o saldo (evento cliente -> servidor; precisa de RegisterNetEvent)
RegisterNetEvent('banco:pedirSaldo', function()
    avisar(source)
end)

RegisterCommand('saldo', function(source)
    if source == 0 then return print('use /saldo dentro do jogo') end
    avisar(source)
end)

-- /darDinheiro <id> <valor> — só admins (true = restrito)
RegisterCommand('darDinheiro', function(source, args)
    local ok, novo = exports.banco:AddSaldo(tonumber(args[1]), tonumber(args[2]))
    print(ok and ('saldo de ' .. args[1] .. ' agora é ' .. novo) or ('falhou: ' .. tostring(novo)))
end, true)

AddEventHandler('playerDropped', function()
    saldos[source] = nil
end)
