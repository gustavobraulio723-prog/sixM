-- Loja de roupas: regras puras (sem jogo, sem rede). Usado pelo servidor e pelo cliente (shared_script).
-- Modelo de dados guardado no personagem (p.roupa), igual às listas clothes/props de proto/appearance.rs:
--   { versao = 1, roupas = { {slot=, drawable=, texture=}, ... }, acessorios = { ... } }
Roupas = { VERSAO = 1, MAX_ROUPAS = 12, MAX_ACESSORIOS = 8 }

local function lista(r, tipo) if type(r) ~= 'table' then return nil end if tipo == 'acessorio' then return r.acessorios end return r.roupas end

function Roupas.parte(tipo, slot)
    for _, pt in ipairs(Config.roupaPartes) do
        if pt.tipo == tipo and pt.slot == slot then return pt end
    end
end

function Roupas.vazia() return { versao = Roupas.VERSAO, roupas = {}, acessorios = {} } end

-- valor de um slot (nil = o que o personagem já veste por padrão)
function Roupas.pegar(r, tipo, slot)
    for _, it in ipairs(lista(r, tipo) or {}) do if it.slot == slot then return it end end
end

function Roupas.por(r, tipo, slot, drawable, texture)
    local l = lista(r, tipo)
    for _, it in ipairs(l) do
        if it.slot == slot then it.drawable, it.texture = drawable, texture; return end
    end
    l[#l + 1] = { slot = slot, drawable = drawable, texture = texture }
end

function Roupas.copiar(r)
    local c = Roupas.vazia()
    for _, tipo in ipairs({ 'roupa', 'acessorio' }) do
        for _, it in ipairs(lista(r or {}, tipo) or {}) do Roupas.por(c, tipo, it.slot, it.drawable, it.texture) end
    end
    return c
end

local function inteiro(v, max)
    return type(v) == 'number' and v == math.floor(v) and v >= 0 and v <= max
end

-- confere uma roupa que veio do cliente. Devolve a roupa limpa ou nil, motivo.
function Roupas.validar(r)
    if type(r) ~= 'table' then return nil, 'roupa inválida' end
    local limpa = Roupas.vazia()
    for _, tipo in ipairs({ 'roupa', 'acessorio' }) do
        local l = lista(r, tipo)
        if l ~= nil and type(l) ~= 'table' then return nil, 'lista inválida' end
        local vistos, n = {}, 0
        for _, it in ipairs(l or {}) do
            n = n + 1
            if type(it) ~= 'table' then return nil, 'item inválido' end
            local pt = Roupas.parte(tipo, it.slot)
            if not pt then return nil, ('%s slot %s não está à venda'):format(tipo, tostring(it.slot)) end
            if vistos[it.slot] then return nil, 'slot repetido' end
            vistos[it.slot] = true
            if not inteiro(it.drawable, pt.maxDrawable) or not inteiro(it.texture, pt.maxTexture) then
                return nil, ('%s fora do limite'):format(pt.nome)
            end
            Roupas.por(limpa, tipo, it.slot, it.drawable, it.texture)
        end
        if n > (tipo == 'acessorio' and Roupas.MAX_ACESSORIOS or Roupas.MAX_ROUPAS) then return nil, 'itens demais' end
    end
    return limpa
end

-- preço: soma das partes que mudaram em relação ao que já tem
function Roupas.preco(atual, nova)
    atual = atual or Roupas.vazia()
    local total = 0
    for _, pt in ipairs(Config.roupaPartes) do
        local a, b = Roupas.pegar(atual, pt.tipo, pt.slot), Roupas.pegar(nova, pt.tipo, pt.slot)
        if b and (not a or a.drawable ~= b.drawable or a.texture ~= b.texture) then total = total + pt.preco end
    end
    return total
end

-- índice da loja a até (raio + folga) metros de x,y,z, ou nil
function Roupas.lojaPerto(x, y, z, folga)
    for i, l in ipairs(Config.lojasRoupa or {}) do
        local dx, dy, dz = x - l.x, y - l.y, z - l.z
        if math.sqrt(dx * dx + dy * dy + dz * dz) <= (l.raio or 2.5) + (folga or 0) then return i end
    end
end

-- ===== menu (estado puro; o cliente só desenha as linhas e manda as teclas) =====
-- teclas: 'cima' 'baixo' (escolhe a linha), 'esq' 'dir' (modelo), 'menos' 'mais' (cor/textura),
-- 'enter' (na última linha = comprar), 'esc' (cancelar).
-- Devolve: 'mudou' (reaplicar a prévia), 'comprar', 'cancelar' ou nil.
function Roupas.menuNovo(atual)
    return { linha = 1, atual = Roupas.copiar(atual), roupa = Roupas.copiar(atual) }
end

local function girar(v, d, max) v = v + d; if v < 0 then return max elseif v > max then return 0 end return v end

function Roupas.menuTecla(m, tecla)
    local n = #Config.roupaPartes + 1
    if tecla == 'cima' then m.linha = m.linha == 1 and n or m.linha - 1; return nil end
    if tecla == 'baixo' then m.linha = m.linha == n and 1 or m.linha + 1; return nil end
    if tecla == 'esc' then return 'cancelar' end
    if m.linha == n then return tecla == 'enter' and 'comprar' or nil end
    local pt = Config.roupaPartes[m.linha]
    local it = Roupas.pegar(m.roupa, pt.tipo, pt.slot) or { drawable = 0, texture = 0 }
    local d, t = it.drawable, it.texture
    if tecla == 'esq' then d, t = girar(d, -1, pt.maxDrawable), 0
    elseif tecla == 'dir' then d, t = girar(d, 1, pt.maxDrawable), 0
    elseif tecla == 'menos' then t = girar(t, -1, pt.maxTexture)
    elseif tecla == 'mais' then t = girar(t, 1, pt.maxTexture)
    else return nil end
    Roupas.por(m.roupa, pt.tipo, pt.slot, d, t)
    return 'mudou'
end

function Roupas.menuLinhas(m)
    local out = {}
    for i, pt in ipairs(Config.roupaPartes) do
        local it = Roupas.pegar(m.roupa, pt.tipo, pt.slot)
        local v = it and ('%d / cor %d'):format(it.drawable, it.texture) or 'padrão'
        out[i] = ('%s %s: < %s >  $%d'):format(i == m.linha and '>' or ' ', pt.nome, v, pt.preco)
    end
    local n = #Config.roupaPartes + 1
    out[n] = ('%s Comprar ($%d)   Esc = sair'):format(n == m.linha and '>' or ' ', Roupas.preco(m.atual, m.roupa))
    return out
end
