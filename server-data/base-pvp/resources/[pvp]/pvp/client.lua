-- multiSIX PvP (cliente): kit de armas, HUD da partida, feed de kills, menu e fim de partida.
local st = nil          -- estado da partida
local meus = nil        -- minhas estatisticas
local feed = {}         -- ultimas mensagens { texto, ate }
local fimTela = nil
local menuAberto = false

local OURO, ESCURO = '#e8c47a', '#0c0a08e6'

local function addFeed(texto)
    table.insert(feed, 1, { texto = texto, ate = GetGameTimer() + 6000 })
    if #feed > 5 then feed[6] = nil end
end

local function darKit(kit)
    SixmRemoveAllWeapons()
    for _, a in ipairs(kit or {}) do SixmGiveWeapon(a[1], a[2]) end
end

RegisterNetEvent('pvp:kit', function(kit) darKit(kit) end)
RegisterNetEvent('pvp:loot', function(arma)
    SixmGiveWeapon(arma, 120)
    addFeed('Loot: ' .. arma)
end)
RegisterNetEvent('pvp:stats', function(s) meus = s end)
RegisterNetEvent('pvp:aviso', function(t) addFeed(t) ShowNotification(t) end)
RegisterNetEvent('pvp:anuncio', function(t) ShowNotification('ANUNCIO: ' .. t) addFeed('ANUNCIO: ' .. t) end)
RegisterNetEvent('pvp:estado', function(s) st = s end)
RegisterNetEvent('pvp:comecou', function() addFeed('VALENDO!') ShowNotification('A partida comecou!') end)
RegisterNetEvent('pvp:eliminado', function() addFeed('Voce foi eliminado') end)
RegisterNetEvent('pvp:espectador', function() SixmRemoveAllWeapons() end)
RegisterNetEvent('pvp:saiu', function(motivo)
    st = nil
    SixmRemoveAllWeapons()
    addFeed('Lobby: ' .. tostring(motivo))
end)
RegisterNetEvent('pvp:feed', function(f)
    if f.tipo == 'kill' then addFeed((f.matador or 'Zona') .. '  >  ' .. f.vitima)
    elseif f.tipo == 'entrou' then addFeed(f.nome .. ' entrou')
    elseif f.tipo == 'saiu' then addFeed(f.nome .. ' saiu')
    else addFeed(f.texto or '') end
end)
RegisterNetEvent('pvp:fim', function(f)
    fimTela = { f = f, ate = GetGameTimer() + 8000 }
end)

local function tempoTxt(s)
    s = math.max(0, math.floor(s or 0))
    return ('%d:%02d'):format(s // 60, s % 60)
end

local function hud()
    local t = { tipo = 'coluna', posicao = 'topo-direita', padding = 16, espaco = 6, fundo = ESCURO, raio = 0, largura = 320 }
    if st then
        t[#t + 1] = { tipo = 'texto', texto = st.nome, fonte = 'titulo', tamanho = 26, cor = OURO }
        if st.fase == 'esperando' then
            t[#t + 1] = { tipo = 'texto', texto = 'Esperando jogadores...', tamanho = 18 }
        elseif st.fase == 'contagem' then
            t[#t + 1] = { tipo = 'texto', texto = 'Comeca em ' .. st.tempo, tamanho = 22 }
        elseif st.fase == 'jogando' then
            local linha = (st.tempo and st.tempo > 0) and ('Tempo ' .. tempoTxt(st.tempo)) or 'Sem tempo'
            if st.alvo and st.alvo > 0 then linha = linha .. '   Meta ' .. st.alvo .. ' kills' end
            t[#t + 1] = { tipo = 'texto', texto = linha, tamanho = 18 }
            t[#t + 1] = { tipo = 'texto', texto = 'Vivos: ' .. (st.vivos or 0), tamanho = 18 }
            if st.zona then t[#t + 1] = { tipo = 'texto', texto = ('Zona: %d m'):format(math.floor(st.zona.raio)), tamanho = 18, cor = OURO } end
        end
        for i, j in ipairs(st.placar or {}) do
            if i > 5 then break end
            t[#t + 1] = { tipo = 'texto', texto = ('%d. %s  %d/%d'):format(i, j.nome, j.kills, j.deaths), tamanho = 16,
                cor = j.vivo and nil or '#8a8378' }
        end
    else
        t[#t + 1] = { tipo = 'texto', texto = 'LOBBY PVP', fonte = 'titulo', tamanho = 26, cor = OURO }
        t[#t + 1] = { tipo = 'texto', texto = 'F5 ou /pvp para jogar', tamanho = 16 }
        if meus then t[#t + 1] = { tipo = 'texto', texto = ('K %d  D %d  Vitorias %d'):format(meus.kills, meus.deaths, meus.wins), tamanho = 16 } end
    end
    local agora = GetGameTimer()
    for _, f in ipairs(feed) do
        if f.ate > agora then t[#t + 1] = { tipo = 'texto', texto = f.texto, tamanho = 15, cor = '#d8d2c4' } end
    end
    SetUi('pvp_hud', t)
end

local function menu()
    local modos = {
        { 'treino', 'TREINO', 'Atire a vontade, renasce sempre' },
        { 'matamata', 'MATA-MATA', 'Todos contra todos, 20 kills vence' },
        { 'royale', 'BATTLE ROYALE', 'Uma vida, a zona fecha, ultimo vivo vence' },
        { 'ressurgencia', 'RESSURGENCIA', 'Battle Royale que renasce nos primeiros 5 min' },
    }
    local t = { tipo = 'coluna', posicao = 'centro', largura = 560, padding = 28, espaco = 12, fundo = '#0c0a08f2', raio = 0, esc = 'pvp_fechar',
        { tipo = 'texto', texto = 'ESCOLHA O MODO', fonte = 'titulo', tamanho = 34, cor = OURO } }
    for _, m in ipairs(modos) do
        t[#t + 1] = { tipo = 'botao', texto = m[2] .. '  -  ' .. m[3], acao = 'pvp_modo', dados = { m = m[1] } }
    end
    if st then t[#t + 1] = { tipo = 'botao', texto = 'Sair da partida', acao = 'pvp_sair', fundo = '#5a1f18' } end
    t[#t + 1] = { tipo = 'botao', texto = 'Fechar', acao = 'pvp_fechar' }
    SetUi('pvp_menu', t)
    SetNuiFocus(true, true)
    menuAberto = true
end
local function fecharMenu()
    SetUi('pvp_menu', nil)
    SetNuiFocus(false, false)
    menuAberto = false
end

RegisterNetEvent('pvp:menu', menu)
RegisterCommand('pvpmenu', menu)
RegisterNuiCallback('pvp_modo', function(d)
    local m = d and d.dados and d.dados.m
    fecharMenu()
    if m then TriggerServerEvent('pvp:entrar', m) end
end)
RegisterNuiCallback('pvp_sair', function() fecharMenu() TriggerServerEvent('pvp:sair') end)
RegisterNuiCallback('pvp_fechar', fecharMenu)

-- F5 abre o menu: confere a tecla a cada quadro (uma checagem a cada 250 ms perde o toque)
CreateThread(function()
    while true do
        Wait(0)
        if IsControlJustPressed(0, 166) and not menuAberto then menu() end
    end
end)

CreateThread(function()
    Wait(2000)
    TriggerServerEvent('pvp:pronto')
    while true do
        Wait(250)
        hud()
        if fimTela then
            if GetGameTimer() > fimTela.ate then fimTela = nil SetUi('pvp_fim', nil)
            else
                local f = fimTela.f
                local t = { tipo = 'coluna', posicao = 'centro', largura = 520, padding = 30, espaco = 10, fundo = '#0c0a08f2', raio = 0,
                    { tipo = 'texto', texto = 'FIM - ' .. (f.modo or ''), fonte = 'titulo', tamanho = 30, cor = OURO },
                    { tipo = 'texto', texto = f.vencedor and ('Vencedor: ' .. f.vencedor) or 'Sem vencedor', tamanho = 24 } }
                for i, j in ipairs(f.placar or {}) do
                    if i > 8 then break end
                    t[#t + 1] = { tipo = 'texto', texto = ('%d. %s   %d kills  %d mortes'):format(i, j.nome, j.kills, j.deaths), tamanho = 18 }
                end
                SetUi('pvp_fim', t)
            end
        end
    end
end)
