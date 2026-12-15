#include "server.h"
#include "resources.h"

#include <nlohmann/json.hpp>
#include <filesystem>
#include <thread>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <ctime>
#include <fstream>
#include <random>
#include <set>
#include <sstream>

using namespace lvnet;
using ojson = nlohmann::ordered_json;
using json = nlohmann::json;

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
               {"timeoutSeconds", c.timeoutSeconds},
               {"voiceEnabled", c.voiceEnabled},
               {"voiceRanges", c.voiceRanges},
               {"resourcesDir", c.resourcesDir},
               {"resources", {"comandos", "praia-props", "meu-hud", "carro-custom", "garagem-nui"}},
               {"admins", ojson::array()},
               {"convars", {{"sv_hostname_curto", "Leonida"}}},
               {"combat", {{"enabled", c.combat.enabled},
                           {"maxHealth", c.combat.maxHealth},
                           {"maxArmor", c.combat.maxArmor},
                           {"respawnSeconds", c.combat.respawnMs / 1000.0},
                           {"spawnProtectionSeconds", c.combat.spawnProtectionMs / 1000.0},
                           {"maxDamagePerShot", c.combat.maxDamagePerShot},
                           {"fallback", {{"damage", c.combat.fallback.damage}, {"rpm", c.combat.fallback.rpm}, {"range", c.combat.fallback.range},
                                         {"headMult", c.combat.fallback.headMult}, {"limbMult", c.combat.fallback.limbMult}}},
                           {"weapons", ojson::object()}}}};
    return j.dump(2) + "\n";
}

Config Config::load(const std::string& path, std::string* error) {
    Config c;
    std::string text;
    {
        std::ifstream in(path, std::ios::binary);
        if (in) {
            std::stringstream ss;
            ss << in.rdbuf();
            text = ss.str();
        } else { // primeira execução: cria o arquivo com os padrões (e já inicia os recursos de exemplo)
            text = defaultJson();
            std::ofstream out(path, std::ios::binary);
            out << text;
        }
    }
    ojson j = ojson::parse(text, nullptr, false);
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
    str("resourcesDir", c.resourcesDir);
    if (j.contains("voiceEnabled") && j["voiceEnabled"].is_boolean()) c.voiceEnabled = j["voiceEnabled"].get<bool>();
    if (j.contains("voiceRanges") && j["voiceRanges"].is_array()) {
        std::vector<float> r;
        for (auto& v : j["voiceRanges"])
            if (v.is_number() && r.size() < 8) r.push_back(std::clamp(v.get<float>(), 1.f, 250.f));
        if (!r.empty()) c.voiceRanges = r;
    }
    auto strList = [&](const char* k, std::vector<std::string>& v) {
        if (!j.contains(k) || !j[k].is_array()) return;
        v.clear();
        for (auto& t : j[k])
            if (t.is_string()) v.push_back(t.get<std::string>());
    };
    if (!j.contains("resources")) c.resources = {};
    strList("resources", c.resources);
    strList("admins", c.admins);
    if (j.contains("convars") && j["convars"].is_object())
        for (auto& [k, v] : j["convars"].items()) c.convars[k] = v.is_string() ? v.get<std::string>() : v.dump();
    if (j.contains("combat") && j["combat"].is_object()) {
        auto& cj = j["combat"];
        auto& cs = c.combat;
        auto cnum = [&](const ojson& o, const char* k, auto& v, double lo, double hi) {
            if (o.contains(k) && o[k].is_number()) v = (std::remove_reference_t<decltype(v)>)std::clamp(o[k].get<double>(), lo, hi);
        };
        if (cj.contains("enabled") && cj["enabled"].is_boolean()) cs.enabled = cj["enabled"].get<bool>();
        cnum(cj, "maxHealth", cs.maxHealth, 1, 10000);
        cnum(cj, "maxArmor", cs.maxArmor, 0, 10000);
        double rs = cs.respawnMs / 1000.0, sp = cs.spawnProtectionMs / 1000.0;
        cnum(cj, "respawnSeconds", rs, 0, 600);
        cnum(cj, "spawnProtectionSeconds", sp, 0, 60);
        cs.respawnMs = (int)(rs * 1000), cs.spawnProtectionMs = (int)(sp * 1000);
        cnum(cj, "maxDamagePerShot", cs.maxDamagePerShot, 1, 10000);
        auto weapon = [&](const ojson& o, combat::WeaponSpec& w) {
            cnum(o, "damage", w.damage, 0, 10000);
            cnum(o, "rpm", w.rpm, 1, 6000);
            cnum(o, "range", w.range, 0.5, 5000);
            cnum(o, "headMult", w.headMult, 0, 20);
            cnum(o, "limbMult", w.limbMult, 0, 20);
            cnum(o, "pellets", w.pellets, 1, 32);
        };
        if (cj.contains("fallback") && cj["fallback"].is_object()) weapon(cj["fallback"], cs.fallback);
        // "weapons": { "<hash do jogo, decimal ou 0x…>": {damage, rpm, range, headMult, limbMult, pellets} }
        if (cj.contains("weapons") && cj["weapons"].is_object())
            for (auto& [k, v] : cj["weapons"].items()) {
                if (!v.is_object()) continue;
                char* end = nullptr;
                unsigned long long h = std::strtoull(k.c_str(), &end, 0);
                if (k.empty() || *end || h > 0xFFFFFFFFull) {
                    if (error) *error = "combat.weapons: chave inválida \"" + k + "\" (use o hash da arma, ex. 0x1B06D571)";
                    continue;
                }
                combat::WeaponSpec w = cs.weapons.count((uint32_t)h) ? cs.weapons[(uint32_t)h] : cs.fallback;
                weapon(v, w);
                cs.weapons[(uint32_t)h] = w;
            }
    }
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
    while (httpThreads_ > 0) std::this_thread::sleep_for(std::chrono::milliseconds(10));
    if (res_) {
        std::lock_guard lk(m_);
        res_->stopAll();
    }
}

void Server::log(const std::string& s) {
    if (log_) log_("[" + timestamp() + "] " + s);
}

bool Server::start(const Config& cfg, std::string* err) {
    cfg_ = cfg;
    combat_ = combat::Combat(cfg.combat);
    if (!udp_.open(cfg.port, err)) return false;
    std::string tcpErr;
    if (tcp_.open(udp_.localPort(), &tcpErr)) {
        http_ = std::thread([this] { httpLoop(); });
    } else {
        log("aviso: " + tcpErr + " — o launcher não vai conseguir ver o status deste servidor");
    }
    startedAt_ = nowMs();
    nextTick_ = startedAt_;
    {
        std::lock_guard lk(m_);
        res_ = std::make_unique<ResourceManager>(*this, cfg.resourcesDir, [this](const std::string& s) { log(s); });
        log(res_->refresh());
        res_->tick(startedAt_);
        for (auto& name : cfg.resources) {
            std::string e;
            if (!res_->ensure(name, &e)) log("erro: " + e);
        }
    }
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
    if (res_) res_->tick(now);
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
    if (res_) res_->stopAll();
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
            p.flags &= 0x0FFF; // os 4 bits altos são do servidor (tipo de entidade)
            if (c->hasState && !(p.flags & kTeleportFlag) && now >= c->teleportGraceUntil) {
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
            uint16_t src = c->id;
            std::string author = c->name;
            if (text[0] == '/') { // comando de script (RegisterCommand)
                log(author + " usou " + text);
                bool found = false;
                std::string denied;
                res_->runCommand(src, text, &found, &denied);
                if (!found) sendChatTo(src, "Comando desconhecido: " + text.substr(0, text.find(' ')));
                else if (!denied.empty()) sendChatTo(src, denied);
            } else if (res_->trigger("chatMessage", json::array({src, author, text}), src)) {
                log(author + " (bloqueado por script): " + text);
            } else if (clients_.count(src)) {
                log(author + ": " + text);
                broadcastChat(src, text);
            }
            if (!clients_.count(src)) return; // o script pode ter derrubado o jogador
            break;
        }
        case Msg::Event: {
            uint16_t rid = b.u16();
            std::string name = b.str8(), args = b.str16();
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
            if (now - c->eventWindow >= 1000) c->eventWindow = now, c->eventsThisSecond = 0;
            if (++c->eventsThisSecond > 60) break; // flood
            json a = json::parse(args, nullptr, false);
            if (a.is_discarded()) break;
            if (!a.is_array()) a = json::array({a});
            uint16_t src = c->id;
            if (!res_->triggerNet(name, a, src)) {
                log("evento \"" + name + "\" de " + c->name + " ignorado (nenhum recurso fez RegisterNetEvent)");
                break;
            }
            if (!clients_.count(src)) return; // o handler pode ter derrubado o jogador
            break;
        }
        case Msg::Voice: {
            uint16_t seq = b.u16();
            uint8_t range = b.u8();
            if (!b.ok() || b.left() == 0 || b.left() > 600 || !cfg_.voiceEnabled || c->voiceMuted) break;
            if (now - c->voiceWindow >= 1000) c->voiceWindow = now, c->voiceThisSecond = 0;
            if (++c->voiceThisSecond > 60) break; // 50 pacotes/s é o normal (20 ms cada)
            c->lastVoiceAt = now;
            c->voiceRange = range;
            relayVoice(*c, seq, range, b.cursor(), (int)b.left());
            break;
        }
        case Msg::Loadout: {
            uint32_t weapon = b.u32();
            int16_t hp = (int16_t)b.u16(), ar = (int16_t)b.u16();
            if (!b.ok()) break;
            uint16_t src = c->id;
            if (combat_.reportLocal(src, weapon, hp, ar, now)) announceDeath(src, weapon);
            if (!clients_.count(src)) return;
            break;
        }
        case Msg::Shot: {
            uint16_t src = c->id;
            handleShot(*c, b, now);
            if (!clients_.count(src)) return; // derrubado por violações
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
    combat_.join(id, ref.joinedAt);
    sendWelcome(ref);
    log(ref.name + " entrou (id " + std::to_string(id) + ", " + from.str() + ", cliente " + version + ") · " +
        std::to_string(clients_.size()) + "/" + std::to_string(cfg_.maxPlayers));
    broadcastChat(kServerId, ref.name + " entrou no servidor");
    SpawnPoint sp;
    if (res_->randomSpawn(sp)) teleportPlayer(id, sp.x, sp.y, sp.z, sp.heading);
    sendEventTo(id, "__lv:resources", json::array({res_->revision()}).dump());
    sendEventTo(id, "__lv:voice", json::array({{{"enabled", cfg_.voiceEnabled}, {"ranges", cfg_.voiceRanges}}}).dump());
    res_->trigger("playerJoining", json::array({id}), id);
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
    if (c.relOut.size() > 256) c.relOut.pop_front();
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
    if (res_) res_->trigger("playerDropped", json::array({reason}), id); // GetPlayerName ainda funciona aqui
    it = clients_.find(id);
    if (it == clients_.end()) return;
    clients_.erase(it);
    combat_.leave(id);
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
    combatTick(now);
    for (auto& [id, c] : clients_) sendSnapshot(c);
    for (auto& [id, c] : clients_) sendVitals(c, now);
    for (auto& [id, v] : combat_.all()) v.dirty = false;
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

    // interesse: quem está dentro do raio, do mais perto para o mais longe; jogadores antes das entidades do mundo
    struct Cand {
        float d2;
        uint16_t id;
        bool player;
    };
    std::vector<Cand> near;
    if (c.hasState) {
        float r2 = cfg_.cullRadius * cfg_.cullRadius;
        auto dist2 = [&](float x, float y, float z) {
            float dx = x - c.state.x, dy = y - c.state.y, dz = z - c.state.z;
            return dx * dx + dy * dy + dz * dz;
        };
        for (auto& [id, o] : clients_) {
            if (id == c.id || !o.hasState) continue;
            float d2 = dist2(o.state.x, o.state.y, o.state.z);
            if (d2 <= r2) near.push_back({d2, id, true});
        }
        size_t players = near.size();
        for (auto& [id, e] : world_) {
            float d2 = dist2(e.x, e.y, e.z);
            if (d2 <= r2) near.push_back({d2, id, false});
        }
        std::sort(near.begin(), near.begin() + players, [](auto& a, auto& b) { return a.d2 < b.d2; });
        std::sort(near.begin() + players, near.end(), [](auto& a, auto& b) { return a.d2 < b.d2; });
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
    std::set<uint16_t> inScope;
    for (auto& cand : near) {
        EntityState cur;
        if (cand.player) {
            const Client& o = clients_.at(cand.id);
            cur = EntityState::from(o.state, o.name);
            cur.flags = withKind(cur.flags, EntityKind::Player);
        } else {
            const WorldEntity& e = world_.at(cand.id);
            PlayerState ps;
            ps.x = e.x, ps.y = e.y, ps.z = e.z, ps.heading = e.yaw, ps.vx = e.pitch, ps.vy = e.roll;
            cur = EntityState::from(ps, e.model);
            cur.flags = withKind(0, e.kind);
        }
        auto bit = bv.find(cand.id);
        const EntityState* b = bit == bv.end() ? nullptr : &bit->second;
        inScope.insert(cand.id);
        if (w.size() + 48 + (b ? 0 : cur.name.size()) > budget) { // sem espaço: fica como estava no baseline (se existia)
            if (b) sent[cand.id] = *b;
            continue;
        }
        if (writeEntityDelta(w, cand.id, b, cur)) count++;
        sent[cand.id] = cur;
    }
    for (auto& [id, e] : bv) {
        if (inScope.count(id)) continue;
        if (w.size() + 3 > budget) { sent[id] = e; continue; } // remove no próximo
        writeEntityRemoved(w, id);
        count++;
    }
    w.patchU16(countAt, count);
    endMsg(w, at);

    // mensagens confiáveis pendentes (reenviadas a cada 250 ms até a confirmação)
    for (auto& rel : c.relOut) {
        if (now - rel.lastSend < 250) continue;
        if (w.size() + rel.msg.size() > kMaxPacket) {
            if (rel.msg.size() + 8 > kMaxPacket) { // evento grande: vai num pacote só dele
                Writer big(rel.msg.size() + 16);
                writeHeader(big, c.token);
                big.raw(rel.msg.data(), rel.msg.size());
                c.bytesOut += big.size();
                udp_.send(c.addr, big.data(), (int)big.size());
                rel.lastSend = now;
            }
            continue;
        }
        w.raw(rel.msg.data(), rel.msg.size());
        rel.lastSend = now;
    }
    Snap& slot = c.history[tick_ % c.history.size()];
    slot.tick = tick_;
    slot.view = std::move(sent);
    c.bytesOut += w.size();
    udp_.send(c.addr, w.data(), (int)w.size());
}

// ------------------------------------------------------------------ entidades, eventos e recursos

uint16_t Server::createEntity(const WorldEntity& e) {
    if (world_.size() >= 60000) return 0;
    for (int tries = 0; tries < 65536; tries++) {
        uint16_t id = nextEntity_++;
        if (nextEntity_ == 0 || nextEntity_ == 0xFFFF) nextEntity_ = kFirstWorldEntity;
        if (id < kFirstWorldEntity || id == 0xFFFF || world_.count(id)) continue;
        world_[id] = e;
        return id;
    }
    return 0;
}

bool Server::deleteEntity(uint16_t id) { return world_.erase(id) > 0; }

void Server::sendEventTo(uint16_t player, const std::string& name, const std::string& argsJson) {
    for (auto& [id, c] : clients_)
        if (player == 0xFFFF || id == player)
            queueReliable(c, Msg::Event, [&](Writer& w) {
                w.str8(name.substr(0, 255));
                w.str16(argsJson);
            });
}

void Server::sendChatTo(uint16_t player, const std::string& text) {
    auto it = clients_.find(player);
    if (it == clients_.end()) return;
    queueReliable(it->second, Msg::Chat, [&](Writer& w) {
        w.u16(kServerId);
        w.str16(text.substr(0, 400));
    });
}

void Server::teleportPlayer(uint16_t id, float x, float y, float z, float heading) {
    auto it = clients_.find(id);
    if (it == clients_.end()) return;
    Client& c = it->second;
    c.state.x = x, c.state.y = y, c.state.z = z, c.state.heading = heading;
    c.hasState = true;
    c.lastStateAt = nowMs();
    c.teleportGraceUntil = c.lastStateAt + 3000; // o cliente ainda manda posições antigas até processar o teleporte
    sendEventTo(id, "__lv:teleport", json::array({x, y, z, heading}).dump());
}

void Server::relayVoice(Client& from, uint16_t seq, uint8_t range, const uint8_t* data, int n) {
    float maxR = 0;
    for (float r : cfg_.voiceRanges) maxR = std::max(maxR, r);
    float r = std::min((float)range, maxR); // o cliente não consegue falar mais longe que o maior alcance do servidor
    if (r <= 0 || !from.hasState) return;
    float r2 = r * r;
    for (auto& [id, to] : clients_) {
        if (id == from.id || !to.hasState) continue;
        float dx = to.state.x - from.state.x, dy = to.state.y - from.state.y, dz = to.state.z - from.state.z;
        if (dx * dx + dy * dy + dz * dz > r2) continue; // só quem está perto ouve (e só para quem está perto o servidor gasta banda)
        Writer w(n + 32);
        writeHeader(w, to.token);
        size_t at = beginMsg(w, Msg::Voice);
        w.u16(from.id);
        w.u16(seq);
        w.u8((uint8_t)std::lround(r));
        w.raw(data, n);
        endMsg(w, at);
        to.bytesOut += w.size();
        udp_.send(to.addr, w.data(), (int)w.size());
        voiceRelayed_++;
    }
}

bool Server::setVoiceMuted(uint16_t id, bool muted) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end()) return false;
    it->second.voiceMuted = muted;
    return true;
}

bool Server::isTalking(uint16_t id) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    return it != clients_.end() && !it->second.voiceMuted && nowMs() - it->second.lastVoiceAt < 300;
}

// ------------------------------------------------------------------ combate

void Server::handleShot(Client& c, Reader& b, int64_t now) {
    combat::Shot s;
    s.seq = b.u16();
    s.weapon = b.u32();
    s.origin = {b.f32(), b.f32(), b.f32()};
    s.dir = {b.f32(), b.f32(), b.f32()};
    s.target = b.u16();
    uint8_t zone = b.u8();
    if (!b.ok() || !c.hasState) return;
    s.zone = zone == 1 ? combat::Zone::Head : zone == 2 ? combat::Zone::Limb : combat::Zone::Body;
    combat::Vec3 me{c.state.x, c.state.y, c.state.z};
    combat::Vec3 tp;
    const combat::Vec3* tpp = nullptr;
    float lagS = std::clamp(c.rtt, 0, 500) / 1000.f + 0.1f; // atraso: o cliente viu o alvo ~rtt + interpolação atrás
    float extra = std::min(4.f, std::sqrt(c.state.vx * c.state.vx + c.state.vy * c.state.vy + c.state.vz * c.state.vz) * lagS);
    auto t = clients_.find(s.target);
    if (s.target != combat::kNoTarget && t != clients_.end() && t->second.hasState) {
        auto& ts = t->second.state;
        tp = {ts.x, ts.y, ts.z};
        tpp = &tp;
        extra += std::min(6.f, std::sqrt(ts.vx * ts.vx + ts.vy * ts.vy + ts.vz * ts.vz) * lagS);
    }
    auto r = combat_.shoot(c.id, s, me, tpp, now, extra);
    using combat::Verdict;
    if (combat::isViolation(r.verdict)) {
        log("tiro recusado de " + c.name + ": " + combat::verdictName(r.verdict));
        auto* v = combat_.get(c.id);
        if (v && v->violations > 30) removeClient(c.id, "Tiros inválidos (" + std::string(combat::verdictName(r.verdict)) + ")", true);
        return;
    }
    if (r.verdict != Verdict::Hit && r.verdict != Verdict::Kill) return;
    auto* tv = combat_.get(s.target);
    json args = json::array({s.target, c.id, s.weapon, r.damage, tv ? tv->health : 0, tv ? tv->armor : 0, zone});
    for (uint16_t to : {s.target, c.id}) sendEventTo(to, "__lv:damage", args.dump());
    if (res_) res_->trigger("lv:playerDamaged", args, c.id);
    if (r.verdict == Verdict::Kill) announceDeath(s.target, s.weapon);
}

void Server::announceDeath(uint16_t victim, uint32_t weapon) {
    auto* v = combat_.get(victim);
    if (!v) return;
    json args = json::array({victim, v->killer, weapon, combat_.settings().respawnMs});
    sendEventTo(0xFFFF, "__lv:death", args.dump());
    auto vn = clients_.count(victim) ? clients_[victim].name : std::string("?");
    if (v->killer != combat::kNoTarget && clients_.count(v->killer)) log(clients_[v->killer].name + " matou " + vn);
    else log(vn + " morreu");
    if (res_) res_->trigger("lv:playerDied", args, victim);
}

void Server::combatTick(int64_t now) {
    std::vector<uint16_t> due;
    combat_.forDueRespawns(now, [&](uint16_t id) { due.push_back(id); });
    for (uint16_t id : due) {
        auto it = clients_.find(id);
        if (it == clients_.end()) { combat_.leave(id); continue; }
        Client& c = it->second;
        SpawnPoint sp{c.state.x, c.state.y, c.state.z, c.state.heading}; // sem spawnpoint: renasce onde morreu
        if (res_) res_->randomSpawn(sp);
        combat_.respawn(id, now);
        teleportPlayer(id, sp.x, sp.y, sp.z, sp.heading);
        auto* v = combat_.get(id);
        sendEventTo(id, "__lv:respawn", json::array({sp.x, sp.y, sp.z, sp.heading, v->health, v->armor}).dump());
        if (res_) res_->trigger("lv:playerRespawned", json::array({id}), id);
    }
}

void Server::sendVitals(Client& c, int64_t now) {
    bool full = now - c.vitalsSentAt >= 1000;
    float r2 = cfg_.cullRadius * cfg_.cullRadius;
    struct E { uint16_t id; const combat::Vitals* v; };
    std::vector<E> out;
    for (auto& [id, v] : combat_.all()) {
        if (!full && !v.dirty) continue;
        if (id != c.id) {
            auto o = clients_.find(id);
            if (o == clients_.end() || !o->second.hasState || !c.hasState) continue;
            float dx = o->second.state.x - c.state.x, dy = o->second.state.y - c.state.y, dz = o->second.state.z - c.state.z;
            if (dx * dx + dy * dy + dz * dz > r2) continue;
        }
        out.push_back({id, &v});
    }
    if (out.empty()) return;
    if (full) c.vitalsSentAt = now;
    const size_t per = 2 + 2 + 2 + 4 + 1;
    for (size_t i = 0; i < out.size();) {
        size_t n = std::min<size_t>({out.size() - i, 255, (kMaxPacket - 32) / per});
        Writer w(kMaxPacket);
        writeHeader(w, c.token);
        size_t at = beginMsg(w, Msg::Vitals);
        w.u8((uint8_t)n);
        for (size_t k = 0; k < n; k++, i++) {
            auto& e = out[i];
            w.u16(e.id);
            w.u16((uint16_t)std::clamp(e.v->health, 0, 65535));
            w.u16((uint16_t)std::clamp(e.v->armor, 0, 65535));
            w.u32(e.v->weapon);
            w.u8((uint8_t)((e.v->dead ? kVitalsDead : 0) | (now < e.v->protectedUntil ? kVitalsProtected : 0)));
        }
        endMsg(w, at);
        udp_.send(c.addr, w.data(), (int)w.size());
        c.bytesOut += w.size();
    }
}

void Server::damagePlayer(uint16_t victim, uint16_t attacker, float amount) {
    std::lock_guard lk(m_);
    combat::ShotResult r;
    auto* v0 = combat_.get(victim);
    uint32_t weapon = v0 ? v0->weapon : 0;
    if (auto* a = combat_.get(attacker)) weapon = a->weapon;
    bool killed = combat_.applyDamage(victim, attacker, amount, nowMs(), &r);
    if (!r.damage) return;
    auto* v = combat_.get(victim);
    json args = json::array({victim, attacker, weapon, r.damage, v->health, v->armor, 0});
    sendEventTo(victim, "__lv:damage", args.dump());
    if (attacker != victim && clients_.count(attacker)) sendEventTo(attacker, "__lv:damage", args.dump());
    if (res_) res_->trigger("lv:playerDamaged", args, attacker);
    if (killed) announceDeath(victim, weapon);
}

void Server::killPlayer(uint16_t victim) {
    std::lock_guard lk(m_);
    auto* v = combat_.get(victim);
    if (!v || v->dead) return;
    uint32_t weapon = v->weapon;
    combat_.kill(victim, combat::kNoTarget, nowMs());
    announceDeath(victim, weapon);
}

std::string Server::resourcesJson() { return res_ ? res_->resourcesJson() : "{\"revision\":0,\"resources\":[]}"; }

std::string Server::console(const std::string& line) {
    std::lock_guard lk(m_);
    std::string cmd = line.substr(0, line.find(' '));
    std::string arg = line.find(' ') == std::string::npos ? "" : line.substr(line.find(' ') + 1);
    while (!arg.empty() && arg.back() == ' ') arg.pop_back();
    std::string err;
    if (cmd == "ensure" || cmd == "start" || cmd == "stop" || cmd == "restart") {
        if (arg.empty()) return "uso: " + cmd + " <recurso>";
        bool ok = cmd == "ensure" ? res_->ensure(arg, &err) : cmd == "start" ? res_->start(arg, &err) : cmd == "stop" ? res_->stop(arg, &err) : res_->restart(arg, &err);
        return ok ? cmd + " " + arg + ": ok" : "erro: " + err;
    }
    if (cmd == "refresh") return res_->refresh();
    if (cmd == "resources") return "recursos em " + cfg_.resourcesDir + ":\n" + res_->list();
    if (cmd == "entities") {
        int n[4] = {0, 0, 0, 0};
        for (auto& [id, e] : world_) n[(int)e.kind & 3]++;
        return std::to_string(world_.size()) + " entidades: " + std::to_string(n[1]) + " veículos, " + std::to_string(n[2]) + " props, " + std::to_string(n[3]) + " peds";
    }
    bool found = false;
    std::string denied;
    res_->runCommand(0, line, &found, &denied);
    if (found) return "";
    return "comando desconhecido: " + cmd;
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
           ",\"tickRate\":" + std::to_string(cfg_.tickRate) + ",\"resources\":" + std::to_string(res_ ? res_->revision() : 0) + "}";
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
        if (httpThreads_ >= 32) { // muitos downloads ao mesmo tempo
            tcpSendAll(c, "HTTP/1.0 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            tcpClose(c);
            continue;
        }
        httpThreads_++;
        std::thread([this, c] {
            serveHttp(c);
            httpThreads_--;
        }).detach();
    }
}

static std::string urlDecode(const std::string& s) {
    std::string o;
    for (size_t i = 0; i < s.size(); i++) {
        if (s[i] == '%' && i + 2 < s.size() && isxdigit((unsigned char)s[i + 1]) && isxdigit((unsigned char)s[i + 2])) {
            o += (char)std::stoi(s.substr(i + 1, 2), nullptr, 16);
            i += 2;
        } else o += s[i];
    }
    return o;
}

void Server::serveHttp(intptr_t c) {
    std::string line = tcpReadRequestLine(c, 4000);
    std::string path;
    if (line.rfind("GET ", 0) == 0) path = line.substr(4, line.find(' ', 4) - 4);
    std::string body, status = "200 OK", type = "application/json; charset=utf-8";
    if (path == "/info.json") body = infoJson();
    else if (path == "/players.json") body = playersJson();
    else if (path == "/resources.json") body = resourcesJson();
    else if (path.rfind("/files/", 0) == 0) {
        // /files/<recurso>/<caminho> — só arquivos que o recurso publicou (client_script, shared_script, files, stream/)
        std::string rest = urlDecode(path.substr(7));
        size_t slash = rest.find('/');
        std::string abs;
        if (slash != std::string::npos && res_ && res_->fileFor(rest.substr(0, slash), rest.substr(slash + 1), abs)) {
            std::ifstream in(std::filesystem::u8path(abs), std::ios::binary);
            std::stringstream ss;
            ss << in.rdbuf();
            body = ss.str();
            type = "application/octet-stream";
        } else {
            status = "404 Not Found";
            body = "{\"error\":\"arquivo não publicado\"}";
        }
    } else {
        status = "404 Not Found";
        body = "{\"error\":\"not found\"}";
    }
    if (!line.empty())
        tcpSendAll(c, "HTTP/1.0 " + status + "\r\nContent-Type: " + type + "\r\nAccess-Control-Allow-Origin: *\r\n"
                      "Cache-Control: no-cache\r\nContent-Length: " + std::to_string(body.size()) + "\r\nConnection: close\r\n\r\n" + body);
    tcpClose(c);
}

} // namespace lvserver
