-- /meusdados: mostra o que a base sabe de você, só usando exports['rp-base'].
RegisterCommand('meusdados', function(src)
    if src == 0 then return end
    local rp = exports['rp-base']
    local id = rp:GetIdentity(src)
    if not id then return rp:Notify(src, 'erro', 'Escolha um personagem primeiro.') end
    local m = rp:GetMoney(src)
    rp:Notify(src, 'info', ('%s %s · conta #%d · passaporte #%d · carteira %d · banco %d · polícia: %s')
        :format(id.nome, id.sobrenome, rp:GetUserId(src), id.id, m.carteira, m.banco, rp:HasGroup(src, 'policia') and 'sim' or 'não'))
end)
