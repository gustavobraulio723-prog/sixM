#pragma once
// Sockets UDP/TCP simples, multiplataforma (Windows e Linux).
#include <cstdint>
#include <string>

namespace lvnet {

void netInit();
int64_t nowMs(); // relógio monotônico em ms

struct Address {
    uint32_t ip = 0;   // ordem de rede
    uint16_t port = 0; // ordem do host
    bool operator==(const Address& o) const { return ip == o.ip && port == o.port; }
    bool operator<(const Address& o) const { return ip != o.ip ? ip < o.ip : port < o.port; }
    std::string str() const;
    static bool resolve(const std::string& host, uint16_t port, Address& out);
};

class UdpSocket {
public:
    ~UdpSocket() { close(); }
    bool open(uint16_t port, std::string* err = nullptr); // port 0 = qualquer
    int recv(uint8_t* buf, int cap, Address& from);       // não bloqueia; -1 se não há nada
    bool send(const Address& to, const uint8_t* data, int n);
    bool wait(int ms); // espera dados (ou tempo esgotar)
    void close();
    uint16_t localPort() const;

private:
    intptr_t s_ = -1;
};

// TCP mínimo para o endpoint HTTP (info.json / players.json) na mesma porta do jogo.
class TcpListener {
public:
    ~TcpListener() { close(); }
    bool open(uint16_t port, std::string* err = nullptr);
    intptr_t accept(int timeoutMs, uint32_t* peerIp = nullptr); // -1 se nada chegou; peerIp: IPv4 do outro lado (ordem de rede)
    void close();

private:
    intptr_t s_ = -1;
};
// Lê até "\r\n\r\n" (máx. 4 KB) com tempo limite; devolve a primeira linha.
std::string tcpReadRequestLine(intptr_t c, int timeoutMs);
// Igual, e devolve também os cabeçalhos (texto cru, linhas "\r\nNome: valor") e o corpo (Content-Length, até maxBody).
std::string tcpReadRequest(intptr_t c, int timeoutMs, std::string* headers, std::string* body, size_t maxBody);
void tcpSendAll(intptr_t c, const std::string& data);
void tcpClose(intptr_t c);
// GET simples em http://host:porta/caminho (status público do servidor). Corpo da resposta ou vazio.
std::string httpGetPlain(const Address& addr, const std::string& path, int timeoutMs, size_t maxBytes = 256u << 10);

} // namespace lvnet
