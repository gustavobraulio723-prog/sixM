-- multiSIX PvP (cliente): kit e inventario, HUD em HTML (html/index.html), placar (F1 segurado), inventario (F2),
-- menu (F5), caixas de loot (E), armas e caixas desenhadas no chao (objetos do cliente, quando o jogo deixar).
local TECLA_PLACAR = 0x70   -- F1 (o TAB do GTA 6 e a roda de armas)
local TECLA_INV = 0x71      -- F2
local TECLA_MENU = 0x74     -- F5
local TECLA_USAR = 0x45     -- E

local st = nil              -- estado da partida
local meus = nil            -- minhas estatisticas
local inv = { armas = {}, itens = {} }
local loot = {}             -- id -> { x, y, z, arma, blip, obj }
local caixas = {}           -- id -> { x, y, z, vazia, blip, obj }
local telaFoco = nil        -- 'menu' | 'inv' | 'caixa' | 'ranking' | 'admin'
local modeloCaixa = nil     -- nome do primeiro modelo de caixa que o jogo aceitou

local function ui(msg) SendNUIMessage(msg) end
local function key(vk) return __key and __key(vk) or false end

-- ---------- objetos no chao ----------
local function apagarObj(o) if o and o.obj then SixmDeleteObject(o.obj) o.obj = nil end end
local function limparLoot()
    for _, l in pairs(loot) do if l.blip then RemoveBlip(l.blip) end apagarObj(l) end
    loot = {}
end
local function limparCaixas()
    for _, c in pairs(caixas) do if c.blip then RemoveBlip(c.blip) end apagarObj(c) end
    caixas = {}
end

-- testa no jogo quais modelos de caixa existem (o resultado aparece no sixm-client.log: "objeto: modelo EXISTE")
CreateThread(function()
    Wait(5000)
    if not SixmTestModels then return end
    SixmTestModels(Config.modelosCaixa)
    for _ = 1, 30 do
        Wait(1000)
        for _, n in ipairs(Config.modelosCaixa) do
            if SixmModelValid(n) == true then modeloCaixa = n print('[pvp] modelo de caixa: ' .. n) return end
        end
    end
    print('[pvp] nenhum modelo de caixa da lista existe no jogo; caixas so com marca no mapa e texto')
end)

-- aprende o modelo das armas do loot: segura cada uma por um instante no lobby (o cliente guarda no disco)
local aprendendo = false
local function aprenderArmas()
    if aprendendo or st or not SixmWeaponModelKnown then return end
    local faltam = {}
    for _, a in ipairs(Config.lootRoyale) do if not SixmWeaponModelKnown(a) then faltam[#faltam + 1] = a end end
    for _, c in ipairs(Config.conteudoCaixa) do
        if c[1] == 'arma' and not SixmWeaponModelKnown(c[2]) then faltam[#faltam + 1] = c[2] end
    end
    if #faltam == 0 then return end
    aprendendo = true
    CreateThread(function()
        for _, a in ipairs(faltam) do
            if st then break end
            SixmGiveWeapon(a, 1)
            Wait(1500)
        end
        if not st then SixmRemoveAllWeapons() end
        aprendendo = false
    end)
end

local function porLoot(l)
    if SixmCreateWeaponObject then l.obj = SixmCreateWeaponObject(l.arma, l.x, l.y, l.z + 1.0, math.random(0, 359), true) end
end
local function porCaixa(c)
    if modeloCaixa and SixmCreateObject then c.obj = SixmCreateObject(modeloCaixa, c.x, c.y, c.z + 1.0, math.random(0, 359), true) end
end

-- ---------- eventos do servidor ----------
local function darKit(kit)
    SixmRemoveAllWeapons()
    for _, a in ipairs(kit or {}) do SixmGiveWeapon(a[1], a[2]) end
end
RegisterNetEvent('pvp:kit', function(kit) darKit(kit) end)
RegisterNetEvent('pvp:arma', function(arma, municao)
    SixmGiveWeapon(arma, municao)
end)
RegisterNetEvent('pvp:loot', function(arma) ui({ t = 'feed', f = { tipo = 'aviso', texto = 'Pegou ' .. arma } }) end)
RegisterNetEvent('pvp:inv', function(i) inv = i or inv ui({ t = 'inv', inv = inv }) end)
RegisterNetEvent('pvp:vida', function(v, c, vmax, cmax) ui({ t = 'vida', v = v, c = c, vmax = vmax, cmax = cmax }) end)
RegisterNetEvent('pvp:acerto', function(cabeca, morte) ui({ t = 'acerto', cabeca = cabeca, morte = morte }) end)
RegisterNetEvent('pvp:abate', function(nome, kills) ui({ t = 'abate', nome = nome, kills = kills }) end)
RegisterNetEvent('pvp:usando', function(nome, seg) ui({ t = 'usando', nome = nome, seg = seg }) end)
RegisterNetEvent('pvp:stats', function(s) meus = s ui({ t = 'stats', s = s }) end)
RegisterNetEvent('pvp:aviso', function(t) ui({ t = 'feed', f = { tipo = 'aviso', texto = t } }) end)
RegisterNetEvent('pvp:anuncio', function(t) ui({ t = 'feed', f = { tipo = 'aviso', texto = 'ANUNCIO: ' .. t } }) ShowNotification('ANUNCIO: ' .. t) end)
RegisterNetEvent('pvp:estado', function(s) st = s ui({ t = 'estado', s = s }) end)
RegisterNetEvent('pvp:comecou', function() ui({ t = 'feed', f = { tipo = 'aviso', texto = 'Valendo!' } }) end)
RegisterNetEvent('pvp:eliminado', function() ui({ t = 'feed', f = { tipo = 'aviso', texto = 'Voce foi eliminado' } }) end)
RegisterNetEvent('pvp:espectador', function() SixmRemoveAllWeapons() end)
RegisterNetEvent('pvp:feed', function(f)
    local me = GetPlayerServerId(PlayerId())
    if f.tipo == 'kill' then
        f.euMatei = f.euMatei == me and me or nil
        f.euMorri = f.euMorri == me and me or nil
        ui({ t = 'feed', f = f })
    elseif f.tipo == 'entrou' then ui({ t = 'feed', f = { tipo = 'aviso', texto = f.nome .. ' entrou' } })
    elseif f.tipo == 'saiu' then ui({ t = 'feed', f = { tipo = 'aviso', texto = f.nome .. ' saiu' } })
    else ui({ t = 'feed', f = { tipo = 'aviso', texto = f.texto or '' } }) end
end)
RegisterNetEvent('pvp:lootLista', function(lista)
    limparLoot()
    for _, l in ipairs(lista or {}) do
        local x = { x = l.x, y = l.y, z = l.z, arma = l.arma, blip = AddBlipForCoord(l.x, l.y, l.z) }
        loot[l.id] = x
        porLoot(x)
    end
end)
RegisterNetEvent('pvp:lootPego', function(id)
    local l = loot[id]
    if l then if l.blip then RemoveBlip(l.blip) end apagarObj(l) loot[id] = nil end
end)
RegisterNetEvent('pvp:caixas', function(lista)
    limparCaixas()
    for _, c in ipairs(lista or {}) do
        if not c.vazia then
            local x = { x = c.x, y = c.y, z = c.z, blip = AddBlipForCoord(c.x, c.y, c.z) }
            caixas[c.id] = x
            porCaixa(x)
        end
    end
end)
RegisterNetEvent('pvp:caixaVazia', function(id)
    local c = caixas[id]
    if c then if c.blip then RemoveBlip(c.blip) end apagarObj(c) caixas[id] = nil end
end)
RegisterNetEvent('pvp:caixa', function(id, itens)
    if telaFoco ~= 'caixa' and telaFoco ~= nil then return end
    telaFoco = 'caixa'
    SetNuiFocus(true, true)
    ui({ t = 'caixa', id = id, itens = itens })
end)
RegisterNetEvent('pvp:saiu', function(motivo)
    st = nil
    limparLoot()
    limparCaixas()
    SixmRemoveAllWeapons()
    inv = { armas = {}, itens = {} }
    ui({ t = 'estado', s = nil })
    ui({ t = 'inv', inv = inv })
    ui({ t = 'feed', f = { tipo = 'aviso', texto = 'Lobby: ' .. tostring(motivo) } })
    SetTimeout(3000, aprenderArmas)
end)
RegisterNetEvent('pvp:fim', function(f)
    limparLoot()
    limparCaixas()
    ui({ t = 'fim', f = f })
end)
RegisterNetEvent('pvp:placar', function(lista, modo, arena)
    if key(TECLA_PLACAR) then ui({ t = 'placar', lista = lista, modo = modo, arena = arena }) end
end)

-- ---------- telas com mouse ----------
local function focar(nome)
    telaFoco = nome
    SetNuiFocus(nome ~= nil, nome ~= nil)
end
local function menu()
    focar('menu')
    ui({ t = 'menu', atual = st and st.modo or nil, stats = meus })
end
RegisterNetEvent('pvp:menu', menu)
RegisterCommand('pvpmenu', menu)
RegisterNUICallback('modo', function(d, cb) focar(nil) if d and d.m then TriggerServerEvent('pvp:entrar', d.m) end cb({}) end)
RegisterNUICallback('sair', function(_, cb) focar(nil) TriggerServerEvent('pvp:sair') cb({}) end)
RegisterNUICallback('fechar', function(_, cb) focar(nil) cb({}) end)
RegisterNUICallback('ranking', function(_, cb) TriggerServerEvent('pvp:ranking') cb({}) end)
RegisterNUICallback('usar', function(d, cb) if d and d.item then TriggerServerEvent('pvp:usar', d.item) end cb({}) end)
RegisterNUICallback('caixaPegar', function(d, cb) if d and d.id then TriggerServerEvent('pvp:pegarCaixa', d.id, d.i) end cb({}) end)
RegisterNUICallback('admin', function(d, cb) d = d or {} TriggerServerEvent('pvp:adminAcao', d.a, d.id, d.m) cb({}) end)

RegisterCommand('ranking', function() TriggerServerEvent('pvp:ranking') end)
RegisterNetEvent('pvp:ranking', function(rows) focar('ranking') ui({ t = 'ranking', rows = rows }) end)
RegisterCommand('admin', function() TriggerServerEvent('pvp:adminAbrir') end)
RegisterNetEvent('pvp:admin', function(lista) focar('admin') ui({ t = 'admin', lista = lista }) end)

-- ---------- teclas e prompts (a cada quadro: um toque curto se perde com checagem lenta) ----------
local antes = {}
local function apertou(vk)
    local agora = key(vk)
    local foi = agora and not antes[vk]
    antes[vk] = agora
    return foi
end

CreateThread(function()
    local placarAberto, ultimoPlacar, ultimoPrompt = false, 0, nil
    while true do
        Wait(0)
        local livre = telaFoco == nil and not IsNuiFocused()
        if apertou(TECLA_MENU) and livre then menu() end
        if apertou(TECLA_INV) and livre and st then focar('inv') ui({ t = 'invAbrir' }) end

        -- placar: enquanto F1 estiver segurado
        local f1 = key(TECLA_PLACAR) and livre
        if f1 and (not placarAberto or GetGameTimer() > ultimoPlacar + 1000) then
            ultimoPlacar = GetGameTimer()
            placarAberto = true
            if st then
                ui({ t = 'placar', lista = st.placar, modo = st.nome, arena = st.arena and st.arena.nome })
                TriggerServerEvent('pvp:placar')
            else
                ui({ t = 'placar', lista = {}, modo = 'Lobby', arena = 'Aperte F5 para jogar' })
            end
        elseif not f1 and placarAberto then
            placarAberto = false
            ui({ t = 'placarFechar' })
        end

        -- caixa perto: prompt e E abre
        local prompt = nil
        local perto = nil
        if st and st.fase == 'jogando' and next(caixas) then
            local me = GetEntityCoords(PlayerPedId())
            for id, c in pairs(caixas) do
                local dx, dy = me.x - c.x, me.y - c.y
                if dx * dx + dy * dy < (Config.caixaAbrir * Config.caixaAbrir) then perto = id break end
            end
        end
        if perto and livre then
            prompt = 'Abrir caixa'
            if apertou(TECLA_USAR) then TriggerServerEvent('pvp:abrirCaixa', perto) end
        else
            antes[TECLA_USAR] = key(TECLA_USAR)
        end
        if prompt ~= ultimoPrompt then ultimoPrompt = prompt ui({ t = 'prompt', txt = prompt }) end

        -- texto 3D nas armas e caixas sem modelo no chao
        if next(loot) or next(caixas) then
            local me = GetEntityCoords(PlayerPedId())
            for _, l in pairs(loot) do
                if math.abs(me.x - l.x) < 40 and math.abs(me.y - l.y) < 40 then
                    SetDrawOrigin(l.x, l.y, l.z + 0.8)
                    BeginTextCommandDisplayText('STRING') AddTextComponentSubstringPlayerName(l.arma) EndTextCommandDisplayText(0.0, 0.0)
                    ClearDrawOrigin()
                end
            end
            for _, c in pairs(caixas) do
                if math.abs(me.x - c.x) < 40 and math.abs(me.y - c.y) < 40 then
                    SetDrawOrigin(c.x, c.y, c.z + 1.0)
                    BeginTextCommandDisplayText('STRING') AddTextComponentSubstringPlayerName('CAIXA') EndTextCommandDisplayText(0.0, 0.0)
                    ClearDrawOrigin()
                end
            end
        end
    end
end)

-- a tela de foco foi fechada por fora (ESC no jogo etc.)
CreateThread(function()
    while true do
        Wait(500)
        if telaFoco and not IsNuiFocused() then telaFoco = nil ui({ t = 'fecharTudo' }) end
    end
end)

CreateThread(function()
    Wait(2000)
    local itens = {}
    for k, v in pairs(Config.itens) do itens[k] = { nome = v.nome, desc = v.desc } end
    ui({ t = 'eu', id = GetPlayerServerId(PlayerId()), itens = itens })
    TriggerServerEvent('pvp:pronto')
    SetTimeout(8000, aprenderArmas)
end)
