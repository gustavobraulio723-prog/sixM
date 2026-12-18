-- Fome, sede e o HUD. O servidor manda em tudo: vida e colete vêm do combate do servidor,
-- fome/sede caem aqui e o HUD de cada jogador recebe 'rp:hud' só quando algo muda.
Status = {}
local ultimo = {}     -- [src] = texto do último HUD mandado
local proximaQueda = 0

function Status.hud(src)
    local p = Core.personagem(src)
    if not p then return nil end
    local ped = GetPlayerPed(src)
    local carteira, banco = Core.dinheiro(src)
    local max = GetEntityMaxHealth(ped)
    return {
        vida = GetEntityHealth(ped), vidaMax = (max and max > 0) and max or 200,
        colete = GetPedArmour(ped),
        fome = p.fome or 100, sede = p.sede or 100,
        carteira = carteira, banco = banco,
        falando = IsPlayerTalking(src) and true or false,
        hora = os.date('%H:%M'),
        id = src, personagem = p.id,
    }
end

-- a vida que o jogo do jogador mostra (0..200), para salvar no personagem
RegisterNetEvent('rp:vidaJogo', function(v)
    local src = source
    local p = Core.personagem(src)
    v = tonumber(v)
    if p and v and v >= 0 and v <= 200 then
        p.vida = math.floor(v)
        DB.marcar('personagens')
    end
end)

function Status.mandar(src, forcar)
    local h = Status.hud(src)
    if not h then return end
    local txt = json.encode(h)
    if forcar or ultimo[src] ~= txt then
        ultimo[src] = txt
        TriggerClientEvent('rp:hud', src, h)
    end
end

-- uma queda de fome/sede para todo mundo jogando
function Status.cair()
    for src in pairs(Core.online) do
        local p = Core.personagem(src)
        if p then
            local novo, dano = Regras.cairStatus(p, Config.status)
            p.fome, p.sede = novo.fome, novo.sede
            DB.marcar('personagens')
            if dano and not IsEntityDead(GetPlayerPed(src)) then
                -- multiSIX: a vida do jogo e a verdade; o dano entra no personagem do jogador (o HUD le de la)
                TriggerClientEvent('rp:vidaMudar', src, Config.status.danoZerado)
                Core.notificar(src, 'aviso', p.fome == 0 and 'Você está com muita fome.' or 'Você está com muita sede.')
            end
        end
    end
end

function Status.consumir(src, efeito)
    local p = Core.personagem(src)
    if not p then return end
    local novo = Regras.consumir(p, efeito)
    p.fome, p.sede = novo.fome, novo.sede
    DB.marcar('personagens')
    if efeito.vida then
        TriggerClientEvent('rp:vidaMudar', src, -efeito.vida) -- cura no jogo (negativo = cura)
    end
    Status.mandar(src)
end

AddEventHandler('rp:personagemEntrou', function(src) Status.mandar(src, true) end)
AddEventHandler('playerDropped', function() ultimo[source] = nil end)

CreateThread(function()
    proximaQueda = GetGameTimer() + Config.status.intervaloSegundos * 1000
    while true do
        Wait(500)
        if GetGameTimer() >= proximaQueda then
            proximaQueda = GetGameTimer() + Config.status.intervaloSegundos * 1000
            Status.cair()
        end
        for src in pairs(Core.online) do Status.mandar(src) end
    end
end)
