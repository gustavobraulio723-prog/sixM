-- multiSIX PvP (servidor). Partidas por modo; cada partida num mundo separado (routing bucket).
local partidas = {}      -- id -> partida
local naPartida = {}     -- src -> id da partida
local proximoId = 1
local stats = {}         -- src -> { id, kills, deaths, wins, matches } carregado do banco

local function log(...) print('[pvp]', ...) end
local function admin(src) return src == 0 or IsPlayerAceAllowed(src, Config.adminAce) end
local function ident(src)
    return GetPlayerIdentifierByType(src, 'license') or GetPlayerIdentifier(src, 0) or ('src:' .. src)
end
local function nome(src) return GetPlayerName(src) or ('Jogador ' .. src) end
local function avisar(src, texto) TriggerClientEvent('pvp:aviso', src, texto) end

-- ---------- estatisticas (banco embutido) ----------
local function carregarStats(src)
    local id = ident(src)
    stats[src] = { id = id, kills = 0, deaths = 0, wins = 0, matches = 0 }
    MySQL.single('SELECT kills, deaths, wins, matches FROM pvp_stats WHERE identifier = ?', { id }, function(r)
        if r and stats[src] then
            stats[src].kills, stats[src].deaths = r.kills or 0, r.deaths or 0
            stats[src].wins, stats[src].matches = r.wins or 0, r.matches or 0
        end
        TriggerClientEvent('pvp:stats', src, stats[src])
    end)
end
local function salvarStats(src)
    local s = stats[src]
    if not s then return end
    MySQL.insert('INSERT INTO pvp_stats (identifier, name, kills, deaths, wins, matches) VALUES (?, ?, ?, ?, ?, ?) '
        .. 'ON DUPLICATE KEY UPDATE name = VALUES(name), kills = VALUES(kills), deaths = VALUES(deaths), wins = VALUES(wins), matches = VALUES(matches)',
        { s.id, nome(src), s.kills, s.deaths, s.wins, s.matches })
end

-- ---------- arena ----------
local function pontoNascer(arena, i)
    local c = arena.centro
    local anel = Config.anelNascer[(i % #Config.anelNascer) + 1]
    local ang = (i * 137.5) % 360 + math.random() * 20
    local r = math.rad(ang)
    local x, y = c.x + math.cos(r) * anel, c.y + math.sin(r) * anel
    local h = (math.deg(math.atan(c.y - y, c.x - x)) - 90) % 360 -- olhando para o centro
    return x, y, c.z + 0.5, h
end

local function lista(p)
    local t = {}
    for src, j in pairs(p.jogadores) do
        t[#t + 1] = { id = src, nome = j.nome, kills = j.kills, deaths = j.deaths, vivo = j.vivo, ping = GetPlayerPing(src) or 0 }
    end
    table.sort(t, function(a, b) return a.kills > b.kills or (a.kills == b.kills and a.deaths < b.deaths) end)
    return t
end
local function vivos(p)
    local n = 0
    for _, j in pairs(p.jogadores) do if j.vivo then n = n + 1 end end
    return n
end
local function enviar(p, ev, ...)
    for src in pairs(p.jogadores) do TriggerClientEvent(ev, src, ...) end
end
local function estado(p)
    local m = Config.modos[p.modo]
    return { id = p.id, modo = p.modo, nome = m.nome, fase = p.fase, tempo = p.tempo, alvo = m.alvo,
        vivos = vivos(p), total = 0 + #lista(p), placar = lista(p), zona = p.zona, arena = p.arena,
        renasce = p.renasceAgora }
end
local function atualizar(p) enviar(p, 'pvp:estado', estado(p)) end

-- ---------- vida e inventario ----------
local function mandarVida(src)
    local ped = GetPlayerPed(src)
    TriggerClientEvent('pvp:vida', src, GetEntityHealth(ped) or 0, GetPedArmour(ped) or 0, Config.vidaMax, Config.coleteMax)
end
local function mandarInv(src, j)
    if j and j.inv then TriggerClientEvent('pvp:inv', src, j.inv) end
end
local function invNovo(kitNome)
    local inv = { armas = {}, itens = {} }
    for _, a in ipairs(Config.kits[kitNome] or {}) do inv.armas[#inv.armas + 1] = { nome = a[1], municao = a[2] } end
    for k, n in pairs(Config.itensInicio[kitNome] or {}) do inv.itens[k] = n end
    return inv
end
local function darArma(src, j, nomeArma, municao)
    for _, a in ipairs(j.inv.armas) do
        if a.nome == nomeArma then
            a.municao = a.municao + municao
            TriggerClientEvent('pvp:arma', src, nomeArma, a.municao)
            mandarInv(src, j)
            return
        end
    end
    j.inv.armas[#j.inv.armas + 1] = { nome = nomeArma, municao = municao }
    TriggerClientEvent('pvp:arma', src, nomeArma, municao)
    mandarInv(src, j)
end
local function darItem(src, j, item, n)
    if not Config.itens[item] then return end
    j.inv.itens[item] = (j.inv.itens[item] or 0) + n
    mandarInv(src, j)
end

local function colocar(p, src, i)
    local x, y, z, h = pontoNascer(p.arena, i or math.random(0, 50))
    local ped = GetPlayerPed(src)
    SetEntityCoords(ped, x, y, z, false, false, false, false)
    SetEntityHeading(ped, h)
    SetEntityHealth(ped, Config.vidaMax)
    SetPedArmour(ped, p.modo == 'matamata' and 50 or 0)
    local kitNome = Config.modos[p.modo].kit
    TriggerClientEvent('pvp:kit', src, Config.kits[kitNome] or {})
    local j = p.jogadores[src]
    if j then
        j.inv = invNovo(kitNome)
        mandarInv(src, j)
    end
    mandarVida(src)
end

-- ---------- entrar / sair ----------
local function sairDaPartida(src, motivo)
    local id = naPartida[src]
    local p = id and partidas[id]
    naPartida[src] = nil
    SetPlayerRoutingBucket(src, 0)
    TriggerClientEvent('pvp:saiu', src, motivo)
    if not p then return end
    p.jogadores[src] = nil
    enviar(p, 'pvp:feed', { tipo = 'saiu', nome = nome(src) })
    atualizar(p)
end

local function novaPartida(modo)
    local m = Config.modos[modo]
    local lista = Config.rotacao and Config.rotacao[modo]
    local nomeArena = (lista and #lista > 0) and lista[math.random(#lista)] or m.arena
    local p = { id = proximoId, modo = modo, arena = Config.arenas[nomeArena] or Config.arenas[m.arena], bucket = 1000 + proximoId,
        jogadores = {}, fase = 'esperando', tempo = 0, zona = nil, renasceAgora = m.renasce }
    proximoId = proximoId + 1
    partidas[p.id] = p
    log('partida', p.id, 'criada:', m.nome)
    return p
end

local function entrar(src, modo)
    if not Config.modos[modo] then avisar(src, 'Modo nao existe: ' .. tostring(modo)) return end
    if naPartida[src] then sairDaPartida(src, 'trocou de modo') end
    local p
    for _, q in pairs(partidas) do
        if q.modo == modo and (q.fase == 'esperando' or q.fase == 'contagem' or (q.fase == 'jogando' and q.renasceAgora)) then p = q break end
    end
    p = p or novaPartida(modo)
    if not stats[src] then carregarStats(src) end
    p.jogadores[src] = { nome = nome(src), kills = 0, deaths = 0, vivo = true }
    naPartida[src] = p.id
    SetPlayerRoutingBucket(src, p.bucket)
    local n = 0
    for _ in pairs(p.jogadores) do n = n + 1 end
    colocar(p, src, n)
    enviar(p, 'pvp:feed', { tipo = 'entrou', nome = nome(src) })
    if p.fase == 'jogando' then
        TriggerClientEvent('pvp:comecou', src)
        if p.loot then TriggerClientEvent('pvp:lootLista', src, p.loot) end
        if p.caixas then TriggerClientEvent('pvp:caixas', src, p.caixasPublico and p.caixasPublico() or {}) end
    end
    atualizar(p)
    log(nome(src), 'entrou em', Config.modos[modo].nome, '(partida ' .. p.id .. ', ' .. n .. ' jogadores)')
    -- bots de teste (nome Bot1, Bot2...) que estao no lobby seguem quem entrou
    if Config.botsSeguem and not nome(src):match('^Bot%d') then
        for _, s in ipairs(GetPlayers()) do
            local b = tonumber(s)
            if b ~= src and not naPartida[b] and nome(b):match('^Bot%d') then entrar(b, modo) end
        end
    end
end

-- ---------- fim ----------
local function terminar(p, vencedor)
    if p.fase == 'fim' then return end
    p.fase = 'fim'
    local placar = lista(p)
    local v = vencedor or (placar[1] and placar[1].id)
    for src, j in pairs(p.jogadores) do
        if stats[src] then
            stats[src].matches = stats[src].matches + 1
            if src == v then stats[src].wins = stats[src].wins + 1 end
            salvarStats(src)
            TriggerClientEvent('pvp:stats', src, stats[src])
        end
    end
    enviar(p, 'pvp:fim', { vencedor = v and nome(v) or nil, placar = placar, modo = Config.modos[p.modo].nome })
    log('partida', p.id, 'acabou. vencedor:', v and nome(v) or 'ninguem')
    SetTimeout(8000, function()
        for src in pairs(p.jogadores) do
            if naPartida[src] == p.id then sairDaPartida(src, 'partida acabou') end
        end
        partidas[p.id] = nil
    end)
end

local function comecar(p)
    p.fase = 'jogando'
    local m = Config.modos[p.modo]
    p.tempo = m.tempo
    if m.zona then p.zona = { x = p.arena.centro.x, y = p.arena.centro.y, raio = p.arena.raio, inicio = p.arena.raio } end
    p.loot = {}
    if m.zona then
        local c = p.arena.centro
        for i = 1, Config.lootQuantidade do
            local ang = math.random() * math.pi * 2
            local r = math.sqrt(math.random()) * (p.arena.raio * 0.85)
            p.loot[i] = { id = i, x = c.x + math.cos(ang) * r, y = c.y + math.sin(ang) * r, z = c.z,
                arma = Config.lootRoyale[math.random(#Config.lootRoyale)] }
        end
        enviar(p, 'pvp:lootLista', p.loot)
        -- caixas: posicoes e conteudo sorteado (o conteudo so vai para quem abrir)
        p.caixas = {}
        local pesoTotal = 0
        for _, c in ipairs(Config.conteudoCaixa) do pesoTotal = pesoTotal + c[4] end
        local function sortear()
            local r = math.random() * pesoTotal
            for _, c in ipairs(Config.conteudoCaixa) do
                r = r - c[4]
                if r <= 0 then return { tipo = c[1], nome = c[2], n = c[3] } end
            end
            local c = Config.conteudoCaixa[1]
            return { tipo = c[1], nome = c[2], n = c[3] }
        end
        for i = 1, Config.caixas do
            local ang = (i / Config.caixas) * math.pi * 2 + math.random() * 0.6
            local r = (0.25 + math.random() * 0.55) * p.arena.raio
            local itens = {}
            for k = 1, math.random(2, 4) do itens[k] = sortear() end
            p.caixas[i] = { id = i, x = c.x + math.cos(ang) * r, y = c.y + math.sin(ang) * r, z = c.z, itens = itens }
        end
        p.caixasPublico = function()
            local t = {}
            for _, cx in pairs(p.caixas) do t[#t + 1] = { id = cx.id, x = cx.x, y = cx.y, z = cx.z, vazia = #cx.itens == 0 } end
            return t
        end
        enviar(p, 'pvp:caixas', p.caixasPublico())
    end
    local i = 0
    for src, j in pairs(p.jogadores) do
        i = i + 1
        j.vivo, j.kills, j.deaths = true, 0, 0
        colocar(p, src, i)
    end
    enviar(p, 'pvp:comecou')
    atualizar(p)
    log('partida', p.id, 'comecou com', i, 'jogadores')
end

-- ---------- morte / renascer ----------
AddEventHandler('lv:playerDied', function(vitima, matador, arma)
    local id = naPartida[vitima]
    local p = id and partidas[id]
    if not p or p.fase ~= 'jogando' then return end
    local jv, jm = p.jogadores[vitima], matador and p.jogadores[matador]
    if jv then jv.deaths = jv.deaths + 1 end
    if stats[vitima] then stats[vitima].deaths = stats[vitima].deaths + 1 end
    if jm and matador ~= vitima then
        jm.kills = jm.kills + 1
        if stats[matador] then stats[matador].kills = stats[matador].kills + 1 end
        if p.modo == 'matamata' then
            local ped = GetPlayerPed(matador)
            SetEntityHealth(ped, math.min(Config.vidaMax, GetEntityHealth(ped) + Config.vidaKill))
            mandarVida(matador)
        end
        if Config.modos[p.modo].zona then
            local arma = Config.lootRoyale[math.random(#Config.lootRoyale)]
            darArma(matador, jm, arma, 120)
            TriggerClientEvent('pvp:loot', matador, arma)
        end
    end
    enviar(p, 'pvp:feed', { tipo = 'kill', matador = jm and jm.nome or nil, vitima = jv and jv.nome or nome(vitima),
        euMatei = matador, euMorri = vitima })
    if jm and matador ~= vitima then TriggerClientEvent('pvp:abate', matador, jv and jv.nome or nome(vitima), jm.kills) end
    if not p.renasceAgora and jv then
        jv.vivo = false
        TriggerClientEvent('pvp:eliminado', vitima)
    end
    local m = Config.modos[p.modo]
    if m.alvo > 0 and jm and jm.kills >= m.alvo then terminar(p, matador) return end
    if not p.renasceAgora and vivos(p) <= 1 then
        local v
        for src, j in pairs(p.jogadores) do if j.vivo then v = src end end
        terminar(p, v) return
    end
    atualizar(p)
end)

AddEventHandler('lv:playerRespawned', function(src)
    local id = naPartida[src]
    local p = id and partidas[id]
    if not p then return end
    local j = p.jogadores[src]
    if j and j.vivo then
        colocar(p, src)
    else
        -- eliminado no royale: fica assistindo no lobby da partida
        SetPlayerRoutingBucket(src, 0)
        TriggerClientEvent('pvp:espectador', src)
    end
end)

-- ---------- relogio: contagem, tempo, zona e parede ----------
CreateThread(function()
    while true do
        Wait(1000)
        for _, p in pairs(partidas) do
            local m = Config.modos[p.modo]
            local n = 0
            for _ in pairs(p.jogadores) do n = n + 1 end
            if n == 0 and p.fase ~= 'fim' then partidas[p.id] = nil
            elseif p.fase == 'esperando' and n >= m.minimo then
                p.fase, p.tempo = 'contagem', Config.contagem
                atualizar(p)
            elseif p.fase == 'contagem' then
                if n < m.minimo then p.fase = 'esperando' atualizar(p)
                else
                    p.tempo = p.tempo - 1
                    if p.tempo <= 0 then comecar(p) else atualizar(p) end
                end
            elseif p.fase == 'jogando' then
                if m.tempo > 0 then
                    p.tempo = p.tempo - 1
                    if m.renasceAte and m.tempo - p.tempo >= m.renasceAte and p.renasceAgora then
                        p.renasceAgora = false
                        enviar(p, 'pvp:feed', { tipo = 'aviso', texto = 'Sem renascer a partir de agora!' })
                    end
                    if p.tempo <= 0 then terminar(p) end
                end
                if p.fase == 'jogando' then
                    if p.zona then
                        local frac = 1 - (p.tempo / m.tempo)
                        p.zona.raio = math.max(Config.zonaMinimo, p.zona.inicio - (p.zona.inicio - Config.zonaMinimo) * frac)
                    end
                    local limite = p.zona and p.zona.raio or p.arena.raio
                    local cx, cy = p.zona and p.zona.x or p.arena.centro.x, p.zona and p.zona.y or p.arena.centro.y
                    for src, j in pairs(p.jogadores) do
                        if j.vivo then
                            local ped = GetPlayerPed(src)
                            local c = GetEntityCoords(ped)
                            local d = math.sqrt((c.x - cx) ^ 2 + (c.y - cy) ^ 2)
                            for i, l in pairs(p.loot or {}) do
                                if math.abs(c.x - l.x) < Config.lootPegar and math.abs(c.y - l.y) < Config.lootPegar then
                                    p.loot[i] = nil
                                    darArma(src, j, l.arma, 120)
                                    TriggerClientEvent('pvp:loot', src, l.arma)
                                    log(j.nome, 'pegou loot', l.arma)
                                    enviar(p, 'pvp:lootPego', l.id)
                                end
                            end
                            if p.zona and d > limite then
                                ApplyDamageToPed(ped, Config.zonaDano)
                            elseif not p.zona and d > p.arena.raio + 2 then
                                colocar(p, src) -- parede: volta para dentro
                                avisar(src, 'Volte para a arena!')
                            end
                        end
                    end
                    atualizar(p)
                end
            end
        end
    end
end)

-- ---------- comandos ----------
RegisterCommand('pvp', function(src) if src > 0 then TriggerClientEvent('pvp:menu', src) end end)
for modo in pairs(Config.modos) do
    RegisterCommand(modo, function(src) if src > 0 then entrar(src, modo) end end)
end
RegisterCommand('sair', function(src) if src > 0 then sairDaPartida(src, 'voltou ao lobby') end end)
RegisterCommand('pvpadmin', function(src, args)
    if src > 0 and not IsPlayerAceAllowed(src, Config.adminAce) then return avisar(src, 'Sem permissao') end
    local acao, alvo = args[1], args[2]
    if acao == 'comecar' then
        for _, p in pairs(partidas) do
            if (not alvo or p.modo == alvo) and p.fase ~= 'jogando' and p.fase ~= 'fim' then comecar(p) end
        end
    elseif acao == 'parar' then
        for _, p in pairs(partidas) do if not alvo or p.modo == alvo then terminar(p) end end
    else
        local t = {}
        for _, p in pairs(partidas) do t[#t + 1] = ('#%d %s %s %d vivos'):format(p.id, p.modo, p.fase, vivos(p)) end
        local msg = #t > 0 and table.concat(t, ' | ') or 'nenhuma partida'
        if src > 0 then avisar(src, msg) else print('[pvp] ' .. msg) end
    end
end)
RegisterCommand('anuncio', function(src, args)
    if src > 0 and not IsPlayerAceAllowed(src, Config.adminAce) then return end
    TriggerClientEvent('pvp:anuncio', -1, table.concat(args, ' '))
end)

RegisterNetEvent('pvp:entrar', function(modo) entrar(source, modo) end)
RegisterNetEvent('pvp:sair', function() sairDaPartida(source, 'voltou ao lobby') end)
RegisterNetEvent('pvp:pronto', function() if stats[source] then TriggerClientEvent('pvp:stats', source, stats[source]) else carregarStats(source) end end)
AddEventHandler('playerJoining', function() carregarStats(source) end)

AddEventHandler('playerDropped', function()
    local src = source
    if naPartida[src] then sairDaPartida(src, 'desconectou') end
    salvarStats(src)
    stats[src] = nil
end)

AddEventHandler('onResourceStart', function(r)
    if r ~= GetCurrentResourceName() then return end
    for _, src in ipairs(GetPlayers()) do carregarStats(tonumber(src)) end
    log('pronto: modos', 'treino, matamata, royale, ressurgencia')
end)

exports('entrar', entrar)
exports('partidas', function() return partidas end)

-- ---------- testes (console do servidor ou admin) ----------
-- pvpteste <modo>: coloca todos os jogadores conectados (ou bots) no modo
RegisterCommand('pvpteste', function(src, args)
    if not admin(src) then return end
    for _, s in ipairs(GetPlayers()) do entrar(tonumber(s), args[1] or 'matamata') end
end)
-- pvpdano <vitima> <atacante> <dano>: simula um tiro (credita o kill ao atacante)
RegisterCommand('pvpdano', function(src, args)
    if not admin(src) then return end
    ApplyDamageToPed(GetPlayerPed(tonumber(args[1])), tonumber(args[3] or 500), GetPlayerPed(tonumber(args[2])))
end)
-- pvpentrar <id> <modo>: coloca um jogador num modo (console ou admin)
RegisterCommand('pvpentrar', function(src, args)
    if not admin(src) then return end
    entrar(tonumber(args[1]), args[2] or 'matamata')
end)

-- ---------- ranking ----------
RegisterNetEvent('pvp:ranking', function()
    local src = source
    MySQL.query('SELECT name, kills, deaths, wins, matches FROM pvp_stats ORDER BY wins DESC, kills DESC LIMIT 10', {}, function(rows)
        TriggerClientEvent('pvp:ranking', src, rows or {})
    end)
end)

-- ---------- painel de admin ----------
local function resumoPartidas()
    local t = {}
    for _, p in pairs(partidas) do
        local n = 0
        for _ in pairs(p.jogadores) do n = n + 1 end
        t[#t + 1] = { id = p.id, modo = p.modo, nome = Config.modos[p.modo].nome, fase = p.fase, jogadores = n, vivos = vivos(p), arena = p.arena.nome }
    end
    table.sort(t, function(a, b) return a.id < b.id end)
    return t
end
RegisterNetEvent('pvp:adminAbrir', function()
    local src = source
    if not admin(src) then return avisar(src, 'Sem permissao') end
    TriggerClientEvent('pvp:admin', src, resumoPartidas())
end)
RegisterNetEvent('pvp:adminAcao', function(acao, id, modo)
    local src = source
    if not admin(src) then return end
    local p = id and partidas[tonumber(id)]
    if acao == 'comecar' and p and p.fase ~= 'jogando' and p.fase ~= 'fim' then comecar(p)
    elseif acao == 'parar' and p then terminar(p)
    elseif acao == 'criar' and Config.modos[modo] then entrar(src, modo)
    end
    TriggerClientEvent('pvp:admin', src, resumoPartidas())
end)


-- ---------- dano: vida para a vitima, marcador de acerto para quem atirou ----------
AddEventHandler('lv:playerDamaged', function(vitima, atacante, arma, dano, vida, colete, zona)
    if not naPartida[vitima] then return end
    TriggerClientEvent('pvp:vida', vitima, vida or 0, colete or 0, Config.vidaMax, Config.coleteMax)
    if atacante and atacante ~= vitima and naPartida[atacante] then
        TriggerClientEvent('pvp:acerto', atacante, zona == 1, (vida or 1) <= 0)
    end
end)

-- ---------- usar item ----------
local usando = {}
RegisterNetEvent('pvp:usar', function(item)
    local src = source
    local id = naPartida[src]
    local p = id and partidas[id]
    local j = p and p.jogadores[src]
    local def = Config.itens[item]
    if not (j and j.vivo and j.inv and def) or (j.inv.itens[item] or 0) <= 0 or usando[src] then return end
    local ped = GetPlayerPed(src)
    if def.vida > 0 and def.colete == 0 and GetEntityHealth(ped) >= Config.vidaMax then return avisar(src, 'Vida ja esta cheia') end
    if def.colete > 0 and def.vida == 0 and GetPedArmour(ped) >= Config.coleteMax then return avisar(src, 'Colete ja esta cheio') end
    usando[src] = true
    TriggerClientEvent('pvp:usando', src, def.nome, def.tempo)
    SetTimeout(def.tempo * 1000, function()
        usando[src] = nil
        local p2 = naPartida[src] and partidas[naPartida[src]]
        local j2 = p2 and p2.jogadores[src]
        if not (j2 and j2.vivo and j2.inv) or (j2.inv.itens[item] or 0) <= 0 then return end
        local ped2 = GetPlayerPed(src)
        if IsEntityDead(ped2) then return end
        j2.inv.itens[item] = j2.inv.itens[item] - 1
        if def.vida > 0 then SetEntityHealth(ped2, math.min(Config.vidaMax, GetEntityHealth(ped2) + def.vida)) end
        if def.colete > 0 then SetPedArmour(ped2, math.min(Config.coleteMax, GetPedArmour(ped2) + def.colete)) end
        mandarInv(src, j2)
        mandarVida(src)
    end)
end)

-- ---------- caixas ----------
local function caixaPerto(src, id)
    local pid = naPartida[src]
    local p = pid and partidas[pid]
    local j = p and p.jogadores[src]
    local cx = p and p.caixas and p.caixas[tonumber(id)]
    if not (j and j.vivo and cx and p.fase == 'jogando') then return nil end
    local c = GetEntityCoords(GetPlayerPed(src))
    if math.sqrt((c.x - cx.x) ^ 2 + (c.y - cx.y) ^ 2) > Config.caixaAbrir + 1.5 then return nil end
    return p, j, cx
end
local function conteudo(cx)
    local t = {}
    for i, it in ipairs(cx.itens) do
        local nomeItem = it.tipo == 'item' and (Config.itens[it.nome] and Config.itens[it.nome].nome or it.nome) or it.nome
        t[i] = { i = i, tipo = it.tipo, chave = it.nome, nome = nomeItem, n = it.n }
    end
    return t
end
RegisterNetEvent('pvp:abrirCaixa', function(id)
    local src = source
    local p, j, cx = caixaPerto(src, id)
    if not cx then return end
    TriggerClientEvent('pvp:caixa', src, cx.id, conteudo(cx))
end)
RegisterNetEvent('pvp:pegarCaixa', function(id, qual)
    local src = source
    local p, j, cx = caixaPerto(src, id)
    if not cx then return end
    local pegar = {}
    if qual == 'tudo' then
        for i = #cx.itens, 1, -1 do pegar[#pegar + 1] = table.remove(cx.itens, i) end
    else
        local i = tonumber(qual)
        if i and cx.itens[i] then pegar[1] = table.remove(cx.itens, i) end
    end
    for _, it in ipairs(pegar) do
        if it.tipo == 'arma' then darArma(src, j, it.nome, it.n) else darItem(src, j, it.nome, it.n) end
    end
    if #pegar > 0 then log(j.nome, 'pegou', #pegar, 'item(ns) da caixa', cx.id) end
    TriggerClientEvent('pvp:caixa', src, cx.id, conteudo(cx))
    if #cx.itens == 0 then enviar(p, 'pvp:caixaVazia', cx.id) end
end)

-- placar do TAB (pedido do cliente: com ping atualizado)
RegisterNetEvent('pvp:placar', function()
    local src = source
    local id = naPartida[src]
    local p = id and partidas[id]
    if p then TriggerClientEvent('pvp:placar', src, lista(p), Config.modos[p.modo].nome, p.arena.nome) end
end)
