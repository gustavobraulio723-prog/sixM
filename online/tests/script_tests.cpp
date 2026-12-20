// Testes dos recursos/scripts: Lua isolado, fxmanifest, comandos, eventos, mapas, download para o cliente.
#include "../net/client.h"
#include "../net/license.h"
#include "../net/sha256.h"
#include "../script/client_resources.h"
#include "../script/runtime.h"
#include "../server/resources.h"
#include "../server/server.h"

#include "lua.h"

#include <atomic>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <stdexcept>
#include <thread>
#include <set>
#include <sstream>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

using namespace lvnet;
namespace fs = std::filesystem;
using json = nlohmann::json;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)

template <class F>
static void test(const char* name, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) { failed++; printf("FAIL - %s: %s\n", name, e.what()); }
    fflush(stdout);
}

static fs::path tmpRoot() {
    static fs::path p = fs::temp_directory_path() / ("lvscript-" + std::to_string(nowMs() ^ (int64_t)std::hash<std::thread::id>{}(std::this_thread::get_id())));
    return p;
}

static void writeFile(const fs::path& p, const std::string& s) {
    fs::create_directories(p.parent_path());
    std::ofstream(p, std::ios::binary) << s;
}

static std::string slurp(const fs::path& p) {
    std::ifstream in(p, std::ios::binary);
    std::stringstream ss;
    ss << in.rdbuf();
    return ss.str();
}

struct Logs {
    std::mutex m;
    std::vector<std::string> v;
    void add(const std::string& s) { std::lock_guard l(m); v.push_back(s); }
    bool has(const std::string& needle) {
        std::lock_guard l(m);
        for (auto& s : v)
            if (s.find(needle) != std::string::npos) return true;
        return false;
    }
    std::string dump() {
        std::lock_guard l(m);
        std::string o;
        for (auto& s : v) o += "    " + s + "\n";
        return o;
    }
};

// ------------------------------------------------------------------ Lua puro

static void runtimeTests() {
    test("sandbox: sem io/os.execute/dofile/package, load só texto", [] {
        Logs logs;
        lvscript::Runtime rt("t", [&](const std::string& s) { logs.add(s); });
        rt.finishSetup();
        rt.runChunk(R"(
            print(io == nil, os.execute == nil, dofile == nil, package == nil, require == nil, debug.sethook == nil and debug.getupvalue == nil and debug.getregistry == nil and debug.setupvalue == nil)
            local f, err = load(string.dump(function() end))
            print('bytecode', f == nil)
            print('clock', type(os.clock()), type(os.time()))
        )", "sb.lua");
        CHECK(logs.has("true\ttrue\ttrue\ttrue\ttrue\ttrue"));
        CHECK(logs.has("bytecode\ttrue"));
        CHECK(logs.has("clock\tnumber\tnumber"));
    });

    test("vector3, json e GetCurrentResourceName", [] {
        Logs logs;
        lvscript::Runtime rt("meurecurso", [&](const std::string& s) { logs.add(s); });
        rt.finishSetup();
        rt.runChunk(R"(
            local a, b = vector3(1, 2, 3), vector3(4, 6, 3)
            print(#(b - a), tostring(a + b), (a * 2).z)
            local t = json.decode(json.encode({ x = 1, lista = { 1, 2, 3 }, nome = 'olá' }))
            print(t.x, #t.lista, t.nome, GetCurrentResourceName())
        )", "v.lua");
        CHECK(logs.has("5.0\tvector3(5.00, 8.00, 6.00)\t6.0"));
        CHECK(logs.has("1\t3\tolá\tmeurecurso"));
    });

    test("Citizen.CreateThread + Wait, SetTimeout e eventos com CancelEvent", [] {
        Logs logs;
        lvscript::Runtime rt("t", [&](const std::string& s) { logs.add(s); });
        rt.finishSetup();
        rt.nowMs = 1000;
        rt.runChunk(R"(
            Citizen.CreateThread(function()
                print('a')
                Wait(500)
                print('b', GetGameTimer())
            end)
            SetTimeout(200, function() print('timeout') end)
            AddEventHandler('teste', function(x, y) print('evento', x + y, source) CancelEvent() end)
        )", "w.lua");
        CHECK(logs.has("[t] a") && !logs.has("[t] b"));
        rt.tick(1300);
        CHECK(logs.has("timeout") && !logs.has("[t] b"));
        rt.tick(1600);
        CHECK(logs.has("b\t1600"));
        CHECK(rt.dispatch("teste", json::array({2, 3}), 7));
        CHECK(logs.has("evento\t5\t7"));
    });

    test("loop infinito é interrompido e o servidor segue", [] {
        Logs logs;
        lvscript::Runtime rt("t", [&](const std::string& s) { logs.add(s); });
        rt.finishSetup();
        int64_t t0 = nowMs();
        rt.runChunk("while true do end", "loop.lua");
        CHECK(nowMs() - t0 < 20000);
        CHECK(logs.has("loop infinito"));
        rt.runChunk("print('ainda vivo')", "ok.lua");
        CHECK(logs.has("ainda vivo"));
    });

    test("limite de memória por recurso", [] {
        Logs logs;
        lvscript::Runtime rt("t", [&](const std::string& s) { logs.add(s); }, 8u << 20);
        rt.finishSetup();
        rt.runChunk("local t = {} for i = 1, 1e8 do t[i] = ('x'):rep(64) .. i end", "mem.lua");
        CHECK(logs.has("memory"));
        CHECK(rt.memoryUsed() < (8u << 20));
        rt.runChunk("collectgarbage() print('depois', 1 + 1)", "ok.lua");
        CHECK(logs.has("depois\t2"));
    });

    test("exports entre recursos: registrar, chamar, erro, recursão, Wait proibido", [] {
        Logs logs;
        auto L = [&](const std::string& s) { logs.add(s); };
        lvscript::Runtime a("a", L), b("b", L);
        std::map<std::string, lvscript::Runtime*> all{{"a", &a}, {"b", &b}};
        for (auto* r : {&a, &b})
            r->onCallExport = [&](const std::string& res, const std::string& fn, const json& args, json& out, std::string& err) {
                if (!all.count(res)) { err = "o recurso " + res + " não está rodando"; return false; }
                return all[res]->callExport(fn, args, out, err);
            };
        a.finishSetup();
        b.finishSetup();
        b.runChunk(R"(
exports('Soma', function(x, y) return x + y, 'ok' end)
exports.Tabela = function(t) return { n = #t.lista, nome = t.nome } end
exports('Quebra', function() error('de propósito') end)
exports('Volta', function(n) if n <= 0 then return 0 end return exports.a:Ida(n - 1) + 1 end)
exports('Infinito', function() return exports.b:Infinito() end)
exports('Espera', function() Wait(10) return 1 end)
function Antigo() return 'global' end
)", "b.lua");
        CHECK(b.exportGlobal("Antigo") && !b.exportGlobal("NaoExiste"));
        a.runChunk(R"(
exports('Ida', function(n) return exports.b:Volta(n) end)
print('soma', exports.b:Soma(2, 3))
print('ponto', exports['b'].Soma(10, 1))
local t = exports.b:Tabela({ lista = { 1, 2, 3 }, nome = 'x' })
print('tabela', t.n, t.nome)
print('antigo', exports.b:Antigo())
print('pcall', pcall(function() return exports.b:Quebra() end))
print('falta', pcall(function() return exports.b:Nada() end))
print('parado', pcall(function() return exports.c:Algo() end))
print('volta', exports.b:Volta(6))
print('inf', pcall(function() return exports.b:Infinito() end))
print('espera', pcall(function() return exports.b:Espera() end))
print('vivo')
)", "a.lua");
        CHECK(logs.has("soma\t5\tok"));
        CHECK(logs.has("ponto\t11"));
        CHECK(logs.has("tabela\t3\tx"));
        CHECK(logs.has("antigo\tglobal"));
        CHECK(logs.has("pcall\tfalse") && logs.has("de propósito"));
        CHECK(logs.has("falta\tfalse") && logs.has("não tem o export 'Nada'"));
        CHECK(logs.has("parado\tfalse") && logs.has("c não está rodando"));
        CHECK(logs.has("volta\t6"));
        CHECK(logs.has("inf\tfalse") && logs.has("encadeados demais"));
        CHECK(logs.has("espera\tfalse"));
        CHECK(logs.has("vivo"));
    });

    test("funções atravessando exports e eventos locais (estilo GetCoreObject), chaves numéricas", [] {
        Logs logs;
        auto L = [&](const std::string& s) { logs.add(s); };
        auto a = std::make_unique<lvscript::Runtime>("qb-core", L);
        auto b = std::make_unique<lvscript::Runtime>("meu-script", L);
        std::map<std::string, lvscript::Runtime*> all{{"qb-core", a.get()}, {"meu-script", b.get()}};
        std::vector<std::pair<std::string, json>> local;
        for (auto* r : {a.get(), b.get()}) {
            r->onCallExport = [&](const std::string& res, const std::string& fn, const json& args, json& out, std::string& err) {
                if (!all.count(res)) { err = "o recurso " + res + " não está rodando"; return false; }
                return all[res]->callExport(fn, args, out, err);
            };
            r->findRuntime = [&](const std::string& res) -> lvscript::Runtime* { return all.count(res) ? all[res] : nullptr; };
            r->onTriggerLocal = [&](const std::string& ev, const json& args) { for (auto& [_, x] : all) x->dispatch(ev, args, 0); };
            r->finishSetup();
        }
        a->runChunk(R"(
local Core = { Functions = {}, Players = {}, Shared = { Items = { agua = { label = 'Água' } } } }
local contador = 0
function Core.Functions.Soma(x, y) contador = contador + 1 return x + y end
function Core.Functions.Conta() return contador end
function Core.Functions.ComCallback(cb) cb('oi', 42) end
function Core.Functions.Guarda(cb) Core.guardado = cb end
function Core.Functions.ChamaGuardado() return Core.guardado(7) end
function Core.Functions.MesmaFuncao(f) return f == Core.Functions.Soma end
exports('GetCoreObject', function() return Core end)
AddEventHandler('esx:getSharedObject', function(cb) cb(Core) end)
exports('Pack', function(...) local t = table.pack(...) return t end)
exports('Slots', function() return { [3] = 'pistola', [7] = 'agua', nome = 'mochila' } end)
)", "core.lua");
        b->runChunk(R"(
local QB = exports['qb-core']:GetCoreObject()
print('tipo', type(QB.Functions.Soma), QB.Shared.Items.agua.label)
print('soma', QB.Functions.Soma(2, 3), QB.Functions.Soma(10, 1), QB.Functions.Conta())
QB.Functions.ComCallback(function(a, n) print('callback', a, n) end)
QB.Functions.Guarda(function(x) return x * 2 end)
print('guardado', QB.Functions.ChamaGuardado())
print('mesma', QB.Functions.MesmaFuncao(QB.Functions.Soma))
local ESX
TriggerEvent('esx:getSharedObject', function(obj) ESX = obj end)
print('esx', ESX and ESX.Functions.Soma(1, 1))
local p = exports['qb-core']:Pack('a', nil, 'c')
print('pack', p.n, p[1], p[2], p[3], math.type(p.n))
local s = exports['qb-core']:Slots()
print('slots', s[3], s[7], s.nome, s['3'])
print('erro', pcall(QB.Functions.Soma, 'x', {}))
)", "script.lua");
        CHECK(logs.has("tipo\tfunction\tÁgua"));
        CHECK(logs.has("soma\t5\t11\t2"));
        CHECK(logs.has("callback\toi\t42"));
        CHECK(logs.has("guardado\t14"));
        CHECK(logs.has("mesma\ttrue"));
        CHECK(logs.has("esx\t2"));
        CHECK(logs.has("pack\t3\ta\tnil\tc\tinteger"));
        CHECK(logs.has("slots\tpistola\tagua\tmochila\tnil"));
        CHECK(logs.has("erro\tfalse"));
        // espelhos soltos pelo coletor: a referência no dono some
        size_t antes = a->funcRefCount();
        CHECK(antes > 0);
        for (int i = 0; i < 2; i++) // os dois lados guardam espelhos um do outro (callbacks): coleta nos dois
            for (auto* r : {a.get(), b.get()}) r->runChunk("collectgarbage() collectgarbage()", "gc.lua");
        a->tick(1); // nada é soltado antes de 60 s se ninguém pegou; os pegos somem pelo __gc
        CHECK(a->funcRefCount() < antes);
        // dono parado: a função-espelho dá erro em vez de travar
        b->runChunk("Q2 = exports['qb-core']:GetCoreObject()", "q2.lua");
        all.erase("qb-core");
        a.reset();
        b->runChunk("print('parou', pcall(Q2.Functions.Soma, 1, 2))", "p.lua");
        CHECK(logs.has("parou\tfalse"));
        b->runChunk("Q2 = nil collectgarbage() print('fim')", "f.lua");
        CHECK(logs.has("fim"));
        // JSON puro (json.encode) não leva marcas
        b->runChunk("print('json', json.encode({[5]='x'}))", "j.lua");
        CHECK(logs.has("json\t{\"5\":\"x\"}"));
    });

    test("Citizen do FiveM: promise/Await, ClearTimeout, msgpack, vetores, joaat, GetInvokingResource", [] {
        Logs logs;
        auto L = [&](const std::string& s) { logs.add(s); };
        lvscript::Runtime a("a", L), b("b", L);
        std::map<std::string, lvscript::Runtime*> all{{"a", &a}, {"b", &b}};
        for (auto* r : {&a, &b}) {
            r->onCallExport = [&](const std::string& res, const std::string& fn, const json& args, json& out, std::string& err) {
                return all[res]->callExport(fn, args, out, err);
            };
            r->findRuntime = [&](const std::string& res) -> lvscript::Runtime* { return all.count(res) ? all[res] : nullptr; };
        }
        b.isServer = false;
        a.finishSetup();
        b.finishSetup();
        b.runChunk("exports('Quem', function() return GetInvokingResource() end)", "b.lua");
        a.runChunk(R"(
print('lado', IsDuplicityVersion(), GetGameName(), type(debug.traceback('x')))
print('invocador', exports.b:Quem(), GetInvokingResource())
local p = promise.new()
CreateThread(function() print('await', Citizen.Await(p)) end)
SetTimeout(50, function() p:resolve('pronto') end)
local id = SetTimeout(10, function() print('nao devia') end)
ClearTimeout(id)
local enc = msgpack.pack({ 1, 2, { nome = 'Ana', idade = 31, saldo = 1500.5, ativo = true } })
local d = msgpack.unpack(enc)
print('msgpack', d[1], d[2], d[3].nome, d[3].idade, d[3].saldo, d[3].ativo, math.type(d[3].idade))
print('msgpack2', msgpack.unpack(msgpack.pack(-5, 'x', nil, 70000, -70000, 2^40)))
local v = vector4(1, 2, 3, 4) + vector4(1, 1, 1, 1)
print('vec', v.x, v.w, #vector2(3, 4), tostring(v.xyz))
print('hash', GetHashKey('adder'), joaat('ADDER'))
local q = promise.new()
q:reject('falhou')
CreateThread(function() print('rej', pcall(Citizen.Await, q)) end)
print('all', type(promise.all), table.create(10, 0) ~= nil)
)", "a.lua");
        for (int64_t t = 0; t <= 200; t += 10) {
            a.tick(t);
            b.tick(t);
        }
        CHECK(logs.has("lado\ttrue\tfxserver\tstring"));
        CHECK(logs.has("invocador\ta\tnil"));
        CHECK(logs.has("await\tpronto"));
        CHECK(!logs.has("nao devia"));
        CHECK(logs.has("msgpack\t1\t2\tAna\t31\t1500.5\ttrue\tinteger"));
        CHECK(logs.has("msgpack2\t-5\tx\tnil\t70000\t-70000\t1099511627776.0"));
        CHECK(logs.has("vec\t2.0\t5.0\t5.0\tvector3(2.00, 3.00, 4.00)"));
        CHECK(logs.has("hash\t-1216765807\t-1216765807")); // joaat("adder") = 0xB779A091
        CHECK(logs.has("rej\tfalse\tfalhou"));
        CHECK(logs.has("all\tfunction\ttrue"));
    });

    test("erro de script mostra arquivo e linha", [] {
        Logs logs;
        lvscript::Runtime rt("t", [&](const std::string& s) { logs.add(s); });
        rt.finishSetup();
        rt.runChunk("\n\nlocal x = nil + 1", "quebrado.lua");
        CHECK(logs.has("quebrado.lua:3"));
    });
}

// ------------------------------------------------------------------ servidor com recursos

struct Harness {
    Logs logs; // antes do servidor: ele ainda escreve no log ao ser destruído
    std::unique_ptr<lvserver::Server> server;
    std::atomic<bool> stop{false};
    std::thread th;
    uint16_t port = 0;
    explicit Harness(lvserver::Config cfg) {
        cfg.port = 0;
        server = std::make_unique<lvserver::Server>([this](const std::string& s) { logs.add(s); });
        std::string err;
        if (!server->start(cfg, &err)) throw std::runtime_error(err);
        port = server->port();
        th = std::thread([this] { server->run(stop); });
    }
    ~Harness() {
        stop = true;
        th.join();
    }
};

struct TestGame : IGameAdapter {
    PlayerState me;
    std::map<uint16_t, std::pair<EntityKind, std::string>> ents;
    std::vector<std::pair<std::string, std::string>> events;
    std::vector<std::string> chat;
    bool getLocalPlayer(PlayerState& out) override {
        out = me;
        return true;
    }
    void onPlayerJoined(uint16_t, const std::string&, const PlayerState&) override {}
    void onPlayerUpdate(uint16_t, const PlayerState&) override {}
    void onPlayerLeft(uint16_t) override {}
    void onChat(uint16_t, const std::string& name, const std::string& text) override { chat.push_back(name + ": " + text); }
    void onEntityCreated(uint16_t id, EntityKind k, const std::string& model, const PlayerState&) override { ents[id] = {k, model}; }
    void onEntityRemoved(uint16_t id) override { ents.erase(id); }
    void onServerEvent(const std::string& n, const std::string& a) override {
        events.push_back({n, a});
        if (n == "__lv:teleport") {
            json j = json::parse(a);
            me.x = j[0], me.y = j[1], me.z = j[2];
        }
    }
    bool hasChat(const std::string& s) {
        for (auto& c : chat)
            if (c.find(s) != std::string::npos) return true;
        return false;
    }
    std::string eventArgs(const std::string& n) {
        for (auto& [k, v] : events)
            if (k == n) return v;
        return "";
    }
    int count(EntityKind k, const std::string& model = "") {
        int n = 0;
        for (auto& [id, e] : ents) n += e.first == k && (model.empty() || e.second == model);
        return n;
    }
};

template <class C>
static bool pumpUntil(Client& c, TestGame& g, C cond, int ms = 4000) {
    int64_t end = nowMs() + ms;
    while (nowMs() < end) {
        c.update(&g);
        if (cond()) return true;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    return false;
}

static std::string httpGet(uint16_t port, const std::string& path) {
    Address a;
    Address::resolve("127.0.0.1", port, a);
    return httpGetPlain(a, path, 3000, 8u << 20);
}

static void makeResources(const fs::path& dir) {
    fs::remove_all(dir);
    writeFile(dir / "[teste]" / "base" / "fxmanifest.lua", R"(
fx_version 'cerulean'
game 'leonida'
description 'recurso de teste'
version '2.0.1'
shared_script 'shared.lua'
server_scripts { 'server/*.lua' }
client_script 'client.lua'
files { 'html/**' }
)");
    writeFile(dir / "[teste]" / "base" / "shared.lua", "Compartilhado = 42\n");
    writeFile(dir / "[teste]" / "base" / "server" / "main.lua", R"(
print('shared no servidor', Compartilhado)
RegisterCommand('spawn', function(source, args)
    local p = GetEntityCoords(GetPlayerPed(source))
    local v = CreateVehicle(args[1] or 'infernus', p.x + 3, p.y, p.z, 90.0, true, false)
    TriggerClientEvent('chat:addMessage', source, { args = { 'Servidor', 'criado ' .. v } })
end)
RegisterCommand('segredo', function(source) TriggerClientEvent('base:segredo', source, 'ok') end, true)
RegisterNetEvent('base:ping', function(x)
    TriggerClientEvent('base:pong', source, x * 2, GetPlayerName(source))
end)
AddEventHandler('chatMessage', function(src, autor, texto)
    if texto:find('bloqueia') then CancelEvent() end
end)
AddEventHandler('playerJoining', function() print('entrou', GetPlayerName(source)) end)
AddEventHandler('base:interno', function() print('nunca pelo cliente') end)
)");
    writeFile(dir / "[teste]" / "base" / "server" / "dados.lua", "print('segundo server_script')\n");
    writeFile(dir / "[teste]" / "base" / "client.lua", R"(
print('cliente', Compartilhado)
RegisterNetEvent('base:pong', function(v) print('pong no cliente', v) end)
RegisterCommand('local', function(_, args) print('comando local', args[1]) end)
RegisterCommand('blip', function()
    local b = AddBlipForCoord(-2395.5, -3500.0, 9.25)
    SetBlipSprite(b, 73)
    SetBlipColour(b, 3)
    SetBlipScale(b, 0.8)
    SetBlipAsShortRange(b, true)
    BeginTextCommandSetBlipName('STRING')
    AddTextComponentString('Loja de roupas')
    EndTextCommandSetBlipName(b)
    local v = AddBlipForCoord(vector3(1.0, 2.0, 3.0))
    print('blips', b, v, DoesBlipExist(v), GetBlipCoords(b).x)
    RemoveBlip(v)
    print('depois', DoesBlipExist(v))
    SetNewWaypoint(10.0, 20.0)
end)
)");
    writeFile(dir / "[teste]" / "base" / "html" / "index.html", "<h1>oi</h1>");
    writeFile(dir / "[teste]" / "base" / "html" / "img" / "logo.png", std::string(5000, 'P'));
    writeFile(dir / "[teste]" / "base" / "stream" / "carro.yft", std::string(70000, 'M'));
    writeFile(dir / "[teste]" / "base" / "segredo.txt", "nao publicado");

    writeFile(dir / "mapa" / "fxmanifest.lua", "fx_version 'cerulean'\nthis_is_a_map 'yes'\nmap 'map.json'\n");
    writeFile(dir / "mapa" / "map.json", R"({
  // comentários são permitidos
  "spawnpoints": [ { "x": 500, "y": 500, "z": 10, "heading": 45 } ],
  "objects": [ { "model": "prop_cone", "x": 505, "y": 500, "z": 10 }, { "model": "prop_cone", "x": 506, "y": 500, "z": 10 } ],
  "vehicles": [ { "model": "cheetah", "x": 510, "y": 500, "z": 10, "heading": 90 } ],
  "peds": [ { "model": "a_f_y_beach_01", "x": 500, "y": 510, "z": 10 } ]
})");
    writeFile(dir / "nui" / "fxmanifest.lua", "fx_version 'cerulean'\nui_page 'html/index.html'\nfiles { 'html/app.js' }\nclient_script 'cl.lua'\n");
    writeFile(dir / "nui" / "html" / "index.html", "<html><script src=app.js></script></html>");
    writeFile(dir / "nui" / "html" / "app.js", "console.log(1)");
    writeFile(dir / "nui" / "cl.lua", R"(
SendNUIMessage({ action = 'iniciou', lista = { 1, 2 } })
RegisterNUICallback('comprar', function(data, cb)
    print('comprar', data.item, data.qtd)
    Wait(10)
    cb({ ok = true, total = data.qtd * 5 })
end)
RegisterCommand('abrirmenu', function() SetNuiFocus(true, true) end)
RegisterCommand('fecharmenu', function() SetNuiFocus(false, false) end)
)");
    writeFile(dir / "quebrado" / "fxmanifest.lua", "fx_version 'cerulean'\nserver_script '../fora.lua'\n");
}

static void serverTests() {
    fs::path dir = tmpRoot() / "resources";
    makeResources(dir);
    lvserver::Config cfg;
    cfg.resourcesDir = dir.string();
    cfg.resources = {"base", "mapa", "nui"};
    cfg.admins = {"Chefe"};
    cfg.tickRate = 60;

    test("fxmanifest: categorias, globs, shared antes do server, caminho inválido recusado", [&] {
        Harness h(cfg);
        std::this_thread::sleep_for(std::chrono::milliseconds(100));
        CHECK(h.logs.has("shared no servidor\t42"));
        CHECK(h.logs.has("segundo server_script"));
        CHECK(h.logs.has("erro no fxmanifest de quebrado"));
        std::string list = h.server->console("resources");
        CHECK(list.find("[rodando] base 2.0.1") != std::string::npos);
        CHECK(list.find("[rodando] mapa") != std::string::npos);
        CHECK(h.server->console("entities").find("1 veículos, 2 props, 1 peds") != std::string::npos);
    });

    test("info.json: avisa senha, licença e manda a tela de carregamento", [&] {
        lvserver::Config c2 = cfg;
        c2.admin.password = "segredo";
        c2.loadingScreenJson = R"({"title":"Vice RP","color":"#ff5fa2"})";
        Harness h(c2);
        json info = json::parse(httpGet(h.port, "/info.json"));
        CHECK(info["password"] == true && info["requireLicense"] == false);
        CHECK(info["loadingScreen"]["title"] == "Vice RP");
        json open = json::parse(httpGet(h.port, "/resources.json")); // o resto continua igual
        CHECK(open.contains("resources"));
    });

    test("loadingScreen: imagem e música da pasta do servidor em HTTP simples", [&] {
        CHECK(lvserver::isLocalLoadingPath("loading/fundo.jpg"));
        CHECK(!lvserver::isLocalLoadingPath("../segredo.txt"));
        CHECK(!lvserver::isLocalLoadingPath("loading/../../x"));
        CHECK(!lvserver::isLocalLoadingPath("/etc/passwd"));
        CHECK(!lvserver::isLocalLoadingPath("https://ex.com/a.jpg"));
        CHECK(!lvserver::isLocalLoadingPath("C:\\x.jpg"));
        auto d = std::filesystem::temp_directory_path() / "lv-loading-local";
        std::filesystem::remove_all(d);
        std::filesystem::create_directories(d / "loading");
        { std::ofstream(d / "loading" / "fundo.jpg", std::ios::binary) << "JPEGDATA"; }
        { std::ofstream(d / "segredo.txt") << "nao"; }
        { std::ofstream(d / "server.json") << R"({"loadingScreen":{"title":"T","image":"loading/fundo.jpg","music":"loading/falta.mp3","tips":["a"]}})"; }
        std::string err;
        lvserver::Config c2 = lvserver::Config::load((d / "server.json").string(), &err);
        CHECK(err.empty());
        c2.resourcesDir = cfg.resourcesDir;
        c2.resources = cfg.resources;
        c2.port = cfg.port;
        Harness h(c2);
        json info = json::parse(httpGet(h.port, "/info.json"));
        CHECK(info["loadingScreen"]["image"] == "/server-files/loading/fundo.jpg");
        CHECK(info["loadingScreen"]["music"] == "");
        CHECK(info["loadingScreen"]["tips"][0] == "a");
        CHECK(httpGet(h.port, "/server-files/loading/fundo.jpg") == "JPEGDATA");
        CHECK(httpGet(h.port, "/server-files/segredo.txt").find("nao") == std::string::npos);
    });

    test("GetPlayerIdentifiers: license primeiro, depois name e ip", [&] {
        Harness h(cfg);
        Client c;
        TestGame g;
        c.license = lvnet::generateLicense();
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Licenciado", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        auto ids = h.server->identifiersFor(c.myId());
        CHECK(ids.size() == 4 && ids[0].rfind("license:", 0) == 0 && ids[1] == "license2:" + ids[0].substr(8) && ids[2] == "name:Licenciado" && ids[3] == "ip:127.0.0.1");
        CHECK(ids[0].find(c.license) == std::string::npos); // a licença em si nunca aparece (só o hash)
        c.disconnect();
    });

    test("resources.json e /files: só o que foi publicado, com SHA-256 certo", [&] {
        Harness h(cfg);
        json idx = json::parse(httpGet(h.port, "/resources.json"));
        CHECK(idx["resources"].size() == 3);
        json nr = idx["resources"][2];
        CHECK(nr["name"] == "nui" && nr["uiPage"] == "html/index.html");
        CHECK(nr["files"].size() == 3); // cl.lua, a ui_page (entra sozinha) e files
        json base = idx["resources"][0];
        CHECK(base["name"] == "base");
        CHECK(base["sharedScripts"] == json::array({"shared.lua"}));
        CHECK(base["clientScripts"] == json::array({"client.lua"}));
        std::set<std::string> paths;
        for (auto& f : base["files"]) paths.insert(f["path"].get<std::string>());
        CHECK(paths == std::set<std::string>({"shared.lua", "client.lua", "html/index.html", "html/img/logo.png", "stream/carro.yft"}));
        for (auto& f : base["files"]) {
            std::string data = httpGet(h.port, "/files/base/" + f["path"].get<std::string>());
            CHECK(data.size() == f["size"].get<size_t>());
            CHECK(Sha256::of(data) == f["sha256"].get<std::string>());
        }
        CHECK(httpGet(h.port, "/files/base/server/main.lua").empty()); // 404
        CHECK(httpGet(h.port, "/files/base/segredo.txt").empty()); // 404
        CHECK(httpGet(h.port, "/files/base/../mapa/map.json").empty()); // 404
    });

    test("v189d: arquivo de cliente que muda com o servidor ligado: o resources.json traz o hash novo", [&] {
        Harness h(cfg);
        fs::path f = fs::path(cfg.resourcesDir) / "[teste]" / "base" / "client.lua";
        std::string old;
        { std::ifstream in(f, std::ios::binary); std::stringstream ss; ss << in.rdbuf(); old = ss.str(); }
        CHECK(!old.empty());
        { std::ofstream(f, std::ios::binary) << old << "\n-- editado com o servidor ligado\n"; }
        json idx = json::parse(httpGet(h.port, "/resources.json"));
        bool achou = false;
        for (auto& r : idx["resources"])
            if (r["name"] == "base")
                for (auto& x : r["files"])
                    if (x["path"] == "client.lua") {
                        std::string data = httpGet(h.port, "/files/base/client.lua");
                        achou = data.find("editado") != std::string::npos && Sha256::of(data) == x["sha256"].get<std::string>() &&
                                data.size() == x["size"].get<size_t>();
                    }
        { std::ofstream(f, std::ios::binary) << old; }
        CHECK(achou);
        CHECK(h.logs.has("client.lua mudou no disco"));
    });

    test("comando de script, chat:addMessage, entidade criada chega ao cliente", [&] {
        Harness h(cfg);
        Client c;
        TestGame g;
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Jogadora", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        // spawnpoint do mapa: o servidor teleporta ao entrar
        CHECK(pumpUntil(c, g, [&] { return g.me.x == 500.f && g.me.y == 500.f; }));
        CHECK(h.logs.has("entrou\tJogadora"));
        CHECK(pumpUntil(c, g, [&] { return g.count(EntityKind::Vehicle, "cheetah") == 1 && g.count(EntityKind::Object, "prop_cone") == 2 && g.count(EntityKind::Ped) == 1; }));
        c.sendChat("/spawn adder");
        CHECK(pumpUntil(c, g, [&] { return g.count(EntityKind::Vehicle, "adder") == 1; }));
        CHECK(pumpUntil(c, g, [&] { return g.eventArgs("chat:addMessage").find("criado") != std::string::npos; }));
        c.sendChat("/naoexiste");
        CHECK(pumpUntil(c, g, [&] { return g.hasChat("Comando desconhecido: /naoexiste"); }));
        c.sendChat("/segredo");
        CHECK(pumpUntil(c, g, [&] { return g.hasChat("não tem permissão"); }));
        CHECK(g.eventArgs("base:segredo").empty());
        c.sendChat("isto bloqueia");
        c.sendChat("mensagem normal");
        CHECK(pumpUntil(c, g, [&] { return g.hasChat("Jogadora: mensagem normal"); }));
        CHECK(!g.hasChat("isto bloqueia"));
        c.disconnect();
    });

    test("TriggerServerEvent / TriggerClientEvent e evento não registrado ignorado", [&] {
        Harness h(cfg);
        Client c;
        TestGame g;
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Chefe", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        CHECK(c.sendEvent("base:ping", "[21]"));
        CHECK(pumpUntil(c, g, [&] { return !g.eventArgs("base:pong").empty(); }));
        CHECK(json::parse(g.eventArgs("base:pong")) == json::array({42, "Chefe"}));
        c.sendEvent("base:interno", "[]");
        c.sendChat("/segredo"); // admin pode
        CHECK(pumpUntil(c, g, [&] { return !g.eventArgs("base:segredo").empty(); }));
        CHECK(h.logs.has("\"base:interno\" de Chefe ignorado"));
        CHECK(!h.logs.has("nunca pelo cliente"));
        c.disconnect();
    });

    test("stop remove as entidades do recurso; ensure recria; comando some com o recurso", [&] {
        Harness h(cfg);
        Client c;
        TestGame g;
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Teste", &err));
        CHECK(pumpUntil(c, g, [&] { return g.count(EntityKind::Vehicle, "cheetah") == 1; }));
        CHECK(h.server->console("stop mapa").find("ok") != std::string::npos);
        CHECK(pumpUntil(c, g, [&] { return g.ents.empty(); }));
        CHECK(h.server->console("ensure mapa").find("ok") != std::string::npos);
        CHECK(pumpUntil(c, g, [&] { return g.count(EntityKind::Object) == 2; }));
        CHECK(h.server->console("stop base").find("ok") != std::string::npos);
        c.sendChat("/spawn");
        CHECK(pumpUntil(c, g, [&] { return g.hasChat("Comando desconhecido: /spawn"); }));
        CHECK(h.server->console("stop base").find("não está rodando") != std::string::npos);
        c.disconnect();
    });

    test("base estilo FiveM: @outro/arquivo, provide, dependência /onesync, GetCoreObject com funções", [&] {
        fs::path d = tmpRoot() / "res-fivem";
        fs::remove_all(d);
        writeFile(d / "minha_lib" / "fxmanifest.lua", "fx_version 'cerulean'\ngame 'gta5'\nlua54 'yes'\nfiles { 'init.lua' }\n");
        writeFile(d / "minha_lib" / "init.lua", "lib = { versao = '1.0', ctx = IsDuplicityVersion() and 'server' or 'client' }\n");
        writeFile(d / "qbx_core" / "fxmanifest.lua", R"(fx_version 'cerulean'
game 'gta5'
provide 'qb-core'
dependencies { '/server:10731', '/onesync', 'minha_lib' }
shared_scripts { '@minha_lib/init.lua', 'shared.lua' }
server_script 'server.lua'
client_script 'client.lua'
)");
        writeFile(d / "qbx_core" / "shared.lua", "Shared = { itens = { agua = 1 } }\n");
        writeFile(d / "qbx_core" / "client.lua", "print('cliente', lib.versao)\n");
        writeFile(d / "qbx_core" / "server.lua", R"(
local Core = { Functions = {}, Shared = Shared }
function Core.Functions.GetPlayer(src) return { PlayerData = { source = src }, Functions = { AddMoney = function(t, v) return 'ok ' .. t .. ' ' .. v end } } end
exports('GetCoreObject', function() return Core end)
print('lib no core', lib.versao, lib.ctx, GetNumResourceMetadata(GetCurrentResourceName(), 'provide'))
)");
        writeFile(d / "meu_job" / "fxmanifest.lua", "fx_version 'cerulean'\ndependency 'qb-core'\nserver_script 's.lua'\n");
        writeFile(d / "meu_job" / "s.lua", R"(
local QBCore = exports['qb-core']:GetCoreObject()
local P = QBCore.Functions.GetPlayer(5)
print('job', P.PlayerData.source, P.Functions.AddMoney('cash', 100), GetResourceState('qb-core'), QBCore.Shared.itens.agua)
local pr = promise.new()
SetTimeout(0, function() pr:resolve(GetInvokingResource() == nil) end)
)");
        lvserver::Config cfg;
        cfg.resourcesDir = d.string();
        cfg.resources = {"meu_job"};
        Harness h(cfg);
        std::string list = h.server->console("resources");
        CHECK(list.find("[rodando] qbx_core") != std::string::npos);
        CHECK(list.find("[rodando] minha_lib") != std::string::npos);
        CHECK(h.logs.has("lib no core\t1.0\tserver\t1"));
        CHECK(h.logs.has("job\t5\tok cash 100\tstarted\t1"));
        CHECK(h.logs.has("/onesync é do FiveM"));
        // o cliente recebe o arquivo do outro recurso junto, no caminho '@minha_lib/init.lua', e roda antes
        json idx = json::parse(h.server->resourcesJson());
        bool achou = false;
        for (auto& r : idx["resources"])
            if (r["name"] == "qbx_core") {
                CHECK(r["sharedScripts"][0] == "@minha_lib/init.lua");
                CHECK(r["provide"][0] == "qb-core");
                for (auto& f : r["files"]) achou = achou || f["path"] == "@minha_lib/init.lua";
            }
        CHECK(achou);
    });

    test("oxmysql embutido (SQLite): esquema do MySQL, ON DUPLICATE KEY, @nome, callbacks por export, mysql-async", [&] {
        fs::path root = tmpRoot() / "res-db";
        fs::remove_all(root);
        fs::path d = root / "resources";
        fs::path repo = fs::path(__FILE__).parent_path().parent_path().parent_path();
        fs::create_directories(d / "[compat]");
        fs::copy(repo / "server-data" / "base-rp" / "resources" / "[compat]" / "oxmysql", d / "[compat]" / "oxmysql", fs::copy_options::recursive);
        writeFile(d / "core" / "fxmanifest.lua", "fx_version 'cerulean'\ndependency 'oxmysql'\nserver_scripts { '@oxmysql/lib/MySQL.lua', 's.lua' }\n");
        writeFile(d / "core" / "s.lua", R"(
MySQL.query.await([[
CREATE TABLE IF NOT EXISTS `players` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `citizenid` varchar(50) NOT NULL,
  `license` varchar(255) NOT NULL,
  `name` varchar(255) NOT NULL,
  `money` text NOT NULL,
  `job` text NOT NULL,
  `last_updated` timestamp NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`citizenid`),
  KEY `id` (`id`),
  KEY `last_updated` (`last_updated`),
  KEY `license` (`license`)
) ENGINE=InnoDB AUTO_INCREMENT=1 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
CREATE TABLE IF NOT EXISTS `bans` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(50) DEFAULT NULL,
  `reason` text DEFAULT NULL,
  `expire` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
]])
local up = 'INSERT INTO players (citizenid, license, name, money, job) VALUES (:citizenid, :license, :name, :money, :job) ON DUPLICATE KEY UPDATE name = :name, money = :money, job = VALUES(job)'
MySQL.insert.await(up, { citizenid = 'ABC123', license = 'license:1', name = 'Ana', money = json.encode({ cash = 500 }), job = json.encode({ name = 'police' }) })
MySQL.insert.await(up, { citizenid = 'ABC123', license = 'license:1', name = 'Ana Lima', money = json.encode({ cash = 750 }), job = json.encode({ name = 'ems' }) })
local row = MySQL.prepare.await('SELECT * FROM players where citizenid = ?', { 'ABC123' })
print('upsert', row.name, json.decode(row.money).cash, MySQL.scalar.await('SELECT COUNT(*) FROM players'))
print('json', MySQL.scalar.await("SELECT JSON_VALUE(job, '$.name') FROM players WHERE citizenid = ?", { 'ABC123' }),
      MySQL.scalar.await("SELECT JSON_UNQUOTE(JSON_EXTRACT(job, '$.name')) AS j FROM players"))
local id = MySQL.insert.await('INSERT INTO bans (name, reason, expire) VALUES (?, ?, ?)', { 'Zé', 'teste \'aspas\'', 2000000000 })
print('ban', id, MySQL.single.await('SELECT reason FROM bans WHERE id = ?', { id }).reason)
print('schema', MySQL.scalar.await('SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?', { 'players' }),
      MySQL.scalar.await('SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND COLUMN_NAME = ?', { 'qbcore', 'players', 'job' }))
print('update', MySQL.update.await('UPDATE players SET name = ? WHERE citizenid = ?', { 'Ana L.', 'ABC123' }))
print('tx', MySQL.transaction.await({ { query = 'INSERT INTO bans (name) VALUES (?)', values = { 'a' } }, 'INSERT INTO naoexiste VALUES (1)' }),
      MySQL.scalar.await('SELECT COUNT(*) FROM bans'))
MySQL.Async.fetchAll('SELECT name FROM players WHERE license = @license', { ['@license'] = 'license:1' }, function(r) print('async', r[1].name) end)
print('erro', pcall(MySQL.query.await, 'SELEC nada'))
MySQL.query.await("ALTER TABLE `players` ADD COLUMN IF NOT EXISTS `phone` varchar(20) DEFAULT NULL AFTER `name`")
MySQL.query.await("ALTER TABLE `players` ADD COLUMN IF NOT EXISTS `phone` varchar(20) DEFAULT NULL AFTER `name`")
print('coluna', MySQL.scalar.await('SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_NAME = ? AND COLUMN_NAME = ?', { 'players', 'phone' }))
)");
        writeFile(d / "outro" / "fxmanifest.lua", "fx_version 'cerulean'\ndependency 'core'\nserver_script 's.lua'\n");
        writeFile(d / "outro" / "s.lua", R"(
exports.oxmysql:query('SELECT name FROM players WHERE citizenid = ?', { 'ABC123' }, function(rows) print('export cb', rows[1].name) end)
print('export sync', exports.oxmysql:scalar_async('SELECT COUNT(*) FROM bans'))
)");
        lvserver::Config cfg;
        cfg.resourcesDir = d.string();
        cfg.resources = {"outro"};
        Harness h(cfg);
        CHECK(h.logs.has("upsert\tAna Lima\t750\t1"));
        CHECK(h.logs.has("json\tems\tems"));
        CHECK(h.logs.has("ban\t1\tteste 'aspas'"));
        CHECK(h.logs.has("schema\t1\t1"));
        CHECK(h.logs.has("update\t1"));
        CHECK(h.logs.has("tx\tfalse\t1"));
        CHECK(h.logs.has("async\tAna L."));
        CHECK(h.logs.has("erro\tfalse"));
        CHECK(h.logs.has("coluna\t1"));
        CHECK(h.logs.has("export cb\tAna L."));
        CHECK(h.logs.has("export sync\t1"));
        CHECK(fs::exists(root / "database.sqlite"));
    });

    test("v189: CreateVehicle(joaat(nome)) manda o nome; TaskWarpPedIntoVehicle avisa o jogador", [&] {
        fs::path d = tmpRoot() / "res-carro189";
        fs::remove_all(d);
        writeFile(d / "car" / "fxmanifest.lua", "fx_version 'cerulean'\nserver_script 's.lua'\n");
        writeFile(d / "car" / "s.lua", R"(
local v = CreateVehicle(joaat('NECTARPURO32T'), 1.0, 2.0, 3.0, 90.0, true, true)
print('modelo', GetEntityModel(v), GetEntityModel(CreateVehicle(GetHashKey('sultan'), 1.0, 2.0, 3.0, 0.0, true, true)))
print('cru', GetEntityModel(CreateVehicle(12345, 1.0, 2.0, 3.0, 0.0, true, true)))
RegisterNetEvent('car:pede', function()
  local src = source
  TaskWarpPedIntoVehicle(GetPlayerPed(src), v, -1)
  SetPedIntoVehicle(GetPlayerPed(src), v, 0)
  TaskWarpPedIntoVehicle(0, v, -1) -- sem jogador: nada
  print('warp ok')
end)
)");
        lvserver::Config cfg;
        cfg.resourcesDir = d.string();
        cfg.resources = {"car"};
        Harness h(cfg);
        CHECK(h.logs.has("modelo\tNECTARPURO32T\tsultan"));
        CHECK(h.logs.has("cru\t12345"));
        Client c;
        TestGame g;
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Carro", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        CHECK(c.sendEvent("car:pede", "[]"));
        CHECK(pumpUntil(c, g, [&] {
            int n = 0;
            for (auto& [nm, a] : g.events) n += nm == "__sixm:sentar";
            return n == 2;
        }));
        bool menos1 = false, zero = false;
        for (auto& [nm, a] : g.events)
            if (nm == "__sixm:sentar") {
                menos1 |= a.find(",-1]") != std::string::npos;
                zero |= a.find(",0]") != std::string::npos;
            }
        CHECK(menos1 && zero);
        CHECK(h.logs.has("warp ok"));
    });

    test("evento grande em pedaços, placa, ids de rede, license2", [&] {
        fs::path d = tmpRoot() / "res-big";
        fs::remove_all(d);
        writeFile(d / "big" / "fxmanifest.lua", "fx_version 'cerulean'\nserver_script 's.lua'\n");
        writeFile(d / "big" / "s.lua", R"(
RegisterNetEvent('big:up', function(t) print('chegou', #t.texto, t.fim, source) end)
RegisterNetEvent('big:pede', function()
  local src = source
  TriggerClientEvent('big:down', src, { texto = string.rep('y', 20000) })
  print('lic2', GetPlayerIdentifierByType(src, 'license2') ~= nil or 'sem-launcher', NetworkGetEntityOwner(src) == src, NetworkGetNetworkIdFromEntity(55))
end)
local v = CreateVehicleServerSetter('adder', 'automobile', 1.0, 2.0, 3.0, 90.0)
SetVehicleNumberPlateText(v, 'MULTI6')
print('placa', GetVehicleNumberPlateText(v))
)");
        lvserver::Config cfg;
        cfg.resourcesDir = d.string();
        cfg.resources = {"big"};
        Harness h(cfg);
        CHECK(h.logs.has("placa\tMULTI6"));
        Client c;
        TestGame g;
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Grande", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        std::string args = json::array({json{{"texto", std::string(15000, 'x')}, {"fim", "ok"}}}).dump();
        int total = (int)((args.size() + 1199) / 1200);
        for (int i = total - 1; i >= 0; i--) // fora de ordem de propósito
            CHECK(c.sendEvent("__sixm:big", json::array({77, i, total, "big:up", args.substr((size_t)i * 1200, 1200)}).dump()));
        bool chegou = pumpUntil(c, g, [&] { return h.logs.has("chegou\t15000\tok"); });
        if (!chegou) { std::lock_guard<std::mutex> gg(h.logs.m); for (auto& l : h.logs.v) fprintf(stderr, "LOG %s\n", l.c_str()); }
        CHECK(chegou);
        CHECK(c.sendEvent("big:pede", "[]"));
        CHECK(pumpUntil(c, g, [&] { return h.logs.has("lic2\t"); }));
        CHECK(h.logs.has("\ttrue\t55"));
        CHECK(pumpUntil(c, g, [&] {
            int n = 0;
            for (auto& [nm, a] : g.events) n += nm == "__sixm:big";
            return n == 17;
        }));
    });

    test("exemplos banco + loja: dependency, exports, eventos, stop/restart sem derrubar", [&] {
        fs::path ex = fs::path(__FILE__).parent_path().parent_path() / "server" / "resources" / "[exemplos]";
        fs::path d2 = tmpRoot() / "res-banco";
        fs::remove_all(d2);
        fs::create_directories(d2);
        fs::copy(ex / "banco", d2 / "banco", fs::copy_options::recursive);
        fs::copy(ex / "loja", d2 / "loja", fs::copy_options::recursive);
        writeFile(d2 / "checa" / "fxmanifest.lua", "fx_version 'cerulean'\nserver_script 's.lua'\n");
        writeFile(d2 / "checa" / "s.lua", R"(
RegisterCommand('checa', function(src, args)
    print('saldo', exports.banco:GetSaldo(tonumber(args[1])))
end)
RegisterCommand('explode', function() error('bum') end)
)");
        lvserver::Config c2;
        c2.resourcesDir = d2.string();
        c2.resources = {"loja", "checa"};
        Harness h(c2);
        CHECK(h.server->console("resources").find("[rodando] banco") != std::string::npos); // veio pela dependency
        Client c;
        TestGame g;
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Compradora", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        int id = c.myId();
        c.sendChat("/comprar carro");
        CHECK(pumpUntil(c, g, [&] { return g.count(EntityKind::Vehicle, "adder") == 1 && !g.eventArgs("loja:resultado").empty(); }));
        CHECK(g.eventArgs("loja:resultado").find("Sobrou $100") != std::string::npos);
        h.server->console("checa " + std::to_string(id));
        CHECK(h.logs.has("saldo\t100"));
        // evento cliente -> servidor -> cliente
        CHECK(c.sendEvent("loja:comprar", "[\"carro\"]"));
        CHECK(pumpUntil(c, g, [&] {
            for (auto& [n, a] : g.events) if (n == "loja:resultado" && a.find("insuficiente") != std::string::npos) return true;
            return false;
        }));
        // erro num comando não derruba nada
        h.server->console("explode");
        CHECK(h.logs.has("bum"));
        // banco parado: a loja continua e responde
        CHECK(h.server->console("stop banco").find("ok") != std::string::npos);
        c.sendChat("/comprar cone");
        CHECK(pumpUntil(c, g, [&] {
            for (auto& [n, a] : g.events) if (n == "loja:resultado" && a.find("fora do ar") != std::string::npos) return true;
            return false;
        }));
        // restart: estado em memória volta ao inicial, loja percebe pelo onResourceStart
        CHECK(h.server->console("restart banco").find("ok") != std::string::npos);
        CHECK(h.logs.has("banco voltou"));
        h.server->console("checa " + std::to_string(id));
        CHECK(h.logs.has("saldo\t500"));
        CHECK(h.server->console("help").find("restart") != std::string::npos);
        c.disconnect();
    });

    test("cliente baixa os recursos, confere o hash, usa o cache e roda os client_scripts", [&] {
        Harness h(cfg);
        struct Host : lvscript::ClientHost {
            Client* c;
            std::vector<std::string> chat;
            void sendServerEvent(const std::string& n, const std::string& a) override { c->sendEvent(n, a); }
            void sendChat(const std::string& t) override { c->sendChat(t); }
            int localId() override { return c->myId(); }
            bool entityPos(int, float& x, float& y, float& z, float& hd) override { x = y = z = hd = 0; return true; }
            void teleportLocal(float, float, float, float) override {}
            std::string playerName(int) override { return "eu"; }
            std::vector<int> players() override { return {}; }
            std::vector<int> entities(int) override { return {}; }
            std::string entityModel(int) override { return ""; }
            void chatMessage(const std::string& a, const std::string& t, uint32_t) override { chat.push_back(a + ": " + t); }
            void notify(const std::string&) override {}
            void drawText(float, float, const std::string&, float, uint32_t) override {}
            std::vector<std::string> blipLog;
            void blipSet(int id, const lvscript::BlipInfo& b) override {
                char t[160];
                snprintf(t, sizeof t, "set %d %.2f %.2f %.2f %u %d %.1f %s", id, b.x, b.y, b.z, b.sprite, b.colour, b.scale, b.name.c_str());
                blipLog.push_back(t);
            }
            void blipRemove(int id) override { blipLog.push_back("remove " + std::to_string(id)); }
            void waypoint(bool on, float x, float y, float) override { blipLog.push_back("gps " + std::to_string(on) + " " + std::to_string((int)x) + " " + std::to_string((int)y)); }
            std::vector<std::string> nuiLog;
            void nuiCreate(const std::string& r, const std::string& folder, const std::string& page) override {
                nuiLog.push_back("create " + r + " " + page + " " + (fs::exists(fs::path(folder) / page) ? "existe" : "FALTA"));
            }
            void nuiDestroy(const std::string& r) override { nuiLog.push_back("destroy " + r); }
            void nuiSend(const std::string& r, const std::string& j) override { nuiLog.push_back("send " + r + " " + j); }
            void nuiFocus(const std::string& r, bool f, bool c) override { nuiLog.push_back("focus " + r + " " + std::to_string(f) + std::to_string(c)); }
            bool nuiHas(const std::string& s) {
                for (auto& l : nuiLog)
                    if (l == s) return true;
                return false;
            }
        } host;
        Client c;
        TestGame g;
        host.c = &c;
        Logs logs;
        fs::path cache = tmpRoot() / "cache";
        lvscript::ClientResources cr(host, cache.string(), [&](const std::string& s) { logs.add(s); });
        std::string err;
        CHECK(c.connect("127.0.0.1", h.port, "Baixador", &err));
        CHECK(pumpUntil(c, g, [&] { return c.status() == Client::Status::Connected; }));
        cr.sync(c.serverAddress());
        CHECK(pumpUntil(c, g, [&] { cr.poll(nowMs()); return cr.running().size() == 3; }, 8000));
        auto pr = cr.progress();
        CHECK(pr.error.empty() && pr.filesDone == 8 && pr.bytesDone == pr.bytesTotal);
        // NUI: a página foi criada antes dos scripts, e o SendNUIMessage do início chegou
        CHECK(host.nuiHas("create nui html/index.html existe"));
        CHECK(host.nuiHas("send nui {\"action\":\"iniciou\",\"lista\":[1,2]}"));
        // fetch da página -> RegisterNUICallback -> cb (depois de um Wait)
        std::string replyJson;
        bool replyOk = false, replied = false;
        cr.nuiCallback("nui", "comprar", R"({"item":"pizza","qtd":3})", [&](bool ok, const std::string& j) { replied = true, replyOk = ok, replyJson = j; });
        CHECK(logs.has("comprar\tpizza\t3") && !replied);
        CHECK(pumpUntil(c, g, [&] { cr.poll(nowMs()); return replied; }));
        CHECK(replyOk && json::parse(replyJson) == json({{"ok", true}, {"total", 15}}));
        bool notOk = true;
        cr.nuiCallback("nui", "naoexiste", "{}", [&](bool ok, const std::string&) { notOk = ok; });
        CHECK(!notOk);
        CHECK(cr.runLocalCommand("/abrirmenu") && host.nuiHas("focus nui 11") && cr.nuiFocused());
        CHECK(cr.runLocalCommand("/fecharmenu") && host.nuiHas("focus nui 00") && !cr.nuiFocused());
        CHECK(logs.has("cliente\t42"));
        std::string key = c.serverAddress().str();
        std::replace(key.begin(), key.end(), ':', '_');
        CHECK(slurp(cache / key / "base" / "stream" / "carro.yft").size() == 70000);
        CHECK(cr.runLocalCommand("/local teste"));
        CHECK(logs.has("comando local\tteste"));
        CHECK(!cr.runLocalCommand("/spawn"));
        // blips: AddBlipForCoord + SetBlip* + nome FiveM vão para o host; RemoveBlip e o GPS também
        CHECK(cr.runLocalCommand("/blip"));
        CHECK(logs.has("blips\t1\t2\ttrue\t-2395.5") && logs.has("depois\tfalse"));
        CHECK(!host.blipLog.empty() && host.blipLog.back() == "gps 1 10 20");
        CHECK(std::find(host.blipLog.begin(), host.blipLog.end(), "set 1 -2395.50 -3500.00 9.25 73 3 0.8 Loja de roupas") != host.blipLog.end());
        CHECK(std::find(host.blipLog.begin(), host.blipLog.end(), "remove 2") != host.blipLog.end());
        CHECK(cr.blipCount() == 1);
        // evento do servidor chega ao script de cliente
        c.sendEvent("base:ping", "[5]");
        CHECK(pumpUntil(c, g, [&] {
            if (auto a = g.eventArgs("base:pong"); !a.empty()) cr.onServerEvent("base:pong", json::parse(a));
            return logs.has("pong no cliente\t10");
        }));
        // chat:addMessage disparado localmente
        cr.triggerLocal("chat:addMessage", json::array({{{"args", {"Sistema", "olá"}}}}));
        CHECK(!host.chat.empty() && host.chat.back() == "Sistema: olá");
        // segunda vez: tudo vem do cache (arquivo adulterado é baixado de novo)
        writeFile(cache / key / "base" / "html" / "index.html", "adulterado");
        cr.sync(c.serverAddress());
        CHECK(pumpUntil(c, g, [&] { cr.poll(nowMs()); return !cr.progress().busy && cr.running().size() == 3 && host.nuiHas("destroy nui"); }, 8000));
        CHECK(slurp(cache / key / "base" / "html" / "index.html") == "<h1>oi</h1>");
        CHECK(cr.blipCount() == 0 && std::find(host.blipLog.begin(), host.blipLog.end(), "remove 1") != host.blipLog.end()); // reinício tira os blips
        c.disconnect();
    });
}

int main() {
#ifdef _WIN32
    SetConsoleOutputCP(65001);
#endif
    runtimeTests();
    serverTests();
    std::error_code ec;
    fs::remove_all(tmpRoot(), ec);
    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
