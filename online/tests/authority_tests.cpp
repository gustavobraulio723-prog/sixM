// Testes do sync v2 (servidor autoritativo, online/server/authority.h).
// Parte 1: lógica pura (movimento, teleporte, assentos, dimensões, bags).
// Parte 2: servidor de verdade em loopback com 64 bots UDP (cliente cru, sem lvnet::Client): 60 honestos andando,
//          1 speedhack, 1 teleporte (com o flag antigo de teleporte do cliente), 1 que tenta subir a vida, 1 que dirige.
//          Mede banda por bot, erro de posição visto pelos outros, recusas e correções.
#include "../server/server.h"
#include "../net/protocol.h"
#include "../net/socket.h"
#include "../net/sync.h"
#include "../net/sync2.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <map>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

using namespace lvnet;
using namespace lvserver;
namespace A = lvserver::authority;
using json = nlohmann::json;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)
template <class F>
static void test(const char* name, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) { failed++; printf("FAIL - %s: %s\n", name, e.what()); }
    fflush(stdout);
}

static PlayerState at(float x, float y, float z, uint16_t flags = 0) {
    PlayerState p;
    p.x = x, p.y = y, p.z = z, p.flags = flags;
    return p;
}

// ------------------------------------------------------------------ parte 2: bots crus

struct RawBot {
    enum Kind { Honest, Speed, Teleport, Health, Driver };
    Kind kind = Honest;
    UdpSocket s;
    Address srv;
    uint16_t id = 0;
    uint32_t token = 0, nonce = 0;
    bool connected = false, welcomed = false, kicked = false;
    std::string kickReason;
    float pos[3] = {0, 0, 0}, center[2] = {0, 0}, ang = 0, heading = 0;
    float speed = 6.f; // m/s
    int64_t t0 = 0, lastSend = 0;
    struct Snap { uint32_t tick = 0; View view; };
    std::array<Snap, 32> hist{};
    uint32_t lastTick = 0;
    uint64_t rx = 0, tx = 0;
    int corrections = 0;
    int vitalsHp = -1;
    std::vector<std::pair<std::string, json>> events;
    std::vector<std::pair<uint16_t, std::vector<uint8_t>>> relOut; // eventos C->S até o RelAck
    uint16_t nextRid = 1;
    int64_t lastRel = 0;
    bool inCar = true, seated = false;
    bool drivesCar = false; // manda o SyncState do carro (é o dono)
    uint16_t carSeq = 0;

    void send(Writer& w) {
        s.send(srv, w.data(), (int)w.size());
        tx += w.size();
    }
    void hello(const std::string& name) {
        Writer w(64);
        writeHeader(w, 0);
        size_t at = beginMsg(w, Msg::Hello);
        w.u32(nonce);
        w.str8(name);
        w.str8("authority-test");
        endMsg(w, at);
        send(w);
    }
    void relAck(uint16_t rid) {
        Writer w(16);
        writeHeader(w, token);
        size_t at = beginMsg(w, Msg::RelAck);
        w.u16(rid);
        endMsg(w, at);
        send(w);
    }
    void event(const std::string& name, const json& args) {
        Writer m(128);
        size_t at = beginMsg(m, Msg::Event);
        uint16_t rid = nextRid++;
        m.u16(rid);
        m.str8(name);
        m.str16(args.dump());
        endMsg(m, at);
        relOut.push_back({rid, m.bytes()});
        lastRel = 0;
    }
    void raw(uint8_t type, const std::vector<uint8_t>& body) {
        Writer w(64 + body.size());
        writeHeader(w, token);
        size_t at = beginMsg(w, (Msg)type);
        w.raw(body.data(), body.size());
        endMsg(w, at);
        send(w);
    }
    const View& view() const { return hist[lastTick % hist.size()].view; }

    void receive() {
        uint8_t buf[2048];
        Address from;
        int n;
        while ((n = s.recv(buf, sizeof buf, from)) >= 0) {
            rx += n;
            Reader r(buf, n);
            uint32_t tok;
            if (!readHeader(r, tok)) continue;
            while (r.left() >= 3) {
                uint8_t type = r.u8();
                Reader b = r.sub(r.u16());
                if (!r.ok()) break;
                switch ((Msg)type) {
                case Msg::Welcome:
                    if (b.u32() == nonce && !connected) {
                        id = b.u16();
                        token = b.u32();
                        connected = true;
                    }
                    break;
                case Msg::Snapshot: {
                    uint32_t tick = b.u32(), base = b.u32();
                    b.u32(); b.u16(); b.u16();
                    uint16_t cnt = b.u16();
                    View v;
                    if (base && hist[base % hist.size()].tick == base) v = hist[base % hist.size()].view;
                    bool ok = b.ok();
                    for (int i = 0; ok && i < cnt; i++) ok = readEntityDelta(b, v);
                    if (!ok || tick <= lastTick) break;
                    hist[tick % hist.size()] = {tick, std::move(v)};
                    lastTick = tick;
                    break;
                }
                case Msg::Event: {
                    uint16_t rid = b.u16();
                    std::string name = b.str8(), args = b.str16();
                    if (!b.ok()) break;
                    relAck(rid);
                    json a = json::parse(args, nullptr, false);
                    if (name == "__v2:welcome") welcomed = true;
                    if (name == "__v2:seat" && a.is_array() && a.size() >= 3 && a[0] == id) seated = a[2].get<int>() >= 0;
                    if (name == "__lv:teleport" && a.is_array() && a.size() >= 3)
                        for (int i = 0; i < 3; i++) pos[i] = a[i].get<float>();
                    events.push_back({name, a});
                    break;
                }
                case Msg::Chat: {
                    uint16_t rid = b.u16();
                    relAck(rid);
                    break;
                }
                case Msg::RelAck: {
                    uint16_t rid = b.u16();
                    std::erase_if(relOut, [&](auto& o) { return o.first == rid; });
                    break;
                }
                case Msg::Bye:
                    kicked = true;
                    kickReason = b.str8();
                    break;
                case Msg::Vitals: {
                    uint8_t k = b.u8();
                    for (int i = 0; i < k; i++) {
                        uint16_t who = b.u16(), hp = b.u16();
                        b.u16(); b.u32(); b.u8();
                        if (b.ok() && who == id) vitalsHp = hp;
                    }
                    break;
                }
                default:
                    if (type == lvnet::sync2::kMsgCorrect) {
                        b.u32(); b.u8();
                        float c[3] = {b.f32(), b.f32(), b.f32()};
                        if (!b.ok()) break;
                        corrections++;
                        if (kind == Honest || kind == Driver) // um cliente honesto se reconcilia; os trapaceiros ignoram
                            for (int i = 0; i < 3; i++) pos[i] = c[i];
                    }
                    break;
                }
            }
        }
    }

    // um frame: move e manda State (+V2Hello até o welcome, + eventos pendentes)
    void frame(int64_t now) {
        if (!connected || kicked) return;
        float dt = lastSend ? (now - lastSend) / 1000.f : 0.033f;
        lastSend = now;
        uint16_t flags = 0;
        switch (kind) {
        case Honest:
        case Driver: {
            if (kind == Driver && !inCar) break; // desceu: parado, a pé
            // sem assento dado pelo servidor o motorista só pode andar a pé; com assento, 25 m/s
            float sp = kind == Driver && !seated ? 6.f : speed;
            ang += sp * dt / 30.f; // círculo de 30 m
            pos[0] = center[0] + 30.f * std::cos(ang);
            pos[1] = center[1] + 30.f * std::sin(ang);
            if (kind == Driver) flags = 1;
            break;
        }
        case Speed: pos[0] += 60.f * dt; break; // 60 m/s a pé
        case Teleport:
            if ((now - t0) / 2000 != (now - t0 - (int64_t)(dt * 1000)) / 2000) pos[0] += 500.f, flags = 2; // 500 m com o flag antigo
            break;
        case Health: break;
        }
        Writer w(256);
        writeHeader(w, token);
        size_t at = beginMsg(w, Msg::State);
        w.u32((uint32_t)(now - t0 + 1));
        w.u32(lastTick);
        w.u16(10);
        PlayerState p = at_(flags);
        writePlayerState(w, p);
        endMsg(w, at);
        if (!welcomed) {
            size_t h = beginMsg(w, (Msg)lvnet::sync2::kMsgHello);
            w.u8(lvnet::sync2::kProto);
            endMsg(w, h);
        }
        if (now - lastRel >= 250)
            for (auto& [rid, m] : relOut)
                if (w.size() + m.size() < kMaxPacket) w.raw(m.data(), m.size()), lastRel = now;
        send(w);
        if (drivesCar) {
            Writer cw(64);
            cw.u8(1);
            cw.u16(lvnet::sync::kFirstNetId);
            cw.u16(++carSeq);
            lvnet::sync::NetState st;
            for (int k = 0; k < 3; k++) st.pos[k] = (int32_t)(pos[k] * 100);
            st.flags = lvnet::sync::kFlagOccupied;
            lvnet::sync::writeState(cw, st);
            raw(lvnet::sync::kMsgState, cw.bytes());
        }
    }
    PlayerState at_(uint16_t flags) const {
        PlayerState p = at(pos[0], pos[1], pos[2], flags);
        p.heading = heading;
        return p;
    }
};

struct Harness {
    std::unique_ptr<Server> server;
    std::atomic<bool> stop{false};
    std::thread th;
    std::vector<std::string> logs;
    std::mutex lm;
    explicit Harness(Config cfg) {
        cfg.port = 0;
        cfg.admin.bansFile.clear();
        cfg.admin.auditFile.clear();
        cfg.accountsFile.clear();
        cfg.resourcesDir = "/nonexistent-authority-test";
        server = std::make_unique<Server>([this](const std::string& s) { std::lock_guard l(lm); logs.push_back(s); });
        std::string err;
        if (!server->start(cfg, &err)) throw std::runtime_error(err);
        th = std::thread([this] { server->run(stop); });
    }
    ~Harness() {
        stop = true;
        th.join();
    }
};

static double pct(std::vector<double> v, double p) {
    if (v.empty()) return 0;
    std::sort(v.begin(), v.end());
    return v[std::min(v.size() - 1, (size_t)(p * v.size()))];
}

int main() {
    // ------------------------------------------------------------------ parte 1: lógica
    test("v109 limbo: canonico abaixo de voidZ aceita subir perto (o jogo devolvendo o ped), mas nao teleporte longe", [] {
        A::Config c;
        c.version = 2;
        A::Authority a(c);
        a.join(1, 0);
        CHECK(a.propose(1, at(-490.7f, -1813.1f, 6), 1, 0) == A::Move::Ok);
        int64_t t = 0;
        float z = 6;
        uint32_t ct = 2;
        while (z > -309) { t += 1000; z -= 60; CHECK(a.propose(1, at(-490.7f, -1813.1f, z), ct++, t) == A::Move::Ok); }
        CHECK(a.get(1)->c.pos[2] < c.voidZ);
        CHECK(a.propose(1, at(5000, 5000, 10), ct++, t + 100) == A::Move::Speed); // longe no plano: nao
        CHECK(a.propose(1, at(-490.8f, -1813.4f, 4.6f), ct++, t + 200) == A::Move::Ok); // o jogo pos no chao
        CHECK(a.get(1)->c.pos[2] > 0);
    });
    test("v109 limbo: posicao salva nunca abaixo de voidZ (fica a ultima boa)", [] {
        A::Config c;
        c.version = 2;
        A::Authority a(c);
        a.join(1, 0);
        float out[4];
        float fundo[4] = {-490.7f, -1813.4f, -309.5f, 0};
        CHECK(!a.savePos(1, fundo, out)); // nenhuma boa ainda: nao salva
        CHECK(a.propose(1, at(-490.7f, -1813.1f, 6), 1, 0) == A::Move::Ok);
        CHECK(a.savePos(1, fundo, out) && out[2] == 6.f);
        float bom[4] = {1, 2, 3, 4};
        CHECK(a.savePos(1, bom, out) && out[0] == 1 && out[2] == 3);
        CHECK(a.inVoid(-309.5f) && !a.inVoid(6.f) && a.inVoid(NAN));
    });
    test("v109 limbo: mais de voidRespawnMs abaixo de voidZ -> renascer (uma vez), sair zera", [] {
        A::Config c;
        c.version = 2;
        A::Authority a(c);
        a.join(1, 0);
        CHECK(!a.voidTick(1, -309, 1000));
        CHECK(!a.voidTick(1, -309, 3500));
        CHECK(a.voidTick(1, -309, 4000));
        CHECK(!a.voidTick(1, -309, 4100)); // relogio recomecou
        CHECK(!a.voidTick(1, 5, 5000));
        CHECK(!a.voidTick(1, -309, 6000));
        CHECK(!a.voidTick(1, -309, 8999));
        CHECK(a.voidTick(1, -309, 9000));
        a.teleport(1, 0, 0, 5, 0, 9500); // teleporte zera o relogio do limbo
        CHECK(!a.voidTick(1, -309, 9600));
        CHECK(a.stats.voidRespawns == 2);
    });
    test("v109 correcoes param depois de maxCorrections; preso -> ponto de nascer; depois aceita o cliente", [] {
        A::Config c;
        c.version = 2;
        A::Authority a(c);
        a.join(1, 0);
        CHECK(a.propose(1, at(0, 0, 10), 1, 0) == A::Move::Ok);
        uint32_t ct = 2;
        int64_t t = 0;
        int sent = 0, stuck = 0;
        // cliente que nunca chega no canonico (o jogo poe ele em outro lugar toda vez)
        for (int i = 0; i < 200; i++) {
            t += 100;
            a.propose(1, at(500, 0, 10), ct++, t);
            if (a.takeCorrection(1, t)) sent++;
            if (a.takeStuck(1)) { stuck++; a.teleport(1, 0, 0, 10, 0, t); }
            if (a.get(1)->c.pos[0] == 500) break; // aceitou (resync)
        }
        CHECK(sent > 0 && sent <= (c.maxStuckRespawns + 1) * c.maxCorrections);
        CHECK(stuck == c.maxStuckRespawns);
        CHECK(a.get(1)->c.pos[0] == 500);
        CHECK(a.stats.resyncs == 1);
        // aceito: contadores zerados
        CHECK(a.get(1)->corrStreak == 0 && a.get(1)->stuckCount == 0);
    });
    test("v109 correcoes: um aceito no meio zera a sequencia", [] {
        A::Config c;
        c.version = 2;
        A::Authority a(c);
        a.join(1, 0);
        CHECK(a.propose(1, at(0, 0, 10), 1, 0) == A::Move::Ok);
        uint32_t ct = 2;
        int64_t t = 0;
        for (int r = 0; r < 10; r++) {
            for (int i = 0; i < 3; i++) { t += 250; a.propose(1, at(500, 0, 10), ct++, t); CHECK(a.takeCorrection(1, t)); }
            t += 250;
            CHECK(a.propose(1, at(0, 0, 10), ct++, t) == A::Move::Ok);
        }
        CHECK(!a.takeStuck(1));
        CHECK(a.stats.stuck == 0);
    });
    test("movimento honesto aceito, speedhack recusado e corrigido", [] {
        A::Authority a(A::Config{});
        a.cfg.version = 2;
        a.join(1, 0);
        CHECK(a.propose(1, at(0, 0, 10), 1, 0) == A::Move::Ok);
        CHECK(a.propose(1, at(0.25f, 0, 10), 2, 33) == A::Move::Ok);       // 7.5 m/s
        CHECK(a.propose(1, at(10.f, 0, 10), 3, 66) == A::Move::Speed);     // 10 m em 33 ms
        CHECK(a.get(1)->c.pos[0] == 0.25f);                                // canônico não mudou
        CHECK(a.takeCorrection(1, 66));
        CHECK(!a.takeCorrection(1, 100));                                  // cadência das correções
        // esperar não libera o salto: o relógio recomeçou
        CHECK(a.propose(1, at(30.f, 0, 10), 4, 700) == A::Move::Speed);  // 30 m em 0.6 s
        CHECK(a.propose(1, at(1.f, 0, 10), 5, 800) == A::Move::Ok);        // reconciliou
        CHECK(!a.get(1)->needCorrect);
    });
    test("queda livre ok, subir voando a pé não, velocidade de veículo só com assento do servidor", [] {
        A::Config c;
        c.version = 2;
        A::Authority a(c);
        a.join(1, 0);
        CHECK(a.propose(1, at(0, 0, 100), 1, 0) == A::Move::Ok);
        CHECK(a.propose(1, at(0, 0, 70), 2, 1000) == A::Move::Ok);         // caiu 30 m em 1 s
        CHECK(a.propose(1, at(0, 0, 100), 3, 2000) == A::Move::Speed);     // subiu 30 m em 1 s
        CHECK(a.propose(1, at(40, 0, 70), 4, 3000, nullptr) == A::Move::Speed); // flag de veículo sem assento: não vale
        float vp[3] = {0, 0, 70};
        CHECK(a.sit(1, 0x8000, 0, vp) == A::SeatNo::Ok);
        vp[0] = 40;
        CHECK(a.propose(1, at(40, 0, 70, 1), 5, 4000, vp) == A::Move::Ok); // sentado: 40 m/s ok
        vp[0] = 100;
        CHECK(a.propose(1, at(41, 0, 70, 1), 6, 4100, vp) == A::Move::Leash); // longe do carro
    });
    test("limites do mapa, NaN e cadência", [] {
        A::Config c;
        c.version = 2;
        c.maxStatesPerSecond = 10;
        A::Authority a(c);
        a.join(1, 0);
        CHECK(a.propose(1, at(0, 0, 0), 1, 0) == A::Move::Ok);
        CHECK(a.propose(1, at(1e6f, 0, 0), 2, 10) == A::Move::Bounds);
        CHECK(a.propose(1, at(NAN, 0, 0), 3, 20) == A::Move::NotFinite);
        int rate = 0;
        for (int i = 0; i < 30; i++) rate += a.propose(1, at(0, 0, 0), 10 + i, 30) == A::Move::Rate;
        CHECK(rate >= 20);
        CHECK(a.propose(1, at(0, 0, 0), 5, 2000) == A::Move::Stale); // clientTime voltou para trás
    });
    test("teleporte do servidor: espera o cliente chegar, ignora posições velhas, corrige depois da janela", [] {
        A::Authority a(A::Config{});
        a.cfg.version = 2;
        a.join(1, 0);
        CHECK(a.propose(1, at(0, 0, 0), 1, 0) == A::Move::Ok);
        a.teleport(1, 1000, 0, 0, 90, 100);
        CHECK(a.propose(1, at(1, 0, 0), 2, 200) == A::Move::Teleporting);  // ainda no lugar velho
        CHECK(!a.get(1)->needCorrect);
        CHECK(a.propose(1, at(1000.5f, 0, 0), 3, 300) == A::Move::Ok);     // chegou
        a.teleport(1, 0, 0, 0, 0, 1000);
        CHECK(a.propose(1, at(1000, 0, 0), 4, 1000 + a.cfg.teleportGraceMs + 1) == A::Move::Teleporting);
        CHECK(a.get(1)->needCorrect);                                      // passou da janela: manda de novo
    });
    test("assentos: distância, ocupado, troca, saída, veículo some", [] {
        A::Authority a(A::Config{});
        a.cfg.version = 2;
        a.join(1, 0), a.join(2, 0);
        a.propose(1, at(0, 0, 0), 1, 0);
        a.propose(2, at(20, 0, 0), 1, 0);
        float vp[3] = {2, 0, 0};
        CHECK(a.sit(1, 0x8000, 0, vp) == A::SeatNo::Ok);
        CHECK(a.sit(2, 0x8000, 1, vp) == A::SeatNo::TooFar);
        a.propose(2, at(3, 0, 0), 2, 5000);
        CHECK(a.sit(2, 0x8000, 0, vp) == A::SeatNo::Taken);
        CHECK(a.sit(2, 0x8000, 1, vp) == A::SeatNo::Ok);
        CHECK(a.sit(2, 0x8000, 99, vp) == A::SeatNo::BadSeat);
        CHECK(a.sit(1, 0x8001, 0, nullptr) == A::SeatNo::NoVehicle);
        CHECK(a.driverOf(0x8000) == 1 && a.occupants(0x8000).size() == 2);
        CHECK(a.unseat(1) == 0x8000 && a.driverOf(0x8000) == 0xFFFF);
        auto out = a.vehicleGone(0x8000);
        CHECK(out.size() == 1 && out[0] == 2 && a.get(2)->c.vehicle == lvnet::sync2::kNoVehicle);
    });
    test("dimensões e state bags", [] {
        A::Authority a(A::Config{});
        a.cfg.version = 2;
        a.join(1, 0), a.join(2, 0);
        CHECK(a.sameBucket(1, 2));
        a.setPlayerBucket(2, 5);
        CHECK(!a.sameBucket(1, 2) && a.bucketOf(2) == 5);
        CHECK(a.setBag("global", "clima", "\"chuva\""));
        CHECK(a.setBag("player:2", "emprego", "\"policia\""));
        CHECK(a.bagVisibleTo("global", 1) && !a.bagVisibleTo("player:2", 1) && a.bagVisibleTo("player:2", 2));
        CHECK(a.pending.size() == 2 && a.pending[0].version == 1);
        CHECK(a.setBag("global", "clima", "\"chuva\"") && a.pending.size() == 2); // igual: não replica
        CHECK(a.setBag("global", "clima", "") && a.pending.back().json.empty());
        CHECK(!a.setBag("global", "x", std::string(5000, 'a')));
        a.leave(2);
        CHECK(a.pending.back().bag == "player:2" && a.pending.back().key.empty());
    });

    // ------------------------------------------------------------------ parte 2: 64 bots
    test("64 bots em loopback: banda, erro de posição, trapaças recusadas", [] {
        Config cfg;
        cfg.maxPlayers = 64;
        cfg.tickRate = 30;
        cfg.sync.version = 2;
        cfg.onesync.enabled = true;
        cfg.combat.spawnProtectionMs = 0;
        Harness h(cfg);
        const int N = 64;
        std::vector<std::unique_ptr<RawBot>> bots;
        Address srv;
        CHECK(Address::resolve("127.0.0.1", h.server->port(), srv));
        int64_t t0 = nowMs();
        for (int i = 0; i < N; i++) {
            auto b = std::make_unique<RawBot>();
            CHECK(b->s.open(0));
            b->srv = srv;
            b->nonce = 1000 + i;
            b->t0 = t0;
            b->kind = i == 60 ? RawBot::Speed : i == 61 ? RawBot::Teleport : i == 62 ? RawBot::Health : i == 63 ? RawBot::Driver : RawBot::Honest;
            // todos num raio de ~150 m (todos se veem: pior caso de banda)
            b->center[0] = 100.f * std::cos(i * 0.7f);
            b->center[1] = 100.f * std::sin(i * 0.7f);
            b->ang = i * 0.37f;
            b->pos[0] = b->center[0] + 30.f * std::cos(b->ang);
            b->pos[1] = b->center[1] + 30.f * std::sin(b->ang);
            b->pos[2] = 10;
            if (b->kind == RawBot::Driver) b->speed = 25.f;
            bots.push_back(std::move(b));
        }
        // conectar
        for (int tries = 0; tries < 100; tries++) {
            int ok = 0;
            for (int i = 0; i < N; i++) {
                auto& b = *bots[i];
                if (!b.connected) b.hello("bot" + std::to_string(i));
                b.receive();
                ok += b.connected;
            }
            if (ok == N) break;
            std::this_thread::sleep_for(std::chrono::milliseconds(20));
        }
        for (auto& b : bots) CHECK(b->connected);

        // roda ~14 s a 30 Hz; mede banda entre 4 s e 12 s; erro de posição a cada 0.5 s
        std::vector<double> err;
        std::map<int, std::vector<std::pair<int64_t, float>>> seenSpeed; // como os outros veem o speedhack (x)
        uint64_t rx0 = 0, tx0 = 0, rx1 = 0, tx1 = 0;
        int64_t start = nowMs(), lastErr = 0;
        bool bandStarted = false, bandDone = false, healthStep1 = false, healthStep2 = false, seatAsked = false, bagSet = false, bucketSet = false, cfgSet = false, exited = false;
        while (nowMs() - start < 14000) {
            int64_t now = nowMs();
            for (auto& b : bots) b->receive();
            for (auto& b : bots) b->frame(now);
            int64_t el = now - start;
            auto& hb = *bots[62];
            if (!healthStep1 && el > 1000) { // cai para 120 (aceito: dano do ambiente)
                healthStep1 = true;
                hb.raw((uint8_t)Msg::Loadout, {0, 0, 0, 0, 120, 0, 0, 0});
            }
            if (!healthStep2 && el > 2000) { // tenta voltar para 200 (tem de ser ignorado)
                healthStep2 = true;
                for (int k = 0; k < 5; k++) hb.raw((uint8_t)Msg::Loadout, {0, 0, 0, 0, 200, 0, 100, 0});
            }
            auto& d = *bots[63];
            if (!seatAsked && el > 1500) { // o motorista cria o carro (OneSync) e pede o assento 0
                seatAsked = true;
                d.raw(lvnet::sync::kMsgAck, {0, 0, 0, 0, 0, 0});
                Writer cw(64);
                cw.u16(1);
                cw.u8(1);
                lvnet::sync::u64(cw, 0x1234);
                lvnet::sync::NetState st;
                for (int k = 0; k < 3; k++) st.pos[k] = (int32_t)(d.pos[k] * 100);
                st.flags = lvnet::sync::kFlagOccupied;
                lvnet::sync::writeState(cw, st);
                d.raw(lvnet::sync::kMsgCreate, cw.bytes());
                d.event("__v2:seat", json::array({lvnet::sync::kFirstNetId, 0}));
                d.drivesCar = true;
            }
            if (!bagSet && el > 3000) {
                bagSet = true;
                CHECK(h.server->setStateBag("global", "clima", "\"chuva\""));
            }
            if (!bucketSet && el > 12500) { // bot 5 vai para a dimensão 7
                bucketSet = true;
                h.server->setPlayerBucket(bots[5]->id, 7);
            }
            if (!exited && el > 9000) { // o motorista desce: State sem bit0 tem de liberar o assento
                exited = true;
                d.inCar = false;
                d.drivesCar = false;
            }
            if (!cfgSet && el > 13000) {
                cfgSet = true;
                CHECK(h.server->v2Set("footSpeed", "20") == "sync footSpeed = 20");
            }
            if (!bandStarted && el >= 4000) {
                bandStarted = true;
                for (int i = 0; i < 60; i++) rx0 += bots[i]->rx, tx0 += bots[i]->tx;
            }
            if (!bandDone && el >= 12000) {
                bandDone = true;
                for (int i = 0; i < 60; i++) rx1 += bots[i]->rx, tx1 += bots[i]->tx;
            }
            if (el > 4000 && el < 12000 && now - lastErr >= 500) {
                lastErr = now;
                for (int i = 0; i < 60; i += 3) {
                    auto& v = bots[i]->view();
                    for (int j = 0; j < 60; j++) {
                        if (j == i) continue;
                        auto it = v.find(bots[j]->id);
                        if (it == v.end()) continue;
                        float dx = it->second.x - bots[j]->pos[0], dy = it->second.y - bots[j]->pos[1];
                        err.push_back(std::sqrt(dx * dx + dy * dy));
                    }
                    auto it = v.find(bots[60]->id);
                    if (it != v.end()) seenSpeed[i].push_back({now, it->second.x});
                }
            }
            std::this_thread::sleep_for(std::chrono::milliseconds(33));
        }
        // ver o resultado depois de o bucket mudar
        for (int k = 0; k < 30; k++) {
            int64_t now = nowMs();
            for (auto& b : bots) b->receive(), b->frame(now);
            std::this_thread::sleep_for(std::chrono::milliseconds(33));
        }

        json st = json::parse(h.server->authorityJson());
        double secs = 8.0;
        double down = (rx1 - rx0) * 8.0 / 1000.0 / secs / 60.0, up = (tx1 - tx0) * 8.0 / 1000.0 / secs / 60.0;
        int honestCorr = 0, honestKicked = 0;
        for (int i = 0; i < 60; i++) honestCorr += bots[i]->corrections, honestKicked += bots[i]->kicked;
        // maior velocidade com que os outros viram o speedhack andar
        double maxSeen = 0;
        for (auto& [i, v] : seenSpeed)
            for (size_t k = 1; k < v.size(); k++)
                maxSeen = std::max(maxSeen, std::fabs(v[k].second - v[k - 1].second) / ((v[k].first - v[k - 1].first) / 1000.0));
        int bagGot = 0, seatGot = 0, cfgWelcome = 0, cfgPushed = 0, seatFreed = 0;
        for (int i = 0; i < 60; i++)
            for (auto& [n, a] : bots[i]->events) seatFreed += n == "__v2:seat" && a.size() >= 3 && a[0] == bots[63]->id && a[2] == -1;
        printf("     motorista desceu: assento liberado anunciado a %d/60 (corr. %d, expulso %d)\n", seatFreed, bots[63]->corrections, (int)bots[63]->kicked);
        for (int i = 0; i < 60; i++)
            for (auto& [n, a] : bots[i]->events) {
                cfgWelcome += n == "__v2:welcome" && a.size() >= 4 && a[3]["tickRate"] == 30;
                cfgPushed += n == "__v2:config" && a.size() >= 1 && a[0]["footSpeed"] == 20;
            }
        printf("     regras do servidor: no welcome de %d/60, mudança em tempo real recebida por %d/60\n", cfgWelcome, cfgPushed);
        CHECK(cfgWelcome >= 60 && cfgPushed >= 60);
        for (int i = 0; i < 60; i++)
            for (auto& [n, a] : bots[i]->events) {
                bagGot += n == "__v2:bag" && a.size() >= 3 && a[0] == "global" && a[2] == "chuva";
                seatGot += n == "__v2:seat" && a.size() >= 3 && a[0] == bots[63]->id && a[2] == 0;
            }
        bool fiveSeesNobody = true, nobodySeesFive = true;
        for (auto& [id, e] : bots[5]->view()) if (kindOf(e.flags) == EntityKind::Player) fiveSeesNobody = false;
        for (int i = 0; i < 60; i++) if (i != 5 && bots[i]->view().count(bots[5]->id)) nobodySeesFive = false;

        printf("     64 bots, 30 Hz, todos se vendo: por bot honesto %.1f kbit/s descendo, %.1f kbit/s subindo\n", down, up);
        printf("     erro de posição visto pelos outros: média %.2f m, p95 %.2f m, máx %.2f m (%zu amostras)\n",
               err.empty() ? 0.0 : [&] { double s = 0; for (double e : err) s += e; return s / err.size(); }(), pct(err, 0.95), pct(err, 1.0), err.size());
        printf("     servidor: %s\n", st.dump().c_str());
        printf("     honestos: %d correções, %d expulsos | speedhack: %d correções, expulso=%d (\"%s\"), visto andando a no máx. %.1f m/s\n",
               honestCorr, honestKicked, bots[60]->corrections, (int)bots[60]->kicked, bots[60]->kickReason.c_str(), maxSeen);
        printf("     teleporte: %d correções, expulso=%d | vida: servidor diz %d depois de pedir 200 | motorista: %d correções\n",
               bots[61]->corrections, (int)bots[61]->kicked, bots[62]->vitalsHp, bots[63]->corrections);
        printf("     bag global recebido por %d/60, assento do motorista anunciado a %d/60, bucket 7: bot5 vê ninguém=%d, ninguém vê bot5=%d\n",
               bagGot, seatGot, (int)fiveSeesNobody, (int)nobodySeesFive);

        CHECK(honestCorr == 0 && honestKicked == 0);
        CHECK(bots[60]->corrections > 10 && maxSeen <= cfg.sync.footSpeed + 10);
        CHECK(bots[61]->corrections > 0);
        CHECK(bots[62]->vitalsHp == 120);
        CHECK(bots[63]->corrections == 0);
        CHECK(pct(err, 0.95) < 3.0);
        CHECK(bagGot >= 60); // o bot cru não descarta eventos repetidos
        CHECK(seatGot >= 55); // os que estão no mesmo bucket (o bot 5 muda só no fim)
        CHECK(fiveSeesNobody && nobodySeesFive);
        CHECK(st["seatsOk"].get<int>() == 1);
        CHECK(seatFreed >= 55);
    });

    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
