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
    Base.aviso(src, 'your_job', Base.nomeGrupo(src, p.grupo))
end)
-- exemplo de comando com permissão de grupo
RegisterCommand('multar', function(src, args)
    if not Base.temPermissao(src, 'policia.multar') then return Base.aviso(src, 'only_police_fine') end
    local alvoSrc, alvo = Base.porId(tonumber(args[1])); local v = math.floor(tonumber(args[2]) or 0)
    if not alvo or v <= 0 then return Base.aviso(src, 'usage_fine') end
    alvo.banco = math.max(0, alvo.banco - v); DB.marcar('personagens')
    Base.aviso(src, 'fined_other', alvo.id, v); Base.aviso(alvoSrc, 'fined_you', v)
end)
