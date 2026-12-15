-- Loja de roupas (cliente). Dentro do jogo usa a API de docs/scripts-nui.md (SetUi, SetNuiFocus,
-- RegisterNuiCallback, RegisterKeyMapping 'E'); no cliente de teste (sem SetUi) cai para DrawText2D + comandos
-- roupas_*. Citizen.InvokeNative ainda é nil no jogo: as natives ficam desligadas de qualquer jeito.
-- Natives do jogo (aplicar roupa): só com valor em Config.roupaNatives; nil = parte desligada. Blip: API AddBlipForCoord.
local menu, lojaMenu = nil, nil
local roupaDe = {} -- [serverId] = roupa (para os bonecos dos outros jogadores)

local avisados = {}
local function nativa(nome, ...)
    local h = Config.roupaNatives[nome]
    if h == nil or not (Citizen and Citizen.InvokeNative) then
        if not avisados[nome] then avisados[nome] = true; print(('loja-roupas: native "%s" DESCONHECIDA, parte desligada'):format(nome)) end
        return nil
    end
    return Citizen.InvokeNative(h, ...)
end

local function aplicarNoPed(ped, r)
    if not ped or not r then return end
    for _, it in ipairs(r.roupas or {}) do nativa('aplicarRoupa', ped, it.slot, it.drawable, it.texture) end
    for _, it in ipairs(r.acessorios or {}) do nativa('aplicarAcessorio', ped, it.slot, it.drawable, it.texture) end
end

local function pedDoServerId(sid)
    if sid == GetPlayerServerId(PlayerId()) then return PlayerPedId() end
    for _, pl in ipairs(GetActivePlayers()) do
        if GetPlayerServerId(pl) == sid then return GetPlayerPed(pl) end
    end
end

-- blips: API de blips do cliente (AddBlipForCoord..., docs/scripts-nui.md). No jogo, enquanto o Lua de
-- cliente não roda lá, o servidor manda o mesmo blip pelo evento __lv:blip (server/roupas.lua).
CreateThread(function()
    if not AddBlipForCoord then
        print('loja-roupas: sem AddBlipForCoord neste cliente, sem blip')
        return
    end
    for _, l in ipairs(Config.lojasRoupa) do
        local b = AddBlipForCoord(l.x, l.y, l.z)
        if Config.roupaBlip.icone then SetBlipSprite(b, Config.roupaBlip.icone) end
        if Config.roupaBlip.cor then SetBlipColour(b, Config.roupaBlip.cor) end
        SetBlipAsShortRange(b, true)
        BeginTextCommandSetBlipName('STRING')
        AddTextComponentString(l.nome)
        EndTextCommandSetBlipName(b)
    end
end)

local function tecla(t)
    if t == 'e' then
        if menu then return end
        local c = GetEntityCoords(PlayerPedId())
        local i = Roupas.lojaPerto(c.x, c.y, c.z)
        if i then TriggerServerEvent('base6m:roupas:abrir', i) end
        return
    end
    if not menu then return end
    local acao = Roupas.menuTecla(menu, t)
    if acao == 'mudou' then aplicarNoPed(PlayerPedId(), menu.roupa)
    elseif acao == 'comprar' then TriggerServerEvent('base6m:roupas:comprar', menu.roupa)
    elseif acao == 'cancelar' then menu = nil; TriggerServerEvent('base6m:roupas:fechar') end
end

-- teclas: comandos sempre (F8/chat: "roupas_e", "roupas_cima"...) e ligação a teclas se a API tiver
local mapa = { e = 'E', cima = 'UP', baixo = 'DOWN', esq = 'LEFT', dir = 'RIGHT', menos = 'PAGEDOWN', mais = 'PAGEUP', enter = 'RETURN', esc = 'ESCAPE' }
for t, k in pairs(mapa) do
    RegisterCommand('roupas_' .. t, function() tecla(t) end)
    if RegisterKeyMapping then RegisterKeyMapping('roupas_' .. t, 'Loja de roupas: ' .. t, 'keyboard', k) end
end
RegisterCommand('roupas', function() tecla('e') end)

-- ===== tela dentro do jogo (docs/scripts-nui.md) =====
local TEM_UI = SetUi ~= nil
local function desenharMenu()
    if not TEM_UI then return end
    if not menu then RemoveUi('roupas'); SetNuiFocus(false, false); return end
    local l = Config.lojasRoupa[lojaMenu]
    local tela = { tipo = 'coluna', posicao = 'esquerda', x = 60, largura = 520, padding = 22, espaco = 8,
        fundo = '#100c1ee6', raio = 10, esc = 'roupas_esc',
        { tipo = 'texto', texto = (l and l.nome or 'Loja de roupas'):upper(), fonte = 'titulo', tamanho = 32, cor = '#ff5fa2' } }
    for n, pt in ipairs(Config.roupaPartes) do
        local it = Roupas.pegar(menu.roupa, pt.tipo, pt.slot)
        tela[#tela + 1] = { tipo = 'linha', espaco = 6,
            { tipo = 'texto', largura = 230, texto = ('%s  %s  $%d'):format(pt.nome, it and ('%d/%d'):format(it.drawable, it.texture) or 'padrão', pt.preco) },
            { tipo = 'botao', texto = '<', acao = 'roupas_tecla', dados = { linha = n, tecla = 'esq' } },
            { tipo = 'botao', texto = '>', acao = 'roupas_tecla', dados = { linha = n, tecla = 'dir' } },
            { tipo = 'botao', texto = 'cor -', acao = 'roupas_tecla', dados = { linha = n, tecla = 'menos' } },
            { tipo = 'botao', texto = 'cor +', acao = 'roupas_tecla', dados = { linha = n, tecla = 'mais' } } }
    end
    tela[#tela + 1] = { tipo = 'linha', espaco = 10,
        { tipo = 'botao', texto = ('Comprar ($%d)'):format(Roupas.preco(menu.atual, menu.roupa)), acao = 'roupas_tecla', dados = { linha = #Config.roupaPartes + 1, tecla = 'enter' } },
        { tipo = 'botao', texto = 'Sair', acao = 'roupas_esc' } }
    SetUi('roupas', tela)
    SetNuiFocus(true, true)
end
if TEM_UI then
    RegisterNuiCallback('roupas_tecla', function(d)
        if not menu or type(d.dados) ~= 'table' then return end
        menu.linha = d.dados.linha
        tecla(d.dados.tecla)
        desenharMenu()
    end)
    RegisterNuiCallback('roupas_esc', function() tecla('esc'); desenharMenu() end)
end

RegisterNetEvent('base6m:roupas:menu', function(i, atual)
    lojaMenu, menu = i, Roupas.menuNovo(atual)
    desenharMenu()
end)
RegisterNetEvent('base6m:roupas:fechou', function() menu = nil; desenharMenu() end)
RegisterNetEvent('base6m:roupas:aplicar', function(sid, r)
    roupaDe[sid] = r
    aplicarNoPed(pedDoServerId(sid), r)
end)

-- desenho: aviso perto da loja e o menu (com SetUi o menu já é a tela acima; aqui só o aviso)
local avisoNaTela = false
CreateThread(function()
    while true do
        Wait(TEM_UI and 250 or 0)
        local c = GetEntityCoords(PlayerPedId())
        if TEM_UI then
            local perto = c and not menu and Roupas.lojaPerto(c.x, c.y, c.z) ~= nil
            if perto ~= avisoNaTela then
                avisoNaTela = perto
                if perto then SetUi('roupas_aviso', { tipo = 'coluna', posicao = 'baixo', y = -120, padding = 12, fundo = '#100c1ecc', raio = 8,
                    { tipo = 'texto', texto = 'Aperte [E] para abrir a loja de roupas', tamanho = 22 } })
                else RemoveUi('roupas_aviso') end
            end
            if menu and c and not Roupas.lojaPerto(c.x, c.y, c.z, 2.0) then menu = nil; TriggerServerEvent('base6m:roupas:fechar'); desenharMenu() end
            goto continua
        end
        if menu then
            local l = Config.lojasRoupa[lojaMenu]
            DrawText2D(0.05, 0.25, l and l.nome or 'Loja de roupas', 0.6, 255, 95, 162, 255)
            for n, linha in ipairs(Roupas.menuLinhas(menu)) do
                DrawText2D(0.05, 0.25 + n * 0.035, linha, 0.45, 255, 255, 255, 255)
            end
            if not Roupas.lojaPerto(c.x, c.y, c.z, 2.0) then menu = nil; TriggerServerEvent('base6m:roupas:fechar') end
        elseif c and Roupas.lojaPerto(c.x, c.y, c.z) then
            DrawText2D(0.5, 0.85, 'Aperte [E] para abrir a loja de roupas', 0.5, 255, 255, 255, 255)
        end
        ::continua::
    end
end)
