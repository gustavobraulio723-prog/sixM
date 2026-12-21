// Testes da rede: protocolo, servidor e cliente de verdade conversando por UDP em localhost.
#include "../net/client.h"
#include "../net/appearance.h"
#include "../net/discord.h"
#include "../net/license.h"
#include "../net/sha256.h"
#include <nlohmann/json.hpp>
#include "../server/server.h"
#include "../master/master.h"
#include "../sim/bot.h"

#include <atomic>
#include <filesystem>
#include <fstream>
#include <cstdio>
#include <mutex>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <map>
#include <cmath>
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
        if (cfg.admin.bansFile == "bans.json") cfg.admin.bansFile.clear(); // testes não gravam no disco
        if (cfg.admin.auditFile == "audit.log") cfg.admin.auditFile.clear();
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

struct AccBot : lvsim::Bot {
    std::vector<std::pair<AccountOp, nlohmann::json>> replies;
    std::vector<std::string> events;
    void onAccount(AccountOp op, const std::string& j) override { replies.push_back({op, nlohmann::json::parse(j, nullptr, false)}); }
    void onServerEvent(const std::string& n, const std::string& a) override { events.push_back(n + " " + a); }
};
struct AccPlayer {
    Client net;
    AccBot bot;
};
static void pumpA(std::vector<AccPlayer*> ps, int ms) {
    int64_t end = nowMs() + ms;
    while (nowMs() < end) {
        for (auto* p : ps) p->net.update(&p->bot);
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
}
static std::filesystem::path tempDir(const char* name) {
    auto d = std::filesystem::temp_directory_path() / ("lv-tests-" + std::to_string(nowMs()) + "-" + name);
    std::filesystem::create_directories(d);
    return d;
}

int main() {
#ifdef _WIN32
    SetConsoleOutputCP(65001);
#endif
    test("aparência: bytes iguais ao Rust, ida e volta, limites", [] {
        Appearance a;
        a.sex = 2; a.model = 0xDEADBEEF; a.mother = 21; a.father = 4; a.shapeMix = 60; a.skinMix = 35;
        a.features = {-100, 0, 17, 100};
        a.hairStyle = 300; a.hairColor = 7; a.hairHighlight = 12;
        a.clothes = {{3, 1000, 2}, {11, 5, 0}};
        a.props = {{0, 9, 1}};
        a.tattoos = {{1, 0xFFFFFFFF}};
        Writer w;
        CHECK(a.write(w));
        // mesmos bytes de known_bytes_match_cpp em multiplayer/crates/proto/src/appearance.rs
        const std::vector<uint8_t> want = {1, 2, 0xEF, 0xBE, 0xAD, 0xDE, 21, 4, 60, 35, 4, 0x9C, 0, 17, 100, 0x2C, 1, 7, 12, 2, 3, 0xE8, 3, 2, 11,
                                           5, 0, 0, 1, 0, 9, 0, 1, 1, 1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF};
        CHECK(w.bytes() == want);
        Appearance b;
        Reader r(w.data(), w.size());
        CHECK(b.read(r));
        Writer w2; CHECK(b.write(w2)); CHECK(w2.bytes() == want);
        for (size_t n = 0; n < want.size(); n++) { Appearance c; Reader t(want.data(), n); CHECK(!c.read(t)); }
        auto extra = want; extra.push_back(0);
        { Appearance c; Reader t(extra.data(), extra.size()); CHECK(!c.read(t)); }
        Appearance bad = a; bad.clothes[1].slot = 3; CHECK(!bad.valid());
        bad = a; bad.props[0].slot = 8; CHECK(!bad.valid());
        bad = a; bad.features[0] = -101; CHECK(!bad.valid());
        bad = a; bad.skinMix = 101; Writer w3; CHECK(!bad.write(w3) && w3.size() == 0);
        Writer w4; CHECK(Appearance{}.write(w4) && w4.size() == 18);
    });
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

    test("delta: extensão (kExt) vai só quando muda e só para quem entende", [] {
        PlayerState p;
        p.x = 1;
        EntityState a = EntityState::from(p, "Ana");
        a.ext = std::string("\x01\x00\x00\x00", 4);
        Writer w;
        CHECK(writeEntityDelta(w, 3, nullptr, a));
        View v;
        { Reader r(w.data(), w.size()); CHECK(readEntityDelta(r, v)); }
        CHECK(v[3].ext == a.ext);
        Writer w2;
        CHECK(!writeEntityDelta(w2, 3, &a, a));
        EntityState b = a;
        b.ext[1] = 5;
        CHECK(writeEntityDelta(w2, 3, &a, b));
        CHECK(w2.size() == 2 + 1 + 1 + 4); // id, bits, str8 da extensão
        { Reader r(w2.data(), w2.size()); CHECK(readEntityDelta(r, v)); }
        CHECK(v[3].ext == b.ext && v[3].x == 1);
        Writer w3; // cliente antigo: a extensão nunca vai, nem como mudança
        CHECK(!writeEntityDelta(w3, 3, &a, b, false));
        CHECK(writeEntityDelta(w3, 4, nullptr, b, false));
        View v3;
        { Reader r(w3.data(), w3.size()); CHECK(readEntityDelta(r, v3)); }
        CHECK(v3[4].ext.empty());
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

    test("chat: limite de taxa, corte UTF-8 e caracteres de controle", [] {
        std::string u = "aé"; // 'a' + 2 bytes
        truncateUtf8(u, 2);
        CHECK(u == "a");
        Harness h(lvserver::Config{});
        Player a, b;
        b.bot.cx = 20;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        b.net.connect("127.0.0.1", h.port, "Beto", &err);
        pump({&a, &b}, 800);
        for (int i = 0; i < 10; ++i) a.net.sendChat("msg" + std::to_string(i));
        pump({&a, &b}, 600);
        int got = 0;
        for (auto& m : b.bot.chat) got += m.rfind("Ana: msg", 0) == 0;
        CHECK(got == kChatBurst);
        int warned = 0;
        for (auto& m : a.bot.chat) warned += m.find("Calma") != std::string::npos;
        CHECK(warned == 1); // um aviso só, não um por mensagem barrada
        // depois de esperar, volta a passar; texto longo é cortado sem partir caractere
        pump({&a, &b}, kChatRefillMs + 300);
        std::string longo(kMaxChatBytes - 1, 'x');
        longo += "ção\x01";
        a.net.sendChat(longo);
        pump({&a, &b}, 600);
        bool cut = false;
        for (auto& m : b.bot.chat) cut |= m == "Ana: " + std::string(kMaxChatBytes - 1, 'x');
        CHECK(cut);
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

    test("taxa adaptativa: multidão gasta menos banda e a interpolação continua em cima do caminho", [] {
        // 10 jogadores juntos; com orçamento de 3 por snapshot, só os 2 mais próximos vão em todo snapshot
        auto run = [](float budget, float& kbps, float& worstOff, int& seeAll, int& frozen) {
            lvserver::Config cfg;
            cfg.rateBudget = budget;
            cfg.alwaysNearest = 2;
            Harness h(cfg);
            std::vector<std::unique_ptr<Player>> ps;
            std::vector<Player*> raw;
            for (int i = 0; i < 10; i++) {
                auto p = std::make_unique<Player>();
                p->bot.cx = (float)(i % 5) * 12;
                p->bot.cy = (float)(i / 5) * 12;
                p->bot.radius = 8;
                p->bot.speed = 5 + i % 4;
                p->bot.angle = (float)i;
                std::string err;
                p->net.connect("127.0.0.1", h.port, "Bot" + std::to_string(i + 1), &err);
                raw.push_back(p.get());
                ps.push_back(std::move(p));
            }
            pump(raw, 2500);
            std::map<uint16_t, std::pair<float, float>> before;
            for (auto& [id, st] : raw[0]->bot.seen) before[id] = {st.x, st.y};
            // durante 1,5 s confere a cada quadro o que o primeiro jogador desenha
            worstOff = 0;
            int64_t end = nowMs() + 1500;
            while (nowMs() < end) {
                for (auto* p : raw) p->net.update(&p->bot);
                for (auto& [id, st] : raw[0]->bot.seen) {
                    int k = std::atoi(raw[0]->bot.joined[id].c_str() + 3) - 1;
                    if (k < 0 || k >= 10) continue;
                    float dx = st.x - raw[k]->bot.cx, dy = st.y - raw[k]->bot.cy;
                    worstOff = std::max(worstOff, std::fabs(std::sqrt(dx * dx + dy * dy) - raw[k]->bot.radius));
                }
                std::this_thread::sleep_for(std::chrono::milliseconds(5));
            }
            kbps = 0, seeAll = 0, frozen = 0;
            for (auto* p : raw) {
                kbps += p->net.stats().inKbps / 10;
                seeAll += p->bot.joined.size() == 9;
            }
            for (auto& [id, st] : raw[0]->bot.seen)
                frozen += before.count(id) && before[id].first == st.x && before[id].second == st.y;
        };
        float full = 0, thin = 0, offFull = 0, offThin = 0;
        int allFull = 0, allThin = 0, frozenFull = 0, frozenThin = 0;
        run(0, full, offFull, allFull, frozenFull);
        run(3, thin, offThin, allThin, frozenThin);
        printf("       10 juntos: sem taxa adaptativa %.0f kbps (fora do caminho até %.0f cm) · com %.0f kbps (até %.0f cm)\n", full,
               offFull * 100, thin, offThin * 100);
        CHECK(allFull == 10 && allThin == 10);
        CHECK(frozenFull == 0 && frozenThin == 0); // ninguém fica parado
        CHECK(thin < full * 0.8f);
        CHECK(offThin < 0.5f); // círculo de 8 m: a corda entre duas amostras passa a poucos cm do arco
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

    test("combate v190: morte vinda do jogo até 10 s depois de um tiro é do último atirador", [] {
        using namespace lvserver::combat;
        Settings st;
        st.spawnProtectionMs = 0;
        Combat cb(st);
        cb.join(1, 0);
        cb.join(2, 0);
        cb.join(3, 0);
        CHECK(!cb.applyDamage(2, 1, 30, 1000));
        CHECK(!cb.applyDamage(2, 3, 30, 2000)); // o último é o 3
        CHECK(cb.reportLocal(2, 0, 0, -1, 2000 + kCreditMs));
        CHECK(cb.get(2)->dead && cb.get(2)->killer == 3);
        cb.respawn(2, 20000);
        CHECK(cb.get(2)->lastAttacker == kNoTarget);
        CHECK(!cb.applyDamage(2, 1, 30, 21000));
        CHECK(cb.reportLocal(2, 0, 0, -1, 21001 + kCreditMs)); // passou de 10 s: o mundo
        CHECK(cb.get(2)->killer == kNoTarget);
        cb.respawn(2, 40000);
        CHECK(!cb.applyDamage(2, 2, 30, 41000)); // dano em si mesmo não dá crédito
        CHECK(cb.reportLocal(2, 0, 0, -1, 41500) && cb.get(2)->killer == kNoTarget);
    });

    test("combate: trocar de arma no meio do tiroteio não pune (v200)", [] {
        using namespace lvserver::combat;
        Settings st;
        st.maxHealth = 100;
        st.spawnProtectionMs = 0;
        st.fallback.damage = 10;
        st.fallback.rpm = 600;
        st.fallback.range = 50;
        Combat cb(st);
        cb.join(1, 0);
        cb.join(2, 0);
        cb.reportLocal(1, 777, -1, -1, 0);   // AK na mão
        Vec3 me{0, 0, 0}, him{20, 0, 0};
        uint16_t seq = 0;
        int64_t t = 1000;
        for (int i = 0; i < 40; i++) {
            Shot s;
            s.seq = ++seq;
            s.weapon = i % 2 ? 888u : 777u;   // tiro com a M4 antes do aviso da troca, e volta
            s.origin = me;
            s.dir = {1, 0, 0};
            s.target = 2;
            auto r = cb.shoot(1, s, me, &him, t);
            CHECK(r.verdict == Verdict::Hit || r.verdict == Verdict::Kill || r.verdict == Verdict::TargetInvalid);
            if (r.verdict == Verdict::Kill) cb.respawn(2, t);
            t += 300;
        }
        CHECK(cb.get(1)->violations == 0);
        CHECK(cb.get(1)->weapon == 777u || cb.get(1)->weapon == 888u);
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
        Vec3 longe{80, 0, 0};
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 2), me, &longe, t).verdict == Verdict::OutOfRange);
        t += 200;
        // cabeça: 10 × 3 = 30, mas o teto é 25
        r = cb.shoot(1, shot(777, me, {1, 0.05f, 0}, 2, Zone::Head), me, &him, t);
        CHECK(r.verdict == Verdict::Hit && r.damage == 25);
        t += 200;
        CHECK(cb.shoot(1, shot(777, me, {1, 0, 0}, 1), me, &me, t).verdict == Verdict::TargetInvalid); // em si mesmo
        // recusados até aqui: direção, origem, cadência, mira ×2, alcance (alvo inválido/protegido não contam)
        if (cb.get(1)->violations != 6) std::printf("       violations = %d\n", cb.get(1)->violations);
        CHECK(cb.get(1)->violations == 6);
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
AddEventHandler('baseevents:onPlayerDied', function(tipo, pos) print('BASEEVENTS_MORREU', source, tipo, type(pos)) end)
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
        CHECK(logged("BASEEVENTS_MORREU\t" + std::to_string(id) + "\t-1\ttable")); // v190: ponte do baseevents do FiveM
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

    // ---------------------------------------------------------------- lista pública (leonida-master)
    test("master: heartbeat entra na lista, host = IP de quem mandou, campos limpos", [] {
        lvmaster::MasterConfig mc;
        mc.verify = false;
        lvmaster::Master m(mc);
        uint32_t ip = htonl(0x0A000005); // 10.0.0.5
        auto r = m.handle(ip, "GET /heartbeat?port=30120&name=Vice%20Nights&players=3&max=64&tags=freeroam,pt-br,,%01x&ping=12&host=1.2.3.4 HTTP/1.0", 1000);
        CHECK(r.code == 200);
        auto j = nlohmann::json::parse(m.handle(0, "GET /servers.json HTTP/1.0", 1000).body);
        CHECK(j.size() == 1 && j[0]["name"] == "Vice Nights" && j[0]["host"] == "10.0.0.5" && j[0]["port"] == 30120);
        CHECK(j[0]["players"] == 3 && j[0]["maxPlayers"] == 64 && j[0]["ping"] == 12);
        CHECK(j[0]["tags"].size() == 3 && j[0]["tags"][2] == "x");
        // atualiza o mesmo servidor (não duplica); jogadores > max é cortado
        CHECK(m.handle(ip, "GET /heartbeat?port=30120&name=Vice&players=999&max=10 HTTP/1.0", 2000).code == 200);
        j = nlohmann::json::parse(m.listJson(2000));
        CHECK(j.size() == 1 && j[0]["players"] == 10 && j[0]["name"] == "Vice");
        CHECK(m.handle(ip, "GET /heartbeat?port=0&name=a HTTP/1.0", 2000).code == 400);
        CHECK(m.handle(ip, "GET /heartbeat?port=1&name=%20 HTTP/1.0", 2000).code == 400);
        CHECK(m.handle(ip, "POST /heartbeat HTTP/1.0", 2000).code == 405);
        CHECK(m.handle(htonl(0x7F000001), "GET /heartbeat?port=30120&name=local HTTP/1.0", 2000).code == 403); // loopback só com allowLoopback
        CHECK(m.handle(0, "GET /heartbeat?port=30120&name=semip HTTP/1.0", 2000).code == 400);
        CHECK(m.handle(ip, "GET /outra HTTP/1.0", 2000).code == 404);
        CHECK(m.count(2000) == 1);
        CHECK(lvmaster::cleanText(std::string(300, 'a'), 80).size() == 80);
        CHECK(lvmaster::cleanText("ação\x7f\n", 80) == "ação");
    });

    test("master: servidor some sem heartbeat (ttl)", [] {
        lvmaster::MasterConfig mc;
        mc.verify = false;
        mc.ttlSeconds = 90;
        lvmaster::Master m(mc);
        CHECK(m.handle(htonl(0x0A000001), "GET /heartbeat?port=1&name=a HTTP/1.0", 0).code == 200);
        CHECK(m.count(89000) == 1);
        CHECK(m.count(91000) == 0);
        CHECK(nlohmann::json::parse(m.listJson(91000)).empty());
    });

    test("master: anti-spam (servidores por IP, heartbeats por minuto, teto global)", [] {
        lvmaster::MasterConfig mc;
        mc.verify = false;
        mc.maxServersPerIp = 2;
        mc.heartbeatsPerMinutePerIp = 5;
        mc.maxServers = 3;
        lvmaster::Master m(mc);
        uint32_t a = htonl(0x0A000001), b = htonl(0x0A000002), c = htonl(0x0A000003);
        CHECK(m.heartbeat(a, "port=1&name=x", 0).code == 200);
        CHECK(m.heartbeat(a, "port=2&name=x", 0).code == 200);
        CHECK(m.heartbeat(a, "port=3&name=x", 0).code == 429); // 3º servidor do mesmo IP
        CHECK(m.heartbeat(a, "port=1&name=x", 0).code == 200); // atualizar o que já existe pode
        CHECK(m.heartbeat(a, "port=1&name=x", 0).code == 200);
        CHECK(m.heartbeat(a, "port=1&name=x", 0).code == 429); // 6º heartbeat no minuto
        CHECK(m.heartbeat(a, "port=1&name=x", 61000).code == 200); // janela nova
        CHECK(m.heartbeat(b, "port=1&name=y", 61000).code == 200);
        CHECK(m.heartbeat(c, "port=1&name=z", 61000).code == 503); // lista cheia
        CHECK(m.count(61000) == 3);
    });

    test("master: só lista depois de conferir o info.json (e reconfere de tempos em tempos)", [] {
        lvmaster::MasterConfig mc;
        mc.verifyEverySeconds = 300;
        int calls = 0;
        bool alive = false;
        lvmaster::Master m(mc, [&](const lvnet::Address&) { calls++; return alive; });
        uint32_t ip = htonl(0x0A000009);
        CHECK(m.heartbeat(ip, "port=5&name=fake", 0).code == 403);
        CHECK(m.count(0) == 0);
        alive = true;
        CHECK(m.heartbeat(ip, "port=5&name=real", 1000).code == 200 && calls == 2);
        CHECK(m.heartbeat(ip, "port=5&name=real", 30000).code == 200 && calls == 2); // sem reconferir ainda
        alive = false;
        CHECK(m.heartbeat(ip, "port=5&name=real", 302000).code == 403 && calls == 3);
    });

    test("master: servidor de verdade se anuncia por HTTP e o master confere o info.json", [] {
        std::string err;
        lvmaster::MasterConfig mc; // verificação real (httpGetPlain no info.json do servidor)
        mc.allowLoopback = true;
        lvmaster::Master m(mc);
        std::atomic<bool> stop{false};
        // porta fixa alta para o master (o TcpListener não expõe a porta escolhida)
        lvnet::TcpListener mtcp;
        uint16_t mport = 0;
        for (uint16_t p = 39110; p < 39160 && !mport; p++)
            if (mtcp.open(p, &err)) mport = p;
        CHECK(mport != 0);
        std::thread th([&] { lvmaster::serve(m, mtcp, stop, {}); });
        lvserver::Config cfg;
        cfg.name = "Teste Público";
        cfg.tags = {"freeroam", "pt-br"};
        cfg.master = "127.0.0.1:" + std::to_string(mport);
        cfg.resources = {};
        {
            Harness h(cfg);
            CHECK(h.server->heartbeatPath().find("name=Teste%20P%C3%BAblico") != std::string::npos);
            int64_t end = nowMs() + 5000;
            std::string list;
            while (nowMs() < end) {
                list = httpGet(mport, "/servers.json");
                if (list.size() > 2) break;
                std::this_thread::sleep_for(std::chrono::milliseconds(50));
            }
            auto j = nlohmann::json::parse(list, nullptr, false);
            CHECK(j.is_array() && j.size() == 1);
            CHECK(j[0]["name"] == "Teste Público" && j[0]["host"] == "127.0.0.1" && j[0]["port"] == h.port);
            CHECK(j[0]["tags"][1] == "pt-br" && j[0]["maxPlayers"] == cfg.maxPlayers);
        }
        stop = true;
        th.join();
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

    test("licença: gera, valida e reaproveita o arquivo", [] {
        std::string a = generateLicense(), b = generateLicense();
        CHECK(isValidLicense(a) && isValidLicense(b) && a != b);
        CHECK(!isValidLicense("lv1-xyz") && !isValidLicense(a.substr(0, 67) + "G") && !isValidLicense(""));
        auto d = tempDir("lic");
        std::string l1 = loadOrCreateLicense(d / "sub" / "license.key");
        CHECK(isValidLicense(l1));
        CHECK(loadOrCreateLicense(d / "sub" / "license.key") == l1); // mesma licença na próxima vez
        { std::ofstream o(d / "bad.key"); o << "lixo"; }
        CHECK(isValidLicense(loadOrCreateLicense(d / "bad.key")));
        { std::error_code ec; std::filesystem::remove_all(d, ec); } // limpeza: não derruba o teste se o Windows ainda segura algo
    });

    test("banco de contas: personagens, dinheiro, itens, grava e relê (com .bak)", [] {
        auto d = tempDir("db");
        std::string file = (d / "accounts.json").string();
        std::string lic = generateLicense(), err;
        uint32_t cid = 0;
        {
            lvserver::AccountStore st;
            st.maxCharacters = 2;
            CHECK(st.open(file, &err));
            auto& a = st.login(lic, "Ana");
            auto* c = st.createCharacter(a, "Ana Souza", 77, &err);
            CHECK(c && c->money == 500 && c->id > 0);
            cid = c->id;
            CHECK(!st.createCharacter(a, "Ana Souza", 0, &err)); // nome repetido
            CHECK(!st.createCharacter(a, "x", 0, &err));          // nome inválido
            CHECK(st.createCharacter(a, "Outra", 0, &err));
            CHECK(!st.createCharacter(a, "Terceira", 0, &err));  // limite
            c = st.character(a, cid);
            CHECK(st.addMoney(*c, 250, &err) && !st.addMoney(*c, -10000, &err) && c->money == 750);
            CHECK(st.addItem(*c, "agua", 3, &err) && st.addItem(*c, "agua", -1, &err) && !st.addItem(*c, "agua", -5, &err));
            st.savePosition(*c, 1.5f, -2.f, 30.f, 90.f);
            CHECK(st.flush(&err));
            CHECK(!st.dirty());
        }
        std::string raw;
        { std::ifstream in(file); std::stringstream ss; ss << in.rdbuf(); raw = ss.str(); }
        CHECK(raw.find(lic) == std::string::npos); // a licença em si não vai para o arquivo
        {
            lvserver::AccountStore st;
            CHECK(st.open(file, &err));
            auto* a = st.find(lic);
            CHECK(a && a->characters.size() == 2 && a->lastName == "Ana");
            auto* c = st.character(*a, cid);
            CHECK(c && c->money == 750 && c->inventory["agua"] == 2 && c->hasPosition && c->x == 1.5f && c->heading == 90.f && c->model == 77);
            CHECK(st.deleteCharacter(*a, cid) && st.flush(&err)); // grava de novo: agora existe .bak
        }
        { std::ofstream o(file, std::ios::trunc); o << "{quebrado"; } // arquivo principal corrompido
        {
            lvserver::AccountStore st;
            err.clear();
            CHECK(st.open(file, &err) && !err.empty()); // abriu pelo .bak e avisou
            CHECK(st.find(lic) && st.find(lic)->characters.size() == 2);
        }
        std::filesystem::remove(file + ".bak");
        { lvserver::AccountStore st; CHECK(!st.open(file, &err)); } // sem .bak: recusa (não apaga o banco)
        { std::error_code ec; std::filesystem::remove_all(d, ec); } // limpeza: não derruba o teste se o Windows ainda segura algo
    });

    test("contas pela rede: cria, carrega, salva ao sair e volta na mesma posição", [] {
        auto d = tempDir("net");
        lvserver::Config cfg;
        cfg.accountsFile = (d / "accounts.json").string();
        Harness h(cfg);
        std::string lic = generateLicense(), err;
        uint32_t cid = 0;
        {
            AccPlayer a;
            a.net.license = lic;
            a.bot.cx = 100; a.bot.cy = 200; a.bot.still = true; a.bot.radius = 0;
            CHECK(a.net.connect("127.0.0.1", h.port, "Ana", &err));
            pumpA({&a}, 500);
            CHECK(a.net.status() == Client::Status::Connected);
            CHECK(a.net.sendAccount(AccountOp::List));
            pumpA({&a}, 200);
            CHECK(a.bot.replies.size() == 1 && a.bot.replies[0].second["ok"] == true && a.bot.replies[0].second["characters"].empty());
            a.net.sendAccount(AccountOp::Create, R"({"name":"Ana Lima","model":5})");
            pumpA({&a}, 200);
            CHECK(a.bot.replies.size() == 2 && a.bot.replies[1].first == AccountOp::Create && a.bot.replies[1].second["ok"] == true);
            cid = a.bot.replies[1].second["character"]["id"].get<uint32_t>();
            a.net.sendAccount(AccountOp::Load, nlohmann::json{{"id", cid}}.dump());
            a.net.sendAccount(AccountOp::Delete, nlohmann::json{{"id", cid}}.dump()); // em uso: recusa
            pumpA({&a}, 300);
            CHECK(a.bot.replies.size() == 4 && a.bot.replies[2].second["ok"] == true && a.bot.replies[2].second["character"]["money"] == 500);
            CHECK(a.bot.replies[3].second["ok"] == false);
            CHECK(h.server->activeCharacter(a.net.myId()) != nullptr);
            CHECK(h.server->console("money " + std::to_string(a.net.myId()) + " 1000").find("1500") != std::string::npos);
            CHECK(h.server->console("give " + std::to_string(a.net.myId()) + " pao 2").find("pao x2") != std::string::npos);
            // segunda conexão com a mesma licença é recusada
            AccPlayer dup;
            dup.net.license = lic;
            dup.net.connect("127.0.0.1", h.port, "Ana2", &err);
            pumpA({&a, &dup}, 400);
            CHECK(dup.net.status() == Client::Status::Disconnected && dup.bot.disconnectReason.find("licença") != std::string::npos);
            a.net.disconnect();
            pumpA({&a}, 200);
        }
        CHECK(h.server->playerCount() == 0);
        {
            std::ifstream in(cfg.accountsFile);
            auto j = nlohmann::json::parse(in, nullptr, false);
            CHECK(!j.is_discarded());
            auto& ch = j["accounts"][lvserver::AccountStore::keyOf(lic)]["characters"][0];
            CHECK(ch["hasPosition"] == true && std::fabs(ch["pos"][0].get<float>() - 100) < 0.01f && std::fabs(ch["pos"][1].get<float>() - 200) < 0.01f);
            CHECK(ch["money"] == 1500 && ch["inventory"]["pao"] == 2);
        }
        {
            AccPlayer a; // volta (mesma licença): personagem está lá, e o Load teleporta para a posição salva
            a.net.license = lic;
            a.bot.cx = 0; a.bot.still = true; a.bot.radius = 0;
            a.net.connect("127.0.0.1", h.port, "Ana", &err);
            pumpA({&a}, 400);
            a.net.sendAccount(AccountOp::List);
            pumpA({&a}, 200);
            CHECK(a.bot.replies.size() == 1 && a.bot.replies[0].second["characters"].size() == 1);
            a.bot.events.clear();
            a.net.sendAccount(AccountOp::Load, nlohmann::json{{"id", cid}}.dump());
            pumpA({&a}, 300);
            bool tp = false;
            for (auto& e : a.bot.events)
                if (e.rfind("__lv:teleport [100", 0) == 0) tp = true;
            CHECK(tp);
            a.net.disconnect();
            pumpA({&a}, 100);
        }
        {
            AccPlayer g; // sem licença: entra, mas sem conta
            g.net.connect("127.0.0.1", h.port, "Guest", &err);
            pumpA({&g}, 400);
            CHECK(g.net.status() == Client::Status::Connected);
            g.net.sendAccount(AccountOp::List);
            pumpA({&g}, 200);
            CHECK(g.bot.replies.size() == 1 && g.bot.replies[0].second["ok"] == false);
        }
        { std::error_code ec; std::filesystem::remove_all(d, ec); } // limpeza: não derruba o teste se o Windows ainda segura algo
    });

    test("contas: salvamento periódico e licença obrigatória", [] {
        auto d = tempDir("per");
        lvserver::Config cfg;
        cfg.accountsFile = (d / "accounts.json").string();
        cfg.saveIntervalSeconds = 1;
        cfg.requireLicense = true;
        Harness h(cfg);
        std::string err;
        AccPlayer g;
        g.net.connect("127.0.0.1", h.port, "Guest", &err);
        pumpA({&g}, 400);
        CHECK(g.net.status() == Client::Status::Disconnected);
        AccPlayer a;
        a.net.license = generateLicense();
        a.bot.cx = 42; a.bot.still = true; a.bot.radius = 0;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        pumpA({&a}, 400);
        a.net.sendAccount(AccountOp::Create, R"({"name":"Ana"})");
        pumpA({&a}, 200);
        a.net.sendAccount(AccountOp::Load, nlohmann::json{{"id", a.bot.replies.at(0).second["character"]["id"]}}.dump());
        pumpA({&a}, 1800); // passa pelo menos um salvamento periódico, ainda conectada
        CHECK(a.net.status() == Client::Status::Connected);
        std::ifstream in(cfg.accountsFile);
        auto j = nlohmann::json::parse(in, nullptr, false);
        in.close(); // no Windows o arquivo aberto impede apagar a pasta
        CHECK(!j.is_discarded());
        auto& ch = j["accounts"][lvserver::AccountStore::keyOf(a.net.license)]["characters"][0];
        CHECK(ch["hasPosition"] == true && std::fabs(ch["pos"][0].get<float>() - 42) < 0.01f);
        { std::error_code ec; std::filesystem::remove_all(d, ec); } // limpeza: não derruba o teste se o Windows ainda segura algo
    });
    // ------------------------------------------------------------------ administração
    test("admin: duração, curingas de permissão e herança de grupos", [] {
        using namespace lvserver;
        CHECK(parseDuration("30m") == 1800 && parseDuration("2h") == 7200 && parseDuration("7d") == 604800);
        CHECK(parseDuration("1w") == 604800 && parseDuration("1h30m") == 5400 && parseDuration("45") == 2700);
        CHECK(parseDuration("perm") == 0 && parseDuration("0") == 0);
        CHECK(parseDuration("") < 0 && parseDuration("abc") < 0 && parseDuration("5x") < 0 && parseDuration("-5m") < 0);
        CHECK(formatDuration(0) == "permanente" && formatDuration(7200) == "2h" && formatDuration(86400 * 3) == "3d");
        CHECK(permissionMatches("*", "command.kick") && permissionMatches("command.*", "command.kick"));
        CHECK(!permissionMatches("command.*", "commandx") && !permissionMatches("command.kick", "command.ban"));
        Admin ad;
        AdminConfig c = AdminConfig::defaults();
        c.groups["vip"] = {{"user"}, {"vip.*"}};
        c.groups["semban"] = {{"admin"}, {"-command.ban"}};
        c.groups["loop"] = {{"loop"}, {"x"}}; // herança em ciclo não trava
        c.principals["name:Ana"] = "moderator";
        c.principals["ip:10.0.0.9"] = "admin";
        c.logins.push_back({"admin", lvnet::Sha256::of("segredo-forte")});
        ad.configure(c);
        auto user = ad.groupsOf({"name:Zé"}, {});
        CHECK(user.size() == 1 && user.count("user") && !ad.allowed(user, "command.kick"));
        auto mod = ad.groupsOf({"name:Ana", "ip:1.1.1.1"}, {});
        CHECK(mod.count("moderator") && ad.allowed(mod, "command.kick") && !ad.allowed(mod, "command.password"));
        auto adm = ad.groupsOf({"ip:10.0.0.9"}, {});
        CHECK(adm.count("admin") && adm.count("moderator") && ad.allowed(adm, "command.password") && ad.allowed(adm, "admin.immune"));
        CHECK(!ad.allowed(ad.groupsOf({}, {"semban"}), "command.ban") && ad.allowed(ad.groupsOf({}, {"semban"}), "command.kick"));
        CHECK(ad.allowed(ad.groupsOf({}, {"loop"}), "x"));
        CHECK(ad.loginGroup("segredo-forte") == "admin" && ad.loginGroup("errado").empty() && ad.loginGroup("").empty());
        CHECK(ad.passwordOk("qualquer"));
        ad.setPassword("abc");
        CHECK(ad.passwordOk("abc") && !ad.passwordOk("abd") && !ad.passwordOk(""));
    });

    test("admin: bans expiram, gravam no disco e voltam ao reiniciar", [] {
        using namespace lvserver;
        std::string file = "net_tests_bans.json";
        std::remove(file.c_str());
        AdminConfig c = AdminConfig::defaults();
        c.bansFile = file;
        c.auditFile = "";
        {
            Admin ad;
            ad.configure(c);
            CHECK(ad.loadBans().empty());
            Ban perm;
            perm.identifiers = {"ip:1.2.3.4"};
            perm.reason = "hack";
            perm.created = 1000;
            int id1 = ad.addBan(perm);
            Ban temp;
            temp.identifiers = {"name:Temp"};
            temp.created = 1000;
            temp.expires = 2000;
            ad.addBan(temp);
            CHECK(id1 == 1 && ad.findBan({"ip:1.2.3.4"}, 1500) && ad.findBan({"name:Temp"}, 1500));
            CHECK(!ad.findBan({"ip:9.9.9.9"}, 1500));
            CHECK(!ad.findBan({"name:Temp"}, 2000)); // venceu
            CHECK(ad.activeBans(2500).size() == 1);
        }
        {
            Admin ad;
            ad.configure(c);
            CHECK(ad.loadBans().empty());
            const Ban* b = ad.findBan({"ip:1.2.3.4"}, 99999);
            CHECK(b && b->reason == "hack" && b->expires == 0);
            Ban other;
            other.identifiers = {"ip:5.5.5.5"};
            CHECK(ad.addBan(other) == 3); // não reaproveita ids
            CHECK(ad.removeBan("#1") && !ad.findBan({"ip:1.2.3.4"}, 99999));
            CHECK(ad.removeBan("ip:5.5.5.5") && !ad.removeBan("ip:5.5.5.5"));
        }
        std::remove(file.c_str());
    });

    test("admin: senha do servidor (sem senha, errada, certa)", [] {
        lvserver::Config cfg;
        cfg.admin.password = "leonida123";
        Harness h(cfg);
        Player a, b, c;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        b.net.password = "errada";
        b.net.connect("127.0.0.1", h.port, "Bruno", &err);
        c.net.password = "leonida123";
        c.net.connect("127.0.0.1", h.port, "Caio", &err);
        pump({&a, &b, &c}, 800);
        CHECK(a.net.status() == Client::Status::Disconnected && a.net.statusText().find("pede senha") != std::string::npos);
        CHECK(b.net.status() == Client::Status::Disconnected && b.net.statusText().find("Senha errada") != std::string::npos);
        CHECK(c.net.status() == Client::Status::Connected);
        h.server->console("password off");
        Player d;
        d.net.connect("127.0.0.1", h.port, "Duda", &err);
        pump({&c, &d}, 500);
        CHECK(d.net.status() == Client::Status::Connected);
    });

    test("__lv:config ao entrar: padroes (puppets/spawn/walk) + game do server.json", [] {
        lvserver::Config cfg;
        cfg.game["mundo_branco"] = "1";
        cfg.game["puppets"] = "0";
        Harness h(cfg);
        AccPlayer a;
        a.bot.still = true;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        pumpA({&a}, 500);
        std::string got;
        for (auto& e : a.bot.events)
            if (e.rfind("__lv:config ", 0) == 0) got = e;
        CHECK(got.find("\"mundo_branco=1\"") != std::string::npos && got.find("\"puppets=0\"") != std::string::npos);
        CHECK(got.find("\"spawn=1\"") != std::string::npos && got.find("\"walk=1\"") != std::string::npos);
        lvserver::Config d;
        CHECK(d.game["puppets"] == "1" && d.game["spawn"] == "1");
    });

    test("versao obrigatoria do cliente: build no Hello, recusa com 'atualize o multiSIX', info.json", [] {
        CHECK(lvserver::clientBuildOf("1.0.0+5F20C664DFD4") == "5f20c664dfd4");
        CHECK(lvserver::clientBuildOf("5f20c664dfd420ab") == "5f20c664dfd4");
        CHECK(lvserver::clientBuildOf("1.0.0").empty() && lvserver::clientBuildOf("1.0.0+zz").empty());
        CHECK(lvserver::clientVersionMessage("1.0.0+aaaaaaaaaaaa", "bbbbbbbbbbbb").size() < 255);
        lvserver::Config cfg;
        cfg.requiredClient = "5f20c664dfd4";
        Harness h(cfg);
        CHECK(h.server->infoJson().find("\"clientVersion\":\"5f20c664dfd4\"") != std::string::npos);
        Player a; // o cliente C++ de teste manda so "1.0.0" (sem build): versao antiga
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        pump({&a}, 600);
        CHECK(a.net.status() == Client::Status::Disconnected && a.net.statusText().find("atualize o multiSIX") != std::string::npos);
        Harness h2(lvserver::Config{}); // sem versao obrigatoria: entra
        Player b;
        b.net.connect("127.0.0.1", h2.port, "Bia", &err);
        pump({&b}, 500);
        CHECK(b.net.status() == Client::Status::Connected);
        CHECK(h2.server->infoJson().find("\"clientVersion\":\"\"") != std::string::npos);
    });

    test("admin: ban pelo console derruba, impede a volta e unban libera", [] {
        Harness h(lvserver::Config{});
        Player a;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        pump({&a}, 400);
        CHECK(a.net.status() == Client::Status::Connected);
        std::string out = h.server->console("ban " + std::to_string(a.net.myId()) + " 2h xingou todo mundo");
        CHECK(out.find("ban #1") != std::string::npos && out.find("2h") != std::string::npos);
        pump({&a}, 400);
        CHECK(a.net.status() == Client::Status::Disconnected && a.bot.disconnectReason.find("xingou") != std::string::npos);
        Player again; // mesmo IP, outro nome: o ban por ip: pega
        again.net.connect("127.0.0.1", h.port, "OutroNome", &err);
        pump({&again}, 500);
        CHECK(again.net.status() == Client::Status::Disconnected && again.net.statusText().find("banido") != std::string::npos);
        CHECK(again.net.statusText().find("xingou") != std::string::npos);
        CHECK(h.server->console("bans").find("Ana") != std::string::npos);
        CHECK(h.server->console("ban 77 1h").find("não encontrado") != std::string::npos);
        CHECK(h.server->console("ban ip:1.2.3.4 abc").find("duração inválida") != std::string::npos);
        CHECK(h.server->console("unban #1").find("removido") != std::string::npos);
        Player back;
        back.net.connect("127.0.0.1", h.port, "Ana", &err);
        pump({&back}, 500);
        CHECK(back.net.status() == Client::Status::Connected);
        // ban por identificador de quem está offline
        CHECK(h.server->console("ban name:Fantasma perm").find("permanente") != std::string::npos);
        Player f;
        f.net.connect("127.0.0.1", h.port, "Fantasma", &err);
        pump({&back, &f}, 500);
        CHECK(f.net.status() == Client::Status::Disconnected && f.net.statusText().find("permanente") != std::string::npos);
        auto audit = h.server->console("audit");
        CHECK(audit.find("console | ban") != std::string::npos && audit.find("console | unban") != std::string::npos);
    });

    test("admin: whitelist liga, recusa quem não está e aceita quem foi adicionado", [] {
        lvserver::Config cfg;
        cfg.admin.whitelistEnabled = true;
        cfg.admin.whitelist = {"name:Ana"};
        Harness h(cfg);
        Player a, b;
        std::string err;
        a.net.connect("127.0.0.1", h.port, "Ana", &err);
        b.net.connect("127.0.0.1", h.port, "Bruno", &err);
        pump({&a, &b}, 600);
        CHECK(a.net.status() == Client::Status::Connected);
        CHECK(b.net.status() == Client::Status::Disconnected && b.net.statusText().find("whitelist") != std::string::npos);
        CHECK(h.server->console("whitelist add name:Bruno").find("ok") != std::string::npos);
        CHECK(h.server->console("whitelist add Bruno").find("inválido") != std::string::npos);
        Player b2;
        b2.net.connect("127.0.0.1", h.port, "Bruno", &err);
        pump({&a, &b2}, 500);
        CHECK(b2.net.status() == Client::Status::Connected);
        h.server->console("whitelist off");
        Player c;
        c.net.connect("127.0.0.1", h.port, "Caio", &err);
        pump({&a, &b2, &c}, 500);
        CHECK(c.net.status() == Client::Status::Connected);
    });

    test("admin: comandos pelo chat respeitam grupos, imunidade e /login", [] {
        lvserver::Config cfg;
        cfg.admin.principals["name:Mod"] = "moderator";
        cfg.admin.principals["name:Chefe"] = "admin";
        cfg.admin.logins.push_back({"admin", lvnet::Sha256::of("senha-do-chefe")});
        Harness h(cfg);
        Player mod, chefe, ze, alvo;
        std::string err;
        mod.net.connect("127.0.0.1", h.port, "Mod", &err);
        chefe.net.connect("127.0.0.1", h.port, "Chefe", &err);
        ze.net.connect("127.0.0.1", h.port, "Zeca", &err);
        alvo.net.connect("127.0.0.1", h.port, "Alvo", &err);
        std::vector<Player*> all{&mod, &chefe, &ze, &alvo};
        pump(all, 600);
        for (auto* p : all) CHECK(p->net.status() == Client::Status::Connected);
        auto saw = [](Player& p, const std::string& what) {
            for (auto& m : p.bot.chat) if (m.find(what) != std::string::npos) return true;
            return false;
        };
        ze.net.sendChat("/kick " + std::to_string(alvo.net.myId()));
        pump(all, 400);
        CHECK(saw(ze, "não tem permissão") && alvo.net.status() == Client::Status::Connected);
        mod.net.sendChat("/kick " + std::to_string(chefe.net.myId()) + " teste");
        pump(all, 400);
        CHECK(saw(mod, "não pode ser expulso") && chefe.net.status() == Client::Status::Connected);
        mod.net.sendChat("/password nova");
        pump(all, 300);
        CHECK(saw(mod, "não tem permissão /password") || saw(mod, "permissão para usar /password"));
        mod.net.sendChat("/kick " + std::to_string(alvo.net.myId()) + " flood no chat");
        pump(all, 500);
        CHECK(alvo.net.status() == Client::Status::Disconnected && alvo.bot.disconnectReason.find("flood no chat") != std::string::npos);
        // /login dá o grupo admin só para esta sessão; o segredo não aparece no log
        ze.net.sendChat("/login senha-errada");
        pump(all, 300);
        CHECK(saw(ze, "Segredo inválido"));
        mod.net.sendChat("/say reinicio em 5 minutos");
        pump(all, 300);
        CHECK(saw(ze, "reinicio em 5 minutos"));
        ze.net.sendChat("/say oi");
        pump(all, 300);
        CHECK(saw(ze, "permissão para usar /say"));
        ze.net.sendChat("/login senha-do-chefe");
        pump(all, 300);
        CHECK(saw(ze, "Login feito: grupo admin"));
        ze.net.sendChat("/perms");
        pump(all, 300);
        CHECK(saw(ze, "admin"));
        {
            std::lock_guard l(h.lm);
            for (auto& line : h.logs) CHECK(line.find("senha-do-chefe") == std::string::npos && line.find("senha-errada") == std::string::npos);
        }
        auto audit = h.server->console("audit 50");
        CHECK(audit.find("Mod (#") != std::string::npos && audit.find("| kick | Alvo") != std::string::npos);
        CHECK(audit.find("| negado |") != std::string::npos && audit.find("| login | grupo admin") != std::string::npos);
        CHECK(audit.find("login-falhou") != std::string::npos);
        // 5 segredos errados seguidos derrubam quem está chutando
        for (int i = 0; i < 5; i++) {
            mod.net.sendChat("/login chute" + std::to_string(i));
            pump(all, 1600); // o limite de chat (5 seguidas, depois 1 a cada 1,5 s) também vale para /login
        }
        pump(all, 300);
        CHECK(mod.net.status() == Client::Status::Disconnected && mod.bot.disconnectReason.find("/login") != std::string::npos);
    });

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
