#include "net.h"
#include "i18n.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <bcrypt.h>
#include <winhttp.h>

#include <chrono>
#include <mutex>

#ifndef WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
#define WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY 4
#endif
#ifndef NT_SUCCESS
#define NT_SUCCESS(s) (((NTSTATUS)(s)) >= 0)
#endif

namespace lv {

// ---------------------------------------------------------------- HTTP

namespace {
struct H {
    HINTERNET h = nullptr;
    ~H() { if (h) WinHttpCloseHandle(h); }
};

std::string netError(DWORD e) {
    switch (e) {
    case ERROR_WINHTTP_TIMEOUT: return tr("Tempo esgotado na conexão");
    case ERROR_WINHTTP_NAME_NOT_RESOLVED: return tr("Servidor não encontrado (DNS)");
    case ERROR_WINHTTP_CANNOT_CONNECT: return tr("Não foi possível conectar ao servidor");
    case ERROR_WINHTTP_CONNECTION_ERROR: return tr("Conexão interrompida");
    case ERROR_WINHTTP_SECURE_FAILURE:
    case ERROR_WINHTTP_SECURE_INVALID_CA:
    case ERROR_WINHTTP_SECURE_CERT_DATE_INVALID:
    case ERROR_WINHTTP_SECURE_CERT_CN_INVALID: return tr("Falha de segurança (certificado HTTPS inválido)");
    case ERROR_WINHTTP_REDIRECT_FAILED: return tr("Redirecionamento recusado (HTTPS para HTTP)");
    default: return trf("Erro de rede ({1})", {std::to_string(e)});
    }
}

struct Request {
    H session, connect, request;
    int status = 0;

    Request(const std::string& url, const std::wstring& headers, int timeoutMs) {
        checkUrl(url);
        std::wstring w = widen(url);
        URL_COMPONENTS uc{};
        uc.dwStructSize = sizeof uc;
        uc.dwSchemeLength = uc.dwHostNameLength = uc.dwUrlPathLength = uc.dwExtraInfoLength = (DWORD)-1;
        if (!WinHttpCrackUrl(w.c_str(), 0, 0, &uc)) throw Error(trf("URL inválida: {1}", {url}));
        std::wstring host(uc.lpszHostName, uc.dwHostNameLength);
        std::wstring path(uc.lpszUrlPath, uc.dwUrlPathLength);
        if (uc.lpszExtraInfo) path.append(uc.lpszExtraInfo, uc.dwExtraInfoLength);
        if (path.empty()) path = L"/";

        session.h = WinHttpOpen(L"LeonidaVI-Launcher/1.0", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, nullptr, nullptr, 0);
        if (!session.h)
            session.h = WinHttpOpen(L"LeonidaVI-Launcher/1.0", WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                                    WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
        if (!session.h) throw Error(netError(GetLastError()));
        WinHttpSetTimeouts(session.h, timeoutMs, timeoutMs, timeoutMs, timeoutMs);
        connect.h = WinHttpConnect(session.h, host.c_str(), uc.nPort, 0);
        if (!connect.h) throw Error(netError(GetLastError()));
        DWORD flags = uc.nScheme == INTERNET_SCHEME_HTTPS ? WINHTTP_FLAG_SECURE : 0;
        request.h = WinHttpOpenRequest(connect.h, L"GET", path.c_str(), nullptr, WINHTTP_NO_REFERER,
                                       WINHTTP_DEFAULT_ACCEPT_TYPES, flags);
        if (!request.h) throw Error(netError(GetLastError()));
        if (!WinHttpSendRequest(request.h, headers.empty() ? WINHTTP_NO_ADDITIONAL_HEADERS : headers.c_str(),
                                headers.empty() ? 0 : (DWORD)-1L, WINHTTP_NO_REQUEST_DATA, 0, 0, 0) ||
            !WinHttpReceiveResponse(request.h, nullptr))
            throw Error(netError(GetLastError()));
        DWORD code = 0, sz = sizeof code;
        WinHttpQueryHeaders(request.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                            WINHTTP_HEADER_NAME_BY_INDEX, &code, &sz, WINHTTP_NO_HEADER_INDEX);
        status = (int)code;
    }

    // Lê o corpo em blocos; devolve false quando acabou.
    size_t read(char* buf, size_t n) {
        DWORD got = 0;
        if (!WinHttpReadData(request.h, buf, (DWORD)n, &got)) throw Error(netError(GetLastError()));
        return got;
    }
};

std::string fileNameOf(const std::string& url) {
    size_t q = url.find_first_of("?#");
    std::string u = url.substr(0, q);
    size_t s = u.find_last_of('/');
    return s == std::string::npos ? u : u.substr(s + 1);
}
} // namespace

std::string httpGetText(const std::string& url, int timeoutMs, size_t maxBytes) {
    Request r(url, L"", timeoutMs);
    if (r.status != 200)
        throw Error(trf("Falha ao buscar {1} (HTTP {2})", {fileNameOf(url), std::to_string(r.status)}));
    std::string out;
    char buf[16384];
    size_t n;
    while ((n = r.read(buf, sizeof buf)) > 0) {
        out.append(buf, n);
        if (out.size() > maxBytes) throw Error(trf("Resposta grande demais: {1}", {fileNameOf(url)}));
    }
    return out;
}

void httpStream(const std::string& url, int64_t rangeFrom, const std::function<void(int)>& onStart,
                const std::function<void(const char*, size_t)>& onChunk, const std::atomic<bool>* cancel,
                int timeoutMs) {
    std::wstring headers;
    if (rangeFrom > 0) headers = L"Range: bytes=" + std::to_wstring(rangeFrom) + L"-";
    Request r(url, headers, timeoutMs);
    onStart(r.status);
    std::vector<char> buf(256 * 1024);
    size_t n;
    for (;;) {
        if (cancel && *cancel) throw Cancelled();
        n = r.read(buf.data(), buf.size());
        if (n == 0) break;
        onChunk(buf.data(), n);
    }
}

// ---------------------------------------------------------------- SHA-256

Sha256::Sha256() {
    BCRYPT_ALG_HANDLE a = nullptr;
    BCRYPT_HASH_HANDLE h = nullptr;
    if (!NT_SUCCESS(BCryptOpenAlgorithmProvider(&a, BCRYPT_SHA256_ALGORITHM, nullptr, 0)) ||
        !NT_SUCCESS(BCryptCreateHash(a, &h, nullptr, 0, nullptr, 0, 0))) {
        if (a) BCryptCloseAlgorithmProvider(a, 0);
        throw Error(tr("SHA-256 indisponível no sistema"));
    }
    alg_ = a;
    hash_ = h;
}

Sha256::~Sha256() {
    if (hash_) BCryptDestroyHash((BCRYPT_HASH_HANDLE)hash_);
    if (alg_) BCryptCloseAlgorithmProvider((BCRYPT_ALG_HANDLE)alg_, 0);
}

void Sha256::update(const void* data, size_t n) {
    const UCHAR* p = (const UCHAR*)data;
    while (n > 0) {
        ULONG chunk = (ULONG)std::min<size_t>(n, 1u << 30);
        BCryptHashData((BCRYPT_HASH_HANDLE)hash_, (PUCHAR)p, chunk, 0);
        p += chunk;
        n -= chunk;
    }
}

std::string Sha256::hex() {
    UCHAR d[32];
    BCryptFinishHash((BCRYPT_HASH_HANDLE)hash_, d, sizeof d, 0);
    static const char* x = "0123456789abcdef";
    std::string s(64, '0');
    for (int i = 0; i < 32; i++) {
        s[i * 2] = x[d[i] >> 4];
        s[i * 2 + 1] = x[d[i] & 15];
    }
    return s;
}

std::string sha256Bytes(const void* data, size_t n) {
    Sha256 h;
    h.update(data, n);
    return h.hex();
}

std::string sha256File(const fs::path& p, const std::atomic<bool>* cancel, const std::function<void(uint64_t)>& onBytes) {
    File f(p, File::Read);
    Sha256 h;
    std::vector<char> buf(1u << 20);
    uint64_t pending = 0;
    size_t n;
    while ((n = f.read(buf.data(), buf.size())) > 0) {
        if (cancel && *cancel) throw Cancelled();
        h.update(buf.data(), n);
        pending += n;
        if (onBytes && pending >= (16u << 20)) {
            onBytes(pending);
            pending = 0;
        }
    }
    if (onBytes && pending) onBytes(pending);
    return h.hex();
}

// ---------------------------------------------------------------- ping TCP

namespace {
// Conecta com tempo limite. Devolve o socket (ou INVALID_SOCKET) e o tempo de conexão.
SOCKET connectTcp(const std::string& host, int port, int timeoutMs, int* ms) {
    static std::once_flag once;
    std::call_once(once, [] {
        WSADATA w;
        WSAStartup(MAKEWORD(2, 2), &w);
    });
    addrinfo hints{}, *res = nullptr;
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    if (getaddrinfo(host.c_str(), std::to_string(port).c_str(), &hints, &res) != 0 || !res) return INVALID_SOCKET;
    SOCKET out = INVALID_SOCKET;
    for (addrinfo* a = res; a && out == INVALID_SOCKET; a = a->ai_next) {
        SOCKET s = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (s == INVALID_SOCKET) continue;
        u_long nb = 1;
        ioctlsocket(s, FIONBIO, &nb);
        auto t0 = std::chrono::steady_clock::now();
        bool ok = connect(s, a->ai_addr, (int)a->ai_addrlen) == 0;
        if (!ok && WSAGetLastError() == WSAEWOULDBLOCK) {
            fd_set wr, ex;
            FD_ZERO(&wr);
            FD_ZERO(&ex);
            FD_SET(s, &wr);
            FD_SET(s, &ex);
            timeval tv{timeoutMs / 1000, (timeoutMs % 1000) * 1000};
            if (select(0, nullptr, &wr, &ex, &tv) > 0 && FD_ISSET(s, &wr)) {
                int err = 0, len = sizeof err;
                getsockopt(s, SOL_SOCKET, SO_ERROR, (char*)&err, &len);
                ok = err == 0;
            }
        }
        if (ok) {
            if (ms) *ms = std::max(1, (int)std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - t0).count());
            nb = 0;
            ioctlsocket(s, FIONBIO, &nb);
            DWORD to = (DWORD)timeoutMs;
            setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (const char*)&to, sizeof to);
            setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, (const char*)&to, sizeof to);
            out = s;
        } else {
            closesocket(s);
        }
    }
    freeaddrinfo(res);
    return out;
}

std::string plainGet(const std::string& host, int port, const std::string& path, int timeoutMs) {
    SOCKET s = connectTcp(host, port, timeoutMs, nullptr);
    if (s == INVALID_SOCKET) return {};
    std::string req = "GET " + path + " HTTP/1.0\r\nHost: " + host + "\r\nUser-Agent: LeonidaVI-Launcher\r\n\r\n";
    send(s, req.data(), (int)req.size(), 0);
    std::string out;
    char buf[4096];
    int n;
    while ((n = recv(s, buf, sizeof buf, 0)) > 0) {
        out.append(buf, n);
        if (out.size() > (256u << 10)) break; // status é pequeno; corta respostas estranhas
    }
    closesocket(s);
    if (out.rfind("HTTP/1.", 0) != 0 || out.find(" 200 ") > 16) return {};
    size_t b = out.find("\r\n\r\n");
    return b == std::string::npos ? std::string() : out.substr(b + 4);
}
} // namespace

PingResult tcpPing(const std::string& host, int port, int timeoutMs) {
    PingResult r;
    SOCKET s = connectTcp(host, port, timeoutMs, &r.ms);
    r.online = s != INVALID_SOCKET;
    if (r.online) closesocket(s);
    else r.ms = -1;
    return r;
}

ServerQuery queryServer(const std::string& host, int port, int timeoutMs) {
    ServerQuery q;
    q.ping = tcpPing(host, port, timeoutMs);
    if (!q.ping.online) return q;
    q.info = plainGet(host, port, "/info.json", timeoutMs);
    if (!q.info.empty()) q.players = plainGet(host, port, "/players.json", timeoutMs);
    return q;
}

} // namespace lv
