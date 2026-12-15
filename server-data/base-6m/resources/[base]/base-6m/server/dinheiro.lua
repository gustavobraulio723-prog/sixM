function Base.darDinheiro(src, valor, onde)
    local p = Base.personagem(src); if not p then return false end
    onde = onde == 'banco' and 'banco' or 'carteira'
    p[onde] = math.max(0, p[onde] + math.floor(valor)); DB.marcar('personagens'); return true
end
function Base.pagar(src, valor) -- tira da carteira
    local p = Base.personagem(src); valor = math.floor(tonumber(valor) or 0)
    if not p or valor <= 0 or p.carteira < valor then return false end
    p.carteira = p.carteira - valor; DB.marcar('personagens'); return true
end

local function valor(a) local v = math.floor(tonumber(a) or 0); return v > 0 and v or nil end

RegisterCommand('saldo', function(src)
    local p = Base.personagem(src); if not p then return Base.avisar(src, 'Sem personagem.') end
    Base.avisar(src, ('Carteira: $%d | Banco: $%d'):format(p.carteira, p.banco))
end)
RegisterCommand('depositar', function(src, args)
    local p, v = Base.personagem(src), valor(args[1])
    if not p or not v or p.carteira < v then return Base.avisar(src, 'Uso: /depositar valor (precisa ter na carteira)') end
    p.carteira, p.banco = p.carteira - v, p.banco + v; DB.marcar('personagens')
    Base.avisar(src, ('Depositou $%d.'):format(v))
end)
RegisterCommand('sacar', function(src, args)
    local p, v = Base.personagem(src), valor(args[1])
    if not p or not v or p.banco < v then return Base.avisar(src, 'Uso: /sacar valor (precisa ter no banco)') end
    p.carteira, p.banco = p.carteira + v, p.banco - v; DB.marcar('personagens')
    Base.avisar(src, ('Sacou $%d.'):format(v))
end)
-- /pix idDoPersonagem valor  (banco -> banco)
RegisterCommand('pix', function(src, args)
    local p, v = Base.personagem(src), valor(args[2])
    local alvoSrc, alvo = Base.porId(tonumber(args[1]))
    if not p or not v or not alvo or p.banco < v then return Base.avisar(src, 'Uso: /pix id valor (o outro precisa estar online)') end
    p.banco, alvo.banco = p.banco - v, alvo.banco + v; DB.marcar('personagens')
    Base.avisar(src, ('Enviou $%d para #%d.'):format(v, alvo.id)); Base.avisar(alvoSrc, ('Recebeu $%d de #%d.'):format(v, p.id))
end)

Citizen.CreateThread(function()
    while true do
        Wait(Config.salarioMinutos * 60 * 1000)
        for src, p in pairs(Base.online) do
            local g = Config.grupos[p.grupo]
            if g and g.salario > 0 then p.banco = p.banco + g.salario; Base.avisar(src, ('Salário: $%d'):format(g.salario)) end
        end
        DB.marcar('personagens')
    end
end)
