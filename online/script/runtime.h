#pragma once
// Runtime Lua 5.4 de um recurso (servidor ou cliente), no estilo do FiveM:
// cada recurso tem o próprio estado Lua; eventos, comandos e Citizen.CreateThread rodam em corrotinas,
// então Wait(ms) funciona em qualquer um deles. Sem io/os.execute/package; limite de memória e de
// instruções por execução (um loop infinito é interrompido em vez de travar o servidor).
#include <nlohmann/json.hpp>

#include <cstdint>
#include <functional>
#include <map>
#include <set>
#include <string>
#include <vector>

struct lua_State;
struct lua_Debug;
typedef int (*lua_CFunction)(lua_State* L);

namespace lvscript {

using json = nlohmann::json;
using LogFn = std::function<void(const std::string&)>;

class Runtime {
public:
    Runtime(std::string resource, LogFn log, size_t memLimit = 256u << 20);
    ~Runtime();
    Runtime(const Runtime&) = delete;
    Runtime& operator=(const Runtime&) = delete;

    lua_State* L() const { return L_; }
    const std::string& resource() const { return resource_; }
    static Runtime* from(lua_State* L);

    void reg(const char* name, lua_CFunction f); // registra uma função global (native)
    void finishSetup();                          // roda o prelúdio (vector3, Citizen, json…) depois dos natives
    bool runChunk(const std::string& code, const std::string& chunkName); // executa um arquivo (em corrotina)

    // eventos: executa os handlers (cada um numa corrotina). Devolve true se algum chamou CancelEvent().
    bool dispatch(const std::string& name, const json& args, int source);
    bool hasHandler(const std::string& name) const { return handlers_.count(name) > 0; }
    bool isNetEvent(const std::string& name) const { return netEvents_.count(name) > 0; }
    void callRef(int ref, const json& args, int source, const std::string& what, lua_State* from = nullptr); // source < 0: não mexe no global source
    void tick(int64_t nowMs); // retoma Waits e SetTimeouts vencidos

    void log(const std::string& msg);
    // toJson: JSON puro (json.encode, NUI, HTTP). argsToJson: transporte de eventos/exports — tabelas com
    // chaves inteiras fora da sequência 1..n (table.pack, slots) levam a lista dessas chaves em "__lv_nk"
    // para voltarem como número; pushJson entende isso e as referências de função (ver abaixo).
    json toJson(lua_State* L, int idx, int depth = 0);
    void pushJson(lua_State* L, const json& j);
    json argsToJson(lua_State* L, int from, bool funcRefs = false); // de "from" até o topo, como array
    void pushVector3(lua_State* L, double x, double y, double z);

    // ganchos que o hospedeiro (servidor ou cliente) preenche
    void* host = nullptr;
    bool isServer = true; // IsDuplicityVersion(); defina antes de finishSetup
    std::function<void(const std::string& name, const json& args)> onTriggerLocal; // TriggerEvent
    int64_t nowMs = 0;
    // exports['recurso']:funcao(...): o hospedeiro acha o recurso e chama callExport nele.
    // Argumentos e retornos atravessam como JSON (funções viram nil). false + err se falhar.
    std::function<bool(const std::string& res, const std::string& name, const json& args, json& out, std::string& err)> onCallExport;

    // Funções atravessando recursos no mesmo processo (exports, TriggerEvent local), como no FiveM:
    // a função fica guardada no dono e vai como {"__cfx_functionReference": "recurso:geração:id"};
    // do outro lado vira uma função Lua que chama de volta o dono na hora. O hospedeiro diz quem é quem.
    std::function<Runtime*(const std::string& res)> findRuntime;
    uint64_t generation() const { return gen_; }
    bool callFuncRef(int id, const json& args, json& out, std::string& err);
    void retainFuncRef(int id);
    void releaseFuncRef(int id);
    size_t funcRefCount() const { return fnRefs_.size(); }

    // exports deste recurso
    bool callExport(const std::string& name, const json& args, json& out, std::string& err);
    bool hasExport(const std::string& name) const { return exports_.count(name) > 0; }
    std::vector<std::string> exportNames() const;
    bool exportGlobal(const std::string& name); // export declarado no fxmanifest: usa a função global de mesmo nome
    void setExport(const std::string& name, int ref);

    // usados pelos natives internos
    int addHandler(const std::string& name, int ref);
    void removeHandler(int id);
    void addNetEvent(const std::string& name) { netEvents_.insert(name); }
    bool cancelled = false;
    size_t memoryUsed() const { return used_; }

private:
    struct Task {
        int64_t wakeAt;
        int threadRef = -2; // corrotina parada num Wait
        int funcRef = -2;   // SetTimeout ainda não iniciado
    };
    void spawn(int funcRef, const json& args, int source, const std::string& what, lua_State* from = nullptr);
    void resume(lua_State* co, int threadRef, int nargs, const std::string& what, lua_State* from);
    static void* alloc(void* ud, void* ptr, size_t osize, size_t nsize);
    static void hook(lua_State* L, lua_Debug* ar);

    std::string resource_;
    LogFn log_;
    lua_State* L_ = nullptr;
    size_t used_ = 0, limit_;
    uint64_t instr_ = 0;
    std::vector<Task> tasks_;
    std::map<std::string, std::vector<std::pair<int, int>>> handlers_; // nome -> (id, ref)
    std::set<std::string> netEvents_;
    int nextHandlerId_ = 1;
    std::map<lua_State*, std::string> what_;
    std::map<std::string, int> exports_; // nome -> ref da função

    struct FnRef {
        int luaRef;
        int count = 0;     // quantas funções-espelho vivas em outros recursos
        int64_t madeAt = 0; // sem espelho por 60 s = ninguém pegou: solta
    };
    friend int refStub(lua_State* L);
    friend int refRelease(lua_State* L);
    bool pcallRef(int luaRef, const json& args, json& out, std::string& err, const std::string& what);
    int funcRefId(lua_State* L, int idx); // guarda (ou acha) a função e devolve o id
    void pushFuncRef(lua_State* L, const std::string& ref);
    uint64_t gen_;
    int jsonMode_ = 0; // bits: 1 = chaves numéricas marcadas, 2 = funções viram referência
    std::map<int, FnRef> fnRefs_;
    int nextFnId_ = 1;
    int fnIdsRef_ = -2; // tabela fraca função -> id (no registro do Lua)
};

} // namespace lvscript
