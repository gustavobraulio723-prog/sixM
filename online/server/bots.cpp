// Bots do servidor (ver bots.h e /pesquisa/bots-api.md): criados pelos recursos, vivem no clients_ com bot = true.
// Nada é enviado a eles (queueReliable/sendSnapshot/sendVitals pulam), o servidor escreve o estado deles a cada tick,
// e eles entram nos snapshots dos outros como jogadores normais — o combate (tiro, dano, morte) é o mesmo.
#include "bots.h"

#include "resources.h"
#include "server.h"

#include "lauxlib.h"
#include "lua.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>

namespace lvserver {

using json = nlohmann::json;
using lvnet::nowMs;
static_assert(bots::kFirstId + bots::kMaxBots == kFirstWorldEntity, "ids dos bots = topo da faixa de jogadores");

size_t Server::humanCount() {
    std::lock_guard lk(m_);
    size_t n = 0;
    for (auto& [id, c] : clients_) n += c.bot ? 0 : 1;
    return n;
}

static void applyBotVitals(combat::Combat& cb, uint16_t id, const bots::Brain& b, int64_t now) {
    auto* v = cb.get(id);
    if (!v) return;
    if (b.health > 0) v->health = b.health;
    if (b.armor > 0) v->armor = std::min(b.armor, cb.settings().maxArmor);
    v->weapon = b.weapon;
    v->protectedUntil = now + std::max(0, b.protectMs);
    v->dirty = true;
}

uint16_t Server::botCreate(const std::string& name, float x, float y, float z, float heading, const std::string& owner,
                           const bots::Options& opt) {
    std::lock_guard lk(m_);
    if (!std::isfinite(x) || !std::isfinite(y) || !std::isfinite(z) || !std::isfinite(heading)) return 0;
    std::string clean = sanitizeName(name);
    if (clean.empty()) return 0;
    // do topo para baixo, girando (o id de um bot removido é o último a ser reaproveitado)
    uint16_t id = 0;
    for (unsigned k = 0; k < bots::kMaxBots; k++) {
        if (botNextId_ < bots::kFirstId || botNextId_ >= kFirstWorldEntity) botNextId_ = kFirstWorldEntity - 1;
        uint16_t cand = botNextId_--;
        if (!clients_.count(cand)) { id = cand; break; }
    }
    if (!id) return 0; // 256 bots já
    int64_t now = nowMs();
    Client c;
    c.bot = true;
    c.id = id;
    c.name = uniqueName(clean);
    c.lastRecv = c.joinedAt = c.lastStateAt = now;
    bots::Brain& b = c.brain;
    b.owner = owner;
    b.home = {x, y, z};
    b.homeHeading = heading;
    b.respawnMs = opt.respawnMs;
    b.health = opt.health;
    b.armor = opt.armor;
    b.protectMs = opt.protectMs;
    b.weapon = opt.weapon;
    b.pos = {x, y, z};
    b.heading = heading;
    c.state.x = x, c.state.y = y, c.state.z = z, c.state.heading = heading;
    c.hasState = true;
    c.posHist.push_back({now, {x, y, z}});
    auto& ref = clients_[id] = std::move(c);
    combat_.join(id, now);
    auth_.join(id, now);
    auth_.teleport(id, x, y, z, heading, now);
    applyBotVitals(combat_, id, ref.brain, now);
    if (opt.bucket > 0) setPlayerBucket(id, (uint32_t)opt.bucket);
    char b2[160];
    std::snprintf(b2, sizeof b2, " (bot id %u, %.1f %.1f %.1f) · recurso %s", id, x, y, z, owner.empty() ? "-" : owner.c_str());
    log("bot " + ref.name + " criado" + b2);
    return id;
}

bool Server::botRemove(uint16_t id, bool onlyMarked) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || !it->second.bot) return false;
    if (onlyMarked && !it->second.brain.removing) return false; // o id já é de outro bot (recurso reiniciou)
    removeClient(id, "bot removido", false);
    return true;
}

bool Server::botMarkRemoving(uint16_t id) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || !it->second.bot) return false;
    it->second.brain.removing = true;
    return true;
}

bool Server::isBot(uint16_t id) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    return it != clients_.end() && it->second.bot && !it->second.brain.removing;
}

std::vector<uint16_t> Server::botIds(const std::string& owner) {
    std::lock_guard lk(m_);
    std::vector<uint16_t> out;
    for (auto& [id, c] : clients_)
        if (c.bot && !c.brain.removing && (owner.empty() || c.brain.owner == owner)) out.push_back(id);
    return out;
}

const bots::Brain* Server::botBrain(uint16_t id) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    return it != clients_.end() && it->second.bot ? &it->second.brain : nullptr;
}

bool Server::botMove(uint16_t id, std::vector<bots::Point> path, float speed, bool loop) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || !it->second.bot) return false;
    for (auto& p : path)
        if (!std::isfinite(p.x) || !std::isfinite(p.y) || !std::isfinite(p.z)) return false;
    it->second.brain.setPath(std::move(path), speed, loop);
    return true;
}

bool Server::botStop(uint16_t id) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || !it->second.bot) return false;
    it->second.brain.stop();
    return true;
}

bool Server::botSetHome(uint16_t id, float x, float y, float z, float heading) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || !it->second.bot || !std::isfinite(x) || !std::isfinite(y) || !std::isfinite(z)) return false;
    it->second.brain.home = {x, y, z};
    it->second.brain.homeHeading = std::isfinite(heading) ? heading : 0.f;
    return true;
}

bool Server::botRespawn(uint16_t id, const float* at) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || !it->second.bot) return false;
    Client& c = it->second;
    bots::Brain& b = c.brain;
    int64_t now = nowMs();
    bots::Point p = at ? bots::Point{at[0], at[1], at[2]} : b.home;
    float h = at ? at[3] : b.homeHeading;
    if (!std::isfinite(p.x) || !std::isfinite(p.y) || !std::isfinite(p.z)) return false;
    if (!std::isfinite(h)) h = 0;
    combat_.respawn(id, now);
    applyBotVitals(combat_, id, b, now);
    b.pos = p;
    b.heading = h;
    b.restart();
    c.state.x = p.x, c.state.y = p.y, c.state.z = p.z, c.state.heading = h;
    c.state.vx = c.state.vy = c.state.vz = 0;
    c.posHist.clear();
    c.posHist.push_back({now, {p.x, p.y, p.z}});
    c.lastStateAt = now;
    auth_.teleport(id, p.x, p.y, p.z, h, now);
    if (res_) {
        res_->trigger("lv:playerRespawned", json::array({id}), id);
        res_->trigger("sixm:botRespawned", json::array({id, p.x, p.y, p.z, h}), id);
    }
    return true;
}

void Server::botsOwnerStopped(const std::string& resource) {
    std::lock_guard lk(m_);
    std::vector<uint16_t> owned;
    for (auto& [id, c] : clients_)
        if (c.bot && c.brain.owner == resource) owned.push_back(id);
    for (auto id : owned) removeClient(id, "recurso " + resource + " parou", false);
    if (!owned.empty()) log(std::to_string(owned.size()) + " bot(s) do recurso " + resource + " removidos");
}

std::string Server::botsStatus() {
    std::lock_guard lk(m_);
    std::string s;
    int n = 0;
    for (auto& [id, c] : clients_) {
        if (!c.bot) continue;
        n++;
        auto* v = combat_.get(id);
        char b[320];
        std::snprintf(b, sizeof b, "  #%-3u %-20s pos (%.1f, %.1f, %.1f) h %.0f · vida %d%s · %s · recurso %s\n", id, c.name.c_str(),
                      c.state.x, c.state.y, c.state.z, c.state.heading, v ? v->health : 0, v && v->dead ? " MORTO" : "",
                      c.brain.moving ? ("andando " + std::to_string(c.brain.path.size()) + " pontos").c_str() : "parado",
                      c.brain.owner.c_str());
        s += b;
    }
    return std::to_string(n) + " bot(s)\n" + s;
}

void Server::botsTick(int64_t now) {
    float dt = botsLastTick_ ? std::clamp((now - botsLastTick_) / 1000.f, 0.f, 0.5f) : 0.f;
    botsLastTick_ = now;
    for (auto& [id, c] : clients_) {
        if (!c.bot) continue;
        bots::Brain& b = c.brain;
        // alguém moveu o bot por fora (SetEntityCoords, SetEntityHeading, resgate): continua de lá
        if (std::fabs(c.state.x - b.pos.x) > 0.01f || std::fabs(c.state.y - b.pos.y) > 0.01f || std::fabs(c.state.z - b.pos.z) > 0.01f)
            b.pos = {c.state.x, c.state.y, c.state.z};
        if (std::fabs(c.state.heading - b.heading) > 0.01f) b.heading = c.state.heading;
        auto* v = combat_.get(id);
        b.step(dt, v && v->dead);
        c.state.x = b.pos.x, c.state.y = b.pos.y, c.state.z = b.pos.z;
        c.state.heading = b.heading;
        c.state.vx = b.vx, c.state.vy = b.vy, c.state.vz = b.vz;
        c.hasState = true;
        c.lastRecv = c.lastStateAt = now; // nunca dá "tempo esgotado"
        c.posHist.push_back({now, {b.pos.x, b.pos.y, b.pos.z}});
        while (!c.posHist.empty() && now - c.posHist.front().first > 1500) c.posHist.pop_front();
    }
}

void Server::botAfterDamage(const json& args) {
    // args = [vítima, atacante, arma, dano, vida, colete, zona]
    if (!res_ || !args.is_array() || args.size() < 6 || !args[0].is_number()) return;
    uint16_t victim = args[0].get<uint16_t>();
    auto it = clients_.find(victim);
    if (it == clients_.end() || !it->second.bot) return;
    res_->trigger("sixm:botDamaged", json::array({victim, args[1], args[3], args[4], args[5]}), args[1].get<int>());
}

void Server::botAfterDeath(uint16_t victim, uint32_t weapon) {
    auto it = clients_.find(victim);
    if (it == clients_.end() || !it->second.bot) return;
    auto* v = combat_.get(victim);
    if (!v) return;
    int ms = it->second.brain.respawnMs;
    if (ms == bots::kRespawnNever) v->respawnAt = std::numeric_limits<int64_t>::max();
    else if (ms >= 0) v->respawnAt = v->diedAt + ms;
    if (res_) res_->trigger("sixm:botDied", json::array({victim, v->killer, weapon}), victim);
}

// ------------------------------------------------------------------ natives Lua

static Server& SRV(lua_State* L) { return ((ResourceManager*)lvscript::Runtime::from(L)->host)->server(); }
static ResourceManager& RMB(lua_State* L) { return *(ResourceManager*)lvscript::Runtime::from(L)->host; }

static int botIdArg(lua_State* L, int i) {
    if (lua_type(L, i) == LUA_TSTRING) return std::atoi(lua_tostring(L, i));
    return (int)luaL_optinteger(L, i, 0);
}

// ponto: vector3 / {x=,y=,z=} / {x, y, z}
static bool pointAt(lua_State* L, int idx, bots::Point& p) {
    if (!lua_istable(L, idx)) return false;
    idx = lua_absindex(L, idx);
    lua_getfield(L, idx, "x");
    bool named = lua_isnumber(L, -1);
    lua_pop(L, 1);
    float v[3];
    for (int k = 0; k < 3; k++) {
        if (named) lua_getfield(L, idx, k == 0 ? "x" : k == 1 ? "y" : "z");
        else lua_rawgeti(L, idx, k + 1);
        if (!lua_isnumber(L, -1)) { lua_pop(L, 1); return false; }
        v[k] = (float)lua_tonumber(L, -1);
        lua_pop(L, 1);
    }
    p = {v[0], v[1], v[2]};
    return std::isfinite(p.x) && std::isfinite(p.y) && std::isfinite(p.z);
}

// x, y, z soltos ou um vector3; devolve o próximo índice
static int coordsAt(lua_State* L, int i, float& x, float& y, float& z) {
    bots::Point p;
    if (lua_istable(L, i) && pointAt(L, i, p)) {
        x = p.x, y = p.y, z = p.z;
        return i + 1;
    }
    x = (float)luaL_checknumber(L, i), y = (float)luaL_checknumber(L, i + 1), z = (float)luaL_checknumber(L, i + 2);
    return i + 3;
}

static int optIntField(lua_State* L, int t, const char* k, int def) {
    lua_getfield(L, t, k);
    int v = def;
    if (lua_isboolean(L, -1)) v = lua_toboolean(L, -1) ? def : bots::kRespawnNever; // respawn = false -> nunca
    else if (lua_isnumber(L, -1)) v = (int)lua_tointeger(L, -1);
    lua_pop(L, 1);
    return v;
}

void registerBotNatives(lvscript::Runtime& rt) {
    // SixmBotCreate(nome, x, y, z, heading[, opts]) ou (nome, vector3, heading[, opts]) -> id | nil
    rt.reg("SixmBotCreate", [](lua_State* L) -> int {
        std::string name = luaL_checkstring(L, 1);
        float x, y, z;
        int i = coordsAt(L, 2, x, y, z);
        float h = (float)luaL_optnumber(L, i, 0);
        bots::Options o;
        if (lua_istable(L, i + 1)) {
            int t = lua_absindex(L, i + 1);
            o.respawnMs = optIntField(L, t, "respawnMs", bots::kRespawnServer);
            o.health = optIntField(L, t, "health", 0);
            o.armor = optIntField(L, t, "armor", 0);
            o.protectMs = optIntField(L, t, "protectMs", 0);
            o.bucket = optIntField(L, t, "bucket", -1);
            o.weapon = (uint32_t)(long long)optIntField(L, t, "weapon", 0);
        }
        uint16_t id = SRV(L).botCreate(name, x, y, z, h, lvscript::Runtime::from(L)->resource(), o);
        if (!id) lua_pushnil(L);
        else lua_pushinteger(L, id);
        return 1;
    });
    // SixmBotMove(id, {pontos}, velocidade, loop) -> bool
    rt.reg("SixmBotMove", [](lua_State* L) -> int {
        int id = botIdArg(L, 1);
        luaL_checktype(L, 2, LUA_TTABLE);
        float speed = (float)luaL_optnumber(L, 3, 1.5);
        bool loop = lua_isnoneornil(L, 4) ? true : lua_toboolean(L, 4) != 0;
        std::vector<bots::Point> pts;
        lua_Integer n = luaL_len(L, 2);
        for (lua_Integer k = 1; k <= n && k <= 256; k++) {
            lua_rawgeti(L, 2, k);
            bots::Point p;
            bool ok = pointAt(L, -1, p);
            lua_pop(L, 1);
            if (!ok) return luaL_error(L, "SixmBotMove: ponto %d invalido (use vector3(x,y,z) ou {x,y,z})", (int)k);
            pts.push_back(p);
        }
        lua_pushboolean(L, SRV(L).botMove((uint16_t)id, std::move(pts), speed, loop));
        return 1;
    });
    rt.reg("SixmBotStop", [](lua_State* L) -> int {
        lua_pushboolean(L, SRV(L).botStop((uint16_t)botIdArg(L, 1)));
        return 1;
    });
    rt.reg("SixmBotSetHome", [](lua_State* L) -> int {
        int id = botIdArg(L, 1);
        float x, y, z;
        int i = coordsAt(L, 2, x, y, z);
        lua_pushboolean(L, SRV(L).botSetHome((uint16_t)id, x, y, z, (float)luaL_optnumber(L, i, 0)));
        return 1;
    });
    // SixmBotRespawn(id[, x, y, z, heading]) -> bool (fora do Lua: dispara lv:playerRespawned depois do handler)
    rt.reg("SixmBotRespawn", [](lua_State* L) -> int {
        int id = botIdArg(L, 1);
        Server& s = SRV(L);
        if (!s.isBot((uint16_t)id)) { lua_pushboolean(L, 0); return 1; }
        bool has = !lua_isnoneornil(L, 2);
        float at[4] = {0, 0, 0, 0};
        if (has) {
            int i = coordsAt(L, 2, at[0], at[1], at[2]);
            at[3] = (float)luaL_optnumber(L, i, 0);
        }
        auto& rm = RMB(L);
        rm.defer([&s, id, has, at] { s.botRespawn((uint16_t)id, has ? at : nullptr); });
        lua_pushboolean(L, 1);
        return 1;
    });
    // SixmBotRemove(id) -> bool (sai no próximo passo do servidor: seguro dentro de qualquer handler)
    rt.reg("SixmBotRemove", [](lua_State* L) -> int {
        int id = botIdArg(L, 1);
        Server& s = SRV(L);
        if (!s.isBot((uint16_t)id)) { lua_pushboolean(L, 0); return 1; }
        s.botMarkRemoving((uint16_t)id);
        RMB(L).defer([&s, id] { s.botRemove((uint16_t)id, true); });
        lua_pushboolean(L, 1);
        return 1;
    });
    rt.reg("SixmBotIsBot", [](lua_State* L) -> int {
        lua_pushboolean(L, SRV(L).isBot((uint16_t)botIdArg(L, 1)));
        return 1;
    });
    // SixmBotList() -> bots DESTE recurso; SixmBotList(true) -> de todos os recursos
    rt.reg("SixmBotList", [](lua_State* L) -> int {
        bool all = lua_toboolean(L, 1) != 0;
        auto ids = SRV(L).botIds(all ? std::string() : lvscript::Runtime::from(L)->resource());
        lua_createtable(L, (int)ids.size(), 0);
        for (size_t k = 0; k < ids.size(); k++) {
            lua_pushinteger(L, ids[k]);
            lua_rawseti(L, -2, (lua_Integer)k + 1);
        }
        return 1;
    });
}

} // namespace lvserver
