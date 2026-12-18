-- Núcleo (estilo vRP): conta por licença (user id), personagem (char id), grupos/permissões, dinheiro e exports.
Core = { online = {} } -- [source] = { usuario, licenca, personagem (id ou nil) }

-- ---------- avisos ----------
-- tipo: 'sucesso' | 'erro' | 'aviso' | 'info'
function Core.notificar(src, tipo, texto)
    if src == 0 or src == nil then return print(texto) end
    TriggerClientEvent('rp:notify', src, { tipo = tipo or 'info', texto = texto })
end
function Core.avisar(src, texto) Core.notificar(src, 'info', texto) end

-- ---------- conta ----------
-- licença do launcher; sem ela (cliente sem launcher) usa o nome, se Config.exigirLicenca = false
function Core.licencaDe(src)
    local lic = GetPlayerIdentifierByType(src, 'license')
    if lic then return lic end
    local nome = GetPlayerName(src)
    return nome and ('name:' .. nome) or nil
end

function Core.conta(lic, nome)
    local c = DB.get('contas', lic)
    if not c then
        c = { id = DB.proximo('usuario'), licenca = lic, nome = nome, criado = os.time() }
        DB.set('contas', lic, c)
        print(('rp-base: conta nova #%d (%s)'):format(c.id, nome or '?'))
    elseif nome and c.nome ~= nome then
        c.nome = nome
        DB.marcar('contas')
    end
    return c
end

function Core.contaPorId(usuario)
    usuario = tonumber(usuario)
    for _, c in pairs(DB.todos('contas')) do if c.id == usuario then return c end end
end

function Core.usuario(src) local o = Core.online[tonumber(src)]; return o and o.usuario end
function Core.personagemId(src) local o = Core.online[tonumber(src)]; return o and o.personagem end
function Core.personagem(src) local id = Core.personagemId(src); return id and DB.get('personagens', id) end
function Core.sourceDe(personagemId)
    personagemId = tonumber(personagemId)
    for src, o in pairs(Core.online) do if o.personagem == personagemId then return src end end
end
function Core.nomeRP(src)
    local p = Core.personagem(src)
    return p and (p.nome .. ' ' .. p.sobrenome) or (GetPlayerName(src) or '?')
end

-- id de jogador vindo de comando: precisa estar online
function Core.alvo(arg)
    local id = tonumber(arg)
    if id and Core.online[id] then return id end
end

-- ---------- grupos e permissões ----------
function Core.grupos(personagemId)
    local g = DB.get('grupos', personagemId)
    if not g then g = {}; DB.set('grupos', personagemId, g) end
    return g
end

function Core.temGrupo(src, grupo)
    local id = Core.personagemId(src)
    return id ~= nil and Core.grupos(id)[grupo] == true
end

function Core.setGrupo(personagemId, grupo, ligado)
    if not Config.grupos[grupo] then return false end
    Core.grupos(personagemId)[grupo] = ligado and true or nil
    DB.marcar('grupos')
    local src = Core.sourceDe(personagemId)
    if src then TriggerEvent('rp:gruposMudaram', src, personagemId) end
    return true
end

-- admin do servidor (server.json "admins" / ACE) ou personagem com permissão
function Core.temPermissao(src, perm)
    if src == 0 then return true end
    if IsPlayerAceAllowed(src, 'rp.' .. perm) then return true end
    local id = Core.personagemId(src)
    if not id then return false end
    for g in pairs(Core.grupos(id)) do
        local def = Config.grupos[g]
        for _, p in ipairs(def and def.permissoes or {}) do
            if p == perm or p == '*' then return true end
        end
    end
    return false
end
function Core.ehAdmin(src) return Core.temPermissao(src, 'admin') end

-- ---------- dinheiro ----------
function Core.conta_bancaria(personagemId)
    local b = DB.get('bancos', personagemId)
    if not b then
        b = { carteira = 0, banco = 0, extrato = {} }
        DB.set('bancos', personagemId, b)
    end
    b.extrato = b.extrato or {}
    return b
end

function Core.extrato(personagemId, tipo, valor, detalhe)
    local b = Core.conta_bancaria(personagemId)
    table.insert(b.extrato, 1, { tipo = tipo, valor = valor, detalhe = detalhe, quando = os.time() })
    while #b.extrato > Config.extratoMax do table.remove(b.extrato) end
    DB.marcar('bancos')
end

function Core.dinheiro(src)
    local id = Core.personagemId(src)
    if not id then return 0, 0 end
    local b = Core.conta_bancaria(id)
    return b.carteira, b.banco
end

-- valor pode ser negativo (tira). onde: 'carteira' (padrão) ou 'banco'. Não deixa ficar negativo.
function Core.darDinheiro(src, valor, onde)
    local id = Core.personagemId(src)
    valor = tonumber(valor)
    if not id or not valor then return false end
    valor = math.floor(valor)
    onde = onde == 'banco' and 'banco' or 'carteira'
    local b = Core.conta_bancaria(id)
    if b[onde] + valor < 0 then return false end
    b[onde] = b[onde] + valor
    DB.marcar('bancos')
    return true
end

function Core.tirarDinheiro(src, valor, onde)
    valor = Regras.inteiroPositivo(valor)
    if not valor then return false end
    return Core.darDinheiro(src, -valor, onde)
end

-- ---------- itens (o inventário completo fica em server/inventario.lua) ----------
function Core.inventario(personagemId)
    local inv = DB.get('inventarios', personagemId)
    if not inv then inv = {}; DB.set('inventarios', personagemId, inv) end
    return inv
end

function Core.darItem(src, item, qtd)
    local id = Core.personagemId(src)
    qtd = Regras.inteiroPositivo(qtd)
    if not id or not qtd then return false, 'Invalid amount.' end
    local inv = Core.inventario(id)
    local ok, err = Regras.cabe(inv, item, qtd, Config.itens, Config.pesoMaximo)
    if not ok then return false, err end
    inv[item] = (inv[item] or 0) + qtd
    DB.marcar('inventarios')
    return true
end

function Core.tirarItem(src, item, qtd)
    local id = Core.personagemId(src)
    qtd = Regras.inteiroPositivo(qtd)
    if not id or not qtd then return false end
    local inv = Core.inventario(id)
    if (inv[item] or 0) < qtd then return false end
    inv[item] = inv[item] - qtd
    if inv[item] <= 0 then inv[item] = nil end
    DB.marcar('inventarios')
    return true
end

function Core.quantidade(src, item)
    local id = Core.personagemId(src)
    return id and (Core.inventario(id)[item] or 0) or 0
end

-- ---------- veículos (tabela pronta para a garagem da fase 2) ----------
function Core.darVeiculo(personagemId, modelo, placa)
    local v = DB.get('veiculos', personagemId) or {}
    v[#v + 1] = { modelo = modelo, placa = placa }
    DB.set('veiculos', personagemId, v)
end

-- ---------- exports (para outros recursos: exports['rp-base']:GetUserId(source)) ----------
exports('GetUserId', function(src) return Core.usuario(src) end)
exports('GetCharId', function(src) return Core.personagemId(src) end)
exports('GetSource', function(charId) return Core.sourceDe(charId) end)
exports('GetIdentity', function(src)
    local p = Core.personagem(src)
    if not p then return nil end
    -- v157: modelo = corpo OTHER (id do catálogo de peds do multiSIX, ex. 'a_m_x_aa_swampfolk_casual_mixed_low_00'); nil = Jason/Lucia
    return { id = p.id, usuario = p.usuario, nome = p.nome, sobrenome = p.sobrenome, idade = p.idade, sexo = p.sexo, modelo = p.modelo }
end)
exports('HasGroup', function(src, g) return Core.temGrupo(src, g) end)
exports('HasPermission', function(src, perm) return Core.temPermissao(src, perm) end)
exports('SetGroup', function(charId, g, ligado) return Core.setGrupo(charId, g, ligado ~= false) end)
exports('GetMoney', function(src) local c, b = Core.dinheiro(src); return { carteira = c, banco = b } end)
exports('GiveMoney', function(src, v, onde) return Core.darDinheiro(src, Regras.inteiroPositivo(v) or 0, onde) end)
exports('TakeMoney', function(src, v, onde) return Core.tirarDinheiro(src, v, onde) end)
exports('GiveItem', function(src, item, qtd) return (Core.darItem(src, item, qtd)) end)
exports('TakeItem', function(src, item, qtd) return Core.tirarItem(src, item, qtd) end)
exports('GetItemAmount', function(src, item) return Core.quantidade(src, item) end)
exports('Notify', function(src, tipo, texto) Core.notificar(src, tipo, texto) end)
-- v156: personagens da conta de quem está na tela de escolha (prévia da roupa no palco): { { id, sexo }, ... }
exports('GetUserChars', function(src)
    local u = Core.usuario(src)
    if not u then return {} end
    local l = {}
    for _, p in ipairs(Personagens.listaDa(u)) do l[#l + 1] = { id = p.id, sexo = p.sexo, modelo = p.modelo } end
    return l
end)
