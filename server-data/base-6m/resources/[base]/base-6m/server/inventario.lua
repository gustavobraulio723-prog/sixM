function Base.peso(p)
    local t = 0
    for item, q in pairs(p.inventario) do t = t + (Config.itens[item] and Config.itens[item].peso or 0) * q end
    return t
end
function Base.darItem(src, item, q)
    local p = Base.personagem(src); q = math.floor(tonumber(q) or 1)
    if not p or not Config.itens[item] or q == 0 then return false end
    local atual = p.inventario[item] or 0
    if atual + q < 0 then return false end
    if q > 0 and Base.peso(p) + Config.itens[item].peso * q > Config.pesoMaximo then return false end
    p.inventario[item] = atual + q > 0 and atual + q or nil
    DB.marcar('personagens'); return true
end

RegisterCommand('inv', function(src)
    local p = Base.personagem(src); if not p then return end
    local l = {}
    for item, q in pairs(p.inventario) do l[#l + 1] = ('%dx %s'):format(q, Base.nomeItem(src, item)) end
    Base.aviso(src, 'inventory', ('%.1f'):format(Base.peso(p)), ('%.0f'):format(Config.pesoMaximo), #l > 0 and table.concat(l, ', ') or TP(src, 'empty'))
end)
-- /usar item  (ligação: outros recursos escutam 'base6m:usouItem' para dar o efeito)
RegisterCommand('usar', function(src, args)
    if not Base.darItem(src, args[1], -1) then return Base.aviso(src, 'no_item') end
    Base.aviso(src, 'used_item', Base.nomeItem(src, args[1]))
    TriggerEvent('base6m:usouItem', src, args[1])
end)
-- /daritem idDoPersonagem item qtd
RegisterCommand('daritem', function(src, args)
    local alvoSrc = Base.porId(tonumber(args[1])); local item, q = args[2], math.floor(tonumber(args[3]) or 1)
    if not alvoSrc or q <= 0 or not Base.darItem(src, item, -q) then return Base.aviso(src, 'usage_giveitem') end
    if not Base.darItem(alvoSrc, item, q) then Base.darItem(src, item, q); return Base.aviso(src, 'too_heavy') end
    Base.aviso(src, 'delivered'); Base.aviso(alvoSrc, 'received_item', q, Base.nomeItem(alvoSrc, item))
end)
