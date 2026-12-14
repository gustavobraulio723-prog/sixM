-- server_script: só roda no servidor
local carros = {}  -- [jogador] = { entidade, ... }
local props = {}

local function avisar(alvo, texto)
    TriggerClientEvent('chat:addMessage', alvo, { color = { 255, 79, 216 }, args = { 'Servidor', texto } })
end

local function frenteDo(jogador, metros)
    local ped = GetPlayerPed(jogador)
    return GetEntityCoords(ped) + GetEntityForwardVector(ped) * metros, GetEntityHeading(ped)
end

-- /car [modelo] — cria um veículo na sua frente (igual ao /car dos servidores de FiveM)
RegisterCommand('car', function(source, args)
    if source == 0 then return print('use /car dentro do jogo') end
    local modelo = args[1] or Config.carroPadrao
    carros[source] = carros[source] or {}
    if #carros[source] >= Config.maxCarrosPorJogador then
        local velho = table.remove(carros[source], 1)
        DeleteEntity(velho)
    end
    local pos, heading = frenteDo(source, 5.0)
    local veh = CreateVehicle(modelo, pos.x, pos.y, pos.z, heading, true, false)
    table.insert(carros[source], veh)
    avisar(source, ('Veículo %s criado (#%d).'):format(modelo, veh))
end)

-- /dv — apaga o último veículo que você criou
RegisterCommand('dv', function(source)
    local lista = carros[source]
    if not lista or #lista == 0 then return avisar(source, 'Você não tem veículo para apagar.') end
    DeleteEntity(table.remove(lista))
    avisar(source, 'Veículo apagado.')
end)

-- /prop [modelo] — coloca um prop (objeto) na sua frente
RegisterCommand('prop', function(source, args)
    local modelo = args[1] or 'prop_beach_parasol_01'
    props[source] = props[source] or {}
    if #props[source] >= Config.maxPropsPorJogador then return avisar(source, 'Limite de props atingido. Use /limparprops.') end
    local pos, heading = frenteDo(source, 3.0)
    local obj = CreateObject(modelo, pos.x, pos.y, pos.z, true, false, false)
    SetEntityHeading(obj, heading)
    table.insert(props[source], obj)
    avisar(source, ('Prop %s colocado (#%d).'):format(modelo, obj))
end)

RegisterCommand('limparprops', function(source)
    for _, obj in ipairs(props[source] or {}) do DeleteEntity(obj) end
    props[source] = {}
    avisar(source, 'Seus props foram removidos.')
end)

-- /tp x y z — teleporta
RegisterCommand('tp', function(source, args)
    local x, y, z = tonumber(args[1]), tonumber(args[2]), tonumber(args[3] or 10)
    if not x or not y then return avisar(source, 'Uso: /tp x y [z]') end
    SetEntityCoords(GetPlayerPed(source), x, y, z)
    avisar(source, ('Teleportado para %.0f, %.0f, %.0f'):format(x, y, z))
end)

-- /pos — mostra sua posição (útil para montar mapas)
RegisterCommand('pos', function(source)
    local p = GetEntityCoords(GetPlayerPed(source))
    avisar(source, ('x = %.2f, y = %.2f, z = %.2f, heading = %.1f'):format(p.x, p.y, p.z, GetEntityHeading(GetPlayerPed(source))))
end)

-- /players — lista quem está online
RegisterCommand('players', function(source)
    local nomes = {}
    for _, id in ipairs(GetPlayers()) do
        nomes[#nomes + 1] = ('%s (#%s, %d ms)'):format(GetPlayerName(id), id, GetPlayerPing(id))
    end
    local texto = #nomes .. ' online: ' .. table.concat(nomes, ', ')
    if source == 0 then print(texto) else avisar(source, texto) end
end)

-- /anunciar <texto> — só admins (lista "admins" do server.json) ou o console
RegisterCommand('anunciar', function(source, args, raw)
    local texto = raw:sub(#'anunciar ' + 1)
    TriggerClientEvent('chat:addMessage', -1, { color = { 255, 210, 63 }, args = { 'ANÚNCIO', texto } })
    TriggerClientEvent('comandos:notificar', -1, texto)
end, true)

-- eventos do servidor
AddEventHandler('playerJoining', function()
    local src = source -- guarde o source numa local antes de qualquer Wait/SetTimeout
    local nome = GetPlayerName(src)
    print(nome .. ' entrou')
    SetTimeout(1500, function()
        avisar(src, ('Bem-vindo, %s! Comandos: /car, /dv, /prop, /tp, /pos, /players. Digite /ajuda no cliente.'):format(nome))
    end)
end)

AddEventHandler('playerDropped', function(motivo)
    print(('%s saiu (%s)'):format(GetPlayerName(source), motivo))
    for _, v in ipairs(carros[source] or {}) do DeleteEntity(v) end
    for _, o in ipairs(props[source] or {}) do DeleteEntity(o) end
    carros[source], props[source] = nil, nil
end)

-- filtro de chat: CancelEvent impede que a mensagem vá para todos
AddEventHandler('chatMessage', function(src, autor, texto)
    local baixo = texto:lower()
    for _, p in ipairs(Config.palavrasProibidas) do
        if baixo:find(p, 1, true) then
            CancelEvent()
            avisar(src, 'Mensagem bloqueada pelo filtro do servidor.')
            return
        end
    end
end)

-- evento que o cliente dispara (TriggerServerEvent) — precisa do RegisterNetEvent
RegisterNetEvent('comandos:pedirHora', function()
    local quem = source
    TriggerClientEvent('comandos:hora', quem, os.date('%H:%M:%S'))
end)

-- uma thread com Wait, igual ao Citizen.CreateThread do FiveM
Citizen.CreateThread(function()
    while true do
        Wait(10 * 60 * 1000)
        TriggerClientEvent('chat:addMessage', -1, { args = { 'Dica', 'Use /car para pegar um carro e /dv para apagar.' } })
    end
end)

print(('carregado — %d comandos'):format(8))
