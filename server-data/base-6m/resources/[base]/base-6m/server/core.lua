-- Núcleo: identidade, criação de personagem, nascimento. Tabela global Base usada pelos outros módulos.
Base = { online = {} } -- [source] = personagem (tabela salva no DB)
local personagens = DB.carregar('personagens') -- [chave da conta] = { personagem, personagem, ... }
local meta = DB.carregar('meta')
meta.proximoId = meta.proximoId or 1
-- formato antigo (um personagem por conta: [chave] = personagem) vira lista com um
for k, v in pairs(personagens) do
    if type(v) == 'table' and v.id then personagens[k] = { v }; DB.marcar('personagens') end
end
local function listaDe(chave)
    personagens[chave] = personagens[chave] or {}
    return personagens[chave]
end

function Base.avisar(alvo, texto, cor)
    if alvo == 0 then return print(texto) end
    TriggerClientEvent('chat:addMessage', alvo, { color = cor or { 255, 95, 162 }, args = { 'Base', texto } })
end
-- aviso no idioma do jogador: Base.aviso(src, 'chave', parametros...) (chaves em locales/)
function Base.aviso(alvo, chave, ...)
    return Base.avisar(alvo, TP(alvo, chave, ...))
end
-- nome de grupo/item no idioma do jogador (locales group_<id> / item_<id>); sem chave: o nome do config.lua
function Base.nomeGrupo(src, g)
    if Locales.en['group_' .. tostring(g)] then return TP(src, 'group_' .. g) end
    return Config.grupos[g] and Config.grupos[g].nome or tostring(g)
end
function Base.nomeItem(src, item)
    if Locales.en['item_' .. tostring(item)] then return TP(src, 'item_' .. item) end
    return Config.itens[item] and Config.itens[item].nome or tostring(item)
end

-- Chave da conta: a licença do launcher ("license:<sha256>", vem no Hello e não depende do nome).
-- Sem licença (cliente antigo ou sem launcher) cai no nome, como antes: 'nome:<nome>'.
-- Config.exigirLicenca = true recusa quem entrar sem licença (ver entrar()).
function Base.chaveDe(src)
    local lic = GetPlayerIdentifierByType and GetPlayerIdentifierByType(src, 'license')
    if lic then return lic end
    return 'nome:' .. tostring(GetPlayerName(src))
end

-- Migração: personagem criado antes, guardado pelo nome, passa para a licença na primeira entrada com
-- licença daquele nome. Só acontece uma vez por personagem (a chave antiga some) e fica no log.
-- Config.migrarPorNome = false desliga (aí quem tinha personagem pelo nome cria outro).
local function migrar(src, chave)
    if Config.migrarPorNome == false or chave:sub(1, 8) ~= 'license:' then return nil end
    local antiga = 'nome:' .. tostring(GetPlayerName(src))
    local velhos = personagens[antiga]
    if not velhos or #velhos == 0 then return nil end
    local lista = listaDe(chave)
    for _, p in ipairs(velhos) do
        lista[#lista + 1] = p
        print(('personagem #%d %s %s passou da chave %s para a licença do jogador'):format(p.id, p.nome, p.sobrenome, antiga))
    end
    personagens[antiga] = nil
    DB.marcar('personagens')
    return lista
end

local function gerarRegistro()
    local letras = 'ABCDEFGHJKLMNPQRSTUVWXYZ'
    while true do
        local r = ''
        for _ = 1, 3 do local i = math.random(#letras); r = r .. letras:sub(i, i) end
        r = r .. math.random(1000, 9999)
        local repetido = false
        for _, l in pairs(personagens) do for _, p in ipairs(l) do if p.registro == r then repetido = true end end end
        if not repetido then return r end
    end
end
local function gerarTelefone() return ('%03d-%04d'):format(math.random(100, 999), math.random(0, 9999)) end

function Base.personagem(src) return Base.online[tonumber(src)] end
function Base.porId(id)
    for src, p in pairs(Base.online) do if p.id == id then return src, p end end
end

-- v109: abaixo de Config.limboZ o jogador caiu do mapa; essa posição nunca é salva nem usada.
function Base.posicaoBoa(c)
    local z = c and tonumber(c.z)
    return z ~= nil and z == z and z >= (Config.limboZ or -60.0)
end

function Base.nascer(src)
    local p = Base.personagem(src)
    if not p then return end
    local s = p.ultimaPosicao or Config.spawn
    -- v109: posição salva no limbo (caiu do mapa, z abaixo de Config.limboZ) não vale: nasce no ponto padrão
    if s and p.ultimaPosicao and not Base.posicaoBoa(s) then
        print(('base-6m: posicao salva de %s no limbo (z %.1f); usando o ponto de nascer'):format(p.nome or '?', tonumber(s.z) or 0))
        p.ultimaPosicao = nil
        s = Config.spawn
    end
    if s then
        local ped = GetPlayerPed(src)
        SetEntityCoords(ped, s.x, s.y, s.z)
        if s.heading then SetEntityHeading(ped, s.heading) end
    end
    TriggerClientEvent('base6m:identidade', src, p)
    TriggerEvent('base6m:nasceu', src, p) -- ligação: aparência (agente/personagem-dados) aplica a roupa aqui
end

-- Regras puras (sem rede), testadas em online/tests/personagens_test.lua.
Personagens = {}
function Personagens.validar(nome, sobrenome, idade, sexo)
    idade = tonumber(idade)
    if type(nome) ~= 'string' or not nome:match('^%a+$') or type(sobrenome) ~= 'string' or not sobrenome:match('^%a+$') then
        return nil, 'err_name_letters'
    end
    if #nome > 20 or #sobrenome > 20 then return nil, 'err_name_long' end
    if not idade or idade < Config.idadeMin or idade > Config.idadeMax then
        return nil, 'err_age', Config.idadeMin, Config.idadeMax
    end
    if sexo == nil then sexo = 'M' end
    if sexo ~= 'M' and sexo ~= 'F' then return nil, 'err_sex' end
    return { nome = nome, sobrenome = sobrenome, idade = math.floor(idade), sexo = sexo }
end
function Personagens.achar(lista, id)
    id = tonumber(id)
    for i, p in ipairs(lista or {}) do if p.id == id then return p, i end end
end
-- o que vai para a tela de escolha (sem inventário/garagem); src = nome do grupo no idioma do jogador
function Personagens.resumo(lista, src)
    local r = {}
    for _, p in ipairs(lista or {}) do
        r[#r + 1] = { id = p.id, nome = p.nome, sobrenome = p.sobrenome, idade = p.idade, sexo = p.sexo or 'M',
            grupo = src and Base.nomeGrupo(src, p.grupo) or (Config.grupos[p.grupo] and Config.grupos[p.grupo].nome or p.grupo), banco = p.banco, carteira = p.carteira }
    end
    return r
end

local function maximo() return Config.personagensMax or 3 end

-- manda a lista para a tela de escolha (client.lua). erro = chave de locales/ (com parâmetros) ou texto pronto
function Base.mandarLista(src, erro, ...)
    local lista = listaDe(Base.chaveDe(src))
    if erro then erro = TP(src, erro, ...) end
    TriggerClientEvent('base6m:personagens', src, { lista = Personagens.resumo(lista, src), max = maximo(), erro = erro })
end

-- último personagem de cada conta (só na memória do servidor): `Config.reentrarSegundos` usa isto para não abrir a
-- tela de escolha de novo quando o MESMO jogador reconecta logo depois (reload do cliente, auto-update, queda).
Base.ultimo = Base.ultimo or {}

function Base.carregar(src, p, novo)
    Base.online[src] = p
    Base.ultimo[Base.chaveDe(src)] = { id = p.id, t = GetGameTimer() }
    print(('%s entrou como #%d %s %s'):format(GetPlayerName(src), p.id, p.nome, p.sobrenome))
    Base.nascer(src)
    if not novo then Base.aviso(src, 'welcome_back', p.nome, p.sobrenome, p.id) end
end

-- erros: devolve false, chave de locales/, parâmetros (quem chama traduz com Base.aviso / Base.mandarLista)
function Base.criarPersonagem(src, nome, sobrenome, idade, sexo)
    if Base.personagem(src) then return false, 'err_has_char' end
    local v, err, a1, a2 = Personagens.validar(nome, sobrenome, idade, sexo)
    if not v then return false, err, a1, a2 end
    local lista = listaDe(Base.chaveDe(src))
    if #lista >= maximo() then return false, 'err_char_limit', maximo() end
    local p = {
        id = meta.proximoId, nome = v.nome, sobrenome = v.sobrenome, idade = v.idade, sexo = v.sexo,
        registro = gerarRegistro(), telefone = gerarTelefone(),
        carteira = Config.dinheiroInicial.carteira, banco = Config.dinheiroInicial.banco,
        grupo = Config.grupoInicial, inventario = {}, garagem = {},
    }
    for item, q in pairs(Config.itensIniciais) do p.inventario[item] = q end
    if Config.veiculoInicial then p.garagem[1] = { modelo = Config.veiculoInicial, placa = p.registro } end
    meta.proximoId = meta.proximoId + 1
    lista[#lista + 1] = p
    DB.marcar('personagens'); DB.marcar('meta')
    print(('personagem #%d criado: %s %s'):format(p.id, v.nome, v.sobrenome))
    TriggerEvent('base6m:personagemCriado', src, p)
    Base.carregar(src, p, true)
    return true
end

function Base.escolherPersonagem(src, id)
    if Base.personagem(src) then return false, 'err_already_playing' end
    local p = Personagens.achar(listaDe(Base.chaveDe(src)), id)
    if not p then return false, 'err_char_not_found' end
    Base.carregar(src, p, false)
    return true
end

-- só na tela de escolha (sem personagem carregado) e com confirmar = true
function Base.apagarPersonagem(src, id, confirmar)
    if Base.personagem(src) then return false, 'err_delete_playing' end
    if confirmar ~= true then return false, 'err_confirm_delete' end
    local lista = listaDe(Base.chaveDe(src))
    local p, i = Personagens.achar(lista, id)
    if not p then return false, 'err_char_not_found' end
    table.remove(lista, i)
    DB.marcar('personagens')
    print(('personagem #%d %s %s apagado por %s'):format(p.id, p.nome, p.sobrenome, GetPlayerName(src)))
    return true
end

local function entrar(src)
    local chave = Base.chaveDe(src)
    if Config.exigirLicenca and chave:sub(1, 8) ~= 'license:' then
        print(('%s entrou sem licença: recusado (Config.exigirLicenca)'):format(GetPlayerName(src)))
        DropPlayer(src, TP(src, 'drop_need_license'))
        return
    end
    local lista = migrar(src, chave) or listaDe(chave)
    print(('%s entrou: %d personagem(ns), abrindo a escolha'):format(GetPlayerName(src), #lista))
    SetTimeout(1000, function()
        local u = Base.ultimo[chave]
        local janela = (Config.reentrarSegundos or 0) * 1000
        if u and janela > 0 and not Base.personagem(src) and GetGameTimer() - u.t <= janela and Personagens.achar(lista, u.id) then
            if Base.escolherPersonagem(src, u.id) then
                print(('%s reconectou: voltou direto como #%d (Config.reentrarSegundos)'):format(GetPlayerName(src), u.id))
                return
            end
        end
        Base.mandarLista(src)
        if #lista == 0 then
            TriggerClientEvent('base6m:abrirCriacao', src)
            Base.aviso(src, 'first_time')
        else
            Base.aviso(src, 'choose_char')
        end
    end)
end
AddEventHandler('playerJoining', function() entrar(source) end)
-- se o recurso for reiniciado com gente online (restart base-6m), carrega todo mundo de novo
for _, id in ipairs(GetPlayers()) do entrar(tonumber(id)) end

AddEventHandler('playerDropped', function()
    local src = source
    local p = Base.online[src]
    if p then
        local ped = GetPlayerPed(src)
        if Config.spawn and ped and DoesEntityExist(ped) then
            local c = GetEntityCoords(ped)
            if Base.posicaoBoa(c) then -- v109: no limbo fica a última posição boa
                p.ultimaPosicao = { x = c.x, y = c.y, z = c.z, heading = GetEntityHeading(ped) }
            end
        end
        DB.marcar('personagens')
        DB.salvarTudo()
        for _, u in pairs(Base.ultimo) do
            if u.id == p.id then u.t = GetGameTimer() end
        end
    end
    Base.online[src] = nil
end)

-- tela de escolha dentro do jogo (client.lua)
RegisterNetEvent('base6m:pedirPersonagens', function()
    local src = source
    if not Base.personagem(src) then Base.mandarLista(src) end
end)
RegisterNetEvent('base6m:criarPersonagem', function(d)
    local src = source
    d = type(d) == 'table' and d or {}
    local ok, err, a1, a2 = Base.criarPersonagem(src, d.nome, d.sobrenome, d.idade, d.sexo)
    if not ok then Base.mandarLista(src, err, a1, a2) end
end)
RegisterNetEvent('base6m:escolherPersonagem', function(id)
    local src = source
    local ok, err = Base.escolherPersonagem(src, id)
    if not ok then Base.mandarLista(src, err) end
end)
RegisterNetEvent('base6m:apagarPersonagem', function(id, confirmar)
    local src = source
    local ok, err = Base.apagarPersonagem(src, id, confirmar)
    Base.mandarLista(src, not ok and err or nil)
end)

-- dados de aparência (agente/personagem-dados): TriggerEvent('base6m:definirAparencia', src, tabela)
AddEventHandler('base6m:definirAparencia', function(src, aparencia)
    local p = Base.personagem(src)
    if p then p.aparencia = aparencia; DB.marcar('personagens') end
end)

RegisterCommand('registrar', function(src, args)
    if src == 0 then return print('use no jogo') end
    local ok, err, a1, a2 = Base.criarPersonagem(src, args[1], args[2], args[3], args[4] and args[4]:upper())
    if ok then Base.aviso(src, 'char_created') else Base.aviso(src, err, a1, a2) end
end)

RegisterCommand('personagem', function(src, args)
    if src == 0 then return print('use no jogo') end
    if not args[1] then
        local l = {}
        for _, p in ipairs(listaDe(Base.chaveDe(src))) do l[#l + 1] = ('#%d %s %s'):format(p.id, p.nome, p.sobrenome) end
        if #l == 0 then return Base.aviso(src, 'no_chars') end
        return Base.avisar(src, table.concat(l, ' | '))
    end
    local ok, err = Base.escolherPersonagem(src, args[1])
    if not ok then Base.aviso(src, err) end
end)

RegisterCommand('rg', function(src)
    local p = Base.personagem(src)
    if not p then return Base.aviso(src, 'no_char_pick') end
    Base.aviso(src, 'id_card', p.id, p.nome, p.sobrenome, p.idade, p.registro, p.telefone, Base.nomeGrupo(src, p.grupo))
end)

Citizen.CreateThread(function()
    while true do
        Wait(Config.salvarSegundos * 1000)
        DB.salvarTudo()
    end
end)

AddEventHandler('onResourceStop', function(nome) if nome == GetCurrentResourceName() then DB.salvarTudo() end end)

-- Mundo pelo DONO do servidor (multiSIX). A config de partida vem do server.json "game" (__lv:config ao entrar).
-- Em tempo real: /transito 0|1|2|-1 (0 = carros e pedestres do jogo, 1 = some, 2 = some tudo, -1 = volta ao server.json)
-- e /mundo chave=valor (manda __lv:config para todos; chaves de partida valem na proxima abertura do jogo).
RegisterCommand('transito', function(source, args)
    local n = tonumber(args[1] or '')
    if not n then return end
    TriggerClientEvent('__lv:transito', -1, n)
    print(('transito -> %d (por %s)'):format(n, source == 0 and 'console' or GetPlayerName(source)))
end, true)
RegisterCommand('mundo', function(source, args)
    if #args == 0 then return end
    TriggerClientEvent('__lv:config', -1, table.unpack(args))
end, true)
