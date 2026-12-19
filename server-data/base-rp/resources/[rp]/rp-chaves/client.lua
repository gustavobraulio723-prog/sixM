-- rp-chaves (cliente): L tranca/destranca o carro em que você está ou o mais perto (até 6 m);
-- /chave tira o "Clone Key" do carro; /motor liga/desliga (motorista); /consertar conserta.
-- Por enquanto qualquer jogador pode usar em qualquer carro (teste). Dono do carro e chave por jogador vêm
-- depois, com a garagem (o servidor decide quem tem a chave de qual carro).
-- Tranca: o jogo usa 1 = destrancado; 2 = trancado vem do GTA V e AINDA NÃO FOI MEDIDO neste jogo
-- (a notificação mostra o número lido depois, para conferir).

local RAIO = 6.0
local tem = SixmGetVehicle ~= nil

local function avisa(chave, ...) ShowNotification(T(chave, ...)) end

-- liga a leitura (a primeira chamada só começa a ler; os dados chegam em ~0,5 s)
local function carro()
    local c = SixmGetVehicle()
    if c then return c, 'current' end
    local p = SixmGetNearbyVehicle(RAIO)
    if p then return p, 'nearby' end
    return nil
end

local function esperaLeitura()
    for _ = 1, 8 do
        local c, alvo = carro()
        if c then return c, alvo end
        Wait(100)
    end
    return nil
end

local function pedir(ok, motivo)
    if not ok then avisa('failed', tostring(motivo)) end
    return ok
end

RegisterCommand('trancar', function()
    if not tem then return avisa('no_client') end
    CreateThread(function()
        local c, alvo = esperaLeitura()
        if not c then return avisa('no_car') end
        local trancar = (c.lockStatus or 1) <= 1
        if not pedir(SixmSetVehicleDoorsLocked(alvo, trancar and 2 or 1)) then return end
        Wait(300)
        local depois = (alvo == 'current' and SixmGetVehicle() or SixmGetNearbyVehicle(RAIO))
        avisa(trancar and 'locked' or 'unlocked')
        print(('rp-chaves: tranca %s -> pedido %d, lido %s'):format(tostring(c.lockStatus), trancar and 2 or 1, tostring(depois and depois.lockStatus)))
    end)
end, false)
RegisterKeyMapping('trancar', T('key_lock'), 'keyboard', 'L')

RegisterCommand('chave', function()
    if not tem then return avisa('no_client') end
    CreateThread(function()
        local c, alvo = esperaLeitura()
        if not c then return avisa('no_car') end
        if pedir(SixmUnlockVehicleKeys(alvo)) then avisa('keys_ok') end
    end)
end, false)

local desligado = false
RegisterCommand('motor', function()
    if not tem then return avisa('no_client') end
    CreateThread(function()
        local c = esperaLeitura()
        local atual = SixmGetVehicle()
        if not atual then return avisa('no_car') end
        if not atual.driver then return avisa('not_driver') end
        if atual.engineOn and not desligado then
            if pedir(SixmSetVehicleEngine(false)) then desligado = true avisa('engine_off') end
        else
            if pedir(SixmSetVehicleEngine(true)) then desligado = false avisa('engine_on') end
        end
    end)
end, false)
RegisterKeyMapping('motor', T('key_engine'), 'keyboard', 'Y')

RegisterCommand('consertar', function()
    if not tem then return avisa('no_client') end
    CreateThread(function()
        local c, alvo = esperaLeitura()
        if not c then return avisa('no_car') end
        if pedir(SixmRepairVehicle(alvo)) then avisa('repaired') end
    end)
end, false)
