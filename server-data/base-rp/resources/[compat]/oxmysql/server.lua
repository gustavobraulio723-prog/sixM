-- exports do oxmysql (e ghmattimysql / mysql-async) apontando para o banco embutido.
-- O MySQL.* vem de lib/MySQL.lua (o mesmo que os recursos incluem com '@oxmysql/lib/MySQL.lua').
local code = LoadResourceFile(GetCurrentResourceName(), 'lib/MySQL.lua')
assert(load(code, '@oxmysql/lib/MySQL.lua'))()

local function reg(name, fn)
    exports(name, fn)
    exports(name .. 'Sync', function(q, p) return fn(q, p) end)
    exports(name .. '_async', function(q, p) return fn(q, p) end)
end

for _, k in ipairs({ 'query', 'single', 'scalar', 'insert', 'update', 'prepare', 'rawExecute', 'execute', 'fetch' }) do
    reg(k, function(q, p, cb) return MySQL[k](q, p, cb) end)
end
reg('transaction', function(q, p, cb) return MySQL.transaction(q, p, cb) end)
exports('isReady', function() return true end)
exports('awaitConnection', function() return true end)

-- mysql-async
exports('mysql_execute', function(q, p, cb) return MySQL.Async.execute(q, p, cb) end)
exports('mysql_fetch_all', function(q, p, cb) return MySQL.Async.fetchAll(q, p, cb) end)
exports('mysql_fetch_scalar', function(q, p, cb) return MySQL.Async.fetchScalar(q, p, cb) end)
exports('mysql_insert', function(q, p, cb) return MySQL.Async.insert(q, p, cb) end)
exports('mysql_transaction', function(q, p, cb) return MySQL.transaction(q, p, cb) end)

-- arquivos .sql: o dono do servidor pode rodar  sixm_sql recurso/arquivo.sql  no console
RegisterCommand('sixm_sql', function(src, args)
    if src ~= 0 then return end
    local res, path = (args[1] or ''):match('^([^/]+)/(.+)$')
    local text = res and LoadResourceFile(res, path)
    if not text then print('uso: sixm_sql recurso/arquivo.sql') return end
    local ok, err = __sixm_db(text, {})
    print(ok and ('sql importado: ' .. args[1]) or ('erro no sql: ' .. tostring(err)))
end, true)

print('oxmysql (multiSIX): banco embutido pronto')
