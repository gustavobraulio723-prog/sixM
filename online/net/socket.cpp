#include <cctype>
#include <cstdlib>
#include "socket.h"

#include <chrono>
#include <cstring>
#include <mutex>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <winsock2.h>
#include <ws2tcpip.h>
using sock_t = SOCKET;
static int lastErr() { return WSAGetLastError(); }
static void closeSock(intptr_t s) { closesocket((SOCKET)s); }
static void setNonBlocking(intptr_t s) { u_long nb = 1; ioctlsocket((SOCKET)s, FIONBIO, &nb); }
#else
#include <arpa/inet.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <unistd.h>
#include <cerrno>
using sock_t = int;
static void closeSock(intptr_t s) { ::close((int)s); }
static void setNonBlocking(intptr_t s) { fcntl((int)s, F_SETFL, fcntl((int)s, F_GETFL, 0) | O_NONBLOCK); }
#endif

namespace lvnet {

void netInit() {
    static std::once_flag once;
    std::call_once(once, [] {
#ifdef _WIN32
        WSADATA w;
        WSAStartup(MAKEWORD(2, 2), &w);
#endif
    });
}

int64_t nowMs() {
    using namespace std::chrono;
    return duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count();
}

std::string Address::str() const {
    in_addr a;
    a.s_addr = ip;
    char buf[64];
    inet_ntop(AF_INET, &a, buf, sizeof buf);
    return std::string(buf) + ":" + std::to_string(port);
}

bool Address::resolve(const std::string& host, uint16_t port, Address& out) {
    netInit();
    addrinfo hints{}, *res = nullptr;
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_DGRAM;
    if (getaddrinfo(host.c_str(), nullptr, &hints, &res) != 0 || !res) return false;
    out.ip = ((sockaddr_in*)res->ai_addr)->sin_addr.s_addr;
    out.port = port;
    freeaddrinfo(res);
    return true;
}

static sockaddr_in toSa(const Address& a) {
    sockaddr_in sa{};
    sa.sin_family = AF_INET;
    sa.sin_addr.s_addr = a.ip;
    sa.sin_port = htons(a.port);
    return sa;
}

bool UdpSocket::open(uint16_t port, std::string* err) {
    netInit();
    close();
    sock_t s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if ((intptr_t)s < 0) { if (err) *err = "não foi possível criar o socket UDP"; return false; }
    int big = 1 << 20;
    setsockopt(s, SOL_SOCKET, SO_RCVBUF, (const char*)&big, sizeof big);
    setsockopt(s, SOL_SOCKET, SO_SNDBUF, (const char*)&big, sizeof big);
    sockaddr_in sa{};
    sa.sin_family = AF_INET;
    sa.sin_addr.s_addr = htonl(INADDR_ANY);
    sa.sin_port = htons(port);
    if (bind(s, (sockaddr*)&sa, sizeof sa) != 0) {
        closeSock((intptr_t)s);
        if (err) *err = "a porta UDP " + std::to_string(port) + " já está em uso";
        return false;
    }
#ifdef _WIN32
    // evita que um ICMP "porta inalcançável" derrube o socket no Windows
    BOOL off = FALSE;
    DWORD ret = 0;
    WSAIoctl(s, _WSAIOW(IOC_VENDOR, 12), &off, sizeof off, nullptr, 0, &ret, nullptr, nullptr);
#endif
    setNonBlocking((intptr_t)s);
    s_ = (intptr_t)s;
    return true;
}

int UdpSocket::recv(uint8_t* buf, int cap, Address& from) {
    if (s_ < 0) return -1;
    sockaddr_in sa{};
    socklen_t len = sizeof sa;
    int n = (int)recvfrom((sock_t)s_, (char*)buf, cap, 0, (sockaddr*)&sa, &len);
    if (n < 0) return -1;
    from.ip = sa.sin_addr.s_addr;
    from.port = ntohs(sa.sin_port);
    return n;
}

bool UdpSocket::send(const Address& to, const uint8_t* data, int n) {
    if (s_ < 0) return false;
    sockaddr_in sa = toSa(to);
    return sendto((sock_t)s_, (const char*)data, n, 0, (sockaddr*)&sa, sizeof sa) == n;
}

bool UdpSocket::wait(int ms) {
    if (s_ < 0) return false;
    fd_set rd;
    FD_ZERO(&rd);
    FD_SET((sock_t)s_, &rd);
    timeval tv{ms / 1000, (ms % 1000) * 1000};
    return select((int)s_ + 1, &rd, nullptr, nullptr, &tv) > 0;
}

void UdpSocket::close() {
    if (s_ >= 0) closeSock(s_);
    s_ = -1;
}

uint16_t UdpSocket::localPort() const {
    sockaddr_in sa{};
    socklen_t len = sizeof sa;
    getsockname((sock_t)s_, (sockaddr*)&sa, &len);
    return ntohs(sa.sin_port);
}

bool TcpListener::open(uint16_t port, std::string* err) {
    netInit();
    close();
    sock_t s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if ((intptr_t)s < 0) { if (err) *err = "não foi possível criar o socket TCP"; return false; }
#ifndef _WIN32
    int one = 1;
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
#endif
    sockaddr_in sa{};
    sa.sin_family = AF_INET;
    sa.sin_addr.s_addr = htonl(INADDR_ANY);
    sa.sin_port = htons(port);
    if (bind(s, (sockaddr*)&sa, sizeof sa) != 0 || listen(s, 64) != 0) {
        closeSock((intptr_t)s);
        if (err) *err = "a porta TCP " + std::to_string(port) + " já está em uso";
        return false;
    }
    s_ = (intptr_t)s;
    return true;
}

intptr_t TcpListener::accept(int timeoutMs, uint32_t* peerIp) {
    if (s_ < 0) return -1;
    fd_set rd;
    FD_ZERO(&rd);
    FD_SET((sock_t)s_, &rd);
    timeval tv{timeoutMs / 1000, (timeoutMs % 1000) * 1000};
    if (select((int)s_ + 1, &rd, nullptr, nullptr, &tv) <= 0) return -1;
    sockaddr_in peer{};
    socklen_t plen = sizeof peer;
    sock_t c = ::accept((sock_t)s_, (sockaddr*)&peer, &plen);
    if (peerIp) *peerIp = peer.sin_family == AF_INET ? peer.sin_addr.s_addr : 0;
    return (intptr_t)c < 0 ? -1 : (intptr_t)c;
}

void TcpListener::close() {
    if (s_ >= 0) closeSock(s_);
    s_ = -1;
}

std::string tcpReadRequestLine(intptr_t c, int timeoutMs) { return tcpReadRequest(c, timeoutMs, nullptr, nullptr, 0); }

std::string tcpReadRequest(intptr_t c, int timeoutMs, std::string* headers, std::string* body, size_t maxBody) {
    std::string req;
    int64_t end = nowMs() + timeoutMs;
    char buf[1024];
    while (req.find("\r\n\r\n") == std::string::npos && req.find("\n\n") == std::string::npos && req.size() < 4096) {
        int64_t left = end - nowMs();
        if (left <= 0) break;
        fd_set rd;
        FD_ZERO(&rd);
        FD_SET((sock_t)c, &rd);
        timeval tv{(long)(left / 1000), (long)((left % 1000) * 1000)};
        if (select((int)c + 1, &rd, nullptr, nullptr, &tv) <= 0) break;
        int n = (int)::recv((sock_t)c, buf, sizeof buf, 0);
        if (n <= 0) break;
        req.append(buf, n);
    }
    size_t e = req.find_first_of("\r\n");
    if (headers || body) {
        size_t he = req.find("\r\n\r\n");
        size_t hstart = e == std::string::npos ? req.size() : e;
        std::string head = he == std::string::npos ? req.substr(hstart) : req.substr(hstart, he - hstart);
        if (headers) *headers = head;
        if (body && he != std::string::npos) {
            *body = req.substr(he + 4);
            // Content-Length (sem diferenciar maiúsculas): lê o resto do corpo, até maxBody
            std::string low = head;
            for (auto& ch : low) ch = (char)tolower((unsigned char)ch);
            size_t cl = low.find("\ncontent-length:");
            size_t want = cl == std::string::npos ? 0 : (size_t)strtoull(head.c_str() + cl + 16, nullptr, 10);
            if (want > maxBody) want = maxBody;
            while (body->size() < want) {
                int64_t left = end - nowMs();
                if (left <= 0) break;
                fd_set rd;
                FD_ZERO(&rd);
                FD_SET((sock_t)c, &rd);
                timeval tv{(long)(left / 1000), (long)((left % 1000) * 1000)};
                if (select((int)c + 1, &rd, nullptr, nullptr, &tv) <= 0) break;
                int n = (int)::recv((sock_t)c, buf, sizeof buf, 0);
                if (n <= 0) break;
                body->append(buf, n);
            }
            if (body->size() > want) body->resize(want);
        }
    }
    return e == std::string::npos ? req : req.substr(0, e);
}

void tcpSendAll(intptr_t c, const std::string& data) {
    size_t off = 0;
    while (off < data.size()) {
        int n = (int)::send((sock_t)c, data.data() + off, (int)(data.size() - off), 0);
        if (n <= 0) break;
        off += n;
    }
}

void tcpClose(intptr_t c) { closeSock(c); }

std::string httpGetPlain(const Address& addr, const std::string& path, int timeoutMs, size_t maxBytes) {
    netInit();
    sock_t s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if ((intptr_t)s < 0) return {};
#ifdef _WIN32
    DWORD to = (DWORD)timeoutMs;
#else
    timeval to{timeoutMs / 1000, (timeoutMs % 1000) * 1000};
#endif
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (const char*)&to, sizeof to);
    setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, (const char*)&to, sizeof to);
    sockaddr_in sa = toSa(addr);
    std::string out;
    if (connect(s, (sockaddr*)&sa, sizeof sa) == 0) {
        std::string req = "GET " + path + " HTTP/1.0\r\nHost: " + addr.str() + "\r\n\r\n";
        ::send(s, req.data(), (int)req.size(), 0);
        char buf[4096];
        int n;
        while ((n = (int)::recv(s, buf, sizeof buf, 0)) > 0 && out.size() < maxBytes + 1024) out.append(buf, n);
    }
    closeSock((intptr_t)s);
    size_t b = out.find("\r\n\r\n");
    if (out.rfind("HTTP/1.", 0) != 0 || out.find(" 200 ") > 16 || b == std::string::npos) return {};
    return out.substr(b + 4);
}

} // namespace lvnet
