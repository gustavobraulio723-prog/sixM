-- Cliente da Base RP. v120c: todas as telas são NATIVAS do multiSIX (SetUi), desenhadas pelo próprio cliente
-- como o chat: aparecem sempre e o teclado funciona sempre. Aqui não tem regra de jogo: o servidor decide tudo.
-- (escolher/criar personagem fica no recurso rp-personagens)
--
-- Ordem das telas importa: o teclado vai para a ÚLTIMA tela criada. Por isso HUD, avisos e dica são criados
-- uma vez só, ao entrar, e nunca removidos (só atualizados); inventário e banco são criados depois, por cima.
-- linguagem plus-a (aprovada): ouro, preto quente, Archivo Black Italic ('display') nos números e títulos
local OURO, BRANCO, SUAVE, APAGADO, ERRO, VERDE = '#e2b95f', '#f3efe6', '#96938c', '#5b5853', '#ff6a55', '#7fd18b'
local OURO_BOTAO, ESCURO_TXT = '#d9ad55', '#0d0b08'
local FUNDO_TELA, CAIXA, LADRILHO = '#060505d9', '#0c0b0af0', '#ffffff12'
local temUi = SetUi ~= nil

local jogando = false
local aberto = nil -- 'inventario' | 'banco'
local personagem = nil
local identidade = nil -- { nome, sobrenome } do rp:entrou
local hudDados = nil
local notas = {} -- { tipo, texto, ate }
local anuncioAtual = nil -- { texto, por, ate }
local dicaAtual = nil -- { tecla, texto }
local inv = { dados = nil, sel = nil } -- sel = chave do item escolhido
local bancoDados = nil
local banco = { aba = 'depositar', valor = '' }
local atalhos = {} -- [1..5] = chave do item

local function dinheiro(v)
    local s = tostring(math.floor(tonumber(v) or 0))
    local neg = s:sub(1, 1) == '-'
    if neg then s = s:sub(2) end
    s = s:reverse():gsub('(%d%d%d)', '%1,'):reverse():gsub('^,', '')
    return (neg and '- $ ' or '$ ') .. s
end
local function kg(v)
    return (('%.1f'):format(tonumber(v) or 0))
end
-- maiúsculas com acento: o string.upper do Lua não mexe em á, ç, õ... (cada recurso tem o seu Lua; só vale aqui)
do
    local upper0 = string.upper
    local ACENTOS = { ['á'] = 'Á', ['à'] = 'À', ['â'] = 'Â', ['ã'] = 'Ã', ['é'] = 'É', ['ê'] = 'Ê', ['í'] = 'Í', ['ó'] = 'Ó',
        ['ô'] = 'Ô', ['õ'] = 'Õ', ['ú'] = 'Ú', ['ü'] = 'Ü', ['ç'] = 'Ç' }
    string.upper = function(s) return (upper0(s):gsub('\xC3[\x80-\xBF]', function(c) return ACENTOS[c] or c end)) end
end
local function semCifrao(v) return (dinheiro(v):gsub('^%$ ', ''):gsub('^%- %$ ', '-')) end

-- pecinhas do visual
local function txt(t, tam, cor, fonte, extra)
    local n = { tipo = 'texto', texto = t, tamanho = tam, cor = cor or BRANCO, fonte = fonte }
    for k, v in pairs(extra or {}) do n[k] = v end
    return n
end
local function rotulo(t, cor, extra) return txt(t, 12, cor or SUAVE, 'forte', extra) end
local function tecla(t)
    return { tipo = 'linha', padding = 7, fundo = '#ffffff24', txt(t, 13, BRANCO, 'forte') }
end
local function dicas(lista)
    local l = { tipo = 'linha', espaco = 12 }
    for i, d in ipairs(lista) do
        if i > 1 then l[#l + 1] = { tipo = 'espaco', largura = 18 } end
        l[#l + 1] = tecla(d[1])
        l[#l + 1] = txt(d[2], 15, '#c9c6bf')
    end
    return l
end
local function barra(pct, largura, altura, cor)
    pct = math.max(0, math.min(1, tonumber(pct) or 0))
    return { tipo = 'linha', largura = largura, altura = altura,
        { tipo = 'espaco', largura = math.floor(largura * pct + 0.5), altura = altura, fundo = cor },
        { tipo = 'espaco', estica = true, altura = altura, fundo = '#ffffff33' },
    }
end
-- quadrado com uma letra/sinal no meio (selo dos avisos, tecla E)
local function selo(t, lado, fundo, cor, tam)
    return { tipo = 'linha', largura = lado, altura = lado, fundo = fundo,
        { tipo = 'espaco', estica = true }, txt(t, tam or 30, cor or ESCURO_TXT, 'display'), { tipo = 'espaco', estica = true } }
end

-- ---------- atalhos 1 a 5 (guardados neste PC, por personagem) ----------
local function carregarAtalhos()
    atalhos = {}
    if not personagem then return end
    local ok, t = pcall(json.decode, GetResourceKvpString('atalhos_' .. personagem) or '[]')
    if ok and type(t) == 'table' then
        for i = 1, 5 do if type(t[i]) == 'string' and t[i] ~= '' then atalhos[i] = t[i] end end
    end
end
local function salvarAtalhos()
    if not personagem then return end
    local t = {}
    for i = 1, 5 do t[i] = atalhos[i] or '' end
    SetResourceKvp('atalhos_' .. personagem, json.encode(t))
end
local function atalhoDe(item)
    for i = 1, 5 do if atalhos[i] == item then return i end end
end

-- ---------- HUD, avisos e dica (sempre na tela, sem foco) ----------
-- v156: HUD do desenho do Ian (hud-no-jogo): embaixo à direita vida e colete em 5 barrinhas com ícone, fome/sede ao lado
-- e, só dentro do carro, o velocímetro (entra e sai animando); em cima à esquerda voz e direção (v156b).
-- Dados: vida do jogo (SixmGetHealth), colete/fome/sede do servidor (rp:hud), carro/fôlego do jogo (SixmGetHudInfo,
-- multiSIX v156), voz do evento local '6m:voz'. Sem dado = a peça não aparece (nada inventado).
local VERMELHO, VIOLETA, LARANJA, AZUL, AMARELO, ROXO = '#ff2a43', '#6a3bff', '#ff7a1a', '#2b55ff', '#ffd21f', '#a524ff'
local voz = nil -- { alcance, nome, metros, falando, ligada, mudo } do multiSIX
local painel = nil -- SixmGetHudInfo()
local DIRECOES = { 'North', 'Northeast', 'East', 'Southeast', 'South', 'Southwest', 'West', 'Northwest' }
-- o jogo dá a direção do personagem em graus anti-horário a partir do leste (+x); a bússola é horária a partir do norte (+y)
local function direcao()
    local h = GetEntityHeading and GetEntityHeading(PlayerPedId()) or nil
    if not h then return nil end
    local b = (90.0 - h) % 360.0
    return DIRECOES[math.floor((b + 22.5) / 45.0) % 8 + 1]
end

-- uma barra arredondada com o enchimento por cima (fração 0..1) e brilho da cor
local function barrinha(frac, larg, alt, cor, brilho)
    frac = math.max(0, math.min(1, tonumber(frac) or 0))
    local b = { tipo = 'linha', largura = larg, altura = alt, raio = alt / 2, fundo = '#ffffff2b' }
    local w = math.floor(larg * frac + 0.5)
    if w > 0 then b[1] = { tipo = 'espaco', largura = math.max(w, alt), altura = alt, raio = alt / 2, fundo = cor, brilho = brilho } end
    return b
end
-- vida/colete: 5 pedaços de 20 pontos, o último pela metade, e o ícone na direita
local function segmentos(pct, cor, icone)
    local l = { tipo = 'linha', espaco = 6 }
    for i = 1, 5 do
        l[#l + 1] = barrinha((pct - (i - 1) * 20) / 20, 44, 7, cor, 6)
    end
    l[#l + 1] = { tipo = 'espaco', largura = 4 }
    l[#l + 1] = { tipo = 'icone', icone = icone, largura = 17, cor = '#f3efe6', brilho = 5 }
    return l
end
-- velocímetro: tela própria ('rp_hud_velo') que ENTRA animando (sobe e aparece, 300 ms) quando ele entra no carro e SAI
-- animando quando sai (anima = 'subir', animação do próprio multiSIX: só o pedaço dela é redesenhado). O aro de fora anda
-- com a velocidade (sem nativa de marcha/rotação nesta versão do jogo).
local function velocimetro(p)
    local kmh = math.floor((tonumber(p.kmh) or 0) + 0.5)
    local function luz(nome, aceso) return { tipo = 'icone', icone = nome, largura = 15, cor = aceso and '#f3efe6' or '#ffffff47' } end
    return { tipo = 'camada', posicao = 'baixo-direita', x = -33, y = -110, largura = 270, altura = 236, anima = 'subir', anima_ms = 300, anima_y = 40,
        { tipo = 'arco', largura = 270, altura = 236, valor = kmh, maximo = 200, marcas = 20, cor = OURO },
        { tipo = 'texto', texto = tostring(kmh), tamanho = 50, fonte = 'display', cor = BRANCO, posicao = 'topo', y = 98 },
        { tipo = 'texto', texto = 'Km/h', tamanho = 14, fonte = 'display', cor = '#ffffff66', posicao = 'topo', y = 154 },
        { tipo = 'linha', espaco = 12, posicao = 'topo', y = 206, luz('motor', p.motor), luz('porta', p.porta) },
    }
end
local function chip(icone, linhas)
    local c = { tipo = 'linha', padding = 6, espaco = 7, raio = 3, fundo = '#0000004d', borda = '#ffffff5c',
        { tipo = 'icone', icone = icone, largura = 14, cor = BRANCO } }
    local col = { tipo = 'coluna' }
    for i, t in ipairs(linhas) do col[#col + 1] = txt(t, 13, BRANCO, i == 1 and #linhas > 1 and 'forte' or nil, { sombra = true }) end
    c[#c + 1] = col
    c[#c + 1] = { tipo = 'espaco', largura = 2 }
    return c
end
-- fome/sede/estresse/oxigênio: barrinha + ícone; sem dado = lugar vazio do mesmo tamanho (nada pula de lugar)
local function celula(frac, cor, icone)
    if frac == nil then return { tipo = 'espaco', largura = 64, altura = 14 } end
    return { tipo = 'linha', espaco = 6, barrinha(frac, 44, 6, cor, 4), { tipo = 'icone', icone = icone, largura = 14, cor = BRANCO } }
end

local veloNaTela = false
local function desenharHud()
    if not temUi or not jogando then return end
    local d = hudDados
    painel = SixmGetHudInfo and SixmGetHudInfo() or painel
    -- v156b: embaixo à direita: [estresse fome | vida] e [oxigênio sede | colete]; em cima à esquerda: voz e direção
    local direita = { tipo = 'coluna', posicao = 'baixo-direita', x = -30, y = -50, espaco = 9, alinhar = 'direita' }
    local topo = { tipo = 'coluna', posicao = 'topo-esquerda', x = 26, y = 26, espaco = 6 }
    local velo = nil
    if d and not aberto then -- com inventário/banco aberto o HUD some (como no design)
        -- multiSIX: a vida mostrada é a do jogo (SixmGetHealth, 0..200); sem ela, a do servidor
        local vj = SixmGetHealth and SixmGetHealth() or nil
        local vida = vj and vj / 2 or math.max(0, math.min(100, (tonumber(d.vida) or 0) / (tonumber(d.vidaMax) or 200) * 100))
        local colete = math.max(0, math.min(100, tonumber(d.colete) or 0))
        if painel and painel.carro then velo = velocimetro(painel) end
        -- estresse: só se o servidor mandar (não existe sistema de estresse ainda); oxigênio: só embaixo d'água
        local estresse = tonumber(d.estresse) and tonumber(d.estresse) / 100 or nil
        local oxi = painel and painel.oxigenio or nil
        if oxi and not painel.submerso and oxi >= 0.98 then oxi = nil end
        direita[#direita + 1] = { tipo = 'linha', espaco = 18,
            { tipo = 'linha', espaco = 12, celula(estresse, AMARELO, 'estresse'), celula((tonumber(d.fome) or 0) / 100, LARANJA, 'comida') },
            segmentos(vida, VERMELHO, 'coracao') }
        direita[#direita + 1] = { tipo = 'linha', espaco = 18,
            { tipo = 'linha', espaco = 12, celula(oxi, ROXO, 'oxigenio'), celula((tonumber(d.sede) or 0) / 100, AZUL, 'bebida') },
            segmentos(colete, VIOLETA, 'escudo') }

        local ALCANCES = { 'Whisper', 'Normal', 'Shout' }
        local nomeVoz = voz and (voz.mudo and 'Muted' or (voz.ligada == false and 'No voice') or ALCANCES[tonumber(voz.alcance) or 0] or 'Voice') or 'Voice'
        local cv = chip('mic', { nomeVoz })
        if (voz and voz.falando) or (not voz and d.falando) then cv.borda, cv[1].cor = OURO, OURO end
        topo[#topo + 1] = cv
        local dir = direcao()
        if dir then topo[#topo + 1] = chip('seta', { dir }) end -- nome da rua: sem nativa de texto da rua nesta versão do jogo
    end
    SetUi('rp_hud', direita)
    SetUi('rp_hud_topo', topo)
    if velo then
        SetUi('rp_hud_velo', velo)
        veloNaTela = true
    elseif veloNaTela then
        RemoveUi('rp_hud_velo') -- sai animando
        veloNaTela = false
    end
end

-- v156: voz do multiSIX (alcance e quem fala) e o painel do jogo (carro, fôlego) a cada 0,2 s: redesenha só quando muda
AddEventHandler('6m:voz', function(v)
    if type(v) ~= 'table' then return end
    voz = v
    if jogando then desenharHud() end
end)
CreateThread(function()
    local antes = nil
    while true do
        Wait(200)
        if jogando and not aberto then
            painel = SixmGetHudInfo and SixmGetHudInfo() or painel
            local p = painel or {}
            local chave = ('%s|%d|%s|%s|%d|%s'):format(tostring(p.carro), math.floor((tonumber(p.kmh) or 0) + 0.5), tostring(p.motor),
                tostring(p.porta), math.floor((tonumber(p.oxigenio) or -1) * 50), tostring(direcao()))
            if chave ~= antes then
                antes = chave
                desenharHud()
            end
        end
    end
end)

local titulos = { sucesso = 'DONE', erro = 'FAILED', aviso = 'WARNING', info = 'NOTICE' }
local selos = { sucesso = { '+', OURO_BOTAO }, erro = { 'X', '#c8321e' }, aviso = { '!', OURO_BOTAO }, info = { 'i', OURO_BOTAO } }
local function desenharAvisos()
    if not temUi or not jogando then return end
    local t = { tipo = 'coluna', posicao = 'topo-direita', x = -44, y = 40, espaco = 8, largura = 400 }
    if aberto then SetUi('rp_avisos', t) return end -- inventário/banco abertos mostram o aviso dentro deles (notaNaTela)
    if anuncioAtual then
        t[#t + 1] = { tipo = 'coluna', largura = 400, padding = 18, espaco = 6, fundo = CAIXA,
            rotulo(('ANNOUNCEMENT · %s'):format(tostring(anuncioAtual.por or 'Server')):upper(), OURO),
            txt(tostring(anuncioAtual.texto or ''), 24, BRANCO, 'display'),
        }
    end
    for _, n in ipairs(notas) do
        local sl = selos[n.tipo] or selos.info
        t[#t + 1] = { tipo = 'linha', largura = 400, fundo = CAIXA,
            selo(sl[1], 64, sl[2], n.tipo == 'erro' and BRANCO or ESCURO_TXT, 28),
            { tipo = 'espaco', largura = 14 },
            { tipo = 'coluna', espaco = 2, largura = 310,
                { tipo = 'espaco', altura = 8 },
                txt(titulos[n.tipo] or 'NOTICE', 20, BRANCO, 'display'),
                txt(n.texto, 15, '#d8d4cc'),
                { tipo = 'espaco', altura = 8 } },
        }
    end
    SetUi('rp_avisos', t)
end

-- o aviso mais novo, dentro do inventário/banco (as telas de baixo ficam escurecidas por eles)
local function notaNaTela()
    local n = notas[1]
    if not n then return { tipo = 'espaco', altura = 64 } end
    local sl = selos[n.tipo] or selos.info
    return { tipo = 'linha', fundo = CAIXA,
        selo(sl[1], 64, sl[2], n.tipo == 'erro' and BRANCO or ESCURO_TXT, 28), { tipo = 'espaco', largura = 14 },
        { tipo = 'coluna', espaco = 2, txt(titulos[n.tipo] or 'NOTICE', 20, BRANCO, 'display'), txt(n.texto, 15, '#d8d4cc') },
        { tipo = 'espaco', largura = 22 } }
end

local function desenharDica()
    if not temUi or not jogando then return end
    local t = { tipo = 'linha', posicao = 'baixo', y = -150 }
    if dicaAtual and not aberto then
        t.fundo = CAIXA
        t[1] = selo(tostring(dicaAtual.tecla), 60, OURO_BOTAO, ESCURO_TXT, 36)
        t[2] = { tipo = 'espaco', largura = 16 }
        t[3] = { tipo = 'coluna', espaco = 2, rotulo('USE', OURO), txt(tostring(dicaAtual.texto):upper(), 26, BRANCO, 'display') }
        t[4] = { tipo = 'espaco', largura = 26 }
    end
    SetUi('rp_dica', t)
end

local abrir -- definida mais embaixo (notificar redesenha a tela aberta)
local function notificar(tipo, texto)
    if not jogando then
        -- ainda na tela de personagem: não cria tela nova por cima dela (roubaria o teclado); vai pelo chat
        TriggerEvent('chat:addMessage', { args = { titulos[tipo] or 'Notice', tostring(texto or '') } })
        return
    end
    table.insert(notas, 1, { tipo = titulos[tipo] and tipo or 'info', texto = tostring(texto or ''), ate = GetGameTimer() + 4500 })
    while #notas > 4 do table.remove(notas) end
    desenharAvisos()
    if aberto then abrir(aberto) end
end

-- ---------- inventário ----------
local function itemSel()
    local d = inv.dados
    if not d or not inv.sel then return nil end
    for i, it in ipairs(d.itens or {}) do if it.item == inv.sel then return it, i end end
end

local N_GRADE, LADO = 25, 96

-- um quadrado da grade: item (cartão que se clica) ou vazio
local function ladrilho(it, acao, dados, escolhido, numero)
    if not it then
        local v = { tipo = 'coluna', largura = LADO, altura = LADO, fundo = '#ffffff0a', padding = 8 }
        if numero then v[1] = rotulo(tostring(numero), APAGADO) end
        return v
    end
    local c = { tipo = 'coluna', acao = acao, dados = dados, largura = LADO, altura = LADO, padding = 8, alinhar = 'centro',
        fundo = escolhido and '#d9ad5540' or LADRILHO }
    c[#c + 1] = { tipo = 'linha', largura = LADO - 16,
        numero and rotulo(tostring(numero), SUAVE) or { tipo = 'espaco' }, { tipo = 'espaco', estica = true },
        (tonumber(it.qtd) or 1) > 1 and txt('×' .. tostring(it.qtd), 18, OURO, 'display') or { tipo = 'espaco' } }
    c[#c + 1] = { tipo = 'espaco', estica = true }
    c[#c + 1] = txt(it.nome, 14, BRANCO, 'forte', { alinhar = 'centro', largura = LADO - 16 })
    return c
end

-- v158b: grade que rola (roda do mouse / barrinha de ouro) quando passa de `linhasVisiveis` linhas
local function grade(lista, n, colunas, fazer, id, linhasVisiveis)
    local g = { tipo = 'coluna', espaco = 8 }
    if id and math.ceil(n / colunas) > (linhasVisiveis or 5) then
        g = { tipo = 'rolagem', id = id, espaco = 8, largura = colunas * (LADO + 8) + 8, altura = (linhasVisiveis or 5) * (LADO + 8) - 8 }
    end
    for linha = 0, math.ceil(n / colunas) - 1 do
        local l = { tipo = 'linha', espaco = 8 }
        for c = 1, colunas do l[#l + 1] = fazer(lista[linha * colunas + c], linha * colunas + c) end
        g[#g + 1] = l
    end
    return g
end

local function cabecalho(sigla, titulo, sub, numero, unidade)
    return { tipo = 'linha', largura = 552, espaco = 16,
        selo(sigla, 64, OURO_BOTAO, ESCURO_TXT, 30),
        { tipo = 'coluna', espaco = 4, txt(titulo, 44, BRANCO, 'display'), txt(sub, 15, SUAVE) },
        { tipo = 'espaco', estica = true },
        txt(numero, 36, BRANCO, 'display'), txt(unidade, 15, SUAVE),
    }
end

local function telaInventario()
    local d = inv.dados or {}
    local itens, chao, perto = d.itens or {}, d.chao or {}, d.perto or {}
    local it = itemSel()
    local porItem = {}
    for _, x in ipairs(itens) do porItem[x.item] = x end

    local esquerda = { tipo = 'coluna', largura = 552, altura = 740, espaco = 12,
        cabecalho('I', 'INVENTORY', 'What you carry', kg(d.peso), (' / %s kg'):format(kg(d.max))),
        barra((tonumber(d.peso) or 0) / math.max(1, tonumber(d.max) or 1), 552, 4, OURO),
        grade(itens, math.max(N_GRADE, math.ceil(#itens / 5) * 5), 5, function(x) return ladrilho(x, 'inv_sel', x and { item = x.item }, x and inv.sel == x.item) end, 'inv', 5),
        { tipo = 'espaco', altura = 6 },
        { tipo = 'linha', espaco = 14, txt('QUICK ACCESS', 24, BRANCO, 'display'), txt('keys 1 to 5, inside and outside the backpack', 14, SUAVE) },
        grade({}, 5, 5, function(_, i)
            local x = atalhos[i] and porItem[atalhos[i]]
            return ladrilho(x, 'inv_sel', x and { item = x.item }, x and inv.sel == x.item, i)
        end),
    }

    local meio = { tipo = 'coluna', largura = 430, altura = 740, alinhar = 'centro' }
    if it then
        local painel = { tipo = 'coluna', largura = 430, padding = 26, espaco = 12, fundo = CAIXA,
            rotulo('SELECTED ITEM', OURO),
            txt(it.nome:upper(), 44, BRANCO, 'display'),
            txt(('%d in backpack · %s kg each'):format(tonumber(it.qtd) or 0, kg(it.peso)), 15, SUAVE),
            { tipo = 'espaco', altura = 4 },
            { tipo = 'botao', texto = it.usavel and 'USE' or 'CANNOT USE', acao = 'inv_usar', desligado = not it.usavel,
                altura = 70, fonte = 'display', tamanho = 32, fundo = OURO_BOTAO, cor = ESCURO_TXT },
            rotulo('QUANTITY'),
            { tipo = 'linha', espaco = 8,
                { tipo = 'entrada', id = 'qtd', valor = '1', largura = 110, altura = 52, max = 4, fundo = LADRILHO, fonte = 'display', tamanho = 26 },
                { tipo = 'botao', texto = 'DROP ON GROUND', acao = 'inv_largar', largura = 252, altura = 52, fonte = 'forte', tamanho = 15, fundo = LADRILHO, cor = BRANCO },
            },
        }
        for i = 1, math.min(3, #perto) do
            painel[#painel + 1] = { tipo = 'botao', texto = ('GIVE TO %s'):format(tostring(perto[i].nome):upper()), acao = 'inv_dar',
                dados = { alvo = perto[i].id }, altura = 52, fonte = 'forte', tamanho = 15, fundo = LADRILHO, cor = BRANCO }
        end
        local at = { tipo = 'linha', espaco = 8 }
        for i = 1, 5 do
            at[#at + 1] = { tipo = 'botao', texto = tostring(i), acao = 'inv_atalho', dados = { slot = i }, largura = 66, altura = 48,
                fonte = 'display', tamanho = 24, fundo = atalhos[i] == it.item and OURO_BOTAO or LADRILHO, cor = atalhos[i] == it.item and ESCURO_TXT or BRANCO }
        end
        painel[#painel + 1] = rotulo('KEYBOARD SHORTCUT')
        painel[#painel + 1] = at
        meio[#meio + 1] = { tipo = 'espaco', altura = 40 }
        meio[#meio + 1] = painel
    end

    local direita = { tipo = 'coluna', largura = 552, altura = 740, espaco = 12,
        cabecalho('G', 'ON THE GROUND', 'Near you', tostring(#chao), ' nearby'),
        barra(0, 552, 4, OURO),
    }
    if #perto == 0 then
        direita[#direita + 1] = { tipo = 'linha', largura = 552, altura = 64, fundo = '#ffffff08', { tipo = 'espaco', largura = 18 },
            txt('Nobody nearby to give items to.', 15, SUAVE) }
    end
    direita[#direita + 1] = grade(chao, math.max(N_GRADE, math.ceil(#chao / 5) * 5), 5, function(x)
        return ladrilho(x, 'inv_pegar', x and { id = x.id }, false)
    end, 'chao', 5)

    local nome = identidade and ((identidade.nome or '') .. ' ' .. (identidade.sobrenome or '')):upper() or ''
    return {
        tipo = 'coluna', posicao = 'centro', largura = 9000, altura = 1080, padding = 56, fundo = FUNDO_TELA, esc = 'inv_fechar', alinhar = 'centro',
        { tipo = 'linha', esquerda, { tipo = 'espaco', estica = true }, meio, { tipo = 'espaco', estica = true }, direita },
        { tipo = 'espaco', estica = true },
        { tipo = 'linha', { tipo = 'espaco', estica = true }, notaNaTela(), { tipo = 'espaco', estica = true } },
        { tipo = 'espaco', altura = 12 },
        txt(nome, 46, BRANCO, 'display'),
        txt(('Passport %s · Wallet %s'):format(tostring(personagem or '-'), dinheiro(hudDados and hudDados.carteira)), 15, SUAVE),
        { tipo = 'espaco', altura = 18 },
        dicas({ { 'CLICK', 'Select' }, { 'DOUBLE CLICK', 'Use' }, { '1 TO 5', 'Shortcut' }, { 'ESC', 'Close' } }),
    }
end

-- ---------- banco ----------
local abas = { { 'depositar', 'DEPOSIT', 172 }, { 'sacar', 'WITHDRAW', 204 }, { 'transferir', 'TRANSFER', 192 } }
local function telaBanco()
    local d = bancoDados or {}
    local tabs = { tipo = 'linha', espaco = 30 }
    for _, a in ipairs(abas) do
        local ativa = banco.aba == a[1]
        tabs[#tabs + 1] = { tipo = 'coluna', espaco = 4, largura = a[3],
            { tipo = 'botao', texto = a[2], acao = 'banco_aba', dados = { aba = a[1] }, largura = a[3], altura = 56, fonte = 'display', tamanho = 42,
                fundo = '#00000001', cor = ativa and BRANCO or '#77736b' },
            { tipo = 'espaco', largura = a[3], altura = 4, fundo = ativa and OURO or '#00000000' } }
    end
    local nomeAba = banco.aba == 'sacar' and 'WITHDRAW' or banco.aba == 'transferir' and 'TRANSFER' or 'DEPOSIT'
    local esquerda = { tipo = 'coluna', largura = 560, altura = 860, espaco = 12,
        { tipo = 'linha', espaco = 14, rotulo(tostring(d.agencia or ''):upper(), OURO), rotulo(('ACCOUNT NO. %s'):format(tostring(d.conta or ''))) },
        { tipo = 'espaco', altura = 24 },
        rotulo('BALANCE'),
        { tipo = 'linha', espaco = 10, txt('$', 64, OURO, 'display'), txt(semCifrao(d.banco), 150, BRANCO, 'display') },
        { tipo = 'linha', espaco = 14, rotulo('IN WALLET'), txt(dinheiro(d.carteira), 34, BRANCO, 'display') },
        { tipo = 'espaco', altura = 30 },
        tabs,
        { tipo = 'espaco', altura = 6 },
        rotulo('AMOUNT'),
        { tipo = 'entrada', id = 'valor', valor = banco.valor, dica = '$ 0', max = 10, altura = 80, fundo = LADRILHO, fonte = 'display', tamanho = 40, acao = 'banco_ok' },
    }
    if banco.aba == 'transferir' then
        esquerda[#esquerda + 1] = rotulo('DESTINATION ACCOUNT')
        esquerda[#esquerda + 1] = { tipo = 'entrada', id = 'conta', dica = 'Account no.', max = 10, altura = 56, fundo = LADRILHO, tamanho = 20, acao = 'banco_ok' }
    end
    local rap = { tipo = 'linha', espaco = 8 }
    for _, v in ipairs({ { '+ 100', 100 }, { '+ 500', 500 }, { '+ 1,000', 1000 }, { 'ALL', 'tudo' } }) do
        rap[#rap + 1] = { tipo = 'botao', texto = v[1], acao = 'banco_rapido', dados = { v = v[2] }, largura = 134, altura = 44, fonte = 'forte', tamanho = 14, fundo = LADRILHO, cor = BRANCO }
    end
    esquerda[#esquerda + 1] = rap
    esquerda[#esquerda + 1] = { tipo = 'botao', texto = nomeAba, acao = 'banco_ok', altura = 80, fonte = 'display', tamanho = 38, fundo = OURO_BOTAO, cor = ESCURO_TXT }

    local direita = { tipo = 'coluna', largura = 500, altura = 860,
        rotulo('STATEMENT', OURO), { tipo = 'espaco', altura = 14 }, { tipo = 'espaco', largura = 500, altura = 1, fundo = '#ffffff24' } }
    local ex = d.extrato or {}
    if #ex == 0 then
        direita[#direita + 1] = { tipo = 'espaco', altura = 18 }
        direita[#direita + 1] = txt('No transactions yet.', 16, SUAVE)
    end
    -- v158b: o extrato inteiro, rolando
    local extrato = { tipo = 'rolagem', id = 'extrato', largura = 512, altura = 8 * 67 }
    direita[#direita + 1] = extrato
    for i = 1, #ex do
        local e = ex[i]
        local v = tonumber(e.valor) or 0
        extrato[#extrato + 1] = { tipo = 'linha', largura = 500, altura = 66,
            txt(tostring(e.detalhe or ''), 16, BRANCO),
            { tipo = 'espaco', estica = true },
            txt((v > 0 and '+ ' or '- ') .. dinheiro(math.abs(v)), 28, v > 0 and OURO or BRANCO, 'display') }
        extrato[#extrato + 1] = { tipo = 'espaco', largura = 500, altura = 1, fundo = '#ffffff1a' }
    end
    return {
        tipo = 'coluna', posicao = 'centro', largura = 9000, altura = 1080, padding = 56, fundo = FUNDO_TELA, esc = 'banco_fechar',
        { tipo = 'espaco', altura = 60 },
        { tipo = 'linha', esquerda, { tipo = 'espaco', estica = true }, direita },
        { tipo = 'espaco', estica = true },
        { tipo = 'linha', dicas({ { 'TAB', 'Next field' }, { 'ENTER', 'Confirm' }, { 'ESC', 'Close' } }), { tipo = 'espaco', estica = true }, notaNaTela() },
    }
end

-- ---------- abrir e fechar ----------
abrir = function(tela)
    if not temUi then return end
    SetUi('rp_' .. tela, tela == 'inventario' and telaInventario() or telaBanco())
    if aberto ~= tela then
        aberto = tela
        SetNuiFocus(true, true)
        desenharHud()
        desenharDica()
        desenharAvisos()
    end
end
local function fechar()
    if not aberto then return end
    RemoveUi('rp_' .. aberto)
    aberto = nil
    SetNuiFocus(false, false)
    desenharHud()
    desenharDica()
    desenharAvisos()
end

-- ---------- servidor -> telas ----------
RegisterNetEvent('rp:entrou', function(d)
    jogando = true
    personagem = type(d) == 'table' and d.id or personagem
    identidade = type(d) == 'table' and d or identidade
    carregarAtalhos()
    -- as três telas fixas, nesta ordem, antes de qualquer menu
    desenharHud()
    desenharAvisos()
    desenharDica()
end)
-- multiSIX: dano/cura dos scripts entra no personagem do jogo
RegisterNetEvent('rp:vidaMudar', function(n)
    if SixmDamage then SixmDamage(tonumber(n) or 0) end
end)
-- a vida do jogo muda (tiro, queda, comida): o HUD acompanha e o servidor guarda
CreateThread(function()
    local ultima = nil
    while true do
        Wait(250)
        local v = SixmGetHealth and SixmGetHealth() or nil
        if v and v ~= ultima then
            local antes = ultima
            ultima = v
            if jogando then desenharHud() end
            if antes == nil or math.abs(v - antes) >= 2 then TriggerServerEvent('rp:vidaJogo', v) end
        end
    end
end)
RegisterNetEvent('rp:hud', function(d)
    hudDados = type(d) == 'table' and d or hudDados
    if hudDados and hudDados.personagem and hudDados.personagem ~= personagem then
        personagem = hudDados.personagem
        carregarAtalhos()
    end
    desenharHud()
end)
RegisterNetEvent('rp:notify', function(d)
    d = type(d) == 'table' and d or {}
    notificar(d.tipo, d.texto)
end)
RegisterNetEvent('rp:anuncio', function(d)
    d = type(d) == 'table' and d or {}
    if not jogando then
        TriggerEvent('chat:addMessage', { args = { 'Announcement', tostring(d.texto or '') } })
        return
    end
    anuncioAtual = { texto = d.texto, por = d.por, ate = GetGameTimer() + 9000 }
    desenharAvisos()
end)
RegisterNetEvent('rp:inv', function(d)
    if not jogando or type(d) ~= 'table' then return end
    inv.dados = d
    if not itemSel() then inv.sel = nil end
    if d.abrir and not aberto then abrir('inventario')
    elseif aberto == 'inventario' then abrir('inventario') end
end)
RegisterNetEvent('rp:banco', function(d)
    if not jogando or type(d) ~= 'table' then return end
    if d.fechar then if aberto == 'banco' then fechar() end return end
    bancoDados = d
    if d.abrir and not aberto then abrir('banco')
    elseif aberto == 'banco' then abrir('banco') end
end)

-- os avisos somem sozinhos
CreateThread(function()
    while true do
        Wait(250)
        local agora, mudou = GetGameTimer(), false
        for i = #notas, 1, -1 do
            if notas[i].ate <= agora then table.remove(notas, i); mudou = true end
        end
        if anuncioAtual and anuncioAtual.ate <= agora then anuncioAtual = nil; mudou = true end
        if mudou then
            desenharAvisos()
            if aberto then abrir(aberto) end
        end
    end
end)

-- ---------- telas -> servidor ----------
local function qtdDe(d, maximo)
    local n = math.floor(tonumber(d.valores and d.valores.qtd) or 1)
    return math.max(1, math.min(maximo or n, n))
end

if RegisterNuiCallback then
    RegisterNuiCallback('inv_fechar', function() if aberto == 'inventario' then fechar() end end)
    RegisterNuiCallback('inv_sel', function(d)
        local item = d.dados and d.dados.item
        if item and item == inv.sel then
            -- escolher de novo o mesmo item (2 cliques / Enter de novo) usa
            local it = itemSel()
            if it and it.usavel then TriggerServerEvent('rp:inv:usar', it.item) end
            return
        end
        inv.sel = item or inv.sel
        abrir('inventario')
    end)
    RegisterNuiCallback('inv_usar', function()
        local it = itemSel()
        if it then TriggerServerEvent('rp:inv:usar', it.item) end
    end)
    RegisterNuiCallback('inv_largar', function(d)
        local it = itemSel()
        if it then TriggerServerEvent('rp:inv:largar', it.item, qtdDe(d, tonumber(it.qtd))) end
    end)
    RegisterNuiCallback('inv_dar', function(d)
        local it = itemSel()
        local alvo = d.dados and tonumber(d.dados.alvo)
        if it and alvo then TriggerServerEvent('rp:inv:dar', it.item, qtdDe(d, tonumber(it.qtd)), alvo) end
    end)
    RegisterNuiCallback('inv_pegar', function(d)
        local id = d.dados and tonumber(d.dados.id)
        if id then TriggerServerEvent('rp:inv:pegar', id) end
    end)
    RegisterNuiCallback('inv_atalho', function(d)
        local it, slot = itemSel(), d.dados and tonumber(d.dados.slot)
        if not it or not slot or slot < 1 or slot > 5 then return end
        if atalhos[slot] == it.item then
            atalhos[slot] = nil -- apertar de novo tira
        else
            for i = 1, 5 do if atalhos[i] == it.item then atalhos[i] = nil end end
            atalhos[slot] = it.item
        end
        salvarAtalhos()
        abrir('inventario')
        desenharHud()
    end)
    local function valor(d) return tonumber((tostring(d.valores and d.valores.valor or ''):gsub('[^%d]', ''))) end
    RegisterNuiCallback('banco_fechar', function() if aberto == 'banco' then fechar() end end)
    RegisterNuiCallback('banco_aba', function(d)
        banco.aba = d.dados and d.dados.aba or 'depositar'
        abrir('banco')
    end)
    RegisterNuiCallback('banco_rapido', function(d)
        local b = bancoDados or {}
        local teto = banco.aba == 'depositar' and (tonumber(b.carteira) or 0) or (tonumber(b.banco) or 0)
        local v = d.dados and d.dados.v
        local novo = v == 'tudo' and teto or math.min(teto, (valor(d) or 0) + (tonumber(v) or 0))
        banco.valor = novo > 0 and tostring(math.floor(novo)) or ''
        abrir('banco')
    end)
    RegisterNuiCallback('banco_ok', function(d)
        local v = valor(d)
        if banco.aba == 'sacar' then TriggerServerEvent('rp:banco:sacar', v)
        elseif banco.aba == 'transferir' then TriggerServerEvent('rp:banco:transferir', tonumber(d.valores and d.valores.conta), v)
        else TriggerServerEvent('rp:banco:depositar', v) end
        banco.valor = ''
    end)
    -- nomes antigos (v120c), se algum recurso chamar
    RegisterNuiCallback('banco_depositar', function(d) TriggerServerEvent('rp:banco:depositar', valor(d)) end)
    RegisterNuiCallback('banco_sacar', function(d) TriggerServerEvent('rp:banco:sacar', valor(d)) end)
    RegisterNuiCallback('banco_transferir', function(d)
        TriggerServerEvent('rp:banco:transferir', tonumber(d.valores and d.valores.conta), valor(d))
    end)
end

-- ---------- teclas ----------
RegisterCommand('inventario', function()
    if jogando and not aberto then TriggerServerEvent('rp:inv:abrir') end
end)
RegisterKeyMapping('inventario', 'Open inventory', 'keyboard', 'I')

for i = 1, 5 do
    RegisterCommand('atalho' .. i, function()
        if jogando and not aberto and atalhos[i] then TriggerServerEvent('rp:inv:usar', atalhos[i]) end
    end)
    RegisterKeyMapping('atalho' .. i, 'Quick access ' .. i, 'keyboard', tostring(i))
end

local bancoPerto = nil
RegisterCommand('usarbanco', function()
    if jogando and not aberto and bancoPerto then TriggerServerEvent('rp:banco:abrir') end
end)
RegisterKeyMapping('usarbanco', 'Use the bank', 'keyboard', 'E')

-- dica "[E] Banco" quando chega perto de um ponto de Config.bancos
CreateThread(function()
    while true do
        Wait(400)
        if jogando then
            local c = GetEntityCoords(PlayerPedId())
            local i, b = Regras.bancoPerto({ x = c.x, y = c.y, z = c.z }, Config.bancos, Config.distanciaBanco)
            if i ~= bancoPerto then
                bancoPerto = i
                dicaAtual = b and { tecla = 'E', texto = b.nome } or nil
                desenharDica()
            end
        end
    end
end)
