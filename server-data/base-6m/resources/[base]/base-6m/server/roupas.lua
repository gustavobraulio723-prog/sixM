-- Loja de roupas (servidor): confere distância, preço e dados; guarda em p.roupa; manda para todos.
-- Eventos: cliente -> 'base6m:roupas:abrir' (i), 'base6m:roupas:comprar' (roupa), 'base6m:roupas:fechar'
--          servidor -> 'base6m:roupas:menu' (i, roupaAtual), 'base6m:roupas:aplicar' (src, roupa), 'base6m:roupas:fechou'
local aberta = {} -- [src] = índice da loja

local function perto(src, i)
    local l = Config.lojasRoupa[i]
    if not l then return false end
    local c = GetEntityCoords(GetPlayerPed(src))
    return Roupas.lojaPerto(c.x, c.y, c.z, Config.roupaToleranciaServidor) == i
end

RegisterNetEvent('base6m:roupas:abrir', function(i)
    local src = source
    local p = Base.personagem(src); if not p then return Base.avisar(src, 'Sem personagem.') end
    local c = GetEntityCoords(GetPlayerPed(src))
    i = tonumber(i) or Roupas.lojaPerto(c.x, c.y, c.z, Config.roupaToleranciaServidor)
    if not i or not perto(src, i) then return Base.avisar(src, 'Você não está numa loja de roupas.') end
    aberta[src] = i
    TriggerClientEvent('base6m:roupas:menu', src, i, p.roupa or Roupas.vazia())
end)

RegisterNetEvent('base6m:roupas:fechar', function()
    local src = source
    aberta[src] = nil
    local p = Base.personagem(src)
    TriggerClientEvent('base6m:roupas:aplicar', src, src, p and p.roupa or Roupas.vazia()) -- desfaz a prévia
end)

RegisterNetEvent('base6m:roupas:comprar', function(nova)
    local src = source
    local p = Base.personagem(src); if not p then return end
    local i = aberta[src]
    if not i or not perto(src, i) then aberta[src] = nil; return Base.avisar(src, 'Você saiu da loja.') end
    local limpa, err = Roupas.validar(nova)
    if not limpa then return Base.avisar(src, 'Roupa recusada: ' .. err) end
    local preco = Roupas.preco(p.roupa, limpa)
    if preco > 0 and not Base.pagar(src, preco) then
        return Base.avisar(src, ('Dinheiro insuficiente na carteira ($%d).'):format(preco))
    end
    p.roupa = limpa
    DB.marcar('personagens')
    aberta[src] = nil
    TriggerClientEvent('base6m:roupas:fechou', src)
    TriggerClientEvent('base6m:roupas:aplicar', -1, src, limpa)
    Base.avisar(src, ('Roupa comprada por $%d.'):format(preco))
    print(('roupa: #%d pagou $%d'):format(p.id, preco))
end)

-- ao nascer: a própria roupa para todos, e a roupa de quem já está online para quem chegou
AddEventHandler('base6m:nasceu', function(src, p)
    -- blip de cada loja no cliente do jogo (blip.rs): [id, x, y, z, sprite, cor, escala]
    for i, l in ipairs(Config.lojasRoupa) do
        TriggerClientEvent('__lv:blip', src, Config.roupaBlip.idBase + i, l.x, l.y, l.z, Config.roupaBlip.icone or 0, Config.roupaBlip.cor or -1, 0)
    end
    if p.roupa then TriggerClientEvent('base6m:roupas:aplicar', -1, src, p.roupa) end
    for outro, q in pairs(Base.online) do
        if outro ~= src and q.roupa then TriggerClientEvent('base6m:roupas:aplicar', src, outro, q.roupa) end
    end
end)

AddEventHandler('playerDropped', function() aberta[source] = nil end)
