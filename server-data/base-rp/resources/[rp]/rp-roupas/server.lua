-- rp-roupas (servidor): decide tudo da loja e guarda a roupa de cada personagem em dados/roupas.json.
--   [personagem] = { usando = { [categoria] = 'HASH' }, salvas = { { nome, usando = {...} } } }
-- Gravação atômica (SaveResourceFile do multiSIX grava num .tmp e troca de uma vez), como o rp-base/server/db.lua.
--
-- Cliente -> servidor: 'rp:roupas:abrir' | 'rp:roupas:comprar' (hash) | 'rp:roupas:tirar' (categoria)
--   | 'rp:roupas:salvar' (nome) | 'rp:roupas:usarSalva' (i, corpo) | 'rp:roupas:apagarSalva' (i)
--   | 'rp:roupas:revestir' (v155: o corpo do jogo ficou o do personagem; manda a roupa salva de novo)
--   comprar/usarSalva levam o corpo de verdade do jogo ('M'/'F', SixmGetProtagonist); diferente do personagem = recusa
-- Servidor -> cliente: 'rp:roupas' { sexo, usando, salvas, carteira, abrir }
--   | 'rp:roupas:aplicar' { tirar = { hash... }, vestir = { hash... }, sexo } (o cliente chama SixmRemoveItem / SixmWearItem;
--     v155: com o corpo do jogo diferente de `sexo` o cliente não veste nada e pede 'rp:roupas:revestir' depois)
-- Sincronia com os outros jogadores: o cliente multiSIX lê a roupa do jogo e manda '6m:aparencia'; aqui ela é
-- repassada a todos (mesmo formato do base-6m/server/aparencia.lua), e os bonecos dos outros vestem.
local recurso = GetCurrentResourceName()
local ARQ = 'dados/roupas.json'
local dados, sujo = nil, false

local function tabela()
    if dados then return dados end
    local txt = LoadResourceFile(recurso, ARQ)
    local ok, t = pcall(function() return txt and txt ~= '' and json.decode(txt) or nil end)
    if txt and txt ~= '' and not (ok and type(t) == 'table') then
        print('rp-roupas: ERRO lendo ' .. ARQ .. '; começando vazio só na memória (o arquivo não é sobrescrito)')
        dados, Roupas.travado = {}, true
        return dados
    end
    dados = (ok and type(t) == 'table') and t or {}
    return dados
end

local function salvarArquivo()
    if not sujo or Roupas.travado then return end
    if SaveResourceFile(recurso, ARQ, json.encode(tabela()), -1) then sujo = false end
end

local function rp() return exports['rp-base'] end

local function doPersonagem(src)
    local id = rp():GetCharId(src)
    if not id then return nil end
    local t = tabela()
    local k = tostring(id)
    t[k] = type(t[k]) == 'table' and t[k] or {}
    local r = t[k]
    r.usando = type(r.usando) == 'table' and r.usando or {}
    r.salvas = type(r.salvas) == 'table' and r.salvas or {}
    return r, id
end

local function sexoDe(src)
    local i = rp():GetIdentity(src)
    return i and i.sexo == 'F' and 'F' or 'M'
end

-- v157: personagem com corpo OTHER (ped comum do jogo): o catálogo só tem peças do Jason/Lucia; a loja fica fechada
local AVISO_NPC = 'The clothes shop only has Jason and Lucia items. Your character uses another body (Other).'
local function npcDe(src)
    local i = rp():GetIdentity(src)
    return i and type(i.modelo) == 'string' and i.modelo ~= ''
end

local function lista(usando)
    local l = {}
    for _, h in pairs(usando) do l[#l + 1] = h end
    table.sort(l)
    return l
end

local function mandar(src, abrir)
    local r = doPersonagem(src)
    if not r then return end
    local m = rp():GetMoney(src) or {}
    local salvas = {}
    for i, s in ipairs(r.salvas) do salvas[i] = { nome = s.nome, pecas = #lista(s.usando or {}) } end
    TriggerClientEvent('rp:roupas', src, { sexo = sexoDe(src), usando = r.usando, salvas = salvas, carteira = m.carteira, abrir = abrir or nil,
        npc = npcDe(src) or nil })
end

local function avisar(src, tipo, texto) rp():Notify(src, tipo, texto) end

local function aplicar(src, tirar, vestir)
    TriggerClientEvent('rp:roupas:aplicar', src, { tirar = tirar, vestir = vestir, sexo = sexoDe(src) })
end

-- v156: prévia no palco da tela de personagem: veste a roupa salva do personagem `id` (só da própria conta e só antes de
-- entrar) e tira as peças dos outros personagens da conta
RegisterNetEvent('rp:roupas:previa', function(id)
    local src = source
    id = tonumber(id)
    if not id or rp():GetCharId(src) then return end
    local meus, sexo = rp():GetUserChars(src) or {}, nil
    local npc = false
    for _, c in ipairs(meus) do if c.id == id then sexo = c.sexo == 'F' and 'F' or 'M'; npc = type(c.modelo) == 'string' end end
    if not sexo or npc then return end -- v157: corpo OTHER: nada de roupa (o palco mostra o ped dele)
    local t, tirar, visto = tabela(), {}, {}
    for _, c in ipairs(meus) do
        local r = t[tostring(c.id)]
        for _, h in pairs(type(r) == 'table' and type(r.usando) == 'table' and r.usando or {}) do
            if not visto[h] then visto[h] = true; tirar[#tirar + 1] = h end
        end
    end
    local r, vestir = t[tostring(id)], {}
    for _, h in ipairs(lista(type(r) == 'table' and type(r.usando) == 'table' and r.usando or {})) do
        if Roupas.achar(h, sexo) then vestir[#vestir + 1] = h end
    end
    TriggerClientEvent('rp:roupas:aplicar', src, { tirar = tirar, vestir = vestir, sexo = sexo, previa = id })
end)

-- v155: o corpo de verdade no jogo (mandado pelo cliente) tem que ser o do personagem; nil = cliente antigo (passa)
local function corpoErrado(src, corpo)
    if npcDe(src) or corpo == 'N' then avisar(src, 'erro', AVISO_NPC) return true end
    if corpo ~= 'M' and corpo ~= 'F' then return false end
    local sexo = sexoDe(src)
    if corpo == sexo then return false end
    avisar(src, 'erro', ('Please wait: your character is still switching to %s.'):format(sexo == 'F' and 'LUCIA' or 'JASON'))
    return true
end

-- a roupa salva do personagem que serve no corpo dele (nunca peça do outro sexo)
local function vestirSalva(src, r)
    local sexo, v = sexoDe(src), {}
    if npcDe(src) then return v end -- v157: corpo OTHER
    for _, h in ipairs(lista(r.usando)) do
        if Roupas.achar(h, sexo) then v[#v + 1] = h end
    end
    return v
end

RegisterNetEvent('rp:roupas:abrir', function() mandar(source, true) end)

RegisterNetEvent('rp:roupas:comprar', function(hash, corpo)
    local src = source
    local r = doPersonagem(src)
    if not r or corpoErrado(src, corpo) then return end
    local e = Roupas.achar(hash, sexoDe(src))
    if not e then return avisar(src, 'erro', 'That item does not exist for your character.') end
    local h, cat = e.item[1], e.cat
    if r.usando[cat.chave] == h then return avisar(src, 'info', 'You are already wearing that item.') end
    local preco = Roupas.preco(cat)
    if preco > 0 and not rp():TakeMoney(src, preco, 'carteira') then
        return avisar(src, 'erro', ('Not enough money in your wallet ($ %d).'):format(preco))
    end
    local antiga = r.usando[cat.chave]
    r.usando[cat.chave] = h
    sujo = true
    aplicar(src, { antiga }, { h })
    avisar(src, 'sucesso', preco > 0 and ('%s bought for $ %d.'):format(e.item[2], preco) or (e.item[2] .. ' put on.'))
    mandar(src)
end)

RegisterNetEvent('rp:roupas:tirar', function(chave)
    local src = source
    local r = doPersonagem(src)
    if not r or type(chave) ~= 'string' or not r.usando[chave] then return end
    local h = r.usando[chave]
    r.usando[chave] = nil
    sujo = true
    aplicar(src, { h }, {})
    mandar(src)
end)

RegisterNetEvent('rp:roupas:salvar', function(nome)
    local src = source
    local r = doPersonagem(src)
    if not r then return end
    nome = type(nome) == 'string' and nome:gsub('^%s+', ''):gsub('%s+$', ''):sub(1, 24) or ''
    if nome == '' then nome = 'Outfit ' .. (#r.salvas + 1) end
    local copia = {}
    for k, v in pairs(r.usando) do copia[k] = v end
    for _, s in ipairs(r.salvas) do
        if s.nome == nome then
            s.usando, sujo = copia, true
            avisar(src, 'sucesso', 'Outfit "' .. nome .. '" updated.')
            return mandar(src)
        end
    end
    if #r.salvas >= (tonumber(ConfigRoupas.salvasMax) or 5) then return avisar(src, 'erro', 'You already have the maximum number of saved outfits.') end
    r.salvas[#r.salvas + 1] = { nome = nome, usando = copia }
    sujo = true
    avisar(src, 'sucesso', 'Outfit "' .. nome .. '" saved.')
    mandar(src)
end)

RegisterNetEvent('rp:roupas:usarSalva', function(i, corpo)
    local src = source
    local r = doPersonagem(src)
    local s = r and r.salvas[tonumber(i) or 0]
    if not s or corpoErrado(src, corpo) then return end
    local sexo, nova = sexoDe(src), {}
    for k, h in pairs(s.usando or {}) do
        if Roupas.achar(h, sexo) then nova[k] = h end
    end
    local tirar = {}
    for k, h in pairs(r.usando) do if nova[k] ~= h then tirar[#tirar + 1] = h end end
    local vestir = {}
    for k, h in pairs(nova) do if r.usando[k] ~= h then vestir[#vestir + 1] = h end end
    r.usando, sujo = nova, true
    aplicar(src, tirar, vestir)
    mandar(src)
end)

RegisterNetEvent('rp:roupas:apagarSalva', function(i)
    local src = source
    local r = doPersonagem(src)
    i = tonumber(i)
    if not r or not i or not r.salvas[i] then return end
    table.remove(r.salvas, i)
    sujo = true
    mandar(src)
end)

-- personagem entrou: veste o que ele usava (o jogo começa com a roupa do protagonista)
-- v155: o cliente só veste se o corpo do jogo já é o do personagem; senão espera a troca e pede 'rp:roupas:revestir'
AddEventHandler('rp:personagemEntrou', function(src)
    local r = doPersonagem(src)
    if not r then return end
    local v = vestirSalva(src, r)
    if #v > 0 then
        SetTimeout(4000, function() aplicar(src, {}, v) end)
    end
end)

-- v155: a troca do protagonista terminou (o corpo ficou o do personagem): veste a roupa salva no corpo novo
local revestiu = {}
RegisterNetEvent('rp:roupas:revestir', function()
    local src = source
    local agora = GetGameTimer and GetGameTimer() or 0
    if revestiu[src] and agora - revestiu[src] < 3000 then return end
    revestiu[src] = agora
    local r = doPersonagem(src)
    if not r then return end
    local v = vestirSalva(src, r)
    if #v > 0 then aplicar(src, {}, v) end
end)

-- ---------- sincronia: a roupa de cada jogador para os bonecos dos outros (igual ao base-6m) ----------
local MAX_ITENS = 96
local visto = {} -- [src] = { modelo, itens }
local function valido(modelo, itens)
    if type(modelo) ~= 'string' or type(itens) ~= 'string' then return false end
    if #modelo < 1 or #modelo > 16 or not modelo:match('^%x+$') or modelo:match('^0+$') then return false end
    if #itens % 16 ~= 0 or #itens > 16 * MAX_ITENS then return false end
    return #itens == 0 or itens:match('^%x+$') ~= nil
end
RegisterNetEvent('6m:aparencia', function(modelo, itens)
    local src = source
    if not valido(modelo, itens) then return end
    local antes = visto[src]
    visto[src] = { modelo, itens }
    if not antes or antes[1] ~= modelo or antes[2] ~= itens then
        TriggerClientEvent('6m:aparencia', -1, src, modelo, itens)
    end
    if not antes then
        for outro, v in pairs(visto) do
            if outro ~= src then TriggerClientEvent('6m:aparencia', src, outro, v[1], v[2]) end
        end
    end
end)

AddEventHandler('playerDropped', function() visto[source] = nil; revestiu[source] = nil end)

CreateThread(function()
    while true do
        Wait(30000)
        salvarArquivo()
    end
end)
AddEventHandler('onResourceStop', function(nome) if nome == recurso then sujo = true; salvarArquivo() end end)
