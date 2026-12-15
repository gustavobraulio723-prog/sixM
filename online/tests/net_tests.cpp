// Testes da rede: protocolo, servidor e cliente de verdade conversando por UDP em localhost.
#include "../net/client.h"
#include "../net/discord.h"
#include "../net/sha256.h"
#include <nlohmann/json.hpp>
#include "../server/server.h"
#include "../sim/bot.h"

#include <atomic>
#include <cstdio>
#include <mutex>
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
            pump(all, 150);
        }
        pump(all, 300);
        CHECK(mod.net.status() == Client::Status::Disconnected && mod.bot.disconnectReason.find("/login") != std::string::npos);
    });

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
