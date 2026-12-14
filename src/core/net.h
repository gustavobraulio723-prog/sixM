#pragma once
// Rede: HTTP(S) via WinHTTP, SHA-256 via CNG (BCrypt), ping TCP via Winsock.
#include "common.h"

namespace lv {

// GET e devolve o corpo como texto (para manifest, gamecheck, lista de servidores, info.json).
std::string httpGetText(const std::string& url, int timeoutMs = 20000, size_t maxBytes = 20u << 20);

// GET com streaming. rangeFrom > 0 envia "Range: bytes=N-". onStart recebe o status HTTP antes do corpo.
// Lança Cancelled se *cancel ficar true.
void httpStream(const std::string& url, int64_t rangeFrom,
                const std::function<void(int status)>& onStart,
                const std::function<void(const char*, size_t)>& onChunk,
                const std::atomic<bool>* cancel, int timeoutMs = 30000);

class Sha256 {
public:
    Sha256();
    ~Sha256();
    Sha256(const Sha256&) = delete;
    Sha256& operator=(const Sha256&) = delete;
    void update(const void* data, size_t n);
    std::string hex(); // finaliza

private:
    void* alg_ = nullptr;
    void* hash_ = nullptr;
};

std::string sha256Bytes(const void* data, size_t n);
// onBytes é chamado a cada ~16 MB lidos (para barra de progresso).
std::string sha256File(const fs::path& p, const std::atomic<bool>* cancel = nullptr,
                       const std::function<void(uint64_t)>& onBytes = {});

struct PingResult {
    bool online = false;
    int ms = -1;
};
PingResult tcpPing(const std::string& host, int port, int timeoutMs = 2500);

// Consulta um servidor do Leonida VI Online: ping (conexão TCP) e status em http://host:porta/info.json
// e /players.json, como no FiveM. Só lê texto público; nada é executado.
struct ServerQuery {
    PingResult ping;
    std::string info, players; // corpos JSON (vazios se o servidor não respondeu)
};
ServerQuery queryServer(const std::string& host, int port, int timeoutMs = 2500);

} // namespace lv
