-- Tela de personagens da Base RP, nativa (SetUi + SetNuiFocus + RegisterNuiCallback; docs/scripts-nui.md).
-- O servidor (rp-base/server/personagens.lua) manda 'rp:personagens' {lista, max, erro} e decide tudo;
-- aqui só mostra a lista, cria e escolhe. Tab passa de um campo para o outro, Enter confirma, setas na lista.
local TELA = 'rp_personagens'
-- linguagem plus-a (design/plus-a, aprovada): ouro, preto quente, Archivo Black Italic nos títulos
local OURO, BRANCO, SUAVE, APAGADO, ERRO = '#e2b95f', '#f3efe6', '#96938c', '#5b5853', '#ff6a55'
local estado = { lista = {}, max = 3, erro = nil, sexo = 'M', modo = nil, sel = nil } -- modo 'selecao' | 'criacao'; sel = id escolhido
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

local function cartaoPersonagem(p)
    local sel = estado.sel == p.id
    return { tipo = 'coluna', acao = 'rpp_sel', dados = { id = p.id }, largura = 404, altura = 78, padding = 16, espaco = 3, raio = 6,
        fundo = CAMPO, borda = sel and OURO or BORDA, borda_largura = sel and 1.5 or 1, borda_foco = sel and OURO or '#e2b95f99',
        { tipo = 'linha', largura = 372,
            { tipo = 'texto', texto = 'NAME/ID', tamanho = 14, cor = CINZA },
            { tipo = 'espaco', estica = true },
            { tipo = 'texto', texto = ('%s · %d YEARS'):format(p.sexo == 'F' and 'LUCIA' or 'JASON', tonumber(p.idade) or 0), tamanho = 12, cor = '#77736b' },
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
    local sel = estado.sexo == s
    return { tipo = 'botao', texto = nome, acao = 'rpp_sexo', dados = { s = s }, largura = 198, altura = 56, raio = 6, fonte = 'forte', tamanho = 15,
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
            c[#c + 1] = { tipo = 'linha', espaco = 8, corpo('M', 'JASON'), corpo('F', 'LUCIA') }
            c[#c + 1] = confirmar('rpp_criar')
        end
        if #estado.lista > 0 then
            c[#c + 1] = { tipo = 'botao', texto = 'BACK TO SELECTION', acao = 'rpp_voltar', largura = 404, altura = 40, fundo = '#00000000',
                cor = CINZA, fonte = 'forte', tamanho = 13, espacamento = 3 }
        end
    else
        for _, p in ipairs(estado.lista) do c[#c + 1] = cartaoPersonagem(p) end
        if #estado.lista < estado.max then c[#c + 1] = cartaoNovo() end
        c[#c + 1] = confirmar('rpp_confirmar')
    end
    if estado.erro then c[#c + 1] = { tipo = 'texto', texto = estado.erro, cor = ERRO, tamanho = 16, largura = 404 } end
    return c
end

local function tela()
    local criando = estado.modo == 'criacao'
    local t = { tipo = 'camada', posicao = 'topo-esquerda', largura = 9000, altura = 1080, esc = criando and 'rpp_voltar' or nil }
    -- fundo: sem a câmera do 6M na tela, escuro; com ela, só a esquerda escurece (o jogo aparece na direita)
    if cinema then
        t[#t + 1] = { tipo = 'espaco', largura = 1300, altura = 1080, fundo = '#050404f5', fundo_fim = '#05040400' }
    else
        t[#t + 1] = { tipo = 'espaco', largura = 9000, altura = 1080, fundo = '#070605f2' }
    end
    t[#t + 1] = { tipo = 'espaco', largura = 9000, altura = 420, posicao = 'baixo-esquerda', fundo = '#e2b95f00', fundo_fim = '#e2b95f14', gradiente = 'vertical' }
    t[#t + 1] = { tipo = 'texto', texto = 'CHARACTER', tamanho = 252, fonte = 'forte', contorno = 2, cor = '#ffffff0e', x = 26, y = -26 }
    -- traços de ouro na direita
    t[#t + 1] = { tipo = 'diagonal', largura = 215, altura = 1080, posicao = 'topo-direita', x = -110, cor = '#e2b95f99', grossura = 2 }
    t[#t + 1] = { tipo = 'diagonal', largura = 190, altura = 1080, posicao = 'topo-direita', x = -30, cor = '#e2b95f73', grossura = 2 }
    t[#t + 1] = { tipo = 'diagonal', largura = 62, altura = 290, posicao = 'baixo-direita', cor = '#e2b95f80', grossura = 2 }
    -- faixa de ouro na beirada
    t[#t + 1] = { tipo = 'espaco', largura = 10, altura = 1080, fundo = '#e2b95f55', fundo_fim = OURO, gradiente = 'vertical' }
    -- logotipo em cima da coluna (o grande, no meio, é o da abertura: o véu)
    t[#t + 1] = { tipo = 'imagem', imagem = 'logo', largura = 400, x = 80, y = 100 }
    t[#t + 1] = coluna()
    return t
end

-- v156b: abertura: véu escuro com o logotipo grande no meio por ~1,7 s; depois ele some devagar (0,8 s) e mostra o
-- personagem no palco. (O jogo por trás não é desfocado de verdade: nenhuma nativa de desfoque da tela conferida nesta
-- versão; o véu é nosso, por cima.)
local palcoAtivo = false
local palcoPedido = nil -- v157b: ponto do palco esperando a tela de verdade aparecer (carregamento e abertura acabados)
local VEU = 'rp_personagens_veu'
local veuFeito, veuDesde, veuSaiu = false, nil, false
local function veu()
    if veuFeito then return end
    veuFeito = true
    SetUi(VEU, { tipo = 'camada', posicao = 'topo-esquerda', largura = 9000, altura = 1080, anima = 'sumir', anima_ms = 800,
        { tipo = 'espaco', largura = 9000, altura = 1080, fundo = '#050404f2' },
        { tipo = 'imagem', imagem = 'logo', largura = 560, posicao = 'centro' },
    })
end
-- v157b: o véu conta os 1,7 s só quando a tela aparece de verdade (câmera do 6M na tela, palco ligado): antes ele começava
-- junto com o script, ainda embaixo da tela de carregamento, e já tinha sumido quando ela saía
CreateThread(function()
    while true do
        Wait(100)
        if veuFeito and not veuSaiu then
            local pronta = palcoAtivo or (not palcoPedido and (not temNaTela or SixmCameraOnScreen()))
            if jogando then
                veuSaiu = true
            elseif pronta then
                veuDesde = veuDesde or GetGameTimer()
                if GetGameTimer() - veuDesde >= 1700 then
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
local avisouPalco = false
local function ligarPalco(p)
    if type(p) ~= 'table' or type(p.personagem) ~= 'table' then
        if not avisouPalco then avisouPalco = true; print('rp-personagens: palco sem coordenadas (Config.palco.personagem); camera de cinema') end
        return false
    end
    if not (temCamera and SixmStage) then print('rp-personagens: cliente sem SixmStage/camera; palco desligado') return false end
    local a = p.personagem
    if not (numero(a.x) and numero(a.y) and numero(a.z)) then return false end
    -- câmera: a do config ou `distancia` m na frente dele. O heading é o do /coords (o da memória do personagem,
    -- game::read_heading_deg: graus anti-horário a partir do +x), então a frente é (cos, sen), como o carro.rs (`frente`).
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
    print(('rp-personagens: palco camera (%.2f, %.2f, %.2f) olhando (%.2f, %.2f, %.2f); personagem (%.2f, %.2f, %.2f) heading %.1f')
        :format(cam.x, cam.y, cam.z, olhar.x, olhar.y, olhar.z, a.x, a.y, a.z, tonumber(a.heading) or 0))
    local rx, ry = cam.x - olhar.x, cam.y - olhar.y
    SixmCameraCinematic(olhar.x, olhar.y, olhar.z, { raio = math.sqrt(rx * rx + ry * ry), altura = cam.z - olhar.z,
        angulo = math.deg(math.atan(ry, rx)), giro = 0.0, fov = tonumber(p.fov) or 40.0 })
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
previa = function()
    if not palcoAtivo then return end
    local sexo, id
    if estado.modo == 'selecao' then
        local p = acharSel()
        if not p then return end
        sexo, id = p.sexo == 'F' and 'F' or 'M', p.id
    else
        sexo = estado.sexo
    end
    if SixmSetProtagonist and corpoMostrado ~= sexo then
        corpoMostrado = sexo
        SixmSetProtagonist(sexo)
    end
    if id then TriggerEvent('rp:roupas:previa', id) end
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
    d = type(d) == 'table' and d or {}
    -- multiSIX v137: masculino = Jason, feminino = Lucia (troca do protagonista do jogo)
    if SixmSetProtagonist then SixmSetProtagonist(d.sexo == 'F' and 'F' or 'M') end
    fechar()
    -- solta o personagem do palco e leva para onde ele nasce (a descida começa da câmera do palco)
    if palcoAtivo and SixmStageRelease then
        local p = d.pos
        if type(p) == 'table' then SixmStageRelease(p.x, p.y, p.z, p.heading) else SixmStageRelease() end
    end
    palcoAtivo, palcoPedido = false, nil
    descer(d)
end)

-- trava: um pedido por vez (até a resposta do servidor ou 8 s)
local function livre()
    if escolhendo ~= 0 and GetGameTimer() - escolhendo < 8000 then return false end
    escolhendo = GetGameTimer()
    return true
end

local function entrar(id)
    if id and not jogando and livre() then
        estado.erro = nil
        TriggerServerEvent('rp:escolherPersonagem', tonumber(id))
    end
end

if RegisterNuiCallback then
    RegisterNuiCallback('rpp_jogar_cartao', function(d) entrar(d.dados and d.dados.id) end)
    -- escolher um cartão mostra o personagem; escolher o mesmo de novo (2 cliques / Enter de novo) entra
    RegisterNuiCallback('rpp_sel', function(d)
        local id = d.dados and tonumber(d.dados.id)
        if not id then return end
        if id == estado.sel then entrar(id) return end
        estado.sel, estado.erro = id, nil
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_confirmar', function() entrar(estado.sel) end)
    RegisterNuiCallback('rpp_novo', function() estado.modo, estado.erro = 'criacao', nil; previa(); mostrar() end)
    RegisterNuiCallback('rpp_voltar', function()
        if #estado.lista == 0 then return end
        estado.modo, estado.erro = 'selecao', nil
        previa()
        mostrar()
    end)
    RegisterNuiCallback('rpp_sexo', function(d) estado.sexo = (d.dados and d.dados.s) or 'M'; previa(); mostrar() end)
    RegisterNuiCallback('rpp_criar', function(d)
        if jogando or not livre() then return end
        local v = d.valores or {}
        estado.erro = nil
        TriggerServerEvent('rp:criarPersonagem', { nome = v.nome, sobrenome = v.sobrenome, idade = tonumber(v.idade), sexo = estado.sexo })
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
