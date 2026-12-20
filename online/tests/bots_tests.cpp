// Bots do servidor (online/server/bots.h/.cpp, API Lua SixmBot*): lógica do movimento e o servidor de verdade
// com um recurso que cria o campo de treino (5 parados + 2 andando), clientes reais por UDP vendo os bots como
// jogadores, tiro real (Msg::Shot) matando um bot, renascer, routing bucket, GetPlayers/infoJson sem bots,
// e o recurso parando (bots somem, ids voltam).
// Rode: ./bots_tests
#include "../net/client.h"
#include "../server/bots.h"
#include "../server/server.h"

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <map>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

using namespace lvnet;
namespace fs = std::filesystem;

static int passed = 0, failed = 0;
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
    std::map<uint16_t, std::string> names;
    std::map<uint16_t, PlayerState> seen;
    std::vector<std::string> ev;
    bool getLocalPlayer(PlayerState& out) override { out = me; return true; }
    void onPlayerJoined(uint16_t id, const std::string& n, const PlayerState& s) override { names[id] = n, seen[id] = s; }
    void onPlayerUpdate(uint16_t id, const PlayerState& s) override { seen[id] = s; }
    void onPlayerLeft(uint16_t id) override { names.erase(id), seen.erase(id); }
    void onChat(uint16_t, const std::string&, const std::string&) override {}
    void onServerEvent(const std::string& n, const std::string& a) override { ev.push_back(n + " " + a); }
    bool got(const std::string& s) {
        for (auto& e : ev)
            if (e.find(s) != std::string::npos) return true;
        return false;
    }
    int countPrefix(const std::string& p) {
        int n = 0;
        for (auto& [id, nm] : names) n += nm.rfind(p, 0) == 0;
        return n;
    }
    uint16_t idOf(const std::string& n) {
        for (auto& [id, nm] : names)
            if (nm == n) return id;
        return 0;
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

static void writeFile(const fs::path& p, const std::string& s) {
    fs::create_directories(p.parent_path());
    std::ofstream f(p, std::ios::binary);
    f << s;
}

static bool near(float a, float b, float tol) { return std::fabs(a - b) <= tol; }

int main() {
    using lvserver::bots::Brain;
    using lvserver::bots::Point;
    // ---------------------------------------------------------------- lógica pura
    test("bot parado não se mexe e velocidade zero", nullptr, [] {
        Brain b;
        b.pos = {1, 2, 3};
        b.heading = 90;
        for (int i = 0; i < 100; i++) b.step(0.033f, false);
        CHECK(b.pos.x == 1 && b.pos.y == 2 && b.pos.z == 3 && b.heading == 90);
        CHECK(b.vx == 0 && b.vy == 0 && b.vz == 0);
    });
    test("heading na convenção do jogo (0 = norte, 90 = oeste)", nullptr, [] {
        CHECK(near(lvserver::bots::headingTo(0, 1), 0, 0.01f));
        CHECK(near(lvserver::bots::headingTo(-1, 0), 90, 0.01f));
        CHECK(near(lvserver::bots::headingTo(0, -1), 180, 0.01f));
        CHECK(near(lvserver::bots::headingTo(1, 0), 270, 0.01f));
    });
    test("anda o caminho em loop na velocidade pedida, z do chão interpolado", nullptr, [] {
        Brain b;
        b.pos = {0, 0, 10};
        b.setPath({{0, 0, 10}, {10, 0, 12}}, 2.f, true);
        b.step(1.f, false); // 2 m em direção a (10,0,12)
        CHECK(near(b.pos.x, 2, 1e-3f) && near(b.pos.y, 0, 1e-3f) && near(b.pos.z, 10.4f, 1e-3f));
        CHECK(near(b.vx, 2, 1e-3f) && near(b.heading, 270, 0.01f));
        b.step(4.f, false); // chega em 10 e não passa
        CHECK(near(b.pos.x, 10, 1e-3f) && near(b.pos.z, 12, 1e-3f));
        b.step(1.f, false); // volta para o primeiro (loop)
        CHECK(near(b.pos.x, 8, 1e-3f) && near(b.vx, -2, 1e-3f) && near(b.heading, 90, 0.01f));
        CHECK(b.moving);
        for (int i = 0; i < 1000; i++) b.step(0.033f, false);
        CHECK(b.pos.x >= -1e-3f && b.pos.x <= 10.001f && b.moving);
    });
    test("sem loop para no último ponto; morto não anda; restart volta ao começo", nullptr, [] {
        Brain b;
        b.pos = {0, 0, 0};
        b.setPath({{5, 0, 0}, {5, 5, 0}}, 5.f, false);
        b.step(0.5f, true);
        CHECK(b.pos.x == 0 && b.vx == 0);
        b.step(10.f, false);
        CHECK(near(b.pos.x, 5, 1e-3f) && near(b.pos.y, 5, 1e-3f) && !b.moving && b.vx == 0 && b.vy == 0);
        b.pos = {0, 0, 0};
        b.restart();
        CHECK(b.moving && b.next == 0);
        b.step(0.2f, false);
        CHECK(near(b.pos.x, 1, 1e-3f));
        b.stop();
        b.step(1.f, false);
        CHECK(near(b.pos.x, 1, 1e-3f) && !b.moving);
    });
    test("caminho degenerado (1 ponto, pontos iguais, velocidade lixo) não trava", nullptr, [] {
        Brain b;
        b.pos = {3, 3, 3};
        b.setPath({{3, 3, 3}}, NAN, true);
        CHECK(b.speed == 1.5f);
        for (int i = 0; i < 50; i++) b.step(0.1f, false);
        CHECK(b.pos.x == 3 && b.vx == 0);
        b.setPath({{1, 1, 1}, {1, 1, 1}}, 1000.f, true);
        CHECK(b.speed == 12.f);
        b.step(1.f, false);
        CHECK(b.pos.x == 1 && b.pos.y == 1);
    });

    // ---------------------------------------------------------------- servidor de verdade
    fs::path tmp = fs::temp_directory_path() / ("bots-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    fs::path res = tmp / "resources";
    writeFile(res / "campo" / "fxmanifest.lua", "fx_version 'cerulean'\nserver_script 'server.lua'\n");
    writeFile(res / "campo" / "server.lua", R"LUA(
local C = vector3(100.0, 100.0, 10.0)
Bots = {}
local function criar()
  for i = 1, 5 do
    Bots[#Bots+1] = SixmBotCreate("Alvo " .. i, C.x - 12 + i * 4, C.y + 10, C.z, 180.0, { respawnMs = 600 })
  end
  local a = SixmBotCreate("Corredor 1", vector3(C.x - 10, C.y, C.z), 90.0, { respawnMs = 600 })
  print("MOVE1 " .. tostring(SixmBotMove(a, { vector3(C.x-10, C.y, C.z), vector3(C.x+10, C.y, C.z) }, 2.0, true)))
  local b = SixmBotCreate("Corredor 2", C.x - 8, C.y - 8, C.z, 0.0, { respawnMs = -1 })
  print("MOVE2 " .. tostring(SixmBotMove(b, { {C.x-8,C.y-8,C.z}, {C.x+8,C.y-8,C.z}, {C.x+8,C.y+4,C.z}, {C.x-8,C.y+4,C.z} }, 3.0, true)))
  Bots[#Bots+1] = a
  Bots[#Bots+1] = b
  print("CRIADOS " .. #Bots .. " lista " .. #SixmBotList() .. " todos " .. #SixmBotList(true) .. " jogadores " .. #GetPlayers() .. " isbot " .. tostring(SixmBotIsBot(a)) .. " " .. tostring(SixmBotIsBot(9999)))
end
criar()
AddEventHandler('sixm:botDamaged', function(bot, attacker, dmg, hp) print("BOTDANO " .. bot .. " " .. attacker .. " " .. dmg .. " " .. hp) end)
AddEventHandler('sixm:botDied', function(bot, killer, weapon) print("BOTMORTO " .. GetPlayerName(bot) .. " " .. bot .. " killer " .. killer) end)
AddEventHandler('lv:playerDied', function(victim, killer) print("PLAYERDIED " .. victim .. " " .. killer) end)
AddEventHandler('sixm:botRespawned', function(bot, x, y, z) print(string.format("BOTVOLTOU %d %.1f %.1f %.1f vida %d", bot, x, y, z, GetEntityHealth(bot))) end)
RegisterCommand('jogadores', function(src) print("NJOG " .. #GetPlayers() .. " " .. GetNumPlayerIndices()) end, false)
RegisterCommand('ids', function(src, args) local i = GetPlayerIdentifiers(tonumber(args[1])) print("IDS " .. args[1] .. " " .. table.concat(i, ",") .. " ped " .. tostring(IsPedAPlayer(tonumber(args[1])))) end, false)
AddEventHandler('sixm:botRemoved', function(bot) print("BOTREMOVIDO " .. bot) end)
AddEventHandler('baseevents:onPlayerKilled', function(k) print("BASEKILLED vitima " .. source .. " por " .. k) end)
AddEventHandler('baseevents:onPlayerDied', function() print("BASEDIED " .. source) end)
RegisterCommand('bucket', function(src, args) SetPlayerRoutingBucket(src, tonumber(args[1])) print("BUCKET " .. src .. " " .. args[1]) end, false)
RegisterCommand('dano', function(src, args) ApplyDamageToPed(tonumber(args[1]), 500, src) end, false)
RegisterCommand('reviver', function(src, args) print("REVIVER " .. tostring(SixmBotRespawn(tonumber(args[1])))) end, false)
RegisterCommand('tirar', function(src, args) print("TIRAR " .. tostring(SixmBotRemove(tonumber(args[1]))) .. " lista " .. #SixmBotList() .. " todos " .. #SixmBotList(true)) end, false)
AddEventHandler('onResourceStop', function(r) if r == GetCurrentResourceName() then for _, id in ipairs(SixmBotList()) do SixmBotRemove(id) end print("PAREI") end end)
)LUA");
    writeFile(res / "outro" / "fxmanifest.lua", "fx_version 'cerulean'\nserver_script 's.lua'\n");
    writeFile(res / "outro" / "s.lua", "ESC = SixmBotCreate('Escondido', 100.0, 95.0, 10.0, 0.0, { bucket = 7300 })\nprint('ESC ' .. tostring(ESC))\n");

    lvserver::Config cfg;
    cfg.name = "teste bots";
    cfg.accountsFile = "";
    cfg.resourcesDir = res.string();
    cfg.resources = {"campo", "outro"};
    cfg.tickRate = 30;
    cfg.chatBurst = 1000;
    cfg.maxPlayers = 32;
    {
        Harness h(cfg);
        Player a, b;
        auto join = [&](Player& p, const char* name, float x, float y) {
            std::string err;
            p.g.me.x = x, p.g.me.y = y, p.g.me.z = 10;
            CHECK(p.c.connect("127.0.0.1", h.port, name, &err));
            CHECK(until({&p}, [&] { return p.c.status() == Client::Status::Connected; }));
        };
        test("recurso cria 7 bots (5 parados + 2 andando) + 1 noutro bucket", &h, [&] {
            CHECK(until({}, [&] { return h.logs.has("CRIADOS 7 lista 7 todos 7 jogadores 0 isbot true false") && h.logs.has("ESC "); }));
            CHECK(h.logs.has("MOVE1 true") && h.logs.has("MOVE2 true"));
            CHECK(h.server->botIds().size() == 8);
            CHECK(h.server->console("bots").find("8 bot(s)") == 0);
            for (uint16_t id : h.server->botIds()) CHECK(id >= lvserver::bots::kFirstId && id < lvserver::kFirstWorldEntity);
        });
        test("dois clientes veem os 7 bots como jogadores, nas mesmas posições do servidor", &h, [&] {
            join(a, "Atirador", 100, 90);
            join(b, "Outro", 95, 90);
            CHECK(until({&a, &b}, [&] {
                return a.g.countPrefix("Alvo ") == 5 && a.g.countPrefix("Corredor ") == 2 && b.g.countPrefix("Alvo ") == 5 &&
                       b.g.countPrefix("Corredor ") == 2 && a.g.idOf("Outro") && b.g.idOf("Atirador");
            }));
            CHECK(!a.g.idOf("Escondido") && !b.g.idOf("Escondido")); // bucket 7300
            // parados: posição exata; andando: os dois clientes concordam com o servidor (folga = 0,5 s andando)
            until({&a, &b}, [] { return false; }, 500);
            for (uint16_t id : h.server->botIds()) {
                auto* br = h.server->botBrain(id);
                if (!br || br->home.x == 100 && br->home.y == 95) continue; // o Escondido
                auto sa = a.g.seen.find(id), sb = b.g.seen.find(id);
                CHECK(sa != a.g.seen.end() && sb != b.g.seen.end());
                float tol = br->moving ? br->speed * 0.5f + 0.2f : 0.05f;
                CHECK(near(sa->second.x, br->pos.x, tol) && near(sa->second.y, br->pos.y, tol) && near(sa->second.z, br->pos.z, tol));
                CHECK(near(sb->second.x, br->pos.x, tol) && near(sb->second.y, br->pos.y, tol));
            }
            // os corredores andam de verdade
            uint16_t c1 = a.g.idOf("Corredor 1");
            float x0 = a.g.seen[c1].x;
            CHECK(until({&a, &b}, [&] { return std::fabs(a.g.seen[c1].x - x0) > 1.f; }, 2000));
            CHECK(h.server->playerCount() == 2);
            CHECK(a.c.myId() < 10 && b.c.myId() < 10); // jogador pega id de baixo; bots ficam no topo
            a.c.sendChat("/ids " + std::to_string(c1));
            CHECK(until({&a, &b}, [&] { return h.logs.has("IDS " + std::to_string(c1) + " bot:Corredor 1 ped true"); }));
            CHECK(h.server->infoJson().find("\"players\":2,") != std::string::npos);
            CHECK(h.server->playersJson().find("Alvo") == std::string::npos);
            a.c.sendChat("/jogadores");
            CHECK(until({&a, &b}, [&] { return h.logs.has("NJOG 2 2"); }));
        });
        test("tiro de verdade (Msg::Shot) mata o bot: lv:playerDied com killer = jogador, e ele renasce cheio", &h, [&] {
            uint16_t alvo = a.g.idOf("Alvo 3");
            CHECK(alvo);
            auto* br = h.server->botBrain(alvo);
            CHECK(br);
            const uint32_t ak = 0x1A2B3C4Du;
            a.c.sendLoadout(ak);
            until({&a, &b}, [] { return false; }, 300);
            float o[3] = {100, 90, 10};
            int tiros = 0;
            std::string morto = "BOTMORTO Alvo 3 " + std::to_string(alvo) + " killer " + std::to_string(a.c.myId());
            while (!h.logs.has(morto) && tiros < 40) {
                float d[3] = {br->pos.x - o[0], br->pos.y - o[1], br->pos.z - o[2]};
                a.c.sendShot(ak, o, d, alvo, 0);
                tiros++;
                until({&a, &b}, [] { return false; }, 120);
            }
            CHECK(h.logs.has(morto));
            CHECK(h.logs.has("PLAYERDIED " + std::to_string(alvo) + " " + std::to_string(a.c.myId())));
            CHECK(h.logs.has("BOTDANO " + std::to_string(alvo) + " " + std::to_string(a.c.myId())));
            CHECK(!h.logs.has("BASEKILLED") && !h.logs.has("BASEDIED")); // abate em bot não conta em metas/ranking (baseevents)
            // os dois clientes recebem o __lv:death (killfeed) com o atirador
            std::string death = "__lv:death [" + std::to_string(alvo) + "," + std::to_string(a.c.myId()) + ",";
            CHECK(until({&a, &b}, [&] { return a.g.got(death) && b.g.got(death); }));
            // respawnMs 600: volta na casa, vida cheia
            CHECK(until({&a, &b}, [&] { return h.logs.has("BOTVOLTOU " + std::to_string(alvo)); }, 3000));
            CHECK(h.logs.has("BOTVOLTOU " + std::to_string(alvo) + " 100.0 110.0 10.0 vida 200"));
        });
        test("corredor morto para, renasce na casa e volta a andar; respawnMs -1 só com SixmBotRespawn", &h, [&] {
            uint16_t c1 = a.g.idOf("Corredor 1"), c2 = a.g.idOf("Corredor 2");
            a.c.sendChat("/dano " + std::to_string(c1));
            a.c.sendChat("/dano " + std::to_string(c2));
            CHECK(until({&a, &b}, [&] { return h.logs.has("BOTMORTO Corredor 1") && h.logs.has("BOTMORTO Corredor 2"); }));
            CHECK(until({&a, &b}, [&] { return h.logs.has("BOTVOLTOU " + std::to_string(c1) + " 90.0 100.0 10.0 vida 200"); }, 3000));
            auto* b2 = h.server->botBrain(c2);
            float x = b2->pos.x, y = b2->pos.y;
            until({&a, &b}, [] { return false; }, 1500);
            CHECK(!h.logs.has("BOTVOLTOU " + std::to_string(c2)) && b2->pos.x == x && b2->pos.y == y && b2->vx == 0);
            a.c.sendChat("/reviver " + std::to_string(c2));
            CHECK(until({&a, &b}, [&] { return h.logs.has("BOTVOLTOU " + std::to_string(c2) + " 92.0 92.0 10.0 vida 200"); }));
            CHECK(until({&a, &b}, [&] { return b2->pos.x > 92.5f; }, 2000)); // retomou o caminho
            auto* b1 = h.server->botBrain(c1);
            CHECK(b1->moving);
        });
        test("routing bucket: quem vai para 7300 vê só o Escondido", &h, [&] {
            b.c.sendChat("/bucket 7300");
            CHECK(until({&a, &b}, [&] { return h.logs.has("BUCKET " + std::to_string(b.c.myId()) + " 7300"); }));
            CHECK(until({&a, &b}, [&] { return b.g.idOf("Escondido") && b.g.countPrefix("Alvo ") == 0 && b.g.countPrefix("Corredor ") == 0; }));
            CHECK(until({&a, &b}, [&] { return !a.g.idOf("Outro") && !a.g.idOf("Escondido") && a.g.countPrefix("Alvo ") == 5; }));
        });
        test("SixmBotRemove tira na hora da lista e do jogo; parar o recurso remove os bots", &h, [&] {
            uint16_t alvo1 = a.g.idOf("Alvo 1");
            a.c.sendChat("/tirar " + std::to_string(alvo1));
            CHECK(until({&a}, [&] { return h.logs.has("TIRAR true lista 6 todos 7"); }));
            CHECK(until({&a}, [&] { return h.logs.has("BOTREMOVIDO " + std::to_string(alvo1)); }));
            CHECK(until({&a}, [&] { return !a.g.idOf("Alvo 1"); }));
            CHECK(h.server->console("stop campo").find("ok") != std::string::npos);
            CHECK(h.logs.has("PAREI"));
            if (h.server->botIds().size() != 1) printf("botIds=%zu\n%s", h.server->botIds().size(), h.server->console("bots").c_str());
            CHECK(h.server->botIds().size() == 1); // só o Escondido do outro recurso
            CHECK(until({&a}, [&] { return a.g.countPrefix("Alvo ") == 0 && a.g.countPrefix("Corredor ") == 0; }));
            CHECK(h.server->console("start campo").find("ok") != std::string::npos);
            CHECK(h.server->botIds().size() == 8);
            CHECK(until({&a}, [&] { return a.g.countPrefix("Alvo ") == 5 && a.g.countPrefix("Corredor ") == 2; }));
            // reinício seguido (remove adiado + id reaproveitado): nenhum bot novo some
            CHECK(h.server->console("restart campo").find("ok") != std::string::npos);
            until({&a}, [] { return false; }, 300);
            CHECK(h.server->botIds().size() == 8);
            CHECK(!h.logs.has("ERRO") && !h.logs.has("erro em"));
        });
        a.c.disconnect();
        b.c.disconnect();
        std::this_thread::sleep_for(std::chrono::milliseconds(200));
    }
    {
        lvserver::Config c2 = cfg;
        c2.maxPlayers = 1; // bots não ocupam vaga: com 8 bots o 1º jogador entra e o 2º é recusado
        Harness h(c2);
        Player p1, p2;
        test("bots não ocupam vaga de maxPlayers", &h, [&] {
            CHECK(until({}, [&] { return h.server->botIds().size() == 8; }));
            std::string err;
            CHECK(p1.c.connect("127.0.0.1", h.port, "Unico", &err));
            CHECK(until({&p1}, [&] { return p1.c.status() == Client::Status::Connected; }));
            CHECK(p1.c.myId() == 1);
            CHECK(p2.c.connect("127.0.0.1", h.port, "Segundo", &err));
            CHECK(until({&p2}, [&] { return p2.c.status() == Client::Status::Disconnected; }));
            CHECK(until({&p1}, [&] { return p1.g.countPrefix("Alvo ") == 5; }));
        });
        p1.c.disconnect();
        std::this_thread::sleep_for(std::chrono::milliseconds(200));
    }
    std::error_code ec;
    fs::remove_all(tmp, ec);
    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
