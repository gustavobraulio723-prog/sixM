#pragma once
// Servidor de sincronização do Leonida VI Online.
// Autoritativo sobre quem está conectado e o que cada um vê: recebe o estado dos jogadores,
// valida, e envia a cada tick só o que mudou (delta) e só quem está perto (culling por raio).
#include "../net/protocol.h"
#include "../net/socket.h"

#include <array>
#include <atomic>
#include <deque>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace lvserver {

struct Config {
    std::string name = "Meu servidor Leonida VI";
    std::string description = "Servidor do Leonida VI Online.";
    std::string motd = "Bem-vindo! Respeite os outros jogadores.";
    std::vector<std::string> tags{"freeroam", "pt-br"};
    std::string version = "1.0.0";
    std::string website;  // https://… (opcional) — vira botão na presença do Discord
    std::string discord;  // convite https://discord.gg/… (opcional) — idem
    uint16_t port = 30120;
    int maxPlayers = 64;
    int tickRate = 30;          // snapshots por segundo
    float cullRadius = 424.f;   // metros: só sincroniza quem está dentro desse raio
    int maxEntitiesPerPlayer = 128;
    float maxSpeed = 150.f;     // m/s; acima disso o movimento é recusado (anti-teleporte)
    int timeoutSeconds = 15;

    static std::string defaultJson();
    // Lê o arquivo; se não existir, cria com os padrões. error recebe a mensagem se o JSON for inválido.
    static Config load(const std::string& path, std::string* error);
};

class Server {
public:
    using LogFn = std::function<void(const std::string&)>;
    explicit Server(LogFn log = {});
    ~Server();

    bool start(const Config& cfg, std::string* err);
    void run(const std::atomic<bool>& stop); // laço principal (bloqueia)
    void shutdown(const std::string& reason = "Servidor encerrado");

    // comandos do console
    std::string status();
    bool kick(uint16_t id, const std::string& reason);
    void say(const std::string& text);

    std::string infoJson();
    std::string playersJson();
    size_t playerCount();
    uint16_t port() const { return udp_.localPort(); }

    // para testes: executa um passo (recebe pacotes e, se for a hora, um tick)
    void step(int waitMs);

private:
    struct Snap {
        uint32_t tick = 0;
        lvnet::View view;
    };
    struct RelOut {
        uint16_t rid;
        std::vector<uint8_t> msg; // mensagem completa (tipo+tamanho+dados)
        int64_t lastSend = 0;
    };
    struct Client {
        lvnet::Address addr;
        uint16_t id = 0;
        uint32_t token = 0, nonce = 0;
        std::string name;
        lvnet::PlayerState state;
        bool hasState = false;
        int64_t lastRecv = 0, joinedAt = 0, lastStateAt = 0;
        uint32_t echoTime = 0;
        int64_t echoAt = 0;
        uint32_t ackTick = 0;
        int rtt = 0;
        int violations = 0;
        std::array<Snap, 32> history{};
        std::deque<RelOut> relOut;
        uint16_t nextRid = 1;
        std::deque<uint16_t> relSeen;
        uint64_t bytesOut = 0, bytesIn = 0;
    };

    void receive();
    void handlePacket(const lvnet::Address& from, const uint8_t* data, int n);
    void handleHello(const lvnet::Address& from, lvnet::Reader& r);
    void tick();
    void sendSnapshot(Client& c);
    void sendWelcome(Client& c);
    void queueReliable(Client& c, lvnet::Msg type, const std::function<void(lvnet::Writer&)>& body);
    void broadcastChat(uint16_t from, const std::string& text);
    void sendBye(const lvnet::Address& to, uint32_t token, const std::string& reason);
    void removeClient(uint16_t id, const std::string& reason, bool notify);
    std::string uniqueName(const std::string& wanted);
    void httpLoop();
    void log(const std::string& s);

    Config cfg_;
    LogFn log_;
    lvnet::UdpSocket udp_;
    lvnet::TcpListener tcp_;
    std::thread http_;
    std::atomic<bool> stopping_{false};
    std::recursive_mutex m_;
    std::map<uint16_t, Client> clients_; // por id
    uint32_t tick_ = 0;
    int64_t nextTick_ = 0, startedAt_ = 0;
    uint64_t rng_ = 0;
};

std::string sanitizeName(const std::string& in); // vazio se inválido (3 a 20 caracteres)
std::string jsonEscape(const std::string& s);

} // namespace lvserver
