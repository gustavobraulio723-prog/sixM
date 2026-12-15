function Base.temPermissao(src, perm)
    if src == 0 then return true end
    local p = Base.personagem(src); if not p then return false end
    local g = Config.grupos[p.grupo]; if not g then return false end
    for _, x in ipairs(g.permissoes) do
        if x == perm then return true end
        local pre = x:match('^(.*)%.%*$')
        if pre and perm:sub(1, #pre + 1) == pre .. '.' then return true end
    end
    return false
end
function Base.setGrupo(src, grupo)
    local p = Base.personagem(src)
    if not p or not Config.grupos[grupo] then return false end
    p.grupo = grupo; DB.marcar('personagens')
    TriggerEvent('base6m:grupoMudou', src, grupo)
    return true
end

RegisterCommand('emprego', function(src)
    local p = Base.personagem(src); if not p then return end
    Base.avisar(src, 'Seu emprego: ' .. Config.grupos[p.grupo].nome)
end)
-- exemplo de comando com permissão de grupo
RegisterCommand('multar', function(src, args)
    if not Base.temPermissao(src, 'policia.multar') then return Base.avisar(src, 'Só a polícia pode multar.') end
    local alvoSrc, alvo = Base.porId(tonumber(args[1])); local v = math.floor(tonumber(args[2]) or 0)
    if not alvo or v <= 0 then return Base.avisar(src, 'Uso: /multar id valor') end
    alvo.banco = math.max(0, alvo.banco - v); DB.marcar('personagens')
    Base.avisar(src, ('Multou #%d em $%d.'):format(alvo.id, v)); Base.avisar(alvoSrc, ('Você foi multado em $%d.'):format(v))
end)
