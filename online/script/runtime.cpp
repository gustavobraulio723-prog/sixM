#include "runtime.h"

#include "lauxlib.h"
#include "lua.h"
#include "lualib.h"

#include <cmath>
#include <cstdlib>
#include <cstring>

namespace lvscript {

static constexpr uint64_t kMaxInstructions = 200'000'000; // por execução (antes de um Wait)

// ------------------------------------------------------------------ prelúdio Lua (igual ao FiveM onde dá)

static const char* kPrelude = R"LUA(
local vmt = {}
vmt.__index = vmt
function vector3(x, y, z)
  if type(x) == 'table' then x, y, z = x.x, x.y, x.z end
  return setmetatable({ x = (tonumber(x) or 0) + 0.0, y = (tonumber(y) or 0) + 0.0, z = (tonumber(z) or 0) + 0.0 }, vmt)
end
vec3 = vector3
vmt.__add = function(a, b) return vector3(a.x + b.x, a.y + b.y, a.z + b.z) end
vmt.__sub = function(a, b) return vector3(a.x - b.x, a.y - b.y, a.z - b.z) end
vmt.__unm = function(a) return vector3(-a.x, -a.y, -a.z) end
vmt.__mul = function(a, b)
  if type(a) == 'number' then a, b = b, a end
  if type(b) == 'number' then return vector3(a.x * b, a.y * b, a.z * b) end
  return vector3(a.x * b.x, a.y * b.y, a.z * b.z)
end
vmt.__len = function(a) return math.sqrt(a.x * a.x + a.y * a.y + a.z * a.z) end -- #(a - b) = distância
vmt.__eq = function(a, b) return a.x == b.x and a.y == b.y and a.z == b.z end
vmt.__tostring = function(a) return string.format('vector3(%.2f, %.2f, %.2f)', a.x, a.y, a.z) end

local rawload = load
load = function(chunk, name, mode, env) -- sem bytecode; sem env = o ambiente global (passar nil explícito deixaria _ENV nil)
  if env == nil then return rawload(chunk, name, 't') end
  return rawload(chunk, name, 't', env)
end

-- exports estilo FiveM:
--   exports('Nome', fn)  ou  exports.Nome = fn        (publica neste recurso)
--   exports.outro:Nome(a, b)  ou  exports['outro'].Nome(a, b)   (chama em outro recurso)
do
  local reg, call = _LV_RegisterExport, _LV_CallExport
  _LV_RegisterExport, _LV_CallExport = nil, nil
  local cache = {}
  exports = setmetatable({}, {
    __call = function(_, name, fn) reg(name, fn) end,
    __newindex = function(_, name, fn) reg(name, fn) end,
    __index = function(_, res)
      if type(res) ~= 'string' then return nil end
      local p = cache[res]
      if p then return p end
      p = setmetatable({}, { __index = function(t, fname)
        return function(self, ...)
          -- exports.res:fn(a) e, como no FiveM, exports.res.fn(nil, a) (ox_lib/esx_lib chamam assim): o 1º valor é descartado
          if self == t or self == nil then return call(res, fname, ...) end
          return call(res, fname, self, ...)
        end
      end })
      cache[res] = p
      return p
    end,
  })
end

Citizen = { CreateThread = CreateThread, Wait = Wait, SetTimeout = SetTimeout, Trace = print }
)LUA";

static const char* kCitizenPrelude =
#include "citizen_prelude.inc"
    ;

// ------------------------------------------------------------------ memória e instruções

void* Runtime::alloc(void* ud, void* ptr, size_t osize, size_t nsize) {
    auto* r = (Runtime*)ud;
    size_t old = ptr ? osize : 0;
    if (nsize == 0) {
        r->used_ -= old;
        free(ptr);
        return nullptr;
    }
    if (r->used_ - old + nsize > r->limit_) return nullptr; // Lua transforma em "not enough memory"
    void* p = realloc(ptr, nsize);
    if (p) r->used_ = r->used_ - old + nsize;
    return p;
}

void Runtime::hook(lua_State* L, lua_Debug*) {
    Runtime* r = from(L);
    r->instr_ += 10000;
    if (r->instr_ > kMaxInstructions) {
        r->instr_ = 0;
        luaL_error(L, "o script rodou tempo demais sem pausar (loop infinito? use Wait dentro de loops) e foi interrompido");
    }
}

Runtime* Runtime::from(lua_State* L) {
    void* ud = nullptr;
    lua_getallocf(L, &ud);
    return (Runtime*)ud;
}

// ------------------------------------------------------------------ natives básicos

static int l_print(lua_State* L) {
    std::string out;
    int n = lua_gettop(L);
    for (int i = 1; i <= n; i++) {
        if (i > 1) out += "\t";
        out += luaL_tolstring(L, i, nullptr);
        lua_pop(L, 1);
    }
    Runtime::from(L)->log(out);
    return 0;
}

static int l_wait(lua_State* L) {
    lua_Integer ms = luaL_optinteger(L, 1, 0);
    if (!lua_isyieldable(L)) return luaL_error(L, "Wait só funciona dentro de Citizen.CreateThread, eventos, comandos ou SetTimeout");
    lua_pushinteger(L, ms < 0 ? 0 : ms);
    return lua_yield(L, 1);
}

static int l_createThread(lua_State* L) {
    luaL_checktype(L, 1, LUA_TFUNCTION);
    lua_pushvalue(L, 1);
    int ref = luaL_ref(L, LUA_REGISTRYINDEX);
    Runtime* r = Runtime::from(L);
    r->callRef(ref, json::array(), -1, "Citizen.CreateThread", L);
    luaL_unref(L, LUA_REGISTRYINDEX, ref);
    return 0;
}

struct TimeoutAccess; // acesso aos SetTimeouts via callRef + tasks (abaixo)

static int l_getGameTimer(lua_State* L) {
    lua_pushinteger(L, Runtime::from(L)->nowMs);
    return 1;
}

static int l_currentResource(lua_State* L) {
    lua_pushstring(L, Runtime::from(L)->resource().c_str());
    return 1;
}

static int l_addEventHandler(lua_State* L) {
    const char* name = luaL_checkstring(L, 1);
    luaL_checktype(L, 2, LUA_TFUNCTION);
    lua_pushvalue(L, 2);
    int ref = luaL_ref(L, LUA_REGISTRYINDEX);
    lua_pushinteger(L, Runtime::from(L)->addHandler(name, ref));
    return 1;
}

static int l_registerNetEvent(lua_State* L) {
    const char* name = luaL_checkstring(L, 1);
    Runtime* r = Runtime::from(L);
    r->addNetEvent(name);
    if (lua_isfunction(L, 2)) {
        lua_pushvalue(L, 2);
        lua_pushinteger(L, r->addHandler(name, luaL_ref(L, LUA_REGISTRYINDEX)));
        return 1;
    }
    return 0;
}

static int l_removeEventHandler(lua_State* L) {
    Runtime::from(L)->removeHandler((int)luaL_checkinteger(L, 1));
    return 0;
}

static thread_local std::vector<std::string> gInvokers; // GetInvokingResource(): quem chamou o export/função/evento local

struct InvokerScope {
    explicit InvokerScope(const std::string& r) { gInvokers.push_back(r); }
    ~InvokerScope() { gInvokers.pop_back(); }
};

static int l_getInvokingResource(lua_State* L) {
    const std::string& me = Runtime::from(L)->resource();
    for (auto it = gInvokers.rbegin(); it != gInvokers.rend(); ++it)
        if (*it != me) return lua_pushlstring(L, it->data(), it->size()), 1;
    lua_pushnil(L);
    return 1;
}

static int l_triggerEvent(lua_State* L) {
    const char* name = luaL_checkstring(L, 1);
    Runtime* r = Runtime::from(L);
    json args = r->argsToJson(L, 2, true); // evento local: callbacks (ESX antigo: TriggerEvent('esx:getSharedObject', cb)) passam
    InvokerScope inv(r->resource());
    if (r->onTriggerLocal) r->onTriggerLocal(name, args);
    else r->dispatch(name, args, 0);
    return 0;
}

static int l_cancelEvent(lua_State* L) {
    Runtime::from(L)->cancelled = true;
    return 0;
}

static int l_wasCanceled(lua_State* L) {
    lua_pushboolean(L, Runtime::from(L)->cancelled);
    return 1;
}

static int l_jsonEncode(lua_State* L) {
    json j = Runtime::from(L)->toJson(L, 1);
    lua_pushstring(L, j.dump().c_str());
    return 1;
}

static int l_jsonDecode(lua_State* L) {
    json j = json::parse(luaL_checkstring(L, 1), nullptr, false);
    if (j.is_discarded()) {
        lua_pushnil(L);
        lua_pushstring(L, "JSON inválido");
        return 2;
    }
    Runtime::from(L)->pushJson(L, j);
    return 1;
}

// ------------------------------------------------------------------ exports

static thread_local int gExportDepth = 0; // exports chamando exports (A -> B -> A ...)

static int l_registerExport(lua_State* L) {
    const char* name = luaL_checkstring(L, 1);
    luaL_checktype(L, 2, LUA_TFUNCTION);
    lua_pushvalue(L, 2);
    Runtime::from(L)->setExport(name, luaL_ref(L, LUA_REGISTRYINDEX));
    return 0;
}

static int l_callExport(lua_State* L) {
    Runtime* r = Runtime::from(L);
    int nret = 0;
    {
        std::string res = luaL_checkstring(L, 1), name = luaL_checkstring(L, 2), err;
        json args = r->argsToJson(L, 3, true), out;
        bool ok = false;
        if (!r->onCallExport) err = "exports não disponíveis aqui";
        else {
            InvokerScope inv(r->resource());
            ok = r->onCallExport(res, name, args, out, err);
        }
        if (!ok) {
            lua_pushstring(L, ("exports['" + res + "']." + name + ": " + err).c_str());
        } else {
            lua_settop(L, 0);
            if (out.is_array())
                for (auto& v : out) {
                    luaL_checkstack(L, 4, "exports");
                    r->pushJson(L, v);
                    nret++;
                }
            return nret;
        }
    } // strings destruídas antes do lua_error
    return lua_error(L);
}

void Runtime::setExport(const std::string& name, int ref) {
    if (auto it = exports_.find(name); it != exports_.end()) luaL_unref(L_, LUA_REGISTRYINDEX, it->second);
    exports_[name] = ref;
}

std::vector<std::string> Runtime::exportNames() const {
    std::vector<std::string> v;
    for (auto& [k, _] : exports_) v.push_back(k);
    return v;
}

bool Runtime::exportGlobal(const std::string& name) {
    if (exports_.count(name)) return true;
    lua_getglobal(L_, name.c_str());
    if (!lua_isfunction(L_, -1)) {
        lua_pop(L_, 1);
        return false;
    }
    exports_[name] = luaL_ref(L_, LUA_REGISTRYINDEX);
    return true;
}

bool Runtime::callExport(const std::string& name, const json& args, json& out, std::string& err) {
    auto it = exports_.find(name);
    if (it == exports_.end()) {
        err = "o recurso " + resource_ + " não tem o export '" + name + "'";
        return false;
    }
    return pcallRef(it->second, args, out, err, "export '" + name + "'");
}

// roda uma função guardada numa pilha própria (não mexe no que o recurso estiver fazendo), sem Wait
bool Runtime::pcallRef(int luaRef, const json& args, json& out, std::string& err, const std::string& what) {
    if (gExportDepth >= 16) {
        err = "exports encadeados demais (um chama o outro sem parar?)";
        return false;
    }
    lua_State* th = lua_newthread(L_);
    int tref = luaL_ref(L_, LUA_REGISTRYINDEX);
    lua_rawgeti(th, LUA_REGISTRYINDEX, luaRef);
    int n = 0;
    if (args.is_array())
        for (auto& a : args) {
            if (!lua_checkstack(th, 4)) break;
            pushJson(th, a);
            n++;
        }
    uint64_t saved = instr_;
    instr_ = 0;
    gExportDepth++;
    int st = lua_pcall(th, n, LUA_MULTRET, 0);
    gExportDepth--;
    instr_ = saved;
    bool ok = st == LUA_OK;
    if (ok) {
        out = json::array();
        int old = jsonMode_;
        jsonMode_ = 3;
        for (int i = 1, top = lua_gettop(th); i <= top; i++) out.push_back(toJson(th, i));
        jsonMode_ = old;
    } else {
        const char* m = lua_tostring(th, -1);
        err = m ? m : "erro desconhecido";
        log("erro no " + what + ": " + err);
    }
    lua_settop(th, 0);
    luaL_unref(L_, LUA_REGISTRYINDEX, tref);
    return ok;
}

// ------------------------------------------------------------------ referências de função

static uint64_t gNextGen = 1;

int Runtime::funcRefId(lua_State* L, int idx) {
    idx = lua_absindex(L, idx);
    lua_rawgeti(L, LUA_REGISTRYINDEX, fnIdsRef_);
    lua_pushvalue(L, idx);
    lua_rawget(L, -2);
    int id = lua_isinteger(L, -1) ? (int)lua_tointeger(L, -1) : 0;
    lua_pop(L, 1);
    if (id && fnRefs_.count(id)) {
        lua_pop(L, 1);
        fnRefs_[id].madeAt = nowMs;
        return id;
    }
    id = nextFnId_++;
    lua_pushvalue(L, idx);
    lua_pushinteger(L, id);
    lua_rawset(L, -3);
    lua_pop(L, 1);
    lua_pushvalue(L, idx);
    fnRefs_[id] = FnRef{luaL_ref(L, LUA_REGISTRYINDEX), 0, nowMs};
    return id;
}

void Runtime::retainFuncRef(int id) {
    if (auto it = fnRefs_.find(id); it != fnRefs_.end()) it->second.count++;
}

void Runtime::releaseFuncRef(int id) {
    auto it = fnRefs_.find(id);
    if (it == fnRefs_.end()) return;
    if (--it->second.count > 0) return;
    luaL_unref(L_, LUA_REGISTRYINDEX, it->second.luaRef);
    fnRefs_.erase(it);
}

bool Runtime::callFuncRef(int id, const json& args, json& out, std::string& err) {
    auto it = fnRefs_.find(id);
    if (it == fnRefs_.end()) {
        err = "a função de " + resource_ + " não existe mais";
        return false;
    }
    return pcallRef(it->second.luaRef, args, out, err, "função passada por " + resource_);
}

static bool splitRef(const std::string& ref, std::string& res, uint64_t& gen, int& id) {
    size_t b = ref.rfind(':');
    if (b == std::string::npos || b == 0) return false;
    size_t a = ref.rfind(':', b - 1);
    if (a == std::string::npos || a == 0) return false;
    res = ref.substr(0, a);
    char* e = nullptr;
    gen = std::strtoull(ref.c_str() + a + 1, &e, 10);
    if (e != ref.c_str() + b) return false;
    long v = std::strtol(ref.c_str() + b + 1, &e, 10);
    if (*e || v <= 0) return false;
    id = (int)v;
    return true;
}

// upvalues: 1 = texto da referência, 2 = tabela-guarda (o __gc dela solta a referência no dono)
int refStub(lua_State* L) {
    Runtime* r = Runtime::from(L);
    std::string res, err;
    uint64_t gen = 0;
    int id = 0;
    json out;
    bool ok = false;
    {
        std::string ref = lua_tostring(L, lua_upvalueindex(1));
        if (!splitRef(ref, res, gen, id)) err = "referência inválida";
        else {
            Runtime* o = r->findRuntime ? r->findRuntime(res) : nullptr;
            if (!o || o->generation() != gen) err = "o recurso " + res + " parou ou reiniciou";
            else {
                json args = r->argsToJson(L, 1, true);
                InvokerScope inv(r->resource());
                ok = o->callFuncRef(id, args, out, err);
            }
        }
        if (ok) {
            lua_settop(L, 0);
            int n = 0;
            if (out.is_array())
                for (auto& v : out) {
                    luaL_checkstack(L, 4, "retorno");
                    r->pushJson(L, v);
                    n++;
                }
            return n;
        }
        lua_pushstring(L, ("função de " + res + ": " + err).c_str());
    }
    return lua_error(L);
}

int refRelease(lua_State* L) {
    Runtime* r = Runtime::from(L);
    if (!r->findRuntime) return 0; // este estado está fechando
    lua_getfield(L, 1, "r");
    std::string ref = lua_tostring(L, -1) ? lua_tostring(L, -1) : "";
    lua_pop(L, 1);
    std::string res;
    uint64_t gen = 0;
    int id = 0;
    if (!splitRef(ref, res, gen, id)) return 0;
    Runtime* o = r->findRuntime(res);
    if (o && o != r && o->generation() == gen) o->releaseFuncRef(id);
    return 0;
}

void Runtime::pushFuncRef(lua_State* L, const std::string& ref) {
    std::string res;
    uint64_t gen = 0;
    int id = 0;
    if (!splitRef(ref, res, gen, id)) return lua_pushnil(L);
    if (res == resource_ && gen == gen_) { // voltou para o dono: a própria função
        auto it = fnRefs_.find(id);
        if (it == fnRefs_.end()) return lua_pushnil(L);
        lua_rawgeti(L, LUA_REGISTRYINDEX, it->second.luaRef);
        return;
    }
    Runtime* o = findRuntime ? findRuntime(res) : nullptr;
    if (o && o->generation() == gen) o->retainFuncRef(id);
    else o = nullptr;
    lua_pushlstring(L, ref.data(), ref.size());
    lua_createtable(L, 0, 1); // guarda
    lua_pushlstring(L, ref.data(), ref.size());
    lua_setfield(L, -2, "r");
    if (o) {
        lua_createtable(L, 0, 1);
        lua_pushcfunction(L, refRelease);
        lua_setfield(L, -2, "__gc");
        lua_setmetatable(L, -2);
    }
    lua_pushcclosure(L, refStub, 2);
}

// ------------------------------------------------------------------ Runtime

Runtime::Runtime(std::string resource, LogFn log, size_t memLimit) : resource_(std::move(resource)), log_(std::move(log)), limit_(memLimit), gen_(gNextGen++) {
    L_ = lua_newstate(alloc, this);
    lua_newtable(L_); // função -> id (chaves fracas)
    lua_createtable(L_, 0, 1);
    lua_pushstring(L_, "k");
    lua_setfield(L_, -2, "__mode");
    lua_setmetatable(L_, -2);
    fnIdsRef_ = luaL_ref(L_, LUA_REGISTRYINDEX);
    // bibliotecas seguras (sem io, package, debug; os só com relógio/data)
    static const luaL_Reg libs[] = {{LUA_GNAME, luaopen_base},       {LUA_COLIBNAME, luaopen_coroutine}, {LUA_TABLIBNAME, luaopen_table},
                                    {LUA_STRLIBNAME, luaopen_string}, {LUA_MATHLIBNAME, luaopen_math},    {LUA_UTF8LIBNAME, luaopen_utf8},
                                    {LUA_OSLIBNAME, luaopen_os}};
    for (auto& l : libs) {
        luaL_requiref(L_, l.name, l.func, 1);
        lua_pop(L_, 1);
    }
    // debug só com traceback e getinfo (as bases usam para mensagens de erro; nada que mexa em upvalues/registro)
    luaL_requiref(L_, LUA_DBLIBNAME, luaopen_debug, 0);
    lua_createtable(L_, 0, 2);
    lua_getfield(L_, -2, "traceback");
    lua_setfield(L_, -2, "traceback");
    lua_getfield(L_, -2, "getinfo");
    lua_setfield(L_, -2, "getinfo");
    lua_setglobal(L_, "debug");
    lua_pop(L_, 1);
    lua_getfield(L_, LUA_REGISTRYINDEX, LUA_LOADED_TABLE); // o original não fica acessível
    lua_pushnil(L_);
    lua_setfield(L_, -2, LUA_DBLIBNAME);
    lua_pop(L_, 1);
    lua_getglobal(L_, "os");
    for (const char* k : {"execute", "exit", "remove", "rename", "tmpname", "getenv", "setlocale"}) {
        lua_pushnil(L_);
        lua_setfield(L_, -2, k);
    }
    lua_pop(L_, 1);
    for (const char* k : {"dofile", "loadfile"}) {
        lua_pushnil(L_);
        lua_setglobal(L_, k);
    }
    lua_sethook(L_, hook, LUA_MASKCOUNT, 10000);

    reg("print", l_print);
    reg("Wait", l_wait);
    reg("CreateThread", l_createThread);
    reg("GetGameTimer", l_getGameTimer);
    reg("GetCurrentResourceName", l_currentResource);
    reg("AddEventHandler", l_addEventHandler);
    reg("RegisterNetEvent", l_registerNetEvent);
    reg("RegisterServerEvent", l_registerNetEvent);
    reg("RemoveEventHandler", l_removeEventHandler);
    reg("TriggerEvent", l_triggerEvent);
    reg("CancelEvent", l_cancelEvent);
    reg("WasEventCanceled", l_wasCanceled);
    reg("GetInvokingResource", l_getInvokingResource);
    reg("_LV_RegisterExport", l_registerExport);
    reg("_LV_CallExport", l_callExport);
    reg("SetTimeout", [](lua_State* L) -> int {
        lua_Integer ms = luaL_checkinteger(L, 1);
        luaL_checktype(L, 2, LUA_TFUNCTION);
        lua_pushvalue(L, 2);
        int ref = luaL_ref(L, LUA_REGISTRYINDEX);
        Runtime* r = Runtime::from(L);
        r->tasks_.push_back({r->nowMs + (ms < 0 ? 0 : ms), -2, ref});
        return 0;
    });
    lua_newtable(L_);
    lua_pushcfunction(L_, l_jsonEncode);
    lua_setfield(L_, -2, "encode");
    lua_pushcfunction(L_, l_jsonDecode);
    lua_setfield(L_, -2, "decode");
    lua_setglobal(L_, "json");
}

Runtime::~Runtime() {
    findRuntime = nullptr; // os __gc das funções-espelho não mexem em outros recursos durante o fechamento
    if (L_) lua_close(L_);
}

void Runtime::reg(const char* name, lua_CFunction f) {
    lua_pushcfunction(L_, f);
    lua_setglobal(L_, name);
}

void Runtime::finishSetup() {
    instr_ = 0;
    lua_pushboolean(L_, isServer);
    lua_pushcclosure(L_, [](lua_State* L) -> int { lua_pushvalue(L, lua_upvalueindex(1)); return 1; }, 1);
    lua_setglobal(L_, "IsDuplicityVersion");
    for (const char* code : {kPrelude, kCitizenPrelude})
        if (luaL_dostring(L_, code) != LUA_OK) {
            log(std::string("erro interno no prelúdio: ") + lua_tostring(L_, -1));
            lua_pop(L_, 1);
        }
}

void Runtime::log(const std::string& msg) {
    if (log_) log_("[" + resource_ + "] " + msg);
}

int Runtime::addHandler(const std::string& name, int ref) {
    int id = nextHandlerId_++;
    handlers_[name].push_back({id, ref});
    return id;
}

void Runtime::removeHandler(int id) {
    for (auto it = handlers_.begin(); it != handlers_.end(); ++it) {
        auto& v = it->second;
        for (size_t i = 0; i < v.size(); i++)
            if (v[i].first == id) {
                luaL_unref(L_, LUA_REGISTRYINDEX, v[i].second);
                v.erase(v.begin() + i);
                if (v.empty()) handlers_.erase(it);
                return;
            }
    }
}

bool Runtime::runChunk(const std::string& codeIn, const std::string& chunkName) {
    instr_ = 0;
    std::string code = codeIn;
    // CfxLua do FiveM (`hash`, +=, ?., /* */): o prelúdio converte para Lua 5.4 (mesmas linhas)
    if (code.find_first_of("`=?*") != std::string::npos) {
        lua_getglobal(L_, "__sixm_cfx");
        if (lua_isfunction(L_, -1)) {
            lua_pushlstring(L_, code.data(), code.size());
            if (lua_pcall(L_, 1, 1, 0) == LUA_OK && lua_isstring(L_, -1)) {
                size_t n = 0;
                const char* p = lua_tolstring(L_, -1, &n);
                code.assign(p, n);
            }
        }
        lua_settop(L_, 0);
    }
    if (luaL_loadbufferx(L_, code.data(), code.size(), ("@" + chunkName).c_str(), "t") != LUA_OK) {
        log(std::string("erro de sintaxe: ") + lua_tostring(L_, -1));
        lua_pop(L_, 1);
        return false;
    }
    int ref = luaL_ref(L_, LUA_REGISTRYINDEX);
    callRef(ref, json::array(), -1, chunkName);
    luaL_unref(L_, LUA_REGISTRYINDEX, ref);
    return true;
}

void Runtime::callRef(int ref, const json& args, int source, const std::string& what, lua_State* from) {
    spawn(ref, args, source, what, from);
}

void Runtime::spawn(int funcRef, const json& args, int source, const std::string& what, lua_State* from) {
    lua_State* cur = from ? from : L_;
    lua_State* co = lua_newthread(cur);
    int threadRef = luaL_ref(cur, LUA_REGISTRYINDEX); // mantém a corrotina viva enquanto espera
    lua_rawgeti(co, LUA_REGISTRYINDEX, funcRef);
    int n = 0;
    if (args.is_array())
        for (auto& a : args) {
            if (!lua_checkstack(co, 4)) break;
            pushJson(co, a);
            n++;
        }
    if (source >= 0) {
        lua_pushinteger(cur, source);
        lua_setglobal(cur, "source");
    }
    resume(co, threadRef, n, what, cur);
}

void Runtime::resume(lua_State* co, int threadRef, int nargs, const std::string& what, lua_State* from) {
    uint64_t savedInstr = instr_;
    instr_ = 0;
    int nres = 0;
    int st = lua_resume(co, from, nargs, &nres);
    if (from != L_) instr_ = savedInstr; // volta à contagem de quem chamou
    if (st == LUA_YIELD) {
        lua_Integer ms = nres > 0 ? lua_tointeger(co, -1) : 0;
        lua_pop(co, nres);
        tasks_.push_back({nowMs + ms, threadRef, -2});
        what_[co] = what;
        return;
    }
    if (st != LUA_OK) {
        const char* msg = lua_tostring(co, -1);
        luaL_traceback(from, co, msg ? msg : "erro desconhecido", 0);
        log("erro em " + what + ": " + lua_tostring(from, -1));
        lua_pop(from, 1);
    }
    what_.erase(co);
    luaL_unref(from, LUA_REGISTRYINDEX, threadRef);
}

void Runtime::tick(int64_t now) {
    nowMs = now;
    for (auto it = fnRefs_.begin(); it != fnRefs_.end();) { // referências que ninguém pegou em 60 s
        if (it->second.count <= 0 && now - it->second.madeAt > 60000) {
            luaL_unref(L_, LUA_REGISTRYINDEX, it->second.luaRef);
            it = fnRefs_.erase(it);
        } else ++it;
    }
    std::vector<Task> due, keep;
    for (auto& t : tasks_) (t.wakeAt <= now ? due : keep).push_back(t);
    tasks_.swap(keep);
    for (auto& t : due) {
        if (t.funcRef != -2) {
            spawn(t.funcRef, json::array(), -1, "SetTimeout");
            luaL_unref(L_, LUA_REGISTRYINDEX, t.funcRef);
        } else {
            lua_rawgeti(L_, LUA_REGISTRYINDEX, t.threadRef);
            lua_State* co = lua_tothread(L_, -1);
            lua_pop(L_, 1);
            std::string what = what_.count(co) ? what_[co] : "corrotina";
            resume(co, t.threadRef, 0, what, L_);
        }
    }
}

bool Runtime::dispatch(const std::string& name, const json& args, int source) {
    auto it = handlers_.find(name);
    if (it == handlers_.end()) return false;
    cancelled = false;
    auto copy = it->second; // um handler pode se remover
    for (auto& [id, ref] : copy) spawn(ref, args, source, "evento '" + name + "'");
    bool c = cancelled;
    cancelled = false;
    return c;
}

// ------------------------------------------------------------------ conversões Lua <-> JSON

json Runtime::toJson(lua_State* L, int idx, int depth) {
    idx = lua_absindex(L, idx);
    switch (lua_type(L, idx)) {
    case LUA_TNIL: return nullptr;
    case LUA_TBOOLEAN: return (bool)lua_toboolean(L, idx);
    case LUA_TNUMBER:
        if (lua_isinteger(L, idx)) return (int64_t)lua_tointeger(L, idx);
        {
            double d = lua_tonumber(L, idx);
            return std::isfinite(d) ? json(d) : json(nullptr);
        }
    case LUA_TSTRING: {
        size_t n;
        const char* s = lua_tolstring(L, idx, &n);
        return std::string(s, n);
    }
    case LUA_TTABLE: {
        if (depth > 32) return nullptr;
        // array se as chaves forem 1..n
        lua_Integer len = (lua_Integer)lua_rawlen(L, idx);
        size_t count = 0;
        bool onlySeq = true; // todas as chaves são inteiros 1..len (table.pack tem 'n' e buracos: não é lista)
        lua_pushnil(L);
        while (lua_next(L, idx)) {
            count++;
            if (!lua_isinteger(L, -2) || lua_tointeger(L, -2) < 1 || lua_tointeger(L, -2) > len) onlySeq = false;
            lua_pop(L, 1);
        }
        if (len > 0 && onlySeq && (size_t)len == count) {
            json arr = json::array();
            for (lua_Integer i = 1; i <= len; i++) {
                lua_rawgeti(L, idx, i);
                arr.push_back(toJson(L, -1, depth + 1));
                lua_pop(L, 1);
            }
            return arr;
        }
        json obj = json::object();
        json nk = json::array();
        lua_pushnil(L);
        while (lua_next(L, idx)) {
            std::string key;
            if (lua_type(L, -2) == LUA_TSTRING) key = lua_tostring(L, -2);
            else if (lua_type(L, -2) == LUA_TNUMBER) {
                if ((jsonMode_ & 1) && lua_isinteger(L, -2)) nk.push_back((int64_t)lua_tointeger(L, -2));
                lua_pushvalue(L, -2);
                key = lua_tostring(L, -1);
                lua_pop(L, 1);
            }
            if (!key.empty()) obj[key] = toJson(L, -1, depth + 1);
            lua_pop(L, 1);
        }
        if (!nk.empty()) obj["__lv_nk"] = std::move(nk);
        return obj;
    }
    case LUA_TFUNCTION:
        if ((jsonMode_ & 2) && lua_tocfunction(L, idx) == refStub && lua_getupvalue(L, idx, 1)) { // espelho: manda a referência original
            json r{{"__cfx_functionReference", lua_tostring(L, -1)}};
            lua_pop(L, 1);
            return r;
        }
        if (jsonMode_ & 2) return json{{"__cfx_functionReference", resource_ + ":" + std::to_string(gen_) + ":" + std::to_string(funcRefId(L, idx))}};
        return nullptr;
    default: return nullptr; // userdata não atravessa
    }
}

void Runtime::pushVector3(lua_State* L, double x, double y, double z) {
    lua_getglobal(L, "vector3");
    lua_pushnumber(L, x);
    lua_pushnumber(L, y);
    lua_pushnumber(L, z);
    lua_call(L, 3, 1);
}

void Runtime::pushJson(lua_State* L, const json& j) {
    luaL_checkstack(L, 4, "json");
    switch (j.type()) {
    case json::value_t::null: lua_pushnil(L); break;
    case json::value_t::boolean: lua_pushboolean(L, j.get<bool>()); break;
    case json::value_t::number_integer:
    case json::value_t::number_unsigned: lua_pushinteger(L, j.get<int64_t>()); break;
    case json::value_t::number_float: lua_pushnumber(L, j.get<double>()); break;
    case json::value_t::string: {
        const auto& s = j.get_ref<const std::string&>();
        lua_pushlstring(L, s.data(), s.size());
        break;
    }
    case json::value_t::array: {
        lua_createtable(L, (int)j.size(), 0);
        int i = 1;
        for (auto& v : j) {
            pushJson(L, v);
            lua_rawseti(L, -2, i++);
        }
        break;
    }
    case json::value_t::object: {
        if (j.size() == 3 && j.contains("x") && j.contains("y") && j.contains("z") && j["x"].is_number() && j["y"].is_number() && j["z"].is_number()) {
            pushVector3(L, j["x"].get<double>(), j["y"].get<double>(), j["z"].get<double>());
            break;
        }
        if (j.size() == 1) {
            auto f = j.find("__cfx_functionReference");
            if (f != j.end() && f->is_string()) {
                pushFuncRef(L, f->get<std::string>());
                break;
            }
        }
        std::set<std::string> nums;
        if (auto nk = j.find("__lv_nk"); nk != j.end() && nk->is_array())
            for (auto& k : *nk)
                if (k.is_number_integer()) nums.insert(std::to_string(k.get<int64_t>()));
        lua_createtable(L, 0, (int)j.size());
        for (auto& [k, v] : j.items()) {
            if (k == "__lv_nk") continue;
            if (nums.count(k)) {
                lua_pushinteger(L, (lua_Integer)std::strtoll(k.c_str(), nullptr, 10));
                pushJson(L, v);
                lua_rawset(L, -3);
                continue;
            }
            pushJson(L, v);
            lua_setfield(L, -2, k.c_str());
        }
        break;
    }
    default: lua_pushnil(L);
    }
}

json Runtime::argsToJson(lua_State* L, int from, bool funcRefs) {
    int old = jsonMode_;
    jsonMode_ = funcRefs ? 3 : 1;
    json a = json::array();
    int top = lua_gettop(L);
    for (int i = from; i <= top; i++) a.push_back(toJson(L, i));
    jsonMode_ = old;
    return a;
}

} // namespace lvscript
