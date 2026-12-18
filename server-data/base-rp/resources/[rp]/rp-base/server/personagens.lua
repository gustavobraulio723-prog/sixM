-- Escolha e criação de personagem, nascer e guardar posição.
Personagens = {}
local pedidosPalco = {} -- v157b: [src] = hora do último 'rp:palco:pedir' atendido

local function listaDa(usuario)
    local l = {}
    for _, p in pairs(DB.todos('personagens')) do
        if p.usuario == usuario then l[#l + 1] = p end
    end
    table.sort(l, function(a, b) return a.id < b.id end)
    return l
end
Personagens.listaDa = listaDa

-- o que vai para a tela de escolha
function Personagens.resumo(usuario)
    local r = {}
    for _, p in ipairs(listaDa(usuario)) do
        local b = Core.conta_bancaria(p.id)
        local g = {}
        for k in pairs(Core.grupos(p.id)) do g[#g + 1] = Config.grupos[k] and Config.grupos[k].nome or k end
        r[#r + 1] = { id = p.id, nome = p.nome, sobrenome = p.sobrenome, idade = p.idade, sexo = p.sexo, modelo = p.modelo,
            dinheiro = b.carteira + b.banco, grupos = g }
    end
    return r
end

-- v156: o palco (Config.palco) só vai para o cliente com as coordenadas do personagem preenchidas
local avisouPalco = false
function Personagens.palco()
    local p = Config.palco
    if not (p and p.ligado) then return nil end
    local function num(v) return type(v) == 'number' and v == v end
    local function ponto(t) return type(t) == 'table' and num(t.x) and num(t.y) and num(t.z) end
    if not ponto(p.personagem) then
        if not avisouPalco then
            avisouPalco = true
            print('rp-base: palco sem coordenadas (Config.palco.personagem); a tela de personagem usa a camera de cinema')
        end
        return nil
    end
    return { personagem = p.personagem, camera = ponto(p.camera) and p.camera or nil, olhar = ponto(p.olhar) and p.olhar or nil,
        fov = p.fov, distancia = p.distancia, altura = p.altura, lado = p.lado, rosto = type(p.rosto) == 'table' and p.rosto or nil }
end

function Personagens.mandarLista(src, erro)
    local o = Core.online[src]
    if not o then return end
    local cam = Config.cameraEntrada
    TriggerClientEvent('rp:personagens', src, { lista = Personagens.resumo(o.usuario), max = Config.personagensMax, erro = erro,
        camera = (cam and cam.ligada) and cam or nil, palco = Personagens.palco() })
end

-- v157b: perto do palco da tela de personagem (nunca é guardado: lá ninguém está jogando de verdade)
function Personagens.noPalco(pos)
    local p = Config.palco
    local a = p and p.ligado and p.personagem
    return type(a) == 'table' and type(a.x) == 'number' and Regras.distancia(pos, a) < 15.0
end

-- guarda a posição atual (nunca a do limbo, nunca a do palco, só de quem já escolheu o personagem)
function Personagens.guardarPosicao(src)
    local o = Core.online[src]
    local p = Core.personagem(src)
    if not p or not o or not o.personagem then return end
    local ped = GetPlayerPed(src)
    if not ped or ped == 0 or not DoesEntityExist(ped) then return end
    local c = GetEntityCoords(ped)
    local pos = { x = c.x, y = c.y, z = c.z, heading = GetEntityHeading(ped) }
    if Personagens.noPalco(pos) then return end
    if Regras.posicaoBoa(pos, Config.limboZ) then
        p.posicao = pos
        DB.marcar('personagens')
    end
    local vida = GetEntityHealth(ped)
    if vida and vida > 0 then p.vida = vida end
end

function Personagens.nascer(src, p)
    local s = p.posicao
    if not Regras.posicaoBoa(s, Config.limboZ) then
        if s then print(('rp-base: posição salva de #%d era ruim; nascendo no ponto do config'):format(p.id)) end
        s = Config.spawn
    end
    local ped = GetPlayerPed(src)
    SetEntityCoords(ped, s.x, s.y, s.z)
    SetEntityHeading(ped, s.heading or 0.0)
    if p.vida and p.vida > 0 then SetEntityHealth(ped, p.vida) end
    return s
end

function Personagens.entrarCom(src, p)
    local o = Core.online[src]
    o.personagem = p.id
    p.fome, p.sede = p.fome or 100, p.sede or 100
    local s = Personagens.nascer(src, p)
    print(('rp-base: %s jogando como #%d %s %s'):format(GetPlayerName(src), p.id, p.nome, p.sobrenome))
    local desc = Config.cameraDescida
    -- pos/descida: a tela de personagem (rp-personagens) faz a câmera descer até aqui
    TriggerClientEvent('rp:entrou', src, { id = p.id, nome = p.nome, sobrenome = p.sobrenome, idade = p.idade, sexo = p.sexo,
        modelo = p.modelo, pos = { x = s.x, y = s.y, z = s.z }, descida = (desc and desc.ligada) and desc or nil })
    TriggerEvent('rp:personagemEntrou', src, p.id)
    Core.notificar(src, 'sucesso', ('Welcome, %s %s.'):format(p.nome, p.sobrenome))
end

function Personagens.criar(src, d)
    local o = Core.online[src]
    if not o then return false, 'Account not loaded.' end
    if o.personagem then return false, 'You are already playing.' end
    local v, err = Regras.validarPersonagem(d, Config)
    if not v then return false, err end
    if #listaDa(o.usuario) >= Config.personagensMax then return false, ('Limit of %d characters.'):format(Config.personagensMax) end
    -- v159b: nome e sobrenome iguais aos de outro personagem do servidor (maiúsculas/minúsculas não contam)
    local chave = (v.nome .. ' ' .. v.sobrenome):lower()
    for _, p in pairs(DB.todos('personagens')) do
        if type(p.nome) == 'string' and type(p.sobrenome) == 'string' and (p.nome .. ' ' .. p.sobrenome):lower() == chave then
            return false, 'A character with this name already exists.'
        end
    end
    local id = DB.proximo('personagem')
    -- v157: modelo = corpo OTHER (ped comum do jogo; nil = Jason/Lucia pelo sexo)
    local p = { id = id, usuario = o.usuario, nome = v.nome, sobrenome = v.sobrenome, idade = v.idade, sexo = v.sexo, modelo = v.modelo,
        criado = os.time(), fome = 100, sede = 100 }
    DB.set('personagens', id, p)
    DB.set('bancos', id, { carteira = Config.dinheiroInicial.carteira, banco = Config.dinheiroInicial.banco, extrato = {} })
    local inv = {}
    for item, q in pairs(Config.itensIniciais) do inv[item] = q end
    DB.set('inventarios', id, inv)
    DB.set('grupos', id, {})
    DB.salvar()
    print(('rp-base: personagem #%d criado: %s %s'):format(id, v.nome, v.sobrenome))
    Personagens.entrarCom(src, p)
    return true
end

function Personagens.escolher(src, id)
    local o = Core.online[src]
    if not o then return false, 'Account not loaded.' end
    if o.personagem then return false, 'You are already playing.' end
    local p = DB.get('personagens', tonumber(id) or -1)
    if not p or p.usuario ~= o.usuario then return false, 'Character not found.' end
    Personagens.entrarCom(src, p)
    return true
end

local function chegou(src)
    local lic = Core.licencaDe(src)
    if not lic then return DropPlayer(src, 'No identification.') end
    local c = Core.conta(lic, GetPlayerName(src))
    Core.online[src] = { usuario = c.id, licenca = lic }
    print(('rp-base: %s entrou (usuário #%d)'):format(GetPlayerName(src), c.id))
    SetTimeout(0, function() Personagens.mandarLista(src) end) -- v158b: sem espera (antes 500 ms)
end
AddEventHandler('playerJoining', function() chegou(source) end)
for _, id in ipairs(GetPlayers()) do chegou(tonumber(id)) end -- recurso reiniciado com gente online

AddEventHandler('playerDropped', function()
    local src = source
    Personagens.guardarPosicao(src)
    pedidosPalco[src] = nil
    Core.online[src] = nil
    DB.salvar()
end)

-- v157b: a tela de personagem pede para levar o jogador ao palco (só antes de escolher; no máximo a cada 2 s). O teleporte
-- sai daqui (autorizado pelo sync do servidor), nunca só do cliente.
RegisterNetEvent('rp:palco:pedir', function()
    local src = source
    local o = Core.online[src]
    local palco = Personagens.palco()
    if not o or o.personagem or not palco then return end
    local agora = GetGameTimer and GetGameTimer() or os.time() * 1000
    if pedidosPalco[src] and agora - pedidosPalco[src] < 2000 then return end
    pedidosPalco[src] = agora
    local a = palco.personagem
    SetEntityCoords(GetPlayerPed(src), a.x, a.y, a.z)
end)

RegisterNetEvent('rp:pedirPersonagens', function()
    local src = source
    if Core.online[src] and not Core.online[src].personagem then Personagens.mandarLista(src) end
end)
RegisterNetEvent('rp:criarPersonagem', function(d)
    local src = source
    local ok, err = Personagens.criar(src, d)
    if not ok then Personagens.mandarLista(src, err) end
end)
RegisterNetEvent('rp:escolherPersonagem', function(id)
    local src = source
    local ok, err = Personagens.escolher(src, id)
    if not ok then Personagens.mandarLista(src, err) end
end)

CreateThread(function()
    while true do
        Wait(Config.salvarPosicaoSegundos * 1000)
        for src in pairs(Core.online) do Personagens.guardarPosicao(src) end
        DB.salvar()
    end
end)

AddEventHandler('onResourceStop', function(nome)
    if nome ~= GetCurrentResourceName() then return end
    for src in pairs(Core.online) do Personagens.guardarPosicao(src) end
    DB.salvar()
end)
