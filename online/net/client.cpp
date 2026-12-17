#include "client.h"

#include <algorithm>
#include <cmath>
#include <random>

namespace lvnet {

static float lerpAngle(float a, float b, float t) {
    float d = std::fmod(b - a + 540.f, 360.f) - 180.f;
    return wrapDeg(a + d * t);
}

bool Client::connect(const std::string& host, uint16_t port, const std::string& name, std::string* err) {
    disconnect();
    if (!Address::resolve(host, port, server_)) {
        if (err) *err = "Não foi possível encontrar o servidor " + host;
        status_ = Status::Disconnected;
        statusText_ = "Servidor não encontrado";
        return false;
    }
    if (!sock_.open(0, err)) return false;
    std::random_device rd;
    nonce_ = rd() | 1;
    wantedName_ = name;
    epoch_ = connectStart_ = nowMs();
    lastHello_ = 0;
    lastRecv_ = 0;
    status_ = Status::Connecting;
    statusText_ = "Conectando em " + server_.str() + "…";
    token_ = 0;
    myId_ = 0;
    lastTick_ = 0;
    for (auto& h : history_) h = Snap{};
    samples_.clear();
    delays_.clear();
    remotes_.clear();
    relOut_.clear();
    relSeen_.clear();
    stats_ = Stats{};
    statsAt_ = nowMs();
    bytesIn_ = bytesOut_ = 0;
    snaps_ = missed_ = 0;
    return true;
}

void Client::disconnect(const std::string& reason) {
    if (status_ == Status::Connected) {
        Writer w(64);
        writeHeader(w, token_);
        size_t at = beginMsg(w, Msg::Bye);
        w.str8(reason);
        endMsg(w, at);
        for (int i = 0; i < 3; i++) sendPacket(w);
    }
    sock_.close();
    if (status_ != Status::Idle) {
        status_ = Status::Disconnected;
        statusText_ = "Desconectado";
    }
}

void Client::fail(const std::string& reason, IGameAdapter* game) {
    sock_.close();
    status_ = Status::Disconnected;
    statusText_ = reason;
    for (auto& [id, r] : remotes_)
        if (game) {
            if (r.kind == EntityKind::Player) game->onPlayerLeft(id);
            else game->onEntityRemoved(id);
        }
    remotes_.clear();
    samples_.clear();
    delays_.clear();
    if (game) game->onDisconnected(reason);
}

void Client::sendPacket(Writer& w) {
    bytesOut_ += w.size() + 28; // + cabeçalhos IP/UDP
    sock_.send(server_, w.data(), (int)w.size());
}

std::string Client::nameOf(uint16_t id) const {
    if (id == 0xFFFF) return "Servidor";
    if (id == myId_) return myName_;
    auto it = remotes_.find(id);
    return it == remotes_.end() ? "#" + std::to_string(id) : it->second.name;
}

void Client::queueReliable(Msg type, const std::function<void(Writer&)>& body) {
    Writer w(512);
    size_t at = beginMsg(w, type);
    uint16_t rid = nextRid_++;
    if (!nextRid_) nextRid_ = 1;
    w.u16(rid);
    body(w);
    endMsg(w, at);
    relOut_.push_back({rid, w.bytes(), 0});
}

void Client::sendChat(const std::string& text) {
    if (status_ != Status::Connected || text.empty()) return;
    queueReliable(Msg::Chat, [&](Writer& w) {
        w.u16(myId_);
        std::string t = text;
        truncateUtf8(t, kMaxChatBytes);
        w.str16(t);
    });
}

bool Client::sendVoice(uint16_t seq, uint8_t rangeMeters, const uint8_t* opus, int size) {
    if (status_ != Status::Connected || size <= 0 || size > 1000) return false;
    Writer w(size + 32);
    writeHeader(w, token_);
    size_t at = beginMsg(w, Msg::Voice);
    w.u16(seq);
    w.u8(rangeMeters);
    w.raw(opus, size);
    endMsg(w, at);
    sendPacket(w);
    return true;
}

bool Client::sendAccount(AccountOp op, const std::string& json) {
    if (status_ != Status::Connected || json.size() > 4000) return false;
    queueReliable(Msg::Account, [&](Writer& w) {
        w.u8((uint8_t)op);
        w.str16(json);
    });
    return true;
}

bool Client::sendEvent(const std::string& name, const std::string& argsJson) {
    if (status_ != Status::Connected || name.empty() || name.size() > 255 || argsJson.size() > 4000) return false;
    queueReliable(Msg::Event, [&](Writer& w) {
        w.str8(name);
        w.str16(argsJson);
    });
    return true;
}

void Client::sendLoadout(uint32_t weapon, int health, int armor) {
    if (status_ != Status::Connected) return;
    Writer w(32);
    writeHeader(w, token_);
    size_t at = beginMsg(w, Msg::Loadout);
    w.u32(weapon);
    w.u16((uint16_t)(int16_t)std::clamp(health, -1, 32767));
    w.u16((uint16_t)(int16_t)std::clamp(armor, -1, 32767));
    endMsg(w, at);
    sendPacket(w);
}

uint16_t Client::sendShot(uint32_t weapon, const float o[3], const float d[3], uint16_t target, uint8_t zone) {
    if (status_ != Status::Connected) return 0;
    uint16_t seq = ++shotSeq_;
    Writer w(64);
    writeHeader(w, token_);
    size_t at = beginMsg(w, Msg::Shot);
    w.u16(seq);
    w.u32(weapon);
    for (int i = 0; i < 3; i++) w.f32(o[i]);
    for (int i = 0; i < 3; i++) w.f32(d[i]);
    w.u16(target);
    w.u8(zone);
    endMsg(w, at);
    sendPacket(w);
    return seq;
}

void Client::update(IGameAdapter* game) {
    if (status_ != Status::Connecting && status_ != Status::Connected) return;
    int64_t now = nowMs();
    receive(game);
    if (status_ != Status::Connecting && status_ != Status::Connected) return;

    if (status_ == Status::Connecting) {
        if (now - connectStart_ > 10000) return fail("O servidor não respondeu (verifique IP, porta e firewall UDP)", game);
        if (now - lastHello_ > 500) {
            Writer w(64);
            writeHeader(w, 0);
            size_t at = beginMsg(w, Msg::Hello);
            w.u32(nonce_);
            w.str8(wantedName_);
            w.str8(kVersion);
            // campos opcionais em ordem: licença, senha (servidores antigos ignoram). Senha sem licença manda licença vazia.
            if (!license.empty() || !password.empty()) w.str8(license);
            if (!password.empty()) w.str8(password.substr(0, 255));
            endMsg(w, at);
            sendPacket(w);
            lastHello_ = now;
        }
        return;
    }

    if (now - lastRecv_ > 10000) return fail("Conexão perdida com o servidor", game);

    // estado local + confirmação do último snapshot + mensagens confiáveis pendentes
    if (now - lastState_ >= 1000 / stateHz) {
        Writer w(256);
        writeHeader(w, token_);
        PlayerState me;
        if (game && game->getLocalPlayer(me)) {
            size_t at = beginMsg(w, Msg::State);
            w.u32(clientTime());
            w.u32(lastTick_);
            w.u16((uint16_t)std::min<float>(rtt_, 65535));
            writePlayerState(w, me);
            endMsg(w, at);
        }
        for (auto& rel : relOut_) {
            if (now - rel.lastSend < 250) continue;
            if (w.size() + rel.msg.size() > kMaxPacket) {
                if (rel.msg.size() + 8 > kMaxPacket) { // evento grande: vai num pacote só dele
                    Writer big(rel.msg.size() + 16);
                    writeHeader(big, token_);
                    big.raw(rel.msg.data(), rel.msg.size());
                    sendPacket(big);
                    rel.lastSend = now;
                }
                continue;
            }
            w.raw(rel.msg.data(), rel.msg.size());
            rel.lastSend = now;
        }
        if (w.size() > 8) sendPacket(w);
        lastState_ = now;
    }

    // interpolação: desenha os outros ~interpDelayMs atrás do tempo estimado do servidor
    int64_t tickMs = 1000 / std::max(tickRate_, 1);
    int64_t serverNow = (int64_t)lastTick_ * tickMs + std::min<int64_t>(now - lastTickAt_, 250);
    float frameMs = lastFrame_ ? (float)std::clamp<int64_t>(now - lastFrame_, 0, 250) : 0.f;
    lastFrame_ = now;
    for (auto& [id, buf] : samples_) {
        if (buf.empty()) continue;
        // atraso por jogador: o intervalo entre as duas últimas amostras + 1 tick, para o tempo desenhado cair
        // entre duas amostras (interpolação pura) em qualquer taxa de envio. Muda aos poucos (20% do tempo do
        // quadro) para o jogador não dar um salto quando a taxa muda.
        float want = (float)interpDelayMs;
        if (buf.size() >= 2) want = std::max(want, (float)(buf.back().t - buf[buf.size() - 2].t + tickMs));
        auto dit = delays_.find(id);
        if (dit == delays_.end()) dit = delays_.emplace(id, want).first;
        float step = frameMs * 0.2f;
        dit->second += std::clamp(want - dit->second, -step, step);
        int64_t renderT = serverNow - (int64_t)dit->second;
        PlayerState out = buf.back().s;
        if (renderT <= buf.front().t) {
            out = buf.front().s;
        } else if (renderT >= buf.back().t) {
            auto rk = remotes_.find(id);
            if (rk != remotes_.end() && rk->second.kind != EntityKind::Player) { // props/veículos: sem extrapolar (vx/vy são rotação)
                if (game) { rk->second.state = out; game->onEntityUpdate(id, out); }
                continue;
            }
            float dt = std::min<int64_t>(renderT - buf.back().t, 250) / 1000.f; // extrapola até 250 ms
            out.x += out.vx * dt;
            out.y += out.vy * dt;
            out.z += out.vz * dt;
        } else {
            for (size_t i = 1; i < buf.size(); i++) {
                if (buf[i].t < renderT) continue;
                const Sample &a = buf[i - 1], &b = buf[i];
                float t = (float)(renderT - a.t) / std::max<int64_t>(b.t - a.t, 1);
                out = b.s;
                out.x = a.s.x + (b.s.x - a.s.x) * t;
                out.y = a.s.y + (b.s.y - a.s.y) * t;
                out.z = a.s.z + (b.s.z - a.s.z) * t;
                out.heading = lerpAngle(a.s.heading, b.s.heading, t);
                break;
            }
        }
        auto it = remotes_.find(id);
        if (it != remotes_.end()) {
            it->second.state = out;
            if (game) {
                if (it->second.kind == EntityKind::Player) game->onPlayerUpdate(id, out);
                else game->onEntityUpdate(id, out);
            }
        }
    }

    // estatísticas (janela de 1 s)
    if (now - statsAt_ >= 1000) {
        float secs = (now - statsAt_) / 1000.f;
        stats_.inKbps = bytesIn_ * 8 / 1000.f / secs;
        stats_.outKbps = bytesOut_ * 8 / 1000.f / secs;
        stats_.snapshotsPerSec = (int)std::lround(snaps_ / secs);
        stats_.lossPct = snaps_ + missed_ > 0 ? 100.f * missed_ / (snaps_ + missed_) : 0;
        bytesIn_ = bytesOut_ = 0;
        snaps_ = missed_ = 0;
        statsAt_ = now;
    }
    stats_.rttMs = (int)std::lround(rtt_);
    stats_.entities = (int)remotes_.size();
}

void Client::receive(IGameAdapter* game) {
    uint8_t buf[2048];
    Address from;
    int n;
    while ((n = sock_.recv(buf, sizeof buf, from)) >= 0) {
        if (!(from == server_)) continue;
        bytesIn_ += n + 28;
        handle(buf, n, game);
        if (status_ == Status::Disconnected) return;
    }
}

void Client::handle(const uint8_t* data, int n, IGameAdapter* game) {
    Reader r(data, n);
    uint32_t token;
    if (!readHeader(r, token)) return;
    if (token != 0 && token != token_) return;
    while (r.left() >= 3) {
        Msg type = (Msg)r.u8();
        Reader b = r.sub(r.u16());
        if (!r.ok()) return;
        switch (type) {
        case Msg::Welcome: {
            uint32_t nonce = b.u32();
            uint16_t id = b.u16();
            uint32_t tok = b.u32();
            int tickRate = b.u8();
            float cull = b.f32();
            int maxPlayers = b.u16();
            std::string myName = b.str8(), sname = b.str8(), motd = b.str16();
            if (!b.ok() || nonce != nonce_ || status_ != Status::Connecting) break;
            myId_ = id;
            token_ = tok;
            tickRate_ = std::max(tickRate, 1);
            cullRadius_ = cull;
            maxPlayers_ = maxPlayers;
            myName_ = myName;
            serverName_ = sname;
            motd_ = motd;
            status_ = Status::Connected;
            statusText_ = "Conectado a " + sname;
            lastRecv_ = nowMs();
            lastTickAt_ = lastRecv_;
            break;
        }
        case Msg::Connecting: { // deferrals.update do servidor
            uint32_t nonce = b.u32();
            std::string text = b.str16();
            if (b.ok() && nonce == nonce_ && status_ == Status::Connecting) connectText_ = text;
            break;
        }
        case Msg::Reject: {
            uint32_t nonce = b.u32();
            std::string why = b.str8();
            if (b.ok() && nonce == nonce_) return fail("Recusado: " + why, game);
            break;
        }
        case Msg::Voice: {
            uint16_t speaker = b.u16(), seq = b.u16();
            uint8_t range = b.u8();
            if (b.ok() && status_ == Status::Connected && game && b.left() > 0) game->onVoice(speaker, seq, range, b.cursor(), (int)b.left());
            break;
        }
        case Msg::Snapshot:
            if (status_ == Status::Connected) {
                lastRecv_ = nowMs();
                onSnapshot(b, game);
            }
            break;
        case Msg::Chat: {
            uint16_t rid = b.u16(), from = b.u16();
            std::string text = b.str16();
            if (!b.ok()) break;
            Writer w(32);
            writeHeader(w, token_);
            size_t at = beginMsg(w, Msg::RelAck);
            w.u16(rid);
            endMsg(w, at);
            sendPacket(w);
            if (std::find(relSeen_.begin(), relSeen_.end(), rid) != relSeen_.end()) break;
            relSeen_.push_back(rid);
            if (relSeen_.size() > 64) relSeen_.pop_front();
            if (game) game->onChat(from, nameOf(from), text);
            break;
        }
        case Msg::Event: {
            uint16_t rid = b.u16();
            std::string name = b.str8(), args = b.str16();
            if (!b.ok()) break;
            Writer w(32);
            writeHeader(w, token_);
            size_t at = beginMsg(w, Msg::RelAck);
            w.u16(rid);
            endMsg(w, at);
            sendPacket(w);
            if (std::find(relSeen_.begin(), relSeen_.end(), rid) != relSeen_.end()) break;
            relSeen_.push_back(rid);
            if (relSeen_.size() > 64) relSeen_.pop_front();
            if (game) game->onServerEvent(name, args);
            break;
        }
        case Msg::Account: {
            uint16_t rid = b.u16();
            uint8_t op = b.u8();
            std::string body = b.str16();
            if (!b.ok()) break;
            Writer w(32);
            writeHeader(w, token_);
            size_t at = beginMsg(w, Msg::RelAck);
            w.u16(rid);
            endMsg(w, at);
            sendPacket(w);
            if (std::find(relSeen_.begin(), relSeen_.end(), rid) != relSeen_.end()) break;
            relSeen_.push_back(rid);
            if (relSeen_.size() > 64) relSeen_.pop_front();
            if (game) game->onAccount((AccountOp)op, body);
            break;
        }
        case Msg::Vitals: {
            if (status_ != Status::Connected) break;
            int n = b.u8();
            for (int i = 0; i < n; i++) {
                uint16_t id = b.u16();
                RemoteVitals v;
                v.health = b.u16();
                v.armor = b.u16();
                v.weapon = b.u32();
                v.flags = b.u8();
                if (!b.ok()) break;
                vitals_[id] = v;
                if (game) game->onVitals(id, v.health, v.armor, v.weapon, v.flags);
            }
            break;
        }
        case Msg::RelAck: {
            uint16_t rid = b.u16();
            relOut_.erase(std::remove_if(relOut_.begin(), relOut_.end(), [&](const RelOut& o) { return o.rid == rid; }), relOut_.end());
            break;
        }
        case Msg::Bye: {
            std::string why = b.str8();
            return fail(why.empty() ? "Desconectado pelo servidor" : "Desconectado: " + why, game);
        }
        default: break;
        }
    }
}

void Client::onSnapshot(Reader& r, IGameAdapter* game) {
    uint32_t tick = r.u32(), baseTick = r.u32(), echo = r.u32();
    uint16_t hold = r.u16(), online = r.u16(), count = r.u16();
    if (!r.ok() || tick <= lastTick_) return; // atrasado ou repetido
    View view;
    if (baseTick) {
        const Snap& s = history_[baseTick % history_.size()];
        if (s.tick != baseTick) return; // não temos a base: espera o servidor reenviar a partir do último ack
        view = s.view;
    }
    for (uint16_t i = 0; i < count; i++)
        if (!readEntityDelta(r, view)) return;
    if (lastTick_ && tick > lastTick_ + 1) missed_ += (int)(tick - lastTick_ - 1);
    snaps_++;
    lastTick_ = tick;
    int64_t now = nowMs();
    lastTickAt_ = now;
    history_[tick % history_.size()] = {tick, view};
    stats_.online = online;
    if (echo) {
        float sample = (float)((int64_t)clientTime() - (int64_t)echo - hold);
        if (sample >= 0 && sample < 10000) rtt_ = rtt_ == 0 ? sample : rtt_ * 0.85f + sample * 0.15f;
    }

    int64_t t = (int64_t)tick * (1000 / std::max(tickRate_, 1));
    for (auto it = remotes_.begin(); it != remotes_.end();) {
        if (!view.count(it->first)) {
            if (game) {
                if (it->second.kind == EntityKind::Player) game->onPlayerLeft(it->first);
                else game->onEntityRemoved(it->first);
            }
            samples_.erase(it->first);
            delays_.erase(it->first);
            it = remotes_.erase(it);
        } else ++it;
    }
    for (auto& [id, e] : view) {
        PlayerState ps = e.toPlayer();
        auto& buf = samples_[id];
        // Taxa adaptativa do servidor: jogador em movimento que veio igualzinho ao da última amostra não foi
        // atualizado neste snapshot; não vira amostra (senão andaria em degraus). Parado de verdade tem velocidade 0.
        bool held = !buf.empty() && kindOf(e.flags) == EntityKind::Player && (e.vx || e.vy || e.vz) &&
                    buf.back().s.x == ps.x && buf.back().s.y == ps.y && buf.back().s.z == ps.z &&
                    t - buf.back().t < 9 * (1000 / std::max(tickRate_, 1));
        if (!held && (buf.empty() || buf.back().t < t)) buf.push_back({t, ps});
        while (buf.size() > 32) buf.pop_front();
        auto it = remotes_.find(id);
        EntityKind kind = kindOf(e.flags);
        if (it == remotes_.end()) {
            remotes_[id] = {kind, e.name, ps, now};
            if (game) {
                if (kind == EntityKind::Player) game->onPlayerJoined(id, e.name, ps);
                else game->onEntityCreated(id, kind, e.name, ps);
            }
        } else {
            it->second.name = e.name;
            it->second.lastSeen = now;
        }
    }
}

} // namespace lvnet
