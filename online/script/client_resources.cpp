#include "client_resources.h"

#include "../net/sha256.h"

#include "lauxlib.h"
#include "lua.h"

#include <algorithm>
#include <cctype>
#include <cstdio>
#include <cstring>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace fs = std::filesystem;

namespace lvscript {

static bool safeRel(const std::string& p) {
    if (p.empty() || p[0] == '/' || p.find('\\') != std::string::npos || p.find(':') != std::string::npos) return false;
    std::stringstream ss(p);
    std::string part;
    while (std::getline(ss, part, '/'))
        if (part.empty() || part == "..") return false;
    return true;
}

static fs::path P(const std::string& s) { return fs::path((const char8_t*)s.c_str()); }

static std::string fileSha(const fs::path& p) {
    std::ifstream in(p, std::ios::binary);
    if (!in) return {};
    lvnet::Sha256 h;
    char buf[65536];
    while (in) {
        in.read(buf, sizeof buf);
        if (in.gcount() > 0) h.update(buf, (size_t)in.gcount());
    }
    return h.hex();
}

static std::string urlEncodePath(const std::string& s) {
    std::string o;
    for (unsigned char c : s) {
        if (isalnum(c) || strchr("/-_.~[]", c)) o += (char)c;
        else {
            char b[4];
            snprintf(b, sizeof b, "%%%02X", c);
            o += b;
        }
    }
    return o;
}

ClientResources::ClientResources(ClientHost& host, std::string cacheDir, LogFn log)
    : host_(host), cacheRoot_(std::move(cacheDir)), log_(std::move(log)) {}

ClientResources::~ClientResources() {
    cancel_ = true;
    if (worker_.joinable()) worker_.join();
    stopAll();
}

ClientResources::Progress ClientResources::progress() {
    std::lock_guard lk(m_);
    return prog_;
}

std::vector<std::string> ClientResources::running() {
    std::vector<std::string> out;
    for (auto& r : res_) out.push_back(r.name);
    return out;
}

void ClientResources::sync(const lvnet::Address& server) {
    cancel_ = true;
    if (worker_.joinable()) worker_.join();
    cancel_ = false;
    {
        std::lock_guard lk(m_);
        prog_ = {};
        prog_.busy = true;
        ready_ = false;
    }
    std::string key = server.str();
    std::replace(key.begin(), key.end(), ':', '_');
    cacheDir_ = cacheRoot_ + "/" + key;
    worker_ = std::thread([this, server] { syncThread(server); });
}

void ClientResources::syncThread(lvnet::Address server) {
    auto fail = [&](const std::string& e) {
        std::lock_guard lk(m_);
        prog_.busy = false;
        prog_.error = e;
        ready_ = false;
    };
    std::string body = lvnet::httpGetPlain(server, "/resources.json", 5000, 4u << 20);
    json idx = json::parse(body, nullptr, false);
    if (idx.is_discarded() || !idx.contains("resources") || !idx["resources"].is_array()) return fail("o servidor não respondeu a lista de recursos");
    int total = 0;
    uint64_t bytes = 0;
    for (auto& r : idx["resources"])
        for (auto& f : r.value("files", json::array())) total++, bytes += f.value("size", (uint64_t)0);
    {
        std::lock_guard lk(m_);
        prog_.filesTotal = total;
        prog_.bytesTotal = bytes;
    }
    for (auto& r : idx["resources"]) {
        std::string rn = r.value("name", "");
        if (!safeRel(rn) || rn.find('/') != std::string::npos) return fail("nome de recurso inválido: " + rn);
        for (auto& f : r.value("files", json::array())) {
            if (cancel_) return fail("cancelado");
            std::string path = f.value("path", ""), sha = f.value("sha256", "");
            uint64_t size = f.value("size", (uint64_t)0);
            if (!safeRel(path)) return fail("caminho inválido: " + path);
            fs::path dst = P(cacheDir_) / P(rn) / P(path);
            {
                std::lock_guard lk(m_);
                prog_.current = rn + "/" + path;
            }
            if (fileSha(dst) != sha) { // não está em cache (ou mudou): baixa
                std::string data = lvnet::httpGetPlain(server, "/files/" + urlEncodePath(rn + "/" + path), 30000, (size_t)size + 1);
                if (data.size() != size || lvnet::Sha256::of(data) != sha) return fail("falha ao baixar " + rn + "/" + path + " (arquivo incompleto ou alterado)");
                std::error_code ec;
                fs::create_directories(dst.parent_path(), ec);
                std::ofstream out(dst, std::ios::binary | std::ios::trunc);
                out.write(data.data(), (std::streamsize)data.size());
                if (!out) return fail("não consegui gravar " + dst.string());
            }
            std::lock_guard lk(m_);
            prog_.filesDone++;
            prog_.bytesDone += size;
        }
    }
    std::lock_guard lk(m_);
    index_ = std::move(idx);
    prog_.busy = false;
    prog_.current.clear();
    ready_ = true;
}

void ClientResources::stopAll() {
    for (auto it = res_.rbegin(); it != res_.rend(); ++it)
        if (it->rt) it->rt->dispatch("onClientResourceStop", json::array({it->name}), 0);
    if (nuiFocus_) setNuiFocus("", false, false);
    for (auto& r : res_)
        if (!r.uiPage.empty()) host_.nuiDestroy(r.name);
    for (auto& [id, r] : replies_) r(false, "null"); // a página não fica esperando para sempre
    replies_.clear();
    commands_.clear();
    for (auto& [id, b] : blips_) host_.blipRemove(id);
    blips_.clear();
    res_.clear();
}

int ClientResources::blipAdd(const std::string& resource, const BlipInfo& b) {
    if (blips_.size() >= 64) return 0; // o mesmo limite do cliente no jogo (blip.rs MAX_BLIPS)
    int id = nextBlip_++;
    blips_[id] = {resource, b};
    host_.blipSet(id, b);
    return id;
}

BlipInfo* ClientResources::blip(int id) {
    auto it = blips_.find(id);
    return it == blips_.end() ? nullptr : &it->second.second;
}

void ClientResources::blipChanged(int id) {
    if (auto* b = blip(id)) host_.blipSet(id, *b);
}

bool ClientResources::blipRemove(int id) {
    if (!blips_.erase(id)) return false;
    host_.blipRemove(id);
    return true;
}

ClientResource* ClientResources::find(const std::string& name) {
    for (auto& r : res_)
        if (r.name == name) return &r;
    return nullptr;
}

void ClientResources::setNuiFocus(const std::string& resource, bool focus, bool cursor) {
    nuiFocus_ = focus;
    host_.nuiFocus(resource, focus, cursor);
}

void ClientResources::finishNuiReply(int id, bool ok, const std::string& json) {
    auto it = replies_.find(id);
    if (it == replies_.end()) return; // cb chamado duas vezes
    auto fn = std::move(it->second);
    replies_.erase(it);
    fn(ok, json);
}

static int l_nuiCb(lua_State* L); // o "cb" que o RegisterNUICallback recebe

void ClientResources::nuiCallback(const std::string& resource, const std::string& name, const std::string& bodyJson, NuiReply reply) {
    ClientResource* r = find(resource);
    auto it = r ? r->nuiCallbacks.find(name) : decltype(r->nuiCallbacks.end()){};
    if (!r || !r->rt || it == r->nuiCallbacks.end()) {
        reply(false, "{\"error\":\"RegisterNUICallback('" + name + "') não existe em " + resource + "\"}");
        return;
    }
    json body = json::parse(bodyJson.empty() ? "null" : bodyJson, nullptr, false);
    if (body.is_discarded()) body = bodyJson; // texto puro
    int id = addNuiReply(std::move(reply));
    lua_State* L = r->rt->L();
    // wrapper = function() __lv_nuicall(fn, cb, dados) end, rodado numa corrotina (o callback pode usar Wait)
    luaL_loadstring(L, "local fn, cb, d = ... return function() __lv_nuicall(fn, cb, d) end");
    lua_rawgeti(L, LUA_REGISTRYINDEX, it->second);
    lua_pushinteger(L, id);
    lua_pushcclosure(L, l_nuiCb, 1);
    std::string d = body.dump();
    lua_pushlstring(L, d.data(), d.size());
    lua_call(L, 3, 1);
    int wrapRef = luaL_ref(L, LUA_REGISTRYINDEX);
    r->rt->nowMs = now_;
    r->rt->callRef(wrapRef, json::array(), -1, "NUI callback '" + name + "'");
    luaL_unref(L, LUA_REGISTRYINDEX, wrapRef);
}

static int l_nuiCb(lua_State* L) {
    int id = (int)lua_tointeger(L, lua_upvalueindex(1));
    json data = Runtime::from(L)->toJson(L, 1);
    auto* cr = (ClientResources*)Runtime::from(L)->host;
    cr->finishNuiReply(id, true, data.dump());
    return 0;
}

void ClientResources::startScripts() {
    stopAll();
    json idx;
    {
        std::lock_guard lk(m_);
        idx = index_;
        ready_ = false;
    }
    for (auto& r : idx["resources"]) {
        ClientResource cr;
        cr.name = r.value("name", "");
        cr.version = r.value("version", "");
        cr.description = r.value("description", "");
        for (auto& s : r.value("sharedScripts", json::array())) cr.shared.push_back(s.get<std::string>());
        for (auto& s : r.value("clientScripts", json::array())) cr.client.push_back(s.get<std::string>());
        cr.uiPage = r.value("uiPage", "");
        for (auto& s : r.value("clientExports", json::array()))
            if (s.is_string()) cr.exports.push_back(s.get<std::string>());
        if (!cr.uiPage.empty() && !safeRel(cr.uiPage)) cr.uiPage.clear();
        res_.push_back(std::move(cr));
    }
    for (auto& cr : res_) {
        cr.rt = std::make_unique<Runtime>(cr.name, log_, 128u << 20);
        cr.rt->host = this;
        cr.rt->isServer = false;
        cr.rt->nowMs = now_;
        cr.rt->onTriggerLocal = [this](const std::string& n, const json& a) { triggerLocal(n, a); };
        cr.rt->findRuntime = [this](const std::string& res) -> Runtime* {
            ClientResource* t = find(res);
            return t && t->rt ? t->rt.get() : nullptr;
        };
        cr.rt->onCallExport = [this](const std::string& res, const std::string& fn, const json& args, json& out, std::string& e) {
            ClientResource* t = find(res);
            if (!t || !t->rt) {
                e = "o recurso " + res + " não está carregado";
                return false;
            }
            return t->rt->callExport(fn, args, out, e);
        };
        registerNatives(*cr.rt);
        cr.rt->finishSetup();
        luaL_dostring(cr.rt->L(), "function __lv_nuicall(fn, cb, d) fn(json.decode(d), cb) end");
        if (!cr.uiPage.empty()) host_.nuiCreate(cr.name, (P(cacheDir_) / P(cr.name)).string(), cr.uiPage); // antes dos scripts: SendNUIMessage já funciona
        std::vector<std::string> files = cr.shared;
        for (auto& c : cr.client)
            if (std::find(files.begin(), files.end(), c) == files.end()) files.push_back(c);
        for (auto& f : files) {
            std::ifstream in(P(cacheDir_) / P(cr.name) / P(f), std::ios::binary);
            std::stringstream ss;
            ss << in.rdbuf();
            cr.rt->runChunk(ss.str(), cr.name + "/" + f);
        }
        for (auto& e : cr.exports)
            if (!cr.rt->exportGlobal(e)) log_("[" + cr.name + "] aviso: export '" + e + "' não é uma função global");
    }
    for (auto& cr : res_) triggerLocal("onClientResourceStart", json::array({cr.name}));
    if (!res_.empty()) log_("recursos do servidor carregados: " + std::to_string(res_.size()));
}

void ClientResources::poll(int64_t nowMs) {
    now_ = nowMs;
    bool go;
    {
        std::lock_guard lk(m_);
        go = ready_;
    }
    if (go) startScripts();
    for (auto& r : res_)
        if (r.rt) r.rt->tick(nowMs);
}

void ClientResources::onServerEvent(const std::string& name, const json& args) {
    for (auto& r : res_)
        if (r.rt && r.rt->isNetEvent(name)) {
            r.rt->nowMs = now_;
            r.rt->dispatch(name, args, 65535); // source no cliente = servidor (como no FiveM)
        }
}

void ClientResources::triggerLocal(const std::string& name, const json& args) {
    if (name == "chat:addMessage" && !args.empty() && args[0].is_object()) {
        const json& m = args[0];
        std::string author, text;
        if (m.contains("args") && m["args"].is_array()) {
            auto& a = m["args"];
            if (a.size() >= 2) author = a[0].is_string() ? a[0].get<std::string>() : a[0].dump(), text = a[1].is_string() ? a[1].get<std::string>() : a[1].dump();
            else if (a.size() == 1) text = a[0].is_string() ? a[0].get<std::string>() : a[0].dump();
        }
        uint32_t rgb = 0xFFFFFF;
        if (m.contains("color") && m["color"].is_array() && m["color"].size() >= 3)
            rgb = (m["color"][0].get<int>() & 255) << 16 | (m["color"][1].get<int>() & 255) << 8 | (m["color"][2].get<int>() & 255);
        host_.chatMessage(author, text, rgb);
    }
    for (auto& r : res_)
        if (r.rt && r.rt->hasHandler(name)) {
            r.rt->nowMs = now_;
            r.rt->dispatch(name, args, 0);
        }
}

void ClientResources::addCommand(const std::string& name, Runtime* rt, int ref) {
    std::string k = name;
    for (auto& c : k) c = (char)tolower((unsigned char)c);
    commands_[k] = {rt, ref};
}

bool ClientResources::runLocalCommand(const std::string& line) {
    std::string raw = line[0] == '/' ? line.substr(1) : line;
    std::stringstream ss(raw);
    std::vector<std::string> parts;
    for (std::string p; ss >> p;) parts.push_back(p);
    if (parts.empty()) return false;
    std::string k = parts[0];
    for (auto& c : k) c = (char)tolower((unsigned char)c);
    auto it = commands_.find(k);
    if (it == commands_.end()) return false;
    json args = json::array();
    for (size_t i = 1; i < parts.size(); i++) args.push_back(parts[i]);
    it->second.rt->nowMs = now_;
    it->second.rt->callRef(it->second.ref, json::array({0, args, raw}), 0, "comando /" + parts[0]);
    return true;
}

// ------------------------------------------------------------------ natives do cliente

static ClientResources& CR(lua_State* L) { return *(ClientResources*)Runtime::from(L)->host; }
static int idArg(lua_State* L, int i) { return lua_type(L, i) == LUA_TSTRING ? atoi(lua_tostring(L, i)) : (int)luaL_optinteger(L, i, 0); }
// (x, y, z) ou vector3/tabela a partir do argumento i
static void sVec(lua_State* L, int i, float& x, float& y, float& z) {
    if (lua_istable(L, i)) {
        lua_getfield(L, i, "x"), lua_getfield(L, i, "y"), lua_getfield(L, i, "z");
        x = (float)lua_tonumber(L, -3), y = (float)lua_tonumber(L, -2), z = (float)lua_tonumber(L, -1);
        lua_pop(L, 3);
        return;
    }
    x = (float)luaL_checknumber(L, i), y = (float)luaL_checknumber(L, i + 1), z = (float)luaL_optnumber(L, i + 2, 0);
}

void ClientResources::registerNatives(Runtime& rt) {
    rt.reg("TriggerServerEvent", [](lua_State* L) -> int {
        std::string name = luaL_checkstring(L, 1);
        std::string args = Runtime::from(L)->argsToJson(L, 2).dump();
        if (args.size() > 4000) return luaL_error(L, "TriggerServerEvent: argumentos grandes demais (máx. 4000 bytes)");
        CR(L).host().sendServerEvent(name, args);
        return 0;
    });
    rt.reg("RegisterCommand", [](lua_State* L) -> int {
        std::string name = luaL_checkstring(L, 1);
        luaL_checktype(L, 2, LUA_TFUNCTION);
        lua_pushvalue(L, 2);
        CR(L).addCommand(name, Runtime::from(L), luaL_ref(L, LUA_REGISTRYINDEX));
        return 0;
    });
    rt.reg("ExecuteCommand", [](lua_State* L) -> int {
        std::string line = luaL_checkstring(L, 1);
        if (!CR(L).runLocalCommand(line)) CR(L).host().sendChat("/" + (line[0] == '/' ? line.substr(1) : line));
        return 0;
    });
    rt.reg("PlayerId", [](lua_State* L) -> int {
        lua_pushinteger(L, CR(L).host().localId());
        return 1;
    });
    rt.reg("PlayerPedId", [](lua_State* L) -> int {
        lua_pushinteger(L, CR(L).host().localId());
        return 1;
    });
    rt.reg("GetPlayerPed", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        lua_pushinteger(L, id == -1 ? CR(L).host().localId() : id);
        return 1;
    });
    rt.reg("GetPlayerServerId", [](lua_State* L) -> int {
        lua_pushinteger(L, idArg(L, 1));
        return 1;
    });
    rt.reg("GetPlayerName", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        lua_pushstring(L, CR(L).host().playerName(id == -1 ? CR(L).host().localId() : id).c_str());
        return 1;
    });
    rt.reg("GetActivePlayers", [](lua_State* L) -> int {
        lua_newtable(L);
        int i = 1;
        for (int id : CR(L).host().players()) lua_pushinteger(L, id), lua_rawseti(L, -2, i++);
        return 1;
    });
    rt.reg("DoesEntityExist", [](lua_State* L) -> int {
        float x, y, z, h;
        lua_pushboolean(L, CR(L).host().entityPos(idArg(L, 1), x, y, z, h));
        return 1;
    });
    rt.reg("GetEntityCoords", [](lua_State* L) -> int {
        float x = 0, y = 0, z = 0, h = 0;
        CR(L).host().entityPos(idArg(L, 1), x, y, z, h);
        Runtime::from(L)->pushVector3(L, x, y, z);
        return 1;
    });
    rt.reg("GetEntityHeading", [](lua_State* L) -> int {
        float x = 0, y = 0, z = 0, h = 0;
        CR(L).host().entityPos(idArg(L, 1), x, y, z, h);
        lua_pushnumber(L, h);
        return 1;
    });
    rt.reg("GetEntityForwardVector", [](lua_State* L) -> int {
        float x = 0, y = 0, z = 0, h = 0;
        CR(L).host().entityPos(idArg(L, 1), x, y, z, h);
        float r = h * 3.14159265f / 180.f;
        Runtime::from(L)->pushVector3(L, std::sin(r), std::cos(r), 0);
        return 1;
    });
    rt.reg("GetEntityModel", [](lua_State* L) -> int {
        lua_pushstring(L, CR(L).host().entityModel(idArg(L, 1)).c_str());
        return 1;
    });
    rt.reg("SetEntityCoords", [](lua_State* L) -> int { // no cliente só move o próprio jogador
        auto& h = CR(L).host();
        if (idArg(L, 1) != h.localId()) return 0;
        float x, y, z;
        if (lua_istable(L, 2)) {
            lua_getfield(L, 2, "x"), lua_getfield(L, 2, "y"), lua_getfield(L, 2, "z");
            x = (float)lua_tonumber(L, -3), y = (float)lua_tonumber(L, -2), z = (float)lua_tonumber(L, -1);
            lua_pop(L, 3);
        } else x = (float)luaL_checknumber(L, 2), y = (float)luaL_checknumber(L, 3), z = (float)luaL_checknumber(L, 4);
        float ox, oy, oz, hd = 0;
        h.entityPos(h.localId(), ox, oy, oz, hd);
        h.teleportLocal(x, y, z, hd);
        return 0;
    });
    rt.reg("GetGamePool", [](lua_State* L) -> int { // 'CVehicle', 'CObject', 'CPed'
        std::string pool = luaL_checkstring(L, 1);
        int kind = pool == "CVehicle" ? 1 : pool == "CObject" ? 2 : pool == "CPed" ? 3 : 0;
        lua_newtable(L);
        int i = 1;
        if (kind)
            for (int id : CR(L).host().entities(kind)) lua_pushinteger(L, id), lua_rawseti(L, -2, i++);
        return 1;
    });
    rt.reg("ShowNotification", [](lua_State* L) -> int {
        CR(L).host().notify(luaL_checkstring(L, 1));
        return 0;
    });
    auto talkFn = [](lua_State* L) -> int { // NetworkIsPlayerTalking(PlayerId()) / de outro jogador
        int id = idArg(L, 1);
        lua_pushboolean(L, CR(L).host().isTalking(id == -1 ? CR(L).host().localId() : id));
        return 1;
    };
    rt.reg("NetworkIsPlayerTalking", talkFn);
    rt.reg("MumbleIsPlayerTalking", talkFn);
    rt.reg("SendNUIMessage", [](lua_State* L) -> int { // SendNUIMessage({ action = 'abrir', ... }) -> window 'message' na página
        Runtime* rt = Runtime::from(L);
        std::string j = rt->toJson(L, 1).dump();
        if (j.size() > 1u << 20) return luaL_error(L, "SendNUIMessage: mensagem grande demais (máx. 1 MB)");
        CR(L).host().nuiSend(rt->resource(), j);
        return 0;
    });
    rt.reg("RegisterNUICallback", [](lua_State* L) -> int { // RegisterNUICallback('nome', function(data, cb) cb({ ok = true }) end)
        std::string name = luaL_checkstring(L, 1);
        luaL_checktype(L, 2, LUA_TFUNCTION);
        ClientResource* r = CR(L).find(Runtime::from(L)->resource());
        if (!r) return 0;
        lua_pushvalue(L, 2);
        int ref = luaL_ref(L, LUA_REGISTRYINDEX);
        if (auto it = r->nuiCallbacks.find(name); it != r->nuiCallbacks.end()) luaL_unref(L, LUA_REGISTRYINDEX, it->second);
        r->nuiCallbacks[name] = ref;
        return 0;
    });
    rt.reg("SetNuiFocus", [](lua_State* L) -> int { // SetNuiFocus(teclado/mouse vão para a página, mostra o cursor)
        CR(L).setNuiFocus(Runtime::from(L)->resource(), lua_toboolean(L, 1), lua_gettop(L) >= 2 ? lua_toboolean(L, 2) : lua_toboolean(L, 1));
        return 0;
    });
    rt.reg("IsNuiFocused", [](lua_State* L) -> int {
        lua_pushboolean(L, CR(L).nuiFocused());
        return 1;
    });
    rt.reg("GetParentResourceName", [](lua_State* L) -> int {
        lua_pushstring(L, Runtime::from(L)->resource().c_str());
        return 1;
    });
    // ---- blips e GPS (FiveM: AddBlipForCoord, SetBlipSprite, SetBlipColour, SetBlipScale, nome, RemoveBlip, SetNewWaypoint)
    rt.reg("AddBlipForCoord", [](lua_State* L) -> int {
        BlipInfo b;
        sVec(L, 1, b.x, b.y, b.z);
        lua_pushinteger(L, CR(L).blipAdd(Runtime::from(L)->resource(), b));
        return 1;
    });
    rt.reg("DoesBlipExist", [](lua_State* L) -> int {
        lua_pushboolean(L, CR(L).blip(idArg(L, 1)) != nullptr);
        return 1;
    });
    rt.reg("GetBlipCoords", [](lua_State* L) -> int {
        BlipInfo* b = CR(L).blip(idArg(L, 1));
        Runtime::from(L)->pushVector3(L, b ? b->x : 0, b ? b->y : 0, b ? b->z : 0);
        return 1;
    });
    rt.reg("SetBlipCoords", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        if (BlipInfo* b = CR(L).blip(id)) sVec(L, 2, b->x, b->y, b->z), CR(L).blipChanged(id);
        return 0;
    });
    rt.reg("SetBlipSprite", [](lua_State* L) -> int { // número do FiveM ou hash do VI; o cliente do jogo só usa hash (ver docs)
        int id = idArg(L, 1);
        if (BlipInfo* b = CR(L).blip(id)) b->sprite = (uint32_t)luaL_checkinteger(L, 2), CR(L).blipChanged(id);
        return 0;
    });
    rt.reg("SetBlipColour", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        if (BlipInfo* b = CR(L).blip(id)) b->colour = (int)luaL_checkinteger(L, 2), CR(L).blipChanged(id);
        return 0;
    });
    rt.reg("SetBlipScale", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        float s = (float)luaL_checknumber(L, 2);
        if (BlipInfo* b = CR(L).blip(id); b && s > 0 && s <= 10) b->scale = s, CR(L).blipChanged(id);
        return 0;
    });
    rt.reg("SetBlipName", [](lua_State* L) -> int { // atalho do 6M: SetBlipName(blip, 'Loja de roupas')
        int id = idArg(L, 1);
        if (BlipInfo* b = CR(L).blip(id)) b->name = std::string(luaL_checkstring(L, 2)).substr(0, 64), CR(L).blipChanged(id);
        return 0;
    });
    rt.reg("BeginTextCommandSetBlipName", [](lua_State* L) -> int { CR(L).blipText.clear(); return 0; });
    auto addText = [](lua_State* L) -> int {
        if (CR(L).blipText.size() < 64) CR(L).blipText += luaL_checkstring(L, 1);
        return 0;
    };
    rt.reg("AddTextComponentString", addText);
    rt.reg("AddTextComponentSubstringPlayerName", addText);
    rt.reg("EndTextCommandSetBlipName", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        if (BlipInfo* b = CR(L).blip(id)) b->name = CR(L).blipText.substr(0, 64), CR(L).blipChanged(id);
        CR(L).blipText.clear();
        return 0;
    });
    auto noop = [](lua_State*) -> int { return 0; }; // existem no FiveM; sem efeito aqui
    rt.reg("SetBlipAsShortRange", noop);
    rt.reg("SetBlipDisplay", noop);
    rt.reg("RemoveBlip", [](lua_State* L) -> int { // RemoveBlip(blip) — aceita o número (no FiveM é por referência)
        CR(L).blipRemove(idArg(L, 1));
        return 0;
    });
    rt.reg("SetNewWaypoint", [](lua_State* L) -> int { // SetNewWaypoint(x, y [, z])
        float x = (float)luaL_checknumber(L, 1), y = (float)luaL_checknumber(L, 2), z = (float)luaL_optnumber(L, 3, 0);
        CR(L).host().waypoint(true, x, y, z);
        return 0;
    });
    rt.reg("SetWaypointOff", [](lua_State* L) -> int {
        CR(L).host().waypoint(false, 0, 0, 0);
        return 0;
    });
    rt.reg("DrawText2D", [](lua_State* L) -> int { // DrawText2D(x 0..1, y 0..1, texto, escala, r, g, b, a) — chame a cada frame
        float x = (float)luaL_checknumber(L, 1), y = (float)luaL_checknumber(L, 2);
        std::string t = luaL_checkstring(L, 3);
        float sc = (float)luaL_optnumber(L, 4, 1.0);
        uint32_t r = (uint32_t)luaL_optinteger(L, 5, 255) & 255, g = (uint32_t)luaL_optinteger(L, 6, 255) & 255,
                 b = (uint32_t)luaL_optinteger(L, 7, 255) & 255, a = (uint32_t)luaL_optinteger(L, 8, 255) & 255;
        CR(L).host().drawText(x, y, t, sc, r << 24 | g << 16 | b << 8 | a);
        return 0;
    });
}

} // namespace lvscript
