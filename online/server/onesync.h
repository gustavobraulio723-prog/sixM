#pragma once
// OneSync do servidor lv: o servidor é a fonte da verdade do estado das entidades em rede.
//
// - Tabela de toda entidade em rede (veículos/peds/objetos que os clientes criam), com dono.
//   Os jogadores entram como "âncoras": a posição deles decide relevância e posse. O estado dos
//   jogadores continua indo no Snapshot normal (o caminho de interpolação dos jogadores não muda).
// - Dono: quem criou; só o dono manda o estado. Migra quando o dono sai, ou fica longe (ownerKeepRadius)
//   e outro jogador está perto; sem ninguém perto, fica sem dono (congelada no servidor) até alguém chegar.
//   Quem entra no carro pede a posse (Claim); carro ocupado pelo dono não troca.
// - Relevância por cliente: só entidades dentro de `radius` (com histerese para sair); ao entrar vai um Spawn,
//   ao sair um Despawn; os dois são reenviados até o cliente confirmar.
// - Delta contra o último estado que o cliente confirmou (seq + bits de ack, estilo Quake 3), com posição
//   relativa de 16 bits quando cabe.
// - Orçamento de bytes por cliente e prioridade: cada entidade acumula prioridade por tick (perto vale mais);
//   o pacote leva as de maior prioridade até o orçamento acabar.
// Tudo aqui é lógica pura (sem sockets): o server.cpp chama onMessage/update/build. Testes: online/tests/onesync_tests.cpp.
#include "../net/protocol.h"
#include "../net/sync.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <functional>
#include <map>
#include <vector>

namespace lvserver {
namespace onesync {

using lvnet::sync::NetState;
namespace S = lvnet::sync;

struct Config {
    bool enabled = false;          // "onesync": true no server.json
    float radius = 300.f;          // m: entidade relevante para um jogador até aqui
    float hysteresis = 20.f;       // m: depois de entrar, só sai além de radius + hysteresis
    float nearRadius = 60.f;       // m: prioridade cheia até aqui, metade até 2x, um quarto além
    float ownerKeepRadius = 150.f; // m: dono mais longe que isso perde a posse para alguém mais perto
    float createRadius = 60.f;     // m: só cria entidade perto de si
    float claimRadius = 8.f;       // m: pedir a posse só colado na entidade
    float maxSpeed = 150.f;        // m/s: estado mais rápido que isso é recusado
    int bytesPerSecond = 32000;    // orçamento por cliente (snapshot de jogadores + sync)
    int maxPerPlayer = 16;         // entidades criadas por jogador
    int maxEntities = 2048;
    int maxScope = 256;            // entidades no escopo de um cliente (as mais perto)
    int orphanSeconds = 600;       // sem dono por mais que isso: some
    int migrateDwellMs = 1000;     // dono longe: espera isso antes de trocar (evita pingue-pongue)
    int resendTicks = 3;           // op obrigatória sem confirmação: reenvia a cada N ticks
    int fullAfter = 24;            // updates sem confirmação: manda o estado inteiro (Spawn) de novo
    int keepaliveTicks = 30;       // sem nada a mandar: um Sync vazio a cada N ticks (o cliente sabe que o OneSync está ligado)
};

struct Entity {
    uint16_t id = 0;
    uint8_t kind = 1;
    uint64_t model = 0;
    uint16_t owner = S::kNoOwner;
    uint16_t creator = S::kNoOwner;
    NetState state;
    uint16_t lastSeq = 0;
    bool hasSeq = false;
    int64_t updatedAt = 0, ownerChangedAt = 0, orphanSince = 0;
};

struct Player {
    float x = 0, y = 0, z = 0; // metros
};

struct Stats {
    uint64_t created = 0, denied = 0, statesOk = 0, statesRejected = 0, claims = 0, claimsDenied = 0;
    uint64_t migrations = 0, orphaned = 0, deleted = 0;
    uint64_t packets = 0, bytes = 0, spawns = 0, despawns = 0, updates = 0, owners = 0, fulls = 0;
    uint64_t budgetCut = 0; // ops que ficaram para depois por falta de orçamento
};

// distância (m) de um jogador até uma entidade
inline float distM(const Player& p, const NetState& s) {
    float dx = p.x - s.pos[0] / 100.f, dy = p.y - s.pos[1] / 100.f, dz = p.z - s.pos[2] / 100.f;
    return std::sqrt(dx * dx + dy * dy + dz * dz);
}

// Peso de prioridade por tick: perto 1, até 2x nearRadius 0.5, além 0.25.
inline float tierWeight(float d, float nearRadius) { return d <= nearRadius ? 1.f : d <= 2 * nearRadius ? 0.5f : 0.25f; }

// Relevância com histerese: quem já conhece a entidade só a perde além de radius + hysteresis.
inline bool inScope(float d, bool known, const Config& c) { return d <= c.radius + (known ? c.hysteresis : 0.f); }

// Quem deve ser o dono agora. players: só jogadores conectados com posição.
inline uint16_t decideOwner(const Entity& e, const std::map<uint16_t, Player>& players, int64_t now, const Config& c) {
    auto nearest = [&](float maxD, uint16_t skip) {
        uint16_t best = S::kNoOwner;
        float bd = maxD;
        for (auto& [id, p] : players) {
            if (id == skip) continue;
            float d = distM(p, e.state);
            if (d <= bd) bd = d, best = id;
        }
        return best;
    };
    float assign = c.ownerKeepRadius * 0.8f;
    if (e.owner != S::kNoOwner) {
        auto it = players.find(e.owner);
        if (it != players.end()) {
            if (e.state.flags & S::kFlagOccupied) return e.owner;
            if (distM(it->second, e.state) <= c.ownerKeepRadius) return e.owner;
            if (now - e.ownerChangedAt < c.migrateDwellMs) return e.owner;
            return nearest(assign, e.owner); // ninguém perto: fica sem dono (o dono longe não vê mais a entidade)
        }
    }
    return nearest(assign, S::kNoOwner);
}

class World {
public:
    Config cfg;
    Stats stats;
    std::map<uint16_t, Entity> ents;

    explicit World(Config c = {}) : cfg(c) {}

    // Sync v2: quem pode ver o quê (dimensões). Vazio = todos veem tudo.
    std::function<bool(uint16_t player, uint16_t ent)> visible;
    // Sync v2: o servidor decide o dono (motorista sentado). Devolve false se a entidade não existe.
    bool assignOwner(uint16_t id, uint16_t player, int64_t now) {
        auto it = ents.find(id);
        if (it == ents.end()) return false;
        Entity& e = it->second;
        if (e.owner != player) {
            e.owner = player;
            e.ownerChangedAt = now;
            e.hasSeq = false;
            stats.claims++;
        }
        return true;
    }
    // Sync v2: ninguém dirige mais (o motorista desceu): limpa "ocupado" para o OneSync poder reatribuir.
    void clearOccupied(uint16_t id) {
        auto it = ents.find(id);
        if (it != ents.end()) it->second.state.flags &= (uint8_t)~S::kFlagOccupied;
    }

    // Posições dos jogadores neste tick (só quem tem estado).
    void setPlayers(std::map<uint16_t, Player> p) { players_ = std::move(p); }
    bool enabledFor(uint16_t player) const {
        auto it = views_.find(player);
        return it != views_.end() && it->second.enabled;
    }
    size_t ownedBy(uint16_t player) const {
        size_t n = 0;
        for (auto& [id, e] : ents) n += e.owner == player;
        return n;
    }

    void playerLeft(uint16_t player) {
        views_.erase(player);
        players_.erase(player);
        for (auto& [id, e] : ents)
            if (e.owner == player) {
                e.owner = S::kNoOwner;
                e.state.flags &= (uint8_t)~S::kFlagOccupied;
                e.hasSeq = false;
                e.ownerChangedAt = 0; // a próxima update() escolhe outro sem esperar
                e.orphanSince = std::max<int64_t>(1, lastNow_);
            }
    }

    // Uma mensagem Sync* do cliente (type = lvnet::sync::kMsg*). Devolve false se malformada.
    bool onMessage(uint16_t player, uint8_t type, lvnet::Reader& b, int64_t now) {
        lastNow_ = now;
        View& v = views_[player];
        if (type == S::kMsgAck) {
            uint16_t newest = b.u16();
            uint32_t bits = b.u32();
            if (!b.ok()) return false;
            v.enabled = true;
            applyAck(v, newest, bits);
            return true;
        }
        if (!v.enabled) return true; // precisa do SyncAck de abertura antes
        switch (type) {
        case S::kMsgCreate: {
            uint16_t local = b.u16();
            uint8_t kind = b.u8();
            uint64_t model = S::u64(b);
            NetState st = S::readState(b);
            if (!b.ok()) return false;
            onCreate(v, player, local, kind, model, st, now);
            return true;
        }
        case S::kMsgState: {
            uint8_t n = b.u8();
            for (int i = 0; i < n; i++) {
                uint16_t id = b.u16(), seq = b.u16();
                NetState st = S::readState(b);
                if (!b.ok()) return false;
                onState(player, id, seq, st, now);
            }
            return true;
        }
        case S::kMsgClaim: {
            uint16_t id = b.u16();
            if (!b.ok()) return false;
            onClaim(player, id, now);
            return true;
        }
        case S::kMsgDelete: {
            uint16_t id = b.u16();
            if (!b.ok()) return false;
            auto it = ents.find(id);
            if (it != ents.end() && it->second.owner == player) {
                ents.erase(it);
                stats.deleted++;
            }
            return true;
        }
        default: return true;
        }
    }

    // Uma vez por tick: posse (migração) e limpeza de entidades abandonadas.
    void update(int64_t now) {
        lastNow_ = now;
        for (auto it = ents.begin(); it != ents.end();) {
            Entity& e = it->second;
            uint16_t o = decideOwner(e, players_, now, cfg);
            if (o != e.owner) {
                if (o == S::kNoOwner) e.orphanSince = std::max<int64_t>(1, now);
                e.owner = o;
                e.ownerChangedAt = now;
                e.hasSeq = false;
                stats.migrations++;
            }
            if (e.owner == S::kNoOwner && e.orphanSince && now - e.orphanSince > cfg.orphanSeconds * 1000LL) {
                it = ents.erase(it);
                stats.orphaned++;
                continue;
            }
            ++it;
        }
    }

    // Monta a mensagem Sync deste tick para `player` (tipo + tamanho + corpo, para ir num pacote lv).
    // budget = bytes que ainda cabem neste tick. Devolve false se não há nada a mandar.
    bool build(uint16_t player, uint32_t tick, size_t budget, lvnet::Writer& w) {
        auto vit = views_.find(player);
        auto pit = players_.find(player);
        if (vit == views_.end() || !vit->second.enabled) return false;
        View& v = vit->second;
        const size_t cap = lvnet::kMaxPacket - 8 - 3 - 3; // cabeçalho lv, cabeçalho da mensagem, seq + n
        size_t room = std::min(cap, std::max<size_t>(budget, 48)); // um mínimo para despawn/owner/created andarem

        // 1) escopo
        struct Cand {
            float d;
            uint16_t id;
        };
        std::vector<Cand> scope;
        if (pit != players_.end()) {
            for (auto& [id, e] : ents) {
                if (visible && !visible(player, id)) continue;
                auto k = v.known.find(id);
                bool known = k != v.known.end() && !k->second.despawning;
                float d = distM(pit->second, e.state);
                if (inScope(d, known, cfg)) scope.push_back({d, id});
            }
            std::sort(scope.begin(), scope.end(), [](auto& a, auto& b) { return a.d < b.d; });
            if ((int)scope.size() > cfg.maxScope) scope.resize(cfg.maxScope);
        }
        std::map<uint16_t, float> dist;
        for (auto& c : scope) dist[c.id] = c.d;

        // 2) ops obrigatórias (pequenas): despawn, owner, created
        std::vector<Op> ops;
        size_t used = 0;
        auto due = [&](uint32_t last) { return last == 0 || tick - last >= (uint32_t)cfg.resendTicks; };
        for (auto& [id, k] : v.known) {
            if (!dist.count(id)) {
                if (!k.despawning) {
                    k.despawning = true;
                    k.gen++;
                    k.lastSent = 0;
                }
                if (due(k.lastSent) && used + 3 <= room) {
                    ops.push_back({S::kOpDespawn, id, k.gen});
                    used += 3, k.lastSent = tick;
                }
            }
        }
        for (auto& c : v.created) {
            if (due(c.lastSent) && used + 6 <= room) {
                Op o{S::kOpCreated, c.netId, 0};
                o.local = c.local, o.reason = c.reason;
                ops.push_back(o);
                used += 6, c.lastSent = tick;
            }
        }
        // 3) spawns e updates por prioridade
        struct Pick {
            float prio;
            uint16_t id;
        };
        std::vector<Pick> picks;
        for (auto& c : scope) {
            Entity& e = ents[c.id];
            Known& k = v.known[c.id];
            if (k.despawning) { // voltou ao escopo antes de confirmar o despawn: nasce de novo
                k.despawning = false;
                k.spawnAcked = false;
                k.gen++;
                k.lastSent = 0;
            }
            if (k.spawnAcked && k.ownerAcked != e.owner && due(k.ownerSent) && used + 5 <= room) {
                Op o{S::kOpOwner, c.id, k.gen};
                o.owner = e.owner;
                ops.push_back(o);
                used += 5, k.ownerSent = tick;
            }
            float wgt = tierWeight(c.d, cfg.nearRadius);
            bool want;
            if (!k.spawnAcked) want = due(k.lastSent), wgt *= 4;
            else if (e.owner == player) want = false; // o dono é a fonte; não precisa de update
            else want = S::deltaBits(k.base, e.state) != 0 || k.inflight >= cfg.fullAfter;
            if (!want) {
                v.prio.erase(c.id);
                continue;
            }
            float& p = v.prio[c.id];
            p += wgt;
            picks.push_back({p, c.id});
        }
        std::erase_if(v.prio, [&](auto& kv) { return !dist.count(kv.first); });
        std::sort(picks.begin(), picks.end(), [](auto& a, auto& b) { return a.prio > b.prio || (a.prio == b.prio && a.id < b.id); });
        for (auto& pk : picks) {
            Entity& e = ents[pk.id];
            Known& k = v.known[pk.id];
            bool full = !k.spawnAcked || k.inflight >= cfg.fullAfter;
            size_t size;
            uint8_t bits = 0;
            if (full) size = 1 + 2 + 1 + 8 + 2 + S::kStateSize;
            else bits = S::deltaBits(k.base, e.state), size = 1 + 2 + 2 + S::deltaSize(bits);
            if (used + size > room) {
                stats.budgetCut++;
                continue; // fica com a prioridade acumulada para o próximo tick
            }
            Op o{full ? S::kOpSpawn : S::kOpUpdate, pk.id, k.gen};
            o.st = e.state, o.owner = e.owner, o.bits = bits, o.base = k.baseSeq, o.baseState = k.base;
            ops.push_back(o);
            used += size;
            v.prio.erase(pk.id);
            if (full) {
                k.lastSent = tick;
                k.ownerSent = tick;
                if (k.spawnAcked) stats.fulls++;
            } else {
                k.inflight++;
            }
        }
        if (ops.empty() && v.lastPacketTick && tick - v.lastPacketTick < (uint32_t)cfg.keepaliveTicks) return false;
        v.lastPacketTick = tick ? tick : 1;

        // 4) escreve
        v.seq++;
        if (v.seq == 0) v.seq = 1;
        size_t at = lvnet::beginMsg(w, (lvnet::Msg)S::kMsgSync);
        w.u16(v.seq);
        w.u8((uint8_t)std::min<size_t>(ops.size(), 255));
        if (ops.size() > 255) ops.resize(255);
        for (auto& o : ops) {
            w.u8(o.op);
            switch (o.op) {
            case S::kOpSpawn: {
                const Entity& e = ents[o.id];
                w.u16(o.id), w.u8(e.kind), S::u64(w, e.model), w.u16(o.owner), S::writeState(w, o.st);
                stats.spawns++;
                break;
            }
            case S::kOpDespawn: w.u16(o.id), stats.despawns++; break;
            case S::kOpUpdate: w.u16(o.id), w.u16(o.base), S::writeDelta(w, o.bits, o.baseState, o.st), stats.updates++; break;
            case S::kOpOwner: w.u16(o.id), w.u16(o.owner), stats.owners++; break;
            case S::kOpCreated: w.u16(o.local), w.u16(o.id), w.u8(o.reason); break;
            }
        }
        lvnet::endMsg(w, at);
        Sent& s = v.ring[v.seq % v.ring.size()];
        s.seq = v.seq;
        s.used = true;
        s.ops = std::move(ops);
        stats.packets++;
        return true;
    }

private:
    struct Known {
        bool spawnAcked = false, despawning = false;
        uint32_t gen = 0;     // muda a cada saída/entrada no escopo: confirmações velhas não valem
        uint16_t baseSeq = 0; // seq do pacote cujo estado o cliente confirmou
        NetState base;
        uint16_t ownerAcked = S::kNoOwner;
        uint32_t lastSent = 0, ownerSent = 0; // tick do último spawn/despawn e owner enviados
        int inflight = 0;                     // updates mandados desde a última confirmação
    };
    struct Op {
        uint8_t op;
        uint16_t id;
        uint32_t gen;
        NetState st{};
        uint16_t owner = S::kNoOwner, base = 0, local = 0;
        uint8_t bits = 0, reason = 0;
        NetState baseState{};
    };
    struct Sent {
        uint16_t seq = 0;
        bool used = false;
        std::vector<Op> ops;
    };
    struct CreatedReply {
        uint16_t local, netId;
        uint8_t reason;
        uint32_t lastSent = 0;
    };
    struct View {
        bool enabled = false;
        uint32_t lastPacketTick = 0;
        std::map<uint16_t, Known> known;
        std::map<uint16_t, float> prio;
        std::array<Sent, 64> ring{};
        uint16_t seq = 0;
        std::vector<CreatedReply> created;     // respostas a Create, até confirmar
        std::map<uint16_t, uint16_t> localMap; // localId -> netId (retransmissões do Create)
    };

    void applyAck(View& v, uint16_t newest, uint32_t bits) {
        // do mais velho para o mais novo: spawn antes do despawn seguinte, etc.
        std::vector<Sent*> hit;
        for (auto& s : v.ring)
            if (s.used && S::AckWindow::covers(newest, bits, s.seq)) hit.push_back(&s);
        std::sort(hit.begin(), hit.end(), [&](Sent* a, Sent* b) { return S::seqNewer(b->seq, a->seq); });
        for (Sent* s : hit) {
            for (auto& o : s->ops) {
                if (o.op == S::kOpCreated) {
                    std::erase_if(v.created, [&](auto& c) { return c.local == o.local; });
                    continue;
                }
                auto it = v.known.find(o.id);
                if (it == v.known.end() || it->second.gen != o.gen) continue;
                Known& k = it->second;
                switch (o.op) {
                case S::kOpSpawn:
                    if (k.despawning) break;
                    k.spawnAcked = true, k.base = o.st, k.baseSeq = s->seq, k.inflight = 0, k.ownerAcked = o.owner;
                    break;
                case S::kOpUpdate:
                    if (k.spawnAcked && S::seqNewer(s->seq, k.baseSeq)) k.base = o.st, k.baseSeq = s->seq, k.inflight = 0;
                    break;
                case S::kOpOwner: k.ownerAcked = o.owner; break;
                case S::kOpDespawn:
                    if (k.despawning) v.known.erase(it);
                    break;
                }
            }
            s->used = false;
            s->ops.clear();
        }
    }

    void onCreate(View& v, uint16_t player, uint16_t local, uint8_t kind, uint64_t model, const NetState& st, int64_t now) {
        auto reply = [&](uint16_t netId, uint8_t reason) {
            for (auto& c : v.created)
                if (c.local == local) return;
            v.created.push_back({local, netId, reason});
        };
        auto lm = v.localMap.find(local);
        if (lm != v.localMap.end()) { // Create repetido (o Created se perdeu): mesma resposta
            reply(lm->second, 0);
            return;
        }
        auto pit = players_.find(player);
        uint8_t deny = 0;
        if (kind < 1 || kind > 3) deny = S::kDenyBadKind;
        else if (!S::plausible(st)) deny = S::kDenyImplausible;
        else if (pit == players_.end() || distM(pit->second, st) > cfg.createRadius) deny = S::kDenyTooFar;
        else if ((int)createdBy(player) >= cfg.maxPerPlayer) deny = S::kDenyLimitPlayer;
        else if ((int)ents.size() >= cfg.maxEntities) deny = S::kDenyLimitServer;
        uint16_t id = deny ? 0 : allocId();
        if (!deny && !id) deny = S::kDenyLimitServer;
        if (deny) {
            stats.denied++;
            reply(0, deny);
            return;
        }
        Entity e;
        e.id = id, e.kind = kind, e.model = model, e.owner = player, e.creator = player, e.state = st;
        e.updatedAt = now, e.ownerChangedAt = now;
        ents[id] = e;
        v.localMap[local] = id;
        stats.created++;
        reply(id, 0);
    }

    void onState(uint16_t player, uint16_t id, uint16_t seq, const NetState& st, int64_t now) {
        auto it = ents.find(id);
        if (it == ents.end() || it->second.owner != player) return void(stats.statesRejected++);
        Entity& e = it->second;
        if (e.hasSeq && !S::seqNewer(seq, e.lastSeq)) return void(stats.statesRejected++);
        if (!S::plausible(st)) return void(stats.statesRejected++);
        if (e.hasSeq) {
            float dt = std::max(0.05f, (now - e.updatedAt) / 1000.f);
            double d2 = 0;
            for (int i = 0; i < 3; i++) d2 += std::pow(((double)st.pos[i] - e.state.pos[i]) / 100.0, 2);
            if (std::sqrt(d2) > cfg.maxSpeed * dt + 5.f) return void(stats.statesRejected++);
        }
        e.state = st;
        e.lastSeq = seq;
        e.hasSeq = true;
        e.updatedAt = now;
        stats.statesOk++;
    }

    void onClaim(uint16_t player, uint16_t id, int64_t now) {
        auto it = ents.find(id);
        auto pit = players_.find(player);
        if (it == ents.end() || pit == players_.end()) return void(stats.claimsDenied++);
        Entity& e = it->second;
        if (e.owner == player) return;
        bool ownerHere = e.owner != S::kNoOwner && players_.count(e.owner);
        if (distM(pit->second, e.state) > cfg.claimRadius || (ownerHere && (e.state.flags & S::kFlagOccupied)))
            return void(stats.claimsDenied++);
        e.owner = player;
        e.ownerChangedAt = now;
        e.hasSeq = false;
        stats.claims++;
    }

    size_t createdBy(uint16_t player) const {
        size_t n = 0;
        for (auto& [id, e] : ents) n += e.creator == player;
        return n;
    }
    uint16_t allocId() {
        for (int tries = 0; tries < 0x8000; tries++) {
            uint16_t id = next_++;
            if (next_ > S::kLastNetId || next_ < S::kFirstNetId) next_ = S::kFirstNetId;
            if (id >= S::kFirstNetId && id <= S::kLastNetId && !ents.count(id)) return id;
        }
        return 0;
    }

    std::map<uint16_t, Player> players_;
    std::map<uint16_t, View> views_;
    uint16_t next_ = S::kFirstNetId;
    int64_t lastNow_ = 0;
};

} // namespace onesync
} // namespace lvserver
