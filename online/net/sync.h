#pragma once
// OneSync: mensagens de sincronização de entidades em rede (protocolo lv, opcional).
//
// Só existe quando o servidor tem "onesync": true no server.json E o cliente tem onesync = 1 no sixm.ini.
// O cliente liga mandando um SyncAck (seq 0); antes disso o servidor nunca manda Sync para ele, e clientes
// antigos nunca recebem nada novo. Clientes e servidores antigos pulam tipos que não conhecem.
//
// Mensagens (tipo u8 | tamanho u16 | corpo, dentro do pacote lv normal com token):
//   SyncAck    15 C->S  seq u16 (Sync mais novo recebido), bits u32 (bit i = recebeu seq-1-i)
//   SyncCreate 16 C->S  localId u16, kind u8, model u64, NetState
//   SyncState  17 C->S  n u8, n × {netId u16, seq u16, NetState}     (só o dono é aceito)
//   SyncClaim  18 C->S  netId u16                                     (pedir a posse: entrei no carro)
//   SyncDelete 19 C->S  netId u16                                     (só o dono)
//   Sync       20 S->C  seq u16, n u8, n × op
// Ops do Sync (cada uma reenviada a cada tick até o cliente confirmar o seq do pacote em que foi):
//   1 Spawn   netId u16, kind u8, model u64, owner u16, NetState completo
//   2 Despawn netId u16
//   3 Update  netId u16, baseSeq u16, bits u8, campos  (delta contra o estado do pacote baseSeq, que o cliente confirmou)
//   4 Owner   netId u16, owner u16
//   5 Created localId u16, netId u16 (0 = recusado), motivo u8
// NetState: pos 3×i32 (cm), rot 3×i16 (rad × 10000, ordem 2 do GET_ENTITY_ROTATION), vel 3×i16 (m/s × 50), flags u8.
// Campos do Update (bits): 1 pos absoluta 3×i32 | 2 pos relativa 3×i16 cm (contra o base) | 4 rot | 8 vel | 16 flags.
// Ids: entidades OneSync usam 0x8000..0xFFFE (jogadores < 1024, entidades de script 1024..).
#include "wire.h"

#include <cstdint>
#include <cstdlib>

namespace lvnet {
namespace sync {

constexpr uint8_t kMsgAck = 15, kMsgCreate = 16, kMsgState = 17, kMsgClaim = 18, kMsgDelete = 19, kMsgSync = 20;
constexpr uint8_t kOpSpawn = 1, kOpDespawn = 2, kOpUpdate = 3, kOpOwner = 4, kOpCreated = 5;
constexpr uint8_t kBitPos = 1, kBitPos16 = 2, kBitRot = 4, kBitVel = 8, kBitFlags = 16;
constexpr uint16_t kNoOwner = 0xFFFF;
constexpr uint16_t kFirstNetId = 0x8000, kLastNetId = 0xFFFE;
constexpr uint8_t kFlagOccupied = 1; // alguém dirige (o dono)
constexpr int32_t kPosLimitCm = 100000000; // 1000 km
// motivos do Created recusado
constexpr uint8_t kDenyLimitPlayer = 1, kDenyLimitServer = 2, kDenyTooFar = 3, kDenyBadKind = 4, kDenyImplausible = 5;

inline bool isSyncMsg(uint8_t t) { return t >= kMsgAck && t <= kMsgSync; }

struct NetState {
    int32_t pos[3] = {0, 0, 0};
    int16_t rot[3] = {0, 0, 0};
    int16_t vel[3] = {0, 0, 0};
    uint8_t flags = 0;
    bool operator==(const NetState& o) const {
        for (int i = 0; i < 3; i++)
            if (pos[i] != o.pos[i] || rot[i] != o.rot[i] || vel[i] != o.vel[i]) return false;
        return flags == o.flags;
    }
    bool operator!=(const NetState& o) const { return !(*this == o); }
};
constexpr size_t kStateSize = 12 + 6 + 6 + 1;

inline bool plausible(const NetState& s) {
    for (int i = 0; i < 3; i++)
        if (s.pos[i] > kPosLimitCm || s.pos[i] < -kPosLimitCm) return false;
    return true;
}

// wrap-aware: a é mais novo que b
inline bool seqNewer(uint16_t a, uint16_t b) { return (int16_t)(uint16_t)(a - b) > 0; }

inline void u64(Writer& w, uint64_t v) { w.raw(&v, 8); }
inline uint64_t u64(Reader& r) {
    uint64_t lo = r.u32(), hi = r.u32();
    return lo | (hi << 32);
}

inline void writeState(Writer& w, const NetState& s) {
    for (int i = 0; i < 3; i++) w.u32((uint32_t)s.pos[i]);
    for (int i = 0; i < 3; i++) w.i16(s.rot[i]);
    for (int i = 0; i < 3; i++) w.i16(s.vel[i]);
    w.u8(s.flags);
}
inline NetState readState(Reader& r) {
    NetState s;
    for (int i = 0; i < 3; i++) s.pos[i] = (int32_t)r.u32();
    for (int i = 0; i < 3; i++) s.rot[i] = r.i16();
    for (int i = 0; i < 3; i++) s.vel[i] = r.i16();
    s.flags = r.u8();
    return s;
}

// Bits de um delta de "cur" contra "base" (0 = nada mudou).
inline uint8_t deltaBits(const NetState& base, const NetState& cur) {
    uint8_t b = 0;
    bool pos = false, small = true;
    for (int i = 0; i < 3; i++) {
        if (base.pos[i] != cur.pos[i]) pos = true;
        int64_t d = (int64_t)cur.pos[i] - base.pos[i];
        if (d > 32767 || d < -32767) small = false;
    }
    if (pos) b |= small ? kBitPos16 : kBitPos;
    for (int i = 0; i < 3; i++) {
        if (base.rot[i] != cur.rot[i]) b |= kBitRot;
        if (base.vel[i] != cur.vel[i]) b |= kBitVel;
    }
    if (base.flags != cur.flags) b |= kBitFlags;
    return b;
}
inline size_t deltaSize(uint8_t bits) {
    return 1 + ((bits & kBitPos) ? 12 : 0) + ((bits & kBitPos16) ? 6 : 0) + ((bits & kBitRot) ? 6 : 0) + ((bits & kBitVel) ? 6 : 0) +
           ((bits & kBitFlags) ? 1 : 0);
}
inline void writeDelta(Writer& w, uint8_t bits, const NetState& base, const NetState& cur) {
    w.u8(bits);
    if (bits & kBitPos)
        for (int i = 0; i < 3; i++) w.u32((uint32_t)cur.pos[i]);
    if (bits & kBitPos16)
        for (int i = 0; i < 3; i++) w.i16((int16_t)(cur.pos[i] - base.pos[i]));
    if (bits & kBitRot)
        for (int i = 0; i < 3; i++) w.i16(cur.rot[i]);
    if (bits & kBitVel)
        for (int i = 0; i < 3; i++) w.i16(cur.vel[i]);
    if (bits & kBitFlags) w.u8(cur.flags);
}
inline NetState readDelta(Reader& r, const NetState& base) {
    NetState s = base;
    uint8_t bits = r.u8();
    if (bits & kBitPos)
        for (int i = 0; i < 3; i++) s.pos[i] = (int32_t)r.u32();
    if (bits & kBitPos16)
        for (int i = 0; i < 3; i++) s.pos[i] = base.pos[i] + r.i16();
    if (bits & kBitRot)
        for (int i = 0; i < 3; i++) s.rot[i] = r.i16();
    if (bits & kBitVel)
        for (int i = 0; i < 3; i++) s.vel[i] = r.i16();
    if (bits & kBitFlags) s.flags = r.u8();
    return s;
}

// Janela de confirmação do lado de quem recebe: seq mais novo + 32 anteriores em bits.
struct AckWindow {
    uint16_t newest = 0;
    uint32_t bits = 0;
    bool any = false;
    // Devolve false se o seq já foi visto (duplicado) ou é velho demais para a janela.
    bool receive(uint16_t seq) {
        if (!any) { any = true; newest = seq; bits = 0; return true; }
        if (seq == newest) return false;
        if (seqNewer(seq, newest)) {
            uint16_t shift = (uint16_t)(seq - newest);
            bits = shift >= 32 ? 0 : (bits << shift);
            if (shift <= 32) bits |= 1u << (shift - 1);
            newest = seq;
            return true;
        }
        uint16_t back = (uint16_t)(newest - seq);
        if (back > 32) return false;
        uint32_t m = 1u << (back - 1);
        if (bits & m) return false;
        bits |= m;
        return true;
    }
    // O pacote seq foi recebido segundo (newest, bits)?
    static bool covers(uint16_t newest, uint32_t bits, uint16_t seq) {
        if (seq == newest) return true;
        uint16_t back = (uint16_t)(newest - seq);
        return back >= 1 && back <= 32 && (bits & (1u << (back - 1)));
    }
};

} // namespace sync
} // namespace lvnet
