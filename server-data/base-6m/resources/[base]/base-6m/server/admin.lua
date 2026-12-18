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
        return Base.aviso(src, 'tp_done', ('%.1f'):format(x), ('%.1f'):format(y), ('%.1f'):format(z or 0.0))
    end
    local alvo = alvoDe(args[1]) -- /tp idDoJogador (vai até ele)
    if not alvo then return Base.aviso(src, 'usage_tp') end
    local c = GetEntityCoords(GetPlayerPed(alvo))
    SetEntityCoords(GetPlayerPed(src), c.x, c.y, c.z)
end, true)

RegisterCommand('car', function(src, args)
    if src == 0 or not args[1] then return Base.aviso(src, 'usage_car') end
    local ped = GetPlayerPed(src)
    local pos = GetEntityCoords(ped) + GetEntityForwardVector(ped) * 5.0
    local veh = CreateVehicle(args[1], pos.x, pos.y, pos.z, GetEntityHeading(ped), true, false)
    if args[2] == 'guardar' then Base.darVeiculo(src, args[1]) end
    Base.aviso(src, 'car_created', args[1], veh)
end, true)

-- /money idDoJogador valor [banco]   (negativo tira)
RegisterCommand('money', function(src, args)
    local alvo, v = alvoDe(args[1]), tonumber(args[2])
    if not alvo or not v or not Base.darDinheiro(alvo, v, args[3]) then return Base.aviso(src, 'usage_money') end
    local p = Base.personagem(alvo)
    Base.aviso(src, 'money_now', p.id, p.carteira, p.banco)
end, true)

-- /group idDoJogador grupo
RegisterCommand('group', function(src, args)
    local alvo = alvoDe(args[1])
    if not alvo or not Base.setGrupo(alvo, args[2]) then
        local g = {}; for k in pairs(Config.grupos) do g[#g + 1] = k end
        return Base.aviso(src, 'usage_group', table.concat(g, ', '))
    end
    Base.aviso(src, 'group_changed'); Base.aviso(alvo, 'job_now', Base.nomeGrupo(alvo, args[2]))
end, true)

RegisterCommand('kick', function(src, args, raw)
    local alvo = alvoDe(args[1]); if not alvo then return Base.aviso(src, 'usage_kick') end
    DropPlayer(alvo, raw:match('^%S+%s+%S+%s+(.*)$') or TP(alvo, 'kicked_default'))
end, true)

RegisterCommand('item', function(src, args) -- /item idDoJogador item qtd
    local alvo = alvoDe(args[1])
    if not alvo or not Base.darItem(alvo, args[2], tonumber(args[3]) or 1) then return Base.aviso(src, 'usage_item') end
    Base.aviso(src, 'item_given')
end, true)

RegisterCommand('salvar', function(src) DB.salvarTudo(); Base.aviso(src, 'saved') end, true)
print(('carregado: %d grupos, %d itens, spawn %s'):format((function() local n = 0; for _ in pairs(Config.grupos) do n = n + 1 end; return n end)(), (function() local n = 0; for _ in pairs(Config.itens) do n = n + 1 end; return n end)(), Config.spawn and 'definido' or 'NÃO definido (veja config.lua)'))
