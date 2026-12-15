#pragma once
// Protocolo do Leonida VI Online (UDP).
//
// Pacote:  magic u16 ('LV') | protocolo u8 | reservado u8 | token u32 | mensagens...
// Mensagem: tipo u8 | tamanho u16 | dados
//
// Fluxo: Hello -> Welcome (token) -> State (cliente, ~20 Hz) / Snapshot (servidor, tickRate Hz).
// Snapshots são delta em relação ao último snapshot confirmado pelo cliente (estilo Quake 3 / OneSync):
// só vai o que mudou, e só das entidades dentro do raio de interesse (culling) do jogador.
#include "wire.h"

#include <cmath>
#include <map>
#include <string>

namespace lvnet {

constexpr uint16_t kMagic = 0x564C; // "LV"
constexpr uint8_t kProtocol = 1;
constexpr size_t kMaxPacket = 1200; // abaixo do MTU típico da internet
constexpr const char* kVersion = "1.0.0";

enum class Msg : uint8_t {
    Hello = 1,    // C->S  nonce u32, nome str8, versão str8
    Welcome = 2,  // S->C  nonce u32, id u16, token u32, tickRate u8, cullRadius f32, maxPlayers u16, nome str8, motd str16
    Reject = 3,   // S->C  nonce u32, motivo str8
    State = 4,    // C->S  clientTime u32, ackTick u32, PlayerState
    Snapshot = 5, // S->C  tick u32, baseTick u32, echoTime u32, holdMs u16, online u16, n u16, entidades...
    Chat = 6,     // ambos (confiável) rid u16, de u16, texto str16
    RelAck = 7,   // ambos rid u16
    Bye = 8,      // ambos motivo str8
    Event = 9,    // ambos (confiável) rid u16, nome str8, argumentos JSON str16 — TriggerServerEvent / TriggerClientEvent
    Voice = 10,   // C->S seq u16, alcance u8 (m), Opus... ; S->C quem fala u16, seq u16, alcance u8, Opus... (não confiável)
    // Combate (servidor autoritativo; ver server/combat.h). Clientes antigos pulam tipos que não conhecem.
    Vitals = 11,  // S->C  n u8, n × {id u16, vida u16, colete u16, arma u32, flags u8 (bit0 morto, bit1 protegido)}
                  //       sempre inclui o próprio jogador; mudou = vai no próximo tick, senão a cada 1 s
    Loadout = 12, // C->S  arma u32, vida i16, colete i16 (-1 = o cliente não sabe ler; só queda é aceita) — ~4 Hz e ao trocar de arma
    Shot = 13,    // C->S  seq u16, arma u32, origem 3×f32, direção 3×f32, alvo u16 (0xFFFF = nenhum), zona u8 (0 corpo, 1 cabeça, 2 membro)
    // Dano/morte/respawn vão como Event confiável: "__lv:damage" [vítima, atacante, arma, dano, vida, colete, zona],
    // "__lv:death" [vítima, assassino (65535 = ambiente), arma, respawnMs], "__lv:respawn" [x, y, z, heading, vida, colete].
};

constexpr uint8_t kVitalsDead = 1, kVitalsProtected = 2;
constexpr uint32_t kWeaponUnknown = 0xFFFFFFFFu; // cliente não consegue ler a arma na mão

// Tipo da entidade, guardado nos 4 bits altos de "flags" (os 12 de baixo ficam para o jogo/adaptador).
enum class EntityKind : uint8_t { Player = 0, Vehicle = 1, Object = 2, Ped = 3 };
inline EntityKind kindOf(uint16_t flags) { return (EntityKind)(flags >> 12); }
inline uint16_t withKind(uint16_t flags, EntityKind k) { return (uint16_t)((flags & 0x0FFF) | ((uint16_t)k << 12)); }
// Em entidades que não são jogadores, vx/vy carregam a rotação (pitch/roll em graus) e heading é o yaw.

// Estado de um jogador como o jogo o vê (unidades do mundo = metros, graus).
struct PlayerState {
    float x = 0, y = 0, z = 0;
    float heading = 0;
    float vx = 0, vy = 0, vz = 0;
    uint32_t model = 0; // modelo do personagem/veículo (definido pelo adaptador do jogo)
    uint16_t anim = 0;  // animação atual (definido pelo adaptador do jogo)
    uint16_t flags = 0; // bit0 = em veículo, demais livres para o adaptador
};

// Estado quantizado como vai no fio (comparações de delta são exatas).
struct EntityState {
    float x = 0, y = 0, z = 0;
    uint16_t heading = 0;
    int16_t vx = 0, vy = 0, vz = 0; // cm/s / 2  (±655 m/s)
    uint32_t model = 0;
    uint16_t anim = 0, flags = 0;
    std::string name;

    static EntityState from(const PlayerState& p, const std::string& name);
    PlayerState toPlayer() const;
};

using View = std::map<uint16_t, EntityState>; // id -> estado

enum EntBits : uint8_t { kRemoved = 1, kName = 2, kPos = 4, kHeading = 8, kVel = 16, kModel = 32, kAnim = 64 };

// Escreve a diferença de "cur" em relação a "base" (nullptr = entidade nova). Devolve false se nada mudou.
bool writeEntityDelta(Writer& w, uint16_t id, const EntityState* base, const EntityState& cur);
void writeEntityRemoved(Writer& w, uint16_t id);
// Lê uma entrada e aplica sobre "view". Devolve false se o pacote estiver malformado.
bool readEntityDelta(Reader& r, View& view);

void writeHeader(Writer& w, uint32_t token);
bool readHeader(Reader& r, uint32_t& token);

// Abre/fecha uma mensagem (o tamanho é preenchido no fim).
size_t beginMsg(Writer& w, Msg type);
void endMsg(Writer& w, size_t at);

void writePlayerState(Writer& w, const PlayerState& p);
PlayerState readPlayerState(Reader& r);

inline float wrapDeg(float d) {
    d = std::fmod(d, 360.f);
    return d < 0 ? d + 360.f : d;
}

} // namespace lvnet
