-- Tela de personagens da Base RP, nativa (SetUi + SetNuiFocus + RegisterNuiCallback; docs/scripts-nui.md).
-- O servidor (rp-base/server/personagens.lua) manda 'rp:personagens' {lista, max, erro} e decide tudo;
-- aqui só mostra a lista, cria e escolhe. Tab passa de um campo para o outro, Enter confirma, setas na lista.
local TELA = 'rp_personagens'
-- linguagem plus-a (design/plus-a, aprovada): ouro, preto quente, Archivo Black Italic nos títulos
local OURO, BRANCO, SUAVE, APAGADO, ERRO = '#e2b95f', '#f3efe6', '#96938c', '#5b5853', '#ff6a55'
local estado = { lista = {}, max = 3, erro = nil, sexo = 'M' }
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
local function tecla(t)
    return { tipo = 'linha', padding = 7, fundo = '#ffffff24', { tipo = 'texto', texto = t, fonte = 'forte', tamanho = 13, cor = BRANCO } }
end
local function dica(t) return { tipo = 'texto', texto = t, tamanho = 15, cor = '#c9c6bf' } end

local function cartao(i, p)
    local meta = { tipo = 'linha', espaco = 18,
        { tipo = 'texto', texto = ('%d ANOS'):format(tonumber(p.idade) or 0), fonte = 'forte', tamanho = 13, cor = SUAVE },
        { tipo = 'texto', texto = p.sexo == 'F' and 'FEMININO' or 'MASCULINO', fonte = 'forte', tamanho = 13, cor = SUAVE },
        { tipo = 'texto', texto = dinheiro(p.dinheiro), fonte = 'forte', tamanho = 13, cor = SUAVE },
    }
    for _, g in ipairs(type(p.grupos) == 'table' and p.grupos or {}) do
        meta[#meta + 1] = { tipo = 'texto', texto = tostring(g):upper(), fonte = 'forte', tamanho = 13, cor = OURO }
    end
    return { tipo = 'linha', acao = 'rpp_jogar_cartao', dados = { id = p.id }, largura = 860, altura = 94, fundo = '#ffffff12',
        { tipo = 'espaco', largura = 22 },
        { tipo = 'texto', texto = ('%02d'):format(i), fonte = 'display', tamanho = 46, cor = '#77736b', largura = 92 },
        { tipo = 'coluna', espaco = 8,
            { tipo = 'texto', texto = ((p.nome or '') .. ' ' .. (p.sobrenome or '')):upper(), fonte = 'display', tamanho = 42, cor = BRANCO },
            meta,
        },
    }
end

local function vaga(i)
    return { tipo = 'linha', largura = 860, altura = 94, fundo = '#ffffff08',
        { tipo = 'espaco', largura = 22 },
        { tipo = 'texto', texto = ('%02d'):format(i), fonte = 'display', tamanho = 46, cor = '#4a4740', largura = 92 },
        { tipo = 'coluna', espaco = 8,
            { tipo = 'texto', texto = 'VAGA LIVRE', fonte = 'display', tamanho = 42, cor = APAGADO },
            { tipo = 'texto', texto = 'CRIE UM PERSONAGEM AO LADO', fonte = 'forte', tamanho = 13, cor = '#77736b' },
        },
    }
end

local function formulario()
    local n, max = #estado.lista, estado.max
    local f = { tipo = 'coluna', largura = 490, padding = 30, espaco = 12, fundo = '#0c0b0af2',
        { tipo = 'linha',
            { tipo = 'texto', texto = 'NOVO PERSONAGEM', fonte = 'forte', tamanho = 13, cor = OURO },
            { tipo = 'espaco', estica = true },
            { tipo = 'texto', texto = ('%d DE %d'):format(math.min(n + 1, max), max), fonte = 'forte', tamanho = 13, cor = SUAVE },
        },
        { tipo = 'texto', texto = 'SEU NOME', fonte = 'display', tamanho = 60, cor = '#4a4740' },
    }
    if n >= max then
        f[#f + 1] = { tipo = 'texto', texto = 'Você já usou todas as vagas de personagem.', tamanho = 17, cor = SUAVE }
        return f
    end
    f[#f + 1] = { tipo = 'texto', texto = 'NOME', fonte = 'forte', tamanho = 12, cor = SUAVE }
    f[#f + 1] = { tipo = 'entrada', id = 'nome', dica = 'Ex.: Rafael', max = 20, altura = 56, fundo = '#ffffff12', tamanho = 20 }
    f[#f + 1] = { tipo = 'texto', texto = 'SOBRENOME', fonte = 'forte', tamanho = 12, cor = SUAVE }
    f[#f + 1] = { tipo = 'entrada', id = 'sobrenome', dica = 'Ex.: Moura', max = 20, altura = 56, fundo = '#ffffff12', tamanho = 20 }
    f[#f + 1] = { tipo = 'linha', espaco = 8,
        { tipo = 'entrada', id = 'idade', dica = 'Idade', max = 2, largura = 110, altura = 56, fundo = '#ffffff12', tamanho = 20, acao = 'rpp_criar' },
        { tipo = 'botao', texto = 'MASCULINO', acao = 'rpp_sexo', dados = { s = 'M' }, largura = 160, altura = 56, fonte = 'forte', tamanho = 15,
            fundo = estado.sexo == 'M' and '#d9ad55' or '#ffffff12', cor = estado.sexo == 'M' and '#0d0b08' or BRANCO },
        { tipo = 'botao', texto = 'FEMININO', acao = 'rpp_sexo', dados = { s = 'F' }, largura = 160, altura = 56, fonte = 'forte', tamanho = 15,
            fundo = estado.sexo == 'F' and '#d9ad55' or '#ffffff12', cor = estado.sexo == 'F' and '#0d0b08' or BRANCO },
    }
    if estado.erro then f[#f + 1] = { tipo = 'texto', texto = estado.erro, cor = ERRO, tamanho = 16 } end
    f[#f + 1] = { tipo = 'espaco', altura = 12 }
    f[#f + 1] = { tipo = 'botao', texto = 'CRIAR E ENTRAR', acao = 'rpp_criar', altura = 78, fonte = 'display', tamanho = 36, fundo = '#d9ad55', cor = '#0d0b08' }
    return f
end

local function tela()
    local cartoes = { tipo = 'coluna', espaco = 8 }
    for i = 1, math.max(estado.max, #estado.lista) do
        local p = estado.lista[i]
        cartoes[#cartoes + 1] = p and cartao(i, p) or vaga(i)
    end
    local esquerda = { tipo = 'coluna', largura = 880,
        { tipo = 'texto', texto = 'SEUS PERSONAGENS', fonte = 'forte', tamanho = 15, cor = OURO },
        { tipo = 'espaco', altura = 14 },
        { tipo = 'texto', texto = 'QUEM VOCÊ', fonte = 'display', tamanho = 124, cor = BRANCO },
        { tipo = 'linha', espaco = 26,
            { tipo = 'texto', texto = 'VAI SER', fonte = 'display', tamanho = 124, cor = BRANCO },
            { tipo = 'texto', texto = 'HOJE', fonte = 'display', tamanho = 124, cor = OURO },
        },
        { tipo = 'espaco', altura = 44 },
        cartoes,
    }
    return {
        tipo = 'coluna', posicao = 'centro', largura = 9000, altura = 1080, padding = 56, fundo = cinema and '#060505a6' or '#060505e6',
        { tipo = 'linha',
            { tipo = 'texto', texto = 'MULTI', fonte = 'display', tamanho = 34, cor = BRANCO },
            { tipo = 'texto', texto = 'SIX', fonte = 'display', tamanho = 34, cor = OURO },
            { tipo = 'espaco', estica = true },
            { tipo = 'texto', texto = 'ROLEPLAY', fonte = 'forte', tamanho = 14, cor = OURO },
        },
        { tipo = 'espaco', altura = 70 },
        { tipo = 'linha', esquerda, { tipo = 'espaco', estica = true }, formulario() },
        { tipo = 'espaco', estica = true },
        { tipo = 'linha', espaco = 12,
            tecla('TAB'), dica('Muda de campo'), { tipo = 'espaco', largura = 18 },
            tecla('SETAS'), dica('Escolhe'), { tipo = 'espaco', largura = 18 },
            tecla('ENTER'), dica('Confirma'),
        },
    }
end

local function mostrar()
    if not temUi or jogando then return end
    SetUi(TELA, tela())
    SetNuiFocus(true, true)
    aberta = true
end

local function fechar()
    if not temUi then return end
    RemoveUi(TELA)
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

RegisterNetEvent('rp:personagens', function(d)
    if jogando then return end
    escolhendo = 0
    d = type(d) == 'table' and d or {}
    estado.lista, estado.max, estado.erro = d.lista or {}, tonumber(d.max) or 3, d.erro
    if not temUi then
        TriggerEvent('chat:addMessage', { args = { 'Base', 'Este cliente não tem tela nativa; atualize o multiSIX.' } })
        return
    end
    ligarCinema(d.camera)
    mostrar()
end)

RegisterNetEvent('rp:entrou', function(d)
    jogando = true
    -- multiSIX v137: masculino = Jason, feminino = Lucia (troca do protagonista do jogo)
    if SixmSetProtagonist and type(d) == 'table' then SixmSetProtagonist(d.sexo == 'F' and 'F' or 'M') end
    fechar()
    descer(type(d) == 'table' and d or {})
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
    RegisterNuiCallback('rpp_sexo', function(d) estado.sexo = (d.dados and d.dados.s) or 'M'; mostrar() end)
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
