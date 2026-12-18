-- Banco: só abre perto de um ponto de Config.bancos (o servidor confere a posição em toda operação).
Banco = {}

function Banco.perto(src)
    local c = GetEntityCoords(GetPlayerPed(src))
    -- +2 m de folga: a posição do jogador chega ao servidor um pouco atrasada
    return Regras.bancoPerto({ x = c.x, y = c.y, z = c.z }, Config.bancos, Config.distanciaBanco + 2.0)
end

function Banco.dados(src)
    local id = Core.personagemId(src)
    local _, b = Banco.perto(src)
    if not id or not b then return nil end
    local conta = Core.conta_bancaria(id)
    return { agencia = b.nome, carteira = conta.carteira, banco = conta.banco, extrato = conta.extrato, conta = id }
end

function Banco.mandar(src, abrir)
    local d = Banco.dados(src)
    if not d then return false end
    d.abrir = abrir and true or nil
    TriggerClientEvent('rp:banco', src, d)
    return true
end

function Banco.depositar(src, valor)
    valor = Regras.inteiroPositivo(valor)
    if not valor then return false, 'Invalid amount.' end
    if not Core.tirarDinheiro(src, valor, 'carteira') then return false, 'You do not have that much in your wallet.' end
    Core.darDinheiro(src, valor, 'banco')
    Core.extrato(Core.personagemId(src), 'deposito', valor, 'Deposit')
    return true, ('Deposited %s.'):format(Regras.dinheiro(valor))
end

function Banco.sacar(src, valor)
    valor = Regras.inteiroPositivo(valor)
    if not valor then return false, 'Invalid amount.' end
    if not Core.tirarDinheiro(src, valor, 'banco') then return false, 'Insufficient balance.' end
    Core.darDinheiro(src, valor, 'carteira')
    Core.extrato(Core.personagemId(src), 'saque', -valor, 'Withdrawal')
    return true, ('Withdrew %s.'):format(Regras.dinheiro(valor))
end

-- transferência para outra conta (número = id do personagem), mesmo offline
function Banco.transferir(src, conta, valor)
    valor = Regras.inteiroPositivo(valor)
    conta = tonumber(conta)
    local meu = Core.personagemId(src)
    if not valor then return false, 'Invalid amount.' end
    if not conta or conta == meu or not DB.get('personagens', conta) then return false, 'Account not found.' end
    if not Core.tirarDinheiro(src, valor, 'banco') then return false, 'Insufficient balance.' end
    local destino = Core.conta_bancaria(conta)
    destino.banco = destino.banco + valor
    local eu, ele = DB.get('personagens', meu), DB.get('personagens', conta)
    Core.extrato(meu, 'transferencia', -valor, ('To %s %s (#%d)'):format(ele.nome, ele.sobrenome, conta))
    Core.extrato(conta, 'transferencia', valor, ('From %s %s (#%d)'):format(eu.nome, eu.sobrenome, meu))
    DB.salvar()
    local srcDestino = Core.sourceDe(conta)
    if srcDestino then Core.notificar(srcDestino, 'sucesso', ('You received %s from %s %s.'):format(Regras.dinheiro(valor), eu.nome, eu.sobrenome)) end
    return true, ('Transferred %s to %s %s.'):format(Regras.dinheiro(valor), ele.nome, ele.sobrenome)
end

local function operar(src, fn, ...)
    if not Banco.perto(src) then
        TriggerClientEvent('rp:banco', src, { fechar = true })
        return Core.notificar(src, 'erro', 'You left the bank.')
    end
    local ok, msg = fn(src, ...)
    Core.notificar(src, ok and 'sucesso' or 'erro', msg)
    Banco.mandar(src)
end

RegisterNetEvent('rp:banco:abrir', function()
    local src = source
    if not Core.personagemId(src) then return end
    if not Banco.mandar(src, true) then Core.notificar(src, 'erro', 'No bank nearby.') end
end)
RegisterNetEvent('rp:banco:depositar', function(v) operar(source, Banco.depositar, v) end)
RegisterNetEvent('rp:banco:sacar', function(v) operar(source, Banco.sacar, v) end)
RegisterNetEvent('rp:banco:transferir', function(conta, v) operar(source, Banco.transferir, conta, v) end)
