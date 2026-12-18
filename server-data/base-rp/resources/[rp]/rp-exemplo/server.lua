-- /meusdados: mostra o que a base sabe de você, só usando exports['rp-base'].
-- Textos no idioma de cada jogador: TP(src, 'chave', ...) com as chaves de locales/ (docs/IDIOMAS.md).
RegisterCommand('meusdados', function(src)
    if src == 0 then return end
    local rp = exports['rp-base']
    local id = rp:GetIdentity(src)
    if not id then return rp:Notify(src, 'erro', TP(src, 'pick_char_first')) end
    local m = rp:GetMoney(src)
    rp:Notify(src, 'info', TP(src, 'my_data', id.nome, id.sobrenome, rp:GetUserId(src), id.id, m.carteira, m.banco,
        TP(src, rp:HasGroup(src, 'policia') and 'yes' or 'no')))
end)
