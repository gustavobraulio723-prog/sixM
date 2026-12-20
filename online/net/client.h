#pragma once
// Biblioteca de rede do cliente do Leonida VI Online.
//
// O jogo (ou o cliente de teste) implementa IGameAdapter e chama Client::update() a cada frame.
// A biblioteca cuida de conexão, envio do estado local (20 Hz), recepção dos snapshots delta,
// interpolação dos outros jogadores (~100 ms atrás do servidor, com extrapolação curta) e chat.
#include "protocol.h"
#include "socket.h"

#include <deque>
#include <functional>
#include <map>
#include <string>
#include <vector>

namespace lvnet {

// Ponto de integração com o jogo. É AQUI que um cliente de jogo real se conectaria:
// ler o jogador local e criar/mover/remover os outros jogadores no mundo.
class IGameAdapter {
public:
    virtual ~IGameAdapter() = default;
    virtual bool getLocalPlayer(PlayerState& out) = 0; // estado do jogador local (false = ainda sem personagem)
    virtual void onPlayerJoined(uint16_t id, const std::string& name, const PlayerState& s) = 0;
    virtual void onPlayerUpdate(uint16_t id, const PlayerState& interpolated) = 0; // chamado todo frame
    virtual void onPlayerLeft(uint16_t id) = 0;
    virtual void onChat(uint16_t fromId, const std::string& fromName, const std::string& text) {}
    virtual void onDisconnected(const std::string& reason) {}
    // entidades do servidor (veículos, props, peds criados por scripts ou mapas)
    virtual void onEntityCreated(uint16_t id, EntityKind kind, const std::string& model, const PlayerState& s) {}
    virtual void onEntityUpdate(uint16_t id, const PlayerState& s) {}
    virtual void onEntityRemoved(uint16_t id) {}
    // TriggerClientEvent do servidor (args = array JSON). "__lv:teleport" = [x, y, z, heading].
    virtual void onServerEvent(const std::string& name, const std::string& argsJson) {}
    // voz de outro jogador (pacote Opus de 20 ms); o servidor só manda de quem está no alcance
    virtual void onVoice(uint16_t speaker, uint16_t seq, uint8_t range, const uint8_t* opus, int size) {}
    // resposta do servidor a Client::sendAccount (mesma op; JSON {"ok":…, …} — ver AccountOp em protocol.h)
    virtual void onAccount(AccountOp op, const std::string& replyJson) {}
    // Msg::Vitals: vida/colete/arma que o servidor (autoritativo) tem para um jogador (inclui o local).
    virtual void onVitals(uint16_t id, int health, int armor, uint32_t weapon, uint8_t flags) {}
};

struct RemoteVitals {
    int health = 0, armor = 0;
    uint32_t weapon = 0;
    uint8_t flags = 0; // kVitalsDead | kVitalsProtected
};

class Client {
public:
    enum class Status { Idle, Connecting, Connected, Disconnected };
    struct Stats {
        int rttMs = 0;
        float inKbps = 0, outKbps = 0;
        int snapshotsPerSec = 0;
        float lossPct = 0;
        int entities = 0, online = 0;
    };
    struct Remote {
        EntityKind kind = EntityKind::Player;
        std::string name; // nome do jogador ou modelo da entidade
        PlayerState state; // interpolado
        int64_t lastSeen = 0;
    };

    bool connect(const std::string& host, uint16_t port, const std::string& name, std::string* err);
    void update(IGameAdapter* game); // chamar a cada frame
    void sendChat(const std::string& text); // texto começando com "/" vira comando no servidor
    bool sendEvent(const std::string& name, const std::string& argsJson); // TriggerServerEvent
    bool sendVoice(uint16_t seq, uint8_t rangeMeters, const uint8_t* opus, int size); // 20 ms de voz
    bool sendAccount(AccountOp op, const std::string& json = "{}");      // listar/criar/carregar/salvar personagem
    void disconnect(const std::string& reason = "saiu");
    // combate: arma na mão + vida/colete lidos do jogo (-1 = não sei ler). Envio imediato (não confiável).
    void sendLoadout(uint32_t weapon, int health = -1, int armor = -1);
    // tiro: target 0xFFFF = errou; zone 0 corpo, 1 cabeça, 2 membro. Devolve o seq usado.
    uint16_t sendShot(uint32_t weapon, const float origin[3], const float dir[3], uint16_t target, uint8_t zone);
    const std::map<uint16_t, RemoteVitals>& vitals() const { return vitals_; }

    Status status() const { return status_; }
    // Texto que o servidor manda enquanto a entrada espera (deferrals.update). Vazio = nada ainda.
    const std::string& connectText() const { return connectText_; }
    const std::string& statusText() const { return statusText_; }
    uint16_t myId() const { return myId_; }
    const std::string& myName() const { return myName_; }
    const std::string& serverName() const { return serverName_; }
    const std::string& motd() const { return motd_; }
    float cullRadius() const { return cullRadius_; }
    int tickRate() const { return tickRate_; }
    int maxPlayers() const { return maxPlayers_; }
    const Address& serverAddress() const { return server_; }
    Stats stats() const { return stats_; }
    const std::map<uint16_t, Remote>& players() const { return remotes_; }
    std::string nameOf(uint16_t id) const;

    int interpDelayMs = 100; // atraso mínimo de interpolação (absorve jitter e perda); jogadores que o servidor
                             // atualiza mais devagar (longe ou em multidão) ficam um intervalo de envio + 1 tick atrás
    std::string license;     // licença do launcher (license.h); definir antes de connect(). Vazio = sem conta
    std::string password;    // senha do servidor (vai no Hello depois da licença; vazio = não manda)
    std::string version = kVersion; // versão mandada no Hello (bots de teste: "1.0.0+<build>" para passar no requiredClient)
    int stateHz = 20;        // envios do estado local por segundo

private:
    struct Sample {
        int64_t t; // tempo do servidor em ms
        PlayerState s;
    };
    struct Snap {
        uint32_t tick = 0;
        View view;
    };
    struct RelOut {
        uint16_t rid;
        std::vector<uint8_t> msg;
        int64_t lastSend = 0;
    };

    void receive(IGameAdapter* game);
    void handle(const uint8_t* data, int n, IGameAdapter* game);
    void onSnapshot(Reader& r, IGameAdapter* game);
    void sendPacket(Writer& w);
    void queueReliable(Msg type, const std::function<void(Writer&)>& body);
    void fail(const std::string& reason, IGameAdapter* game);
    uint32_t clientTime() const { return (uint32_t)(nowMs() - epoch_); }

    UdpSocket sock_;
    Address server_;
    Status status_ = Status::Idle;
    std::string connectText_;
    std::string statusText_ = "Desconectado";
    std::string myName_, serverName_, motd_, wantedName_;
    uint16_t myId_ = 0;
    uint32_t token_ = 0, nonce_ = 0;
    int tickRate_ = 30, maxPlayers_ = 0;
    float cullRadius_ = 0;
    int64_t epoch_ = 0, connectStart_ = 0, lastHello_ = 0, lastRecv_ = 0, lastState_ = 0;
    uint32_t lastTick_ = 0;
    int64_t lastTickAt_ = 0;
    std::vector<Snap> history_ = std::vector<Snap>(32);
    std::map<uint16_t, std::deque<Sample>> samples_;
    std::map<uint16_t, float> delays_; // atraso de interpolação atual de cada jogador, em ms
    int64_t lastFrame_ = 0;
    std::map<uint16_t, Remote> remotes_;
    std::deque<RelOut> relOut_;
    std::deque<uint16_t> relSeen_;
    uint16_t nextRid_ = 1;
    uint16_t shotSeq_ = 0;
    std::map<uint16_t, RemoteVitals> vitals_;
    float rtt_ = 0;
    Stats stats_;
    // janela de estatísticas
    int64_t statsAt_ = 0;
    uint64_t bytesIn_ = 0, bytesOut_ = 0;
    int snaps_ = 0, missed_ = 0;
};

} // namespace lvnet
