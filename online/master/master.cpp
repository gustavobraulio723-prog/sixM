#include "master.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <chrono>
#include <memory>
#include <thread>

using json = nlohmann::json;

namespace lvmaster {

static constexpr int kMaxConcurrent = 64;

std::string urlDecode(const std::string& s) {
    std::string o;
    for (size_t i = 0; i < s.size(); i++) {
        if (s[i] == '%' && i + 2 < s.size() && isxdigit((unsigned char)s[i + 1]) && isxdigit((unsigned char)s[i + 2])) {
            o += (char)std::stoi(s.substr(i + 1, 2), nullptr, 16);
            i += 2;
        } else if (s[i] == '+') o += ' ';
        else o += s[i];
    }
    return o;
}

std::string urlEncode(const std::string& s) {
    static const char* hex = "0123456789ABCDEF";
    std::string o;
    for (unsigned char c : s) {
        if (isalnum(c) || c == '-' || c == '_' || c == '.' || c == '~') o += (char)c;
        else {
            o += '%';
            o += hex[c >> 4];
            o += hex[c & 15];
        }
    }
    return o;
}

std::map<std::string, std::string> parseQuery(const std::string& q) {
    std::map<std::string, std::string> out;
    size_t i = 0;
    while (i <= q.size() && out.size() < 32) {
        size_t amp = q.find('&', i);
        std::string kv = q.substr(i, amp == std::string::npos ? std::string::npos : amp - i);
        size_t eq = kv.find('=');
        if (!kv.empty()) out[urlDecode(kv.substr(0, eq))] = eq == std::string::npos ? "" : urlDecode(kv.substr(eq + 1));
        if (amp == std::string::npos) break;
        i = amp + 1;
    }
    return out;
}

std::string cleanText(const std::string& in, size_t maxBytes) {
    std::string out;
    for (size_t i = 0; i < in.size();) {
        unsigned char c = in[i];
        size_t len = c < 0x80 ? 1 : (c >> 5) == 6 ? 2 : (c >> 4) == 14 ? 3 : (c >> 3) == 30 ? 4 : 0;
        if (len == 0 || i + len > in.size()) { i++; continue; }
        bool ok = len > 1 ? c >= 0xC3 : (c >= 0x20 && c != 0x7F);
        for (size_t k = 1; k < len && ok; k++) ok = ((unsigned char)in[i + k] & 0xC0) == 0x80;
        if (ok) {
            if (out.size() + len > maxBytes) break;
            out.append(in, i, len);
        }
        i += len;
    }
    size_t a = out.find_first_not_of(' '), b = out.find_last_not_of(' ');
    return a == std::string::npos ? "" : out.substr(a, b - a + 1);
}

static bool defaultVerify(const lvnet::Address& a) {
    std::string body = lvnet::httpGetPlain(a, "/info.json", 3000, 64u << 10);
    json j = json::parse(body, nullptr, false);
    return !j.is_discarded() && j.is_object();
}

Master::Master(MasterConfig cfg, VerifyFn verify) : cfg_(cfg), verify_(verify ? std::move(verify) : VerifyFn(defaultVerify)) {}

void Master::expire(int64_t now) {
    for (auto it = entries_.begin(); it != entries_.end();)
        it = now - it->second.lastSeen > (int64_t)cfg_.ttlSeconds * 1000 ? entries_.erase(it) : std::next(it);
    for (auto it = rate_.begin(); it != rate_.end();)
        it = now - it->second.windowStart > 120000 ? rate_.erase(it) : std::next(it);
}

static Reply err(int code, const std::string& msg) { return {code, json{{"error", msg}}.dump()}; }

Reply Master::heartbeat(uint32_t ip, const std::string& query, int64_t now) {
    if (ip == 0) return err(400, "IPv4 obrigatório");
    if (!cfg_.allowLoopback && *(const unsigned char*)&ip == 127) return err(403, "heartbeat de 127.0.0.1 não entra na lista (use --allow-local para testar)");
    auto q = parseQuery(query);
    auto num = [&](const char* k, int lo, int hi, int def) {
        auto it = q.find(k);
        if (it == q.end() || it->second.empty() || it->second.size() > 6) return def;
        if (!std::all_of(it->second.begin(), it->second.end(), [](char c) { return isdigit((unsigned char)c) || c == '-'; })) return def;
        try { return std::clamp(std::stoi(it->second), lo, hi); } catch (...) { return def; }
    };
    int port = num("port", 0, 65535, 0);
    if (port < 1) return err(400, "port inválida");
    std::string name = cleanText(q["name"], 80);
    if (name.empty()) return err(400, "name obrigatório");
    uint64_t key = ((uint64_t)ip << 16) | (uint16_t)port;
    bool needVerify = false;
    {
        std::lock_guard lk(m_);
        expire(now);
        auto& r = rate_[ip];
        if (now - r.windowStart >= 60000) r = {now, 0};
        if (++r.hits > cfg_.heartbeatsPerMinutePerIp) return err(429, "heartbeats demais deste IP; tente em 1 minuto");
        auto it = entries_.find(key);
        if (it == entries_.end()) {
            int fromIp = 0;
            for (auto& [k, e] : entries_) fromIp += e.ip == ip;
            if (fromIp >= cfg_.maxServersPerIp) return err(429, "servidores demais neste IP");
            if ((int)entries_.size() >= cfg_.maxServers) return err(503, "lista cheia");
            needVerify = cfg_.verify;
        } else {
            needVerify = cfg_.verify && now - it->second.verifiedAt > (int64_t)cfg_.verifyEverySeconds * 1000;
        }
    }
    if (needVerify) { // fora do lock: é rede
        lvnet::Address a;
        a.ip = ip;
        a.port = (uint16_t)port;
        if (!verify_(a)) return err(403, "não consegui abrir http://" + a.str() + "/info.json (abra a porta TCP)");
    }
    std::lock_guard lk(m_);
    if (!entries_.count(key)) { // reconfere os limites (outra thread pode ter inserido enquanto verificava)
        int fromIp = 0;
        for (auto& [k, e] : entries_) fromIp += e.ip == ip;
        if (fromIp >= cfg_.maxServersPerIp) return err(429, "servidores demais neste IP");
        if ((int)entries_.size() >= cfg_.maxServers) return err(503, "lista cheia");
    }
    Entry& e = entries_[key];
    if (e.firstSeen == 0) e.firstSeen = now;
    if (needVerify) e.verifiedAt = now;
    e.ip = ip;
    e.port = (uint16_t)port;
    e.name = name;
    e.description = cleanText(q["description"], 200);
    e.version = cleanText(q["version"], 20);
    e.maxPlayers = num("max", 1, 1024, 32);
    e.players = std::min(num("players", 0, 1024, 0), e.maxPlayers);
    e.ping = num("ping", -1, 10000, -1);
    e.tags.clear();
    std::string tags = q["tags"];
    for (size_t i = 0; i <= tags.size() && e.tags.size() < 8;) {
        size_t c = tags.find(',', i);
        std::string t = cleanText(tags.substr(i, c == std::string::npos ? std::string::npos : c - i), 24);
        if (!t.empty()) e.tags.push_back(t);
        if (c == std::string::npos) break;
        i = c + 1;
    }
    e.lastSeen = now;
    return {200, json{{"ok", true}, {"ttl", cfg_.ttlSeconds}}.dump()};
}

std::string Master::listJson(int64_t now) {
    std::lock_guard lk(m_);
    expire(now);
    std::vector<const Entry*> v;
    for (auto& [k, e] : entries_) v.push_back(&e);
    std::stable_sort(v.begin(), v.end(), [](const Entry* a, const Entry* b) { return a->players > b->players; });
    json arr = json::array();
    for (auto* e : v) {
        lvnet::Address a;
        a.ip = e->ip;
        std::string host = a.str();
        host = host.substr(0, host.rfind(':'));
        arr.push_back({{"name", e->name},
                       {"host", host},
                       {"port", e->port},
                       {"players", e->players},
                       {"maxPlayers", e->maxPlayers},
                       {"tags", e->tags},
                       {"description", e->description},
                       {"version", e->version},
                       {"ping", e->ping},
                       {"lastSeen", (now - e->lastSeen) / 1000}});
    }
    return arr.dump(-1, ' ', false, json::error_handler_t::replace);
}

size_t Master::count(int64_t now) {
    std::lock_guard lk(m_);
    expire(now);
    return entries_.size();
}

Reply Master::handle(uint32_t ip, const std::string& line, int64_t now) {
    if (line.rfind("GET ", 0) != 0) return err(405, "só GET");
    size_t e = line.find(' ', 4);
    std::string target = line.substr(4, e == std::string::npos ? std::string::npos : e - 4);
    size_t qm = target.find('?');
    std::string path = target.substr(0, qm), query = qm == std::string::npos ? "" : target.substr(qm + 1);
    if (path == "/servers.json" || path == "/") return {200, listJson(now)};
    if (path == "/heartbeat") return heartbeat(ip, query, now);
    return err(404, "not found");
}

static const char* statusText(int code) {
    switch (code) {
    case 200: return "200 OK";
    case 400: return "400 Bad Request";
    case 403: return "403 Forbidden";
    case 404: return "404 Not Found";
    case 405: return "405 Method Not Allowed";
    case 429: return "429 Too Many Requests";
    default: return "503 Service Unavailable";
    }
}

void serve(Master& m, lvnet::TcpListener& tcp, const std::atomic<bool>& stop, const std::function<void(const std::string&)>& log) {
    auto busy = std::make_shared<std::atomic<int>>(0);
    while (!stop) {
        uint32_t ip = 0;
        intptr_t c = tcp.accept(250, &ip);
        if (c < 0) continue;
        if (*busy >= kMaxConcurrent) {
            lvnet::tcpSendAll(c, "HTTP/1.0 503 Service Unavailable\r\nRetry-After: 2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            lvnet::tcpClose(c);
            continue;
        }
        ++*busy;
        std::thread([&m, c, ip, busy, log] {
            std::string line = lvnet::tcpReadRequestLine(c, 3000);
            if (!line.empty()) {
                Reply r = m.handle(ip, line, lvnet::nowMs());
                if (log && r.code != 200) {
                    lvnet::Address a;
                    a.ip = ip;
                    log(a.str() + " " + statusText(r.code) + " " + r.body);
                }
                lvnet::tcpSendAll(c, std::string("HTTP/1.0 ") + statusText(r.code) +
                                         "\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\n"
                                         "Cache-Control: no-cache\r\nContent-Length: " + std::to_string(r.body.size()) +
                                         "\r\nConnection: close\r\n\r\n" + r.body);
            }
            lvnet::tcpClose(c);
            --*busy;
        }).detach();
    }
    while (*busy > 0) std::this_thread::sleep_for(std::chrono::milliseconds(10));
}

} // namespace lvmaster
