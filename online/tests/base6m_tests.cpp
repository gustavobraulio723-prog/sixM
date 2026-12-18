// Teste do servidor de exemplo server-data/base-6m: sobe o servidor de verdade com o recurso base-6m,
// conecta clientes reais por UDP e passa por identidade, dinheiro, grupos, inventário, garagem, chat, admin e salvamento.
// Rode da raiz do repositório: ./build-linux/base6m_tests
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

// idiomas (docs/dev/locale.lua): en padrão, pt e fr, parâmetros, falta de texto; cópia do recurso igual à oficial
static std::string localePuro(const fs::path& base) {
    lua_State* L = luaL_newstate();
    luaL_openlibs(L);
    std::string out;
    for (auto f : {base / "locale.lua", base / "locales" / "en.lua", base / "locales" / "pt.lua", base / "locales" / "fr.lua",
                   fs::path("online/tests/locale_test.lua")}) {
        if (luaL_dofile(L, f.string().c_str()) != LUA_OK) { out = std::string("erro: ") + lua_tostring(L, -1); break; }
        if (lua_isstring(L, -1)) out = lua_tostring(L, -1);
    }
    lua_close(L);
    auto ler = [](const fs::path& p) { std::ifstream f(p, std::ios::binary); std::stringstream s; s << f.rdbuf(); return s.str(); };
    if (out.empty() && ler(base / "locale.lua") != ler("docs/dev/locale.lua")) out = "locale.lua do base-6m diferente de docs/dev/locale.lua";
    return out;
}

// regras puras da loja de roupas: idiomas (em português) + config.lua + roupas.lua + online/tests/roupas_test.lua num Lua sozinho
static std::string roupasPuras(const fs::path& base) {
    lua_State* L = luaL_newstate();
    luaL_openlibs(L);
    std::string out;
    luaL_dostring(L, "__idioma = function() return 'pt' end");
    for (auto f : {base / "locale.lua", base / "locales" / "en.lua", base / "locales" / "pt.lua", base / "locales" / "fr.lua", base / "config.lua",
                   base / "roupas.lua", fs::path("online/tests/roupas_test.lua")}) {
        if (luaL_dofile(L, f.string().c_str()) != LUA_OK) { out = std::string("erro: ") + lua_tostring(L, -1); break; }
        if (lua_isstring(L, -1)) out = lua_tostring(L, -1);
    }
    // o cliente da loja só precisa compilar (roda no jogo / cliente de teste)
    if (out.empty() && luaL_loadfile(L, (base / "client_roupas.lua").string().c_str()) != LUA_OK) out = std::string("erro: ") + lua_tostring(L, -1);
    lua_close(L);
    return out;
}

int main(int argc, char** argv) {
#ifdef _WIN32
    SetConsoleOutputCP(65001);
#endif
    fs::path src = argc > 1 ? argv[1] : "server-data/base-6m";
    if (!fs::exists(src / "server.json")) {
        printf("não achei %s/server.json: rode da raiz do repositório ou passe a pasta\n", src.string().c_str());
        return 1;
    }
    // cópia numa pasta temporária: o teste não suja os dados do servidor de verdade
    fs::path tmp = fs::temp_directory_path() / ("base6m-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    fs::create_directories(tmp);
    fs::copy(src, tmp, fs::copy_options::recursive);
    std::error_code ec;
    fs::path dados = tmp / "resources" / "[base]" / "base-6m" / "dados";
    fs::remove(dados / "personagens.json", ec);
    fs::remove(dados / "meta.json", ec);

    std::string err;
    lvserver::Config cfg = lvserver::Config::load((tmp / "server.json").string(), &err);
    if (!err.empty()) { printf("server.json: %s\n", err.c_str()); return 1; }
    cfg.requiredClient.clear(); // o bot de teste C++ nao manda build; a versao obrigatoria tem teste proprio (net_tests)
    cfg.resourcesDir = (tmp / "resources").string();
    cfg.admins = {"Chefe"};
    cfg.tickRate = 60;
    cfg.chatBurst = 1000; // o teste manda dezenas de comandos seguidos
    cfg.convars["idioma"] = "pt"; // as mensagens conferidas abaixo estão em português (o padrão do servidor é inglês)

    {
        Harness h(cfg);
        Player chefe, ze;
        test("server.json de exemplo sobe o base-6m sem erro", &h, [&] {
            CHECK(cfg.resources == std::vector<std::string>{"base-6m"});
            CHECK(h.logs.has("carregado: 4 grupos, 5 itens, spawn definido"));
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        test("primeira entrada: pede criação, valida e cria identidade completa", &h, [&] {
            join(h, chefe, "Chefe");
            CHECK(until({&chefe}, [&] { return chefe.g.got("base6m:abrirCriacao") && chefe.g.got("Primeira vez aqui"); }));
            CHECK(cmd(chefe, "/saldo", "Sem personagem"));
            CHECK(cmd(chefe, "/registrar Ana Silva 12", "Idade entre 18 e 90"));
            CHECK(cmd(chefe, "/registrar Ana S1lva 30", "só com letras"));
            CHECK(cmd(chefe, "/registrar Ana Silva 30", "Personagem criado!"));
            CHECK(chefe.g.got("base6m:identidade"));
            CHECK(cmd(chefe, "/rg", "#1 Ana Silva, 30 anos | RG "));
            CHECK(chefe.g.got("| Civil"));
            CHECK(cmd(chefe, "/registrar Outra Pessoa 30", "Você já tem personagem"));
            // spawn definido no config.lua: quem acabou de criar o personagem é levado para lá
            CHECK(until({&chefe}, [&] { return chefe.g.got("__lv:teleport"); }));
        });
        test("dinheiro: carteira, banco, depositar, sacar, pix", &h, [&] {
            join(h, ze, "Zeca");
            CHECK(cmd(ze, "/registrar Jose Souza 40", "Personagem criado!", {&chefe}));
            CHECK(cmd(chefe, "/saldo", "Carteira: $500 | Banco: $5000"));
            CHECK(cmd(chefe, "/depositar 200", "Depositou $200"));
            CHECK(cmd(chefe, "/sacar 50", "Sacou $50"));
            CHECK(cmd(chefe, "/depositar 99999", "Uso: /depositar"));
            CHECK(cmd(chefe, "/pix 2 1000", "Enviou $1000 para #2", {&ze}));
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("Recebeu $1000 de #1"); }));
            CHECK(cmd(ze, "/saldo", "Carteira: $500 | Banco: $6000", {&chefe}));
            chefe.g.ev.clear();
            CHECK(cmd(chefe, "/saldo", "Carteira: $350 | Banco: $4150"));
        });
        test("admin: só quem está em \"admins\"; /money /group /item /car /tp", &h, [&] {
            std::string idZe = std::to_string(ze.c.myId()), idChefe = std::to_string(chefe.c.myId());
            CHECK(cmd(ze, "/money " + idZe + " 999999", "não tem permissão", {&chefe}));
            CHECK(cmd(chefe, "/money " + idZe + " 250", "#2 agora tem carteira $750 banco $6000", {&ze}));
            CHECK(cmd(chefe, "/group " + idZe + " bombeiro", "Uso: /group", {&ze}));
            CHECK(cmd(chefe, "/group " + idZe + " policia", "Grupo alterado", {&ze}));
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("Seu emprego agora: Polícia"); }));
            CHECK(cmd(ze, "/multar 1 150", "Multou #1 em $150", {&chefe}));
            CHECK(cmd(chefe, "/multar 2 150", "Só a polícia pode multar", {&ze}));
            CHECK(cmd(chefe, "/item " + idZe + " algema 2", "Item dado", {&ze}));
            CHECK(cmd(chefe, "/car carroteste guardar", "Veículo carroteste criado", {&ze}));
            CHECK(until({&chefe, &ze}, [&] { return chefe.g.vehicles == 1; }));
            CHECK(cmd(chefe, "/tp 10 20 30", "Teleportado para 10.0 20.0 30.0", {&ze}));
            CHECK(chefe.g.got("__lv:teleport"));
        });
        test("inventário e garagem", &h, [&] {
            CHECK(cmd(ze, "/inv", "2x Algema", {&chefe}));
            CHECK(cmd(ze, "/usar agua", "Usou Água", {&chefe}));
            CHECK(cmd(ze, "/usar pizza", "Você não tem esse item", {&chefe}));
            CHECK(cmd(ze, "/daritem 1 algema 1", "Entregue", {&chefe}));
            CHECK(until({&ze, &chefe}, [&] { return chefe.g.got("Recebeu 1x Algema"); }));
            CHECK(cmd(ze, "/garagem", "Garagem vazia", {&chefe}));
            CHECK(cmd(chefe, "/garagem", "1) carroteste [", {&ze}));
            CHECK(cmd(chefe, "/retirar 1", "Retirou carroteste", {&ze}));
            CHECK(until({&chefe, &ze}, [&] { return chefe.g.vehicles == 2; }));
            CHECK(cmd(chefe, "/guardar", "Veículo guardado", {&ze}));
        });
        test("idioma: cada jogador recebe no idioma que o cliente mandou (multisix:idioma)", &h, [&] {
            CHECK(ze.c.sendEvent("multisix:idioma", "[\"fr\"]"));
            until({&ze, &chefe}, [] { return false; }, 300);
            CHECK(cmd(ze, "/saldo", "Portefeuille :", {&chefe}));
            CHECK(cmd(ze, "/emprego", "Votre métier : Police", {&chefe}));
            CHECK(ze.c.sendEvent("multisix:idioma", "[\"en\"]"));
            until({&ze, &chefe}, [] { return false; }, 300);
            CHECK(cmd(ze, "/usar pizza", "You don't have that item", {&chefe}));
            CHECK(ze.c.sendEvent("multisix:idioma", "[\"xx\"]")); // inválido: fica o último
            until({&ze, &chefe}, [] { return false; }, 300);
            CHECK(cmd(ze, "/saldo", "Wallet: $", {&chefe}));
            CHECK(cmd(chefe, "/saldo", "Carteira: $", {&ze})); // quem não mandou: padrão do servidor (convar idioma = pt)
            CHECK(ze.c.sendEvent("multisix:idioma", "[\"pt\"]"));
            until({&ze, &chefe}, [] { return false; }, 300);
            CHECK(cmd(ze, "/saldo", "Carteira: $", {&chefe}));
        });
        test("chat RP: /me e /do só para quem está perto, /ooc para todos", &h, [&] {
            // os dois juntos
            // com "sync": 2 só o SERVIDOR teleporta (o flag do cliente é ignorado): teleporte pelo servidor
            h.server->teleportPlayer(ze.c.myId(), 10, 20, 30, 0);
            ze.g.me.x = 10, ze.g.me.y = 20, ze.g.me.z = 30, ze.g.me.flags = kTeleportFlag;
            chefe.g.me.x = 10, chefe.g.me.y = 20, chefe.g.me.z = 30, chefe.g.me.flags = kTeleportFlag;
            until({&ze, &chefe}, [] { return false; }, 400);
            chefe.c.sendChat("/me acena");
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("* Ana Silva\",\"acena"); }));
            chefe.c.sendChat("/do O carro está amassado");
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("** Ana Silva\",\"O carro está amassado"); }));
            // longe: não chega
            h.server->teleportPlayer(ze.c.myId(), 400, 20, 30, 0); // salto pelo servidor
            ze.g.me.x = 400;
            until({&ze, &chefe}, [] { return false; }, 400);
            chefe.c.sendChat("/me cochicha");
            chefe.c.sendChat("/ooc alguem ai");
            CHECK(until({&ze, &chefe}, [&] { return ze.g.got("[OOC] Ana Silva\",\"alguem ai"); }));
            CHECK(chefe.g.got("cochicha") && !ze.g.got("cochicha"));
        });
        test("/kick expulsa e /salvar grava os arquivos", &h, [&] {
            chefe.c.sendChat("/kick " + std::to_string(ze.c.myId()) + " fora daqui");
            CHECK(until({&ze, &chefe}, [&] { return ze.c.status() == Client::Status::Disconnected; }));
            CHECK(cmd(chefe, "/salvar", "Salvo."));
            CHECK(fs::exists(dados / "personagens.json") && fs::exists(dados / "meta.json"));
            std::ifstream in(dados / "personagens.json");
            std::stringstream ss;
            ss << in.rdbuf();
            CHECK(ss.str().find("\"nome:Chefe\"") != std::string::npos && ss.str().find("\"sobrenome\":\"Souza\"") != std::string::npos);
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        chefe.c.disconnect();
    }
    {
        // v109: a Ana "caiu do mapa" antes de sair: posição salva no limbo (z -309.5) no personagens.json
        std::ifstream in(dados / "personagens.json");
        nlohmann::json pj = nlohmann::json::parse(in, nullptr, false);
        in.close();
        std::function<void(nlohmann::json&)> walk = [&](nlohmann::json& j) {
            if (j.is_object()) {
                if (j.contains("nome") && j["nome"] == "Ana") j["ultimaPosicao"] = {{"x", -490.7}, {"y", -1813.4}, {"z", -309.5}, {"heading", 0}};
                for (auto& [k, v] : j.items()) walk(v);
            } else if (j.is_array())
                for (auto& v : j) walk(v);
        };
        if (!pj.is_discarded()) walk(pj);
        std::ofstream(dados / "personagens.json") << pj.dump();
    }
    {
        // servidor ligado de novo, mesma pasta: tudo tem que voltar do arquivo
        Harness h(cfg);
        Player chefe, novo;
        test("depois de reiniciar: personagem, dinheiro, emprego, itens e garagem voltam", &h, [&] {
            join(h, chefe, "Chefe");
            CHECK(until({&chefe}, [&] { return chefe.g.got("base6m:personagens") && chefe.g.got("Ana"); }));
            chefe.c.sendEvent("base6m:escolherPersonagem", "[1]");
            CHECK(until({&chefe}, [&] { return chefe.g.got("Bem-vindo de volta, Ana Silva (#1)"); }));
            CHECK(!chefe.g.got("base6m:abrirCriacao"));
            CHECK(!chefe.g.got("-309.5")); // v109: posição salva no limbo não é usada
            CHECK(h.logs.has("no limbo"));
            CHECK(cmd(chefe, "/saldo", "Carteira: $350 | Banco: $4000"));
            CHECK(cmd(chefe, "/garagem", "1) carroteste ["));
            CHECK(cmd(chefe, "/inv", "1x Algema"));
            join(h, novo, "Zeca");
            CHECK(cmd(novo, "/personagem 2", "Bem-vindo de volta", {&chefe}));
            CHECK(until({&novo, &chefe}, [&] { return novo.g.got("Bem-vindo de volta, Jose Souza (#2)"); }));
            CHECK(cmd(novo, "/emprego", "Seu emprego: Polícia", {&chefe}));
            CHECK(cmd(novo, "/saldo", "Carteira: $750 | Banco: $6000", {&chefe}));
            // id novo continua de onde parou
            Player outro;
            join(h, outro, "Bia");
            CHECK(cmd(outro, "/registrar Bia Lima 22", "Personagem criado!", {&chefe, &novo}));
            CHECK(cmd(outro, "/rg", "#3 Bia Lima, 22 anos", {&chefe, &novo}));
            outro.c.disconnect();
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        chefe.c.disconnect();
        novo.c.disconnect();
    }
    {
        // conta pela licença do launcher: o personagem antigo (guardado pelo nome) passa para a licença
        Harness h(cfg);
        std::string lic = lvnet::generateLicense();
        test("licença: migra o personagem do nome para a licença e segue a licença", &h, [&] {
            Player a;
            join(h, a, "Chefe", lic);
            CHECK(cmd(a, "/personagem 1", "Bem-vindo de volta"));
            CHECK(until({&a}, [&] { return a.g.got("Bem-vindo de volta, Ana Silva (#1)"); }));
            CHECK(h.logs.has("passou da chave nome:Chefe para a licença"));
            a.c.disconnect();
            std::this_thread::sleep_for(std::chrono::milliseconds(300));
            // mesmo dono (mesma licença) com outro nome: continua sendo a Ana
            Player b;
            join(h, b, "OutroNome", lic);
            CHECK(cmd(b, "/personagem 1", "Bem-vindo de volta"));
            CHECK(until({&b}, [&] { return b.g.got("Bem-vindo de volta, Ana Silva (#1)"); }));
            // alguém sem licença usando o nome "Chefe" não pega mais a Ana
            Player intruso;
            join(h, intruso, "Chefe");
            CHECK(until({&intruso, &b}, [&] { return intruso.g.got("base6m:abrirCriacao"); }));
            CHECK(!intruso.g.got("Ana Silva"));
            intruso.c.disconnect();
            b.c.disconnect();
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
    }
    {
        // escolha de personagem dentro do jogo: lista, criar (nome, sobrenome, idade, sexo), escolher, apagar com confirmação
        Harness h(cfg);
        test("tela de personagens: criar, listar, escolher, apagar e limite", &h, [&] {
            std::string lic = lvnet::generateLicense();
            Player a;
            join(h, a, "Multi", lic);
            CHECK(until({&a}, [&] { return a.g.got("base6m:personagens [{\"lista\":") && a.g.got("base6m:abrirCriacao"); }));
            a.c.sendEvent("base6m:criarPersonagem", R"([{"nome":"Lu","sobrenome":"Reis","idade":25,"sexo":"X"}])");
            CHECK(until({&a}, [&] { return a.g.got("Sexo: M ou F."); }));
            a.c.sendEvent("base6m:criarPersonagem", R"([{"nome":"Lu","sobrenome":"Reis","idade":25,"sexo":"F"}])");
            CHECK(until({&a}, [&] { return a.g.got("base6m:identidade") && a.g.got("\"sexo\":\"F\""); }));
            a.c.sendEvent("base6m:apagarPersonagem", "[4,true]");
            CHECK(until({&a}, [&] { return a.g.got("Não dá para apagar jogando"); }));
            a.c.disconnect();
            std::this_thread::sleep_for(std::chrono::milliseconds(300));
            Player b;
            join(h, b, "Multi2", lic);
            CHECK(until({&b}, [&] { return b.g.got("\"nome\":\"Lu\"") && b.g.got("Escolha seu personagem"); }));
            CHECK(!b.g.got("base6m:identidade"));
            CHECK(cmd(b, "/saldo", "Sem personagem"));
            // cria mais dois pela tela sem carregar? criar carrega na hora: reconecta entre eles
            b.c.sendEvent("base6m:criarPersonagem", R"([{"nome":"Rui","sobrenome":"Reis","idade":30,"sexo":"M"}])");
            CHECK(until({&b}, [&] { return b.g.got("base6m:identidade"); }));
            b.c.disconnect();
            std::this_thread::sleep_for(std::chrono::milliseconds(300));
            Player c;
            join(h, c, "Multi3", lic);
            CHECK(until({&c}, [&] { return c.g.got("\"nome\":\"Rui\"") && c.g.got("\"nome\":\"Lu\""); }));
            c.c.sendEvent("base6m:apagarPersonagem", "[4]");
            CHECK(until({&c}, [&] { return c.g.got("Confirme para apagar"); }));
            c.c.sendEvent("base6m:apagarPersonagem", "[999,true]");
            CHECK(until({&c}, [&] { return c.g.got("Personagem não encontrado"); }));
            c.g.ev.clear();
            c.c.sendEvent("base6m:apagarPersonagem", "[4,true]");
            CHECK(until({&c}, [&] { return c.g.got("base6m:personagens") && c.g.got("\"nome\":\"Rui\"") && !c.g.got("\"nome\":\"Lu\""); }));
            CHECK(h.logs.has("personagem #4 Lu Reis apagado"));
            c.c.sendEvent("base6m:escolherPersonagem", "[5]");
            CHECK(until({&c}, [&] { return c.g.got("Bem-vindo de volta, Rui Reis (#5)"); }));
            CHECK(cmd(c, "/registrar Mais Um 30", "Você já tem personagem"));
            c.c.disconnect();
            // outra conta não escolhe personagem alheio
            Player x;
            join(h, x, "Estranho");
            CHECK(until({&x}, [&] { return x.g.got("base6m:abrirCriacao"); }));
            x.c.sendEvent("base6m:escolherPersonagem", "[5]");
            CHECK(until({&x}, [&] { return x.g.got("Personagem não encontrado"); }));
            // limite (Config.personagensMax = 3)
            for (const char* n : {"Aa", "Bb", "Cc"}) {
                x.c.sendEvent("base6m:criarPersonagem", std::string("[{\"nome\":\"") + n + "\",\"sobrenome\":\"Xx\",\"idade\":30}]");
                CHECK(until({&x}, [&] { return x.g.got("base6m:identidade") && x.g.got(n); }));
                x.c.disconnect();
                std::this_thread::sleep_for(std::chrono::milliseconds(300));
                x.g = Game{};
                join(h, x, "Estranho");
                CHECK(until({&x}, [&] { return x.g.got("Escolha seu personagem"); }));
            }
            x.c.sendEvent("base6m:criarPersonagem", R"([{"nome":"Dd","sobrenome":"Xx","idade":30}])");
            CHECK(until({&x}, [&] { return x.g.got("Limite de 3 personagens"); }));
            x.c.disconnect();
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
    }
    {
        // loja de roupas: perto da loja abre o menu, compra cobra só o que mudou, todos recebem, volta ao reiniciar
        test("idiomas: locale.lua e locales/ do base-6m (locale_test.lua)", nullptr, [&] {
            std::string r = localePuro(src / "resources" / "[base]" / "base-6m");
            if (!r.empty()) throw std::runtime_error(r);
        });
        test("loja de roupas: regras puras (roupas_test.lua)", nullptr, [&] {
            std::string r = roupasPuras(src / "resources" / "[base]" / "base-6m");
            if (!r.empty()) throw std::runtime_error(r);
        });
        const float lx = -2398.0f, ly = -3503.0f, lz = 9.24f; // Config.lojasRoupa[1]
        std::string roupa = R"([{"roupas":[{"slot":11,"drawable":5,"texture":2}],"acessorios":[{"slot":0,"drawable":1,"texture":0}]}])";
        for (int volta = 0; volta < 2; volta++) {
            Harness h(cfg);
            Player a, b;
            test(volta == 0 ? "loja de roupas: abrir, comprar, cobrar e mandar para todos" : "loja de roupas: roupa volta depois de reiniciar", &h, [&] {
                join(h, a, "Cliente");
                if (volta == 0) CHECK(cmd(a, "/registrar Rita Rocha 25", "Personagem criado!"));
                else CHECK(cmd(a, "/personagem 9", "Bem-vindo de volta, Rita Rocha"));
                join(h, b, "Vizinho");
                if (volta == 0) CHECK(cmd(b, "/registrar Davi Dias 33", "Personagem criado!", {&a}));
                if (volta == 1) CHECK(cmd(b, "/personagem 10", "Bem-vindo de volta", {&a}));
                if (volta == 1) {
                    // quem chega recebe a roupa salva de quem já está online
                    std::string ida = "base6m:roupas:aplicar [" + std::to_string(a.c.myId()) + ",{";
                    CHECK(until({&a, &b}, [&] { return b.g.got(ida) && b.g.got("\"drawable\":5"); }));
                    return;
                }
                a.g.me.x = 0, a.g.me.y = 0, a.g.me.z = 0, a.g.me.flags = kTeleportFlag;
                until({&a, &b}, [] { return false; }, 300);
                a.c.sendEvent("base6m:roupas:abrir", "[1]");
                CHECK(until({&a, &b}, [&] { return a.g.got("não está numa loja"); }));
                a.c.sendEvent("base6m:roupas:comprar", roupa);
                CHECK(until({&a, &b}, [&] { return a.g.got("Você saiu da loja"); }));
                a.g.me.x = lx + 1, a.g.me.y = ly, a.g.me.z = lz;
                until({&a, &b}, [] { return false; }, 300);
                a.c.sendEvent("base6m:roupas:abrir", "[1]");
                CHECK(until({&a, &b}, [&] { return a.g.got("base6m:roupas:menu [1,"); }));
                a.c.sendEvent("base6m:roupas:comprar", R"([{"roupas":[{"slot":11,"drawable":999,"texture":0}]}])");
                CHECK(until({&a, &b}, [&] { return a.g.got("Roupa recusada: Jaqueta fora do limite"); }));
                a.c.sendEvent("base6m:roupas:comprar", roupa);
                CHECK(until({&a, &b}, [&] { return a.g.got("Roupa comprada por $160"); }));
                std::string ida = "base6m:roupas:aplicar [" + std::to_string(a.c.myId()) + ",{";
                CHECK(until({&a, &b}, [&] { return b.g.got(ida); }));
                CHECK(cmd(a, "/saldo", "Carteira: $340", {&b}));
                // comprar de novo sem abrir: recusado (menu fechou)
                a.c.sendEvent("base6m:roupas:comprar", roupa);
                a.g.ev.clear(); a.g.chat.clear();
                a.c.sendEvent("base6m:roupas:abrir", "[1]");
                CHECK(until({&a, &b}, [&] { return a.g.got("\"drawable\":5"); })); // menu traz a roupa salva
                a.c.sendEvent("base6m:roupas:comprar", roupa);
                CHECK(until({&a, &b}, [&] { return a.g.got("Roupa comprada por $0"); }));
                CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
            });
            a.c.disconnect();
            b.c.disconnect();
            std::this_thread::sleep_for(std::chrono::milliseconds(200));
        }
    }
    {
        // aparência dos bonecos: repassa a todos, quem chega recebe a de quem já está, lixo é ignorado
        Harness h(cfg);
        Player a, b;
        test("aparência: modelo e roupa vão para todos e para quem chega", &h, [&] {
            join(h, a, "Lucia");
            a.c.sendEvent("6m:aparencia", R"(["fbf1dae41545b75d","44e21c90dc09f658"])");
            std::string ida = "6m:aparencia [" + std::to_string(a.c.myId()) + ",\"fbf1dae41545b75d\",\"44e21c90dc09f658\"]";
            CHECK(until({&a}, [&] { return a.g.got(ida); }));
            join(h, b, "Jason");
            b.c.sendEvent("6m:aparencia", R"(["abc",""])");
            CHECK(until({&a, &b}, [&] { return b.g.got(ida); }));
            std::string volta = "6m:aparencia [" + std::to_string(b.c.myId()) + ",\"abc\",\"\"]";
            CHECK(until({&a, &b}, [&] { return a.g.got(volta); }));
            a.g.ev.clear();
            b.c.sendEvent("6m:aparencia", R"(["0",""])");
            b.c.sendEvent("6m:aparencia", R"(["abc","123"])");
            b.c.sendEvent("6m:aparencia", R"(["zz",""])");
            until({&a, &b}, [] { return false; }, 400);
            CHECK(!a.g.got("6m:aparencia"));
            CHECK(!h.logs.has("erro") && !h.logs.has("ERRO"));
        });
        a.c.disconnect();
        b.c.disconnect();
        std::this_thread::sleep_for(std::chrono::milliseconds(200));
    }
    fs::remove_all(tmp, ec);
    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
