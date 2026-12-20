// API de plataforma estilo FiveM (ver platform.h).
#include "platform.h"

#include "resources.h"
#include "server.h"
#include "lauxlib.h"
#include "lua.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <thread>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <netdb.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
#endif

namespace fs = std::filesystem;
using lvscript::json;
using lvscript::Runtime;

namespace lvserver {

static constexpr size_t kMaxBagValue = 16 * 1024;   // bytes de JSON por chave de state bag
static constexpr size_t kMaxBagKeys = 256;          // chaves por bag
static constexpr size_t kMaxKvpValue = 64 * 1024;   // bytes por valor de KVP
static constexpr size_t kMaxKvpKeys = 10000;        // chaves por recurso
static constexpr int kMaxHttpOut = 16;              // PerformHttpRequest ao mesmo tempo
static constexpr size_t kMaxHttpBody = 4u << 20;    // resposta máxima (4 MB)
static constexpr int64_t kDeferralTimeoutMs = 120000;

// ------------------------------------------------------------------ prelúdio Lua

static const char* kPlatformPrelude = R"LUA(
-- state bags: GlobalState.x, Player(src).state.x, Entity(id).state.x ; state:set(k, v, replicado)
do
  local get, set = _LV_SbGet, _LV_SbSet
  _LV_SbGet, _LV_SbSet = nil, nil
  local function bag(name)
    local b = {}
    return setmetatable(b, {
      __index = function(_, k)
        if k == 'set' then return function(self, key, value, replicated) set(name, key, value, replicated and true or false) end end
        if k == 'bag' or k == '__name' then return name end
        return get(name, k)
      end,
      __newindex = function(_, k, v) set(name, k, v, true) end,
    })
  end
  GlobalState = bag('global')
  function Player(src) return { state = bag('player:' .. tostring(math.tointeger(tonumber(src)) or src)) } end
  function Entity(e) return { state = bag('entity:' .. tostring(math.tointeger(tonumber(e)) or e)) } end
  function GetPlayerFromStateBagName(n) return tonumber((tostring(n):match('^player:(%d+)$'))) or 0 end
  function GetEntityFromStateBagName(n) return tonumber((tostring(n):match('^entity:(%d+)$'))) or 0 end
  local handlers, nextId = {}, 0
  function AddStateBagChangeHandler(key, bagName, fn)
    nextId = nextId + 1
    handlers[nextId] = { key = key, bag = bagName, fn = fn }
    return nextId
  end
  function RemoveStateBagChangeHandler(id) handlers[id] = nil end
  AddEventHandler('__lv:sbchange', function(bagName, key, value, replicated)
    for _, h in pairs(handlers) do
      if (h.key == nil or h.key == '' or h.key == key) and (h.bag == nil or h.bag == '' or h.bag == bagName) then
        h.fn(bagName, key, value, 0, replicated)
      end
    end
  end)
end

-- deferrals: AddEventHandler('playerConnecting', function(name, setKickReason, deferrals) ... end)
do
  local defer = _LV_Defer
  _LV_Defer = nil
  local add = AddEventHandler
  AddEventHandler = function(name, fn)
    if name ~= 'playerConnecting' then return add(name, fn) end
    return add(name, function(playerName, _, tempId)
      local d = {}
      d.defer = function() defer(tempId, 'defer') end
      d.update = function(m) defer(tempId, 'update', tostring(m)) end
      d.presentCard = function(card) defer(tempId, 'update', type(card) == 'string' and '(card)' or '(card)') end
      d.handover = function() end
      d.done = function(reason) defer(tempId, 'done', reason ~= nil and tostring(reason) or nil) end
      local function setKickReason(r) defer(tempId, 'kick', tostring(r)) end
      return fn(playerName, setKickReason, d)
    end)
  end
  local gpn = GetPlayerName
  GetPlayerName = function(src)
    local n = gpn(src)
    if n == nil then return _LV_PendingName(src) end
    return n
  end
end

-- HTTP: SetHttpHandler(function(req, res) res.send('oi') end) -> http://ip:porta/<recurso>/...
do
  local enable, reply = _LV_HttpEnable, _LV_HttpReply
  _LV_HttpEnable, _LV_HttpReply = nil, nil
  local handler
  function SetHttpHandler(fn) handler = fn enable() end
  AddEventHandler('__lv:http', function(req, id, body)
    local status, headers, sent = 200, {}, false
    local res = {}
    local function args(a, b, c) if a == res then return b, c end return a, b end
    res.writeHead = function(...) local s, h = args(...) status = tonumber(s) or 200 if type(h) == 'table' then headers = h end end
    res.send = function(...) local body = args(...) if sent then return end sent = true reply(id, status, headers, body ~= nil and tostring(body) or '') end
    req.body = body or ''
    req.setDataHandler = function(cb) cb(body or '') end
    if not handler then return res.send('') end
    handler(req, res)
  end)
end

-- PerformHttpRequest(url, function(status, body, headers, err) end, method, data, headers)
do
  local perform = _LV_PerformHttpRequest
  _LV_PerformHttpRequest = nil
  function PerformHttpRequest(url, cb, method, data, headers, options)
    perform(tostring(url), cb or function() end, method or 'GET', data or '', type(headers) == 'table' and headers or {})
  end
end

function TriggerLatentClientEvent(name, target, bps, ...) return TriggerClientEvent(name, target, ...) end
Citizen.InvokeNative = function(hash) error(('Citizen.InvokeNative(0x%X): o servidor não roda nativas do jogo; use no client_script'):format(tonumber(hash) or 0), 2) end
)LUA";

const char* Platform::prelude() { return kPlatformPrelude; }

// ------------------------------------------------------------------ ACE

static std::string stripPrefix(const std::string& s, const char* p) {
    size_t n = strlen(p);
    return s.rfind(p, 0) == 0 ? s.substr(n) : s;
}

static std::vector<std::string> cfgTokens(const std::string& line) {
    std::vector<std::string> out;
    std::string cur;
    bool q = false, any = false;
    for (size_t i = 0; i < line.size(); i++) {
        char ch = line[i];
        if (q) {
            if (ch == '"') q = false;
            else cur += ch;
            continue;
        }
        if (ch == '"') { q = true; any = true; continue; }
        if (ch == '#' || (ch == '/' && i + 1 < line.size() && line[i + 1] == '/')) break;
        if (ch == ' ' || ch == '\t' || ch == '\r') {
            if (any || !cur.empty()) out.push_back(cur), cur.clear(), any = false;
            continue;
        }
        cur += ch;
    }
    if (any || !cur.empty()) out.push_back(cur);
    return out;
}

bool applyAceLine(AdminConfig& a, const std::string& line, bool* handled, std::string* msg) {
    auto t = cfgTokens(line);
    *handled = false;
    if (t.empty()) return false;
    const std::string& cmd = t[0];
    if (cmd != "add_ace" && cmd != "remove_ace" && cmd != "add_principal" && cmd != "remove_principal") return false;
    *handled = true;
    if (t.size() < 3 || (cmd.find("ace") != std::string::npos && cmd == "add_ace" && t.size() < 4)) {
        *msg = "uso: add_ace group.x permissão allow|deny | remove_ace group.x permissão | add_principal identifier.license:x group.y | remove_principal ...";
        return false;
    }
    // Nome do grupo: "group.x" -> "x"; qualquer outro principal do FiveM ("qbcore.god", "builtin.everyone") vale pelo nome inteiro.
    auto key = [](const std::string& n) { return n.rfind("group.", 0) == 0 ? n.substr(6) : n == "builtin.everyone" ? std::string("user") : n; };
    auto isPerson = [](const std::string& n) { return n.rfind("identifier.", 0) == 0 || n.rfind("player.", 0) == 0; };
    auto person = [](const std::string& n) { return n.rfind("identifier.", 0) == 0 ? n.substr(11) : n; };
    if (cmd == "add_ace" || cmd == "remove_ace") {
        std::string g = key(t[1]), perm = t[2];
        if (isPerson(t[1])) { // permissão direto numa pessoa: grupo só dela
            g = t[1];
            if (cmd == "add_ace") a.extraPrincipals[person(t[1])].insert(g);
        }
        auto& grp = a.groups[g];
        auto& ps = grp.permissions;
        ps.erase(std::remove(ps.begin(), ps.end(), perm), ps.end());
        ps.erase(std::remove(ps.begin(), ps.end(), "-" + perm), ps.end());
        if (cmd == "add_ace") {
            std::string mode = t[3];
            if (mode != "allow" && mode != "deny") {
                *msg = "add_ace: o último valor é allow ou deny";
                return false;
            }
            ps.push_back(mode == "allow" ? perm : "-" + perm);
        }
        *msg = cmd + " " + t[1] + " " + perm + ": ok";
        return true;
    }
    // principals
    std::string child = t[1], parent = t[2];
    if (isPerson(parent)) {
        *msg = cmd + ": o segundo valor é um grupo (group.nome ou um nome como qbcore.god)";
        return false;
    }
    std::string pg = key(parent);
    if (!isPerson(child)) {
        auto& inh = a.groups[key(child)].inherits;
        inh.erase(std::remove(inh.begin(), inh.end(), pg), inh.end());
        if (cmd == "add_principal") inh.push_back(pg), a.groups[pg];
    } else {
        std::string id = person(child);
        if (child.rfind("identifier.", 0) == 0 && id.find(':') == std::string::npos) {
            *msg = cmd + ": use identifier.license:..., identifier.ip:... ou identifier.name:...";
            return false;
        }
        bool classic = child.rfind("identifier.", 0) == 0 && parent.rfind("group.", 0) == 0 && (!a.principals.count(id) || a.principals[id] == pg);
        if (cmd == "add_principal") {
            a.groups[pg];
            if (classic) a.principals[id] = pg;
            else a.extraPrincipals[id].insert(pg);
        } else {
            if (a.principals.count(id) && a.principals[id] == pg) a.principals.erase(id);
            if (auto it = a.extraPrincipals.find(id); it != a.extraPrincipals.end()) {
                it->second.erase(pg);
                if (it->second.empty()) a.extraPrincipals.erase(it);
            }
        }
    }
    *msg = cmd + " " + child + " " + parent + ": ok";
    return true;
}

// ------------------------------------------------------------------ server.cfg

static bool readCfg(const std::string& path, int depth, nlohmann::ordered_json& j, std::vector<std::string>& aceLines, std::string* err) {
    if (depth > 4) {
        *err = "exec aninhado demais em " + path;
        return false;
    }
    std::ifstream in(fs::u8path(path), std::ios::binary);
    if (!in) {
        *err = "não consegui ler " + path;
        return false;
    }
    std::string line;
    int ln = 0;
    while (std::getline(in, line)) {
        ln++;
        auto t = cfgTokens(line);
        if (t.empty()) continue;
        std::string c = t[0];
        std::transform(c.begin(), c.end(), c.begin(), [](unsigned char ch) { return (char)std::tolower(ch); });
        auto arg = [&](size_t i) { return i < t.size() ? t[i] : std::string(); };
        if (c == "ensure" || c == "start") {
            if (!arg(1).empty()) j["resources"].push_back(arg(1));
        } else if (c == "stop") {
            auto& r = j["resources"];
            for (size_t i = 0; i < r.size(); i++)
                if (r[i] == arg(1)) { r.erase(i); break; }
        } else if (c == "set" || c == "sets" || c == "setr") {
            std::string k = arg(1), v = arg(2);
            if (k.empty()) continue;
            if (k == "sv_hostname" || k == "sv_projectName") j["name"] = v;
            else if (k == "sv_projectDesc") j["description"] = v;
            else if (k == "sv_maxclients" || k == "sv_maxClients") j["maxPlayers"] = std::atoi(v.c_str());
            else if (k == "sv_password") j["password"] = v;
            else if (k == "sv_master1" || k == "sv_master") j["master"] = v;
            j["convars"][k] = v;
            if (c == "setr") j["__replicated"].push_back(k);
            if (k.rfind("sixm_", 0) == 0) j["game"][k.substr(5)] = v; // config do mundo do cliente (servidor_cfg.rs)
        } else if (c == "sv_hostname") {
            j["name"] = arg(1);
            j["convars"]["sv_hostname"] = arg(1);
        } else if (c == "sv_maxclients") {
            j["maxPlayers"] = std::atoi(arg(1).c_str());
        } else if (c == "endpoint_add_udp" || c == "endpoint_add_tcp") {
            std::string ep = arg(1);
            auto colon = ep.rfind(':');
            if (colon != std::string::npos) j["port"] = std::atoi(ep.c_str() + colon + 1);
        } else if (c == "exec") {
            fs::path p = fs::u8path(arg(1));
            if (p.is_relative()) p = fs::u8path(path).parent_path() / p;
            auto u = p.u8string();
            if (!readCfg(std::string(u.begin(), u.end()), depth + 1, j, aceLines, err)) return false;
        } else if (c == "add_ace" || c == "remove_ace" || c == "add_principal" || c == "remove_principal") {
            aceLines.push_back(line);
        } else if (c == "load_server_icon" || c == "sv_licensekey" || c == "sv_enforcegamebuild" || c == "onesync" || c == "sv_scriptHookAllowed" ||
                   c == "sv_endpointprivacy" || c == "sets_tags" || c == "tags") {
            // sem efeito aqui (aceitos para os server.cfg do FiveM não darem erro)
        } else if (c == "resources_dir") {
            j["resourcesDir"] = arg(1);
        } else {
            fprintf(stderr, "%s:%d: comando desconhecido \"%s\" (ignorado)\n", path.c_str(), ln, t[0].c_str());
        }
    }
    return true;
}

Config Config::loadCfg(const std::string& path, std::string* error) {
    nlohmann::ordered_json j = nlohmann::ordered_json::object();
    j["resources"] = nlohmann::ordered_json::array();
    j["convars"] = nlohmann::ordered_json::object();
    std::vector<std::string> ace;
    std::string err;
    if (!readCfg(path, 0, j, ace, &err)) {
        if (error) *error = err;
        return Config{};
    }
    std::set<std::string> rep;
    if (j.contains("__replicated"))
        for (auto& k : j["__replicated"]) rep.insert(k.get<std::string>());
    j.erase("__replicated");
    if (j.contains("maxPlayers") && j["maxPlayers"].get<int>() <= 0) j.erase("maxPlayers");
    Config c = fromText(j.dump(), path, error);
    c.platform = true;
    c.replicatedConvars = rep;
    for (auto& l : ace) {
        bool handled = false;
        std::string msg;
        if (!applyAceLine(c.admin, l, &handled, &msg)) fprintf(stderr, "%s: %s\n", path.c_str(), msg.c_str());
    }
    return c;
}

// ------------------------------------------------------------------ HTTP de saída (só http://)

bool splitHttpUrl(const std::string& url, std::string& host, uint16_t& port, std::string& path) {
    if (url.rfind("http://", 0) != 0) return false;
    std::string rest = url.substr(7);
    size_t sl = rest.find('/');
    std::string hp = sl == std::string::npos ? rest : rest.substr(0, sl);
    path = sl == std::string::npos ? "/" : rest.substr(sl);
    port = 80;
    host = hp;
    if (auto c = hp.rfind(':'); c != std::string::npos) {
        int p = std::atoi(hp.c_str() + c + 1);
        if (p < 1 || p > 65535) return false;
        port = (uint16_t)p;
        host = hp.substr(0, c);
    }
    return !host.empty() && host.find_first_of(" \r\n") == std::string::npos && path.find_first_of(" \r\n") == std::string::npos;
}

static void closeSock(intptr_t s) {
#ifdef _WIN32
    closesocket((SOCKET)s);
#else
    ::close((int)s);
#endif
}

static int parseHttpResponse(std::string resp, std::string& body, json& outHeaders, std::string& error) {
    // curl -i pode mandar "HTTP/1.1 100 Continue" antes da resposta de verdade
    while (resp.rfind("HTTP/1.1 100", 0) == 0 || resp.rfind("HTTP/1.0 100", 0) == 0) {
        size_t e = resp.find("\r\n\r\n");
        if (e == std::string::npos) break;
        resp.erase(0, e + 4);
    }
    size_t he = resp.find("\r\n\r\n");
    if (resp.rfind("HTTP/", 0) != 0 || he == std::string::npos) {
        error = "resposta HTTP inválida";
        return 0;
    }
    std::istringstream hs(resp.substr(0, he));
    std::string line;
    std::getline(hs, line);
    int status = 0;
    if (auto sp = line.find(' '); sp != std::string::npos) status = std::atoi(line.c_str() + sp + 1);
    outHeaders = json::object();
    bool chunked = false;
    while (std::getline(hs, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        auto c = line.find(':');
        if (c == std::string::npos) continue;
        std::string k = line.substr(0, c), v = line.substr(c + 1);
        while (!v.empty() && v[0] == ' ') v.erase(0, 1);
        outHeaders[k] = v;
        std::string lk = k;
        std::transform(lk.begin(), lk.end(), lk.begin(), [](unsigned char ch) { return (char)std::tolower(ch); });
        if (lk == "transfer-encoding" && v.find("chunked") != std::string::npos) chunked = true;
    }
    body = resp.substr(he + 4);
    if (chunked) {
        std::string out;
        size_t p = 0;
        while (p < body.size()) {
            size_t e = body.find("\r\n", p);
            if (e == std::string::npos) break;
            size_t n = strtoul(body.substr(p, e - p).c_str(), nullptr, 16);
            if (n == 0) break;
            out += body.substr(e + 2, n);
            p = e + 2 + n + 2;
        }
        body = out;
    }
    return status;
}

static int httpsRequest(const std::string& url, const std::string& method, const std::string& data, const json& headers, std::string& body, json& outHeaders, std::string& error);

// Faz a requisição; devolve status (0 = falhou) e preenche corpo/cabeçalhos/erro.
static int httpRequest(const std::string& url, const std::string& method, const std::string& data, const json& headers, std::string& body, json& outHeaders, std::string& error) {
    std::string host, path;
    uint16_t port = 0;
    if (url.rfind("https://", 0) == 0) return httpsRequest(url, method, data, headers, body, outHeaders, error);
    if (!splitHttpUrl(url, host, port, path)) {
        error = "URL inválida (use http://host[:porta]/caminho)";
        return 0;
    }
    lvnet::netInit();
    addrinfo hints{}, *res = nullptr;
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    if (getaddrinfo(host.c_str(), std::to_string(port).c_str(), &hints, &res) != 0 || !res) {
        error = "não achei o host " + host;
        return 0;
    }
    intptr_t s = -1;
    for (addrinfo* a = res; a; a = a->ai_next) {
        intptr_t t = (intptr_t)socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (t < 0) continue;
#ifdef _WIN32
        DWORD tv = 10000;
        setsockopt((SOCKET)t, SOL_SOCKET, SO_RCVTIMEO, (const char*)&tv, sizeof tv);
        setsockopt((SOCKET)t, SOL_SOCKET, SO_SNDTIMEO, (const char*)&tv, sizeof tv);
        if (connect((SOCKET)t, a->ai_addr, (int)a->ai_addrlen) == 0) { s = t; break; }
#else
        timeval tv{10, 0};
        setsockopt((int)t, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
        setsockopt((int)t, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
        if (connect((int)t, a->ai_addr, a->ai_addrlen) == 0) { s = t; break; }
#endif
        closeSock(t);
    }
    freeaddrinfo(res);
    if (s < 0) {
        error = "não consegui conectar em " + host + ":" + std::to_string(port);
        return 0;
    }
    std::string m = method;
    std::transform(m.begin(), m.end(), m.begin(), [](unsigned char ch) { return (char)std::toupper(ch); });
    if (m.empty() || m.find_first_not_of("ABCDEFGHIJKLMNOPQRSTUVWXYZ") != std::string::npos) m = "GET";
    std::string req = m + " " + path + " HTTP/1.0\r\nHost: " + host + (port != 80 ? ":" + std::to_string(port) : "") +
                      "\r\nConnection: close\r\nUser-Agent: multiSIX-server\r\n";
    bool hasLen = false;
    if (headers.is_object())
        for (auto& [k, v] : headers.items()) {
            std::string val = v.is_string() ? v.get<std::string>() : v.dump();
            if (k.find_first_of("\r\n:") != std::string::npos || val.find_first_of("\r\n") != std::string::npos) continue;
            std::string lk = k;
            std::transform(lk.begin(), lk.end(), lk.begin(), [](unsigned char ch) { return (char)std::tolower(ch); });
            if (lk == "host" || lk == "connection") continue;
            if (lk == "content-length") hasLen = true;
            req += k + ": " + val + "\r\n";
        }
    if (!data.empty() && !hasLen) req += "Content-Length: " + std::to_string(data.size()) + "\r\n";
    req += "\r\n" + data;
    size_t sent = 0;
    while (sent < req.size()) {
        int n = (int)send((decltype(socket(0, 0, 0)))s, req.data() + sent, (int)(req.size() - sent), 0);
        if (n <= 0) break;
        sent += (size_t)n;
    }
    std::string resp;
    char buf[8192];
    for (;;) {
        int n = (int)recv((decltype(socket(0, 0, 0)))s, buf, sizeof buf, 0);
        if (n <= 0) break;
        resp.append(buf, (size_t)n);
        if (resp.size() > kMaxHttpBody + 65536) {
            closeSock(s);
            error = "resposta grande demais";
            return 0;
        }
    }
    closeSock(s);
    return parseHttpResponse(resp, body, outHeaders, error);
}


// ---- https: WinHTTP no Windows; no Linux o programa "curl" do sistema (sem shell, argumentos separados)
static std::string upperMethod(const std::string& method) {
    std::string m = method;
    std::transform(m.begin(), m.end(), m.begin(), [](unsigned char ch) { return (char)std::toupper(ch); });
    if (m.empty() || m.find_first_not_of("ABCDEFGHIJKLMNOPQRSTUVWXYZ") != std::string::npos) m = "GET";
    return m;
}

static std::vector<std::pair<std::string, std::string>> cleanHeaders(const json& headers) {
    std::vector<std::pair<std::string, std::string>> out;
    if (!headers.is_object()) return out;
    for (auto& [k, v] : headers.items()) {
        std::string val = v.is_string() ? v.get<std::string>() : v.dump();
        if (k.empty() || k.find_first_of("\r\n:") != std::string::npos || val.find_first_of("\r\n") != std::string::npos) continue;
        out.push_back({k, val});
    }
    return out;
}

#ifdef _WIN32
}
#include <winhttp.h>
namespace lvserver {
static std::wstring wide(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}
static int httpsRequest(const std::string& url, const std::string& method, const std::string& data, const json& headers, std::string& body, json& outHeaders, std::string& error) {
    std::wstring wurl = wide(url);
    URL_COMPONENTS uc{};
    uc.dwStructSize = sizeof uc;
    wchar_t host[256] = {0}, path[4096] = {0};
    uc.lpszHostName = host;
    uc.dwHostNameLength = 255;
    uc.lpszUrlPath = path;
    uc.dwUrlPathLength = 4095;
    wchar_t extra[4096] = {0};
    uc.lpszExtraInfo = extra;
    uc.dwExtraInfoLength = 4095;
    if (!WinHttpCrackUrl(wurl.c_str(), 0, 0, &uc)) return error = "URL inválida", 0;
    HINTERNET ses = WinHttpOpen(L"multiSIX-server", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    if (!ses) return error = "WinHttpOpen falhou", 0;
    WinHttpSetTimeouts(ses, 10000, 10000, 10000, 10000);
    int status = 0;
    HINTERNET con = WinHttpConnect(ses, host, uc.nPort, 0);
    HINTERNET req = con ? WinHttpOpenRequest(con, wide(upperMethod(method)).c_str(), (std::wstring(path) + extra).c_str(), nullptr, WINHTTP_NO_REFERER,
                                             WINHTTP_DEFAULT_ACCEPT_TYPES, WINHTTP_FLAG_SECURE)
                      : nullptr;
    if (!req) error = "não consegui conectar em " + url;
    else {
        std::wstring hs;
        for (auto& [k, v] : cleanHeaders(headers)) hs += wide(k) + L": " + wide(v) + L"\r\n";
        if (!WinHttpSendRequest(req, hs.empty() ? WINHTTP_NO_ADDITIONAL_HEADERS : hs.c_str(), (DWORD)-1L, (LPVOID)data.data(), (DWORD)data.size(), (DWORD)data.size(), 0) ||
            !WinHttpReceiveResponse(req, nullptr))
            error = "a requisição https falhou (erro " + std::to_string(GetLastError()) + ")";
        else {
            DWORD code = 0, sz = sizeof code;
            WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_HEADER_NAME_BY_INDEX, &code, &sz, WINHTTP_NO_HEADER_INDEX);
            status = (int)code;
            DWORD hl = 0;
            WinHttpQueryHeaders(req, WINHTTP_QUERY_RAW_HEADERS_CRLF, WINHTTP_HEADER_NAME_BY_INDEX, nullptr, &hl, WINHTTP_NO_HEADER_INDEX);
            std::wstring raw(hl / sizeof(wchar_t) + 1, L'\0');
            if (WinHttpQueryHeaders(req, WINHTTP_QUERY_RAW_HEADERS_CRLF, WINHTTP_HEADER_NAME_BY_INDEX, raw.data(), &hl, WINHTTP_NO_HEADER_INDEX)) {
                int n = WideCharToMultiByte(CP_UTF8, 0, raw.c_str(), -1, nullptr, 0, nullptr, nullptr);
                std::string r(n, '\0');
                WideCharToMultiByte(CP_UTF8, 0, raw.c_str(), -1, r.data(), n, nullptr, nullptr);
                outHeaders = json::object();
                std::istringstream in(r);
                std::string line;
                std::getline(in, line);
                while (std::getline(in, line)) {
                    if (!line.empty() && line.back() == '\r') line.pop_back();
                    auto c = line.find(':');
                    if (c == std::string::npos) continue;
                    std::string v = line.substr(c + 1);
                    while (!v.empty() && v[0] == ' ') v.erase(0, 1);
                    outHeaders[line.substr(0, c)] = v;
                }
            }
            for (;;) {
                DWORD avail = 0, got = 0;
                if (!WinHttpQueryDataAvailable(req, &avail) || avail == 0) break;
                std::string chunk(avail, '\0');
                if (!WinHttpReadData(req, chunk.data(), avail, &got) || got == 0) break;
                body.append(chunk.data(), got);
                if (body.size() > kMaxHttpBody) {
                    error = "resposta grande demais";
                    status = 0;
                    break;
                }
            }
        }
    }
    if (req) WinHttpCloseHandle(req);
    if (con) WinHttpCloseHandle(con);
    WinHttpCloseHandle(ses);
    return status;
}
#else
}
#include <spawn.h>
#include <sys/wait.h>
#include <poll.h>
extern char** environ;
namespace lvserver {
static int httpsRequest(const std::string& url, const std::string& method, const std::string& data, const json& headers, std::string& body, json& outHeaders, std::string& error) {
    if (url.find_first_of(" \r\n") != std::string::npos) return error = "URL inválida", 0;
    std::vector<std::string> args{"curl", "-sS", "-i", "--max-time", "10", "--proto", "=https", "-X", upperMethod(method)};
    for (auto& [k, v] : cleanHeaders(headers)) args.push_back("-H"), args.push_back(k + ": " + v);
    if (!data.empty()) args.push_back("--data-binary"), args.push_back("@-");
    args.push_back("--");
    args.push_back(url);
    std::vector<char*> argv;
    for (auto& a : args) argv.push_back(a.data());
    argv.push_back(nullptr);
    int in[2], out[2];
    if (pipe(in) != 0) return error = "pipe falhou", 0;
    if (pipe(out) != 0) { ::close(in[0]); ::close(in[1]); return error = "pipe falhou", 0; }
    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_adddup2(&fa, in[0], 0);
    posix_spawn_file_actions_adddup2(&fa, out[1], 1);
    posix_spawn_file_actions_addclose(&fa, in[1]);
    posix_spawn_file_actions_addclose(&fa, out[0]);
    pid_t pid = 0;
    int rc = posix_spawnp(&pid, "curl", &fa, nullptr, argv.data(), environ);
    posix_spawn_file_actions_destroy(&fa);
    ::close(in[0]);
    ::close(out[1]);
    if (rc != 0) {
        ::close(in[1]);
        ::close(out[0]);
        return error = "https:// precisa do programa curl instalado neste servidor Linux", 0;
    }
    size_t off = 0;
    while (off < data.size()) {
        ssize_t n = ::write(in[1], data.data() + off, data.size() - off);
        if (n <= 0) break;
        off += (size_t)n;
    }
    ::close(in[1]);
    std::string resp;
    char buf[8192];
    for (;;) {
        ssize_t n = ::read(out[0], buf, sizeof buf);
        if (n <= 0) break;
        resp.append(buf, (size_t)n);
        if (resp.size() > kMaxHttpBody + 65536) break;
    }
    ::close(out[0]);
    int st = 0;
    waitpid(pid, &st, 0);
    if (resp.empty()) return error = "a requisição https falhou (curl saiu com " + std::to_string(WIFEXITED(st) ? WEXITSTATUS(st) : -1) + ")", 0;
    return parseHttpResponse(resp, body, outHeaders, error);
}
#endif

// ------------------------------------------------------------------ Platform

Platform::Platform(Server& s, ResourceManager& r) : srv(s), rm(r), outRunning_(std::make_shared<std::atomic<int>>(0)) {}

Platform::~Platform() {
    flushKvp(true);
    // PerformHttpRequest em andamento escreve na fila deste objeto: espera (no máximo ~12 s, o tempo limite delas)
    for (int i = 0; i < 1200 && outRunning_->load() > 0; i++) std::this_thread::sleep_for(std::chrono::milliseconds(10));
}

static Platform& PF(lua_State* L) { return *((ResourceManager*)Runtime::from(L)->host)->platform(); }

static std::string resName(lua_State* L) { return Runtime::from(L)->resource(); }

json Platform::bagGet(const std::string& bag, const std::string& key) const {
    auto b = bags_.find(bag);
    if (b == bags_.end()) return nullptr;
    auto k = b->second.find(key);
    return k == b->second.end() ? json(nullptr) : k->second.first;
}

static std::deque<std::tuple<std::string, std::string, json, bool>> gChanges; // fila de mudanças para os handlers (entregue no tick)

bool Platform::bagSet(const std::string& bag, const std::string& key, const json& v, bool replicated, std::string* err) {
    if (key.empty() || key.size() > 128) return *err = "chave de state bag inválida", false;
    std::string dump = v.dump();
    if (dump.size() > kMaxBagValue) return *err = "valor grande demais para state bag (" + std::to_string(dump.size()) + " bytes, máx. 16384)", false;
    auto& b = bags_[bag];
    if (!b.count(key) && b.size() >= kMaxBagKeys) return *err = "state bag " + bag + " cheia (máx. 256 chaves)", false;
    // v192: o mesmo valor de novo não vai para a rede (a ZTK grava Hours/Minutes em todo jogador a cada 30 s:
    // 64 jogadores = 8192 eventos que atrasavam dano e morte na fila confiável)
    if (auto it = b.find(key); it != b.end() && !v.is_null() && it->second.first == v && it->second.second == replicated) return true;
    if (v.is_null()) b.erase(key);
    else b[key] = {v, replicated};
    if (b.empty()) bags_.erase(bag);
    if (replicated) srv.sendEventTo(0xFFFF, "__lv:sb", json::array({bag, key, v}).dump());
    gChanges.emplace_back(bag, key, v, replicated);
    return true;
}

json Platform::replicatedBags() const {
    json out = json::object();
    for (auto& [bag, keys] : bags_)
        for (auto& [k, v] : keys)
            if (v.second) out[bag][k] = v.first;
    return out;
}

Platform::Kvp& Platform::kvp(const std::string& resource) {
    auto it = kvp_.find(resource);
    if (it != kvp_.end()) return it->second;
    Kvp& k = kvp_[resource];
    std::ifstream in(fs::u8path(srv.cfg_.kvpDir + "/" + resource + ".json"), std::ios::binary);
    if (in) {
        std::stringstream ss;
        ss << in.rdbuf();
        json j = json::parse(ss.str(), nullptr, false);
        if (j.is_object()) k.data = j;
    }
    return k;
}

void Platform::flushKvp(bool force) {
    for (auto& [name, k] : kvp_) {
        if (!k.dirty && !force) continue;
        if (!k.dirty) continue;
        std::error_code ec;
        fs::create_directories(fs::u8path(srv.cfg_.kvpDir), ec);
        std::string path = srv.cfg_.kvpDir + "/" + name + ".json";
        {
            std::ofstream out(fs::u8path(path + ".tmp"), std::ios::binary);
            out << k.data.dump();
        }
        fs::rename(fs::u8path(path + ".tmp"), fs::u8path(path), ec);
        if (ec) srv.log("[" + name + "] KVP: não consegui gravar " + path + ": " + ec.message());
        k.dirty = false;
    }
}

void Platform::onResourceStop(const std::string& name) {
    flushKvp(false);
    std::lock_guard lk(inMu_);
    httpResources_.erase(name);
}

void Platform::onJoin(uint16_t id) {
    json conv = json::object();
    for (auto& k : srv.cfg_.replicatedConvars)
        if (auto it = srv.cfg_.convars.find(k); it != srv.cfg_.convars.end()) conv[k] = it->second;
    if (!conv.empty()) srv.sendEventTo(id, "__lv:convars", json::array({conv}).dump());
    json bags = replicatedBags();
    if (bags.empty()) return;
    std::string all = json::array({bags}).dump();
    // O cliente lê pacotes num buffer de 2048 bytes: um __lv:sbsync maior chega cortado, nunca é
    // confirmado e é reenviado para sempre. Acima de ~1400 bytes manda uma chave por evento
    // (__lv:sb faz merge; vários __lv:sbsync substituiriam tudo a cada um).
    if (all.size() <= 1400) {
        srv.sendEventTo(id, "__lv:sbsync", all);
        return;
    }
    size_t pulados = 0;
    for (auto& [bag, keys] : bags.items())
        for (auto& [k, v] : keys.items()) {
            std::string one = json::array({bag, k, v}).dump();
            if (one.size() > 1700) { ++pulados; continue; }
            srv.sendEventTo(id, "__lv:sb", one);
        }
    if (pulados) srv.log("state bags: " + std::to_string(pulados) + " chave(s) grande(s) demais para mandar na entrada do jogador " + std::to_string(id));
}

void Platform::onDrop(uint16_t id) {
    bags_.erase("player:" + std::to_string(id));
}

void Platform::onEntityDeleted(uint16_t id) {
    bags_.erase("entity:" + std::to_string(id));
}

// ---- deferrals

Platform::Gate Platform::connecting(const lvnet::Address& from, uint32_t nonce, const std::string& name, const std::vector<std::string>& ids, std::string& why) {
    for (auto it = pending_.begin(); it != pending_.end(); ++it) {
        Pending& p = it->second;
        if (p.addr.ip != from.ip || p.nonce != nonce) continue; // a porta muda entre tentativas do cliente
        if (!p.done) {
            why = p.message;
            return Gate::Wait;
        }
        if (p.rejected) {
            why = p.reason;
            return Gate::Reject;
        }
        pending_.erase(it);
        return Gate::Admit;
    }
    int tmp = nextTemp_++;
    if (nextTemp_ > 60000) nextTemp_ = 40000;
    Pending p;
    p.tempId = tmp;
    p.addr = from;
    p.nonce = nonce;
    p.name = name;
    p.ids = ids;
    p.startedAt = now_ ? now_ : lvnet::nowMs();
    pending_[tmp] = p;
    bool cancelled = rm.trigger("playerConnecting", json::array({name, nullptr, tmp}), tmp);
    auto it = pending_.find(tmp);
    if (it == pending_.end()) return Gate::Admit;
    Pending& q = it->second;
    if (cancelled || (q.done && q.rejected)) {
        why = !q.reason.empty() ? q.reason : "Conexão recusada pelo servidor";
        q.done = q.rejected = true;
        q.reason = why;
        q.finishedAt = p.startedAt;
        return Gate::Reject;
    }
    if (q.done || !q.deferred) {
        pending_.erase(it);
        return Gate::Admit;
    }
    srv.log("conexão de " + name + " aguardando deferrals (id temporário " + std::to_string(tmp) + ")");
    why = q.message;
    return Gate::Wait;
}

bool Platform::pendingInfo(int tempId, std::string* name, std::vector<std::string>* ids) const {
    auto it = pending_.find(tempId);
    if (it == pending_.end()) return false;
    if (name) *name = it->second.name;
    if (ids) *ids = it->second.ids;
    return true;
}

// ---- HTTP de entrada

bool Platform::httpWants(const std::string& path) {
    if (path.size() < 2 || path[0] != '/') return false;
    std::string res = path.substr(1, path.find('/', 1) == std::string::npos ? std::string::npos : path.find('/', 1) - 1);
    std::lock_guard lk(inMu_);
    return httpResources_.count(res) > 0;
}

std::string Platform::httpServe(const std::string& method, const std::string& path, const std::string& peer, const std::string& rawHeaders, const std::string& body) {
    auto req = std::make_shared<HttpReq>();
    req->reqBody = body;
    {
        std::istringstream in(rawHeaders);
        std::string line;
        while (std::getline(in, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            auto c = line.find(':');
            if (c == std::string::npos) continue;
            std::string v = line.substr(c + 1);
            while (!v.empty() && v[0] == ' ') v.erase(0, 1);
            req->reqHeaders[line.substr(0, c)] = v;
        }
    }
    size_t sl = path.find('/', 1);
    req->resource = path.substr(1, sl == std::string::npos ? std::string::npos : sl - 1);
    req->path = sl == std::string::npos ? "/" : path.substr(sl);
    req->method = method;
    req->peer = peer;
    std::unique_lock lk(inMu_);
    req->id = nextReq_++;
    if (inQueue_.size() > 256) return "HTTP/1.0 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    inQueue_.push_back(req);
    bool ok = inCv_.wait_for(lk, std::chrono::seconds(10), [&] { return req->answered; });
    inFlight_.erase(req->id);
    if (!ok) return "HTTP/1.0 504 Gateway Timeout\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    std::string head = "HTTP/1.0 " + std::to_string(req->status) + " " + (req->status < 400 ? "OK" : "Error") + "\r\n";
    bool type = false;
    for (auto& [k, v] : req->headers.items()) {
        std::string val = v.is_string() ? v.get<std::string>() : v.dump();
        if (k.find_first_of("\r\n:") != std::string::npos || val.find_first_of("\r\n") != std::string::npos) continue;
        std::string lk2 = k;
        std::transform(lk2.begin(), lk2.end(), lk2.begin(), [](unsigned char ch) { return (char)std::tolower(ch); });
        if (lk2 == "content-length" || lk2 == "connection") continue;
        if (lk2 == "content-type") type = true;
        head += k + ": " + val + "\r\n";
    }
    if (!type) head += "Content-Type: text/plain; charset=utf-8\r\n";
    return head + "Content-Length: " + std::to_string(req->body.size()) + "\r\nConnection: close\r\n\r\n" + req->body;
}

void Platform::answer(int id, int status, const json& headers, const std::string& body) {
    std::lock_guard lk(inMu_);
    auto it = inFlight_.find(id);
    if (it == inFlight_.end()) return;
    auto& r = *it->second;
    r.status = std::clamp(status, 100, 599);
    if (headers.is_object()) r.headers = headers;
    r.body = body;
    r.answered = true;
    inCv_.notify_all();
}

// ---- tick

void Platform::tick(int64_t nowMs) {
    now_ = nowMs;
    // mudanças de state bag -> AddStateBagChangeHandler (todos os recursos)
    for (int guard = 0; guard < 8 && !gChanges.empty(); guard++) {
        auto batch = std::move(gChanges);
        gChanges.clear();
        for (auto& [bag, key, v, rep] : batch) rm.trigger("__lv:sbchange", json::array({bag, key, v, rep}), -1);
    }
    // respostas de PerformHttpRequest
    std::vector<HttpDone> done;
    {
        std::lock_guard lk(outMu_);
        done.swap(outDone_);
    }
    for (auto& d : done) {
        Resource* r = rm.find(d.resource);
        if (!r || !r->rt || r->rt.get() != d.rt) continue; // o recurso parou/reiniciou: a função não existe mais
        json args = json::array({d.status, d.status ? json(d.body) : json(nullptr), d.headers, d.error.empty() ? json(nullptr) : json(d.error)});
        r->rt->nowMs = nowMs;
        r->rt->callRef(d.ref, args, -1, "PerformHttpRequest");
        luaL_unref(r->rt->L(), LUA_REGISTRYINDEX, d.ref);
    }
    // pedidos HTTP de entrada
    std::vector<std::shared_ptr<HttpReq>> reqs;
    {
        std::lock_guard lk(inMu_);
        while (!inQueue_.empty()) {
            auto q = inQueue_.front();
            inQueue_.pop_front();
            inFlight_[q->id] = q;
            reqs.push_back(q);
        }
    }
    for (auto& q : reqs) {
        Resource* r = rm.find(q->resource);
        if (!r || !r->rt) {
            answer(q->id, 404, json::object(), "");
            continue;
        }
        json req = {{"method", q->method}, {"path", q->path}, {"address", q->peer}, {"headers", q->reqHeaders}};
        r->rt->nowMs = nowMs;
        r->rt->dispatch("__lv:http", json::array({req, q->id, q->reqBody}), -1);
    }
    // deferrals vencidos
    for (auto it = pending_.begin(); it != pending_.end();) {
        Pending& p = it->second;
        if (!p.done && nowMs - p.startedAt > kDeferralTimeoutMs) {
            p.done = p.rejected = true;
            p.reason = "O servidor demorou demais para aceitar a conexão";
            p.finishedAt = nowMs;
        }
        if (p.done && p.finishedAt && nowMs - p.finishedAt > 30000) it = pending_.erase(it);
        else ++it;
    }
    if (nowMs >= nextFlush_) {
        flushKvp(false);
        nextFlush_ = nowMs + 2000;
    }
}

// ---- console

std::string Platform::console(const std::string& line, bool* handled) {
    auto t = cfgTokens(line);
    *handled = false;
    if (t.empty()) return "";
    const std::string& c = t[0];
    if (c == "set" || c == "sets" || c == "setr") {
        *handled = true;
        if (t.size() < 3) return "uso: " + c + " <nome> <valor>";
        srv.cfg_.convars[t[1]] = t[2];
        if (t[1].rfind("sixm_", 0) == 0) { // mundo do cliente: manda a config do dono inteira de novo (servidor_cfg.rs)
            srv.cfg_.game[t[1].substr(5)] = t[2];
            json lista = json::array();
            for (auto& [k, v] : srv.cfg_.game) lista.push_back(k + "=" + v);
            srv.sendEventTo(0xFFFF, "__lv:config", lista.dump());
        }
        if (c == "setr") {
            srv.cfg_.replicatedConvars.insert(t[1]);
            srv.sendEventTo(0xFFFF, "__lv:convars", json::array({json{{t[1], t[2]}}}).dump());
        }
        return t[1] + " = " + t[2];
    }
    if (c == "add_ace" || c == "remove_ace" || c == "add_principal" || c == "remove_principal") {
        AdminConfig a = srv.admin_.config();
        std::string msg;
        bool ok = applyAceLine(a, line, handled, &msg);
        if (ok) srv.admin_.configure(a);
        return msg;
    }
    if (c == "test_ace") { // test_ace identifier.license:x command.kick
        *handled = true;
        if (t.size() < 3) return "uso: test_ace <identifier.x:y|group.x> <permissão>";
        std::set<std::string> groups = t[1].rfind("group.", 0) == 0 ? std::set<std::string>{t[1].substr(6)} : srv.admin_.groupsOf({stripPrefix(t[1], "identifier.")}, {});
        if (t[1].rfind("group.", 0) == 0) groups.insert("user");
        return t[1] + " " + t[2] + ": " + (srv.admin_.allowed(groups, t[2]) ? "allow" : "deny");
    }
    return "";
}

// ------------------------------------------------------------------ natives

static int idArgP(lua_State* L, int i) {
    if (lua_type(L, i) == LUA_TSTRING) return atoi(lua_tostring(L, i));
    return (int)luaL_optinteger(L, i, 0);
}

void Platform::registerNatives(Runtime& rt) {
    // ---- state bags
    rt.reg("_LV_SbGet", [](lua_State* L) -> int {
        Runtime::from(L)->pushJson(L, PF(L).bagGet(luaL_checkstring(L, 1), luaL_checkstring(L, 2)));
        return 1;
    });
    rt.reg("_LV_SbSet", [](lua_State* L) -> int {
        std::string err;
        if (!PF(L).bagSet(luaL_checkstring(L, 1), luaL_checkstring(L, 2), Runtime::from(L)->toJson(L, 3), lua_toboolean(L, 4), &err))
            return luaL_error(L, "%s", err.c_str());
        return 0;
    });
    // ---- KVP
    rt.reg("SetResourceKvp", [](lua_State* L) -> int {
        std::string key = luaL_checkstring(L, 1);
        if (key.empty() || key.size() > 255) return luaL_error(L, "KVP: chave vazia ou maior que 255");
        size_t n = 0;
        const char* s = luaL_checklstring(L, 2, &n);
        if (n > kMaxKvpValue) return luaL_error(L, "KVP: valor maior que 64 KB");
        auto& k = PF(L).kvp(resName(L));
        if (!k.data.contains(key) && k.data.size() >= kMaxKvpKeys) return luaL_error(L, "KVP: limite de 10000 chaves por recurso");
        k.data[key] = std::string(s, n);
        k.dirty = true;
        return 0;
    });
    rt.reg("SetResourceKvpInt", [](lua_State* L) -> int {
        std::string key = luaL_checkstring(L, 1);
        if (key.empty() || key.size() > 255) return luaL_error(L, "KVP: chave vazia ou maior que 255");
        auto& k = PF(L).kvp(resName(L));
        if (!k.data.contains(key) && k.data.size() >= kMaxKvpKeys) return luaL_error(L, "KVP: limite de 10000 chaves por recurso");
        k.data[key] = (int64_t)luaL_checkinteger(L, 2);
        k.dirty = true;
        return 0;
    });
    rt.reg("SetResourceKvpFloat", [](lua_State* L) -> int {
        std::string key = luaL_checkstring(L, 1);
        if (key.empty() || key.size() > 255) return luaL_error(L, "KVP: chave vazia ou maior que 255");
        auto& k = PF(L).kvp(resName(L));
        if (!k.data.contains(key) && k.data.size() >= kMaxKvpKeys) return luaL_error(L, "KVP: limite de 10000 chaves por recurso");
        k.data[key] = (double)luaL_checknumber(L, 2);
        k.dirty = true;
        return 0;
    });
    rt.reg("GetResourceKvpString", [](lua_State* L) -> int {
        auto& k = PF(L).kvp(resName(L));
        auto it = k.data.find(luaL_checkstring(L, 1));
        if (it == k.data.end()) lua_pushnil(L);
        else if (it->is_string()) lua_pushstring(L, it->get_ref<const std::string&>().c_str());
        else lua_pushstring(L, it->dump().c_str());
        return 1;
    });
    rt.reg("GetResourceKvpInt", [](lua_State* L) -> int {
        auto& k = PF(L).kvp(resName(L));
        auto it = k.data.find(luaL_checkstring(L, 1));
        lua_pushinteger(L, it != k.data.end() && it->is_number() ? (lua_Integer)it->get<double>() : 0);
        return 1;
    });
    rt.reg("GetResourceKvpFloat", [](lua_State* L) -> int {
        auto& k = PF(L).kvp(resName(L));
        auto it = k.data.find(luaL_checkstring(L, 1));
        lua_pushnumber(L, it != k.data.end() && it->is_number() ? it->get<double>() : 0.0);
        return 1;
    });
    rt.reg("DeleteResourceKvp", [](lua_State* L) -> int {
        auto& k = PF(L).kvp(resName(L));
        if (k.data.erase(luaL_checkstring(L, 1))) k.dirty = true;
        return 0;
    });
    rt.reg("FlushResourceKvp", [](lua_State* L) -> int {
        PF(L).flushKvp(false);
        return 0;
    });
    rt.reg("StartFindKvp", [](lua_State* L) -> int {
        auto& pf = PF(L);
        std::string prefix = luaL_optstring(L, 1, "");
        std::vector<std::string> keys;
        for (auto& [key, v] : pf.kvp(resName(L)).data.items())
            if (key.rfind(prefix, 0) == 0) keys.push_back(key);
        std::string h = resName(L) + "#" + std::to_string(pf.nextFind_);
        pf.kvpFind_[h] = {keys, 0};
        if (pf.kvpFind_.size() > 1024) pf.kvpFind_.erase(pf.kvpFind_.begin());
        lua_pushinteger(L, pf.nextFind_++);
        return 1;
    });
    rt.reg("FindKvp", [](lua_State* L) -> int {
        auto& pf = PF(L);
        auto it = pf.kvpFind_.find(resName(L) + "#" + std::to_string(luaL_checkinteger(L, 1)));
        if (it == pf.kvpFind_.end() || it->second.second >= it->second.first.size()) return lua_pushnil(L), 1;
        lua_pushstring(L, it->second.first[it->second.second++].c_str());
        return 1;
    });
    rt.reg("EndFindKvp", [](lua_State* L) -> int {
        PF(L).kvpFind_.erase(resName(L) + "#" + std::to_string(luaL_checkinteger(L, 1)));
        return 0;
    });
    lua_State* L0 = rt.L();
    for (const char* alias : {"SetResourceKvpNoSync", "SetResourceKvpIntNoSync", "SetResourceKvpFloatNoSync", "DeleteResourceKvpNoSync"}) {
        std::string base(alias);
        base.resize(base.size() - 6);
        lua_getglobal(L0, base.c_str());
        lua_setglobal(L0, alias);
    }
    // ---- convars
    rt.reg("SetConvar", [](lua_State* L) -> int {
        PF(L).srv.cfg_.convars[luaL_checkstring(L, 1)] = luaL_checkstring(L, 2);
        return 0;
    });
    rt.reg("SetConvarServerInfo", [](lua_State* L) -> int {
        PF(L).srv.cfg_.convars[luaL_checkstring(L, 1)] = luaL_checkstring(L, 2);
        return 0;
    });
    rt.reg("SetConvarReplicated", [](lua_State* L) -> int {
        auto& pf = PF(L);
        std::string k = luaL_checkstring(L, 1), v = luaL_checkstring(L, 2);
        pf.srv.cfg_.convars[k] = v;
        pf.srv.cfg_.replicatedConvars.insert(k);
        pf.srv.sendEventTo(0xFFFF, "__lv:convars", json::array({json{{k, v}}}).dump());
        return 0;
    });
    rt.reg("GetConvarFloat", [](lua_State* L) -> int {
        auto& cv = PF(L).srv.cfg_.convars;
        auto it = cv.find(luaL_checkstring(L, 1));
        lua_pushnumber(L, it == cv.end() ? luaL_optnumber(L, 2, 0) : atof(it->second.c_str()));
        return 1;
    });
    rt.reg("GetConvarBool", [](lua_State* L) -> int {
        auto& cv = PF(L).srv.cfg_.convars;
        auto it = cv.find(luaL_checkstring(L, 1));
        if (it == cv.end()) lua_pushboolean(L, lua_toboolean(L, 2));
        else lua_pushboolean(L, it->second == "true" || it->second == "1");
        return 1;
    });
    // ---- ACE
    rt.reg("IsPrincipalAceAllowed", [](lua_State* L) -> int {
        auto& ad = PF(L).srv.admin_;
        std::string pr = luaL_checkstring(L, 1);
        lua_pushboolean(L, ad.allowed(ad.groupsOfPrincipal(pr), luaL_checkstring(L, 2)));
        return 1;
    });
    // ---- deferrals
    rt.reg("_LV_Defer", [](lua_State* L) -> int {
        auto& pf = PF(L);
        int tmp = (int)luaL_checkinteger(L, 1);
        std::string op = luaL_checkstring(L, 2);
        auto it = pf.pending_.find(tmp);
        if (it == pf.pending_.end()) return 0;
        auto& p = it->second;
        if (op == "defer") p.deferred = true;
        else if (op == "update") {
            p.message = luaL_optstring(L, 3, "");
            pf.srv.log("deferral " + p.name + ": " + p.message);
        } else if (op == "kick") p.reason = luaL_optstring(L, 3, "");
        else if (op == "done" && !p.done) {
            p.done = true;
            p.finishedAt = pf.now_ ? pf.now_ : 1;
            if (!lua_isnoneornil(L, 3)) {
                p.rejected = true;
                p.reason = lua_tostring(L, 3);
            }
        }
        return 0;
    });
    rt.reg("_LV_PendingName", [](lua_State* L) -> int {
        std::string n;
        if (PF(L).pendingInfo(idArgP(L, 1), &n, nullptr)) lua_pushstring(L, n.c_str());
        else lua_pushnil(L);
        return 1;
    });
    // ---- HTTP
    rt.reg("_LV_HttpEnable", [](lua_State* L) -> int {
        auto& pf = PF(L);
        std::lock_guard lk(pf.inMu_);
        pf.httpResources_.insert(resName(L));
        return 0;
    });
    rt.reg("_LV_HttpReply", [](lua_State* L) -> int {
        size_t n = 0;
        const char* b = luaL_optlstring(L, 4, "", &n);
        PF(L).answer((int)luaL_checkinteger(L, 1), (int)luaL_optinteger(L, 2, 200), Runtime::from(L)->toJson(L, 3), std::string(b, n));
        return 0;
    });
    rt.reg("_LV_PerformHttpRequest", [](lua_State* L) -> int {
        auto& pf = PF(L);
        Runtime* r = Runtime::from(L);
        std::string url = luaL_checkstring(L, 1);
        luaL_checktype(L, 2, LUA_TFUNCTION);
        std::string method = luaL_optstring(L, 3, "GET");
        size_t dn = 0;
        const char* d = luaL_optlstring(L, 4, "", &dn);
        std::string data(d, dn);
        json headers = r->toJson(L, 5);
        lua_pushvalue(L, 2);
        int ref = luaL_ref(L, LUA_REGISTRYINDEX);
        HttpDone job;
        job.resource = r->resource();
        job.rt = r;
        job.ref = ref;
        if (pf.outRunning_->load() >= kMaxHttpOut) {
            job.error = "PerformHttpRequest: muitas requisições ao mesmo tempo (máx. 16)";
            std::lock_guard lk(pf.outMu_);
            pf.outDone_.push_back(job);
            return 0;
        }
        (*pf.outRunning_)++;
        auto running = pf.outRunning_;
        Platform* self = &pf;
        // a thread só toca em "self" através da fila; o Platform vive até o servidor parar e espera as threads
        std::thread([self, running, job, url, method, data, headers]() mutable {
            job.status = httpRequest(url, method, data, headers, job.body, job.headers, job.error);
            {
                std::lock_guard lk(self->outMu_);
                self->outDone_.push_back(std::move(job));
            }
            (*running)--;
        }).detach();
        return 0;
    });
    // routing buckets: SetPlayerRoutingBucket etc. vêm de resources.cpp (authority.h, sync v2)
}

} // namespace lvserver
