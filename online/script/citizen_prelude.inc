R"LUA(
-- CfxLua (o Lua do FiveM) -> Lua 5.4: hash com crase, +=  -=  *=  /= ..., ?. e ?[, !=, /* */.
-- Feito do zero para o multiSIX. Só mexe fora de textos e comentários.
do
  local byte, sub, find = string.byte, string.sub, string.find
  local KW = {}
  for w in ('and break do else elseif end false for function goto if in local nil not or repeat return then true until while'):gmatch('%S+') do KW[w] = true end
  local OPEN_BLOCK = { ['function'] = true, ['if'] = true, ['do'] = true }
  local BIN = {}
  for w in ('+ - * / // % ^ .. == ~= < <= > >= & | ~ << >> and or'):gmatch('%S+') do BIN[w] = true end
  local function hash(s)
    s = s:lower()
    local h = 0
    for i = 1, #s do
      h = (h + byte(s, i)) & 0xFFFFFFFF
      h = (h + (h << 10)) & 0xFFFFFFFF
      h = h ~ (h >> 6)
    end
    h = (h + (h << 3)) & 0xFFFFFFFF
    h = h ~ (h >> 11)
    h = (h + (h << 15)) & 0xFFFFFFFF
    if h >= 0x80000000 then h = h - 0x100000000 end
    return h
  end

  -- tokens: { k = 'name'|'kw'|'num'|'str'|'op'|'bt'|'ccom', s = texto, a = início, b = fim }
  local function lex(src)
    local t, i, n = {}, 1, #src
    local function longBracket(p) -- p em '[' ; devolve fim ou nil
      local eq = src:match('^%[(=*)%[', p)
      if not eq then return nil end
      local _, e = find(src, ']' .. eq .. ']', p + 2 + #eq, true)
      return e or n
    end
    while i <= n do
      local c = sub(src, i, i)
      if c:match('%s') then
        i = i + 1
      elseif sub(src, i, i + 1) == '--' then
        local e = (sub(src, i + 2, i + 2) == '[') and longBracket(i + 2)
        if e then i = e + 1 else local _, f = find(src, '\n', i, true) i = (f or n) + 1 end
      elseif sub(src, i, i + 1) == '/*' then
        local _, e = find(src, '*/', i + 2, true)
        e = e or n
        t[#t + 1] = { k = 'ccom', s = sub(src, i, e), a = i, b = e }
        i = e + 1
      elseif c == '"' or c == "'" then
        local j = i + 1
        while j <= n do
          local d = sub(src, j, j)
          if d == '\\' then j = j + 2
          elseif d == c or d == '\n' then break
          else j = j + 1 end
        end
        t[#t + 1] = { k = 'str', a = i, b = j }
        i = j + 1
      elseif c == '[' and src:match('^%[=*%[', i) then
        local e = longBracket(i)
        t[#t + 1] = { k = 'str', a = i, b = e }
        i = e + 1
      elseif c == '`' then
        local _, e = find(src, '`', i + 1, true)
        e = e or n
        t[#t + 1] = { k = 'bt', s = sub(src, i + 1, e - 1), a = i, b = e }
        i = e + 1
      elseif c:match('[%a_]') then
        local s, e = find(src, '^[%w_]+', i)
        local w = sub(src, s, e)
        t[#t + 1] = { k = KW[w] and 'kw' or 'name', s = w, a = s, b = e }
        i = e + 1
      elseif c:match('%d') or (c == '.' and sub(src, i + 1, i + 1):match('%d')) then
        local s, e = find(src, '^0[xX][%x%.]+[pP]?[%+%-]?%x*', i)
        if not s then s, e = find(src, '^[%d%.]+[eE][%+%-]?%d+', i) end
        if not s then s, e = find(src, '^[%d%.]+', i) end
        t[#t + 1] = { k = 'num', a = s, b = e }
        i = e + 1
      else
        local three, two = sub(src, i, i + 2), sub(src, i, i + 1)
        local op
        if three == '...' or three == '..=' or three == '//=' or three == '<<=' or three == '>>=' then op = three
        elseif two == '==' or two == '~=' or two == '<=' or two == '>=' or two == '//' or two == '..' or two == '::' or two == '<<' or two == '>>'
          or two == '+=' or two == '-=' or two == '*=' or two == '/=' or two == '%=' or two == '^=' or two == '&=' or two == '|=' or two == '!='
          or two == '?.' or two == '?[' then op = two
        else op = c end
        if op == '?[' then op = '?' end -- o '[' vira token próprio
        t[#t + 1] = { k = 'op', s = op, a = i, b = i + #op - 1 }
        i = i + #op
      end
    end
    return t
  end

  local COMPOUND = { ['+='] = '+', ['-='] = '-', ['*='] = '*', ['/='] = '/', ['%='] = '%', ['^='] = '^', ['..='] = '..',
    ['//='] = '//', ['&='] = '&', ['|='] = '|', ['<<='] = '<<', ['>>='] = '>>' }

  local function match(t, i, open, close, dir) -- índice do par
    local d = 0
    while t[i] do
      local s = t[i].k == 'op' and t[i].s
      if s == open then d = d + 1 elseif s == close then d = d - 1 if d == 0 then return i end end
      i = i + dir
    end
    return nil
  end

  -- começo da expressão-sufixo que termina no token j (a.b[c](d):e ...)
  local function prefixStart(t, j)
    while j >= 1 do
      local tk = t[j]
      local start
      if tk.k == 'name' or tk.k == 'str' then start = j
      elseif tk.k == 'op' and tk.s == ']' then start = match(t, j, ']', '[', -1)
      elseif tk.k == 'op' and tk.s == ')' then start = match(t, j, ')', '(', -1)
      elseif tk.k == 'op' and tk.s == '}' then start = match(t, j, '}', '{', -1)
      else return j + 1 end
      if not start then return j + 1 end
      local p = t[start - 1]
      if p and p.k == 'op' and (p.s == '.' or p.s == ':' or p.s == '?.' or p.s == '?') then j = start - 2
      elseif p and tk.s ~= nil and (tk.s == ']' or tk.s == ')' or tk.s == '}') and (p.k == 'name' or (p.k == 'op' and (p.s == ']' or p.s == ')' or p.s == '?'))) then
        j = start - 1 -- a[b] / f(x) / a?[b]: continua para trás
        if p.k == 'op' and p.s == '?' then j = start - 2 end
      else return start end
    end
    return 1
  end

  -- fim (índice do último token) da expressão que começa em i
  local function exprEnd(t, i)
    local expect, last = true, i - 1
    while t[i] do
      local tk = t[i]
      local s = tk.s
      if expect then
        if tk.k == 'name' or tk.k == 'num' or tk.k == 'str' or tk.k == 'bt' or (tk.k == 'kw' and (s == 'nil' or s == 'true' or s == 'false')) or (tk.k == 'op' and s == '...') then
          expect = false last = i
        elseif tk.k == 'kw' and s == 'not' or (tk.k == 'op' and (s == '-' or s == '#' or s == '~')) then
          -- unário: continua esperando operando
        elseif tk.k == 'kw' and s == 'function' then
          local d, j = 0, i
          while t[j] do
            if t[j].k == 'kw' and OPEN_BLOCK[t[j].s] then d = d + 1 elseif t[j].k == 'kw' and t[j].s == 'end' then d = d - 1 if d == 0 then break end end
            j = j + 1
          end
          i = j expect = false last = j
        elseif tk.k == 'op' and (s == '(' or s == '{') then
          local e = match(t, i, s, s == '(' and ')' or '}', 1) or #t
          i = e expect = false last = e
        else return last end
      else
        if (tk.k == 'op' or tk.k == 'kw') and BIN[s] then expect = true
        elseif tk.k == 'op' and (s == '.' or s == ':' or s == '?.') then
          i = i + 1 last = i
        elseif tk.k == 'op' and (s == '[' or s == '(' or s == '{') then
          local close = s == '[' and ']' or s == '(' and ')' or '}'
          local e = match(t, i, s, close, 1) or #t
          i = e last = e
        elseif tk.k == 'op' and s == '?' then -- ?[
        elseif tk.k == 'str' then last = i
        else return last end
      end
      i = i + 1
    end
    return last
  end

  function __sixm_cfx(src)
    if type(src) ~= 'string' then return src end
    if not (find(src, '`', 1, true) or find(src, '[%+%-%*/%%%^&|!%.<>]=') or find(src, '?.', 1, true) or find(src, '?[', 1, true) or find(src, '/*', 1, true)) then return src end
    local t = lex(src)
    local edits = {} -- { pos, fim, texto } (fim < pos = inserção)
    local function rep(a, b, s) edits[#edits + 1] = { a, b, s } end
    for i, tk in ipairs(t) do
      if tk.k == 'bt' then rep(tk.a, tk.b, tostring(hash(tk.s)))
      elseif tk.k == 'ccom' then
        local body = sub(src, tk.a + 2, tk.b - 2)
        local eq = '='
        while find(body, ']' .. eq .. ']', 1, true) do eq = eq .. '=' end
        rep(tk.a, tk.b, '--[' .. eq .. '[' .. body .. ']' .. eq .. ']')
      elseif tk.k == 'op' and tk.s == '!=' then rep(tk.a, tk.b, '~=')
      elseif tk.k == 'op' and (tk.s == '?.' or tk.s == '?') then
        local st = prefixStart(t, i - 1)
        if t[st] then
          rep(t[st].a, t[st].a - 1, '(')
          rep(tk.a, tk.b, tk.s == '?.' and ' or __sixm_nilt).' or ' or __sixm_nilt)')
        end
      elseif tk.k == 'op' and COMPOUND[tk.s] then
        local st = prefixStart(t, i - 1)
        local e = exprEnd(t, i + 1)
        if t[st] and e >= i + 1 then
          local lhs = sub(src, t[st].a, t[i - 1].b)
          rep(tk.a, tk.b, '= ' .. lhs .. ' ' .. COMPOUND[tk.s] .. ' (')
          rep(t[e].b + 1, t[e].b, ')')
        end
      end
    end
    if #edits == 0 then return src end
    table.sort(edits, function(x, y) if x[1] ~= y[1] then return x[1] < y[1] end return (x[2] < x[1] and 0 or 1) < (y[2] < y[1] and 0 or 1) end)
    local out, pos = {}, 1
    for _, e in ipairs(edits) do
      if e[1] >= pos then
        out[#out + 1] = sub(src, pos, e[1] - 1)
        out[#out + 1] = e[3]
        pos = math.max(pos, e[2] + 1, e[1])
      end
    end
    out[#out + 1] = sub(src, pos)
    return table.concat(out)
  end
  __sixm_nilt = setmetatable({}, { __index = function() return nil end, __newindex = function() end })
end

-- load() também entende CfxLua (ox_lib/esx_lib carregam módulos com LoadResourceFile + load)
do
  local rawload = load
  load = function(chunk, name, mode, env)
    if type(chunk) == 'string' then chunk = __sixm_cfx(chunk) end
    if env == nil then return rawload(chunk, name, mode) end
    return rawload(chunk, name, mode, env)
  end
end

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

-- extras de texto do CfxLua (ox_lib usa string.strsplit)
string.strsplit = string.strsplit or function(delim, str, pieces)
  local out, from = {}, 1
  while true do
    if pieces and #out + 1 >= pieces then out[#out + 1] = str:sub(from) break end
    local a, b = str:find(delim, from, true)
    if not a then out[#out + 1] = str:sub(from) break end
    out[#out + 1] = str:sub(from, a - 1)
    from = b + 1
  end
  return table.unpack(out)
end
string.strjoin = string.strjoin or function(delim, ...) return table.concat({ ... }, delim) end
string.strtrim = string.strtrim or function(s, chars)
  if chars then local c = '[' .. chars:gsub('%p', '%%%0') .. ']' return (s:gsub('^' .. c .. '+', ''):gsub(c .. '+$', '')) end
  return (s:gsub('^%s+', ''):gsub('%s+$', ''))
end
strsplit, strjoin, strtrim = string.strsplit, string.strjoin, string.strtrim

-- io.popen só para listar uma pasta de recurso (ls "pasta/" ou dir "pasta/" /b); o resto do io não existe
if IsDuplicityVersion() and __sixm_listdir and not io then
  local list = __sixm_listdir
  os.getenv = os.getenv or function() return nil end
  io = {
    popen = function(cmd)
      local path = type(cmd) == 'string' and (cmd:match('^ls "(.-)/?"') or cmd:match('^dir "(.-)/?"'))
      local names = path and list(path)
      if not names then return nil, 'io.popen: só "ls" ou "dir" de uma pasta de recurso' end
      local i = 0
      return { lines = function() return function() i = i + 1 return names[i] end end, close = function() return true end,
               read = function() return table.concat(names, '\n') end }
    end,
  }
end

-- extras de tabela do CfxLua
table.clone = table.clone or function(t) local o = {} for k, v in pairs(t) do o[k] = v end return setmetatable(o, getmetatable(t)) end
table.type = table.type or function(t)
  if type(t) ~= 'table' then return nil end
  if next(t) == nil then return 'empty' end
  local n, c = #t, 0
  for _ in pairs(t) do c = c + 1 end
  if c == n then return 'array' end
  if n == 0 then return 'hash' end
  return 'mixed'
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

-- CreateVehicleServerSetter(modelo, tipo, x, y, z, heading) do FiveM -> CreateVehicle do multiSIX
if IsDuplicityVersion() and CreateVehicle and not CreateVehicleServerSetter then
  CreateVehicleServerSetter = function(model, _, x, y, z, h)
    if type(x) == 'table' then x, y, z, h = x.x, x.y, x.z, x.w or y end
    return CreateVehicle(model, x, y, z, h or 0.0, true, true)
  end
end

-- v189: carros do servidor vindos do FiveM.
-- 1) CreateVehicle(joaat('sultan'), ...): o cliente só recebe o nome do modelo; joaat/GetHashKey do servidor lembram o
--    nome e o CreateVehicle manda o nome no lugar do número (o cliente troca nomes do GTA V pelo carro do GTA VI).
-- 2) TaskWarpPedIntoVehicle/SetPedIntoVehicle(ped, carro, assento): o servidor não mexe no jogo; manda '__sixm:sentar'
--    ao jogador e o cliente (carro.rs) senta quando o carro do servidor existir no jogo dele.
if IsDuplicityVersion() and CreateVehicle then
  local nomes, n = {}, 0
  local function lembrar(s, h)
    if type(s) == 'string' and n < 4096 and math.type(h) == 'integer' and not nomes[h] then nomes[h] = s n = n + 1 end
    return h
  end
  local gh, jo = GetHashKey, joaat
  if gh then GetHashKey = function(s) return lembrar(s, gh(s)) end end
  if jo then joaat = function(s) return lembrar(s, jo(s)) end end
  local cv = CreateVehicle
  CreateVehicle = function(model, ...)
    local h = math.tointeger(model)
    if h and nomes[h] then model = nomes[h] end
    return cv(model, ...)
  end
end
if IsDuplicityVersion() and TriggerClientEvent then
  local function sentar(ped, veh, seat)
    ped, veh = math.tointeger(tonumber(ped)), math.tointeger(tonumber(veh))
    if ped and ped > 0 and ped < 1024 and veh and veh >= 1024 then
      TriggerClientEvent('__sixm:sentar', ped, veh, math.tointeger(tonumber(seat) or -1) or -1)
    end
  end
  TaskWarpPedIntoVehicle = TaskWarpPedIntoVehicle or sentar
  SetPedIntoVehicle = SetPedIntoVehicle or sentar
end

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
