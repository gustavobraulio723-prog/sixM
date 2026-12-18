-- Comandos de staff. Só para admin: nomes em "admins" do server.json (ou ACE rp.admin) ou personagem no grupo admin.
-- Os nomes /kick /ban /unban /whitelist /setgroup são do próprio servidor multiSIX (continuam funcionando);
-- os desta base têm nomes em português para não brigar com eles.
-- (/banir /desbanir /banidos /aprovar /reprovar /pendentes ficam em server/conexao.lua)
local function staff(src)
    if Core.ehAdmin(src) then return true end
    Core.notificar(src, 'erro', 'You do not have permission.')
end
local function noJogo(src)
    if src == 0 then print('use dentro do jogo') return false end
    return true
end
local function quem(src) return src == 0 and 'console' or GetPlayerName(src) end
local function log(src, texto) print(('rp-base admin: %s %s'):format(quem(src), texto)) end

RegisterCommand('expulsar', function(src, args, raw)
    if not staff(src) then return end
    local alvo = Core.alvo(args[1])
    if not alvo then return Core.notificar(src, 'erro', 'Usage: /expulsar id reason') end
    local motivo = raw:match('^%S+%s+%S+%s+(.+)$') or 'Kicked by an admin.'
    log(src, ('expulsou %s: %s'):format(GetPlayerName(alvo), motivo))
    DropPlayer(alvo, motivo)
    Core.notificar(src, 'sucesso', 'Player kicked.')
end)

RegisterCommand('daritem', function(src, args)
    if not staff(src) then return end
    local alvo = Core.alvo(args[1])
    if not alvo or not Config.itens[args[2] or ''] then
        local l = {}
        for k in pairs(Config.itens) do l[#l + 1] = k end
        table.sort(l)
        return Core.notificar(src, 'erro', 'Usage: /daritem id item amount (' .. table.concat(l, ', ') .. ')')
    end
    local ok, err = Core.darItem(alvo, args[2], tonumber(args[3]) or 1)
    if not ok then return Core.notificar(src, 'erro', err or 'Could not do that.') end
    log(src, ('deu %s x%s para %s'):format(args[2], args[3] or '1', GetPlayerName(alvo)))
    Core.notificar(src, 'sucesso', 'Item given.')
    Core.notificar(alvo, 'sucesso', ('You received %dx %s.'):format(tonumber(args[3]) or 1, Config.itens[args[2]].nome))
    Inventario.mandar(alvo)
end)

RegisterCommand('dardinheiro', function(src, args)
    if not staff(src) then return end
    local alvo, v = Core.alvo(args[1]), tonumber(args[2])
    if not alvo or not v or not Core.personagemId(alvo) or not Core.darDinheiro(alvo, v, args[3]) then
        return Core.notificar(src, 'erro', 'Usage: /dardinheiro id amount [banco]')
    end
    local c, b = Core.dinheiro(alvo)
    log(src, ('deu %d (%s) para %s'):format(math.floor(v), args[3] == 'banco' and 'banco' or 'carteira', GetPlayerName(alvo)))
    Core.notificar(src, 'sucesso', ('Now: wallet %s, bank %s.'):format(Regras.dinheiro(c), Regras.dinheiro(b)))
end)

RegisterCommand('grupo', function(src, args)
    if not staff(src) then return end
    local alvo = Core.alvo(args[1])
    local pid = alvo and Core.personagemId(alvo)
    if not pid or not Config.grupos[args[2] or ''] then
        local l = {}
        for k in pairs(Config.grupos) do l[#l + 1] = k end
        table.sort(l)
        return Core.notificar(src, 'erro', 'Usage: /grupo id group [tirar] (' .. table.concat(l, ', ') .. ')')
    end
    local ligar = args[3] ~= 'tirar'
    Core.setGrupo(pid, args[2], ligar)
    log(src, ('%s grupo %s de %s'):format(ligar and 'pôs' or 'tirou', args[2], GetPlayerName(alvo)))
    Core.notificar(src, 'sucesso', 'Group changed.')
    Core.notificar(alvo, 'info', (ligar and 'You joined: %s' or 'You left: %s'):format(Config.grupos[args[2]].nome))
end)

RegisterCommand('tp', function(src, args)
    if not staff(src) or not noJogo(src) then return end
    local x, y, z = tonumber(args[1]), tonumber(args[2]), tonumber(args[3])
    if x and y and z then
        SetEntityCoords(GetPlayerPed(src), x, y, z)
        return Core.notificar(src, 'sucesso', ('Teleported to %.1f %.1f %.1f'):format(x, y, z))
    end
    local alvo = Core.alvo(args[1])
    if not alvo then return Core.notificar(src, 'erro', 'Usage: /tp x y z  or  /tp id') end
    local c = GetEntityCoords(GetPlayerPed(alvo))
    SetEntityCoords(GetPlayerPed(src), c.x, c.y, c.z)
    Core.notificar(src, 'sucesso', 'Teleported to ' .. GetPlayerName(alvo) .. '.')
end)

RegisterCommand('tpaqui', function(src, args)
    if not staff(src) or not noJogo(src) then return end
    local alvo = Core.alvo(args[1])
    if not alvo then return Core.notificar(src, 'erro', 'Usage: /tpaqui id') end
    local c = GetEntityCoords(GetPlayerPed(src))
    SetEntityCoords(GetPlayerPed(alvo), c.x, c.y, c.z)
    Core.notificar(src, 'sucesso', 'Player brought.')
end)

-- tpm e noclip: o script ainda não consegue ler o marcador do mapa nem voar. Existem como ferramenta
-- de desenvolvedor do próprio cliente (dev = 1 no sixm.ini; console F8: "tpm" e "noclip").
local DEV = 'Not available from the server yet. On your PC: set dev = 1 in sixm.ini and use the console (F8): %s'
RegisterCommand('tpm', function(src)
    if not staff(src) or not noJogo(src) then return end
    Core.notificar(src, 'aviso', DEV:format('tpm'))
end)
RegisterCommand('noclip', function(src)
    if not staff(src) or not noJogo(src) then return end
    Core.notificar(src, 'aviso', DEV:format('noclip'))
end)

RegisterCommand('car', function(src, args)
    if not staff(src) or not noJogo(src) then return end
    local modelo = args[1] or Config.carroPadrao
    if not modelo then return Core.notificar(src, 'erro', 'Usage: /car model') end
    local ped = GetPlayerPed(src)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 4.0
    local ok, veh = pcall(CreateVehicle, modelo, pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
    if not ok then return Core.notificar(src, 'erro', 'Could not create: ' .. tostring(veh)) end
    log(src, ('criou veículo %s (#%d)'):format(modelo, veh))
    Core.notificar(src, 'sucesso', ('Vehicle %s created.'):format(modelo))
end)

RegisterCommand('dv', function(src)
    if not staff(src) or not noJogo(src) then return end
    local c = GetEntityCoords(GetPlayerPed(src))
    local melhor, dist = nil, 6.0
    for _, v in ipairs(GetAllVehicles()) do
        local d = #(GetEntityCoords(v) - c)
        if d < dist then melhor, dist = v, d end
    end
    if not melhor then return Core.notificar(src, 'erro', 'No vehicle nearby.') end
    DeleteEntity(melhor)
    Core.notificar(src, 'sucesso', 'Vehicle deleted.')
end)

local function vidaCheia(alvo)
    local ped = GetPlayerPed(alvo)
    local max = GetEntityMaxHealth(ped)
    SetEntityHealth(ped, max and max > 0 and max or 200)
    TriggerClientEvent('rp:vidaMudar', alvo, -200) -- multiSIX: cura no personagem do jogo
end

RegisterCommand('curar', function(src, args)
    if not staff(src) then return end
    local alvo = args[1] and Core.alvo(args[1]) or (src ~= 0 and src or nil)
    if not alvo then return Core.notificar(src, 'erro', 'Usage: /curar [id]') end
    if IsEntityDead(GetPlayerPed(alvo)) then return Core.notificar(src, 'erro', 'They are dead: use /reviver.') end
    vidaCheia(alvo)
    local p = Core.personagem(alvo)
    if p then p.fome, p.sede = 100, 100; DB.marcar('personagens') end
    Status.mandar(alvo)
    Core.notificar(src, 'sucesso', 'Healed.')
end)

-- /reviver [id]: o servidor do multiSIX renasce sozinho quem morre (respawnSeconds do server.json).
-- Vivo: enche a vida. Morto: avisa que ele volta sozinho em alguns segundos.
RegisterCommand('reviver', function(src, args)
    if not staff(src) then return end
    local alvo = args[1] and Core.alvo(args[1]) or (src ~= 0 and src or nil)
    if not alvo then return Core.notificar(src, 'erro', 'Usage: /reviver [id]') end
    if not IsEntityDead(GetPlayerPed(alvo)) then
        vidaCheia(alvo)
        return Core.notificar(src, 'sucesso', 'Full health.')
    end
    Core.notificar(src, 'aviso', 'They are dead: the server respawns them by itself in a few seconds (respawnSeconds).')
end)

RegisterCommand('anunciar', function(src, args, raw)
    if not staff(src) then return end
    local texto = raw:match('^%S+%s+(.+)$')
    if not texto then return Core.notificar(src, 'erro', 'Usage: /anunciar text') end
    log(src, 'anunciou: ' .. texto)
    TriggerClientEvent('rp:anuncio', -1, { texto = texto, por = src == 0 and 'Server' or Core.nomeRP(src) })
end)

RegisterCommand('coords', function(src)
    if not staff(src) or not noJogo(src) then return end
    local ped = GetPlayerPed(src)
    local c = GetEntityCoords(ped)
    local txt = ('x = %.2f, y = %.2f, z = %.2f, heading = %.1f'):format(c.x, c.y, c.z, GetEntityHeading(ped))
    print('rp-base coords de ' .. GetPlayerName(src) .. ': ' .. txt)
    TriggerClientEvent('chat:addMessage', src, { args = { 'coords', txt } })
end)

RegisterCommand('salvarbase', function(src)
    if not staff(src) then return end
    for s in pairs(Core.online) do Personagens.guardarPosicao(s) end
    DB.salvar()
    Core.notificar(src, 'sucesso', 'Data saved.')
end)
