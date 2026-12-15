// Testes do OneSync (lógica pura do servidor + um receptor igual ao do cliente Rust, sem sockets).
#include "../server/onesync.h"

#include <cstdio>
#include <functional>
#include <cstdlib>
#include <map>
#include <random>
#include <vector>

using namespace lvserver::onesync;
namespace S = lvnet::sync;
using lvnet::Reader;
using lvnet::Writer;

static int fails = 0, checks = 0;
#define CHECK(c)                                                                \
    do {                                                                        \
        checks++;                                                               \
        if (!(c)) { fails++; std::printf("FALHOU %s:%d  %s\n", __FILE__, __LINE__, #c); } \
    } while (0)

static NetState at(float xm, float ym = 0, uint8_t flags = 0) {
    NetState s;
    s.pos[0] = (int32_t)(xm * 100), s.pos[1] = (int32_t)(ym * 100), s.pos[2] = 0;
    s.flags = flags;
    return s;
}

// Receptor: o mesmo algoritmo de multiplayer/crates/client/src/onesync.rs (anel de estados por seq).
struct Receiver {
    struct Ent {
        uint8_t kind = 0;
        uint64_t model = 0;
        uint16_t owner = S::kNoOwner;
        uint16_t lastOp = 0;
        std::vector<std::pair<uint16_t, NetState>> ring; // (seq, estado) mais novos no fim
        NetState cur() const { return ring.back().second; }
    };
    std::map<uint16_t, Ent> ents;
    std::map<uint16_t, uint16_t> created; // local -> netId
    S::AckWindow win;
    int badBase = 0;
    // Mensagem Sync completa (tipo+tamanho+corpo)
    void apply(const uint8_t* p, size_t n) {
        Reader r(p, n);
        uint8_t type = r.u8();
        Reader b = r.sub(r.u16());
        if (!r.ok() || type != S::kMsgSync) return;
        uint16_t seq = b.u16();
        uint8_t count = b.u8();
        if (!win.receive(seq)) return;
        for (int i = 0; i < count && b.ok(); i++) {
            uint8_t op = b.u8();
            if (op == S::kOpSpawn) {
                uint16_t id = b.u16();
                uint8_t kind = b.u8();
                uint64_t model = S::u64(b);
                uint16_t owner = b.u16();
                NetState st = S::readState(b);
                auto it = ents.find(id);
                if (it != ents.end() && S::seqNewer(it->second.lastOp, seq)) continue;
                Ent& e = ents[id];
                e.kind = kind, e.model = model, e.owner = owner, e.lastOp = seq;
                e.ring.push_back({seq, st}); // reenvio de spawn não apaga as bases anteriores
                std::sort(e.ring.begin(), e.ring.end(), [](auto& a, auto& c) { return S::seqNewer(c.first, a.first); });
                if (e.ring.size() > 32) e.ring.erase(e.ring.begin());
            } else if (op == S::kOpDespawn) {
                uint16_t id = b.u16();
                auto it = ents.find(id);
                if (it != ents.end() && !S::seqNewer(it->second.lastOp, seq)) ents.erase(it);
            } else if (op == S::kOpUpdate) {
                uint16_t id = b.u16(), base = b.u16();
                auto it = ents.find(id);
                const NetState* bs = nullptr;
                if (it != ents.end())
                    for (auto& [s, st] : it->second.ring)
                        if (s == base) bs = &st;
                NetState st = S::readDelta(b, bs ? *bs : NetState{});
                if (!bs) { badBase++; continue; }
                auto& ring = it->second.ring;
                ring.push_back({seq, st});
                // mantém ordenado por seq (pacotes fora de ordem) e no máximo 32
                std::sort(ring.begin(), ring.end(), [](auto& a, auto& c) { return S::seqNewer(c.first, a.first); });
                if (ring.size() > 32) ring.erase(ring.begin());
            } else if (op == S::kOpOwner) {
                uint16_t id = b.u16(), owner = b.u16();
                auto it = ents.find(id);
                if (it != ents.end()) it->second.owner = owner;
            } else if (op == S::kOpCreated) {
                uint16_t local = b.u16(), id = b.u16();
                b.u8();
                created[local] = id;
            }
        }
    }
    void ackTo(World& w, uint16_t player, int64_t now) {
        Writer m;
        m.u16(win.newest), m.u32(win.bits);
        Reader r(m.data(), m.size());
        w.onMessage(player, S::kMsgAck, r, now);
    }
};

static void sendMsg(World& w, uint16_t player, uint8_t type, const std::function<void(Writer&)>& body, int64_t now) {
    Writer m;
    body(m);
    Reader r(m.data(), m.size());
    w.onMessage(player, type, r, now);
}
static void create(World& w, uint16_t player, uint16_t local, const NetState& st, int64_t now) {
    sendMsg(w, player, S::kMsgCreate, [&](Writer& m) { m.u16(local), m.u8(1), S::u64(m, 0x1234), S::writeState(m, st); }, now);
}
static void state(World& w, uint16_t player, uint16_t id, uint16_t seq, const NetState& st, int64_t now) {
    sendMsg(w, player, S::kMsgState, [&](Writer& m) { m.u8(1), m.u16(id), m.u16(seq), S::writeState(m, st); }, now);
}

static void testWire() {
    NetState a = at(10, 20), b = a;
    b.pos[0] += 150, b.rot[2] = 900;
    uint8_t bits = S::deltaBits(a, b);
    CHECK(bits == (S::kBitPos16 | S::kBitRot));
    Writer w;
    S::writeDelta(w, bits, a, b);
    CHECK(w.size() == S::deltaSize(bits));
    Reader r(w.data(), w.size());
    CHECK(S::readDelta(r, a) == b);
    NetState far = a;
    far.pos[1] += 100000; // 1 km: não cabe em i16
    CHECK(S::deltaBits(a, far) == S::kBitPos);
    CHECK(S::deltaBits(a, a) == 0);
    S::AckWindow win;
    CHECK(win.receive(5) && win.receive(7) && !win.receive(7) && win.receive(6) && !win.receive(5));
    CHECK(S::AckWindow::covers(win.newest, win.bits, 5) && S::AckWindow::covers(win.newest, win.bits, 6));
    CHECK(!S::AckWindow::covers(win.newest, win.bits, 4));
    CHECK(win.receive(65535)); // 8 atrás de 7 (volta do u16), ainda na janela
    CHECK(S::seqNewer(1, 65535) && !S::seqNewer(65535, 1));
}

static void testOwnership() {
    Config c;
    std::map<uint16_t, Player> ps{{1, {0, 0, 0}}, {2, {50, 0, 0}}};
    Entity e;
    e.state = at(10);
    e.owner = 1;
    CHECK(decideOwner(e, ps, 10000, c) == 1); // dono perto fica
    ps[1] = {500, 0, 0};                      // dono foi para longe
    e.ownerChangedAt = 9500;
    CHECK(decideOwner(e, ps, 10000, c) == 1);  // ainda dentro do tempo mínimo
    CHECK(decideOwner(e, ps, 20000, c) == 2);  // migra para o mais perto
    e.state.flags = S::kFlagOccupied;
    CHECK(decideOwner(e, ps, 20000, c) == 1); // dirigindo: não troca
    e.state.flags = 0;
    ps.erase(1); // dono saiu
    CHECK(decideOwner(e, ps, 20000, c) == 2);
    ps[2] = {900, 0, 0}; // ninguém perto
    CHECK(decideOwner(e, ps, 20000, c) == S::kNoOwner);
    e.owner = S::kNoOwner;
    ps[3] = {20, 0, 0};
    CHECK(decideOwner(e, ps, 20000, c) == 3); // sem dono: o primeiro que chega assume
    CHECK(tierWeight(10, 60) == 1.f && tierWeight(100, 60) == 0.5f && tierWeight(200, 60) == 0.25f);
    CHECK(inScope(310, true, c) && !inScope(310, false, c) && !inScope(321, true, c));
}

static void testCreateValidateAndClaim() {
    World w;
    w.setPlayers({{1, {0, 0, 0}}, {2, {5, 0, 0}}});
    Receiver r1;
    r1.ackTo(w, 1, 0); // abre o OneSync para o jogador 1
    create(w, 1, 7, at(3), 0);
    CHECK(w.ents.size() == 1);
    create(w, 1, 7, at(3), 0); // retransmissão: não cria outra
    CHECK(w.ents.size() == 1);
    create(w, 1, 8, at(5000), 0); // longe demais
    CHECK(w.ents.size() == 1 && w.stats.denied == 1);
    create(w, 2, 1, at(3), 0); // jogador 2 não abriu o OneSync: ignorado
    CHECK(w.ents.size() == 1);
    uint16_t id = w.ents.begin()->first;
    CHECK(id >= S::kFirstNetId);
    // só o dono manda estado, seq precisa subir, nada de teleporte
    state(w, 2, id, 1, at(4), 100);
    CHECK(w.ents[id].state == at(3));
    state(w, 1, id, 1, at(4), 100);
    CHECK(w.ents[id].state == at(4));
    state(w, 1, id, 1, at(4.5), 150);
    CHECK(w.ents[id].state == at(4)); // seq repetido
    state(w, 1, id, 2, at(4000), 200);
    CHECK(w.ents[id].state == at(4)); // 4 km em 50 ms
    // claim: ocupado pelo dono -> não
    state(w, 1, id, 3, at(4, 0, S::kFlagOccupied), 300);
    Receiver r2;
    r2.ackTo(w, 2, 300);
    sendMsg(w, 2, S::kMsgClaim, [&](Writer& m) { m.u16(id); }, 300);
    CHECK(w.ents[id].owner == 1);
    state(w, 1, id, 4, at(4), 400); // desceu do carro
    sendMsg(w, 2, S::kMsgClaim, [&](Writer& m) { m.u16(id); }, 400);
    CHECK(w.ents[id].owner == 2);
    state(w, 1, id, 5, at(4.2), 450);
    CHECK(w.ents[id].state == at(4)); // ex-dono não manda mais
    state(w, 2, id, 1, at(4.2), 450); // novo dono começa do seq que quiser
    CHECK(w.ents[id].state == at(4.2));
    // limite por jogador
    Config c;
    c.maxPerPlayer = 2;
    World w2(c);
    w2.setPlayers({{1, {0, 0, 0}}});
    Receiver r;
    r.ackTo(w2, 1, 0);
    for (uint16_t l = 1; l <= 5; l++) create(w2, 1, l, at(1), 0);
    CHECK(w2.ents.size() == 2 && w2.stats.denied == 3);
}

// Simula N ticks com perda de pacotes: o receptor tem que terminar com o mesmo estado do servidor.
static void testDeltaConvergesUnderLoss() {
    for (int lossPct : {0, 20, 50}) {
        World w;
        std::map<uint16_t, Player> ps{{1, {0, 0, 0}}, {2, {10, 0, 0}}};
        w.setPlayers(ps);
        Receiver owner, viewer;
        owner.ackTo(w, 1, 0);
        viewer.ackTo(w, 2, 0);
        for (uint16_t l = 0; l < 10; l++) create(w, 1, l, at(l * 3.f), 0);
        std::mt19937 rng(42 + lossPct);
        std::vector<uint16_t> ids;
        for (auto& [id, e] : w.ents) ids.push_back(id);
        uint16_t seq = 0;
        for (uint32_t t = 1; t <= 300; t++) {
            int64_t now = t * 33;
            seq++;
            for (size_t i = 0; i < ids.size(); i++) {
                if (t > 250) continue; // depois param: tem que convergir
                NetState s = w.ents[ids[i]].state;
                s.pos[0] += (i % 3) * 7, s.pos[1] += 5, s.rot[2] = (int16_t)(t * 10 + i);
                state(w, 1, ids[i], seq, s, now);
            }
            w.update(now);
            Writer m;
            if (w.build(2, t, 2000, m) && (int)(rng() % 100) >= lossPct) viewer.apply(m.data(), m.size());
            if ((int)(rng() % 100) >= lossPct) viewer.ackTo(w, 2, now);
            Writer m1;
            if (w.build(1, t, 2000, m1)) owner.apply(m1.data(), m1.size());
            owner.ackTo(w, 1, now);
        }
        int same = 0;
        for (auto id : ids)
            if (viewer.ents.count(id) && viewer.ents[id].cur() == w.ents[id].state) same++;
        std::printf("  perda %d%%: %d/%zu entidades iguais ao servidor, bases faltando %d\n", lossPct, same, ids.size(), viewer.badBase);
        CHECK(same == (int)ids.size());
        CHECK(viewer.badBase == 0);
        CHECK(owner.created.size() == 10);
        for (auto& [l, id] : owner.created) CHECK(owner.ents.count(id) && owner.ents[id].owner == 1);
    }
}

static void testScopeSpawnDespawnAndMigration() {
    World w;
    w.setPlayers({{1, {0, 0, 0}}, {2, {100, 0, 0}}});
    Receiver r1, r2;
    r1.ackTo(w, 1, 0);
    r2.ackTo(w, 2, 0);
    create(w, 1, 1, at(1), 0);
    uint16_t id = w.ents.begin()->first;
    auto run = [&](uint32_t from, uint32_t to) {
        for (uint32_t t = from; t < to; t++) {
            int64_t now = t * 33;
            w.update(now);
            Writer a, b;
            if (w.build(1, t, 4000, a)) r1.apply(a.data(), a.size());
            if (w.build(2, t, 4000, b)) r2.apply(b.data(), b.size());
            r1.ackTo(w, 1, now), r2.ackTo(w, 2, now);
        }
    };
    run(1, 10);
    CHECK(r2.ents.count(id) && r2.ents[id].owner == 1);
    // jogador 2 vai para 1 km: despawn
    w.setPlayers({{1, {0, 0, 0}}, {2, {1000, 0, 0}}});
    run(10, 20);
    CHECK(!r2.ents.count(id));
    // volta: spawn de novo
    w.setPlayers({{1, {0, 0, 0}}, {2, {50, 0, 0}}});
    run(20, 30);
    CHECK(r2.ents.count(id));
    // dono sai: migra para o 2, que fica sabendo (Owner)
    w.playerLeft(1);
    w.setPlayers({{2, {50, 0, 0}}});
    run(30, 40);
    CHECK(w.ents[id].owner == 2);
    CHECK(r2.ents.count(id) && r2.ents[id].owner == 2);
    // ninguém por perto por muito tempo: some
    Config c;
    c.orphanSeconds = 1;
    World w3(c);
    w3.setPlayers({{1, {0, 0, 0}}});
    Receiver r;
    r.ackTo(w3, 1, 0);
    create(w3, 1, 1, at(1), 0);
    w3.playerLeft(1);
    w3.update(100);
    CHECK(w3.ents.size() == 1);
    w3.update(5000);
    CHECK(w3.ents.empty());
}

static void testBudgetPrioritizesNear() {
    Config c;
    c.radius = 1000;
    World w(c);
    std::map<uint16_t, Player> ps{{1, {0, 0, 0}}};
    for (uint16_t p = 2; p <= 5; p++) ps[p] = {(float)(p - 2) * 200.f, 0, 0};
    w.setPlayers(ps);
    Receiver owner;
    owner.ackTo(w, 1, 0);
    // 40 entidades: 10 perto (até 30 m) e 30 longe (600 m+) — criadas pelos jogadores perto delas
    for (uint16_t p = 2; p <= 5; p++) {
        Receiver tmp;
        tmp.ackTo(w, p, 0);
        for (uint16_t l = 0; l < 10; l++) create(w, p, l, at((p - 2) * 200.f + l * 3.f, 1), 0);
    }
    CHECK(w.ents.size() == 40);
    std::map<uint16_t, int> got;
    size_t total = 0;
    uint16_t seq = 1;
    for (uint32_t t = 1; t <= 200; t++) {
        int64_t now = t * 33;
        seq++;
        for (auto& [id, e] : w.ents) {
            NetState s = e.state;
            s.pos[1] += 20; // todos se mexem
            state(w, e.owner, id, seq, s, now);
        }
        w.update(now);
        Writer m;
        if (w.build(1, t, 150, m)) { // orçamento apertado: 150 B/tick
            total += m.size();
            owner.apply(m.data(), m.size());
            Reader r(m.data(), m.size());
            r.u8(), r.u16(), r.u16();
            uint8_t n = r.u8();
            for (int i = 0; i < n; i++) {
                uint8_t op = r.u8();
                uint16_t id = r.u16();
                if (op == S::kOpUpdate) {
                    r.u16();
                    S::readDelta(r, NetState{});
                    got[id]++;
                } else if (op == S::kOpSpawn) {
                    r.u8(), S::u64(r), r.u16(), S::readState(r);
                } else if (op == S::kOpOwner) r.u16();
                else if (op == S::kOpCreated) r.u16(), r.u8();
            }
        }
        owner.ackTo(w, 1, now);
    }
    int nearUpd = 0, farUpd = 0, farMin = 1 << 30;
    for (auto& [id, e] : w.ents) {
        bool nearE = e.state.pos[0] < 6000;
        if (nearE) nearUpd += got[id];
        else farUpd += got[id], farMin = std::min(farMin, got[id]);
    }
    std::printf("  orcamento 150 B/tick: %.0f B/tick usados; updates perto %.1f/entidade, longe %.1f/entidade (min %d)\n", total / 200.0,
                nearUpd / 10.0, farUpd / 30.0, farMin);
    CHECK(total / 200.0 <= 150 + 40);  // dentro do orçamento (mínimo de 48 B para ops obrigatórias)
    CHECK(nearUpd / 10.0 > 2.5 * farUpd / 30.0); // perto atualiza bem mais
    CHECK(farMin > 0);                  // longe não fica sem nada (prioridade acumula)
    CHECK(owner.ents.size() == 40);
}

int main() {
    testWire();
    testOwnership();
    testCreateValidateAndClaim();
    testDeltaConvergesUnderLoss();
    testScopeSpawnDespawnAndMigration();
    testBudgetPrioritizesNear();
    std::printf("onesync_tests: %d verificacoes, %d falhas\n", checks, fails);
    return fails ? 1 : 0;
}
