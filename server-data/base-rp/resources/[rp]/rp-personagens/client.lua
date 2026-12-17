-- Tela de personagens da Base RP, nativa (SetUi + SetNuiFocus + RegisterNuiCallback; docs/scripts-nui.md).
-- O servidor (rp-base/server/personagens.lua) manda 'rp:personagens' {lista, max, erro} e decide tudo;
-- aqui só mostra a lista, cria e escolhe. Tab passa de um campo para o outro, Enter confirma, setas na lista.
local TELA = 'rp_personagens'
local OURO, SUAVE, ERRO = '#e2b95f', '#96938c', '#ff6a55'
local FUNDO = '#080706f2'
local estado = { lista = {}, max = 3, erro = nil, modo = 'lista', sel = 1, sexo = 'M' }
local jogando, aberta = false, false
local temUi = SetUi ~= nil

local function dinheiro(v)
    local s = tostring(math.floor(tonumber(v) or 0))
    local r = s:reverse():gsub('(%d%d%d)', '%1.'):reverse()
    return '$' .. r:gsub('^%.', '')
end

local function linhaDe(p)
    local g = (type(p.grupos) == 'table' and #p.grupos > 0) and ('  -  ' .. table.concat(p.grupos, ', ')) or ''
    return ('%s %s  -  %d anos  -  %s  -  %s%s'):format(p.nome or '', p.sobrenome or '', tonumber(p.idade) or 0,
        p.sexo == 'F' and 'Feminino' or 'Masculino', dinheiro(p.dinheiro), g)
end

local function telaLista()
    local itens = {}
    for _, p in ipairs(estado.lista) do itens[#itens + 1] = { texto = linhaDe(p), dados = { id = p.id } } end
    local p = estado.lista[estado.sel]
    local t = {
        tipo = 'coluna', posicao = 'centro', largura = 720, padding = 32, espaco = 14, fundo = FUNDO, raio = 0,
        { tipo = 'texto', texto = 'PERSONAGENS', fonte = 'titulo', tamanho = 44, cor = OURO },
        { tipo = 'texto', texto = ('%d de %d vagas usadas  -  setas para escolher, Enter para entrar'):format(#estado.lista, estado.max), tamanho = 18, cor = SUAVE },
        { tipo = 'lista', itens = itens, acao = 'rpp_jogar_lista', selecionado = estado.sel, linhas = math.max(1, math.min(5, #itens)) },
    }
    if estado.erro then t[#t + 1] = { tipo = 'texto', texto = estado.erro, cor = ERRO, tamanho = 18 } end
    t[#t + 1] = { tipo = 'linha', espaco = 10,
        { tipo = 'botao', texto = 'Entrar', acao = 'rpp_jogar', desligado = p == nil },
        { tipo = 'botao', texto = 'Novo personagem', acao = 'rpp_novo', desligado = #estado.lista >= estado.max, fundo = '#1c1b19' },
    }
    return t
end

local function telaCriar()
    local t = {
        tipo = 'coluna', posicao = 'centro', largura = 600, padding = 32, espaco = 12, fundo = FUNDO, raio = 0, esc = 'rpp_voltar',
        { tipo = 'texto', texto = 'NOVO PERSONAGEM', fonte = 'titulo', tamanho = 40, cor = OURO },
        { tipo = 'texto', texto = 'Tab passa para o próximo campo. Enter na idade cria.', tamanho = 18, cor = SUAVE },
        { tipo = 'entrada', id = 'nome', dica = 'Nome', max = 20 },
        { tipo = 'entrada', id = 'sobrenome', dica = 'Sobrenome', max = 20 },
        { tipo = 'entrada', id = 'idade', dica = 'Idade (18 a 90)', max = 2, acao = 'rpp_criar' },
        { tipo = 'linha', espaco = 10,
            { tipo = 'botao', texto = 'Masculino', acao = 'rpp_sexo', dados = { s = 'M' }, fundo = estado.sexo == 'M' and '#b07f2c' or '#1c1b19' },
            { tipo = 'botao', texto = 'Feminino', acao = 'rpp_sexo', dados = { s = 'F' }, fundo = estado.sexo == 'F' and '#b07f2c' or '#1c1b19' },
        },
    }
    if estado.erro then t[#t + 1] = { tipo = 'texto', texto = estado.erro, cor = ERRO, tamanho = 18 } end
    local botoes = { tipo = 'linha', espaco = 10, { tipo = 'botao', texto = 'Criar', acao = 'rpp_criar' } }
    if #estado.lista > 0 then botoes[#botoes + 1] = { tipo = 'botao', texto = 'Voltar', acao = 'rpp_voltar', fundo = '#1c1b19' } end
    t[#t + 1] = botoes
    return t
end

local function mostrar()
    if not temUi or jogando then return end
    SetUi(TELA, estado.modo == 'criar' and telaCriar() or telaLista())
    SetNuiFocus(true, true)
    aberta = true
end

local function fechar()
    if not temUi then return end
    RemoveUi(TELA)
    if aberta then SetNuiFocus(false, false) end
    aberta = false
end

RegisterNetEvent('rp:personagens', function(d)
    if jogando then return end
    d = type(d) == 'table' and d or {}
    estado.lista, estado.max, estado.erro = d.lista or {}, tonumber(d.max) or 3, d.erro
    if estado.sel > #estado.lista then estado.sel = 1 end
    if estado.modo == 'criar' and not d.erro and #estado.lista > 0 then estado.modo = 'lista' end
    if #estado.lista == 0 then estado.modo = 'criar' end
    if not temUi then
        TriggerEvent('chat:addMessage', { args = { 'Base', 'Este cliente não tem tela nativa; atualize o multiSIX.' } })
        return
    end
    mostrar()
end)

RegisterNetEvent('rp:entrou', function()
    jogando = true
    fechar()
end)

local function entrar(id)
    if id then
        estado.erro = nil
        TriggerServerEvent('rp:escolherPersonagem', tonumber(id))
    end
end

if RegisterNuiCallback then
    RegisterNuiCallback('rpp_jogar_lista', function(d)
        estado.sel = d.indice or estado.sel
        entrar(d.dados and d.dados.id)
    end)
    RegisterNuiCallback('rpp_jogar', function()
        local p = estado.lista[estado.sel]
        entrar(p and p.id)
    end)
    RegisterNuiCallback('rpp_novo', function() estado.modo, estado.erro = 'criar', nil; mostrar() end)
    RegisterNuiCallback('rpp_voltar', function()
        if #estado.lista == 0 then return end
        estado.modo, estado.erro = 'lista', nil; mostrar()
    end)
    RegisterNuiCallback('rpp_sexo', function(d) estado.sexo = (d.dados and d.dados.s) or 'M'; mostrar() end)
    RegisterNuiCallback('rpp_criar', function(d)
        local v = d.valores or {}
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
