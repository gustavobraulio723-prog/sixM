#pragma once
// Lista pública de servidores (estilo master do FiveM).
// Os servidores mandam um heartbeat a cada ~30 s:
//   GET /heartbeat?port=30120&name=...&players=3&max=64&tags=freeroam,pt-br&version=1.0.0&ping=12
// e o launcher busca GET /servers.json (mesmo formato do "servers" do launcher.config.json).
// O host publicado é SEMPRE o IP de quem mandou o heartbeat (ninguém anuncia servidor no IP dos outros).
// Proteção contra spam: limite de heartbeats por IP por minuto, máximo de servidores por IP, teto global,
// campos curtos e limpos, e verificação (o master abre http://ip:porta/info.json) antes de listar.
#include "../net/socket.h"

#include <atomic>
#include <cstdint>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <vector>

namespace lvmaster {

struct MasterConfig {
    uint16_t port = 30110;
    int ttlSeconds = 90;             // sem heartbeat por esse tempo = some da lista
    int maxServersPerIp = 4;
    int maxServers = 2000;
    int heartbeatsPerMinutePerIp = 20;
    int verifyEverySeconds = 300;    // reconfere o info.json de tempos em tempos
    bool verify = true;
    // 127.x.x.x só entra com isto ligado (testes no mesmo PC). Desligado, um heartbeat que chegue por um proxy
    // local não consegue listar 127.0.0.1 nem fazer o master sondar portas da própria máquina.
    bool allowLoopback = false;
};

struct Entry {
    uint32_t ip = 0; // ordem de rede
    uint16_t port = 0;
    std::string name, description, version;
    int players = 0, maxPlayers = 0, ping = -1;
    std::vector<std::string> tags;
    int64_t lastSeen = 0, verifiedAt = 0, firstSeen = 0;
};

struct Reply {
    int code = 200;
    std::string body;
};

class Master {
public:
    // Confere se há um servidor de verdade em ip:porta. Padrão: GET /info.json com JSON válido.
    using VerifyFn = std::function<bool(const lvnet::Address&)>;
    explicit Master(MasterConfig cfg = {}, VerifyFn verify = {});

    // Trata uma requisição (primeira linha "GET /caminho HTTP/1.x") vinda de peerIp. Pode bloquear na verificação.
    Reply handle(uint32_t peerIp, const std::string& requestLine, int64_t nowMs);
    Reply heartbeat(uint32_t peerIp, const std::string& query, int64_t nowMs);
    std::string listJson(int64_t nowMs);
    size_t count(int64_t nowMs);

private:
    struct Rate {
        int64_t windowStart = 0;
        int hits = 0;
    };
    void expire(int64_t now);

    MasterConfig cfg_;
    VerifyFn verify_;
    std::mutex m_;
    std::map<uint64_t, Entry> entries_; // chave: ip<<16 | porta
    std::map<uint32_t, Rate> rate_;
};

// Utilidades (expostas para testes)
std::string urlDecode(const std::string& s);
std::string urlEncode(const std::string& s);
std::map<std::string, std::string> parseQuery(const std::string& q);
std::string cleanText(const std::string& in, size_t maxBytes); // tira controles, corta sem quebrar UTF-8

// Laço HTTP do master (bloqueia até stop).
void serve(Master& m, lvnet::TcpListener& tcp, const std::atomic<bool>& stop, const std::function<void(const std::string&)>& log);

} // namespace lvmaster
