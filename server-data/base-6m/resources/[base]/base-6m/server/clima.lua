-- Hora e clima iguais para todos (como no FiveM). O cliente do jogo aplica com clima = 1 no sixm.ini
-- (multiplayer/crates/client/src/clima.rs). Eventos:
--   __lv:clock   [hora, minuto, segundo, ms_por_minuto]  (0 = hora parada; 5000 = velocidade normal do jogo)
--   __lv:weather ["NOME" ou "0xHASH", segundos_de_transicao]  ("off" devolve o clima ao jogo)
-- Os nomes de clima deste jogo NÃO são conhecidos ainda: o cliente loga a tabela do jogo (hashes).
local estado = {
    minutos = (Config.hora and Config.hora.inicio or 12) * 60,
    msPorMin = Config.hora and Config.hora.msPorMinuto or 5000,
    desde = GetGameTimer(),
    clima = Config.clima and Config.clima.inicial or nil,
}

local function agora()
    local m = estado.minutos
    if estado.msPorMin > 0 then m = m + (GetGameTimer() - estado.desde) / estado.msPorMin end
    return m % 1440
end

local function mandarHora(alvo)
    local m = agora()
    local total = math.floor(m * 60)
    TriggerClientEvent('__lv:clock', alvo, math.floor(total / 3600), math.floor(total / 60) % 60, total % 60, estado.msPorMin)
end

local function mandarClima(alvo, transicao)
    TriggerClientEvent('__lv:weather', alvo, estado.clima or 'off', transicao or 0)
end

AddEventHandler('base6m:nasceu', function(src)
    mandarHora(src)
    mandarClima(src)
end)

-- reenvia a cada 30 s (quem entrou agora e correção de deriva)
Citizen.CreateThread(function()
    while true do
        Wait(30000)
        mandarHora(-1)
    end
end)

-- /hora 12 30 [parada]
RegisterCommand('hora', function(src, args)
    local h, m = tonumber(args[1]), tonumber(args[2] or 0)
    if not h or not m or h < 0 or h > 23 or m < 0 or m > 59 then return Base.avisar(src, 'Uso: /hora 0-23 [0-59] [parada]') end
    estado.minutos, estado.desde = h * 60 + m, GetGameTimer()
    estado.msPorMin = args[3] == 'parada' and 0 or (Config.hora and Config.hora.msPorMinuto or 5000)
    mandarHora(-1)
    Base.avisar(src, ('Hora: %02d:%02d%s'):format(h, m, estado.msPorMin == 0 and ' (parada)' or ''))
end, true)

-- /clima NOME [segundos]   /clima off
RegisterCommand('clima', function(src, args)
    local nome = args[1]
    if not nome or not nome:match('^[%w_]+$') then return Base.avisar(src, 'Uso: /clima NOME|0xHASH [segundos]  ou  /clima off') end
    estado.clima = (nome:lower() ~= 'off') and nome or nil
    mandarClima(-1, tonumber(args[2]) or 0)
    Base.avisar(src, 'Clima: ' .. (estado.clima or 'do jogo'))
end, true)

ClimaServidor = { agora = agora, estado = estado } -- para testes
