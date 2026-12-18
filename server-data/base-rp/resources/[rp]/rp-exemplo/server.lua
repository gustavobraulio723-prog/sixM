-- /meusdados: mostra o que a base sabe de você, só usando exports['rp-base'].
RegisterCommand('meusdados', function(src)
    if src == 0 then return end
    local rp = exports['rp-base']
    local id = rp:GetIdentity(src)
    if not id then return rp:Notify(src, 'erro', 'Choose a character first.') end
    local m = rp:GetMoney(src)
    rp:Notify(src, 'info', ('%s %s · account #%d · passport #%d · wallet %d · bank %d · police: %s')
        :format(id.nome, id.sobrenome, rp:GetUserId(src), id.id, m.carteira, m.banco, rp:HasGroup(src, 'policia') and 'yes' or 'no'))
end)
