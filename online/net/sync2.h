#pragma once
// Sync v2 ("servidor é a autoridade"): mensagens novas do protocolo lv. Só existem com "sync": 2 no
// server.json E sync_v2 = 1 no sixm.ini. Sem os dois, nada muda (clientes antigos nunca recebem nada novo).
//
// Mensagens binárias (tipo u8 | tamanho u16 | corpo, dentro do pacote lv normal com token):
//   V2Hello   21 C->S  proto u8 (= kProto). Liga o v2 para este cliente. Repetido até chegar "__v2:welcome".
//   V2Correct 22 S->C  clientTime u32 (o State recusado), motivo u8, pos 3×f32 (m), heading f32 (graus),
//                      vel 3×f32 (m/s), veículo u16 (0xFFFF = a pé), assento i8 (-1 = a pé)
//                      Não confiável; o servidor repete a cada correctionMs enquanto o cliente seguir fora.
// Eventos confiáveis (Msg::Event, JSON), todos com prefixo "__v2:":
//   S->C "__v2:welcome" [proto, tickRate, bucket, regras{}]   (regras do dono do servidor: tickRate, footSpeed, ...)
//   S->C "__v2:config"  [regras{}]                               (o dono mudou uma regra com "syncset" no console)
// O CLIENTE SEMPRE manda V2Hello; servidor antigo ou sem "sync": 2 ignora e nada muda. O jogador não escolhe.
//   S->C "__v2:bag"     [bag, key, valor (null = apagado), versão]   bag = "global" | "player:<id>" | "entity:<id>"
//   S->C "__v2:bagdrop" [bag]                                         (jogador saiu / entidade sumiu)
//   S->C "__v2:bucket"  [bucket]                                      (o próprio jogador mudou de dimensão)
//   S->C "__v2:seat"    [jogador, veículo, assento]                   (assento -1 = desceu) para todos no bucket
//   S->C "__v2:seatno"  [veículo, assento, motivo]                    (pedido de assento recusado)
//   C->S "__v2:seat"    [veículo, assento]                            (assento -1 = desci; 0 = motorista)
//   C->S "__v2:bag"     [key, valor]                                  (só no bag do próprio jogador; "clientBags": true)
#include <cstdint>

namespace lvnet {
namespace sync2 {

constexpr uint8_t kMsgHello = 21, kMsgCorrect = 22;
constexpr uint8_t kProto = 1; // versão do protocolo v2 (sobe quando o formato muda)
constexpr uint16_t kNoVehicle = 0xFFFF;

// motivo do V2Correct
enum Reason : uint8_t {
    kSpeed = 1,     // andou mais rápido que o permitido
    kBounds = 2,    // fora do mapa
    kTeleport = 3,  // o servidor teleportou e o cliente ainda não chegou lá
    kRate = 4,      // mandou State demais
    kSeat = 5,      // longe demais do veículo em que está sentado
};

} // namespace sync2
} // namespace lvnet
