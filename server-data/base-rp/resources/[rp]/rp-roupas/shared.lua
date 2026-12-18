-- rp-roupas: funções puras do catálogo (cliente e servidor).
Roupas = {}

-- sexo do personagem da Base RP ('M' / 'F') -> sexo do catálogo (1 Jason, 2 Lucia)
function Roupas.sexoCatalogo(sexo) return sexo == 'F' and 2 or 1 end

-- a peça serve para o personagem? (0 = os dois)
function Roupas.serve(item, sexo)
    local g = item[4]
    return g == 0 or g == Roupas.sexoCatalogo(sexo)
end

-- índice hash -> { cat, item } (feito uma vez)
local indice
function Roupas.indice()
    if indice then return indice end
    indice = {}
    for _, c in ipairs(RoupasCatalogo.categorias) do
        for _, it in ipairs(c.itens) do indice[it[1]] = { cat = c, item = it } end
    end
    return indice
end

-- "0x5a25a67e" / "5A25A67E" / "0x44E21C905A25A67E" -> "5A25A67E" (o hash do item, 8 dígitos)
function Roupas.hashDe(v)
    if type(v) ~= 'string' then return nil end
    local h = v:upper():gsub('^0X', ''):gsub('_', '')
    if not h:match('^%x+$') or #h > 16 then return nil end
    h = ('0'):rep(8 - math.min(8, #h)) .. h:sub(-8)
    return h ~= '00000000' and h or nil
end

-- a peça existe e serve? devolve a entrada do índice
function Roupas.achar(hash, sexo)
    local h = Roupas.hashDe(hash)
    local e = h and Roupas.indice()[h]
    if not e or not Roupas.serve(e.item, sexo) then return nil end
    if (ConfigRoupas.esconderMarcas or 0) & e.item[5] ~= 0 then return nil end
    return e
end

function Roupas.preco(cat)
    if ConfigRoupas.cobrar == false then return 0 end
    return math.floor(tonumber(ConfigRoupas.preco[cat.chave]) or tonumber(ConfigRoupas.precoPadrao) or 0)
end

-- itens de uma categoria que servem, filtrados por texto (nome ou variante), e a página pedida
function Roupas.pagina(cat, sexo, busca, pagina, porPagina)
    local lista = {}
    busca = type(busca) == 'string' and busca:lower() or ''
    for _, it in ipairs(cat.itens) do
        if Roupas.serve(it, sexo) and (ConfigRoupas.esconderMarcas or 0) & it[5] == 0 then
            if busca == '' or it[2]:lower():find(busca, 1, true) or it[3]:lower():find(busca, 1, true) then lista[#lista + 1] = it end
        end
    end
    local paginas = math.max(1, math.ceil(#lista / porPagina))
    pagina = math.max(1, math.min(paginas, math.floor(tonumber(pagina) or 1)))
    local r = {}
    for i = (pagina - 1) * porPagina + 1, math.min(#lista, pagina * porPagina) do r[#r + 1] = lista[i] end
    return r, pagina, paginas, #lista
end
