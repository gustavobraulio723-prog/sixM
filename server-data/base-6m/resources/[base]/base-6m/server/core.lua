-- Núcleo: identidade, criação de personagem, nascimento. Tabela global Base usada pelos outros módulos.
Base = { online = {} } -- [source] = personagem (tabela salva no DB)
local personagens = DB.carregar('personagens') -- [chave] = personagem
local meta = DB.carregar('meta')
meta.proximoId = meta.proximoId or 1

function Base.avisar(alvo, texto, cor)
    if alvo == 0 then return print(texto) end
    TriggerClientEvent('chat:addMessage', alvo, { color = cor or { 255, 95, 162 }, args = { 'Base', texto } })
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
    local p = personagens[antiga]
    if not p then return nil end
    personagens[chave], personagens[antiga] = p, nil
    DB.marcar('personagens')
    print(('personagem #%d %s %s passou da chave %s para a licença do jogador'):format(p.id, p.nome, p.sobrenome, antiga))
    return p
end

local function gerarRegistro()
    local letras = 'ABCDEFGHJKLMNPQRSTUVWXYZ'
    while true do
        local r = ''
        for _ = 1, 3 do local i = math.random(#letras); r = r .. letras:sub(i, i) end
        r = r .. math.random(1000, 9999)
        local repetido = false
        for _, p in pairs(personagens) do if p.registro == r then repetido = true end end
        if not repetido then return r end
    end
end
local function gerarTelefone() return ('%03d-%04d'):format(math.random(100, 999), math.random(0, 9999)) end

function Base.personagem(src) return Base.online[tonumber(src)] end
function Base.porId(id)
    for src, p in pairs(Base.online) do if p.id == id then return src, p end end
end

function Base.nascer(src)
    local p = Base.personagem(src)
    if not p then return end
    local s = p.ultimaPosicao or Config.spawn
    if s then
        local ped = GetPlayerPed(src)
        SetEntityCoords(ped, s.x, s.y, s.z)
        if s.heading then SetEntityHeading(ped, s.heading) end
    end
    TriggerClientEvent('base6m:identidade', src, p)
    TriggerEvent('base6m:nasceu', src, p) -- ligação: aparência (agente/personagem-dados) aplica a roupa aqui
end

function Base.criarPersonagem(src, nome, sobrenome, idade)
    if Base.personagem(src) then return false, 'Você já tem personagem.' end
    idade = tonumber(idade)
    if type(nome) ~= 'string' or not nome:match('^%a+$') or type(sobrenome) ~= 'string' or not sobrenome:match('^%a+$') then
        return false, 'Nome e sobrenome só com letras.'
    end
    if not idade or idade < Config.idadeMin or idade > Config.idadeMax then
        return false, ('Idade entre %d e %d.'):format(Config.idadeMin, Config.idadeMax)
    end
    local p = {
        id = meta.proximoId, nome = nome, sobrenome = sobrenome, idade = math.floor(idade),
        registro = gerarRegistro(), telefone = gerarTelefone(),
        carteira = Config.dinheiroInicial.carteira, banco = Config.dinheiroInicial.banco,
        grupo = Config.grupoInicial, inventario = {}, garagem = {},
    }
    for item, q in pairs(Config.itensIniciais) do p.inventario[item] = q end
    if Config.veiculoInicial then p.garagem[1] = { modelo = Config.veiculoInicial, placa = p.registro } end
    meta.proximoId = meta.proximoId + 1
    personagens[Base.chaveDe(src)] = p
    Base.online[src] = p
    DB.marcar('personagens'); DB.marcar('meta')
    print(('personagem #%d criado: %s %s'):format(p.id, nome, sobrenome))
    TriggerEvent('base6m:personagemCriado', src, p)
    Base.nascer(src)
    return true
end

local function entrar(src)
    local chave = Base.chaveDe(src)
    if Config.exigirLicenca and chave:sub(1, 8) ~= 'license:' then
        print(('%s entrou sem licença: recusado (Config.exigirLicenca)'):format(GetPlayerName(src)))
        DropPlayer(src, 'Este servidor exige entrar pelo launcher 6M (licença).')
        return
    end
    local p = personagens[chave] or migrar(src, chave)
    if p then
        Base.online[src] = p
        print(('%s entrou como #%d %s %s'):format(GetPlayerName(src), p.id, p.nome, p.sobrenome))
        SetTimeout(1000, function() Base.nascer(src); Base.avisar(src, ('Bem-vindo de volta, %s %s (#%d).'):format(p.nome, p.sobrenome, p.id)) end)
    else
        print(('%s entrou sem personagem: pedindo criação'):format(GetPlayerName(src)))
        SetTimeout(1000, function()
            TriggerClientEvent('base6m:abrirCriacao', src)
            Base.avisar(src, 'Primeira vez aqui! Crie seu personagem: /registrar Nome Sobrenome Idade')
        end)
    end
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
            p.ultimaPosicao = { x = c.x, y = c.y, z = c.z, heading = GetEntityHeading(ped) }
        end
        DB.marcar('personagens')
        DB.salvarTudo()
    end
    Base.online[src] = nil
end)

-- tela do launcher (agente/personagem-tela) manda isto
RegisterNetEvent('base6m:criarPersonagem', function(d)
    local src = source
    d = type(d) == 'table' and d or {}
    local ok, err = Base.criarPersonagem(src, d.nome, d.sobrenome, d.idade)
    if not ok then Base.avisar(src, err); TriggerClientEvent('base6m:abrirCriacao', src) end
end)

-- dados de aparência (agente/personagem-dados): TriggerEvent('base6m:definirAparencia', src, tabela)
AddEventHandler('base6m:definirAparencia', function(src, aparencia)
    local p = Base.personagem(src)
    if p then p.aparencia = aparencia; DB.marcar('personagens') end
end)

RegisterCommand('registrar', function(src, args)
    if src == 0 then return print('use no jogo') end
    local ok, err = Base.criarPersonagem(src, args[1], args[2], args[3])
    Base.avisar(src, ok and 'Personagem criado!' or err)
end)

RegisterCommand('rg', function(src)
    local p = Base.personagem(src)
    if not p then return Base.avisar(src, 'Sem personagem. Use /registrar.') end
    Base.avisar(src, ('#%d %s %s, %d anos | RG %s | Tel %s | %s'):format(p.id, p.nome, p.sobrenome, p.idade, p.registro, p.telefone, Config.grupos[p.grupo].nome))
end)

Citizen.CreateThread(function()
    while true do
        Wait(Config.salvarSegundos * 1000)
        DB.salvarTudo()
    end
end)

AddEventHandler('onResourceStop', function(nome) if nome == GetCurrentResourceName() then DB.salvarTudo() end end)
