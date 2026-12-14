#include "discord.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <ctime>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

using json = nlohmann::json;

namespace lvdiscord {

static std::string g_prefix = "\\\\.\\pipe\\discord-ipc-";

void Presence::setPipePrefixForTests(const std::string& p) { g_prefix = p; }

int64_t unixNow() { return (int64_t)time(nullptr); }

static bool httpsUrl(const std::string& u) { return u.rfind("https://", 0) == 0 && u.size() > 8 && u.size() < 512; }

static std::string clip(const std::string& s, size_t n) {
    if (s.size() <= n) return s;
    size_t i = n;
    while (i > 0 && ((unsigned char)s[i] & 0xC0) == 0x80) i--; // não corta no meio de um caractere UTF-8
    return s.substr(0, i);
}

std::string Presence::buildActivityJson(const Activity& a, int pid, const std::string& nonce) {
    json act = json::object();
    // o Discord exige 2 a 128 caracteres nesses campos
    if (a.details.size() >= 2) act["details"] = clip(a.details, 128);
    if (a.state.size() >= 2) act["state"] = clip(a.state, 128);
    if (a.startTime > 0) act["timestamps"] = {{"start", a.startTime}};
    json assets = json::object();
    if (!a.largeImage.empty()) assets["large_image"] = clip(a.largeImage, 256);
    if (a.largeText.size() >= 2) assets["large_text"] = clip(a.largeText, 128);
    if (!a.smallImage.empty()) assets["small_image"] = clip(a.smallImage, 256);
    if (a.smallText.size() >= 2) assets["small_text"] = clip(a.smallText, 128);
    if (!assets.empty()) act["assets"] = assets;
    if (!a.partyId.empty() && a.partyMax > 0)
        act["party"] = {{"id", clip(a.partyId, 128)}, {"size", {std::max(a.partySize, 1), std::max(a.partyMax, std::max(a.partySize, 1))}}};
    json buttons = json::array();
    for (auto& [label, url] : a.buttons)
        if (buttons.size() < 2 && !label.empty() && httpsUrl(url)) buttons.push_back({{"label", clip(label, 32)}, {"url", url}});
    if (!buttons.empty()) act["buttons"] = buttons;
    json msg = {{"cmd", "SET_ACTIVITY"}, {"args", {{"pid", pid}, {"activity", act}}}, {"nonce", nonce}};
    return msg.dump();
}

Presence::Presence(std::string applicationId) : appId_(std::move(applicationId)) {
    th_ = std::thread([this] { loop(); });
}

Presence::~Presence() {
    {
        std::lock_guard lk(m_);
        stop_ = true;
    }
    cv_.notify_all();
    if (th_.joinable()) th_.join();
}

void Presence::set(const Activity& a) {
    std::lock_guard lk(m_);
    if (wantSet_ && want_ == a) return;
    want_ = a;
    wantSet_ = true;
    wantClear_ = false;
    dirty_ = true;
    cv_.notify_all();
}

void Presence::clear() {
    std::lock_guard lk(m_);
    if (!wantSet_ && !dirty_) return;
    wantSet_ = false;
    wantClear_ = true;
    dirty_ = true;
    cv_.notify_all();
}

std::string Presence::user() const {
    std::lock_guard lk(m_);
    return user_;
}

#ifdef _WIN32

namespace {
struct Pipe {
    HANDLE h = INVALID_HANDLE_VALUE;
    ~Pipe() { close(); }
    void close() {
        if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
        h = INVALID_HANDLE_VALUE;
    }
    bool open() {
        for (int i = 0; i < 10; i++) {
            std::string path = g_prefix + std::to_string(i);
            h = CreateFileA(path.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
            if (h != INVALID_HANDLE_VALUE) return true;
        }
        return false;
    }
    bool write(uint32_t op, const std::string& payload) {
        std::string frame(8, '\0');
        uint32_t len = (uint32_t)payload.size();
        memcpy(&frame[0], &op, 4);
        memcpy(&frame[4], &len, 4);
        frame += payload;
        DWORD put = 0;
        return WriteFile(h, frame.data(), (DWORD)frame.size(), &put, nullptr) && put == frame.size();
    }
    // lê um frame se houver dados (espera até timeoutMs); false se a conexão caiu
    bool read(uint32_t& op, std::string& payload, int timeoutMs, bool& got) {
        got = false;
        auto end = std::chrono::steady_clock::now() + std::chrono::milliseconds(timeoutMs);
        for (;;) {
            DWORD avail = 0;
            if (!PeekNamedPipe(h, nullptr, 0, nullptr, &avail, nullptr)) return false;
            if (avail >= 8) break;
            if (std::chrono::steady_clock::now() >= end) return true;
            Sleep(20);
        }
        uint32_t hdr[2];
        DWORD got8 = 0;
        if (!ReadFile(h, hdr, 8, &got8, nullptr) || got8 != 8) return false;
        if (hdr[1] > (1u << 20)) return false;
        payload.assign(hdr[1], '\0');
        DWORD off = 0;
        while (off < hdr[1]) {
            DWORD n = 0;
            if (!ReadFile(h, &payload[off], hdr[1] - off, &n, nullptr) || n == 0) return false;
            off += n;
        }
        op = hdr[0];
        got = true;
        return true;
    }
};
} // namespace

void Presence::loop() {
    if (appId_.empty()) return;
    Pipe pipe;
    int nonce = 0;
    auto lastSend = std::chrono::steady_clock::now() - std::chrono::seconds(60);
    auto nextTry = std::chrono::steady_clock::now();
    const int pid = (int)GetCurrentProcessId();
    while (!stop_) {
        auto now = std::chrono::steady_clock::now();
        if (pipe.h == INVALID_HANDLE_VALUE) {
            connected_ = false;
            if (now >= nextTry) {
                if (pipe.open() && pipe.write(0, json({{"v", 1}, {"client_id", appId_}}).dump())) {
                    uint32_t op;
                    std::string p;
                    bool got = false;
                    if (pipe.read(op, p, 3000, got) && got && op == 1) {
                        json j = json::parse(p, nullptr, false);
                        if (!j.is_discarded() && j.value("evt", "") == "READY") {
                            connected_ = true;
                            std::lock_guard lk(m_);
                            auto u = j["data"]["user"];
                            user_ = u.is_object() ? u.value("global_name", u.value("username", std::string())) : "";
                            if (user_.empty() && u.is_object()) user_ = u.value("username", std::string());
                            dirty_ = wantSet_ || wantClear_; // reenvia o estado atual na reconexão
                        } else {
                            pipe.close(); // app id inválido ou recusado
                        }
                    } else {
                        pipe.close();
                    }
                } else {
                    pipe.close();
                }
                nextTry = now + std::chrono::seconds(15);
            }
        }
        if (pipe.h != INVALID_HANDLE_VALUE) {
            // drena respostas/eventos (se ninguém lê, o pipe enche)
            uint32_t op;
            std::string p;
            bool got = true;
            while (got) {
                if (!pipe.read(op, p, 0, got)) { pipe.close(); break; }
                if (got && op == 2) { pipe.close(); break; } // CLOSE
                if (got && op == 3) pipe.write(4, p);       // PING -> PONG
            }
            // envia a atividade (no máx. 1 a cada 4 s: o Discord aceita 5 a cada 20 s)
            std::unique_lock lk(m_);
            if (pipe.h != INVALID_HANDLE_VALUE && dirty_ && now - lastSend >= std::chrono::seconds(4)) {
                std::string msg;
                std::string n = std::to_string(++nonce);
                if (wantSet_) msg = buildActivityJson(want_, pid, n);
                else msg = json({{"cmd", "SET_ACTIVITY"}, {"args", {{"pid", pid}}}, {"nonce", n}}).dump();
                dirty_ = false;
                lk.unlock();
                if (!pipe.write(1, msg)) {
                    pipe.close();
                    std::lock_guard l2(m_);
                    dirty_ = true;
                }
                lastSend = now;
            }
        }
        std::unique_lock lk(m_);
        cv_.wait_for(lk, std::chrono::milliseconds(250), [this] { return stop_.load(); });
    }
    // ao sair, limpa a presença
    if (pipe.h != INVALID_HANDLE_VALUE)
        pipe.write(1, json({{"cmd", "SET_ACTIVITY"}, {"args", {{"pid", (int)GetCurrentProcessId()}}}, {"nonce", "bye"}}).dump());
    connected_ = false;
}

#else

void Presence::loop() {} // fora do Windows não há presença (o servidor Linux não usa)

#endif

} // namespace lvdiscord
