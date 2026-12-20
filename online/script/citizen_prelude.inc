R"LUA(
-- Peças do "Citizen" do FiveM que as bases (ESX, QBCore/Qbox, ox_lib, vRP) usam. Escrito do zero para o multiSIX.
-- Roda depois do prelúdio principal, no servidor e no cliente.

Citizen.CreateThreadNow = Citizen.CreateThreadNow or CreateThread -- CreateThread já começa na hora
Citizen.SetTimeout = Citizen.SetTimeout or SetTimeout

-- SetTimeout que devolve um id (ClearTimeout cancela), SetInterval/ClearInterval
do
  local raw, nextId, cancelled = SetTimeout, 0, {}
  SetTimeout = function(ms, fn)
    nextId = nextId + 1
    local id = nextId
    raw(ms, function() if cancelled[id] then cancelled[id] = nil return end fn() end)
    return id
  end
  Citizen.SetTimeout = SetTimeout
  ClearTimeout = function(id) if id then cancelled[id] = true end end
  local intervals = {}
  SetInterval = function(fn, ms)
    nextId = nextId + 1
    local id = nextId
    intervals[id] = ms or 0
    CreateThread(function()
      while intervals[id] do
        Wait(intervals[id])
        if not intervals[id] then break end
        fn()
      end
    end)
    return id
  end
  ClearInterval = function(id) intervals[id] = nil end
end

-- promise / Citizen.Await (mesma forma de uso do FiveM: promise.new(), p:resolve(v), p:reject(e), p:next(ok, falha))
do
  local P = {}
  P.__index = P
  local PENDING, OK, FAIL = 0, 1, 2
  local function settle(p, st, v)
    if p.state ~= PENDING then return end
    p.state, p.value = st, v
    local q = p.queue
    p.queue = {}
    for _, f in ipairs(q) do f() end
  end
  function P.new(fn)
    local p = setmetatable({ state = PENDING, queue = {} }, P)
    if fn then
      local okc, err = pcall(fn, function(v) p:resolve(v) end, function(e) p:reject(e) end)
      if not okc then p:reject(err) end
    end
    return p
  end
  function P:resolve(v)
    if type(v) == 'table' and getmetatable(v) == P then
      v:next(function(x) settle(self, OK, x) end, function(e) settle(self, FAIL, e) end)
    else settle(self, OK, v) end
  end
  function P:reject(e) settle(self, FAIL, e) end
  function P:next(onOk, onFail)
    local n = P.new()
    local function run()
      local h = self.state == OK and onOk or onFail
      if not h then
        if self.state == OK then n:resolve(self.value) else n:reject(self.value) end
        return
      end
      local okc, r = pcall(h, self.value)
      if okc then n:resolve(r) else n:reject(r) end
    end
    if self.state == PENDING then table.insert(self.queue, run) else run() end
    return n
  end
  P.catch = function(self, f) return self:next(nil, f) end
  function P.all(list)
    local n, left, res = P.new(), #list, {}
    if left == 0 then n:resolve(res) end
    for i, p in ipairs(list) do
      p:next(function(v) res[i] = v left = left - 1 if left == 0 then n:resolve(res) end end, function(e) n:reject(e) end)
    end
    return n
  end
  promise = P
  Citizen.Await = function(p)
    if type(p) ~= 'table' or getmetatable(p) ~= P then return p end
    while p.state == PENDING do Wait(0) end
    if p.state == FAIL then error(p.value, 2) end
    return p.value
  end
  Await = Citizen.Await
end

-- vetores que faltavam (vector3 vem do prelúdio principal)
do
  local function mk(names)
    local mt = {}
    mt.__index = function(t, k)
      if k == 'xy' then return vector2(t.x, t.y) end
      if k == 'xyz' and t.z then return vector3(t.x, t.y, t.z) end
      return nil
    end
    local function op(f) return function(a, b)
      local r = {}
      for _, n in ipairs(names) do
        local x = type(a) == 'number' and a or a[n]
        local y = type(b) == 'number' and b or b[n]
        r[n] = f(x, y)
      end
      return setmetatable(r, mt)
    end end
    mt.__add = op(function(x, y) return x + y end)
    mt.__sub = op(function(x, y) return x - y end)
    mt.__mul = op(function(x, y) return x * y end)
    mt.__div = op(function(x, y) return x / y end)
    mt.__unm = function(a) local r = {} for _, n in ipairs(names) do r[n] = -a[n] end return setmetatable(r, mt) end
    mt.__len = function(a) local s = 0 for _, n in ipairs(names) do s = s + a[n] * a[n] end return math.sqrt(s) end
    mt.__eq = function(a, b) for _, n in ipairs(names) do if a[n] ~= b[n] then return false end end return true end
    mt.__tostring = function(a)
      local p = {}
      for _, n in ipairs(names) do p[#p + 1] = string.format('%.2f', a[n]) end
      return 'vector' .. #names .. '(' .. table.concat(p, ', ') .. ')'
    end
    return function(...)
      local args, r = { ... }, {}
      if type(args[1]) == 'table' then
        local t = args[1]
        for i, n in ipairs(names) do r[n] = (tonumber(t[n] or t[i]) or 0) + 0.0 end
      else
        for i, n in ipairs(names) do r[n] = (tonumber(args[i]) or 0) + 0.0 end
      end
      return setmetatable(r, mt)
    end
  end
  vector2 = mk({ 'x', 'y' })
  vec2 = vector2
  vector4 = mk({ 'x', 'y', 'z', 'w' })
  vec4 = vector4
  quat = mk({ 'w', 'x', 'y', 'z' })
  vec = function(...)
    local n = select('#', ...)
    if n == 2 then return vector2(...) elseif n == 4 then return vector4(...) end
    return vector3(...)
  end
end

table.create = table.create or function() return {} end
table.wipe = table.wipe or function(t) for k in pairs(t) do t[k] = nil end return t end

-- GetHashKey / joaat: one-at-a-time do Jenkins em minúsculas, 32 bits com sinal (igual ao FiveM)
do
  local function joaat(s)
    s = string.lower(tostring(s))
    local h = 0
    for i = 1, #s do
      h = (h + s:byte(i)) & 0xFFFFFFFF
      h = (h + (h << 10)) & 0xFFFFFFFF
      h = h ~ (h >> 6)
    end
    h = (h + (h << 3)) & 0xFFFFFFFF
    h = h ~ (h >> 11)
    h = (h + (h << 15)) & 0xFFFFFFFF
    if h >= 0x80000000 then h = h - 0x100000000 end
    return h
  end
  GetHashKey = GetHashKey or joaat
  _G.joaat = joaat
end

-- msgpack (pack/unpack com o formato padrão MessagePack; feito aqui, usado pelas bases para guardar dados)
do
  local spack, sunpack = string.pack, string.unpack
  local enc
  local function isArray(t)
    local n = #t
    local c = 0
    for k in pairs(t) do
      if math.type(k) ~= 'integer' or k < 1 or k > n then return false end
      c = c + 1
    end
    return c == n, n
  end
  enc = function(v, out)
    local tv = type(v)
    if v == nil then out[#out + 1] = '\xC0'
    elseif tv == 'boolean' then out[#out + 1] = v and '\xC3' or '\xC2'
    elseif tv == 'number' then
      if math.type(v) == 'integer' then
        if v >= 0 and v < 128 then out[#out + 1] = string.char(v)
        elseif v < 0 and v >= -32 then out[#out + 1] = spack('i1', v)
        elseif v >= -2147483648 and v <= 2147483647 then out[#out + 1] = '\xD2' .. spack('>i4', v)
        else out[#out + 1] = '\xD3' .. spack('>i8', v) end
      else out[#out + 1] = '\xCB' .. spack('>d', v) end
    elseif tv == 'string' then
      local n = #v
      if n < 32 then out[#out + 1] = string.char(0xA0 | n)
      elseif n < 256 then out[#out + 1] = '\xD9' .. spack('B', n)
      elseif n < 65536 then out[#out + 1] = '\xDA' .. spack('>I2', n)
      else out[#out + 1] = '\xDB' .. spack('>I4', n) end
      out[#out + 1] = v
    elseif tv == 'table' then
      local arr, n = isArray(v)
      if arr and n > 0 then
        if n < 16 then out[#out + 1] = string.char(0x90 | n)
        elseif n < 65536 then out[#out + 1] = '\xDC' .. spack('>I2', n)
        else out[#out + 1] = '\xDD' .. spack('>I4', n) end
        for i = 1, n do enc(v[i], out) end
      else
        local c = 0
        for _ in pairs(v) do c = c + 1 end
        if c < 16 then out[#out + 1] = string.char(0x80 | c)
        elseif c < 65536 then out[#out + 1] = '\xDE' .. spack('>I2', c)
        else out[#out + 1] = '\xDF' .. spack('>I4', c) end
        for k, x in pairs(v) do enc(k, out) enc(x, out) end
      end
    else out[#out + 1] = '\xC0' end -- funções e afins: nil
  end
  local dec
  dec = function(s, i)
    local b = s:byte(i)
    if not b then error('msgpack: dados cortados') end
    if b < 0x80 then return b, i + 1 end
    if b >= 0xE0 then return b - 256, i + 1 end
    if b >= 0xA0 and b <= 0xBF then local n = b & 0x1F return s:sub(i + 1, i + n), i + 1 + n end
    if b >= 0x90 and b <= 0x9F then
      local t, j = {}, i + 1
      for k = 1, b & 0x0F do t[k], j = dec(s, j) end
      return t, j
    end
    if b >= 0x80 and b <= 0x8F then
      local t, j = {}, i + 1
      for _ = 1, b & 0x0F do local k, x k, j = dec(s, j) x, j = dec(s, j) if k ~= nil then t[k] = x end end
      return t, j
    end
    if b == 0xC0 then return nil, i + 1 end
    if b == 0xC2 then return false, i + 1 end
    if b == 0xC3 then return true, i + 1 end
    local fmt = ({ [0xCC] = 'B', [0xCD] = '>I2', [0xCE] = '>I4', [0xCF] = '>i8', [0xD0] = 'i1', [0xD1] = '>i2', [0xD2] = '>i4', [0xD3] = '>i8', [0xCA] = '>f', [0xCB] = '>d' })[b]
    if fmt then local v, j = sunpack(fmt, s, i + 1) return v, j end
    local lenfmt = ({ [0xD9] = 'B', [0xDA] = '>I2', [0xDB] = '>I4', [0xC4] = 'B', [0xC5] = '>I2', [0xC6] = '>I4' })[b]
    if lenfmt then local n, j = sunpack(lenfmt, s, i + 1) return s:sub(j, j + n - 1), j + n end
    if b == 0xDC or b == 0xDD then
      local n, j = sunpack(b == 0xDC and '>I2' or '>I4', s, i + 1)
      local t = {}
      for k = 1, n do t[k], j = dec(s, j) end
      return t, j
    end
    if b == 0xDE or b == 0xDF then
      local n, j = sunpack(b == 0xDE and '>I2' or '>I4', s, i + 1)
      local t = {}
      for _ = 1, n do local k, x k, j = dec(s, j) x, j = dec(s, j) if k ~= nil then t[k] = x end end
      return t, j
    end
    error(string.format('msgpack: tipo 0x%02X não suportado', b))
  end
  msgpack = {
    pack = function(...)
      local out = {}
      for i = 1, select('#', ...) do enc((select(i, ...)), out) end
      return table.concat(out)
    end,
    pack_args = function(...) local t = table.pack(...) t.n = nil local out = {} enc(t, out) return table.concat(out) end,
    unpack = function(s)
      if type(s) ~= 'string' or s == '' then return nil end
      local res, i = {}, 1
      local n = 0
      while i <= #s do n = n + 1 res[n], i = dec(s, i) end
      return table.unpack(res, 1, n)
    end,
    setoption = function() end,
    null = nil,
  }
  msgpack.encode, msgpack.decode = msgpack.pack, msgpack.unpack
end

json.null = json.null or setmetatable({}, { __tostring = function() return 'null' end })

if IsDuplicityVersion() and GetPlayers then
  GetPlayerFromIndex = GetPlayerFromIndex or function(i) return GetPlayers()[(tonumber(i) or 0) + 1] end
  DoesPlayerExist = DoesPlayerExist or function(id)
    id = tostring(id)
    for _, p in ipairs(GetPlayers()) do if tostring(p) == id then return true end end
    return false
  end
end

GetGameName = GetGameName or function() return IsDuplicityVersion() and 'fxserver' or 'fivem' end
)LUA"
