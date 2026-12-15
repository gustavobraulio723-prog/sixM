-- Inventário (servidor): o servidor manda em tudo. Regras puras em inventario.lua (Inv).
-- Comandos: /inv /usar /daritem /largar /pegar. Tela (client_inventario.lua) usa os eventos:
--   cliente -> 'base6m:inv:abrir', 'base6m:inv:usar' (item), 'base6m:inv:dar' (item, q),
--              'base6m:inv:largar' (item, q), 'base6m:inv:pegar' (idDoChao)
--   servidor -> 'base6m:inv:dados' ({itens, peso, max, chao}), 'base6m:inv:aviso' (texto)
-- Ligação para outros recursos: AddEventHandler('base6m:usouItem', function(src, item) ... end)
function Base.peso(p) return Inv.peso(p.inventario) end
function Base.darItem(src, item, q)
    local p = Base.personagem(src); q = math.floor(tonumber(q) or 1)
    if not p or not Config.itens[item] or q == 0 then return false end
    local atual = p.inventario[item] or 0
    if atual + q < 0 then return false end
    if q > 0 and not Inv.cabe(p.inventario, item, q) then return false end
    p.inventario[item] = atual + q > 0 and atual + q or nil
    DB.marcar('personagens'); return true
end

local cfg = Config.inventario
local chao, proximoChao = {}, 1 -- [id] = {id, item, q, x, y, z, ate}

local function pos(src) local c = GetEntityCoords(GetPlayerPed(src)); return c and { x = c.x, y = c.y, z = c.z } end

local function chaoPerto(c)
    local agora, l = GetGameTimer(), {}
    for id, d in pairs(chao) do
        if d.ate < agora then chao[id] = nil
        elseif Inv.dist(c, d) <= cfg.distanciaChao + cfg.toleranciaServidor then l[#l + 1] = { id = id, item = d.item, q = d.q } end
    end
    table.sort(l, function(a, b) return a.id < b.id end)
    return l
end

local abertos = {} -- [src] = true enquanto a tela está aberta (recebe atualização)
local function mandar(src)
    local p = Base.personagem(src); if not p then return end
    TriggerClientEvent('base6m:inv:dados', src, { itens = p.inventario, peso = Inv.peso(p.inventario), max = Config.pesoMaximo, chao = chaoPerto(pos(src)) })
end
local function aviso(src, texto)
    Base.avisar(src, texto)
    if abertos[src] then TriggerClientEvent('base6m:inv:aviso', src, texto) end
end
local function atualizar(src) if abertos[src] then mandar(src) end end

local function usar(src, item)
    if not Inv.usavel(item) then return aviso(src, 'Esse item não se usa.') end
    local p = Base.personagem(src)
    if not p or (p.inventario[item] or 0) < 1 then return aviso(src, 'Você não tem esse item.') end
    if Config.itens[item].gasta ~= false then Base.darItem(src, item, -1) end
    aviso(src, 'Usou ' .. Config.itens[item].nome .. '.')
    TriggerEvent('base6m:usouItem', src, item)
    atualizar(src)
end

local function entregar(src, alvoSrc, item, q)
    if not alvoSrc or alvoSrc == src or not Base.personagem(alvoSrc) then return aviso(src, 'Ninguém para receber.') end
    if not q or not Inv.def(item) or not Base.darItem(src, item, -q) then return aviso(src, 'Você não tem isso.') end
    if not Base.darItem(alvoSrc, item, q) then Base.darItem(src, item, q); return aviso(src, 'O outro não aguenta o peso.') end
    aviso(src, 'Entregue.'); aviso(alvoSrc, ('Recebeu %dx %s.'):format(q, Config.itens[item].nome))
    print(('inventário: #%d deu %dx %s para #%d'):format(Base.personagem(src).id, q, item, Base.personagem(alvoSrc).id))
    atualizar(src); atualizar(alvoSrc)
end

-- jogador com personagem mais perto (o servidor mede; o cliente não escolhe)
function Base.jogadorMaisPerto(src, max)
    local c = pos(src); if not c then return nil end
    local l = {}
    for outro in pairs(Base.online) do
        if outro ~= src then local o = pos(outro); if o then o.id = outro; l[#l + 1] = o end end
    end
    return Inv.maisPerto(c, l, max)
end

local function largar(src, item, q)
    q = Inv.qtd(q)
    if not q or not Inv.def(item) or not Base.darItem(src, item, -q) then return aviso(src, 'Você não tem isso.') end
    local c = pos(src)
    local id = proximoChao; proximoChao = proximoChao + 1
    chao[id] = { id = id, item = item, q = q, x = c.x, y = c.y, z = c.z, ate = GetGameTimer() + cfg.chaoMinutos * 60000 }
    aviso(src, ('Largou %dx %s no chão.'):format(q, Config.itens[item].nome))
    atualizar(src)
end

local function pegar(src, id)
    local d = chao[tonumber(id)]
    if not d or d.ate < GetGameTimer() or Inv.dist(pos(src), d) > cfg.distanciaChao + cfg.toleranciaServidor then
        return aviso(src, 'Não tem isso perto de você.')
    end
    if not Base.darItem(src, d.item, d.q) then return aviso(src, 'Pesado demais.') end
    chao[d.id] = nil
    aviso(src, ('Pegou %dx %s.'):format(d.q, Config.itens[d.item].nome))
    atualizar(src)
end

RegisterNetEvent('base6m:inv:abrir', function()
    local src = source
    if not Base.personagem(src) then return Base.avisar(src, 'Sem personagem.') end
    abertos[src] = true; mandar(src)
end)
RegisterNetEvent('base6m:inv:fechar', function() abertos[source] = nil end)
RegisterNetEvent('base6m:inv:usar', function(item) usar(source, item) end)
RegisterNetEvent('base6m:inv:dar', function(item, q)
    local src = source
    entregar(src, Base.jogadorMaisPerto(src, cfg.distanciaDar + cfg.toleranciaServidor), item, Inv.qtd(q))
end)
RegisterNetEvent('base6m:inv:largar', function(item, q) largar(source, item, q) end)
RegisterNetEvent('base6m:inv:pegar', function(id) pegar(source, id) end)
AddEventHandler('playerDropped', function() abertos[source] = nil end)

RegisterCommand('inv', function(src)
    local p = Base.personagem(src); if not p then return end
    local l = {}
    for _, it in ipairs(Inv.lista(p.inventario)) do l[#l + 1] = ('%dx %s'):format(it.q, it.nome) end
    Base.avisar(src, ('Inventário (%.1f/%.0f kg): %s'):format(Base.peso(p), Config.pesoMaximo, #l > 0 and table.concat(l, ', ') or 'vazio'))
end)
-- /usar item
RegisterCommand('usar', function(src, args) usar(src, args[1]) end)
-- /daritem idDoPersonagem item qtd   (só quem está perto)  |  /daritem item qtd  (o mais perto)
RegisterCommand('daritem', function(src, args)
    local max = cfg.distanciaDar + cfg.toleranciaServidor
    if tonumber(args[1]) then
        local alvoSrc = Base.porId(tonumber(args[1]))
        if not alvoSrc then return Base.avisar(src, 'Uso: /daritem id item qtd') end
        local a, b = pos(src), pos(alvoSrc)
        if Inv.dist(a, b) > max then return aviso(src, 'Chegue perto para entregar.') end
        return entregar(src, alvoSrc, args[2], Inv.qtd(args[3] or 1))
    end
    entregar(src, Base.jogadorMaisPerto(src, max), args[1], Inv.qtd(args[2] or 1))
end)
RegisterCommand('largar', function(src, args) largar(src, args[1], args[2] or 1) end)
-- /pegar  (pega a primeira coisa do chão perto)  |  /pegar id
RegisterCommand('pegar', function(src, args)
    local id = tonumber(args[1])
    if not id then local l = chaoPerto(pos(src)); id = l[1] and l[1].id end
    if not id then return Base.avisar(src, 'Nada no chão perto.') end
    pegar(src, id)
end)
