#pragma once
// Sync v2: o SERVIDOR é a autoridade do estado de cada jogador ("sync": 2 no server.json).
//
// O que muda em relação ao caminho antigo (que só ignorava saltos e aceitava o flag de teleporte do cliente):
// - O servidor guarda o estado canônico (posição, velocidade, heading, veículo/assento, dimensão).
//   O State do cliente é só uma PROPOSTA: é conferida (números finitos, limites do mapa, cadência,
//   velocidade a pé / no veículo, queda) e só então vira o estado canônico que vai para os outros.
// - Proposta recusada: o estado canônico fica, o relógio da conferência recomeça (esperar não "libera" um
//   teleporte) e o cliente recebe uma correção (V2Correct) com a posição canônica para se reconciliar.
// - O flag de teleporte do cliente é ignorado: só teleporte do SERVIDOR (spawn, respawn, /tp, script) abre
//   uma janela, e nela só vale chegar no destino.
// - Veículos: o assento é pedido ao servidor (distância, assento livre, mesma dimensão). O motorista vira o
//   dono (quem simula) da entidade OneSync; ao descer/sair, o OneSync reatribui. Velocidade de veículo só
//   vale para quem tem assento dado pelo servidor num veículo que existe. O State de um cliente v2 com o
//   bit0 ("em veículo") apagado libera o assento e o "sendo dirigido" na hora.
// - Dimensões (routing buckets) e state bags (chave/valor replicados por jogador, entidade e global).
// Vida, colete, tiro, morte e respawn já são do servidor (combat.h) e seguem iguais.
//
// Lógica pura, sem rede: o server.cpp chama e manda as mensagens. Testes: online/tests/authority_tests.cpp.
#include "../net/protocol.h"
#include "../net/sync2.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <map>
#include <set>
#include <string>
#include <vector>

namespace lvserver {
namespace authority {

struct Config {
    int version = 1;                  // "sync": 2 liga (1 = caminho antigo)
    float footSpeed = 15.f;           // m/s no plano, a pé (corrida do jogo ~7-8; folga para rolar/empurrão)
    float climbSpeed = 12.f;          // m/s para cima a pé (pulo, escada)
    float fallSpeed = 90.f;           // m/s para baixo (queda livre)
    float vehicleSpeed = 150.f;       // m/s em 3D, sentado num veículo
    float slack = 3.f;                // m de folga em toda conferência (jitter, quantização)
    float boundXY = 20000.f;          // |x|,|y| até aqui (m)
    float minZ = -500.f, maxZ = 5000.f;
    float voidZ = -60.f;              // abaixo disto caiu do mapa (limbo): nao salva, nao prende, renasce (v109)
    float voidRescueXY = 100.f;       // m no plano: saindo do limbo para cima, o cliente pode aparecer ate aqui do canonico
    int voidRespawnMs = 3000;         // tempo no limbo ate o servidor renascer o jogador no ponto de nascer
    int maxCorrections = 5;           // correcoes seguidas sem nenhum State aceito: para de mandar (sem loop infinito)
    int maxStuckRespawns = 2;         // depois de tantos "preso -> ponto de nascer" seguidos, aceita a posicao do cliente
    int maxStatesPerSecond = 90;      // balde de fichas (o cliente manda ~30/s)
    int teleportGraceMs = 4000;       // depois de um teleporte do servidor, quanto esperar o cliente chegar
    int correctionMs = 200;           // correções repetidas no máximo a cada N ms
    int kickViolations = 300;         // recusas acumuladas (cai 1 por segundo) até expulsar; 0 = nunca
    float seatRadius = 6.f;           // m entre o jogador e o veículo para sentar
    float seatLeash = 15.f;           // m: sentado, a posição proposta tem de ficar perto do veículo
    int maxSeats = 16;
    bool clientBags = false;          // cliente pode escrever no próprio bag ("__v2:bag")
    size_t maxBagValue = 4096;        // bytes de JSON por chave
    size_t maxBagKeys = 64;           // chaves por bag
    bool enabled() const { return version >= 2; }
};

enum class Move : uint8_t { Ok, NotFinite, Bounds, Rate, Speed, Teleporting, Leash, Stale };
inline const char* moveName(Move m) {
    switch (m) {
    case Move::Ok: return "ok";
    case Move::NotFinite: return "nan";
    case Move::Bounds: return "fora-do-mapa";
    case Move::Rate: return "cadencia";
    case Move::Speed: return "velocidade";
    case Move::Teleporting: return "teleporte-pendente";
    case Move::Leash: return "longe-do-veiculo";
    case Move::Stale: return "antigo";
    }
    return "?";
}
inline uint8_t reasonOf(Move m) {
    using namespace lvnet::sync2;
    switch (m) {
    case Move::Bounds: return kBounds;
    case Move::Rate: return kRate;
    case Move::Teleporting: return kTeleport;
    case Move::Leash: return kSeat;
    default: return kSpeed;
    }
}

struct Canon {
    float pos[3] = {0, 0, 0};
    float vel[3] = {0, 0, 0};
    float heading = 0;
    uint16_t vehicle = lvnet::sync2::kNoVehicle;
    int8_t seat = -1;
};

struct PlayerAuth {
    Canon c;
    bool has = false;
    uint32_t bucket = 0;
    int64_t checkedAt = 0;     // relógio da conferência de velocidade (recomeça em cada recusa)
    uint32_t lastClientTime = 0;
    bool teleporting = false;
    int64_t teleportUntil = 0;
    double tokens = 0;
    int64_t tokensAt = 0;
    int violations = 0;
    int64_t decayAt = 0;
    bool needCorrect = false;
    Move lastReject = Move::Ok;
    uint32_t rejectedTime = 0;
    int64_t correctedAt = -1000000;
    float excess = 0;          // metros andados além do permitido, acumulados (a folga não se renova a cada pacote)
    int corrStreak = 0;        // correções seguidas sem State aceito
    bool stuck = false;        // desistiu das correções: o servidor deve mandar o jogador para o ponto de nascer
    int stuckCount = 0;        // vezes seguidas que ficou preso (zera quando um State é aceito)
    bool resync = false;       // aceita o próximo State como está (depois de maxStuckRespawns)
    int64_t voidSince = -1;    // desde quando a posição está abaixo de voidZ (-1 = fora do limbo)
    bool hasGood = false;      // última posição boa (acima de voidZ): é ela que vai para o save
    float good[4] = {0, 0, 0, 0};
    uint64_t accepted = 0, rejected = 0, corrections = 0;
};

struct Stats {
    uint64_t stuck = 0, resyncs = 0, voidRespawns = 0;
    uint64_t accepted = 0, corrections = 0, seatsOk = 0, seatsDenied = 0, bagSets = 0, bagDenied = 0;
    std::map<Move, uint64_t> rejected;
};

// Pedido de assento recusado: motivo
enum class SeatNo : uint8_t { Ok = 0, NoVehicle = 1, TooFar = 2, Taken = 3, BadSeat = 4, OtherBucket = 5, NoState = 6 };

struct BagEntry {
    std::string json;
    uint32_t version = 0;
};
struct BagChange {
    std::string bag, key, json; // json vazio = apagado
    uint32_t version = 0;
};

class Authority {
public:
    Config cfg;
    Stats stats;
    std::map<uint16_t, PlayerAuth> players;
    std::map<uint16_t, std::vector<uint16_t>> seats; // veículo -> assento -> jogador (0xFFFF = livre)
    std::map<uint16_t, uint32_t> entityBucket;       // entidades fora do bucket 0
    std::map<std::string, std::map<std::string, BagEntry>> bags;
    std::vector<BagChange> pending;

    explicit Authority(Config c = {}) : cfg(c) {}

    void join(uint16_t id, int64_t now) {
        PlayerAuth p;
        p.tokens = cfg.maxStatesPerSecond;
        p.tokensAt = now;
        p.decayAt = now;
        players[id] = p;
    }
    // Devolve o veículo de que desceu (kNoVehicle se nenhum). Apaga o bag do jogador.
    uint16_t leave(uint16_t id) {
        uint16_t veh = unseat(id);
        players.erase(id);
        dropBag("player:" + std::to_string(id));
        return veh;
    }
    PlayerAuth* get(uint16_t id) {
        auto it = players.find(id);
        return it == players.end() ? nullptr : &it->second;
    }

    // ---------------------------------------------------------------- movimento

    // vehPos: posição do veículo em que o servidor sabe que o jogador está (nullptr = a pé / desconhecida).
    Move propose(uint16_t id, const lvnet::PlayerState& s, uint32_t clientTime, int64_t now, const float* vehPos = nullptr) {
        PlayerAuth* p = get(id);
        if (!p) return Move::Stale;
        decay(*p, now);
        // cadência (balde de fichas)
        p->tokens = std::min<double>(cfg.maxStatesPerSecond, p->tokens + (now - p->tokensAt) * cfg.maxStatesPerSecond / 1000.0);
        p->tokensAt = now;
        if (p->tokens < 1) return reject(*p, Move::Rate, clientTime, now, false);
        p->tokens -= 1;
        if (p->lastClientTime && clientTime && (int32_t)(clientTime - p->lastClientTime) < 0) return reject(*p, Move::Stale, clientTime, now, false);
        float in[3] = {s.x, s.y, s.z};
        float v[3] = {s.vx, s.vy, s.vz};
        for (int i = 0; i < 3; i++)
            if (!std::isfinite(in[i]) || !std::isfinite(v[i])) return reject(*p, Move::NotFinite, clientTime, now, true);
        if (!std::isfinite(s.heading)) return reject(*p, Move::NotFinite, clientTime, now, true);
        if (std::fabs(in[0]) > cfg.boundXY || std::fabs(in[1]) > cfg.boundXY || in[2] < cfg.minZ || in[2] > cfg.maxZ)
            return reject(*p, Move::Bounds, clientTime, now, true);
        // v109: canonico no limbo (caiu pelo chao) -> nao prende o jogador la; aceita subir (noclip, o jogo
        // devolvendo o ped ao chao) perto do mesmo ponto no plano. Teleporte pendente do servidor continua valendo.
        float vdx = in[0] - p->c.pos[0], vdy = in[1] - p->c.pos[1];
        bool voidRescue = p->has && !p->teleporting && p->c.pos[2] < cfg.voidZ && in[2] > p->c.pos[2] &&
                          std::sqrt(vdx * vdx + vdy * vdy) <= cfg.voidRescueXY;
        if (p->resync || voidRescue) {
            p->resync = false;
            p->teleporting = false;
            p->excess = 0;
        } else if (p->has) {
            float d[3] = {in[0] - p->c.pos[0], in[1] - p->c.pos[1], in[2] - p->c.pos[2]};
            if (p->teleporting) {
                float dist = std::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
                float dt = std::max(0.f, (now - p->checkedAt) / 1000.f);
                if (dist > cfg.footSpeed * dt + cfg.slack + 5.f) {
                    // ainda não chegou: sem punir; passou da janela, corrige (manda o teleporte de novo)
                    if (now < p->teleportUntil) {
                        stats.rejected[Move::Teleporting]++;
                        p->rejected++;
                        return Move::Teleporting;
                    }
                    p->checkedAt = now;
                    p->teleportUntil = now + cfg.teleportGraceMs;
                    p->needCorrect = true;
                    p->lastReject = Move::Teleporting;
                    p->rejectedTime = clientTime;
                    stats.rejected[Move::Teleporting]++;
                    p->rejected++;
                    return Move::Teleporting;
                }
                p->teleporting = false;
            } else {
                float dt = std::max(0.f, (now - p->checkedAt) / 1000.f);
                bool seated = p->c.vehicle != lvnet::sync2::kNoVehicle;
                bool inVeh = seated && vehPos; // só assento concedido pelo servidor num veículo que existe
                if (seated && vehPos) {
                    float ex = in[0] - vehPos[0], ey = in[1] - vehPos[1], ez = in[2] - vehPos[2];
                    if (std::sqrt(ex * ex + ey * ey + ez * ez) > cfg.seatLeash) return reject(*p, Move::Leash, clientTime, now, true);
                }
                // Quanto passou do permitido neste passo (negativo = andou devagar e "paga" o excesso de antes).
                // O excesso acumula: muitos passos pequenos acima da velocidade não cabem na folga de cada pacote.
                float over;
                if (inVeh) { // velocidade de veículo só com assento dado pelo servidor
                    over = std::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) - cfg.vehicleSpeed * dt;
                } else {
                    float h = std::sqrt(d[0] * d[0] + d[1] * d[1]);
                    over = std::max({h - cfg.footSpeed * dt, d[2] - cfg.climbSpeed * dt, -d[2] - cfg.fallSpeed * dt});
                }
                float ex = std::max(0.f, p->excess + over);
                if (ex > cfg.slack) return reject(*p, Move::Speed, clientTime, now, true);
                p->excess = ex;
            }
        }
        for (int i = 0; i < 3; i++) p->c.pos[i] = in[i], p->c.vel[i] = v[i];
        p->c.heading = s.heading;
        p->has = true;
        p->checkedAt = now;
        if (clientTime) p->lastClientTime = clientTime;
        p->needCorrect = false;
        p->corrStreak = 0;
        p->stuck = false;
        p->stuckCount = 0;
        // v130: nunca guarda a origem do mapa (o jogo deixa o jogador em 0,0,0 antes de pôr ele no mundo; é mar)
        if (in[2] >= cfg.voidZ && (std::fabs(in[0]) > 2.0f || std::fabs(in[1]) > 2.0f)) {
            p->hasGood = true;
            p->good[0] = in[0], p->good[1] = in[1], p->good[2] = in[2], p->good[3] = s.heading;
        }
        p->accepted++;
        stats.accepted++;
        return Move::Ok;
    }

    // Teleporte do servidor (spawn, respawn, /tp, SetEntityCoords): vira o canônico na hora.
    void teleport(uint16_t id, float x, float y, float z, float heading, int64_t now) {
        PlayerAuth* p = get(id);
        if (!p) return;
        p->c.pos[0] = x, p->c.pos[1] = y, p->c.pos[2] = z;
        p->c.vel[0] = p->c.vel[1] = p->c.vel[2] = 0;
        p->c.heading = heading;
        p->has = true;
        p->teleporting = true;
        p->excess = 0;
        p->teleportUntil = now + cfg.teleportGraceMs;
        p->checkedAt = now;
        p->needCorrect = false;
        p->voidSince = -1;
    }

    // Deve mandar V2Correct agora? (marca a hora do envio). Depois de maxCorrections seguidas sem nenhum State
    // aceito, para de mandar e marca "preso": o server.cpp leva o jogador ao ponto de nascer (takeStuck).
    bool takeCorrection(uint16_t id, int64_t now) {
        PlayerAuth* p = get(id);
        if (!p || !p->needCorrect || now - p->correctedAt < cfg.correctionMs) return false;
        if (cfg.maxCorrections > 0 && p->corrStreak >= cfg.maxCorrections) {
            p->needCorrect = false;
            p->corrStreak = 0;
            if (++p->stuckCount > cfg.maxStuckRespawns) {
                p->resync = true; // nem o ponto de nascer funcionou: aceita o cliente em vez de brigar para sempre
                p->teleporting = false;
                p->stuckCount = 0;
                stats.resyncs++;
            } else {
                p->stuck = true;
                stats.stuck++;
            }
            return false;
        }
        p->corrStreak++;
        p->correctedAt = now;
        p->corrections++;
        stats.corrections++;
        return true;
    }
    // Desistiu das correções e o servidor deve levar o jogador ao ponto de nascer? (consome o pedido)
    bool takeStuck(uint16_t id) {
        PlayerAuth* p = get(id);
        if (!p || !p->stuck) return false;
        p->stuck = false;
        return true;
    }
    // Limbo: z = posição atual conhecida pelo servidor. true = passou voidRespawnMs abaixo de voidZ (renascer agora).
    bool voidTick(uint16_t id, float z, int64_t now) {
        PlayerAuth* p = get(id);
        if (!p) return false;
        if (!(z < cfg.voidZ)) { p->voidSince = -1; return false; }
        if (p->voidSince < 0) p->voidSince = now;
        if (now - p->voidSince < cfg.voidRespawnMs) return false;
        p->voidSince = -1;
        stats.voidRespawns++;
        return true;
    }
    // Posição para salvar: nunca abaixo de voidZ. Devolve false se não houver nenhuma boa (não salva).
    bool savePos(uint16_t id, float cur[4], float out[4]) const {
        if (cur[2] >= cfg.voidZ && std::isfinite(cur[2])) {
            for (int i = 0; i < 4; i++) out[i] = cur[i];
            return true;
        }
        auto it = players.find(id);
        if (it == players.end() || !it->second.hasGood) return false;
        for (int i = 0; i < 4; i++) out[i] = it->second.good[i];
        return true;
    }
    bool inVoid(float z) const { return !(z >= cfg.voidZ); }
    // Expulsar por violações?
    bool shouldKick(uint16_t id) const {
        auto it = players.find(id);
        return cfg.kickViolations > 0 && it != players.end() && it->second.violations >= cfg.kickViolations;
    }

    // ---------------------------------------------------------------- assentos

    // vehPos = posição do veículo (nullptr = não existe). Motorista = assento 0.
    SeatNo sit(uint16_t id, uint16_t veh, int seat, const float* vehPos) {
        PlayerAuth* p = get(id);
        auto deny = [&](SeatNo n) { stats.seatsDenied++; return n; };
        if (!p || !p->has) return deny(SeatNo::NoState);
        if (!vehPos) return deny(SeatNo::NoVehicle);
        if (seat < 0 || seat >= cfg.maxSeats) return deny(SeatNo::BadSeat);
        if (bucketOfEntity(veh) != p->bucket) return deny(SeatNo::OtherBucket);
        float dx = p->c.pos[0] - vehPos[0], dy = p->c.pos[1] - vehPos[1], dz = p->c.pos[2] - vehPos[2];
        bool already = p->c.vehicle == veh; // trocar de assento no mesmo veículo
        if (!already && std::sqrt(dx * dx + dy * dy + dz * dz) > cfg.seatRadius) return deny(SeatNo::TooFar);
        auto& s = seats[veh];
        if ((int)s.size() < cfg.maxSeats) s.resize(cfg.maxSeats, 0xFFFF);
        if (s[seat] != 0xFFFF && s[seat] != id) return deny(SeatNo::Taken);
        unseat(id);
        auto& s2 = seats[veh];
        if ((int)s2.size() < cfg.maxSeats) s2.resize(cfg.maxSeats, 0xFFFF);
        s2[seat] = id;
        p->c.vehicle = veh;
        p->c.seat = (int8_t)seat;
        stats.seatsOk++;
        return SeatNo::Ok;
    }
    // Desce do veículo; devolve qual era (kNoVehicle se a pé).
    uint16_t unseat(uint16_t id) {
        PlayerAuth* p = get(id);
        if (!p || p->c.vehicle == lvnet::sync2::kNoVehicle) return lvnet::sync2::kNoVehicle;
        uint16_t veh = p->c.vehicle;
        auto it = seats.find(veh);
        if (it != seats.end()) {
            for (auto& o : it->second)
                if (o == id) o = 0xFFFF;
            if (std::all_of(it->second.begin(), it->second.end(), [](uint16_t o) { return o == 0xFFFF; })) seats.erase(it);
        }
        p->c.vehicle = lvnet::sync2::kNoVehicle;
        p->c.seat = -1;
        return veh;
    }
    // O veículo sumiu: todos descem. Devolve quem estava dentro.
    std::vector<uint16_t> vehicleGone(uint16_t veh) {
        std::vector<uint16_t> out;
        auto it = seats.find(veh);
        if (it != seats.end())
            for (auto o : it->second)
                if (o != 0xFFFF) out.push_back(o);
        for (auto o : out) unseat(o);
        entityBucket.erase(veh);
        dropBag("entity:" + std::to_string(veh));
        return out;
    }
    uint16_t driverOf(uint16_t veh) const {
        auto it = seats.find(veh);
        return it == seats.end() || it->second.empty() ? 0xFFFF : it->second[0];
    }
    std::vector<std::pair<int, uint16_t>> occupants(uint16_t veh) const {
        std::vector<std::pair<int, uint16_t>> out;
        auto it = seats.find(veh);
        if (it != seats.end())
            for (size_t i = 0; i < it->second.size(); i++)
                if (it->second[i] != 0xFFFF) out.push_back({(int)i, it->second[i]});
        return out;
    }

    // ---------------------------------------------------------------- dimensões

    uint32_t bucketOf(uint16_t player) const {
        auto it = players.find(player);
        return it == players.end() ? 0 : it->second.bucket;
    }
    uint32_t bucketOfEntity(uint16_t ent) const {
        auto it = entityBucket.find(ent);
        return it == entityBucket.end() ? 0 : it->second;
    }
    void setEntityBucket(uint16_t ent, uint32_t b) {
        if (b == 0) entityBucket.erase(ent);
        else entityBucket[ent] = b;
    }
    // Muda o jogador de dimensão (desce do veículo se o veículo não for junto). Devolve o veículo de que desceu.
    uint16_t setPlayerBucket(uint16_t id, uint32_t b) {
        PlayerAuth* p = get(id);
        if (!p) return lvnet::sync2::kNoVehicle;
        p->bucket = b;
        if (p->c.vehicle != lvnet::sync2::kNoVehicle && bucketOfEntity(p->c.vehicle) != b) return unseat(id);
        return lvnet::sync2::kNoVehicle;
    }
    bool sameBucket(uint16_t a, uint16_t b) const { return bucketOf(a) == bucketOf(b); }

    // ---------------------------------------------------------------- state bags

    // json vazio = apagar. Devolve false se o valor for grande demais ou o bag estiver cheio.
    bool setBag(const std::string& bag, const std::string& key, const std::string& json) {
        if (key.empty() || key.size() > 64 || bag.size() > 32 || json.size() > cfg.maxBagValue) return stats.bagDenied++, false;
        auto& b = bags[bag];
        auto it = b.find(key);
        if (json.empty()) {
            if (it == b.end()) return true;
            uint32_t ver = it->second.version + 1;
            b.erase(it);
            if (b.empty()) bags.erase(bag);
            pending.push_back({bag, key, "", ver});
            stats.bagSets++;
            return true;
        }
        if (it == b.end() && b.size() >= cfg.maxBagKeys) return stats.bagDenied++, false;
        BagEntry& e = b[key];
        if (e.json == json && e.version) return true; // igual: não replica
        e.json = json;
        e.version++;
        pending.push_back({bag, key, json, e.version});
        stats.bagSets++;
        return true;
    }
    const BagEntry* getBag(const std::string& bag, const std::string& key) const {
        auto b = bags.find(bag);
        if (b == bags.end()) return nullptr;
        auto k = b->second.find(key);
        return k == b->second.end() ? nullptr : &k->second;
    }
    void dropBag(const std::string& bag) {
        if (bags.erase(bag)) pending.push_back({bag, "", "", 0}); // key vazia = bag inteiro sumiu
    }
    // Quem pode ver este bag: global todos; player:N e entity:N quem está no mesmo bucket.
    bool bagVisibleTo(const std::string& bag, uint16_t player) const {
        if (bag == "global") return true;
        uint32_t b = bucketOf(player);
        if (bag.rfind("player:", 0) == 0) {
            int id = std::atoi(bag.c_str() + 7);
            return id == player || bucketOf((uint16_t)id) == b;
        }
        if (bag.rfind("entity:", 0) == 0) return bucketOfEntity((uint16_t)std::atoi(bag.c_str() + 7)) == b;
        return false;
    }

private:
    Move reject(PlayerAuth& p, Move why, uint32_t clientTime, int64_t now, bool correct) {
        stats.rejected[why]++;
        p.rejected++;
        p.violations++;
        if (correct) {
            p.needCorrect = true;
            p.lastReject = why;
            p.rejectedTime = clientTime;
            p.checkedAt = now; // esperar não libera um salto: o relógio recomeça
        }
        return why;
    }
    static void decay(PlayerAuth& p, int64_t now) {
        while (now - p.decayAt >= 1000) {
            p.decayAt += 1000;
            if (p.violations > 0) p.violations--;
            if (now - p.decayAt > 60000) p.decayAt = now;
        }
    }
};

} // namespace authority
} // namespace lvserver
