-- Entrada no servidor (deferrals): banimento e whitelist.
-- Whitelist: quem é novo recebe um número de pedido e fica "pendente". Um admin aprova com /aprovar número
-- (no jogo ou no console do servidor). Depois de aprovado entra sempre.
Conexao = {}

-- banimento ativo desta licença? devolve o registro ou nil (o vencido é apagado)
function Conexao.ban(lic)
    local b = DB.get('bans', lic)
    if not b then return nil end
    if (b.ate or 0) > 0 and os.time() >= b.ate then
        DB.del('bans', lic)
        return nil
    end
    return b
end

function Conexao.textoBan(b)
    local quando = (b.ate or 0) > 0 and ('until ' .. os.date('%Y-%m-%d %H:%M', b.ate)) or 'forever'
    return ('You are banned %s. Reason: %s'):format(quando, b.motivo or 'no reason')
end

-- 'aprovado' | 'pendente' (e o código do pedido)
function Conexao.whitelist(lic, nome)
    if not Config.whitelist then return 'aprovado' end
    local w = DB.get('whitelist', lic)
    if w and w.status == 'aprovado' then return 'aprovado' end
    if not w then
        w = { codigo = DB.proximo('pedido'), nome = nome, status = 'pendente', quando = os.time() }
        DB.set('whitelist', lic, w)
        DB.salvar()
        print(('rp-base: pedido de whitelist nº %d de %s (aprove com: aprovar %d)'):format(w.codigo, nome, w.codigo))
    end
    return 'pendente', w.codigo
end

function Conexao.pedido(codigo)
    codigo = tonumber(codigo)
    for lic, w in pairs(DB.todos('whitelist')) do
        if w.codigo == codigo then return lic, w end
    end
end

function Conexao.aprovar(codigo)
    local lic, w = Conexao.pedido(codigo)
    if not w then return false end
    w.status = 'aprovado'
    DB.marcar('whitelist')
    DB.salvar()
    return true, w
end

function Conexao.pendentes()
    local l = {}
    for _, w in pairs(DB.todos('whitelist')) do
        if w.status == 'pendente' then l[#l + 1] = w end
    end
    table.sort(l, function(a, b) return a.codigo < b.codigo end)
    return l
end

-- conexão ainda esperando (id temporário): confere os identificadores dela nas permissões do servidor
function Conexao.ehAdminNaEntrada(src)
    for _, id in ipairs(GetPlayerIdentifiers(src) or {}) do
        if IsPrincipalAceAllowed('identifier.' .. id, 'rp.admin') then return true end
    end
    return false
end

AddEventHandler('playerConnecting', function(nome, setKickReason, deferrals)
    local src = source
    deferrals.defer()
    deferrals.update('Checking your account...')
    local lic = GetPlayerIdentifierByType(src, 'license')
    if not lic then
        if Config.exigirLicenca then
            return deferrals.done('This server requires joining through the 6M launcher.')
        end
        lic = 'name:' .. tostring(nome)
    end
    local b = Conexao.ban(lic)
    if b then return deferrals.done(Conexao.textoBan(b)) end
    -- admin do server.json ("admins") ou de ACE entra sempre: o dono nunca fica preso na própria whitelist
    if Conexao.ehAdminNaEntrada(src) then
        local w = DB.get('whitelist', lic)
        if not w or w.status ~= 'aprovado' then
            DB.set('whitelist', lic, { codigo = w and w.codigo or DB.proximo('pedido'), nome = nome, status = 'aprovado', quando = os.time() })
            DB.salvar()
            print(('rp-base: %s é admin: whitelist aprovada sozinha'):format(nome))
        end
        return deferrals.done()
    end
    local estado, codigo = Conexao.whitelist(lic, nome)
    if estado ~= 'aprovado' then
        return deferrals.done(('Whitelist: your request #%d is waiting for approval. Ask an admin: /aprovar %d'):format(codigo, codigo))
    end
    deferrals.done()
end)

-- ---------- comandos de staff (whitelist e banimento) ----------
local function staff(src)
    if Core.ehAdmin(src) then return true end
    Core.notificar(src, 'erro', 'You do not have permission.')
end

RegisterCommand('pendentes', function(src)
    if not staff(src) then return end
    local l = Conexao.pendentes()
    if #l == 0 then return Core.avisar(src, 'No whitelist requests.') end
    local t = {}
    for _, w in ipairs(l) do t[#t + 1] = ('#%d %s'):format(w.codigo, w.nome or '?') end
    Core.avisar(src, 'Pending: ' .. table.concat(t, ' | '))
end)

RegisterCommand('aprovar', function(src, args)
    if not staff(src) then return end
    local ok, w = Conexao.aprovar(args[1])
    if not ok then return Core.notificar(src, 'erro', 'Usage: /aprovar number (see /pendentes)') end
    print(('rp-base: whitelist nº %d (%s) aprovada por %s'):format(w.codigo, w.nome or '?', src == 0 and 'console' or GetPlayerName(src)))
    Core.notificar(src, 'sucesso', ('Whitelist #%d (%s) approved.'):format(w.codigo, w.nome or '?'))
end)

RegisterCommand('reprovar', function(src, args)
    if not staff(src) then return end
    local lic, w = Conexao.pedido(args[1])
    if not w then return Core.notificar(src, 'erro', 'Usage: /reprovar number') end
    DB.del('whitelist', lic)
    Core.notificar(src, 'sucesso', ('Request #%d deleted.'):format(w.codigo))
end)

-- /banir id horas motivo   (horas 0 = para sempre)
RegisterCommand('banir', function(src, args, raw)
    if not staff(src) then return end
    local alvo, horas = Core.alvo(args[1]), tonumber(args[2])
    if not alvo or not horas or horas < 0 then return Core.notificar(src, 'erro', 'Usage: /banir id hours reason (0 hours = forever)') end
    local motivo = raw:match('^%S+%s+%S+%s+%S+%s+(.+)$') or 'no reason'
    local o = Core.online[alvo]
    local b = { usuario = o.usuario, motivo = motivo, por = src == 0 and 'console' or GetPlayerName(src), quando = os.time(),
        ate = horas > 0 and (os.time() + math.floor(horas * 3600)) or 0 }
    DB.set('bans', o.licenca, b)
    DB.salvar()
    print(('rp-base: usuário #%d banido por %s: %s'):format(o.usuario, b.por, motivo))
    Core.notificar(src, 'sucesso', ('User #%d banned.'):format(o.usuario))
    DropPlayer(alvo, Conexao.textoBan(b))
end)

-- /desbanir idDoUsuario   (o número da conta, mostrado em /banidos)
RegisterCommand('desbanir', function(src, args)
    if not staff(src) then return end
    local u = tonumber(args[1])
    for lic, b in pairs(DB.todos('bans')) do
        if b.usuario == u then
            DB.del('bans', lic)
            DB.salvar()
            return Core.notificar(src, 'sucesso', ('User #%d unbanned.'):format(u))
        end
    end
    Core.notificar(src, 'erro', 'Usage: /desbanir userId (see /banidos)')
end)

RegisterCommand('banidos', function(src)
    if not staff(src) then return end
    local t = {}
    for _, b in pairs(DB.todos('bans')) do t[#t + 1] = ('#%s %s'):format(tostring(b.usuario), b.motivo or '') end
    Core.avisar(src, #t > 0 and ('Banned: ' .. table.concat(t, ' | ')) or 'Nobody banned.')
end)
