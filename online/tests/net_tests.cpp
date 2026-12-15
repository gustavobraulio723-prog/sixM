// Testes da rede: protocolo, servidor e cliente de verdade conversando por UDP em localhost.
#include "../net/client.h"
#include "../net/discord.h"
#include <nlohmann/json.hpp>
#include "../server/server.h"
#include "../master/master.h"
#include "../sim/bot.h"

#include <atomic>
#include <cstdio>
#include <cstring>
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

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
