-- Admin: comandos com restricted=true só funcionam para a lista "admins" do server.json (e o console).
-- Ligação: agente/admin pode trocar a checagem de permissão no motor; estes comandos não mudam.
local function alvoDe(arg)
    local id = tonumber(arg); if not id then return nil end
    if GetPlayerName(id) then return id end
end

RegisterCommand('tp', function(src, args)
    local x, y, z = tonumber(args[1]), tonumber(args[2]), tonumber(args[3])
    if src == 0 then return print('use no jogo') end
    if x and y then
        SetEntityCoords(GetPlayerPed(src), x, y, z or 0.0)
        return Base.avisar(src, ('Teleportado para %.1f %.1f %.1f'):format(x, y, z or 0.0))
    end
    local alvo = alvoDe(args[1]) -- /tp idDoJogador (vai até ele)
    if not alvo then return Base.avisar(src, 'Uso: /tp x y z  ou  /tp idDoJogador') end
    local c = GetEntityCoords(GetPlayerPed(alvo))
    SetEntityCoords(GetPlayerPed(src), c.x, c.y, c.z)
end, true)

RegisterCommand('car', function(src, args)
    if src == 0 or not args[1] then return Base.avisar(src, 'Uso: /car modelo [guardar]') end
    local ped = GetPlayerPed(src)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 5.0
    local veh = CreateVehicle(args[1], pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
    if args[2] == 'guardar' then Base.darVeiculo(src, args[1]) end
    Base.avisar(src, ('Veículo %s criado (#%d).'):format(args[1], veh))
end, true)

-- /money idDoJogador valor [banco]   (negativo tira)
RegisterCommand('money', function(src, args)
    local alvo, v = alvoDe(args[1]), tonumber(args[2])
    if not alvo or not v or not Base.darDinheiro(alvo, v, args[3]) then return Base.avisar(src, 'Uso: /money idDoJogador valor [banco]') end
    local p = Base.personagem(alvo)
    Base.avisar(src, ('#%d agora tem carteira $%d banco $%d'):format(p.id, p.carteira, p.banco))
end, true)

-- /group idDoJogador grupo
RegisterCommand('group', function(src, args)
    local alvo = alvoDe(args[1])
    if not alvo or not Base.setGrupo(alvo, args[2]) then
        local g = {}; for k in pairs(Config.grupos) do g[#g + 1] = k end
        return Base.avisar(src, 'Uso: /group idDoJogador grupo (' .. table.concat(g, ', ') .. ')')
    end
    Base.avisar(src, 'Grupo alterado.'); Base.avisar(alvo, 'Seu emprego agora: ' .. Config.grupos[args[2]].nome)
end, true)

RegisterCommand('kick', function(src, args, raw)
    local alvo = alvoDe(args[1]); if not alvo then return Base.avisar(src, 'Uso: /kick idDoJogador [motivo]') end
    DropPlayer(alvo, raw:match('^%S+%s+%S+%s+(.*)$') or 'Expulso por um admin')
end, true)

RegisterCommand('item', function(src, args) -- /item idDoJogador item qtd
    local alvo = alvoDe(args[1])
    if not alvo or not Base.darItem(alvo, args[2], tonumber(args[3]) or 1) then return Base.avisar(src, 'Uso: /item idDoJogador item qtd') end
    Base.avisar(src, 'Item dado.')
end, true)

RegisterCommand('salvar', function(src) DB.salvarTudo(); Base.avisar(src, 'Salvo.') end, true)
print(('carregado: %d grupos, %d itens, spawn %s'):format((function() local n = 0; for _ in pairs(Config.grupos) do n = n + 1 end; return n end)(), (function() local n = 0; for _ in pairs(Config.itens) do n = n + 1 end; return n end)(), Config.spawn and 'definido' or 'NÃO definido (veja config.lua)'))
