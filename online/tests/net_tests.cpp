// Testes da rede: protocolo, servidor e cliente de verdade conversando por UDP em localhost.
#include "../net/client.h"
#include "../net/appearance.h"
#include "../net/discord.h"
#include "../net/license.h"
#include <nlohmann/json.hpp>
#include "../server/server.h"
#include "../sim/bot.h"

#include <atomic>
#include <filesystem>
#include <fstream>
#include <cstdio>
#include <cstring>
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
        std::filesystem::remove_all(d);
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
        std::filesystem::remove_all(d);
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
        std::filesystem::remove_all(d);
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
        CHECK(!j.is_discarded());
        auto& ch = j["accounts"][lvserver::AccountStore::keyOf(a.net.license)]["characters"][0];
        CHECK(ch["hasPosition"] == true && std::fabs(ch["pos"][0].get<float>() - 42) < 0.01f);
        std::filesystem::remove_all(d);
    });

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
