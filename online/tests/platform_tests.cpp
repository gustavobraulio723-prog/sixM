// Testes da API de plataforma (platform.h) rodando recursos sem jogo, no Linux/Windows:
// server.cfg, state bags, KVP, convars replicados, ACE, deferrals, routing buckets, HTTP (entrada e saída),
// loadscreen no índice, e os recursos de exemplo de docs/examples.
// Uso: platform_tests [pasta docs/examples]
#include "../net/client.h"
#include "../server/resources.h"
#include "../server/server.h"

#ifndef _WIN32
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

#include <atomic>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <stdexcept>
#include <thread>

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

static fs::path root() {
    static fs::path p = fs::temp_directory_path() / ("multisix-platform-" + std::to_string(nowMs()));
    return p;
}

static void writeFile(const fs::path& p, const std::string& s) {
    fs::create_directories(p.parent_path());
    std::ofstream(p, std::ios::binary) << s;
}

struct Logs {
    std::mutex m;
    std::vector<std::string> v;
    void add(const std::string& s) { std::lock_guard l(m); v.push_back(s); }
    bool has(const std::string& n) {
        std::lock_guard l(m);
        for (auto& s : v)
            if (s.find(n) != std::string::npos) return true;
        return false;
    }
    std::string dump() {
        std::lock_guard l(m);
        std::string o;
        for (auto& s : v) o += "    " + s + "\n";
        return o;
    }
};

struct Harness {
    Logs logs;
    std::unique_ptr<lvserver::Server> server;
    std::atomic<bool> stop{false};
    std::thread th;
    uint16_t port = 0;
    explicit Harness(lvserver::Config cfg) {
        cfg.port = 0;
        cfg.accountsFile = "";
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
    bool waitLog(const std::string& s, int ms = 3000) {
        for (int64_t end = nowMs() + ms; nowMs() < end;) {
            if (logs.has(s)) return true;
            std::this_thread::sleep_for(std::chrono::milliseconds(10));
        }
        return false;
    }
};

struct Game : IGameAdapter {
    std::vector<std::pair<std::string, std::string>> events;
    std::string reason;
    bool getLocalPlayer(PlayerState& out) override { out = {}; return true; }
    void onPlayerJoined(uint16_t, const std::string&, const PlayerState&) override {}
    void onPlayerUpdate(uint16_t, const PlayerState&) override {}
    void onPlayerLeft(uint16_t) override {}
    void onDisconnected(const std::string& r) override { reason = r; }
    void onServerEvent(const std::string& n, const std::string& a) override { events.push_back({n, a}); }
    std::string args(const std::string& n) {
        for (auto& [k, v] : events)
            if (k == n) return v;
        return "";
    }
};

template <class C>
static bool pump(Client& c, Game& g, C cond, int ms = 5000) {
    for (int64_t end = nowMs() + ms; nowMs() < end;) {
        c.update(&g);
        if (cond()) return true;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    return false;
}

static std::string httpGet(uint16_t port, const std::string& path) {
    Address a;
    Address::resolve("127.0.0.1", port, a);
    return httpGetPlain(a, path, 5000, 1u << 20);
}

static void makeResources(const fs::path& d) {
    writeFile(d / "plat" / "fxmanifest.lua", "fx_version 'cerulean'\ngame 'gta6'\nserver_script 'server.lua'\nloadscreen 'tela.json'\nloadscreen_manual_shutdown 'yes'\n");
    writeFile(d / "plat" / "tela.json", R"({"title":"T"})");
    writeFile(d / "plat" / "server.lua", R"LUA(
mudancas = {}
AddStateBagChangeHandler('', '', function(bag, key, value) mudancas[#mudancas + 1] = bag .. '.' .. key .. '=' .. tostring(value) end)
GlobalState.hora = 12
Player(7).state:set('emprego', 'taxi', true)
print('bag:' .. tostring(GlobalState.hora) .. ':' .. tostring(Player(7).state.emprego))
local n = GetResourceKvpInt('inicios') + 1
SetResourceKvpInt('inicios', n)
SetResourceKvp('nome', 'multisix')
print('kvp:' .. n .. ':' .. GetResourceKvpString('nome'))
local h = StartFindKvp('ini') print('find:' .. tostring(FindKvp(h)) .. ':' .. tostring(FindKvp(h))) EndFindKvp(h)
SetConvarReplicated('modo', 'rp')
print('convar:' .. GetConvar('modo', '?') .. ':' .. tostring(GetConvarBool('liga', false)) .. ':' .. GetConvarFloat('fator', 1.5))
SetHttpHandler(function(req, res)
    res.writeHead(200, { ['X-Teste'] = 'sim' })
    res.send(req.method .. ' ' .. req.path .. (req.body ~= '' and (' [' .. req.body .. '|' .. tostring(req.headers['Content-Type']) .. ']') or ''))
end)
AddEventHandler('playerConnecting', function(name, setKickReason, deferrals)
    local src = source
    if name == 'Banido' then setKickReason('Você não pode entrar') CancelEvent() return end
    deferrals.defer()
    Wait(300)
    deferrals.update('conferindo ' .. name)
    Wait(300)
    if name == 'Tarde' then deferrals.done('Lista cheia') else
        print('ids:' .. tostring(GetPlayerIdentifiers(src)[1]) .. ':' .. tostring(GetPlayerName(src)))
        deferrals.done()
    end
end)
AddEventHandler('playerJoining', function()
    SetPlayerRoutingBucket(source, 3)
    print('bucket:' .. tostring(GetPlayerRoutingBucket(source)))
end)
RegisterCommand('vertudo', function(src) print('vertudo por ' .. src) end, true)
RegisterCommand('fetch', function(_, args)
    PerformHttpRequest(args[1], function(status, body, headers, err)
        print('http:' .. tostring(status) .. ':' .. tostring(body and #body or 0) .. ':' .. tostring(err))
    end, 'GET', '', {})
end, true)
CreateThread(function() Wait(50) print('mudancas:' .. table.concat(mudancas, ',')) end)
)LUA");
}

int main(int argc, char** argv) {
    fs::path examples = argc > 1 ? fs::path(argv[1]) : fs::path("docs/examples");
    fs::path dir = root() / "resources";
    makeResources(dir);
    fs::path cfgFile = root() / "server.cfg";
    writeFile(cfgFile, "# teste\nendpoint_add_udp \"0.0.0.0:30555\"\nsv_hostname \"Servidor de Teste\"\nsv_maxclients 10\nset liga true\n"
                       "setr fator 2.5\nsetr sixm_cru 1\nset resources_dir \"" + dir.string() + "\"\nresources_dir \"" + dir.string() + "\"\n"
                       "add_ace group.admin command.vertudo allow\nadd_principal identifier.name:Chefe group.admin\nensure plat\n");

    lvserver::Config cfg;
    test("server.cfg: hostname, maxclients, porta, set/setr, ensure, ACE", [&] {
        std::string err;
        cfg = lvserver::Config::loadCfg(cfgFile.string(), &err);
        CHECK(err.empty());
        CHECK(cfg.platform);
        CHECK(cfg.name == "Servidor de Teste" && cfg.maxPlayers == 10 && cfg.port == 30555);
        CHECK(cfg.convars["liga"] == "true" && cfg.convars["fator"] == "2.5");
        CHECK(cfg.replicatedConvars.count("fator") && !cfg.replicatedConvars.count("liga"));
        CHECK(cfg.resources.size() == 1 && cfg.resources[0] == "plat");
        CHECK(cfg.admin.principals["name:Chefe"] == "admin");
        CHECK(cfg.game["cru"] == "1"); // setr sixm_cru 1 -> config do mundo do cliente
        cfg.resourcesDir = dir.string();
        cfg.kvpDir = (root() / "kvp").string();
        cfg.tickRate = 60;
    });

    test("plataforma desligada por padrão: nada de GlobalState no server.json antigo", [&] {
        lvserver::Config c;
        CHECK(!c.platform);
        lvserver::Config off = cfg;
        off.platform = false;
        Harness h(off);
        bool seen = h.waitLog("nil value (global 'AddStateBagChangeHandler')");
        if (!seen) throw std::runtime_error("log:\n" + h.logs.dump());
    });

    test("state bags, change handler, KVP, convars, find", [&] {
        Harness h(cfg);
        CHECK(h.waitLog("bag:12:taxi"));
        CHECK(h.waitLog("kvp:1:multisix"));
        CHECK(h.waitLog("find:inicios:nil"));
        CHECK(h.waitLog("convar:rp:true:2.5"));
        CHECK(h.waitLog("mudancas:global.hora=12,player:7.emprego=taxi"));
    });

    test("KVP sobrevive a reinício do servidor", [&] {
        Harness h(cfg);
        CHECK(h.waitLog("kvp:2:multisix")); // 1 no teste anterior (o servidor sem plataforma não roda KVP)
    });

    test("console: setr replica, add_ace/test_ace", [&] {
        Harness h(cfg);
        CHECK(h.server->console("setr clima chuva") == "clima = chuva");
        CHECK(h.server->console("test_ace identifier.name:Chefe command.vertudo").find("allow") != std::string::npos);
        CHECK(h.server->console("test_ace identifier.name:Outro command.vertudo").find("deny") != std::string::npos);
        CHECK(h.server->console("add_ace group.user command.vertudo allow").find("ok") != std::string::npos);
        CHECK(h.server->console("test_ace identifier.name:Outro command.vertudo").find("allow") != std::string::npos);
        json cv = json::parse(httpGet(h.port, "/convars.json"));
        CHECK(cv["clima"] == "chuva" && cv["fator"] == "2.5" && cv["sixm_cru"] == "1" && cv["modo"] == "rp" && !cv.contains("liga"));
    });

    test("loadscreen no resources.json", [&] {
        Harness h(cfg);
        json idx = json::parse(httpGet(h.port, "/resources.json"));
        CHECK(idx["loadscreen"]["resource"] == "plat" && idx["loadscreen"]["file"] == "tela.json" && idx["loadscreen"]["manualShutdown"] == true);
        CHECK(httpGet(h.port, "/files/plat/tela.json").find("\"T\"") != std::string::npos);
    });

    test("SetHttpHandler e PerformHttpRequest (http://)", [&] {
        Harness h(cfg);
        CHECK(h.waitLog("bag:12"));
        Address a;
        Address::resolve("127.0.0.1", h.port, a);
        std::string r = httpGetPlain(a, "/plat/ping?x=1", 5000);
        CHECK(r == "GET /ping?x=1");
        h.server->console("fetch http://127.0.0.1:" + std::to_string(h.port) + "/info.json");
        CHECK(h.waitLog("http:200:"));
        h.server->console("fetch https://127.0.0.1:1/");
        CHECK(h.waitLog("http:0:0:a requisição https falhou") || h.waitLog("http:0:0:https:// precisa do programa curl"));
#ifndef _WIN32
        // POST com corpo para o SetHttpHandler (socket cru)
        std::string raw = "POST /plat/dados HTTP/1.0\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"a\":12345}";
        {
            int s = (int)socket(AF_INET, SOCK_STREAM, 0);
            sockaddr_in sa{};
            sa.sin_family = AF_INET;
            sa.sin_port = htons(h.port);
            sa.sin_addr.s_addr = htonl(0x7F000001);
            CHECK(connect(s, (sockaddr*)&sa, sizeof sa) == 0);
            send(s, raw.data(), raw.size(), 0);
            std::string resp;
            char buf[4096];
            for (int n; (n = (int)recv(s, buf, sizeof buf, 0)) > 0;) resp.append(buf, n);
            close(s);
            CHECK(resp.find("POST /dados [{\"a\":12345}|application/json]") != std::string::npos);
        }
#endif
        h.server->console("fetch http://127.0.0.1:1/");
        CHECK(h.waitLog("http:0:0:não consegui conectar"));
    });

    test("deferrals: espera, aceita, recusa; buckets ao entrar", [&] {
        Harness h(cfg);
        std::string err;
        Game g1;
        Client c1;
        CHECK(c1.connect("127.0.0.1", h.port, "Banido", &err));
        CHECK(pump(c1, g1, [&] { return c1.status() == Client::Status::Disconnected; }));
        CHECK(h.logs.has("Você não pode entrar"));
        Game g2;
        Client c2;
        int64_t t0 = nowMs();
        CHECK(c2.connect("127.0.0.1", h.port, "Jogadora", &err));
        CHECK(pump(c2, g2, [&] { return c2.status() == Client::Status::Connected; }, 8000));
        CHECK(nowMs() - t0 >= 550); // esperou os dois Wait(300)
        CHECK(h.waitLog("deferral Jogadora: conferindo Jogadora"));
        CHECK(c2.connectText() == "conferindo Jogadora"); // deferrals.update chegou ao jogador
        CHECK(h.waitLog("ids:name:Jogadora:Jogadora") || h.waitLog("ids:ip:"));
        CHECK(h.waitLog("bucket:3"));
        CHECK(pump(c2, g2, [&] { return !g2.args("__lv:convars").empty() && !g2.args("__lv:sbsync").empty(); }));
        CHECK(g2.args("__lv:convars").find("2.5") != std::string::npos);
        CHECK(g2.args("__lv:sbsync").find("taxi") != std::string::npos);
        Game g3;
        Client c3;
        CHECK(c3.connect("127.0.0.1", h.port, "Tarde", &err));
        CHECK(pump(c3, g3, [&] { return c3.status() == Client::Status::Disconnected; }, 8000));
        CHECK(h.logs.has("Lista cheia"));
    });

    test("recursos de exemplo (docs/examples) iniciam sem erro", [&] {
        if (!fs::exists(examples / "resources")) throw std::runtime_error("pasta de exemplos não achada: " + examples.string());
        std::string err;
        lvserver::Config ex = lvserver::Config::loadCfg((examples / "server.cfg").string(), &err);
        CHECK(err.empty());
        ex.resourcesDir = (examples / "resources").string();
        ex.kvpDir = (root() / "kvp-ex").string();
        ex.resources.push_back("loadscreen-exemplo");
        Harness h(ex);
        CHECK(h.waitLog("hello: servidor pronto"));
        for (auto r : {"hello", "chatcmd", "nui-exemplo", "nui-html", "loadscreen-exemplo"}) CHECK(h.logs.has(std::string("recurso iniciado: ") + r));
        CHECK(!h.logs.has("erro"));
        json idx = json::parse(httpGet(h.port, "/resources.json"));
        bool page = false;
        for (auto& r : idx["resources"]) page |= r["name"] == "nui-html" && r["uiPage"] == "html/index.html";
        CHECK(page);
        CHECK(httpGet(h.port, "/files/nui-html/html/index.html").find("GetParentResourceName") != std::string::npos);
        h.server->console("anuncio teste");
        std::this_thread::sleep_for(std::chrono::milliseconds(100));
        CHECK(!h.logs.has("erro"));
    });

    std::error_code ec;
    fs::remove_all(root(), ec);
    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
