-- Escolha/criação de personagem DENTRO do jogo (API de docs/scripts-nui.md: SetUi, SetNuiFocus, RegisterNuiCallback).
-- O servidor manda 'base6m:personagens' {lista, max, erro} ao entrar; aqui o jogador escolhe, cria ou apaga.
-- Sem SetUi (cliente de teste) cai para o chat: /personagem número e /registrar.
-- Aparência: DESLIGADA (não há natives medidas de rosto/corpo; ver HANDOFF "personagem-tela no jogo").
local TELA = 'personagens'
local estado = { lista = {}, max = 3, erro = nil, modo = 'lista', sel = 1, sexo = 'M', apagar = nil }
local temUi = SetUi ~= nil

local function fechar()
    if temUi then RemoveUi(TELA); SetNuiFocus(false, false) end
end

local function cartao(p)
    return ('#%d  %s %s  -  %d anos  -  %s  -  $%d'):format(p.id, p.nome, p.sobrenome, p.idade or 0, p.grupo or '', (p.banco or 0) + (p.carteira or 0))
end

local function telaLista()
    local itens = {}
    for _, p in ipairs(estado.lista) do itens[#itens + 1] = { texto = cartao(p), dados = { id = p.id } } end
    local p = estado.lista[estado.sel]
    local t = {
        tipo = 'coluna', posicao = 'centro', largura = 640, padding = 28, espaco = 14, fundo = '#0d0b14f0', raio = 8,
        { tipo = 'texto', texto = 'PERSONAGENS', fonte = 'titulo', tamanho = 40 },
        { tipo = 'texto', texto = ('%d de %d'):format(#estado.lista, estado.max), tamanho = 18, cor = '#a8a3b8' },
    }
    if #itens > 0 then
        t[#t + 1] = { tipo = 'lista', itens = itens, acao = 'pers_sel', selecionado = estado.sel, linhas = 5 }
    else
        t[#t + 1] = { tipo = 'texto', texto = 'Nenhum personagem ainda. Crie o primeiro.', tamanho = 20 }
    end
    if estado.erro then t[#t + 1] = { tipo = 'texto', texto = estado.erro, cor = '#ff6b6b', tamanho = 18 } end
    t[#t + 1] = { tipo = 'linha', espaco = 10,
        { tipo = 'botao', texto = 'Jogar', acao = 'pers_jogar', desligado = p == nil },
        { tipo = 'botao', texto = 'Novo', acao = 'pers_novo', desligado = #estado.lista >= estado.max },
        { tipo = 'botao', texto = 'Apagar', acao = 'pers_apagar', desligado = p == nil, fundo = '#5a1f2a' },
    }
    return t
end

local function telaCriar()
    local t = {
        tipo = 'coluna', posicao = 'centro', largura = 560, padding = 28, espaco = 12, fundo = '#0d0b14f0', raio = 8, esc = 'pers_voltar',
        { tipo = 'texto', texto = 'NOVO PERSONAGEM', fonte = 'titulo', tamanho = 36 },
        { tipo = 'entrada', id = 'nome', dica = 'Nome', max = 20 },
        { tipo = 'entrada', id = 'sobrenome', dica = 'Sobrenome', max = 20 },
        { tipo = 'entrada', id = 'idade', dica = 'Idade', max = 2, acao = 'pers_criar' },
        { tipo = 'linha', espaco = 10,
            { tipo = 'texto', texto = 'Sexo:', tamanho = 20 },
            { tipo = 'botao', texto = 'Masculino', acao = 'pers_sexo', dados = { s = 'M' }, fundo = estado.sexo == 'M' and '#3b2f6b' or nil },
            { tipo = 'botao', texto = 'Feminino', acao = 'pers_sexo', dados = { s = 'F' }, fundo = estado.sexo == 'F' and '#3b2f6b' or nil },
        },
        { tipo = 'botao', texto = 'Aparência (em breve)', desligado = true },
    }
    if estado.erro then t[#t + 1] = { tipo = 'texto', texto = estado.erro, cor = '#ff6b6b', tamanho = 18 } end
    t[#t + 1] = { tipo = 'linha', espaco = 10,
        { tipo = 'botao', texto = 'Criar', acao = 'pers_criar' },
        { tipo = 'botao', texto = 'Voltar', acao = 'pers_voltar' },
    }
    return t
end

local function telaApagar()
    local p = estado.apagar
    return {
        tipo = 'coluna', posicao = 'centro', largura = 520, padding = 28, espaco = 14, fundo = '#0d0b14f0', raio = 8, esc = 'pers_voltar',
        { tipo = 'texto', texto = 'APAGAR PERSONAGEM?', fonte = 'titulo', tamanho = 32 },
        { tipo = 'texto', texto = ('%s %s (#%d) some para sempre: dinheiro, itens e carros.'):format(p.nome, p.sobrenome, p.id), tamanho = 20 },
        { tipo = 'linha', espaco = 10,
            { tipo = 'botao', texto = 'Apagar', acao = 'pers_apagar_sim', fundo = '#8a2433' },
            { tipo = 'botao', texto = 'Cancelar', acao = 'pers_voltar' },
        },
    }
end

local function mostrar()
    if not temUi then return end
    local t = estado.modo == 'criar' and telaCriar() or estado.modo == 'apagar' and telaApagar() or telaLista()
    SetUi(TELA, t)
    SetNuiFocus(true, true)
end
Personagens = Personagens or {}
Personagens.telaCliente = { estado = estado, lista = telaLista, criar = telaCriar, apagar = telaApagar } -- para teste

RegisterNetEvent('base6m:personagens', function(d)
    d = type(d) == 'table' and d or {}
    estado.lista, estado.max, estado.erro = d.lista or {}, d.max or 3, d.erro
    if estado.sel > #estado.lista then estado.sel = 1 end
    if estado.modo == 'apagar' then estado.modo = 'lista' end
    if estado.modo == 'criar' and not d.erro then estado.modo = 'lista' end
    if #estado.lista == 0 and estado.modo == 'lista' then estado.modo = 'criar' end
    if not temUi then
        if d.erro then TriggerEvent('chat:addMessage', { args = { 'Base', d.erro } }) end
        return
    end
    mostrar()
end)
RegisterNetEvent('base6m:abrirCriacao', function()
    if not temUi then
        TriggerEvent('chat:addMessage', { args = { 'Base', 'Crie seu personagem: /registrar Nome Sobrenome Idade [M/F]' } })
    end
end)

if RegisterNuiCallback then
    RegisterNuiCallback('pers_sel', function(d) estado.sel = d.indice or estado.sel; mostrar() end)
    RegisterNuiCallback('pers_jogar', function()
        local p = estado.lista[estado.sel]
        if p then TriggerServerEvent('base6m:escolherPersonagem', p.id) end
    end)
    RegisterNuiCallback('pers_novo', function() estado.modo, estado.erro = 'criar', nil; mostrar() end)
    RegisterNuiCallback('pers_voltar', function()
        if #estado.lista == 0 then return end
        estado.modo, estado.erro, estado.apagar = 'lista', nil, nil; mostrar()
    end)
    RegisterNuiCallback('pers_sexo', function(d) estado.sexo = d.dados and d.dados.s or 'M'; mostrar() end)
    RegisterNuiCallback('pers_criar', function(d)
        local v = d.valores or {}
        TriggerServerEvent('base6m:criarPersonagem', { nome = v.nome, sobrenome = v.sobrenome, idade = tonumber(v.idade), sexo = estado.sexo })
    end)
    RegisterNuiCallback('pers_apagar', function()
        estado.apagar = estado.lista[estado.sel]
        if estado.apagar then estado.modo = 'apagar'; mostrar() end
    end)
    RegisterNuiCallback('pers_apagar_sim', function()
        if estado.apagar then TriggerServerEvent('base6m:apagarPersonagem', estado.apagar.id, true) end
    end)
end

RegisterNetEvent('base6m:identidade', function(dados)
    estado.modo = 'lista'
    fechar()
    -- ponto de ligação: HUD/aparência podem usar estes dados (id, nome, sobrenome, idade, sexo, registro, telefone, dinheiro)
    TriggerEvent('base6m:identidadeLocal', dados)
end)
