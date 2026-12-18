-- Inventário: itens com peso, usar (consumíveis), largar no chão, pegar do chão e dar para quem está perto.
-- Sem animação nem objeto na mão (fase 2: precisa de nativas do GTA VI que ainda não medimos).
Inventario = { chao = {} } -- [id] = { item, qtd, x, y, z, ate }
local proximoChao = 0

local function posDe(src)
    local c = GetEntityCoords(GetPlayerPed(src))
    return { x = c.x, y = c.y, z = c.z }
end

-- jogadores perto (para "dar")
function Inventario.perto(src, raio)
    local l, eu = {}, posDe(src)
    for outro in pairs(Core.online) do
        if outro ~= src and Core.personagemId(outro) and Regras.distancia(eu, posDe(outro)) <= raio then
            l[#l + 1] = { id = outro, nome = Core.nomeRP(outro) }
        end
    end
    table.sort(l, function(a, b) return a.id < b.id end)
    return l
end

function Inventario.chaoPerto(src)
    local l, eu, agora = {}, posDe(src), os.time()
    for id, d in pairs(Inventario.chao) do
        if d.ate <= agora then Inventario.chao[id] = nil
        elseif Regras.distancia(eu, d) <= Config.distanciaChao then
            l[#l + 1] = { id = id, item = d.item, nome = Config.itens[d.item].nome, qtd = d.qtd }
        end
    end
    table.sort(l, function(a, b) return a.id < b.id end)
    return l
end

function Inventario.dados(src)
    local id = Core.personagemId(src)
    if not id then return nil end
    local inv, itens = Core.inventario(id), {}
    for item, q in pairs(inv) do
        local def = Config.itens[item]
        if def then
            itens[#itens + 1] = { item = item, nome = def.nome, qtd = q, peso = def.peso, usavel = def.consumivel ~= nil }
        end
    end
    table.sort(itens, function(a, b) return a.nome < b.nome end)
    return { itens = itens, peso = Regras.peso(inv, Config.itens), max = Config.pesoMaximo,
        perto = Inventario.perto(src, Config.distanciaDar), chao = Inventario.chaoPerto(src) }
end

function Inventario.mandar(src, abrir)
    local d = Inventario.dados(src)
    if not d then return end
    d.abrir = abrir and true or nil
    TriggerClientEvent('rp:inv', src, d)
end

function Inventario.usar(src, item)
    local def = Config.itens[item]
    if not def or not def.consumivel then return false, 'This item cannot be used.' end
    if IsEntityDead(GetPlayerPed(src)) then return false, 'You are unconscious.' end
    if not Core.tirarItem(src, item, 1) then return false, 'You do not have this item.' end
    Status.consumir(src, def.consumivel)
    return true, ('Used %s.'):format(def.nome)
end

function Inventario.largar(src, item, qtd)
    qtd = Regras.inteiroPositivo(qtd)
    if not qtd or not Config.itens[item] then return false, 'Invalid amount.' end
    if not Core.tirarItem(src, item, qtd) then return false, 'You do not have that many.' end
    proximoChao = proximoChao + 1
    local p = posDe(src)
    Inventario.chao[proximoChao] = { item = item, qtd = qtd, x = p.x, y = p.y, z = p.z, ate = os.time() + Config.chaoMinutos * 60 }
    return true, ('Dropped %dx %s.'):format(qtd, Config.itens[item].nome)
end

function Inventario.pegar(src, chaoId)
    local d = Inventario.chao[tonumber(chaoId) or -1]
    if not d or d.ate <= os.time() then return false, 'There is nothing there anymore.' end
    if Regras.distancia(posDe(src), d) > Config.distanciaChao then return false, 'Too far away.' end
    local ok, err = Core.darItem(src, d.item, d.qtd)
    if not ok then return false, err end
    Inventario.chao[tonumber(chaoId)] = nil
    return true, ('Picked up %dx %s.'):format(d.qtd, Config.itens[d.item].nome)
end

function Inventario.dar(src, item, qtd, alvo)
    qtd = Regras.inteiroPositivo(qtd)
    alvo = tonumber(alvo)
    local def = Config.itens[item]
    if not qtd or not def then return false, 'Invalid amount.' end
    if not alvo or alvo == src or not Core.personagemId(alvo) then return false, 'Choose someone nearby.' end
    if Regras.distancia(posDe(src), posDe(alvo)) > Config.distanciaDar then return false, 'That person is too far away.' end
    if Core.quantidade(src, item) < qtd then return false, 'You do not have that many.' end
    local ok = Regras.cabe(Core.inventario(Core.personagemId(alvo)), item, qtd, Config.itens, Config.pesoMaximo)
    if not ok then return false, 'Their backpack is full.' end
    Core.tirarItem(src, item, qtd)
    Core.darItem(alvo, item, qtd)
    Core.notificar(alvo, 'sucesso', ('You received %dx %s from %s.'):format(qtd, def.nome, Core.nomeRP(src)))
    Inventario.mandar(alvo)
    return true, ('Gave %dx %s.'):format(qtd, def.nome)
end

local function responder(src, ok, msg)
    Core.notificar(src, ok and 'sucesso' or 'erro', msg)
    Inventario.mandar(src)
end

RegisterNetEvent('rp:inv:abrir', function() Inventario.mandar(source, true) end)
RegisterNetEvent('rp:inv:usar', function(item) local s = source; responder(s, Inventario.usar(s, item)) end)
RegisterNetEvent('rp:inv:largar', function(item, qtd) local s = source; responder(s, Inventario.largar(s, item, qtd)) end)
RegisterNetEvent('rp:inv:pegar', function(id) local s = source; responder(s, Inventario.pegar(s, id)) end)
RegisterNetEvent('rp:inv:dar', function(item, qtd, alvo) local s = source; responder(s, Inventario.dar(s, item, qtd, alvo)) end)
