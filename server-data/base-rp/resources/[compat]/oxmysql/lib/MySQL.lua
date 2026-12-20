-- MySQL.* no estilo do oxmysql, usando o banco embutido do servidor (__sixm_db).
-- Incluído pelos recursos com  server_script '@oxmysql/lib/MySQL.lua'  (ou '@mysql-async/lib/MySQL.lua').
if not IsDuplicityVersion() then return end
if MySQL and MySQL.__sixm then return end

local db = __sixm_db
local resource = GetCurrentResourceName()

local function run(query, params)
    if type(query) ~= 'string' then error('MySQL: a consulta precisa ser texto', 3) end
    local ok, res, cols = db(query, params or {})
    if not ok then error(('MySQL [%s]: %s'):format(resource, tostring(res)), 3) end
    return res, cols
end

local function isRows(res) return res[1] ~= nil or next(res) == nil end

local transforms = {
    query = function(res) return res end,
    single = function(res) if isRows(res) then return res[1] end return nil end,
    scalar = function(res, cols)
        if not isRows(res) or not res[1] then return nil end
        return res[1][cols and cols[1] or next(res[1])]
    end,
    insert = function(res) return res.insertId end,
    update = function(res) return res.affectedRows end,
    prepare = function(res, cols)
        if isRows(res) and cols and #cols > 0 then
            if #res == 0 then return nil end
            if #res == 1 then
                if #cols == 1 then return res[1][cols[1]] end
                return res[1]
            end
            return res
        end
        if res.insertId and res.insertId > 0 and res.affectedRows and res.affectedRows > 0 then return res.insertId end
        return res.affectedRows
    end,
}
transforms.rawExecute = transforms.query
transforms.execute = transforms.query
transforms.fetch = transforms.query

-- params de prepare/rawExecute podem ser uma lista de listas (roda uma vez para cada)
local function call(kind, query, params)
    local t = transforms[kind]
    if (kind == 'prepare' or kind == 'rawExecute') and type(params) == 'table' and type(params[1]) == 'table' then
        local out = {}
        for i, p in ipairs(params) do
            local res, cols = run(query, p)
            out[i] = t(res, cols)
        end
        return out
    end
    return t(run(query, params))
end

local function method(kind)
    local m = {}
    m.await = function(query, params) return call(kind, query, params) end
    return setmetatable(m, {
        __call = function(_, query, params, cb)
            if type(params) == 'function' then params, cb = nil, params end
            local ok, res = pcall(call, kind, query, params)
            if not ok then
                print(('^1%s^0'):format(res))
                if cb then cb(nil, res) end
                return nil
            end
            if cb then cb(res) end
            return res
        end,
    })
end

local function transaction(queries, params, cb)
    if type(params) == 'function' then params, cb = nil, params end
    local list = {}
    for k, q in pairs(queries) do
        if type(q) == 'string' then list[#list + 1] = { q, params }
        elseif type(q) == 'table' then list[#list + 1] = { q.query or q[1], q.values or q.parameters or q[2] or params }
        elseif type(k) == 'string' then list[#list + 1] = { k, q } end
    end
    db('BEGIN', {})
    for _, q in ipairs(list) do
        local ok, err = db(q[1], q[2] or {})
        if not ok then
            db('ROLLBACK', {})
            print(('^1MySQL [%s] transaction: %s^0'):format(resource, tostring(err)))
            if cb then cb(false) end
            return false
        end
    end
    db('COMMIT', {})
    if cb then cb(true) end
    return true
end

MySQL = { __sixm = true }
for _, k in ipairs({ 'query', 'single', 'scalar', 'insert', 'update', 'prepare', 'rawExecute', 'execute', 'fetch' }) do
    MySQL[k] = method(k)
end
MySQL.transaction = setmetatable({ await = function(q, p) return transaction(q, p) end }, { __call = function(_, q, p, cb) return transaction(q, p, cb) end })
MySQL.ready = setmetatable({ await = function() return true end }, { __call = function(_, cb) if cb then CreateThread(cb) end end })
MySQL.isReady = function() return true end
MySQL.awaitConnection = function() return true end
MySQL.startTransaction = function(fn) -- fn(query) devolve false para desfazer
    db('BEGIN', {})
    local ok, keep = pcall(fn, function(q, p) return call('query', q, p) end)
    if ok and keep ~= false then db('COMMIT', {}) return true end
    db('ROLLBACK', {})
    return false
end

-- mysql-async (bases antigas: ESX 1.x, vRP)
local function async(kind)
    return function(query, params, cb)
        if type(params) == 'function' then params, cb = nil, params end
        local ok, res = pcall(call, kind, query, params)
        if not ok then print(('^1%s^0'):format(res)) res = nil end
        if cb then cb(res) end
    end
end
local function sync(kind) return function(query, params) return call(kind, query, params) end end
MySQL.Async = {
    fetchAll = async('query'), fetchScalar = async('scalar'), fetchSingle = async('single'),
    execute = async('update'), insert = async('insert'),
    transaction = function(q, p, cb) return transaction(q, p, cb) end,
    store = function(q, cb) if cb then cb(q) end end,
}
MySQL.Sync = {
    fetchAll = sync('query'), fetchScalar = sync('scalar'), fetchSingle = sync('single'),
    execute = sync('update'), insert = sync('insert'),
    transaction = function(q, p) return transaction(q, p) end,
    store = function(q) return q end,
}
