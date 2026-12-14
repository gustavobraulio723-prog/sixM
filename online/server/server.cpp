#include "server.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <ctime>
#include <fstream>
#include <random>
#include <sstream>

using namespace lvnet;
using ojson = nlohmann::ordered_json;

namespace lvserver {

static constexpr uint16_t kServerId = 0xFFFF; // remetente das mensagens do servidor no chat
static constexpr uint16_t kTeleportFlag = 2;  // flags bit1: o adaptador avisa um teleporte legítimo (spawn, morte)

// ------------------------------------------------------------------ configuração

std::string Config::defaultJson() {
    Config c;
    ojson j = {{"name", c.name},
               {"description", c.description},
               {"motd", c.motd},
               {"tags", c.tags},
               {"version", c.version},
               {"website", c.website},
               {"discord", c.discord},
               {"port", c.port},
               {"maxPlayers", c.maxPlayers},
               {"tickRate", c.tickRate},
               {"cullRadius", c.cullRadius},
               {"maxEntitiesPerPlayer", c.maxEntitiesPerPlayer},
               {"maxSpeed", c.maxSpeed},
               {"timeoutSeconds", c.timeoutSeconds}};
    return j.dump(2) + "\n";
}

Config Config::load(const std::string& path, std::string* error) {
    Config c;
    std::ifstream in(path, std::ios::binary);
    if (!in) {
        std::ofstream out(path, std::ios::binary);
        out << defaultJson();
        return c;
    }
    std::stringstream ss;
    ss << in.rdbuf();
    ojson j = ojson::parse(ss.str(), nullptr, false);
    if (j.is_discarded() || !j.is_object()) {
        if (error) *error = path + " não é um JSON válido";
        return c;
    }
    auto str = [&](const char* k, std::string& v) { if (j.contains(k) && j[k].is_string()) v = j[k].get<std::string>(); };
    auto num = [&](const char* k, auto& v, double lo, double hi) {
        if (j.contains(k) && j[k].is_number()) v = (std::remove_reference_t<decltype(v)>)std::clamp(j[k].get<double>(), lo, hi);
    };
    str("name", c.name);
    str("description", c.description);
    str("motd", c.motd);
    str("version", c.version);
    str("website", c.website);
    str("discord", c.discord);
    auto httpsOnly = [&](std::string& u, const char* field) {
        if (!u.empty() && u.rfind("https://", 0) != 0) {
            if (error) *error = std::string(field) + " precisa começar com https://";
            u.clear();
        }
    };
    httpsOnly(c.website, "website");
    httpsOnly(c.discord, "discord");
    if (j.contains("tags") && j["tags"].is_array()) {
        c.tags.clear();
        for (auto& t : j["tags"])
            if (t.is_string() && c.tags.size() < 8) c.tags.push_back(t.get<std::string>());
    }
    num("port", c.port, 1, 65535);
    num("maxPlayers", c.maxPlayers, 1, 1024);
    num("tickRate", c.tickRate, 5, 120);
    num("cullRadius", c.cullRadius, 10, 100000);
    num("maxEntitiesPerPlayer", c.maxEntitiesPerPlayer, 1, 1024);
    num("maxSpeed", c.maxSpeed, 1, 10000);
    num("timeoutSeconds", c.timeoutSeconds, 3, 600);
    if (c.name.size() > 80) c.name.resize(80);
    return c;
}

// ------------------------------------------------------------------ utilidades

std::string sanitizeName(const std::string& in) {
    std::string out;
    int chars = 0;
    for (size_t i = 0; i < in.size() && chars < 20;) {
        unsigned char c = in[i];
        size_t len = c < 0x80 ? 1 : (c >> 5) == 6 ? 2 : (c >> 4) == 14 ? 3 : (c >> 3) == 30 ? 4 : 0;
        if (len == 0 || i + len > in.size()) { i++; continue; }
        bool ok = len > 1 ? (c >= 0xC3) // letras acentuadas (Latin-1 e além); recusa controles C1
                          : (isalnum(c) || c == ' ' || c == '_' || c == '-');
        for (size_t k = 1; k < len && ok; k++) ok = ((unsigned char)in[i + k] & 0xC0) == 0x80;
        if (ok && !(c == ' ' && (out.empty() || out.back() == ' '))) {
            out.append(in, i, len);
            chars++;
        }
        i += len;
    }
    while (!out.empty() && out.back() == ' ') out.pop_back();
    int n = 0;
    for (unsigned char c : out) n += (c & 0xC0) != 0x80;
    return n >= 3 ? out : std::string();
}

std::string jsonEscape(const std::string& s) {
    std::string o;
    for (unsigned char c : s) {
        switch (c) {
        case '"': o += "\\\""; break;
        case '\\': o += "\\\\"; break;
        case '\n': o += "\\n"; break;
        case '\r': o += "\\r"; break;
        case '\t': o += "\\t"; break;
        default:
            if (c < 0x20) { char b[8]; snprintf(b, sizeof b, "\\u%04x", c); o += b; }
            else o += (char)c;
        }
    }
    return o;
}

static std::string timestamp() {
    time_t t = time(nullptr);
    char b[32];
    strftime(b, sizeof b, "%H:%M:%S", localtime(&t));
    return b;
}

// ------------------------------------------------------------------ servidor

Server::Server(LogFn log) : log_(std::move(log)) {
    std::random_device rd;
    rng_ = ((uint64_t)rd() << 32) ^ rd() ^ (uint64_t)nowMs();
}

Server::~Server() {
    stopping_ = true;
    if (http_.joinable()) http_.join();
}

void Server::log(const std::string& s) {
    if (log_) log_("[" + timestamp() + "] " + s);
}

bool Server::start(const Config& cfg, std::string* err) {
    cfg_ = cfg;
    if (!udp_.open(cfg.port, err)) return false;
    std::string tcpErr;
    if (tcp_.open(udp_.localPort(), &tcpErr)) {
        http_ = std::thread([this] { httpLoop(); });
    } else {
        log("aviso: " + tcpErr + " — o launcher não vai conseguir ver o status deste servidor");
    }
    startedAt_ = nowMs();
    nextTick_ = startedAt_;
    log("servidor \"" + cfg.name + "\" ouvindo na porta " + std::to_string(udp_.localPort()) + " (UDP jogo + TCP status) · " +
        std::to_string(cfg.tickRate) + " ticks/s · raio " + std::to_string((int)cfg.cullRadius) + " m · até " +
        std::to_string(cfg.maxPlayers) + " jogadores");
    return true;
}

void Server::step(int waitMs) {
    int64_t now = nowMs();
    int64_t left = nextTick_ - now;
    if (left > 0) udp_.wait((int)std::min<int64_t>(left, waitMs));
    std::lock_guard lk(m_);
    receive();
    now = nowMs();
    if (now >= nextTick_) {
        tick();
        nextTick_ += 1000 / cfg_.tickRate;
        if (now - nextTick_ > 1000) nextTick_ = now; // ficou muito para trás (máquina travou): não tenta compensar
    }
}

void Server::run(const std::atomic<bool>& stop) {
    while (!stop && !stopping_) step(50);
}

void Server::shutdown(const std::string& reason) {
    std::lock_guard lk(m_);
    for (auto& [id, c] : clients_) sendBye(c.addr, c.token, reason);
    clients_.clear();
    stopping_ = true;
    log("servidor encerrado");
}

void Server::receive() {
    uint8_t buf[2048];
    Address from;
    int n;
    int budget = 4096; // não deixa um flood travar o tick
    while (budget-- > 0 && (n = udp_.recv(buf, sizeof buf, from)) >= 0) handlePacket(from, buf, n);
}

void Server::handlePacket(const Address& from, const uint8_t* data, int n) {
    Reader r(data, n);
    uint32_t token;
    if (!readHeader(r, token)) return;
    if (token == 0) {
        while (r.left() >= 3) {
            Msg type = (Msg)r.u8();
            Reader body = r.sub(r.u16());
            if (!r.ok()) return;
            if (type == Msg::Hello) handleHello(from, body);
        }
        return;
    }
    Client* c = nullptr;
    for (auto& [id, cl] : clients_)
        if (cl.addr == from && cl.token == token) { c = &cl; break; }
    if (!c) return; // token errado ou cliente já removido
    int64_t now = nowMs();
    c->lastRecv = now;
    c->bytesIn += n;
    while (r.left() >= 3) {
        Msg type = (Msg)r.u8();
        Reader b = r.sub(r.u16());
        if (!r.ok()) return;
        switch (type) {
        case Msg::State: {
            uint32_t ct = b.u32(), ack = b.u32();
            uint16_t rtt = b.u16();
            PlayerState p = readPlayerState(b);
            if (!b.ok() || !std::isfinite(p.x) || !std::isfinite(p.y) || !std::isfinite(p.z)) break;
            c->echoTime = ct;
            c->echoAt = now;
            c->rtt = rtt;
            if (ack > c->ackTick && ack <= tick_) c->ackTick = ack;
            if (c->hasState && !(p.flags & kTeleportFlag)) {
                float dt = std::max(0.05f, (now - c->lastStateAt) / 1000.f);
                float dx = p.x - c->state.x, dy = p.y - c->state.y, dz = p.z - c->state.z;
                float dist = std::sqrt(dx * dx + dy * dy + dz * dz);
                if (dist > cfg_.maxSpeed * dt + 5.f) {
                    if (++c->violations > 60) {
                        removeClient(c->id, "Movimento inválido (velocidade acima do permitido)", true);
                        return;
                    }
                    break; // ignora o salto impossível
                }
            }
            c->state = p;
            c->hasState = true;
            c->lastStateAt = now;
            break;
        }
        case Msg::Chat: {
            uint16_t rid = b.u16();
            b.u16();
            std::string text = b.str16();
            if (!b.ok()) break;
            Writer w(32);
            writeHeader(w, c->token);
            size_t at = beginMsg(w, Msg::RelAck);
            w.u16(rid);
            endMsg(w, at);
            udp_.send(c->addr, w.data(), (int)w.size());
            if (std::find(c->relSeen.begin(), c->relSeen.end(), rid) != c->relSeen.end()) break;
            c->relSeen.push_back(rid);
            if (c->relSeen.size() > 64) c->relSeen.pop_front();
            if (text.size() > 200) text.resize(200);
            text.erase(std::remove_if(text.begin(), text.end(), [](char ch) { return (unsigned char)ch < 0x20; }), text.end());
            if (text.empty()) break;
            log(c->name + ": " + text);
            broadcastChat(c->id, text);
            break;
        }
        case Msg::RelAck: {
            uint16_t rid = b.u16();
            auto& q = c->relOut;
            q.erase(std::remove_if(q.begin(), q.end(), [&](const RelOut& o) { return o.rid == rid; }), q.end());
            break;
        }
        case Msg::Bye: {
            std::string why = b.str8();
            removeClient(c->id, why.empty() ? "saiu" : why, true);
            return;
        }
        default: break;
        }
    }
}

void Server::handleHello(const Address& from, Reader& r) {
    uint32_t nonce = r.u32();
    std::string name = r.str8(), version = r.str8();
    if (!r.ok()) return;
    for (auto& [id, c] : clients_)
        if (c.addr == from) {
            if (c.nonce == nonce) sendWelcome(c); // o Welcome anterior se perdeu
            return;
        }
    auto reject = [&](const std::string& why) {
        Writer w(64);
        writeHeader(w, 0);
        size_t at = beginMsg(w, Msg::Reject);
        w.u32(nonce);
        w.str8(why);
        endMsg(w, at);
        udp_.send(from, w.data(), (int)w.size());
        log("recusado " + from.str() + ": " + why);
    };
    std::string clean = sanitizeName(name);
    if (clean.empty()) return reject("Nome inválido (use 3 a 20 letras, números, espaço, - ou _)");
    if ((int)clients_.size() >= cfg_.maxPlayers) return reject("Servidor cheio (" + std::to_string(cfg_.maxPlayers) + " jogadores)");
    uint16_t id = 1;
    while (clients_.count(id)) id++;
    Client c;
    c.addr = from;
    c.id = id;
    c.nonce = nonce;
    do {
        rng_ ^= rng_ << 13; rng_ ^= rng_ >> 7; rng_ ^= rng_ << 17;
        c.token = (uint32_t)rng_;
    } while (c.token == 0);
    c.name = uniqueName(clean);
    c.lastRecv = c.joinedAt = nowMs();
    auto& ref = clients_[id] = std::move(c);
    sendWelcome(ref);
    log(ref.name + " entrou (id " + std::to_string(id) + ", " + from.str() + ", cliente " + version + ") · " +
        std::to_string(clients_.size()) + "/" + std::to_string(cfg_.maxPlayers));
    broadcastChat(kServerId, ref.name + " entrou no servidor");
}

std::string Server::uniqueName(const std::string& wanted) {
    auto taken = [&](const std::string& n) {
        for (auto& [id, c] : clients_)
            if (c.name == n) return true;
        return false;
    };
    if (!taken(wanted)) return wanted;
    for (int k = 2;; k++) {
        std::string n = wanted + " (" + std::to_string(k) + ")";
        if (!taken(n)) return n;
    }
}

void Server::sendWelcome(Client& c) {
    Writer w(256);
    writeHeader(w, 0);
    size_t at = beginMsg(w, Msg::Welcome);
    w.u32(c.nonce);
    w.u16(c.id);
    w.u32(c.token);
    w.u8((uint8_t)cfg_.tickRate);
    w.f32(cfg_.cullRadius);
    w.u16((uint16_t)cfg_.maxPlayers);
    w.str8(c.name);
    w.str8(cfg_.name);
    w.str16(cfg_.motd);
    endMsg(w, at);
    udp_.send(c.addr, w.data(), (int)w.size());
}

void Server::queueReliable(Client& c, Msg type, const std::function<void(Writer&)>& body) {
    Writer w(256);
    size_t at = beginMsg(w, type);
    uint16_t rid = c.nextRid++;
    if (c.nextRid == 0) c.nextRid = 1;
    w.u16(rid);
    body(w);
    endMsg(w, at);
    c.relOut.push_back({rid, w.bytes(), 0});
    if (c.relOut.size() > 64) c.relOut.pop_front();
}

void Server::broadcastChat(uint16_t from, const std::string& text) {
    for (auto& [id, c] : clients_)
        queueReliable(c, Msg::Chat, [&](Writer& w) {
            w.u16(from);
            w.str16(text);
        });
}

void Server::sendBye(const Address& to, uint32_t token, const std::string& reason) {
    Writer w(128);
    writeHeader(w, token);
    size_t at = beginMsg(w, Msg::Bye);
    w.str8(reason);
    endMsg(w, at);
    for (int i = 0; i < 3; i++) udp_.send(to, w.data(), (int)w.size()); // sem confirmação: manda 3 vezes
}

void Server::removeClient(uint16_t id, const std::string& reason, bool notify) {
    auto it = clients_.find(id);
    if (it == clients_.end()) return;
    std::string name = it->second.name;
    if (notify) sendBye(it->second.addr, it->second.token, reason);
    clients_.erase(it);
    log(name + " saiu (" + reason + ") · " + std::to_string(clients_.size()) + "/" + std::to_string(cfg_.maxPlayers));
    broadcastChat(kServerId, name + " saiu do servidor");
}

void Server::tick() {
    tick_++;
    int64_t now = nowMs();
    std::vector<uint16_t> dead;
    for (auto& [id, c] : clients_)
        if (now - c.lastRecv > cfg_.timeoutSeconds * 1000LL) dead.push_back(id);
    for (auto id : dead) removeClient(id, "tempo esgotado (conexão perdida)", false);
    for (auto& [id, c] : clients_) sendSnapshot(c);
}

void Server::sendSnapshot(Client& c) {
    int64_t now = nowMs();
    // baseline = último snapshot que o cliente confirmou
    const Snap* base = nullptr;
    if (c.ackTick) {
        const Snap& s = c.history[c.ackTick % c.history.size()];
        if (s.tick == c.ackTick) base = &s;
    }
    static const View empty;
    const View& bv = base ? base->view : empty;

    // interesse: quem está dentro do raio, do mais perto para o mais longe
    std::vector<std::pair<float, const Client*>> near;
    if (c.hasState) {
        float r2 = cfg_.cullRadius * cfg_.cullRadius;
        for (auto& [id, o] : clients_) {
            if (id == c.id || !o.hasState) continue;
            float dx = o.state.x - c.state.x, dy = o.state.y - c.state.y, dz = o.state.z - c.state.z;
            float d2 = dx * dx + dy * dy + dz * dz;
            if (d2 <= r2) near.push_back({d2, &o});
        }
        std::sort(near.begin(), near.end(), [](auto& a, auto& b) { return a.first < b.first; });
        if ((int)near.size() > cfg_.maxEntitiesPerPlayer) near.resize(cfg_.maxEntitiesPerPlayer);
    }

    Writer w(kMaxPacket + 64);
    writeHeader(w, c.token);
    size_t at = beginMsg(w, Msg::Snapshot);
    w.u32(tick_);
    w.u32(base ? base->tick : 0);
    w.u32(c.echoTime);
    w.u16((uint16_t)std::clamp<int64_t>(c.echoAt ? now - c.echoAt : 0, 0, 65535));
    w.u16((uint16_t)clients_.size());
    size_t countAt = w.size();
    w.u16(0);
    uint16_t count = 0;
    const size_t budget = kMaxPacket - 64;
    View sent; // o que o cliente terá depois deste snapshot
    std::vector<uint16_t> inScope;
    for (auto& [d2, o] : near) {
        EntityState cur = EntityState::from(o->state, o->name);
        auto bit = bv.find(o->id);
        const EntityState* b = bit == bv.end() ? nullptr : &bit->second;
        inScope.push_back(o->id);
        if (w.size() + 48 > budget) { // sem espaço: fica como estava no baseline (se existia)
            if (b) sent[o->id] = *b;
            continue;
        }
        if (writeEntityDelta(w, o->id, b, cur)) count++;
        sent[o->id] = cur;
    }
    for (auto& [id, e] : bv) {
        if (std::find(inScope.begin(), inScope.end(), id) != inScope.end()) continue;
        if (w.size() + 3 > budget) { sent[id] = e; continue; } // remove no próximo
        writeEntityRemoved(w, id);
        count++;
    }
    w.patchU16(countAt, count);
    endMsg(w, at);

    // mensagens confiáveis pendentes (reenviadas a cada 250 ms até a confirmação)
    for (auto& rel : c.relOut) {
        if (now - rel.lastSend < 250) continue;
        if (w.size() + rel.msg.size() > kMaxPacket) break;
        w.raw(rel.msg.data(), rel.msg.size());
        rel.lastSend = now;
    }
    Snap& slot = c.history[tick_ % c.history.size()];
    slot.tick = tick_;
    slot.view = std::move(sent);
    c.bytesOut += w.size();
    udp_.send(c.addr, w.data(), (int)w.size());
}

// ------------------------------------------------------------------ console e status

std::string Server::status() {
    std::lock_guard lk(m_);
    std::string s = cfg_.name + " · " + std::to_string(clients_.size()) + "/" + std::to_string(cfg_.maxPlayers) + " jogadores · tick " +
                    std::to_string(tick_) + " · no ar há " + std::to_string((nowMs() - startedAt_) / 1000) + " s\n";
    for (auto& [id, c] : clients_) {
        char b[256];
        snprintf(b, sizeof b, "  #%-3u %-22s %-21s ping %4d ms  pos (%.0f, %.0f, %.0f)  enviado %.1f KB\n", id, c.name.c_str(),
                 c.addr.str().c_str(), c.rtt, c.state.x, c.state.y, c.state.z, c.bytesOut / 1024.0);
        s += b;
    }
    return s;
}

bool Server::kick(uint16_t id, const std::string& reason) {
    std::lock_guard lk(m_);
    if (!clients_.count(id)) return false;
    removeClient(id, reason.empty() ? "Expulso pelo administrador" : reason, true);
    return true;
}

void Server::say(const std::string& text) {
    std::lock_guard lk(m_);
    log("[servidor] " + text);
    broadcastChat(kServerId, text);
}

size_t Server::playerCount() {
    std::lock_guard lk(m_);
    return clients_.size();
}

std::string Server::infoJson() {
    std::lock_guard lk(m_);
    std::string tags;
    for (auto& t : cfg_.tags) tags += (tags.empty() ? "\"" : ",\"") + jsonEscape(t) + "\"";
    return "{\"name\":\"" + jsonEscape(cfg_.name) + "\",\"description\":\"" + jsonEscape(cfg_.description) +
           "\",\"players\":" + std::to_string(clients_.size()) + ",\"maxPlayers\":" + std::to_string(cfg_.maxPlayers) +
           ",\"tags\":[" + tags + "],\"version\":\"" + jsonEscape(cfg_.version) + "\",\"website\":\"" + jsonEscape(cfg_.website) + "\",\"discord\":\"" + jsonEscape(cfg_.discord) +
           "\",\"protocol\":" + std::to_string(kProtocol) +
           ",\"tickRate\":" + std::to_string(cfg_.tickRate) + "}";
}

std::string Server::playersJson() {
    std::lock_guard lk(m_);
    std::string out = "[";
    for (auto& [id, c] : clients_) {
        if (out.size() > 1) out += ",";
        out += "{\"id\":" + std::to_string(id) + ",\"name\":\"" + jsonEscape(c.name) + "\",\"ping\":" + std::to_string(c.rtt) + "}";
    }
    return out + "]";
}

void Server::httpLoop() {
    while (!stopping_) {
        intptr_t c = tcp_.accept(250);
        if (c < 0) continue;
        std::string line = tcpReadRequestLine(c, 2000);
        std::string path;
        if (line.rfind("GET ", 0) == 0) path = line.substr(4, line.find(' ', 4) - 4);
        std::string body, status = "200 OK";
        if (path == "/info.json") body = infoJson();
        else if (path == "/players.json") body = playersJson();
        else { status = "404 Not Found"; body = "{\"error\":\"not found\"}"; }
        if (!line.empty())
            tcpSendAll(c, "HTTP/1.0 " + status + "\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\n"
                          "Cache-Control: no-cache\r\nContent-Length: " + std::to_string(body.size()) + "\r\nConnection: close\r\n\r\n" + body);
        tcpClose(c);
    }
}

} // namespace lvserver
