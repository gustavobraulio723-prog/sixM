// Testes da rede: protocolo, servidor e cliente de verdade conversando por UDP em localhost.
#include "../net/client.h"
#include "../net/discord.h"
#include <nlohmann/json.hpp>
#include "../server/server.h"
#include "../sim/bot.h"

#include <atomic>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <memory>
#include <stdexcept>
#include <thread>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

using namespace lvnet;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)

template <class F>
static void test(const char* name, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) { failed++; printf("FAIL - %s: %s\n", name, e.what()); }
    fflush(stdout);
}

struct Harness {
    std::unique_ptr<lvserver::Server> server;
    std::atomic<bool> stop{false};
    std::thread th;
    std::vector<std::string> logs;
    std::mutex lm;
    uint16_t port = 0;
    explicit Harness(lvserver::Config cfg) {
        cfg.port = 0;
        server = std::make_unique<lvserver::Server>([this](const std::string& s) { std::lock_guard l(lm); logs.push_back(s); });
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

struct Player {
    Client net;
    lvsim::Bot bot;
};

static void pump(std::vector<Player*> ps, int ms) {
    int64_t end = nowMs() + ms;
    while (nowMs() < end) {
        for (auto* p : ps) p->net.update(&p->bot);
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
}

static std::string httpGet(uint16_t port, const std::string& path) {
    netInit();
    auto s = socket(AF_INET, SOCK_STREAM, 0);
    sockaddr_in sa{};
    sa.sin_family = AF_INET;
    sa.sin_port = htons(port);
    sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (connect(s, (sockaddr*)&sa, sizeof sa) != 0) return "";
    std::string req = "GET " + path + " HTTP/1.0\r\nHost: x\r\n\r\n";
    send(s, req.data(), (int)req.size(), 0);
    std::string out;
    char buf[2048];
    int n;
    while ((n = (int)recv(s, buf, sizeof buf, 0)) > 0) out.append(buf, n);
#ifdef _WIN32
    closesocket(s);
#else
    close(s);
#endif
    size_t b = out.find("\r\n\r\n");
    return b == std::string::npos ? "" : out.substr(b + 4);
}

int main() {
#ifdef _WIN32
    SetConsoleOutputCP(65001);
#endif
    test("nome do jogador: limpa e valida", [] {
        CHECK(lvserver::sanitizeName("Brau") == "Brau");
        CHECK(lvserver::sanitizeName("  João  Silva ") == "João Silva");
        CHECK(lvserver::sanitizeName("ab").empty());
        CHECK(lvserver::sanitizeName("x<script>y") == "xscripty");
        CHECK(lvserver::sanitizeName(std::string("a\x01\x02" "bc")) == "abc");
        CHECK(lvserver::sanitizeName("123456789012345678901234") == "12345678901234567890");
    });

    test("delta: só o que mudou, remoção e entidade nova completa", [] {
        PlayerState p;
        p.x = 10; p.y = 20; p.z = 30; p.heading = 90; p.vx = 1.5f;
        EntityState a = EntityState::from(p, "Ana");
        Writer w;
        CHECK(writeEntityDelta(w, 7, nullptr, a));
        size_t full = w.size();
        View v;
        { Reader r(w.data(), w.size()); CHECK(readEntityDelta(r, v)); }
        CHECK(v.count(7) && v[7].name == "Ana" && v[7].x == 10 && std::fabs(v[7].toPlayer().heading - 90) < 0.01f);
        Writer w2;
        CHECK(!writeEntityDelta(w2, 7, &a, a)); // nada mudou: não escreve
        PlayerState p2 = p;
        p2.x = 11;
        EntityState b = EntityState::from(p2, "Ana");
        CHECK(writeEntityDelta(w2, 7, &a, b));
        CHECK(w2.size() < full / 2); // só a posição
        { Reader r(w2.data(), w2.size()); CHECK(readEntityDelta(r, v)); }
        CHECK(v[7].x == 11 && v[7].name == "Ana");
        Writer w3;
        writeEntityRemoved(w3, 7);
        { Reader r(w3.data(), w3.size()); CHECK(readEntityDelta(r, v)); }
        CHECK(v.empty());
        Writer w4; // entidade desconhecida sem nome = pacote inválido
        writeEntityDelta(w4, 9, &a, b);
        View v2;
        { Reader r(w4.data(), w4.size()); CHECK(!readEntityDelta(r, v2)); }
        Reader bad(w.data(), 3);
        CHECK(!readEntityDelta(bad, v2));
    });

    test("conecta, sincroniza quem está perto e corta quem está longe", [] {
        lvserver::Config cfg;
        cfg.cullRadius = 150;
        Harness h(cfg);
        Player a, b, c;
        a.bot.cx = 0; a.bot.radius = 20;
        b.bot.cx = 60; b.bot.radius = 10; b.bot.speed = 12;
        c.bot.cx = 2000; c.bot.radius = 5;
        std::string err;
        CHECK(a.net.connect("127.0.0.1", h.port, "Ana", &err));
        CHECK(b.net.connect("127.0.0.1", h.port, "Bruno", &err));
        CHECK(c.net.connect("127.0.0.1", h.port, "Caio", &err));
        pump({&a, &b, &c}, 1500);
        CHECK(a.net.status() == Client::Status::Connected && b.net.status() == Client::Status::Connected);
        CHECK(a.bot.joined.size() == 1 && a.bot.joined.begin()->second == "Bruno");
        CHECK(b.bot.joined.size() == 1 && b.bot.joined.begin()->second == "Ana");
        CHECK(c.bot.joined.empty()); // longe demais: culling
        CHECK(a.net.stats().online == 3);
        // posição interpolada de Bruno vista por Ana ~ posição real (atraso de 100 ms a 12 m/s ≈ 1,2 m)
        auto seen = a.bot.seen.begin()->second;
        float dx = seen.x - b.bot.me.x, dy = seen.y - b.bot.me.y;
        CHECK(std::sqrt(dx * dx + dy * dy) < 4.f);
        CHECK(a.net.stats().rttMs >= 0 && a.net.stats().rttMs < 200);
    });

    test("entrar de perto depois (teleporte avisado) e sair do raio", [] {
        lvserver::Config cfg;
        cfg.cullRadius = 150;
        Harness h(cfg);
        Player a, c;
        c.bot.cx = 3000;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        c.net.connect("127.0.0.1", h.port, "Caio", &err);
        pump({&a, &c}, 800);
        CHECK(a.bot.joined.empty());
        c.bot.cx = 50;
        c.bot.me.flags = 2; // teleporte legítimo
        pump({&a, &c}, 200);
        // sem a flag o servidor recusaria o salto de 3 km
        pump({&a, &c}, 600);
        c.bot.me.flags = 0;
        CHECK(a.bot.joined.size() == 1);
        c.bot.cx = 5000;
        c.bot.me.flags = 2;
        pump({&a, &c}, 800);
        CHECK(a.bot.joined.empty());
    });

    test("anti-teleporte: salto impossível sem aviso é ignorado", [] {
        Harness h(lvserver::Config{});
        Player a, b;
        b.bot.cx = 30;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        b.net.connect("127.0.0.1", h.port, "Bruno", &err);
        pump({&a, &b}, 800);
        CHECK(a.bot.joined.size() == 1);
        b.bot.cx = 30000; // 30 km de uma vez, sem a flag de teleporte
        pump({&a, &b}, 600);
        CHECK(a.bot.joined.size() == 1); // continua perto: o servidor não aceitou o salto
        float x = a.bot.seen.begin()->second.x;
        CHECK(x < 200);
    });

    test("nomes repetidos, chat confiável, saída e info.json/players.json", [] {
        Harness h(lvserver::Config{});
        Player a, b, a2;
        b.bot.cx = 20;
        a2.bot.cx = -20;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Brau", &err);
        b.net.connect("127.0.0.1", h.port, "Bruno", &err);
        a2.net.connect("127.0.0.1", h.port, "Brau", &err);
        pump({&a, &b, &a2}, 800);
        CHECK(a.net.myName() == "Brau" && a2.net.myName() == "Brau (2)");
        a.net.sendChat("bora corrida na orla?");
        pump({&a, &b, &a2}, 600);
        bool got = false;
        for (auto& m : b.bot.chat) got |= m == "Brau: bora corrida na orla?";
        CHECK(got);
        std::string info = httpGet(h.port, "/info.json");
        CHECK(info.find("\"players\":3") != std::string::npos);
        std::string players = httpGet(h.port, "/players.json");
        CHECK(players.find("Brau (2)") != std::string::npos && players.find("Bruno") != std::string::npos);
        a.net.disconnect();
        pump({&b, &a2}, 600);
        bool left = true;
        for (auto& [id, n] : b.bot.joined) left &= n != "Brau";
        CHECK(left && h.server->playerCount() == 2);
        bool msg = false;
        for (auto& m : b.bot.chat) msg |= m == "Servidor: Brau saiu do servidor";
        CHECK(msg);
    });

    test("servidor cheio recusa e kick desconecta", [] {
        lvserver::Config cfg;
        cfg.maxPlayers = 1;
        Harness h(cfg);
        Player a, b;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        pump({&a}, 400);
        b.net.connect("127.0.0.1", h.port, "Bruno", &err);
        pump({&a, &b}, 600);
        CHECK(b.net.status() == Client::Status::Disconnected && b.net.statusText().find("cheio") != std::string::npos);
        CHECK(h.server->kick(a.net.myId(), "teste"));
        pump({&a}, 400);
        CHECK(a.net.status() == Client::Status::Disconnected && a.bot.disconnectReason.find("teste") != std::string::npos);
    });

    test("carga: 40 jogadores juntos, todos se veem, pacotes dentro do limite", [] {
        lvserver::Config cfg;
        cfg.maxPlayers = 64;
        Harness h(cfg);
        std::vector<std::unique_ptr<Player>> ps;
        std::vector<Player*> raw;
        for (int i = 0; i < 40; i++) {
            auto p = std::make_unique<Player>();
            p->bot.cx = (float)(i % 8) * 25;
            p->bot.cy = (float)(i / 8) * 25;
            p->bot.radius = 8;
            p->bot.speed = 6 + i % 5;
            std::string err;
            p->net.connect("127.0.0.1", h.port, "Bot" + std::to_string(i + 1), &err);
            raw.push_back(p.get());
            ps.push_back(std::move(p));
        }
        pump(raw, 2500);
        int all = 0;
        float maxIn = 0;
        for (auto* p : raw) {
            all += p->bot.joined.size() == 39;
            maxIn = std::max(maxIn, p->net.stats().inKbps);
        }
        printf("       40 jogadores: %d veem todos os outros · maior download por jogador %.0f kbps · perda %.1f%%\n", all,
               maxIn, raw[0]->net.stats().lossPct);
        CHECK(all == 40);
        CHECK(maxIn < 400); // 30 snapshots/s de no máx. 1200 bytes ≈ 300 kbps + cabeçalhos
    });

    // ---------------------------------------------------------------- combate
    test("combate: colete absorve antes da vida, morte e respawn", [] {
        using namespace lvserver::combat;
        Settings st;
        st.maxHealth = 100;
        st.spawnProtectionMs = 0;
        st.respawnMs = 1000;
        Combat cb(st);
        cb.join(1, 0);
        cb.join(2, 0);
        cb.setArmor(2, 30);
        ShotResult r;
        CHECK(!cb.applyDamage(2, 1, 40, 10, &r));
        CHECK(r.armorDamage == 30 && r.healthDamage == 10 && cb.get(2)->armor == 0 && cb.get(2)->health == 90);
        CHECK(cb.applyDamage(2, 1, 500, 20, &r));
        CHECK(cb.get(2)->dead && cb.get(2)->health == 0 && cb.get(2)->killer == 1 && r.healthDamage == 90);
        CHECK(!cb.applyDamage(2, 1, 10, 30)); // morto não toma mais dano
        int due = 0;
        cb.forDueRespawns(500, [&](uint16_t) { due++; });
        CHECK(due == 0);
        cb.forDueRespawns(1020, [&](uint16_t id) { due++; cb.respawn(id, 1020); });
        CHECK(due == 1 && !cb.get(2)->dead && cb.get(2)->health == 100);
    });

    test("combate: cliente só pode perder vida (nunca se curar) e morre por dano do ambiente", [] {
        using namespace lvserver::combat;
        Settings st;
        st.maxHealth = 200;
        Combat cb(st);
        cb.join(1, 0);
        CHECK(!cb.reportLocal(1, 0, 250, 50, 10));
        CHECK(cb.get(1)->health == 200 && cb.get(1)->armor == 0);
        CHECK(!cb.reportLocal(1, 0, 150, -1, 20));
        CHECK(cb.get(1)->health == 150);
        CHECK(!cb.reportLocal(1, 0, -1, -1, 30)); // -1 = não sei ler: não muda nada
        CHECK(cb.get(1)->health == 150);
        CHECK(!cb.reportLocal(1, 0, 190, -1, 40) && cb.get(1)->health == 150);
        CHECK(cb.reportLocal(1, 0, 0, -1, 50));
        CHECK(cb.get(1)->dead && cb.get(1)->killer == kNoTarget);
    });

    test("combate: validação de tiro (arma, cadência, origem, alcance, mira, proteção, duplicado)", [] {
        using namespace lvserver::combat;
        Settings st;
        st.maxHealth = 100;
        st.spawnProtectionMs = 1000;
        st.fallback.damage = 10;
        st.fallback.rpm = 600;   // 100 ms entre tiros (com folga: 80 ms)
        st.fallback.range = 50;
        st.fallback.headMult = 3;
        st.maxDamagePerShot = 25;
        Combat cb(st);
        cb.join(1, 0);
        cb.join(2, 0);
        cb.reportLocal(1, 777, -1, -1, 0);
        Vec3 me{0, 0, 0}, him{20, 0, 0};
        uint16_t seq = 0;
        auto shot = [&](uint32_t w, Vec3 o, Vec3 d, uint16_t tgt, Zone z = Zone::Body) {
            Shot s;
            s.seq = ++seq;
            s.weapon = w;
            s.origin = o;
            s.dir = d;
            s.target = tgt;
            s.zone = z;
            return s;
        };
        int64_t t = 2000;
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &him, 500).verdict == Verdict::TargetProtected);
        CHECK(cb.shoot(1, shot(5, me, {1, 0, 0}, 2), me, &him, t).verdict == Verdict::WrongWeapon);
        CHECK(cb.shoot(1, shot(777, me, {0, 0, 0}, 2), me, &him, t).verdict == Verdict::BadDirection);
        CHECK(cb.shoot(1, shot(777, {30, 0, 0}, {1, 0, 0}, 2), me, &him, t).verdict == Verdict::BadOrigin);
        auto r = cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &him, t);
        CHECK(r.verdict == Verdict::Hit && r.damage == 10 && cb.get(2)->health == 90);
        // pacote repetido não conta de novo nem pune
        Shot dup = shot(777, me, {1, 0, 0}, 2);
        dup.seq = seq - 1;
        CHECK(cb.shoot(1, dup, me, &him, t + 200).verdict == Verdict::Duplicate);
        // cadência: o balde tem 2 tiros; 3 tiros no mesmo instante => o terceiro (aqui o 2º após o 1º) é recusado
        t += 100;
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &him, t).verdict == Verdict::Hit);
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &him, t).verdict == Verdict::Hit);
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &him, t).verdict == Verdict::TooFast);
        t += 200;
        // fora da linha do tiro (mirando para o lado oposto ou 90°)
        CHECK(cb.shoot(1, shot(777, me, {-1, 0, 0}, 2), me, &him, t).verdict == Verdict::NotAiming);
        t += 200;
        CHECK(cb.shoot(1, shot(777, me, {0, 1, 0}, 2), me, &him, t).verdict == Verdict::NotAiming);
        t += 200;
        Vec3 far{80, 0, 0};
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &far, t).verdict == Verdict::OutOfRange);
        t += 200;
        // cabeça: 10 × 3 = 30, mas o teto é 25
        r = cb.shoot(1, shot(777, me, {1, 0.05f, 0}, 2, Zone::Head), me, &him, t);
        CHECK(r.verdict == Verdict::Hit && r.damage == 25);
        t += 200;
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 1), me, &me, t).verdict == Verdict::TargetInvalid); // em si mesmo
        // recusados até aqui: arma, direção, origem, cadência, mira ×2, alcance (alvo inválido/protegido não contam)
        if (cb.get(1)->violations != 7) std::printf("       violations = %d\n", cb.get(1)->violations);
        CHECK(cb.get(1)->violations == 7);
        // mata e morto não atira
        int64_t k = t;
        while (!cb.get(2)->dead && k < t + 10000) k += 200, cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &him, k);
        CHECK(cb.get(2)->dead && cb.get(2)->killer == 1);
        cb.reportLocal(2, 777, -1, -1, k);
        CHECK(cb.shoot(2, shot(777, him, {-1, 0, 0}, 1), him, &me, k + 300).verdict == Verdict::ShooterDead);
    });

    test("combate em rede: tiros, vida sincronizada, morte e respawn pelo servidor", [] {
        struct CBot : lvsim::Bot {
            std::vector<std::pair<std::string, std::string>> events;
            void onServerEvent(const std::string& n, const std::string& a) override { events.push_back({n, a}); }
            int count(const std::string& n) const {
                int k = 0;
                for (auto& e : events) k += e.first == n;
                return k;
            }
        };
        struct CPlayer { Client net; CBot bot; };
        auto pumpC = [](std::vector<CPlayer*> ps, int ms) {
            int64_t end = nowMs() + ms;
            while (nowMs() < end) {
                for (auto* p : ps) p->net.update(&p->bot);
                std::this_thread::sleep_for(std::chrono::milliseconds(5));
            }
        };
        lvserver::Config cfg;
        cfg.resources = {};
        cfg.resourcesDir = "nao-existe-combate";
        cfg.combat.maxHealth = 100;
        cfg.combat.respawnMs = 600;
        cfg.combat.spawnProtectionMs = 0;
        cfg.combat.fallback.damage = 30;
        cfg.combat.fallback.rpm = 300; // 200 ms
        Harness h(cfg);
        CPlayer a, b;
        a.bot.still = b.bot.still = true;
        a.bot.radius = b.bot.radius = 0;
        a.bot.cx = 0;
        b.bot.cx = 20;
        std::string err;
        CHECK(a.net.connect("127.0.0.1", h.port, "Atirador", &err));
        CHECK(b.net.connect("127.0.0.1", h.port, "Alvo", &err));
        pumpC({&a, &b}, 1200);
        CHECK(a.net.status() == Client::Status::Connected && b.net.status() == Client::Status::Connected);
        uint16_t bid = b.net.myId();
        CHECK(a.net.vitals().count(bid) && a.net.vitals().at(bid).health == 100);
        a.net.sendLoadout(kWeaponUnknown);
        b.net.sendLoadout(kWeaponUnknown, 100, -1);
        pumpC({&a, &b}, 150);
        float o[3] = {0, 0, 10}, d[3] = {1, 0, 0};
        a.net.sendShot(kWeaponUnknown, o, d, bid, 0);
        pumpC({&a, &b}, 300);
        CHECK(b.net.vitals().at(bid).health == 70); // o próprio alvo vê a vida que o servidor tem
        CHECK(a.net.vitals().at(bid).health == 70); // e o atirador também
        CHECK(b.bot.count("__lv:damage") == 1 && a.bot.count("__lv:damage") == 1);
        // tiro rápido demais: o balde só guarda 2; 3 seguidos => um é recusado
        for (int i = 0; i < 3; i++) a.net.sendShot(kWeaponUnknown, o, d, bid, 0);
        pumpC({&a, &b}, 300);
        CHECK(b.bot.count("__lv:death") == 0 && b.net.vitals().at(bid).health == 10);
        a.net.sendShot(kWeaponUnknown, o, d, bid, 0);
        pumpC({&a, &b}, 250);
        CHECK(b.bot.count("__lv:death") == 1 && a.bot.count("__lv:death") == 1);
        CHECK(b.net.vitals().at(bid).flags & kVitalsDead);
        pumpC({&a, &b}, 800);
        CHECK(b.bot.count("__lv:respawn") == 1 && b.bot.count("__lv:teleport") >= 1);
        CHECK(!(b.net.vitals().at(bid).flags & kVitalsDead) && b.net.vitals().at(bid).health == 100);
        // dano do ambiente informado pelo próprio cliente: só a queda vale
        b.net.sendLoadout(kWeaponUnknown, 400, -1);
        pumpC({&a, &b}, 200);
        CHECK(b.net.vitals().at(bid).health == 100);
        b.net.sendLoadout(kWeaponUnknown, 55, -1);
        pumpC({&a, &b}, 200);
        CHECK(a.net.vitals().at(bid).health == 55);
        bool refused = false;
        {
            std::lock_guard l(h.lm);
            for (auto& s : h.logs) refused |= s.find("tiro recusado de Atirador: cadência") != std::string::npos;
        }
        CHECK(refused);
    });

    test("combate: tiros recusados somem com o tempo (atraso de rede não vira expulsão)", [] {
        using namespace lvserver::combat;
        Combat cb;
        cb.join(1, 0);
        cb.join(2, 0);
        Vec3 me{0, 0, 0}, him{20, 0, 0};
        cb.reportLocal(1, 777, -1, -1, 0);
        Shot s;
        s.weapon = 777;
        s.dir = {-1, 0, 0}; // de costas para o alvo
        s.target = 2;
        for (int i = 1; i <= 5; i++) {
            s.seq = (uint16_t)i;
            CHECK(cb.shoot(1, s, me, &him, 1000 + i * 500).verdict == Verdict::NotAiming);
        }
        CHECK(cb.get(1)->violations == 5);
        s.seq = 6;
        s.target = kNoTarget;
        CHECK(cb.shoot(1, s, me, nullptr, 40000).verdict == Verdict::Miss);
        CHECK(cb.get(1)->violations <= 2);
    });

    test("combate por script: SetEntityHealth, SetPedArmour, ApplyDamageToPed, eventos lv:player*", [] {
        namespace fs = std::filesystem;
        fs::path dir = fs::temp_directory_path() / ("lv_combate_" + std::to_string(nowMs()));
        fs::create_directories(dir / "vida");
        { std::ofstream f(dir / "vida" / "fxmanifest.lua"); f << "fx_version 'cerulean'\nserver_script 'server.lua'\n"; }
        {
            std::ofstream f(dir / "vida" / "server.lua");
            f << R"(
RegisterCommand('colete', function(source)
    local ped = GetPlayerPed(source)
    SetEntityHealth(ped, 50)
    SetPedArmour(ped, 25)
    print('VIDA', GetEntityHealth(ped), GetPedArmour(ped), GetEntityMaxHealth(ped), tostring(IsEntityDead(ped)))
end)
RegisterCommand('bater', function(source) ApplyDamageToPed(GetPlayerPed(source), 40) end)
RegisterCommand('morrer', function(source) SetEntityHealth(GetPlayerPed(source), 0) end)
AddEventHandler('lv:playerDamaged', function(vitima, atacante, arma, dano, vida, colete) print('DANO', dano, vida, colete) end)
AddEventHandler('lv:playerDied', function(vitima, assassino) print('MORREU', assassino, tostring(IsEntityDead(vitima))) end)
AddEventHandler('lv:playerRespawned', function(id) print('RENASCEU', GetEntityHealth(id)) end)
)";
        }
        lvserver::Config cfg;
        cfg.resourcesDir = dir.string();
        cfg.resources = {"vida"};
        cfg.combat.maxHealth = 100;
        cfg.combat.respawnMs = 300;
        Harness h(cfg);
        Player a;
        std::string err;
        CHECK(a.net.connect("127.0.0.1", h.port, "Roteirista", &err));
        pump({&a}, 800);
        CHECK(a.net.status() == Client::Status::Connected);
        uint16_t id = a.net.myId();
        auto logged = [&](const std::string& what) {
            std::lock_guard l(h.lm);
            for (auto& s : h.logs)
                if (s.find(what) != std::string::npos) return true;
            return false;
        };
        a.net.sendChat("/colete");
        pump({&a}, 300);
        CHECK(logged("VIDA\t50\t25\t100\tfalse"));
        CHECK(a.net.vitals().at(id).health == 50 && a.net.vitals().at(id).armor == 25);
        a.net.sendChat("/bater");
        pump({&a}, 300);
        CHECK(logged("DANO\t40\t35\t0")); // 25 no colete, 15 na vida
        CHECK(a.net.vitals().at(id).health == 35 && a.net.vitals().at(id).armor == 0);
        a.net.sendChat("/morrer");
        pump({&a}, 150);
        CHECK(logged("MORREU\t65535\ttrue"));
        CHECK(a.net.vitals().at(id).flags & kVitalsDead);
        pump({&a}, 600);
        CHECK(logged("RENASCEU\t100"));
        CHECK(!(a.net.vitals().at(id).flags & kVitalsDead) && a.net.vitals().at(id).health == 100);
        std::error_code ec;
        fs::remove_all(dir, ec);
    });

    test("combate: config combat.weapons por hash", [] {
        std::string path = "combat_cfg_test.json";
        { std::ofstream f(path); f << R"({"combat":{"maxHealth":150,"respawnSeconds":2.5,"weapons":{"0x1B06D571":{"damage":40,"rpm":120},"12":{"range":9}},"fallback":{"damage":7}}})"; }
        std::string err;
        auto c = lvserver::Config::load(path, &err);
        std::remove(path.c_str());
        CHECK(err.empty());
        CHECK(c.combat.maxHealth == 150 && c.combat.respawnMs == 2500 && c.combat.fallback.damage == 7);
        CHECK(c.combat.weapons.count(0x1B06D571) && c.combat.weapons[0x1B06D571].damage == 40 && c.combat.weapons[0x1B06D571].rpm == 120);
        CHECK(c.combat.weapons[12].range == 9 && c.combat.weapons[12].damage == 7); // herda do fallback
    });

    test("Discord: monta a atividade (limites, botões só https, grupo)", [] {
        lvdiscord::Activity a;
        a.details = "Leonida RP — Brasil";
        a.state = "Jogando";
        a.largeImage = "logo";
        a.startTime = 1765000000;
        a.partyId = "leonida-1.2.3.4:30120";
        a.partySize = 14;
        a.partyMax = 64;
        a.buttons = {{"Discord do servidor", "https://discord.gg/abc"}, {"Site", "http://inseguro.com"}, {"Baixar", "https://x.com/d"}};
        auto j = nlohmann::json::parse(lvdiscord::Presence::buildActivityJson(a, 42, "1"));
        auto& act = j["args"]["activity"];
        CHECK(j["cmd"] == "SET_ACTIVITY" && j["args"]["pid"] == 42);
        CHECK(act["details"] == "Leonida RP — Brasil" && act["state"] == "Jogando");
        CHECK(act["party"]["size"][0] == 14 && act["party"]["size"][1] == 64);
        CHECK(act["timestamps"]["start"] == 1765000000);
        CHECK(act["buttons"].size() == 2 && act["buttons"][1]["label"] == "Baixar"); // o http foi recusado
        lvdiscord::Activity b;
        b.details = "x"; // menos de 2 caracteres: o Discord recusaria, então não vai
        auto j2 = nlohmann::json::parse(lvdiscord::Presence::buildActivityJson(b, 1, "2"));
        CHECK(!j2["args"]["activity"].contains("details"));
    });

#ifdef _WIN32
    test("Discord: conversa com um app do Discord falso pelo pipe", [] {
        const char* name = "\\\\.\\pipe\\lvtest-discord-0";
        HANDLE pipe = CreateNamedPipeA(name, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT, 1, 65536, 65536, 0, nullptr);
        CHECK(pipe != INVALID_HANDLE_VALUE);
        auto readFrame = [&](uint32_t& op) {
            uint32_t hdr[2];
            DWORD n = 0;
            if (!ReadFile(pipe, hdr, 8, &n, nullptr) || n != 8) return std::string();
            std::string body(hdr[1], '\0');
            DWORD off = 0;
            while (off < hdr[1] && ReadFile(pipe, &body[off], hdr[1] - off, &n, nullptr) && n) off += n;
            op = hdr[0];
            return body;
        };
        auto writeFrame = [&](uint32_t op, const std::string& body) {
            std::string f(8, '\0');
            uint32_t len = (uint32_t)body.size();
            memcpy(&f[0], &op, 4);
            memcpy(&f[4], &len, 4);
            f += body;
            DWORD n;
            WriteFile(pipe, f.data(), (DWORD)f.size(), &n, nullptr);
        };
        lvdiscord::Presence::setPipePrefixForTests("\\\\.\\pipe\\lvtest-discord-");
        lvdiscord::Presence pres("123456789012345678");
        lvdiscord::Activity a;
        a.details = "Vice Nights Freeroam";
        a.state = "Jogando";
        a.partyId = "p";
        a.partySize = 3;
        a.partyMax = 64;
        pres.set(a);
        CHECK(ConnectNamedPipe(pipe, nullptr) || GetLastError() == ERROR_PIPE_CONNECTED);
        uint32_t op = 99;
        auto hello = nlohmann::json::parse(readFrame(op), nullptr, false);
        CHECK(op == 0 && hello["client_id"] == "123456789012345678" && hello["v"] == 1);
        writeFrame(1, R"({"cmd":"DISPATCH","evt":"READY","data":{"user":{"username":"brau","global_name":"Brau"}}})");
        auto set = nlohmann::json::parse(readFrame(op), nullptr, false);
        CHECK(op == 1 && set["cmd"] == "SET_ACTIVITY");
        CHECK(set["args"]["activity"]["details"] == "Vice Nights Freeroam");
        CHECK(set["args"]["activity"]["party"]["size"][0] == 3);
        CHECK(pres.connected() && pres.user() == "Brau");
        writeFrame(1, R"({"cmd":"SET_ACTIVITY","data":{},"nonce":"1"})"); // resposta normal do Discord
        pres.clear(); // depois do intervalo mínimo (4 s), manda a atividade vazia
        auto clr = nlohmann::json::parse(readFrame(op), nullptr, false);
        CHECK(op == 1 && clr["cmd"] == "SET_ACTIVITY" && !clr["args"].contains("activity"));
        CloseHandle(pipe);
        lvdiscord::Presence::setPipePrefixForTests("\\\\.\\pipe\\discord-ipc-");
    });
#endif

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
