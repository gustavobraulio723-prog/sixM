-- rp-roupas (cliente): loja de roupas com a tela NATIVA do multiSIX (SetUi), no desenho plus-a da Base RP
-- (ouro, preto quente, Archivo Black Italic). Aqui não tem regra: o servidor decide e manda 'rp:roupas:aplicar';
-- o cliente põe/tira no jogo com SixmRemoveItem / SixmWearItem (cliente multiSIX v140+).
local TELA = 'rp_roupas'
local OURO, BRANCO, SUAVE, APAGADO = '#e2b95f', '#f3efe6', '#96938c', '#5b5853'
local OURO_BOTAO, ESCURO_TXT, LADRILHO, CAIXA = '#d9ad55', '#0d0b08', '#ffffff12', '#0c0b0af0'
local temUi = SetUi ~= nil
local temRoupa = SixmWearItem ~= nil

local estado = { sexo = 'M', usando = {}, salvas = {}, carteira = 0, cat = 1, mostrar = 0, busca = '' }
-- v158b: sem páginas: a lista rola e carrega mais um lote perto do fim
local LOTE = 40
local aberta = false

-- v155: o CORPO de verdade no jogo (SixmGetProtagonist: 'jason'/'lucia'; nil antes da primeira leitura) pode não ser o do
-- personagem (troca do protagonista pendente ou desligada). MEDIDO no v154c: personagem masculino nasceu Lucia e a loja
-- vestiu peças do Jason no corpo da Lucia (malha quebrada). Com corpo diferente: a loja não vende, nada é vestido, e
-- quando o corpo fica certo o servidor manda de novo a roupa salva do personagem ('rp:roupas:revestir').
local sexoConhecido = false   -- o servidor já disse o sexo do personagem ('rp:roupas' ou 'rp:roupas:aplicar')
local precisaRevestir = false -- alguma roupa ficou sem vestir por causa do corpo errado
local ultimoCorpo = false
-- v157: corpo OTHER (um ped comum do jogo, rp-personagens): o catálogo só tem peças do Jason/Lucia; a loja não abre
local AVISO_NPC = 'The clothes shop only has Jason and Lucia items. Your character uses another body (Other).'
local function corpoNpc()
    return estado.npc == true or (SixmGetPlayerModel ~= nil and SixmGetPlayerModel() ~= nil)
end
local function corpoReal()
    if corpoNpc() then return 'N' end
    if not SixmGetProtagonist then return estado.sexo end -- cliente antigo: confia no personagem (como antes)
    local p = SixmGetProtagonist()
    if p == 'jason' then return 'M' elseif p == 'lucia' then return 'F' end
    return nil
end
local function nomeCorpo(s) return s == 'N' and 'OTHER' or s == 'F' and 'LUCIA' or 'JASON' end
local function corpoBate() return corpoReal() == estado.sexo end
local function avisoCorpo()
    local c = corpoReal()
    if c == 'N' then return AVISO_NPC end
    if c == nil then return 'Please wait: reading your character\'s body in the game.' end
    return ('Please wait: your character is still switching to %s (the body in the game is %s).'):format(nomeCorpo(estado.sexo), nomeCorpo(c))
end
local desenhar
-- v156: personagem mostrado no palco da tela de personagem (rp-personagens manda 'rp:roupas:previa'); nil depois de entrar
local previaId = nil
AddEventHandler('rp:roupas:previa', function(id)
    previaId = tonumber(id)
    if previaId then TriggerServerEvent('rp:roupas:previa', previaId) end
end)
RegisterNetEvent('rp:entrou', function() previaId = nil end)
-- confere o corpo: mudou para o certo e ficou roupa por vestir -> pede a roupa salva de novo
local function conferirCorpo()
    if not sexoConhecido then return end
    local c = corpoReal()
    if c == ultimoCorpo then return end
    ultimoCorpo = c
    print(('roupas: corpo no jogo %s, personagem %s%s'):format(c and nomeCorpo(c) or '?', nomeCorpo(estado.sexo), c == estado.sexo and ' (ok)' or ' (DIFERENTE: loja parada)'))
    if c == estado.sexo and precisaRevestir then
        precisaRevestir = false
        print('roupas: o corpo ficou certo; pedindo a roupa salva do personagem de novo')
        if previaId then TriggerServerEvent('rp:roupas:previa', previaId) else TriggerServerEvent('rp:roupas:revestir') end
    end
    if aberta then desenhar() end
end

-- maiúsculas com acento: o string.upper do Lua não mexe em á, ç, õ... (cada recurso tem o seu Lua; só vale aqui)
do
    local upper0 = string.upper
    local ACENTOS = { ['á'] = 'Á', ['à'] = 'À', ['â'] = 'Â', ['ã'] = 'Ã', ['é'] = 'É', ['ê'] = 'Ê', ['í'] = 'Í', ['ó'] = 'Ó',
        ['ô'] = 'Ô', ['õ'] = 'Õ', ['ú'] = 'Ú', ['ü'] = 'Ü', ['ç'] = 'Ç' }
    string.upper = function(s) return (upper0(s):gsub('\xC3[\x80-\xBF]', function(c) return ACENTOS[c] or c end)) end
end

local function dinheiro(v)
    local s = tostring(math.floor(tonumber(v) or 0))
    return '$ ' .. s:reverse():gsub('(%d%d%d)', '%1,'):reverse():gsub('^,', '')
end
local function txt(t, tam, cor, fonte, extra)
    local x = { tipo = 'texto', texto = tostring(t), tamanho = tam, cor = cor, fonte = fonte }
    for k, v in pairs(extra or {}) do x[k] = v end
    return x
end
local function rotulo(t, cor) return txt(t, 12, cor or SUAVE, 'forte') end

-- categorias que têm alguma peça para o personagem
local function categorias()
    local l = {}
    for _, c in ipairs(RoupasCatalogo.categorias) do
        for _, it in ipairs(c.itens) do
            if Roupas.serve(it, estado.sexo) then l[#l + 1] = c break end
        end
    end
    return l
end

local function nomeCat(c) return (estado.sexo == 'F' and c.lucia or c.jason) or c.chave or c.nome end

local function telaLoja()
    local cats = categorias()
    estado.cat = math.max(1, math.min(#cats, estado.cat))
    local cat = cats[estado.cat]

    local esquerda = { tipo = 'coluna', largura = 380, espaco = 3, rotulo('CATEGORIES', OURO), { tipo = 'espaco', altura = 8 } }
    local listaCats = { tipo = 'rolagem', id = 'cats', largura = 392, altura = 700, espaco = 3 }
    esquerda[#esquerda + 1] = listaCats
    for i, c in ipairs(cats) do
        local sel = i == estado.cat
        listaCats[#listaCats + 1] = { tipo = 'botao', texto = nomeCat(c):upper(), acao = 'roupas_cat', dados = { i = i }, largura = 380, altura = 24,
            fonte = 'forte', tamanho = 12, fundo = sel and OURO_BOTAO or '#ffffff08', cor = sel and ESCURO_TXT or BRANCO }
    end

    local meio = { tipo = 'coluna', largura = 760, espaco = 10 }
    local bate = corpoBate()
    if corpoNpc() then
        meio[#meio + 1] = txt('NOT AVAILABLE', 60, BRANCO, 'display')
        meio[#meio + 1] = txt(AVISO_NPC, 18, OURO, 'forte')
        meio[#meio + 1] = txt('Clothes for other bodies are not supported yet.', 14, SUAVE)
    elseif not bate then
        meio[#meio + 1] = txt('PLEASE WAIT', 60, BRANCO, 'display')
        meio[#meio + 1] = txt(avisoCorpo(), 18, OURO, 'forte')
        meio[#meio + 1] = txt('The shop opens by itself once the game body matches your character.', 14, SUAVE)
    elseif cat then
        estado.mostrar = math.max(LOTE, estado.mostrar or 0)
        local itens, _, _, total = Roupas.pagina(cat, estado.sexo, estado.busca, 1, estado.mostrar)
        meio[#meio + 1] = txt(nomeCat(cat):upper(), 60, BRANCO, 'display')
        meio[#meio + 1] = { tipo = 'linha', espaco = 12,
            txt(('%d ITEMS · %s EACH'):format(total, dinheiro(Roupas.preco(cat))), 13, SUAVE, 'forte'),
            { tipo = 'espaco', estica = true },
            { tipo = 'entrada', id = 'busca', dica = 'Search', valor = estado.busca, max = 24, largura = 220, altura = 40, fundo = LADRILHO, tamanho = 15, acao = 'roupas_buscar' },
        }
        local lista = { tipo = 'rolagem', id = ('roupas:%d:%s'):format(estado.cat, estado.busca), largura = 772, altura = 640, espaco = 10, acao = 'roupas_mais' }
        meio[#meio + 1] = lista
        for _, it in ipairs(itens) do
            local vestindo = estado.usando[cat.chave] == it[1]
            lista[#lista + 1] = { tipo = 'linha', largura = 760, altura = 58, fundo = vestindo and '#d9ad5530' or LADRILHO, espaco = 14,
                { tipo = 'espaco', largura = 8 },
                { tipo = 'coluna', espaco = 4, largura = 520,
                    txt(it[2], 18, BRANCO, 'forte'),
                    txt(it[3] ~= '' and it[3] or ('0x' .. it[1]), 13, SUAVE),
                },
                { tipo = 'espaco', estica = true },
                { tipo = 'botao', texto = vestindo and 'WEARING' or 'WEAR', acao = 'roupas_comprar', dados = { h = it[1] }, desligado = vestindo,
                    largura = 150, altura = 42, fonte = 'forte', tamanho = 14, fundo = vestindo and '#ffffff10' or OURO_BOTAO, cor = vestindo and SUAVE or ESCURO_TXT },
                { tipo = 'espaco', largura = 8 },
            }
        end
        estado.total = total
    end

    -- direita: o que está vestindo (da loja) e as roupas salvas
    local idx = Roupas.indice()
    local direita = { tipo = 'coluna', largura = 440, padding = 24, espaco = 8, fundo = CAIXA, rotulo('WEARING', OURO) }
    local n = 0
    for chave, h in pairs(estado.usando) do
        local e = idx[h]
        n = n + 1
        direita[#direita + 1] = { tipo = 'linha', largura = 392, altura = 40, espaco = 8,
            { tipo = 'coluna', largura = 280, txt(e and e.item[2] or ('0x' .. h), 14, BRANCO, 'forte'), txt(e and nomeCat(e.cat) or chave, 11, SUAVE) },
            { tipo = 'espaco', estica = true },
            { tipo = 'botao', texto = 'REMOVE', acao = 'roupas_tirar', dados = { c = chave }, largura = 90, altura = 34, fonte = 'forte', tamanho = 12, fundo = LADRILHO, cor = BRANCO },
        }
    end
    if n == 0 then direita[#direita + 1] = txt('Nothing bought here yet.', 14, APAGADO) end
    direita[#direita + 1] = { tipo = 'espaco', altura = 10 }
    direita[#direita + 1] = rotulo('SAVED OUTFITS', OURO)
    for i, s in ipairs(estado.salvas) do
        direita[#direita + 1] = { tipo = 'linha', largura = 392, altura = 40, espaco = 8,
            { tipo = 'coluna', largura = 200, txt(s.nome, 14, BRANCO, 'forte'), txt(('%d items'):format(tonumber(s.pecas) or 0), 11, SUAVE) },
            { tipo = 'espaco', estica = true },
            { tipo = 'botao', texto = 'USE', acao = 'roupas_usar', dados = { i = i }, desligado = not bate, largura = 80, altura = 34, fonte = 'forte', tamanho = 12, fundo = OURO_BOTAO, cor = ESCURO_TXT },
            { tipo = 'botao', texto = 'DELETE', acao = 'roupas_apagar', dados = { i = i }, largura = 90, altura = 34, fonte = 'forte', tamanho = 12, fundo = LADRILHO, cor = BRANCO },
        }
    end
    direita[#direita + 1] = { tipo = 'linha', espaco = 8,
        { tipo = 'entrada', id = 'nome', dica = 'Outfit name', max = 24, largura = 250, altura = 44, fundo = LADRILHO, tamanho = 15, acao = 'roupas_salvar' },
        { tipo = 'botao', texto = 'SAVE', acao = 'roupas_salvar', largura = 134, altura = 44, fonte = 'forte', tamanho = 14, fundo = OURO_BOTAO, cor = ESCURO_TXT },
    }
    if not temRoupa then
        direita[#direita + 1] = txt('Update multiSIX: this client cannot wear clothes.', 13, '#ff6a55')
    end

    return {
        tipo = 'coluna', posicao = 'centro', largura = 9000, altura = 1080, padding = 56, fundo = '#060505d9', esc = 'roupas_fechar',
        { tipo = 'linha',
            txt('CLOTHING', 34, BRANCO, 'display'), { tipo = 'espaco', largura = 12 }, txt('STORE', 34, OURO, 'display'),
            { tipo = 'espaco', estica = true },
            txt(estado.sexo == 'F' and 'LUCIA' or 'JASON', 14, OURO, 'forte'), { tipo = 'espaco', largura = 24 },
            txt('WALLET ' .. dinheiro(estado.carteira), 14, BRANCO, 'forte'),
        },
        { tipo = 'espaco', altura = 30 },
        { tipo = 'linha', espaco = 40, esquerda, meio, { tipo = 'espaco', estica = true }, direita },
        { tipo = 'espaco', estica = true },
        txt('ESC closes · items come from GTA VI itself (the game catalog)', 14, SUAVE),
    }
end

function desenhar()
    if not temUi or not aberta then return end
    SetUi(TELA, telaLoja())
end

local function abrir()
    if not temUi then return end
    aberta = true
    SetUi(TELA, telaLoja())
    SetNuiFocus(true, true)
end

local function fechar()
    if not aberta then return end
    RemoveUi(TELA)
    SetNuiFocus(false, false)
    aberta = false
end

RegisterNetEvent('rp:roupas', function(d)
    if type(d) ~= 'table' then return end
    estado.sexo = d.sexo == 'F' and 'F' or 'M'
    sexoConhecido = true
    estado.usando = type(d.usando) == 'table' and d.usando or {}
    estado.salvas = type(d.salvas) == 'table' and d.salvas or {}
    estado.carteira = tonumber(d.carteira) or estado.carteira
    estado.npc = d.npc == true
    if d.abrir then abrir() else desenhar() end
    conferirCorpo()
end)

-- o servidor decidiu: tira o que saiu e veste o que entrou (o multiSIX faz um por vez e escreve "roupa:" no log)
-- v147: o multiSIX veste montando a roupa INTEIRA (a atual - as tiradas + as novas). Uma peça nova troca a peça da
-- MESMA categoria do catálogo que o personagem já veste (ex.: a camisa original do protagonista, que o servidor não conhece).
local function mesmaCategoria(vestir)
    local usando = SixmGetWornItems and SixmGetWornItems() or nil
    if type(usando) ~= 'table' then return {} end
    local idx, cats, novas = Roupas.indice(), {}, {}
    for _, h in ipairs(vestir) do
        local hh = Roupas.hashDe('0x' .. tostring(h))
        local e = hh and idx[hh]
        if e then cats[e.cat.chave] = true; novas[hh] = true end
    end
    local tirar = {}
    for _, w in ipairs(usando) do
        local hh = Roupas.hashDe(w)
        local e = hh and idx[hh]
        if e and cats[e.cat.chave] and not novas[hh] then tirar[#tirar + 1] = hh end
    end
    return tirar
end

-- v150d: cada peça sai UMA vez (no v150c a mesma peça ia 5 vezes: a lista do jogo repete itens) e o log mostra
-- quanto tempo passou do clique na loja até o pedido chegar ao multiSIX ("roupas: clique -> aplicar ... ms").
local ultimoClique
local function clicou() ultimoClique = GetGameTimer and GetGameTimer() or nil end

RegisterNetEvent('rp:roupas:aplicar', function(d)
    if type(d) ~= 'table' or not temRoupa then return end
    -- v159b: roupa da prévia de um personagem que não está mais no palco (trocou de cartão rápido): fica de fora
    if d.previa ~= nil and tonumber(d.previa) ~= previaId then
        print(('roupas: previa do personagem #%s chegou atrasada (agora #%s); ignorada'):format(tostring(d.previa), tostring(previaId)))
        return
    end
    if d.sexo == 'F' or d.sexo == 'M' then estado.sexo = d.sexo; sexoConhecido = true end
    conferirCorpo()
    if corpoNpc() then print('roupas: NAO vestido: corpo OTHER (ped comum); o catalogo so tem pecas do Jason/Lucia') return end
    -- v155: corpo errado (ou ainda não lido): nada é posto nem tirado; quando o corpo ficar certo, a roupa salva vem de novo
    if not corpoBate() then
        precisaRevestir = true
        local c = corpoReal()
        print(('roupas: NAO vestido: corpo no jogo %s, personagem %s; espera a troca'):format(c and nomeCorpo(c) or '?', nomeCorpo(estado.sexo)))
        return
    end
    local corpo = corpoReal()
    local idx = Roupas.indice()
    local vestir = {}
    for _, h in ipairs(type(d.vestir) == 'table' and d.vestir or {}) do
        local hh = Roupas.hashDe('0x' .. tostring(h))
        local e = hh and idx[hh]
        if e and not Roupas.serve(e.item, corpo) then
            print(('roupas: NAO vestido %s: a peca nao e do corpo %s'):format(hh, nomeCorpo(corpo)))
        else
            vestir[#vestir + 1] = h
        end
    end
    local visto, tirar = {}, {}
    local function tira(h)
        local k = Roupas.hashDe('0x' .. tostring(h)) or tostring(h):upper()
        if not visto[k] then visto[k] = true; tirar[#tirar + 1] = '0x' .. k end
    end
    for _, h in ipairs(type(d.tirar) == 'table' and d.tirar or {}) do tira(h) end
    for _, h in ipairs(mesmaCategoria(vestir)) do tira(h) end
    for _, h in ipairs(tirar) do SixmRemoveItem(h) end
    for _, h in ipairs(vestir) do
        local hh = Roupas.hashDe('0x' .. tostring(h))
        local e = hh and idx[hh]
        -- o sexo do catálogo vai junto: o multiSIX v155+ recusa a peça se o corpo de verdade não bate
        SixmWearItem('0x' .. tostring(h), e and e.item[4] or nil)
    end
    if ultimoClique and GetGameTimer then
        print(('roupas: clique -> aplicar em %d ms (tirar %d, vestir %d)'):format(GetGameTimer() - ultimoClique, #tirar, #vestir))
        ultimoClique = nil
    end
end)

if RegisterNuiCallback then
    RegisterNuiCallback('roupas_fechar', fechar)
    RegisterNuiCallback('roupas_cat', function(d) conferirCorpo() estado.cat = tonumber(d.dados and d.dados.i) or 1; estado.mostrar = LOTE; estado.busca = ''; desenhar() end)
    -- v158b: a lista rolou até perto do fim: mais um lote
    RegisterNuiCallback('roupas_mais', function()
        if (estado.mostrar or 0) >= (estado.total or 0) then return end
        estado.mostrar = (estado.mostrar or LOTE) + LOTE
        desenhar()
    end)
    RegisterNuiCallback('roupas_buscar', function(d) estado.busca = tostring(d.valores and d.valores.busca or ''); estado.mostrar = LOTE; desenhar() end)
    RegisterNuiCallback('roupas_comprar', function(d)
        conferirCorpo()
        if not corpoBate() then print('roupas: compra parada: ' .. avisoCorpo()); return desenhar() end
        clicou(); if d.dados and d.dados.h then TriggerServerEvent('rp:roupas:comprar', d.dados.h, corpoReal()) end
    end)
    RegisterNuiCallback('roupas_tirar', function(d) clicou(); if d.dados and d.dados.c then TriggerServerEvent('rp:roupas:tirar', d.dados.c) end end)
    RegisterNuiCallback('roupas_salvar', function(d) TriggerServerEvent('rp:roupas:salvar', tostring(d.valores and d.valores.nome or '')) end)
    RegisterNuiCallback('roupas_usar', function(d)
        conferirCorpo()
        if not corpoBate() then print('roupas: usar parada: ' .. avisoCorpo()); return desenhar() end
        clicou(); TriggerServerEvent('rp:roupas:usarSalva', tonumber(d.dados and d.dados.i), corpoReal())
    end)
    RegisterNuiCallback('roupas_apagar', function(d) TriggerServerEvent('rp:roupas:apagarSalva', tonumber(d.dados and d.dados.i)) end)
end

-- v155: confere o corpo a cada 1 s (a troca do protagonista termina sozinha, sem evento)
CreateThread(function()
    while true do
        Wait(1000)
        conferirCorpo()
    end
end)

RegisterCommand(ConfigRoupas.comando or 'roupas', function()
    if aberta then return fechar() end
    TriggerServerEvent('rp:roupas:abrir')
end)
