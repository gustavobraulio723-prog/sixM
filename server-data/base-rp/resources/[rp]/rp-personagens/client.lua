-- Tela de personagens da Base RP, nativa (SetUi + SetNuiFocus + RegisterNuiCallback; docs/scripts-nui.md).
-- O servidor (rp-base/server/personagens.lua) manda 'rp:personagens' {lista, max, erro} e decide tudo;
-- aqui só mostra a lista, cria e escolhe. Tab passa de um campo para o outro, Enter confirma, setas na lista.
local TELA = 'rp_personagens'
-- linguagem plus-a (design/plus-a, aprovada): ouro, preto quente, Archivo Black Italic nos títulos
local OURO, BRANCO, SUAVE, APAGADO, ERRO = '#e2b95f', '#f3efe6', '#96938c', '#5b5853', '#ff6a55'
local estado = { lista = {}, max = 3, erro = nil, sexo = 'M', modo = nil, sel = nil } -- modo 'selecao' | 'criacao'; sel = id escolhido
-- v157: corpo OTHER: estado.modelo = id do catálogo de peds do multiSIX (SixmPedCatalog) escolhido na criação (nil = Jason/Lucia)
local jogando, aberta = false, false
local temUi = SetUi ~= nil
-- câmera da entrada (multiSIX camera.rs; config no rp-base/config.lua). Sem a função no cliente = sem câmera.
local temCamera = SixmCameraCinematic ~= nil
local cinema = false -- câmera de cinema NA TELA (conferida pelo cliente): só então o fundo fica transparente para a cidade aparecer
local temNaTela = SixmCameraOnScreen ~= nil
local escolhendo = 0 -- GetGameTimer() do último pedido de entrar/criar (trava clique duplo até a resposta)

local function dinheiro(v)
    local s = tostring(math.floor(tonumber(v) or 0))
    local r = s:reverse():gsub('(%d%d%d)', '%1.'):reverse()
    return '$ ' .. r:gsub('^%.', '')
end

-- maiúsculas com acento: o string.upper do Lua não mexe em á, ç, õ... (cada recurso tem o seu Lua; só vale aqui)
do
    local upper0 = string.upper
    local ACENTOS = { ['á'] = 'Á', ['à'] = 'À', ['â'] = 'Â', ['ã'] = 'Ã', ['é'] = 'É', ['ê'] = 'Ê', ['í'] = 'Í', ['ó'] = 'Ó',
        ['ô'] = 'Ô', ['õ'] = 'Õ', ['ú'] = 'Ú', ['ü'] = 'Ü', ['ç'] = 'Ç' }
    string.upper = function(s) return (upper0(s):gsub('\xC3[\x80-\xBF]', function(c) return ACENTOS[c] or c end)) end
end
-- v156: desenho do Ian (selecao.png / criacao.png), em ouro: coluna na esquerda (título, subtítulo, cartões de campo com
-- borda fina, o escolhido com borda de ouro, CONFIRMAR largo com letras espaçadas), faixa de ouro na beirada, a palavra
-- PERSONAGEM enorme só no contorno no fundo, traços diagonais de ouro na direita e o logotipo do multiSIX. Na direita
-- aparece o JOGO: o palco (o seu personagem parado, a câmera olhando para ele) ou a câmera de cinema.
local OURO_BOTAO, ESCURO_TXT, CINZA, BORDA, CAMPO = '#d9ad55', '#0d0b08', '#9a968e', '#ffffff38', '#0000004d'

-- v157: catálogo dos corpos OTHER (peds comuns do jogo, multiSIX npc_catalogo.rs): { id, label, sexo, hash, foto }
local temOutro = SixmPedCatalog ~= nil and SixmStagePed ~= nil and SixmSetPlayerModel ~= nil
local catalogo, porId = {}, {}
local function carregarCatalogo()
    if not temOutro then return end
    catalogo, porId = SixmPedCatalog() or {}, {}
    for _, m in ipairs(catalogo) do porId[m.id] = m end
end
local function rotuloModelo(id)
    if not porId[id] and #catalogo == 0 then carregarCatalogo() end
    local m = porId[id]
    return m and m.label or tostring(id)
end
local function curto(s, n) s = tostring(s) return #s > n and (s:sub(1, n - 3) .. '...') or s end
local function corpoNome(p)
    if p.modelo then return curto(rotuloModelo(p.modelo):upper(), 20) end
    return p.sexo == 'F' and 'LUCIA' or 'JASON'
end

local function cartaoPersonagem(p)
    local sel = estado.sel == p.id
    return { tipo = 'coluna', acao = 'rpp_sel', dados = { id = p.id }, largura = 404, altura = 78, padding = 16, espaco = 3, raio = 6,
        fundo = CAMPO, borda = sel and OURO or BORDA, borda_largura = sel and 1.5 or 1, borda_foco = sel and OURO or '#e2b95f99',
        { tipo = 'linha', largura = 372,
            { tipo = 'texto', texto = 'NAME/ID', tamanho = 14, cor = CINZA },
            { tipo = 'espaco', estica = true },
            { tipo = 'texto', texto = ('%s · %d YEARS'):format(corpoNome(p), tonumber(p.idade) or 0), tamanho = 12, cor = '#77736b' },
        },
        { tipo = 'linha', espaco = 7,
            { tipo = 'texto', texto = ((p.nome or '') .. ' ' .. (p.sobrenome or '')):upper(), tamanho = 20, cor = BRANCO },
            { tipo = 'texto', texto = '#' .. tostring(p.id), tamanho = 20, cor = OURO },
        },
    }
end

local function cartaoNovo()
    return { tipo = 'coluna', acao = 'rpp_novo', largura = 404, altura = 78, padding = 16, espaco = 3, raio = 6,
        fundo = '#00000026', borda = '#ffffff1f', borda_foco = '#e2b95f99',
        { tipo = 'texto', texto = 'FREE SLOT', tamanho = 14, cor = '#77736b' },
        { tipo = 'linha', espaco = 7, { tipo = 'texto', texto = '+', tamanho = 20, cor = OURO }, { tipo = 'texto', texto = 'CREATE CHARACTER', tamanho = 20, cor = CINZA } },
    }
end

local function campo(id, rotulo, dica, max, acao)
    return { tipo = 'entrada', id = id, rotulo = rotulo, dica = dica, max = max, acao = acao, largura = 404, altura = 78, raio = 6,
        fundo = CAMPO, borda = BORDA, borda_foco = OURO, tamanho = 20 }
end

local function corpo(s, nome)
    local sel = estado.sexo == s and not estado.modelo
    return { tipo = 'botao', texto = nome, acao = 'rpp_sexo', dados = { s = s }, largura = temOutro and 129 or 198, altura = 56, raio = 6, fonte = 'forte', tamanho = 15,
        espacamento = 6, fundo = sel and '#e2b95f1f' or CAMPO, borda = sel and OURO or BORDA, borda_foco = OURO, cor = sel and OURO or BRANCO }
end

-- v157: terceiro corpo: OTHER abre a grade com os peds do jogo
local function corpoOutro()
    local sel = estado.modelo ~= nil
    return { tipo = 'botao', texto = 'OTHER', acao = 'rpp_outro', largura = 129, altura = 56, raio = 6, fonte = 'forte', tamanho = 15,
        espacamento = 6, fundo = sel and '#e2b95f1f' or CAMPO, borda = sel and OURO or BORDA, borda_foco = OURO, cor = sel and OURO or BRANCO }
end

local function confirmar(acao)
    return { tipo = 'botao', texto = 'CONFIRM', acao = acao, largura = 404, altura = 78, raio = 6, fonte = 'forte', tamanho = 22,
        espacamento = 25, fundo = OURO_BOTAO, cor = ESCURO_TXT, brilho = 10 }
end

local function coluna()
    local criando = estado.modo == 'criacao'
    local c = { tipo = 'coluna', largura = 404, espaco = 8, posicao = 'topo-esquerda', x = 88, y = criando and 330 or 292,
        { tipo = 'texto', texto = criando and 'CREATION' or 'SELECTION', tamanho = 44, cor = BRANCO },
        { tipo = 'texto', texto = criando and 'CREATE YOUR CHARACTER BELOW' or 'SELECT YOUR CHARACTER BELOW', tamanho = 20, cor = CINZA },
        { tipo = 'espaco', altura = 12 },
    }
    if criando then
        if #estado.lista >= estado.max then
            c[#c + 1] = { tipo = 'texto', texto = 'You have used all your character slots.', tamanho = 17, cor = CINZA, largura = 404 }
        else
            c[#c + 1] = campo('nome', 'FIRST NAME', 'e.g. Rafael', 20)
            c[#c + 1] = campo('sobrenome', 'LAST NAME', 'e.g. Moura', 20)
            c[#c + 1] = campo('idade', 'AGE', 'e.g. 24', 2, 'rpp_criar')
            if temOutro then
                c[#c + 1] = { tipo = 'linha', espaco = 8, corpo('M', 'JASON'), corpo('F', 'LUCIA'), corpoOutro() }
                if estado.modelo then
                    c[#c + 1] = { tipo = 'texto', texto = 'BODY: ' .. curto(rotuloModelo(estado.modelo):upper(), 30), tamanho = 14, cor = OURO, largura = 404 }
                end
            else
                c[#c + 1] = { tipo = 'linha', espaco = 8, corpo('M', 'JASON'), corpo('F', 'LUCIA') }
            end
            c[#c + 1] = confirmar('rpp_criar')
        end
        if #estado.lista > 0 then
            c[#c + 1] = { tipo = 'botao', texto = 'BACK TO SELECTION', acao = 'rpp_voltar', largura = 404, altura = 40, fundo = '#00000000',
                cor = CINZA, fonte = 'forte', tamanho = 13, espacamento = 3 }
        end
    else
        -- v158b: a lista rola (roda do mouse) quando passa de 5 cartões
        local cartoes = {}
        for _, p in ipairs(estado.lista) do cartoes[#cartoes + 1] = cartaoPersonagem(p) end
        if #estado.lista < estado.max then cartoes[#cartoes + 1] = cartaoNovo() end
        local rol = { tipo = 'rolagem', id = 'personagens', largura = 416, altura = math.min(#cartoes, 5) * 86 - 8, espaco = 8 }
        for i, x in ipairs(cartoes) do rol[i] = x end
        c[#c + 1] = rol
        c[#c + 1] = confirmar('rpp_confirmar')
    end
    if estado.erro then c[#c + 1] = { tipo = 'texto', texto = estado.erro, cor = ERRO, tamanho = 16, largura = 404 } end
    return c
end

-- v157: grade OTHER: os peds do jogo, 5 por linha, com a foto do rosto (multiSIX tira no jogo e guarda em
-- mods\sixm-cache\rostos). Clicar mostra o ped no palco; USE THIS BODY escolhe.
-- v158b: sem páginas: a grade ROLA (roda do mouse / barrinha de ouro) e carrega mais linhas perto do fim; as fotos só
-- são lidas quando a linha aparece na tela
local grade = nil -- { mostrar = quantos, filtro ('all' | 'M' | 'F'), sel = id, status = texto, fotos = texto }
local COLS, LOTE = 5, 30
local fotografando = false
local fotosLote = false -- v159b: TAKE MISSING PHOTOS andando (cliques nos peds esperam)
local fotosCancelar = false -- v159b: BACK / entrar no meio das fotos
local function filtrados()
    local l = {}
    for _, m in ipairs(catalogo) do
        if grade.filtro == 'all' or m.sexo == grade.filtro then l[#l + 1] = m end
    end
    return l
end
-- os carregados até agora (a rolagem pede mais com 'rpp_npc_mais') e o total
local function visiveis()
    local l = filtrados()
    grade.mostrar = math.max(LOTE, math.min(#l, grade.mostrar or LOTE))
    local r = {}
    for i = 1, math.min(#l, grade.mostrar) do r[#r + 1] = l[i] end
    return r, #l
end

local function cartaoNpc(m)
    local sel = grade.sel == m.id
    local foto
    if m.foto then
        foto = { tipo = 'imagem', imagem = 'rosto:' .. m.id, largura = 142, altura = 142 }
    else
        foto = { tipo = 'coluna', largura = 142, altura = 142, fundo = '#ffffff08', padding = 12, espaco = 4,
            { tipo = 'texto', texto = m.sexo == 'F' and 'FEMALE' or 'MALE', tamanho = 12, cor = APAGADO },
            { tipo = 'texto', texto = 'NO PHOTO YET', tamanho = 11, cor = APAGADO } }
    end
    return { tipo = 'coluna', acao = 'rpp_npc', dados = { id = m.id }, largura = 150, altura = 196, padding = 4, espaco = 6, raio = 6,
        fundo = CAMPO, borda = sel and OURO or BORDA, borda_largura = sel and 1.5 or 1, borda_foco = sel and OURO or '#e2b95f99',
        foto,
        { tipo = 'texto', texto = curto(m.label:upper(), 22), tamanho = 11, cor = sel and OURO or BRANCO, largura = 142 },
    }
end

local function botaoPeq(texto, acao, dados, largura, ligado, desligado)
    return { tipo = 'botao', texto = texto, acao = acao, dados = dados, largura = largura or 120, altura = 36, raio = 6, fonte = 'forte',
        tamanho = 12, espacamento = 2, desligado = desligado, fundo = ligado and '#e2b95f1f' or CAMPO, borda = ligado and OURO or BORDA,
        borda_foco = OURO, cor = ligado and OURO or BRANCO }
end

local function colunaGrade()
    local itens, total = visiveis()
    local c = { tipo = 'coluna', largura = 810, espaco = 10, posicao = 'topo-esquerda', x = 88, y = 120,
        { tipo = 'texto', texto = 'OTHER', tamanho = 44, cor = BRANCO },
        { tipo = 'texto', texto = 'PICK ANY PERSON FROM THE CITY AS YOUR BODY', tamanho = 20, cor = CINZA },
        { tipo = 'linha', largura = 790, espaco = 8,
            botaoPeq('ALL', 'rpp_npc_filtro', { f = 'all' }, 90, grade.filtro == 'all'),
            botaoPeq('MALE', 'rpp_npc_filtro', { f = 'M' }, 90, grade.filtro == 'M'),
            botaoPeq('FEMALE', 'rpp_npc_filtro', { f = 'F' }, 100, grade.filtro == 'F'),
            { tipo = 'espaco', estica = true },
            { tipo = 'texto', texto = ('%d PEOPLE · SCROLL TO SEE MORE'):format(total), tamanho = 13, cor = CINZA },
        },
    }
    -- a grade rola; `acao` = perto do fim, carrega mais um lote; `id` muda com o filtro (volta ao topo)
    local rol = { tipo = 'rolagem', id = 'npc:' .. grade.filtro, largura = 812, altura = 600, espaco = 10, acao = 'rpp_npc_mais' }
    for l = 0, math.ceil(#itens / COLS) - 1 do
        local linha = { tipo = 'linha', espaco = 10 }
        for k = 1, COLS do
            local m = itens[l * COLS + k]
            if m then linha[#linha + 1] = cartaoNpc(m) end
        end
        if #linha > 0 then rol[#rol + 1] = linha end
    end
    c[#c + 1] = rol
    local podeFoto = SixmPedPhotoAvailable and SixmPedPhotoAvailable()
    c[#c + 1] = { tipo = 'linha', largura = 790, espaco = 8,
        { tipo = 'espaco', estica = true },
        podeFoto and botaoPeq('TAKE MISSING PHOTOS', 'rpp_npc_fotos', nil, 220, false, fotografando) or nil,
    }
    local info = grade.status or (grade.sel and 'Loading...' or 'Click a person to see them on the right.')
    c[#c + 1] = { tipo = 'texto', texto = info, tamanho = 15, cor = grade.falhou and ERRO or CINZA, largura = 790 }
    c[#c + 1] = { tipo = 'texto', texto = grade.fotos or (podeFoto
        and 'Photos are taken in the game the first time you look at someone, then kept.'
        or 'Face photos are not available in this game session (needs the 6M VODKA update); you still see each person on the right.'),
        tamanho = 13, cor = APAGADO, largura = 790 }
    c[#c + 1] = { tipo = 'linha', espaco = 8,
        { tipo = 'botao', texto = 'USE THIS BODY', acao = 'rpp_npc_usar', largura = 404, altura = 64, raio = 6, fonte = 'forte', tamanho = 20,
            espacamento = 12, fundo = OURO_BOTAO, cor = ESCURO_TXT, brilho = 10, desligado = not grade.pronto },
        { tipo = 'botao', texto = 'BACK', acao = 'rpp_npc_voltar', largura = 140, altura = 64, raio = 6, fundo = '#00000000',
            cor = CINZA, fonte = 'forte', tamanho = 14, espacamento = 3, borda = BORDA },
    }
    return c
end

local function tela()
    local criando = estado.modo == 'criacao'
    local t = { tipo = 'camada', posicao = 'topo-esquerda', largura = 9000, altura = 1080,
        esc = grade and 'rpp_npc_voltar' or (criando and 'rpp_voltar' or nil) }
    -- v159b: fundo em degradê que some: escuro atrás da coluna, transparente antes do personagem (ele fica bem visível na
    -- direita, em qualquer largura de tela: a camada é 9000 de largura e o degradê é medido da esquerda). Sem a câmera do
    -- 6M na tela (o jogo mostraria outro lugar), tudo escuro como antes.
    local largo = grade and 900 or 520
    if cinema then
        t[#t + 1] = { tipo = 'espaco', largura = largo, altura = 1080, fundo = '#050404e0' }
        t[#t + 1] = { tipo = 'espaco', largura = 600, altura = 1080, x = largo, fundo = '#050404e0', fundo_fim = '#05040400' }
    else
        t[#t + 1] = { tipo = 'espaco', largura = 9000, altura = 1080, fundo = '#070605f2' }
    end
    t[#t + 1] = { tipo = 'espaco', largura = largo + 600, altura = 360, posicao = 'baixo-esquerda', fundo = '#e2b95f00', fundo_fim = '#e2b95f12', gradiente = 'vertical' }
    t[#t + 1] = { tipo = 'texto', texto = 'CHARACTER', tamanho = 252, fonte = 'forte', contorno = 2, cor = '#ffffff0b', x = 26, y = -26 }
    -- v159b: traços de ouro do lado esquerdo, pequenos e finos (antes: grandes na direita, por cima do personagem)
    t[#t + 1] = { tipo = 'diagonal', largura = 40, altura = 170, posicao = 'baixo-esquerda', x = 26, y = -40, cor = '#e2b95f8c', grossura = 1 }
    t[#t + 1] = { tipo = 'diagonal', largura = 28, altura = 118, posicao = 'baixo-esquerda', x = 50, y = -40, cor = '#e2b95f59', grossura = 1 }
    -- faixa de ouro na beirada
    t[#t + 1] = { tipo = 'espaco', largura = 10, altura = 1080, fundo = '#e2b95f55', fundo_fim = OURO, gradiente = 'vertical' }
    -- logotipo pequeno em cima da coluna (o único: v159b tirou o grande do meio)
    if grade then
        t[#t + 1] = colunaGrade()
    else
        t[#t + 1] = { tipo = 'imagem', imagem = 'logo', largura = 400, x = 80, y = 100 }
        t[#t + 1] = coluna()
    end
    return t
end

-- v156b: abertura: véu escuro por ~1,7 s; depois ele some devagar (0,8 s) e mostra o personagem no palco. (O jogo por trás
-- não é desfocado de verdade: nenhuma nativa de desfoque da tela conferida nesta versão; o véu é nosso, por cima.)
-- v159b: SEM o logotipo grande no meio (pedido do dono; o v159c deixou o véu preso na tela porque o cliente dizia
-- "carregando" para sempre: arrumado no multiSIX, e aqui o véu nunca fica mais que VEU_MAX_MS depois da tela pronta).
local palcoAtivo = false
local palcoPedido = nil -- v157b: ponto do palco esperando a tela de verdade aparecer (carregamento e abertura acabados)
local VEU = 'rp_personagens_veu'
local veuFeito, veuDesde, veuSaiu, veuPronta = false, nil, false, nil
local carregandoVisto = false -- v158b: a tela de carregamento do 6M esteve na frente (o véu sai junto com ela)
local VEU_MAX_MS = 20000 -- v159b: com a tela pronta, o véu sai no máximo nisto, mesmo que "carregando" não desligue
local function veu()
    if veuFeito then return end
    veuFeito = true
    SetUi(VEU, { tipo = 'camada', posicao = 'topo-esquerda', largura = 9000, altura = 1080, anima = 'sumir', anima_ms = 800,
        { tipo = 'espaco', largura = 9000, altura = 1080, fundo = '#050404f2' },
    })
end
-- v157b: o véu conta os 1,7 s só quando a tela aparece de verdade (câmera do 6M na tela, palco ligado): antes ele começava
-- junto com o script, ainda embaixo da tela de carregamento, e já tinha sumido quando ela saía
CreateThread(function()
    while true do
        Wait(100)
        if veuFeito and not veuSaiu then
            local pronta = palcoAtivo or (not palcoPedido and (not temNaTela or SixmCameraOnScreen()))
            -- v158b: com a tela de carregamento na frente, tudo se prepara por baixo dela e o véu some (0,8 s) no instante em
            -- que ela sai: nada de espera depois do carregamento. Sem tela de carregamento: o véu fica 1,7 s, como antes.
            local carregando = SixmLoadingScreenActive ~= nil and SixmLoadingScreenActive()
            if carregando then carregandoVisto = true end
            if pronta then veuPronta = veuPronta or GetGameTimer() end
            if jogando then
                veuSaiu = true
            elseif pronta and (not carregando or GetGameTimer() - veuPronta >= VEU_MAX_MS) then
                veuDesde = veuDesde or GetGameTimer()
                if carregandoVisto or GetGameTimer() - veuDesde >= 1700 then
                    veuSaiu = true
                    RemoveUi(VEU)
                end
            end
        end
    end
end)

local function mostrar()
    if not temUi or jogando then return end
    SetUi(TELA, tela())
    veu()
    SetNuiFocus(true, true)
    aberta = true
end

local function fechar()
    if not temUi then return end
    RemoveUi(TELA)
    RemoveUi(VEU)
    if aberta then SetNuiFocus(false, false) end
    aberta = false
end

local function numero(v) return type(v) == 'number' and v == v end

-- câmera de cinema na tela de personagem (o servidor manda Config.cameraEntrada)
local function ligarCinema(c)
    if not temCamera or type(c) ~= 'table' or type(c.centro) ~= 'table' then return end
    local p = c.centro
    if not (numero(p.x) and numero(p.y) and numero(p.z)) then return end
    SixmCameraCinematic(p.x, p.y, p.z, { raio = c.raio, altura = c.altura, fov = c.fov, giro = c.giro, angulo = c.angulo })
    -- v130: o fundo só fica transparente com a NOSSA câmera conferida na tela (SixmCameraOnScreen); antes disso, ou se um
    -- script do jogo tirar a tela dela, fica escuro e a história não aparece por trás. Cliente antigo: como antes.
    if temNaTela then
        cinema = SixmCameraOnScreen()
    else
        cinema = SixmCameraAvailable ~= nil and SixmCameraAvailable() or false
    end
end

-- v130: confere a câmera a cada 500 ms com a tela aberta; muda o fundo só quando ela entra ou sai da tela
CreateThread(function()
    while true do
        Wait(500)
        if aberta and temNaTela and not jogando then
            local agora = SixmCameraOnScreen()
            if agora ~= cinema then
                cinema = agora
                SetUi(TELA, tela())
            end
        end
    end
end)

-- personagem escolhido: desce do céu até onde ele nasceu; sem config/posição, só solta a câmera
local function descer(d)
    if not temCamera then return end
    local p, c = d.pos, d.descida
    if type(c) == 'table' and type(p) == 'table' and numero(p.x) and numero(p.y) and numero(p.z) then
        SixmCameraSwitchDown(p.x, p.y, p.z, { alturas = c.alturas, primeiro = c.primeiro, passo = c.passo, suave = c.suave, fov = c.fov })
    elseif cinema then
        SixmCameraStop(800)
    end
    cinema = false
end

-- v156: palco (Config.palco no rp-base): o personagem parado num lugar e a câmera olhando para ele
local corpoMostrado = nil
local modeloMostrado = nil -- v157: o ped OTHER que aparece no palco (SixmStagePed)
local palcoCfg = nil
local avisouPalco = false

-- câmera do palco: a do config ou `distancia` m na frente dele. O heading é o do /coords (o da memória do personagem,
-- game::read_heading_deg: graus anti-horário a partir do +x), então a frente é (cos, sen), como o carro.rs (`frente`).
local function cameraPalco(log)
    local p = palcoCfg
    if not p then return end
    local a = p.personagem
    if not (numero(a.x) and numero(a.y) and numero(a.z)) then return false end
    local h = math.rad(tonumber(a.heading) or 0.0)
    local dist, alt, lado = tonumber(p.distancia) or 3.2, tonumber(p.altura) or 0.45, tonumber(p.lado) or 0.85
    local cam = p.camera or { x = a.x + math.cos(h) * dist, y = a.y + math.sin(h) * dist, z = a.z + alt }
    local olhar = p.olhar
    if not olhar then
        -- mira um pouco para o lado: ele fica na direita da tela, a coluna na esquerda
        local dx, dy = a.x - cam.x, a.y - cam.y
        local n = math.sqrt(dx * dx + dy * dy)
        if n < 0.01 then n, dx, dy = 1, 0, 1 end
        dx, dy = dx / n, dy / n
        olhar = { x = a.x - dy * lado, y = a.y + dx * lado, z = a.z + 0.3 }
    end
    if log then
        print(('rp-personagens: palco camera (%.2f, %.2f, %.2f) olhando (%.2f, %.2f, %.2f); personagem (%.2f, %.2f, %.2f) heading %.1f')
            :format(cam.x, cam.y, cam.z, olhar.x, olhar.y, olhar.z, a.x, a.y, a.z, tonumber(a.heading) or 0))
    end
    local rx, ry = cam.x - olhar.x, cam.y - olhar.y
    SixmCameraCinematic(olhar.x, olhar.y, olhar.z, { raio = math.sqrt(rx * rx + ry * ry), altura = cam.z - olhar.z,
        angulo = math.deg(math.atan(ry, rx)), giro = 0.0, fov = tonumber(p.fov) or 40.0 })
end

-- v157: câmera da foto do rosto (Config.palco.rosto): de frente, perto. v161b: mira a CABEÇA do ped da prévia
-- (SixmStagePedHead: só quando ele já está no lugar do palco). Sem cabeça: sem foto (o v161c mirava o ponto do palco
-- enquanto o ped estava a 1,5 m dali: 7 de 17 fotos eram só a parede). true = câmera pedida.
local function cameraRosto()
    local p = palcoCfg
    local a, r = p.personagem, type(p.rosto) == 'table' and p.rosto or {}
    if not SixmStagePedHead then return false end
    local cx, cy, cz
    local t0 = GetGameTimer()
    repeat
        cx, cy, cz = SixmStagePedHead()
        if not cx then Wait(100) end
    until cx or jogando or GetGameTimer() - t0 > 4000
    if not cx then return false end
    SixmCameraCinematic(cx, cy, cz, { raio = tonumber(r.distancia) or 1.3, altura = 0.02, angulo = tonumber(a.heading) or 0.0,
        giro = 0.0, fov = tonumber(r.fov) or 30.0 })
    return true
end

local function ligarPalco(p)
    if type(p) ~= 'table' or type(p.personagem) ~= 'table' then
        if not avisouPalco then avisouPalco = true; print('rp-personagens: palco sem coordenadas (Config.palco.personagem); camera de cinema') end
        return false
    end
    if not (temCamera and SixmStage) then print('rp-personagens: cliente sem SixmStage/camera; palco desligado') return false end
    local a = p.personagem
    if not (numero(a.x) and numero(a.y) and numero(a.z)) then return false end
    palcoCfg = p
    cameraPalco(true)
    cinema = temNaTela and SixmCameraOnScreen() or false
    -- v157b: o personagem só vai para o palco quando a câmera do palco já está NA TELA (o carregamento e a abertura da
    -- história acabaram): antes disso a abertura segura o corpo no lugar dela e os dois brigavam
    palcoPedido = a
    return true
end

-- v157b: quem LEVA o personagem ao palco é o servidor (rp:palco:pedir -> SetEntityCoords: teleporte autorizado; um pulo
-- feito só pelo cliente é recusado pelo sync do servidor, que devolvia o jogador -> o vai e volta do v157c). O cliente
-- só congela e acerta o rumo (SixmStage).
local previa
local function tentarPalco()
    if palcoAtivo or not palcoPedido or jogando or not aberta then return end
    if temNaTela and not SixmCameraOnScreen() then return end
    local a = palcoPedido
    if not SixmStage(a.x, a.y, a.z, tonumber(a.heading) or 0.0) then
        print('rp-personagens: SixmStage recusado (veja "palco:" no sixm-client.log)')
        palcoPedido = nil
        return
    end
    palcoAtivo = true
    TriggerServerEvent('rp:palco:pedir')
    print('rp-personagens: palco ligado (camera na tela); pedido ao servidor para levar o personagem')
    previa()
end
local ultimoPedidoPalco = 0
CreateThread(function()
    while true do
        Wait(300)
        tentarPalco()
        -- longe do palco (a troca Jason/Lucia pode pôr o corpo em outro lugar): pede ao servidor de novo, no máximo a cada 3 s
        if palcoAtivo and palcoPedido and GetGameTimer() - ultimoPedidoPalco > 3000 then
            local c, a = GetEntityCoords(PlayerPedId()), palcoPedido
            local dx, dy, dz = c.x - a.x, c.y - a.y, c.z - a.z
            if dx * dx + dy * dy + dz * dz > 2.5 * 2.5 then
                ultimoPedidoPalco = GetGameTimer()
                TriggerServerEvent('rp:palco:pedir')
            end
        end
    end
end)

local function acharSel()
    for _, p in ipairs(estado.lista) do if p.id == estado.sel then return p end end
end
-- no palco o corpo (Jason/Lucia) e a roupa salva seguem o personagem escolhido / o corpo escolhido na criação
-- v157: corpo OTHER: o ped do modelo aparece no lugar do personagem (SixmStagePed); sem roupa (a loja é do Jason/Lucia)
previa = function()
    if not palcoAtivo then return end
    local sexo, id, modelo
    if estado.modo == 'selecao' then
        local p = acharSel()
        if not p then return end
        sexo, id, modelo = p.sexo == 'F' and 'F' or 'M', p.id, p.modelo
    else
        sexo = estado.sexo
        modelo = (grade and grade.sel) or estado.modelo
    end
    if not temOutro then modelo = nil end
    -- v159b: sempre (o multiSIX ignora o pedido igual): o v159c só pedia quando a variável mudava e ela ficava errada
    -- depois das fotos -> o ped da prévia ficava no palco com o jogador invisível
    if SixmStagePed then SixmStagePed(modelo) end
    modeloMostrado = modelo
    if modelo then
        TriggerEvent('rp:roupas:previa', nil) -- roupa de outro personagem que ainda vai chegar não vale mais
        return
    end
    if SixmSetProtagonist and corpoMostrado ~= sexo then
        corpoMostrado = sexo
        SixmSetProtagonist(sexo)
    end
    if id then TriggerEvent('rp:roupas:previa', id) end
end

-- v159b: tira o ped da prévia e mostra o jogador, sempre (BACK, entrar com Jason/Lucia, erro)
local function limparNpc()
    if SixmStagePed then SixmStagePed(nil) end
    modeloMostrado = nil
end

RegisterNetEvent('rp:personagens', function(d)
    if jogando then return end
    escolhendo = 0
    d = type(d) == 'table' and d or {}
    estado.lista, estado.max, estado.erro = d.lista or {}, tonumber(d.max) or 3, d.erro
    if #estado.lista == 0 then estado.modo = 'criacao'
    elseif estado.modo == nil or (estado.modo == 'criacao' and not d.erro) then estado.modo = 'selecao' end
    if not acharSel() then estado.sel = estado.lista[1] and estado.lista[1].id or nil end
    if not temUi then
        TriggerEvent('chat:addMessage', { args = { 'Base', 'This client has no native screens; update multiSIX.' } })
        return
    end
    if not palcoAtivo and not palcoPedido and not ligarPalco(d.palco) then ligarCinema(d.camera) end
    previa()
    mostrar()
    tentarPalco()
end)

RegisterNetEvent('rp:entrou', function(d)
    jogando = true
    grade = nil
    fotosCancelar = true
    escolhendo = 0
    d = type(d) == 'table' and d or {}
    fechar()
    -- solta o personagem do palco e leva para onde ele nasce (a descida começa da câmera do palco)
    local function soltarEDescer()
        if palcoAtivo and SixmStageRelease then
            local p = d.pos
            if type(p) == 'table' then SixmStageRelease(p.x, p.y, p.z, p.heading) else SixmStageRelease() end
        end
        palcoAtivo, palcoPedido = false, nil
        descer(d)
    end
    local function protagonista()
        limparNpc()
        -- multiSIX v137: masculino = Jason, feminino = Lucia (troca do protagonista do jogo)
        if SixmSetProtagonist then SixmSetProtagonist(d.sexo == 'F' and 'F' or 'M') end
    end
    -- v157: corpo OTHER: o ped vira o jogador (ainda no palco); o palco só solta quando a troca acabou
    if type(d.modelo) == 'string' and temOutro and SixmSetPlayerModel(d.modelo) then
        CreateThread(function()
            local t0 = GetGameTimer()
            while GetGameTimer() - t0 < 30000 do
                Wait(200)
                if SixmGetPlayerModel() == d.modelo then break end
                if SixmStagePedStatus(d.modelo) == 'failed' then break end
            end
            if SixmGetPlayerModel() ~= d.modelo then
                local _, why = SixmStagePedStatus(d.modelo)
                print(('rp-personagens: corpo OTHER %s NAO aplicado (%s); usando %s'):format(d.modelo, tostring(why), d.sexo == 'F' and 'Lucia' or 'Jason'))
                protagonista()
                TriggerEvent('chat:addMessage', { args = { 'Base', ('Could not use the chosen body; playing as %s for now.'):format(d.sexo == 'F' and 'Lucia' or 'Jason') } })
            else
                print('rp-personagens: corpo OTHER aplicado: ' .. d.modelo)
                modeloMostrado = nil -- o ped da prévia virou o jogador
            end
            soltarEDescer()
        end)
        return
    end
    if type(d.modelo) == 'string' then
        print('rp-personagens: corpo OTHER nao aplicado (cliente sem SixmSetPlayerModel ou pedido recusado); usando Jason/Lucia')
        if temOutro then
            TriggerEvent('chat:addMessage', { args = { 'Base', ('Could not use the chosen body; playing as %s for now.'):format(d.sexo == 'F' and 'Lucia' or 'Jason') } })
        end
    end
    protagonista()
    soltarEDescer()
end)

-- trava: um pedido por vez (até a resposta do servidor ou 8 s)
local ESPERA_MS = 8000
local function livre()
    if escolhendo ~= 0 and GetGameTimer() - escolhendo < ESPERA_MS then return false end
    escolhendo = GetGameTimer()
    return true
end
-- v159b: o servidor não respondeu em 8 s: destrava COM aviso (antes destravava calado e o clique parecia não fazer nada)
CreateThread(function()
    while true do
        Wait(500)
        if escolhendo ~= 0 and not jogando and GetGameTimer() - escolhendo >= ESPERA_MS then
            escolhendo = 0
            estado.erro = 'The server did not answer. Please try again.'
            if aberta then mostrar() end
        end
    end
end)

local function entrar(id)
    if jogando then return end
    if not id then
        estado.erro = 'Select a character first.'
        if aberta then mostrar() end
        return
    end
    if fotografando or not livre() then return end
    estado.erro = nil
    TriggerServerEvent('rp:escolherPersonagem', tonumber(id))
    if aberta then mostrar() end
end

-- v159b: o mesmo que o servidor confere (rp-base/shared/regras.lua), na hora, sem esperar a resposta
local function validarLocal(v)
    local function limpa(x) return (tostring(x or ''):gsub('^%s+', ''):gsub('%s+$', '')) end
    local n, s = limpa(v.nome), limpa(v.sobrenome)
    if n == '' or s == '' then return nil, 'Fill in first and last name.' end
    if n:find('[%c%p%d%s]') or s:find('[%c%p%d%s]') then return nil, 'First and last name with letters only.' end
    local ln, ls = #n, #s
    if utf8 then
        ln, ls = utf8.len(n), utf8.len(s)
        if not ln or not ls then return nil, 'Invalid name.' end
    end
    if ln < 2 or ls < 2 then return nil, 'First and last name need at least 2 letters.' end
    if ln > 16 or ls > 16 then return nil, 'First and last name up to 16 letters.' end
    local idade = tonumber(limpa(v.idade))
    if not idade or idade ~= math.floor(idade) then return nil, 'Age must be a whole number.' end
    return { nome = n, sobrenome = s, idade = idade }
end

-- v157: foto do rosto do ped que está no palco (multiSIX rostos.rs): câmera no rosto, a tela some por um instante
-- (a foto é do jogo, sem a nossa tela), a câmera volta. true quando a foto ficou pronta.
local FOTO_TENTATIVAS = 3
local function fotografar(id)
    if not (palcoCfg and SixmPedPhoto and SixmPedPhotoAvailable and SixmPedPhotoAvailable()) then return false, 'photos not available' end
    if jogando or not palcoAtivo then return false, 'the character screen is closed' end
    fotografando = true
    local ok, why = false, 'busy'
    -- v161b: até 3 tentativas (o multiSIX recusa a foto sem o ped no lugar, com a câmera andando ou fora da cabeça)
    for tentativa = 1, FOTO_TENTATIVAS do
        if jogando or fotosCancelar then why = 'cancelled' break end
        if not cameraRosto() then
            why = 'the person is not on the stage'
        else
            Wait(1200) -- a câmera chega e o jogo carrega o detalhe do rosto
            why = 'busy'
            if SixmPedPhoto(id) then
                why = 'timeout'
                local t0 = GetGameTimer()
                while GetGameTimer() - t0 < 12000 do
                    Wait(150)
                    local st, w = SixmPedPhotoStatus(id)
                    if st == 'done' then ok, why = true, nil break end
                    if st == 'failed' then why = w or 'failed' break end
                end
            end
        end
        if ok or (why and why:find('left the stage')) then break end
        print(('rp-personagens: foto do rosto de %s, tentativa %d/%d: %s'):format(id, tentativa, FOTO_TENTATIVAS, tostring(why)))
    end
    if not jogando then cameraPalco() end -- v159b: entrou no jogo no meio da foto: a câmera é da descida
    fotografando = false
    if not ok then print(('rp-personagens: foto do rosto de %s: sem foto (%s)'):format(id, tostring(why))) end
    return ok, why
end

local tentouFoto = {} -- uma tentativa automática por modelo nesta sessão
local function depoisDaFoto(ok, why)
    if ok then
        carregarCatalogo()
        if grade then grade.fotos = nil end
    elseif grade then
        grade.fotos = 'Photo failed: ' .. tostring(why)
    end
    if grade and aberta then mostrar() end
end

-- botão TAKE MISSING PHOTOS: os da página sem foto, um por um (cada um aparece no palco antes)
local function fotosDaPagina()
    if not grade or fotografando or not palcoAtivo then return end
    local faltam = {}
    for _, m in ipairs((visiveis())) do
        if not m.foto and #faltam < COLS * 3 then faltam[#faltam + 1] = m.id end
    end
    local volta = grade.sel
    fotosCancelar = false
    fotosLote = true
    for i, id in ipairs(faltam) do
        if not grade or jogando or fotosCancelar then break end
        grade.fotos = ('Taking photos: %d / %d...'):format(i, #faltam)
        mostrar()
        modeloMostrado = id
        SixmStagePed(id)
        local t0, st = GetGameTimer(), nil
        repeat Wait(200); st = SixmStagePedStatus(id) until st ~= 'loading' or GetGameTimer() - t0 > 25000
        if fotosCancelar or jogando then break end
        if st == 'ready' then
            Wait(400)
            local ok, why = fotografar(id)
            tentouFoto[id] = true
            if not ok and why ~= 'timeout' then depoisDaFoto(false, why) break end
            carregarCatalogo()
        else
            local _, why = SixmStagePedStatus(id)
            print(('rp-personagens: %s nao apareceu no palco (%s)'):format(id, tostring(why)))
        end
    end
    fotosLote, fotosCancelar = false, false
    if grade then
        grade.fotos = grade.fotos and grade.fotos:find('^Photo failed') and grade.fotos or nil
        grade.sel = volta
    end
    -- v159b: volta a mostrar o que a tela pede (o ped escolhido, o corpo do personagem ou o jogador), com ou sem grade.
    -- (o v159c zerava a variável sem pedir nada: o último ped das fotos ficava no palco e o jogador invisível)
    if not jogando then previa() end
    if aberta then mostrar() end
end

-- estado do ped escolhido na grade (aparece / falhou) e a foto automática na primeira vez
CreateThread(function()
    while true do
        Wait(300)
        if grade and not jogando and not fotografando and grade.sel and SixmStagePedStatus then
            local st, why = SixmStagePedStatus(grade.sel)
            local texto, pronto, falhou
            if st == 'ready' then
                texto, pronto = rotuloModelo(grade.sel) .. ' is on the right. Use this body?', true
            elseif st == 'failed' then
                texto, falhou = 'This person cannot be used: ' .. tostring(why), true
            else
                texto = 'Loading ' .. rotuloModelo(grade.sel) .. '...'
            end
            if texto ~= grade.status or pronto ~= grade.pronto then
                grade.status, grade.pronto, grade.falhou = texto, pronto or false, falhou or false
                if aberta then mostrar() end
            end
            local m = porId[grade.sel]
            if pronto and m and not m.foto and not tentouFoto[m.id] and SixmPedPhotoAvailable and SixmPedPhotoAvailable() then
                tentouFoto[m.id] = true
                Wait(600)
                if grade and grade.sel == m.id and not jogando then
                    local ok, why = fotografar(m.id)
                    -- v159b: escolheu outro / voltou no meio: a foto foi descartada pelo multiSIX; tenta de novo outra vez
                    if not ok and not (grade and grade.sel == m.id) then tentouFoto[m.id] = nil
                    else depoisDaFoto(ok, why) end
                end
            end
        end
    end
end)

if RegisterNuiCallback then
    RegisterNuiCallback('rpp_jogar_cartao', function(d) entrar(d.dados and d.dados.id) end)
    -- escolher um cartão mostra o personagem; escolher o mesmo de novo (2 cliques / Enter de novo) entra
    -- v159b: entrar pelo cartão só com DOIS cliques rápidos no mesmo cartão ou Enter nele (o v159c entrava com UM clique no
    -- cartão que já vinha escolhido: o primeiro). Um clique só escolhe e mostra; CONFIRM entra.
    local ultimoCartao, ultimoCartaoT = nil, 0
    RegisterNuiCallback('rpp_sel', function(d)
        local id = d.dados and tonumber(d.dados.id)
        if not id or jogando then return end
        local duplo = id == ultimoCartao and GetGameTimer() - ultimoCartaoT < 450
        ultimoCartao, ultimoCartaoT = id, GetGameTimer()
        if id == estado.sel then
            if duplo or d.teclado then entrar(id) end -- Enter no cartão escolhido entra
            return
        end
        estado.sel, estado.erro = id, nil
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_confirmar', function() entrar(estado.sel) end)
    RegisterNuiCallback('rpp_novo', function() estado.modo, estado.erro = 'criacao', nil; previa(); mostrar() end)
    RegisterNuiCallback('rpp_voltar', function()
        if #estado.lista == 0 or jogando then return end
        estado.modo, estado.erro = 'selecao', nil
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_sexo', function(d) estado.sexo = (d.dados and d.dados.s) or 'M'; estado.modelo = nil; previa(); mostrar() end)
    RegisterNuiCallback('rpp_criar', function(d)
        if jogando or not livre() then return end
        local v, err = validarLocal(d.valores or {})
        if not v then
            escolhendo = 0
            estado.erro = err
            mostrar()
            return
        end
        estado.erro = nil
        TriggerServerEvent('rp:criarPersonagem', { nome = v.nome, sobrenome = v.sobrenome, idade = v.idade, sexo = estado.sexo, modelo = estado.modelo })
    end)

    -- v157: grade OTHER
    RegisterNuiCallback('rpp_outro', function()
        if not temOutro or jogando then return end
        carregarCatalogo()
        local m = estado.modelo and porId[estado.modelo]
        grade = { mostrar = LOTE, filtro = 'all', sel = estado.modelo }
        if m then
            -- o modelo já escolhido já vem carregado na grade
            for i, x in ipairs(catalogo) do if x.id == m.id then grade.mostrar = math.max(LOTE, (math.floor((i - 1) / COLS) + 2) * COLS) break end end
        end
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_npc', function(d)
        local id = d.dados and d.dados.id
        if not grade or fotosLote or type(id) ~= 'string' or not porId[id] then return end
        grade.sel, grade.status, grade.pronto, grade.falhou = id, nil, false, false
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_npc_filtro', function(d)
        if not grade then return end
        grade.filtro, grade.mostrar = (d.dados and d.dados.f) or 'all', LOTE
        mostrar()
    end)
    -- v158b: a rolagem chegou perto do fim: mais um lote (sem páginas)
    RegisterNuiCallback('rpp_npc_mais', function()
        if not grade then return end
        local total = #filtrados()
        if (grade.mostrar or LOTE) >= total then return end
        grade.mostrar = math.min(total, (grade.mostrar or LOTE) + LOTE)
        mostrar()
    end)
    RegisterNuiCallback('rpp_npc_usar', function()
        if not grade or fotografando or not grade.sel or not grade.pronto then return end
        local m = porId[grade.sel]
        estado.modelo, estado.sexo = grade.sel, m and m.sexo or estado.sexo
        grade = nil
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_npc_voltar', function()
        if not grade then return end
        -- v159b: BACK sempre funciona (também no meio das fotos: elas param e a foto em andamento é descartada)
        fotosCancelar = fotografando or fotosLote
        grade = nil
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_npc_fotos', function()
        if not grade or fotografando then return end
        CreateThread(function() fotosDaPagina() end)
    end)
end

-- o primeiro aviso do servidor pode chegar antes deste script baixar: pede a lista até a tela abrir
CreateThread(function()
    for _ = 1, 20 do
        if jogando or aberta then return end
        TriggerServerEvent('rp:pedirPersonagens')
        Wait(3000)
    end
end)
