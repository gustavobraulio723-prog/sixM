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
constexpr size_t kMaxChatBytes = 200;  // texto de chat (bytes UTF-8); o servidor corta sem quebrar caractere
constexpr int kChatBurst = 5;           // mensagens de chat seguidas permitidas
constexpr int kChatRefillMs = 1500;     // uma mensagem a mais a cada 1,5 s depois da rajada
// Corta `s` em no máximo `max` bytes sem partir um caractere UTF-8 ao meio.
inline void truncateUtf8(std::string& s, size_t max) {
    if (s.size() <= max) return;
    size_t n = max;
    while (n > 0 && ((unsigned char)s[n] & 0xC0) == 0x80) --n;
    s.resize(n);
}
constexpr const char* kVersion = "1.0.0";

enum class Msg : uint8_t {
    Hello = 1,    // C->S  nonce u32, nome str8, versão str8 [, licença str8 (ver license.h; pode ser vazia) [, senha str8]]
    Welcome = 2,  // S->C  nonce u32, id u16, token u32, tickRate u8, cullRadius f32, maxPlayers u16, nome str8, motd str16
    Reject = 3,   // S->C  nonce u32, motivo str8
    State = 4,    // C->S  clientTime u32, ackTick u32, PlayerState [, ext str8 (opaco, ver kExt)]
    Snapshot = 5, // S->C  tick u32, baseTick u32, echoTime u32, holdMs u16, online u16, n u16, entidades...
    Chat = 6,     // ambos (confiável) rid u16, de u16, texto str16
    RelAck = 7,   // ambos rid u16
    Bye = 8,      // ambos motivo str8
    Event = 9,    // ambos (confiável) rid u16, nome str8, argumentos JSON str16 — TriggerServerEvent / TriggerClientEvent
    Voice = 10,   // C->S seq u16, alcance u8 (m), Opus... ; S->C quem fala u16, seq u16, alcance u8, Opus... (não confiável)
    Account = 11, // ambos (confiável) rid u16, op u8 (AccountOp), dados JSON str16 — personagens (ver accounts.h)
    // Combate (servidor autoritativo; ver server/combat.h). Clientes antigos pulam tipos que não conhecem.
    Vitals = 12,  // S->C  n u8, n × {id u16, vida u16, colete u16, arma u32, flags u8 (bit0 morto, bit1 protegido)}
                  //       sempre inclui o próprio jogador; mudou = vai no próximo tick, senão a cada 1 s
    Loadout = 13, // C->S  arma u32, vida i16, colete i16 (-1 = o cliente não sabe ler; só queda é aceita) — ~4 Hz e ao trocar de arma
    Shot = 14,
    // 15..22: OneSync / sync v2 (sync.h, sync2.h)
    Connecting = 30, // S->C  nonce u32, texto str16 — deferrals.update() enquanto a conexão espera (não confiável; a cada Hello)    // C->S  seq u16, arma u32, origem 3×f32, direção 3×f32, alvo u16 (0xFFFF = nenhum), zona u8 (0 corpo, 1 cabeça, 2 membro)
    // Dano/morte/respawn vão como Event confiável: "__lv:damage" [vítima, atacante, arma, dano, vida, colete, zona],
    // "__lv:death" [vítima, assassino (65535 = ambiente), arma, respawnMs], "__lv:respawn" [x, y, z, heading, vida, colete].
};

// Operações de conta/personagem. O cliente pede; o servidor responde com a MESMA op e
// {"ok":bool, "error":str?, ...}. List → "characters":[resumo]; Create {name, model?} → "character";
// Load {id} → "character" completo (e teleporta se tiver posição salva); Save {} → grava a posição atual;
// Delete {id}. Sem licença no Hello, tudo responde ok=false.
enum class AccountOp : uint8_t { List = 1, Create = 2, Load = 3, Save = 4, Delete = 5 };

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
    std::string ext; // extensão do jogador (opaca para o servidor; ver kExt). Vazia = nada.

    static EntityState from(const PlayerState& p, const std::string& name);
    PlayerState toPlayer() const;
};

using View = std::map<uint16_t, EntityState>; // id -> estado

enum EntBits : uint8_t { kRemoved = 1, kName = 2, kPos = 4, kHeading = 8, kVel = 16, kModel = 32, kAnim = 64, kExt = 128 };

// Extensão do estado do jogador (carro/assento/pose do carro, pulo/queda...): bytes opacos que o cliente
// manda no fim do State (str8) e o servidor repassa no snapshot com o bit kExt (str8). Formato: cliente
// Rust `lv::Ext`. Só vai para clientes que já mandaram uma extensão (clientes antigos não conhecem kExt).
constexpr size_t kMaxExt = 64;

// Escreve a diferença de "cur" em relação a "base" (nullptr = entidade nova). Devolve false se nada mudou.
// withExt = false: ignora o campo ext (o cliente que recebe não conhece kExt).
bool writeEntityDelta(Writer& w, uint16_t id, const EntityState* base, const EntityState& cur, bool withExt = true);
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
