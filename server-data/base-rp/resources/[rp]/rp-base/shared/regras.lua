-- Regras puras (sem rede e sem jogo): usadas pelo servidor e testadas em online/tests/rp_regras_test.lua.
Regras = {}

-- número inteiro > 0 (aceita texto "10"); nil se não for
function Regras.inteiroPositivo(v)
    v = tonumber(v)
    if not v or v ~= v or v == math.huge then return nil end
    v = math.floor(v)
    if v < 1 then return nil end
    return v
end

-- posição boa = tem x, y, z de verdade e não está abaixo do limbo (caiu do mapa)
function Regras.posicaoBoa(c, limboZ)
    if type(c) ~= 'table' then return false end
    local x, y, z = tonumber(c.x), tonumber(c.y), tonumber(c.z)
    if not x or not y or not z or x ~= x or y ~= y or z ~= z then return false end
    return z >= (limboZ or -60.0)
end

function Regras.validarPersonagem(d, cfg)
    if type(d) ~= 'table' then return nil, 'Invalid data.' end
    local nome, sobrenome, idade, sexo = d.nome, d.sobrenome, tonumber(d.idade), d.sexo
    if type(nome) ~= 'string' or type(sobrenome) ~= 'string' then return nil, 'Fill in first and last name.' end
    nome, sobrenome = nome:gsub('^%s+', ''):gsub('%s+$', ''), sobrenome:gsub('^%s+', ''):gsub('%s+$', '')
    -- letras (inclui acentos em UTF-8), espaço não
    local function soLetras(s) return #s > 0 and not s:find('[%c%p%d%s]') end
    if not soLetras(nome) or not soLetras(sobrenome) then return nil, 'First and last name with letters only.' end
    if utf8.len(nome) == nil or utf8.len(sobrenome) == nil then return nil, 'Invalid name.' end
    if utf8.len(nome) < 2 or utf8.len(sobrenome) < 2 then return nil, 'First and last name need at least 2 letters.' end
    if utf8.len(nome) > 16 or utf8.len(sobrenome) > 16 then return nil, 'First and last name up to 16 letters.' end
    if not idade or idade ~= math.floor(idade) or idade < cfg.idadeMin or idade > cfg.idadeMax then
        return nil, ('Age between %d and %d.'):format(cfg.idadeMin, cfg.idadeMax)
    end
    -- v157: corpo OTHER: `modelo` = id de um ped comum do catálogo do multiSIX ('a_m_...' homem, 'a_f_...' mulher); o sexo
    -- vem do nome do modelo. O cliente confere no catálogo dele e no jogo (IS_MODEL_VALID) antes de usar.
    local modelo = d.modelo
    if modelo ~= nil then
        if type(modelo) ~= 'string' or #modelo > 80 or not modelo:match('^a_[mf]_[%l%d_]+$') then return nil, 'Invalid body.' end
        sexo = modelo:sub(3, 3) == 'f' and 'F' or 'M'
    end
    if sexo ~= 'M' and sexo ~= 'F' then return nil, 'Choose a body (Jason, Lucia or Other).' end
    return { nome = nome, sobrenome = sobrenome, idade = math.floor(idade), sexo = sexo, modelo = modelo }
end

-- peso total do inventário { item = quantidade }
function Regras.peso(inv, itens)
    local p = 0
    for item, q in pairs(inv or {}) do
        local def = itens[item]
        if def then p = p + def.peso * q end
    end
    return math.floor(p * 100 + 0.5) / 100
end

-- cabe mais `qtd` de `item`?
function Regras.cabe(inv, item, qtd, itens, maximo)
    local def = itens[item]
    if not def then return false, 'Item does not exist.' end
    if Regras.peso(inv, itens) + def.peso * qtd > maximo + 1e-9 then return false, 'Backpack full.' end
    return true
end

-- aplica um consumível nos status (0..100) e devolve os novos valores
function Regras.consumir(status, efeito)
    local function lim(v) return math.max(0, math.min(100, v)) end
    return {
        fome = lim((status.fome or 100) + (efeito.fome or 0)),
        sede = lim((status.sede or 100) + (efeito.sede or 0)),
    }
end

-- queda de fome/sede num intervalo; devolve novos valores e se deve tomar dano
function Regras.cairStatus(status, cfg)
    local fome = math.max(0, (status.fome or 100) - cfg.quedaFome)
    local sede = math.max(0, (status.sede or 100) - cfg.quedaSede)
    return { fome = fome, sede = sede }, (fome == 0 or sede == 0)
end

-- distância 3D entre duas tabelas {x,y,z}
function Regras.distancia(a, b)
    local dx, dy, dz = a.x - b.x, a.y - b.y, (a.z or 0) - (b.z or 0)
    return math.sqrt(dx * dx + dy * dy + dz * dz)
end

-- banco mais perto dentro do raio (ou nil)
function Regras.bancoPerto(pos, bancos, raio)
    for i, b in ipairs(bancos) do
        if Regras.distancia(pos, b) <= raio then return i, b end
    end
end

-- texto de dinheiro "$ 1.250"
function Regras.dinheiro(v)
    local s = tostring(math.floor(tonumber(v) or 0))
    local neg = s:sub(1, 1) == '-'
    if neg then s = s:sub(2) end
    s = s:reverse():gsub('(%d%d%d)', '%1,'):reverse():gsub('^,', '')
    return (neg and '-$ ' or '$ ') .. s
end
