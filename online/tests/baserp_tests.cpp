// Teste da base RP (server-data/base-rp): sobe o servidor de verdade com rp-base e rp-exemplo, conecta clientes reais
// por UDP e passa por whitelist (deferrals), personagens, HUD, inventário, banco, admin, chat, banimento e salvamento.
// Rode da raiz do repositório: ./build-linux/baserp_tests
#include "../net/client.h"
#include "../net/license.h"
#include "../server/server.h"
#include "lauxlib.h"
#include "lua.h"
#include "lualib.h"
#include <nlohmann/json.hpp>

#include <atomic>
#include <chrono>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <functional>
#include <mutex>
#include <sstream>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

using namespace lvnet;
namespace fs = std::filesystem;

static int passed = 0, failed = 0;
static constexpr uint16_t kTeleportFlag = 2; // igual ao do servidor: bit1 de flags avisa um teleporte legítimo
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)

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

struct Harness {
    Logs logs;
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
        server->shutdown();
    }
};

struct Game : IGameAdapter {
    PlayerState me;
    std::vector<std::string> ev; // "nome argsJson"
    std::vector<std::string> chat;
    int vehicles = 0;
    std::string bye;
    bool getLocalPlayer(PlayerState& out) override { out = me; return true; }
    void onPlayerJoined(uint16_t, const std::string&, const PlayerState&) override {}
    void onPlayerUpdate(uint16_t, const PlayerState&) override {}
    void onPlayerLeft(uint16_t) override {}
    void onChat(uint16_t, const std::string& name, const std::string& text) override { chat.push_back(name + ": " + text); }
    void onEntityCreated(uint16_t, EntityKind k, const std::string&, const PlayerState&) override { vehicles += k == EntityKind::Vehicle; }
    void onEntityRemoved(uint16_t) override {}
    void onDisconnected(const std::string& why) override { bye = why; }
    void onServerEvent(const std::string& n, const std::string& a) override { ev.push_back(n + " " + a); }
    bool got(const std::string& s) {
        for (auto& e : ev)
            if (e.find(s) != std::string::npos) return true;
        for (auto& c : chat)
            if (c.find(s) != std::string::npos) return true;
        return false;
    }
};

struct Player {
    Client c;
    Game g;
    void pump() { c.update(&g); }
};

template <class C>
static bool until(std::vector<Player*> ps, C cond, int ms = 4000) {
    auto end = std::chrono::steady_clock::now() + std::chrono::milliseconds(ms);
    while (std::chrono::steady_clock::now() < end) {
        for (auto* p : ps) p->pump();
        if (cond()) return true;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    return false;
}

static void join(Harness& h, Player& p, const char* name, const std::string& license = "") {
    std::string err;
    p.c.license = license;
    CHECK(p.c.connect("127.0.0.1", h.port, name, &err));
    CHECK(until({&p}, [&] { return p.c.status() == Client::Status::Connected; }));
}

// manda um comando e espera o texto aparecer para o jogador
static bool cmd(Player& p, const std::string& line, const std::string& expect, std::vector<Player*> others = {}) {
    p.c.sendChat(line);
    others.push_back(&p);
    return until(others, [&] { return p.g.got(expect); });
}

template <class F>
static void test(const char* name, Harness* h, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) {
        failed++;
        printf("FAIL - %s: %s\n", name, e.what());
        if (h) printf("  log do servidor:\n%s", h->logs.dump().c_str());
    }
    fflush(stdout);
}

// regras puras: config.lua + shared/regras.lua + server/db.lua (com arquivos falsos) + online/tests/rp_regras_test.lua
static std::string regrasPuras(const fs::path& base) {
    lua_State* L = luaL_newstate();
    luaL_openlibs(L);
    const char* stubs = R"LUA(
ARQUIVOS, FALHA_GRAVAR = {}, false
function GetCurrentResourceName() return 'rp-base' end
function LoadResourceFile(_, p) return ARQUIVOS[p] end
function SaveResourceFile(_, p, txt) if FALHA_GRAVAR then return false end ARQUIVOS[p] = txt return true end
local function enc(v)
  local t = type(v)
  if t == 'table' then
    local o = {}
    for k, x in pairs(v) do o[#o + 1] = string.format('%q', tostring(k)) .. ':' .. enc(x) end
    table.sort(o)
    return '{' .. table.concat(o, ',') .. '}'
  elseif t == 'string' then return string.format('%q', v)
  elseif t == 'number' then return (math.type(v) == 'integer' or v ~= math.floor(v)) and tostring(v) or tostring(math.tointeger(v))
  else return tostring(v) end
end
json = { encode = enc, decode = function() return nil end }
)LUA";
    std::string out;
    if (luaL_dostring(L, stubs) != LUA_OK) out = std::string("erro: ") + lua_tostring(L, -1);
    for (auto f : {base / "config.lua", base / "shared" / "regras.lua", base / "server" / "db.lua", fs::path("online/tests/rp_regras_test.lua")}) {
        if (!out.empty()) break;
        if (luaL_dofile(L, f.string().c_str()) != LUA_OK) { out = std::string("erro: ") + lua_tostring(L, -1); break; }
        if (lua_isstring(L, -1)) out = lua_tostring(L, -1);
    }
    // os outros arquivos só precisam compilar aqui (rodam no servidor/cliente de verdade)
    for (auto f : {"client/main.lua", "server/core.lua", "server/conexao.lua", "server/personagens.lua", "server/status.lua",
                   "server/inventario.lua", "server/banco.lua", "server/admin.lua", "server/chat.lua", "server/inicio.lua"})
        if (out.empty() && luaL_loadfile(L, (base / f).string().c_str()) != LUA_OK) out = std::string("erro: ") + lua_tostring(L, -1);
    lua_close(L);
    return out;
}

// conexão que o servidor recusa (deferrals.done com motivo)
static bool recusado(Harness& h, Player& p, const char* name, const std::string& motivo) {
    std::string err;
    p.c.license = "";
    if (!p.c.connect("127.0.0.1", h.port, name, &err)) return false;
    if (!until({&p}, [&] { return p.c.status() == Client::Status::Disconnected; }, 6000)) return false;
    return h.logs.has(motivo) || p.g.bye.find(motivo) != std::string::npos;
}

// põe o jogador num lugar (com "sync": 2 só o servidor teleporta)
static void por(Harness& h, Player& p, float x, float y, float z, std::vector<Player*> todos) {
    h.server->teleportPlayer(p.c.myId(), x, y, z, 0);
    p.g.me.x = x, p.g.me.y = y, p.g.me.z = z, p.g.me.flags = kTeleportFlag;
    until(todos, [] { return false; }, 400);
}

static bool ev(Player& p, const std::string& nome, const std::string& args, const std::string& espera, std::vector<Player*> outros = {}) {
    p.c.sendEvent(nome, args);
    outros.push_back(&p);
    return until(outros, [&] { return p.g.got(espera); });
}

int main(int argc, char** argv) {
#ifdef _WIN32
    SetConsoleOutputCP(65001);
#endif
    fs::path src = argc > 1 ? argv[1] : "server-data/base-rp";
    if (!fs::exists(src / "server.json")) {
        printf("não achei %s/server.json: rode da raiz do repositório ou passe a pasta\n", src.string().c_str());
        return 1;
    }
    fs::path base = src / "resources" / "[rp]" / "rp-base";
    test("regras puras e camada de dados (rp_regras_test.lua)", nullptr, [&] {
        std::string r = regrasPuras(base);
        if (!r.empty()) throw std::runtime_error(r);
    });

    fs::path tmp = fs::temp_directory_path() / ("baserp-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    fs::create_directories(tmp);
    fs::copy(src, tmp, fs::copy_options::recursive);
    fs::path dados = tmp / "resources" / "[rp]" / "rp-base" / "dados";
    std::error_code ec;
    for (auto& e : fs::directory_iterator(dados))
        if (e.path().extension() == ".json") fs::remove(e.path(), ec);

    std::string err;
    lvserver::Config cfg = lvserver::Config::load((tmp / "server.json").string(), &err);
    if (!err.empty()) { printf("server.json: %s\n", err.c_str()); return 1; }
    cfg.requiredClient.clear();
    cfg.resourcesDir = (tmp / "resources").string();
    cfg.tickRate = 60;
    cfg.chatBurst = 1000;
    cfg.convars["idioma"] = "pt"; // as mensagens conferidas estão em português (o padrão do servidor é inglês)
    cfg.kvpDir = (tmp / "kvp").string();

    {
        Harness h(cfg);
        Player chefe, ze, x;
        test("server.json da base RP sobe rp-base e rp-exemplo sem erro", &h, [&] {
            CHECK(cfg.platform);
            CHECK((cfg.admins == std::vector<std::string>{"Oliveira", "Reflexo"}));
            CHECK(h.logs.has("rp-base carregado: 4 grupos, 7 itens, 2 bancos, 0 contas, 0 personagens, whitelist ligada"));
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        test("whitelist: admin entra direto; novo fica pendente e o console aprova", &h, [&] {
            join(h, chefe, "Oliveira"); // está em "admins" do server.json: nunca fica preso na whitelist
            CHECK(until({}, [&] { return h.logs.has("Oliveira é admin: whitelist aprovada sozinha"); }));
            CHECK(until({&chefe}, [&] { return chefe.g.got("rp:personagens [{") && chefe.g.got("\"max\":3"); }));
            Player bia;
            CHECK(recusado(h, bia, "Bia", "pedido nº 2"));
            CHECK(h.logs.has("pedido de whitelist nº 2 de Bia"));
            h.server->console("aprovar 2");
            CHECK(until({&chefe}, [&] { return h.logs.has("whitelist nº 2 (Bia) aprovada por console"); }));
            Player bia2;
            join(h, bia2, "Bia");
            CHECK(until({&bia2, &chefe}, [&] { return bia2.g.got("rp:personagens [{"); }));
            bia2.c.disconnect();
        });
        test("personagem: valida, cria, nasce no spawn do config e recebe HUD", &h, [&] {
            CHECK(ev(chefe, "rp:criarPersonagem", R"([{"nome":"An4","sobrenome":"Silva","idade":30,"sexo":"F"}])", "só com letras"));
            CHECK(ev(chefe, "rp:criarPersonagem", R"([{"nome":"Ana","sobrenome":"Silva","idade":12,"sexo":"F"}])", "Idade entre 18 e 90"));
            CHECK(ev(chefe, "rp:criarPersonagem", R"([{"nome":"Ana","sobrenome":"Silva","idade":30,"sexo":"F"}])", "rp:entrou"));
            CHECK(until({&chefe}, [&] { return chefe.g.got("__lv:teleport") && chefe.g.got("__lv:teleport [-59.3"); }));
            CHECK(until({&chefe}, [&] { return chefe.g.got("rp:hud") && chefe.g.got("\"carteira\":500") && chefe.g.got("\"fome\":100"); }));
            CHECK(chefe.g.got("Bem-vindo, Ana Silva."));
            CHECK(ev(chefe, "rp:criarPersonagem", R"([{"nome":"Bia","sobrenome":"Silva","idade":30,"sexo":"F"}])", "Você já está jogando"));
        });
        test("admin aprova pelo chat; quem não é admin não usa comando de staff", &h, [&] {
            CHECK(recusado(h, ze, "Zeca", "pedido nº 3"));
            CHECK(cmd(chefe, "/pendentes", "nº 3 Zeca"));
            CHECK(cmd(chefe, "/aprovar 3", "Whitelist nº 3 (Zeca) aprovada"));
            ze.g = Game{};
            join(h, ze, "Zeca");
            CHECK(ev(ze, "rp:criarPersonagem", R"([{"nome":"José","sobrenome":"Souza","idade":40,"sexo":"M"}])", "rp:entrou", {&chefe}));
            CHECK(cmd(ze, "/daritem 1 agua 1", "Você não tem permissão", {&chefe}));
            CHECK(cmd(ze, "/aprovar 1", "Você não tem permissão", {&chefe}));
        });
        std::string idZe, idChefe;
        test("admin: daritem, dardinheiro, grupo, tp, car, anunciar, tpm; exports no rp-exemplo", &h, [&] {
            idZe = std::to_string(ze.c.myId()), idChefe = std::to_string(chefe.c.myId());
            CHECK(cmd(chefe, "/daritem " + idZe + " agua 3", "Item entregue", {&ze}));
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("Recebeu 3x Água"); }));
            CHECK(cmd(chefe, "/daritem " + idZe + " pizza 1", "Uso: /daritem", {&ze}));
            CHECK(cmd(chefe, "/dardinheiro " + idZe + " 1000", "Agora: carteira $ 1.500, banco $ 2.000", {&ze}));
            CHECK(cmd(chefe, "/grupo " + idZe + " policia", "Grupo alterado", {&ze}));
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("Você entrou em: Polícia"); }));
            CHECK(cmd(ze, "/meusdados", "José Souza · conta #3 · passaporte #2 · carteira 1500 · banco 2000 · polícia: sim", {&chefe}));
            CHECK(cmd(chefe, "/car carroteste", "Veículo carroteste criado", {&ze}));
            CHECK(until({&chefe, &ze}, [&] { return chefe.g.vehicles == 1; }));
            CHECK(cmd(chefe, "/tp 10 20 30", "Teleportado para 10.0 20.0 30.0", {&ze}));
            CHECK(cmd(chefe, "/tpm", "dev = 1", {&ze}));
            CHECK(cmd(chefe, "/anunciar Servidor reinicia as 20h", "rp:anuncio", {&ze}));
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("Servidor reinicia as 20h"); }));
            CHECK(cmd(chefe, "/curar " + idZe, "Curado", {&ze}));
        });
        test("inventário: abrir, usar, não-usável, dar perto, largar e pegar do chão", &h, [&] {
            por(h, ze, -59.35f, -1873.96f, 5.0f, {&ze, &chefe});
            por(h, chefe, -58.5f, -1873.5f, 5.0f, {&ze, &chefe});
            CHECK(ev(ze, "rp:inv:abrir", "[]", "\"abrir\":true", {&chefe}));
            CHECK(ze.g.got("\"nome\":\"Água\",\"qtd\":5") || ze.g.got("\"qtd\":5"));
            CHECK(ze.g.got("\"nome\":\"Ana Silva\"")); // chefe aparece em "perto"
            CHECK(ev(ze, "rp:inv:usar", R"(["agua"])", "Usou Água.", {&chefe}));
            CHECK(ev(ze, "rp:inv:usar", R"(["documento"])", "Esse item não dá para usar", {&chefe}));
            CHECK(ev(ze, "rp:inv:dar", "[\"agua\",1," + idChefe + "]", "Entregou 1x Água", {&chefe}));
            CHECK(until({&ze, &chefe}, [&] { return chefe.g.got("Recebeu 1x Água de José Souza"); }));
            CHECK(ev(ze, "rp:inv:dar", "[\"agua\",99," + idChefe + "]", "Você não tem tudo isso", {&chefe}));
            CHECK(ev(ze, "rp:inv:largar", R"(["sanduiche",2])", "Largou 2x Sanduíche", {&chefe}));
            CHECK(ev(chefe, "rp:inv:pegar", "[1]", "Pegou 2x Sanduíche", {&ze}));
            CHECK(ev(ze, "rp:inv:pegar", "[1]", "Não tem mais nada aí", {&chefe}));
        });
        test("banco: só perto do ponto; depositar, sacar, transferir e extrato", &h, [&] {
            CHECK(ev(ze, "rp:banco:abrir", "[]", "Nenhum banco aqui perto", {&chefe}));
            por(h, ze, -37.51f, -1852.50f, 4.82f, {&ze, &chefe});
            CHECK(ev(ze, "rp:banco:abrir", "[]", "\"agencia\":\"Banco Central\"", {&chefe}));
            CHECK(ev(ze, "rp:banco:depositar", "[100]", "Depositou $ 100.", {&chefe}));
            CHECK(ev(ze, "rp:banco:sacar", "[999999]", "Saldo insuficiente", {&chefe}));
            CHECK(ev(ze, "rp:banco:depositar", "[-5]", "Valor inválido", {&chefe}));
            CHECK(ev(ze, "rp:banco:transferir", "[1,50]", "Transferiu $ 50 para Ana Silva", {&chefe}));
            CHECK(until({&ze, &chefe}, [&] { return chefe.g.got("Recebeu $ 50 de José Souza"); }));
            CHECK(ev(ze, "rp:banco:transferir", "[999,50]", "Conta não encontrada", {&chefe}));
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("Para Ana Silva (#1)") && ze.g.got("\"banco\":2050"); }));
            por(h, ze, 0, 0, 5, {&ze, &chefe});
            CHECK(ev(ze, "rp:banco:sacar", "[10]", "Você saiu do banco", {&chefe}));
        });
        test("chat: /me perto, /ooc para todos, /a só staff", &h, [&] {
            por(h, ze, -59.35f, -1873.96f, 5.0f, {&ze, &chefe});
            por(h, chefe, -58.5f, -1873.5f, 5.0f, {&ze, &chefe});
            chefe.c.sendChat("/me acena");
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("* Ana Silva\",\"acena"); }));
            por(h, ze, 400, 20, 30, {&ze, &chefe});
            chefe.c.sendChat("/me cochicha");
            chefe.c.sendChat("/ooc alguem ai");
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("[OOC] Ana Silva\",\"alguem ai"); }));
            CHECK(!ze.g.got("cochicha"));
            CHECK(cmd(chefe, "/a reuniao da staff", "[STAFF] Oliveira", {&ze}));
            CHECK(cmd(ze, "/a oi", "Você não tem permissão", {&chefe}));
        });
        test("banimento: /banir derruba e barra; /desbanir libera", &h, [&] {
            chefe.c.sendChat("/banir " + idZe + " 0 teste de ban");
            CHECK(until({&ze, &chefe}, [&] { return ze.c.status() == Client::Status::Disconnected; }));
            CHECK(h.logs.has("usuário #3 banido por Oliveira: teste de ban"));
            Player ze2;
            CHECK(recusado(h, ze2, "Zeca", "Você está banido para sempre. Motivo: teste de ban"));
            CHECK(cmd(chefe, "/banidos", "#3 teste de ban"));
            CHECK(cmd(chefe, "/desbanir 3", "Usuário #3 desbanido"));
            Player ze3;
            join(h, ze3, "Zeca");
            CHECK(until({&ze3, &chefe}, [&] { return ze3.g.got("\"nome\":\"José\""); }));
            ze3.c.disconnect();
            CHECK(cmd(chefe, "/salvarbase", "Dados gravados"));
            CHECK(fs::exists(dados / "personagens.json") && fs::exists(dados / "bancos.json") && fs::exists(dados / "whitelist.json"));
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        chefe.c.disconnect();
        until({}, [] { return false; }, 300);
    }
    {
        // a Ana "caiu do mapa": posição de limbo escrita à mão no arquivo (a base nunca grava isso)
        std::ifstream in(dados / "personagens.json");
        nlohmann::json pj = nlohmann::json::parse(in, nullptr, false);
        in.close();
        if (!pj.is_discarded() && pj.contains("1")) pj["1"]["posicao"] = {{"x", -490.7}, {"y", -1813.4}, {"z", -309.5}, {"heading", 0}};
        std::ofstream(dados / "personagens.json") << pj.dump();
    }
    {
        Harness h(cfg);
        Player chefe;
        test("depois de reiniciar: conta, whitelist, dinheiro, itens e grupo voltam; limbo não é usado", &h, [&] {
            CHECK(h.logs.has("3 contas, 2 personagens"));
            join(h, chefe, "Oliveira");
            CHECK(until({&chefe}, [&] { return chefe.g.got("rp:personagens") && chefe.g.got("\"nome\":\"Ana\""); }));
            CHECK(ev(chefe, "rp:escolherPersonagem", "[2]", "Personagem não encontrado"));
            CHECK(ev(chefe, "rp:escolherPersonagem", "[1]", "Bem-vindo, Ana Silva."));
            CHECK(h.logs.has("posição salva de #1 era ruim"));
            CHECK(!chefe.g.got("-309.5"));
            CHECK(until({&chefe}, [&] { return chefe.g.got("__lv:teleport") && chefe.g.got("__lv:teleport [-59.3"); }));
            CHECK(until({&chefe}, [&] { return chefe.g.got("\"banco\":2050"); }));
            CHECK(ev(chefe, "rp:inv:abrir", "[]", "Sanduíche"));
            CHECK(chefe.g.got("\"qtd\":3")); // 2 iniciais + 1 recebida = água 3
            CHECK(cmd(chefe, "/meusdados", "Ana Silva · conta #1 · passaporte #1"));
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        chefe.c.disconnect();
    }
    {
        std::ifstream in(dados / "personagens.json");
        std::stringstream ss;
        ss << in.rdbuf();
        test("arquivo de personagens nunca guarda z abaixo de -60", nullptr, [&] { CHECK(ss.str().find("-309") == std::string::npos); });
    }
    fs::remove_all(tmp, ec);
    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
