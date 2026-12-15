-- Loja de roupas (cliente). Escrito contra a API de cliente que existe hoje (docs/SCRIPTS.md §5:
-- DrawText2D, RegisterCommand, TriggerServerEvent, GetEntityCoords) e usa o que a nova API de scripts
-- dentro do jogo trouxer (RegisterKeyMapping, Citizen.InvokeNative) só se existir.
-- Natives do jogo (blip, aplicar roupa): só com valor em Config.roupaNatives; nil = parte desligada.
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

-- blips (só com a native medida)
CreateThread(function()
    for _, l in ipairs(Config.lojasRoupa) do
        local b = nativa('criarBlip', l.x, l.y, l.z)
        if b and Config.roupaBlip.icone then nativa('iconeBlip', b, Config.roupaBlip.icone) end
        if b then nativa('nomeBlip', b, l.nome) end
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

RegisterNetEvent('base6m:roupas:menu', function(i, atual)
    lojaMenu, menu = i, Roupas.menuNovo(atual)
end)
RegisterNetEvent('base6m:roupas:fechou', function() menu = nil end)
RegisterNetEvent('base6m:roupas:aplicar', function(sid, r)
    roupaDe[sid] = r
    aplicarNoPed(pedDoServerId(sid), r)
end)

-- desenho: aviso perto da loja e o menu
CreateThread(function()
    while true do
        Wait(0)
        local c = GetEntityCoords(PlayerPedId())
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
    end
end)
