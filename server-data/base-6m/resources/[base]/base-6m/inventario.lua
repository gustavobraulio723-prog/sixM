-- Inventário: regras puras (sem jogo, sem rede). Usado pelo servidor e pelo cliente (shared_script).
-- O inventário guardado no personagem é p.inventario = { [item] = quantidade }.
Inv = {}

function Inv.def(item) return type(item) == 'string' and Config.itens[item] or nil end

function Inv.peso(inv)
    local t = 0
    for item, q in pairs(inv or {}) do t = t + (Config.itens[item] and Config.itens[item].peso or 0) * q end
    return t
end

-- quantidade inteira >= 1 ou nil
function Inv.qtd(q)
    q = tonumber(q)
    if not q or q ~= q or q < 1 or q > 1e6 then return nil end
    return math.floor(q)
end

-- cabe mais q de item?
function Inv.cabe(inv, item, q)
    local d = Inv.def(item)
    return d ~= nil and Inv.peso(inv) + d.peso * q <= Config.pesoMaximo + 1e-9
end

function Inv.usavel(item) local d = Inv.def(item); return d ~= nil and d.usavel ~= false end

-- itens em ordem fixa (nome), para a grade não pular de lugar
function Inv.lista(inv)
    local l = {}
    for item, q in pairs(inv or {}) do
        local d = Config.itens[item]
        l[#l + 1] = { item = item, q = q, nome = d and d.nome or item, peso = d and d.peso or 0 }
    end
    table.sort(l, function(a, b) if a.nome ~= b.nome then return a.nome < b.nome end return a.item < b.item end)
    return l
end

local function dist(a, b)
    local dx, dy, dz = a.x - b.x, a.y - b.y, (a.z or 0) - (b.z or 0)
    return math.sqrt(dx * dx + dy * dy + dz * dz)
end
Inv.dist = dist

-- mais perto de c entre candidatos { {id=, x=, y=, z=}, ... } até max metros: id, distância
function Inv.maisPerto(c, candidatos, max)
    local melhor, md
    for _, o in ipairs(candidatos) do
        local d = dist(c, o)
        if d <= max and (not md or d < md) then melhor, md = o.id, d end
    end
    return melhor, md
end

-- ===== tela (tabela da API docs/scripts-nui.md) =====
-- e = { itens = {[item]=q}, peso, max, chao = { {id, item, q}, ... }, sel = item ou nil, qtd = texto, aviso = texto }
local COR, FUNDO, CASA, CASA_SEL = '#ff5fa2', '#100c1ee6', '#ffffff14', '#ff5fa255'
function Inv.tela(e)
    local cfg = Config.inventario
    local lado = 104
    local itens = Inv.lista(e.itens)
    local grade = { tipo = 'coluna', espaco = 8 }
    local n = math.max(cfg.casas, #itens)
    local linha
    for i = 1, n do
        if (i - 1) % cfg.colunas == 0 then linha = { tipo = 'linha', espaco = 8 }; grade[#grade + 1] = linha end
        local it = itens[i]
        if it then
            linha[#linha + 1] = { tipo = 'botao', largura = lado, altura = lado, raio = 6,
                fundo = it.item == e.sel and CASA_SEL or CASA,
                texto = ('%s\n%dx'):format(it.nome, it.q), acao = 'inv_sel', dados = { item = it.item } }
        else
            linha[#linha + 1] = { tipo = 'espaco', largura = lado, altura = lado, fundo = '#ffffff08', raio = 6 }
        end
    end

    local d = Inv.def(e.sel)
    local q = e.sel and e.itens[e.sel]
    local painel = { tipo = 'coluna', largura = 380, espaco = 10 }
    if d and q then
        painel[#painel + 1] = { tipo = 'texto', texto = d.nome, fonte = 'titulo', tamanho = 30 }
        painel[#painel + 1] = { tipo = 'texto', texto = ('%dx  ·  %.1f kg cada'):format(q, d.peso), cor = '#ffffffaa' }
        if d.descricao then painel[#painel + 1] = { tipo = 'texto', texto = d.descricao } end
        painel[#painel + 1] = { tipo = 'entrada', id = 'qtd', valor = e.qtd or '1', dica = 'Quantidade', max = 6, acao = 'inv_usar' }
        painel[#painel + 1] = { tipo = 'botao', texto = 'Usar', acao = 'inv_usar', dados = { item = e.sel }, desligado = not Inv.usavel(e.sel) }
        painel[#painel + 1] = { tipo = 'botao', texto = 'Dar para quem está perto', acao = 'inv_dar', dados = { item = e.sel } }
        painel[#painel + 1] = { tipo = 'botao', texto = 'Largar no chão', acao = 'inv_largar', dados = { item = e.sel } }
    else
        painel[#painel + 1] = { tipo = 'texto', texto = 'Clique num item.', cor = '#ffffffaa' }
    end
    if e.chao and #e.chao > 0 then
        local l = {}
        for i, c in ipairs(e.chao) do
            local cd = Inv.def(c.item)
            l[i] = { texto = ('%dx %s'):format(c.q, cd and cd.nome or c.item), dados = { id = c.id } }
        end
        painel[#painel + 1] = { tipo = 'texto', texto = 'NO CHÃO (clique para pegar)', cor = COR, tamanho = 18 }
        painel[#painel + 1] = { tipo = 'lista', itens = l, acao = 'inv_pegar', linhas = 4 }
    end
    if e.aviso then painel[#painel + 1] = { tipo = 'texto', texto = e.aviso, cor = COR } end

    return { tipo = 'coluna', posicao = 'centro', padding = 24, espaco = 14, fundo = FUNDO, raio = 10, esc = 'inv_fechar',
        { tipo = 'linha', espaco = 20,
            { tipo = 'texto', texto = 'INVENTÁRIO', fonte = 'titulo', tamanho = 34, cor = COR },
            { tipo = 'texto', texto = ('%.1f / %.0f kg'):format(e.peso or Inv.peso(e.itens), e.max or Config.pesoMaximo), tamanho = 22 } },
        { tipo = 'linha', espaco = 24, grade, painel },
        { tipo = 'botao', texto = 'Fechar (Esc)', acao = 'inv_fechar' } }
end
