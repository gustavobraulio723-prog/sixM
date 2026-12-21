#include "server.h"
#include "resources.h"
#include "../net/license.h"

#include <nlohmann/json.hpp>
#include <filesystem>
#include <thread>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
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
               {"requiredClient", c.requiredClient},
               {"website", c.website},
               {"discord", c.discord},
               {"port", c.port},
               {"master", c.master},
               {"maxPlayers", c.maxPlayers},
               {"tickRate", c.tickRate},
               {"cullRadius", c.cullRadius},
               {"maxEntitiesPerPlayer", c.maxEntitiesPerPlayer},
               {"nearRadius", c.nearRadius},
               {"alwaysNearest", c.alwaysNearest},
               {"rateBudget", c.rateBudget},
               {"maxSpeed", c.maxSpeed},
               {"timeoutSeconds", c.timeoutSeconds},
               {"voiceEnabled", c.voiceEnabled},
               {"voiceRanges", c.voiceRanges},
               {"resourcesDir", c.resourcesDir},
               {"resources", {"comandos", "praia-props", "meu-hud", "carro-custom", "garagem-nui"}},
               {"admins", ojson::array()},
               {"password", ""},
               {"whitelist", {{"enabled", false}, {"identifiers", ojson::array()}}},
               {"admin", {{"groups", {{"user", {{"inherits", ojson::array()}, {"permissions", ojson::array()}}},
                                      {"moderator", {{"inherits", {"user"}}, {"permissions", c.admin.groups["moderator"].permissions}}},
                                      {"admin", {{"inherits", {"moderator"}}, {"permissions", {"*"}}}}}},
                          {"principals", ojson::object()},
                          {"logins", ojson::array()},
                          {"bansFile", c.admin.bansFile},
                          {"auditFile", c.admin.auditFile}}},
                              {"convars", {{"sv_hostname_curto", "Leonida"}}},
               {"game", {{"puppets", "1"}, {"spawn", "1"}, {"walk", "1"}, {"mundo_branco", "1"}, {"cru_transito", "1"}, {"primeira_vez_auto", "1"}, {"sem_save", "1"},
                         {"thread_proprio", "1"}, {"thread_proprio_story", "1"}}},
               {"accountsFile", c.accountsFile},
               {"saveIntervalSeconds", c.saveIntervalSeconds},
               {"requireLicense", c.requireLicense},
               {"maxCharacters", c.maxCharacters},
               {"startMoney", c.startMoney},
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

// Caminho relativo seguro para arquivo da tela de carregamento ("loading/fundo.jpg"): sem esquema, sem barra no
// começo, sem "..", sem "\\" nem ":" (unidade do Windows), só letras/números e - _ . /
bool isLocalLoadingPath(const std::string& p) {
    if (p.empty() || p.size() > 200 || p[0] == '/' || p.find("://") != std::string::npos) return false;
    for (unsigned char ch : p)
        if (!(isalnum(ch) || ch == '-' || ch == '_' || ch == '.' || ch == '/')) return false;
    std::stringstream ss(p);
    std::string seg;
    while (std::getline(ss, seg, '/'))
        if (seg.empty() || seg == "." || seg == "..") return false;
    return p.back() != '/';
}

static const char* contentTypeFor(const std::string& p) {
    auto ends = [&](const char* e) { size_t n = strlen(e); return p.size() >= n && p.compare(p.size() - n, n, e) == 0; };
    if (ends(".jpg") || ends(".jpeg")) return "image/jpeg";
    if (ends(".png")) return "image/png";
    if (ends(".mp3")) return "audio/mpeg";
    if (ends(".ogg")) return "audio/ogg";
    if (ends(".wav")) return "audio/wav";
    return "application/octet-stream";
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
    return fromText(text, path, error);
}

Config Config::fromText(const std::string& text, const std::string& path, std::string* error) {
    Config c;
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
    str("requiredClient", c.requiredClient);
    c.requiredClient = clientBuildOf(c.requiredClient);
    str("website", c.website);
    str("discord", c.discord);
    str("master", c.master);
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
    num("chatBurst", c.chatBurst, 1, 1000);
    num("chatRefillMs", c.chatRefillMs, 1, 60000);
    num("cullRadius", c.cullRadius, 10, 100000);
    num("maxEntitiesPerPlayer", c.maxEntitiesPerPlayer, 1, 1024);
    num("nearRadius", c.nearRadius, 1, 100000);
    num("alwaysNearest", c.alwaysNearest, 0, 1024);
    num("rateBudget", c.rateBudget, 0, 1024);
    num("maxSpeed", c.maxSpeed, 1, 10000);
    num("timeoutSeconds", c.timeoutSeconds, 3, 600);
    str("resourcesDir", c.resourcesDir);
    if (j.contains("loadingScreen")) {
        auto& ls = j["loadingScreen"];
        if (ls.is_object() && !ls.empty() && ls.dump().size() <= 64 * 1024) {
            // "image"/"music" podem ser arquivos da pasta do servidor: viram /server-files/<caminho> (HTTP simples)
            ojson lsc = ls;
            std::filesystem::path base = std::filesystem::u8path(path).parent_path();
            for (const char* k : {"image", "music"}) {
                if (!lsc.contains(k) || !lsc[k].is_string()) continue;
                std::string rel = lsc[k].get<std::string>();
                if (!isLocalLoadingPath(rel)) continue;
                std::filesystem::path abs = base / std::filesystem::u8path(rel);
                std::error_code ec;
                auto size = std::filesystem::file_size(abs, ec);
                if (ec || !std::filesystem::is_regular_file(abs, ec) || size > 32u * 1024 * 1024) {
                    fprintf(stderr, "server.json: loadingScreen.%s \"%s\" não encontrado (ou maior que 32 MB) na pasta do servidor\n", k, rel.c_str());
                    lsc[k] = "";
                    continue;
                }
                std::string url = "/server-files/" + rel;
                { auto u = abs.u8string(); c.loadingFiles[url] = std::string(u.begin(), u.end()); }
                lsc[k] = url;
            }
            c.loadingScreenJson = lsc.dump();
        }
        else if (ls.is_string() && ls.get<std::string>().rfind("https://", 0) == 0 && ls.get<std::string>().size() < 2048)
            c.loadingScreenJson = ojson(ls.get<std::string>()).dump();
        else if (!(ls.is_string() && ls.get<std::string>().empty()) && !ls.is_null())
            fprintf(stderr, "server.json: loadingScreen ignorado (use um objeto ou uma URL https://)\n");
    }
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
    // ---- administração
    AdminConfig& a = c.admin;
    str("password", a.password);
    if (j.contains("whitelist") && j["whitelist"].is_object()) {
        auto& w = j["whitelist"];
        if (w.contains("enabled") && w["enabled"].is_boolean()) a.whitelistEnabled = w["enabled"].get<bool>();
        if (w.contains("identifiers") && w["identifiers"].is_array())
            for (auto& t : w["identifiers"])
                if (t.is_string()) a.whitelist.push_back(t.get<std::string>());
    }
    if (j.contains("admin") && j["admin"].is_object()) {
        auto& ad = j["admin"];
        if (ad.contains("groups") && ad["groups"].is_object()) {
            a.groups.clear();
            for (auto& [name, g] : ad["groups"].items()) {
                if (!g.is_object()) continue;
                AdminGroup grp;
                if (g.contains("inherits") && g["inherits"].is_array())
                    for (auto& t : g["inherits"]) if (t.is_string()) grp.inherits.push_back(t.get<std::string>());
                if (g.contains("permissions") && g["permissions"].is_array())
                    for (auto& t : g["permissions"]) if (t.is_string()) grp.permissions.push_back(t.get<std::string>());
                a.groups[name] = grp;
            }
        }
        if (ad.contains("principals") && ad["principals"].is_object())
            for (auto& [id, g] : ad["principals"].items())
                if (g.is_string()) a.principals[id] = g.get<std::string>();
        if (ad.contains("logins") && ad["logins"].is_array())
            for (auto& l : ad["logins"])
                if (l.is_object() && l.contains("group") && l["group"].is_string() && l.contains("secretSha256") && l["secretSha256"].is_string()) {
                    std::string h = l["secretSha256"].get<std::string>();
                    if (h.size() != 64) {
                        if (error) *error = "admin.logins: secretSha256 precisa ser o SHA-256 em hexadecimal (64 caracteres)";
                        continue;
                    }
                    a.logins.push_back({l["group"].get<std::string>(), h});
                }
        if (ad.contains("bansFile") && ad["bansFile"].is_string()) a.bansFile = ad["bansFile"].get<std::string>();
        if (ad.contains("auditFile") && ad["auditFile"].is_string()) a.auditFile = ad["auditFile"].get<std::string>();
    }
    for (auto& n : c.admins) // compatibilidade com a lista antiga
        if (!a.principals.count("name:" + n)) a.principals["name:" + n] = "admin";
    for (auto& [id, g] : a.principals)
        if (!a.groups.count(g) && error) *error = "admin.principals: grupo \"" + g + "\" não existe";
    if (j.contains("convars") && j["convars"].is_object())
        for (auto& [k, v] : j["convars"].items()) c.convars[k] = v.is_string() ? v.get<std::string>() : v.dump();
    if (j.contains("game") && j["game"].is_object())
        for (auto& [k, v] : j["game"].items()) {
            std::string s = v.is_string() ? v.get<std::string>() : v.is_boolean() ? (v.get<bool>() ? "1" : "0") : v.dump();
            if (k.find_first_of("=\n\"") == std::string::npos && s.find_first_of("\n\"") == std::string::npos) c.game[k] = s;
        }
    str("accountsFile", c.accountsFile);
    if (j.contains("platform") && j["platform"].is_boolean()) c.platform = j["platform"].get<bool>();
    str("kvpDir", c.kvpDir);
    num("saveIntervalSeconds", c.saveIntervalSeconds, 5, 3600);
    if (j.contains("requireLicense") && j["requireLicense"].is_boolean()) c.requireLicense = j["requireLicense"].get<bool>();
    num("maxCharacters", c.maxCharacters, 1, 50);
    num("startMoney", c.startMoney, 0, 1e12);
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
    // OneSync: "onesync": true (padrões) ou {"enabled": true, "radius": 300, "bytesPerSecond": 32000, ...}
    if (j.contains("onesync") && j["onesync"].is_boolean()) c.onesync.enabled = j["onesync"].get<bool>();
    if (j.contains("onesync") && j["onesync"].is_object()) {
        auto& oj = j["onesync"];
        auto& os = c.onesync;
        auto onum = [&](const char* k, auto& v, double lo, double hi) {
            if (oj.contains(k) && oj[k].is_number()) v = (std::remove_reference_t<decltype(v)>)std::clamp(oj[k].get<double>(), lo, hi);
        };
        os.enabled = !oj.contains("enabled") || (oj["enabled"].is_boolean() && oj["enabled"].get<bool>());
        onum("radius", os.radius, 10, 5000);
        onum("hysteresis", os.hysteresis, 0, 500);
        onum("nearRadius", os.nearRadius, 1, 5000);
        onum("ownerKeepRadius", os.ownerKeepRadius, 5, 5000);
        onum("createRadius", os.createRadius, 1, 1000);
        onum("claimRadius", os.claimRadius, 1, 100);
        onum("maxSpeed", os.maxSpeed, 1, 1000);
        onum("bytesPerSecond", os.bytesPerSecond, 1000, 1000000);
        onum("maxPerPlayer", os.maxPerPlayer, 0, 1000);
        onum("maxEntities", os.maxEntities, 0, 30000);
        onum("maxScope", os.maxScope, 1, 2000);
        onum("orphanSeconds", os.orphanSeconds, 1, 86400);
        onum("migrateDwellMs", os.migrateDwellMs, 0, 60000);
    }
    // Sync v2 (servidor autoritativo): "sync": 2 ou {"version": 2, "footSpeed": 15, ...}. Liga o OneSync.
    if (j.contains("sync") && j["sync"].is_number()) c.sync.version = std::clamp(j["sync"].get<int>(), 1, 2);
    if (j.contains("sync") && j["sync"].is_object()) {
        auto& sj = j["sync"];
        auto& sc = c.sync;
        auto snum = [&](const char* k, auto& v, double lo, double hi) {
            if (sj.contains(k) && sj[k].is_number()) v = (std::remove_reference_t<decltype(v)>)std::clamp(sj[k].get<double>(), lo, hi);
        };
        sc.version = sj.contains("version") && sj["version"].is_number() ? std::clamp(sj["version"].get<int>(), 1, 2) : 2;
        snum("footSpeed", sc.footSpeed, 1, 1000);
        snum("climbSpeed", sc.climbSpeed, 1, 1000);
        snum("fallSpeed", sc.fallSpeed, 1, 1000);
        snum("vehicleSpeed", sc.vehicleSpeed, 1, 1000);
        snum("slack", sc.slack, 0, 100);
        snum("boundXY", sc.boundXY, 100, 1000000);
        snum("minZ", sc.minZ, -100000, 0);
        snum("voidZ", sc.voidZ, -100000, 0);
        snum("voidRescueXY", sc.voidRescueXY, 0, 100000);
        snum("voidRespawnMs", sc.voidRespawnMs, 500, 600000);
        snum("maxCorrections", sc.maxCorrections, 0, 1000);
        snum("maxStuckRespawns", sc.maxStuckRespawns, 0, 100);
        snum("maxZ", sc.maxZ, 0, 100000);
        snum("maxStatesPerSecond", sc.maxStatesPerSecond, 5, 1000);
        snum("teleportGraceMs", sc.teleportGraceMs, 100, 60000);
        snum("correctionMs", sc.correctionMs, 20, 10000);
        snum("kickViolations", sc.kickViolations, 0, 100000);
        snum("seatRadius", sc.seatRadius, 1, 100);
        snum("seatLeash", sc.seatLeash, 1, 1000);
        if (sj.contains("clientBags") && sj["clientBags"].is_boolean()) sc.clientBags = sj["clientBags"].get<bool>();
        if (sj.contains("tickRate") && sj["tickRate"].is_number()) c.tickRate = std::clamp(sj["tickRate"].get<int>(), 5, 120);
    }
    if (c.sync.enabled()) {
        c.onesync.enabled = true; // veículos são entidades do servidor (OneSync) no v2
        c.onesync.maxSpeed = std::max(c.onesync.maxSpeed, c.sync.vehicleSpeed);
        c.tickRate = std::clamp(c.tickRate, 5, 60);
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
    if (master_.joinable()) master_.join();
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
    sync_ = onesync::World(cfg.onesync);
    auth_ = authority::Authority(cfg.sync);
    if (cfg.sync.enabled()) {
        sync_.visible = [this](uint16_t player, uint16_t ent) { return auth_.bucketOf(player) == auth_.bucketOfEntity(ent); };
        log("sync v2 ligado: servidor autoritativo, " + std::to_string(cfg.tickRate) + " ticks/s, a pé " +
            std::to_string((int)cfg.sync.footSpeed) + " m/s, veículo " + std::to_string((int)cfg.sync.vehicleSpeed) + " m/s");
    }
    if (cfg.onesync.enabled) log("OneSync ligado: raio " + std::to_string((int)cfg.onesync.radius) + " m, orcamento " + std::to_string(cfg.onesync.bytesPerSecond) + " B/s por jogador");
    if (!udp_.open(cfg.port, err)) return false;
    std::string tcpErr;
    if (tcp_.open(udp_.localPort(), &tcpErr)) {
        http_ = std::thread([this] { httpLoop(); });
    } else {
        log("aviso: " + tcpErr + " — o launcher não vai conseguir ver o status deste servidor");
    }
    startedAt_ = nowMs();
    nextTick_ = startedAt_;
    nextSave_ = startedAt_ + cfg.saveIntervalSeconds * 1000LL;
    {
        std::string aerr;
        accounts_.maxCharacters = cfg.maxCharacters;
        accounts_.startMoney = cfg.startMoney;
        if (!accounts_.open(cfg.accountsFile, &aerr)) {
            if (err) *err = "contas: " + aerr;
            return false; // não sobrescreve um banco estragado
        }
        if (!aerr.empty()) log("aviso: " + aerr);
        log("contas: " + std::to_string(accounts_.accountCount()) + " em " + (cfg.accountsFile.empty() ? "(memória)" : cfg.accountsFile));
    }
    {
        AdminConfig ac = cfg.admin;
        for (auto& n : cfg.admins) // lista antiga "admins": nome -> grupo admin (também para Config montada em código)
            if (!ac.principals.count("name:" + n)) ac.principals["name:" + n] = "admin";
        admin_.configure(ac);
    }
    if (std::string e = admin_.loadBans(); !e.empty()) log("aviso: " + e);
    if (!cfg.admin.password.empty()) log("senha do servidor ativa");
    if (cfg.admin.whitelistEnabled) log("whitelist ativa (" + std::to_string(cfg.admin.whitelist.size()) + " identificadores)");
    if (!cfg.master.empty()) master_ = std::thread([this] { masterLoop(); });
    {
        std::lock_guard lk(m_);
        res_ = std::make_unique<ResourceManager>(*this, cfg.resourcesDir, [this](const std::string& s) { log(s); });
        log(res_->refresh());
        res_->tick(startedAt_);
        for (auto& name : cfg.resources) {
            std::string e;
            // ao ligar: só inicia (um recurso que já subiu como dependência de outro não é parado e iniciado de novo)
            if (!res_->start(name, &e)) log("erro: " + e);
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
    recarregarVersao(now);
    if (now >= nextTick_) {
        tick();
        nextTick_ += 1000 / cfg_.tickRate;
        if (now - nextTick_ > 1000) nextTick_ = now; // ficou muito para trás (máquina travou): não tenta compensar
    }
}

// v124c: a cada 5 s confere se o server.json mudou; se mudou, lê de novo só o "requiredClient" (versão do cliente
// que pode entrar). Assim uma atualização do multiSIX não obriga a reiniciar o servidor.
void Server::recarregarVersao(int64_t now) {
    if (cfgPath_.empty() || now < cfgCheckAt_) return;
    cfgCheckAt_ = now + 5000;
    std::error_code ec;
    // v169: arquivo "reiniciar.txt" ao lado do server.json = fecha sozinho (o LIGAR-SERVIDOR.bat liga de novo,
    // já com o leonida-server novo). Assim uma atualização entra sem ninguém mexer no console.
    {
        auto flag = std::filesystem::path(cfgPath_).parent_path() / "reiniciar.txt";
        if (std::filesystem::exists(flag, ec)) {
            std::filesystem::remove(flag, ec);
            log("reiniciar.txt encontrado: servidor fechando para reiniciar");
            stopping_ = true;
            return;
        }
    }
    auto t = std::filesystem::last_write_time(cfgPath_, ec);
    if (ec) return;
    long long stamp = (long long)t.time_since_epoch().count();
    if (cfgStamp_ == 0) { cfgStamp_ = stamp; return; }
    if (stamp == cfgStamp_) return;
    cfgStamp_ = stamp;
    std::ifstream in(cfgPath_, std::ios::binary);
    std::string text((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
    nlohmann::json j = nlohmann::json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_object() || !j.contains("requiredClient") || !j["requiredClient"].is_string()) return;
    std::string novo = clientBuildOf(j["requiredClient"].get<std::string>());
    if (novo == cfg_.requiredClient) return;
    log("config: versao do cliente exigida trocou de " + (cfg_.requiredClient.empty() ? std::string("(nenhuma)") : cfg_.requiredClient) +
         " para " + (novo.empty() ? std::string("(nenhuma)") : novo) + " (" + cfgPath_ + " mudou; sem reiniciar)");
    cfg_.requiredClient = novo;
}

void Server::run(const std::atomic<bool>& stop) {
    while (!stop && !stopping_) step(50);
}

void Server::shutdown(const std::string& reason) {
    std::lock_guard lk(m_);
    if (res_) res_->stopAll();
    std::string serr;
    if (!saveAll(&serr)) log("erro ao salvar contas: " + serr);
    for (auto& [id, c] : clients_)
        if (!c.bot) sendBye(c.addr, c.token, reason);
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
            std::string ext;
            bool hasExt = false;
            if (b.left() >= 1) { // extensão opcional (clientes novos); clientes antigos param aqui
                ext = b.str8();
                hasExt = b.ok() && ext.size() <= kMaxExt;
            }
            c->echoTime = ct;
            c->echoAt = now;
            c->rtt = rtt;
            if (ack > c->ackTick && ack <= tick_) c->ackTick = ack;
            p.flags &= 0x0FFF; // os 4 bits altos são do servidor (tipo de entidade)
            if (cfg_.sync.enabled()) { // v2: o State é uma proposta; o servidor confere e só então aceita
                float vp[3];
                auto* pa = auth_.get(c->id);
                // cliente v2 diz "a pé" (bit0 apagado): libera o assento e o "sendo dirigido" já (não espera o OneSync)
                if (c->v2 && pa && pa->c.vehicle != lvnet::sync2::kNoVehicle && !(p.flags & 1)) {
                    uint16_t veh = auth_.unseat(c->id);
                    v2Unseated(c->id, veh);
                }
                bool hasVp = pa && pa->c.vehicle != lvnet::sync2::kNoVehicle && vehiclePos(pa->c.vehicle, vp);
                auto mv = auth_.propose(c->id, p, ct, now, hasVp ? vp : nullptr);
                if (auth_.shouldKick(c->id)) {
                    removeClient(c->id, std::string("Movimento inválido (") + authority::moveName(mv) + ")", true);
                    return;
                }
                if (mv != authority::Move::Ok) break;
                c->state = p;
                c->hasState = true;
                c->lastStateAt = now;
                c->posHist.push_back({now, {p.x, p.y, p.z}});
                while (!c->posHist.empty() && now - c->posHist.front().first > 1500) c->posHist.pop_front();
                if (hasExt) {
                    c->ext = std::move(ext);
                    c->extCapable = true;
                }
                break;
            }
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
            c->posHist.push_back({now, {p.x, p.y, p.z}});
            while (!c->posHist.empty() && now - c->posHist.front().first > 1500) c->posHist.pop_front();
            if (hasExt) {
                c->ext = std::move(ext);
                c->extCapable = true;
            }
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
            text.erase(std::remove_if(text.begin(), text.end(), [](char ch) { return (unsigned char)ch < 0x20; }), text.end());
            truncateUtf8(text, kMaxChatBytes);
            if (text.empty()) break;
            if (!chatAllowed(*c, now)) {
                if (!c->chatWarned) sendChatTo(c->id, "Calma: muitas mensagens seguidas, espere um pouco.");
                c->chatWarned = true; // um aviso só por rajada
                break;
            }
            c->chatWarned = false;
            uint16_t src = c->id;
            std::string author = c->name;
            if (text[0] == '/') { // comando de admin ou de script (RegisterCommand)
                std::string verb = text.substr(1, text.find(' ') == std::string::npos ? std::string::npos : text.find(' ') - 1);
                for (auto& ch : verb) ch = (char)std::tolower((unsigned char)ch);
                bool secret = verb == "login" || verb == "password" || verb == "senha";
                log(author + " usou " + (secret ? "/" + verb + " ***" : text));
                bool handled = false;
                std::string out = adminCommand(src, text.substr(1), &handled);
                if (handled) {
                    if (!out.empty() && clients_.count(src)) sendChatTo(src, out);
                    if (!clients_.count(src)) return;
                    break;
                }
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
            if (++c->eventsThisSecond > (name == "__sixm:big" ? 120 : 60)) break; // flood (pedaços de evento grande contam menos)
            json a = json::parse(args, nullptr, false);
            if (a.is_discarded()) break;
            if (!a.is_array()) a = json::array({a});
            uint16_t src = c->id;
            if (name == "__lv:void") { // v109: o cliente caiu do mapa e pede para renascer
                auto* pa = auth_.get(src);
                bool below = auth_.inVoid(c->state.z) || (pa && pa->has && auth_.inVoid(pa->c.pos[2]));
                if (below && now - c->voidAskAt >= 3000) rescuePlayer(src, "pediu para sair do limbo");
                break;
            }
            if (name.rfind("__v2:", 0) == 0) {
                if (cfg_.sync.enabled()) v2Event(*c, name, a);
                break;
            }
            if (name == "__sixm:big") { // v169: [id, parte, total, nome, pedaço] -> evento inteiro (até 64 KB)
                if (a.size() != 5 || !a[0].is_number_integer() || !a[1].is_number_integer() || !a[2].is_number_integer() || !a[3].is_string() || !a[4].is_string()) break;
                int64_t bid = a[0].get<int64_t>();
                int part = a[1].get<int>(), total = a[2].get<int>();
                if (total < 2 || total > 56 || part < 0 || part >= total || a[4].get_ref<const std::string&>().size() > 7000) break;
                auto& slot = c->bigIn[bid];
                if (std::get<2>(slot).empty()) slot = {a[3].get<std::string>(), total, std::vector<std::string>((size_t)total)};
                if (std::get<1>(slot) != total || std::get<0>(slot) != a[3].get<std::string>()) { c->bigIn.erase(bid); break; }
                std::get<2>(slot)[(size_t)part] = a[4].get<std::string>();
                if (c->bigIn.size() > 4) c->bigIn.erase(c->bigIn.begin());
                bool done = true;
                for (auto& p : std::get<2>(slot)) done = done && !p.empty();
                if (!done) break;
                std::string whole;
                for (auto& p : std::get<2>(slot)) whole += p;
                name = std::get<0>(slot);
                c->bigIn.erase(bid);
                a = json::parse(whole, nullptr, false);
                if (a.is_discarded()) break;
                if (!a.is_array()) a = json::array({a});
                if (name.rfind("__", 0) == 0) break; // nada interno chega em pedaços
            }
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
        case Msg::Account: {
            uint16_t rid = b.u16();
            uint8_t op = b.u8();
            std::string body = b.str16();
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
            handleAccount(*c, op, body);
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
        default:
            if ((uint8_t)type == lvnet::sync2::kMsgHello) {
                uint8_t proto = b.u8();
                if (b.ok() && cfg_.sync.enabled()) v2Hello(*c, proto);
                break;
            }
            if (cfg_.onesync.enabled && lvnet::sync::isSyncMsg((uint8_t)type)) sync_.onMessage(c->id, (uint8_t)type, b, now);
            break;
        }
    }
}

void Server::handleHello(const Address& from, Reader& r) {
    uint32_t nonce = r.u32();
    std::string name = r.str8(), version = r.str8();
    if (!r.ok()) return;
    std::string license = r.left() > 0 ? r.str8() : std::string(); // clientes antigos não mandam
    if (!r.ok()) return;
    std::string password = r.left() > 0 ? r.str8() : std::string(); // campo opcional (clientes antigos não mandam)
    if (!r.ok()) password.clear();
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
    if (!cfg_.requiredClient.empty() && clientBuildOf(version) != cfg_.requiredClient)
        return reject(clientVersionMessage(version, cfg_.requiredClient));
    std::string clean = sanitizeName(name);
    if (clean.empty()) return reject("Nome inválido (use 3 a 20 letras, números, espaço, - ou _)");
    if (!license.empty() && !isValidLicense(license)) return reject("Licença inválida (apague o arquivo de licença do launcher)");
    if (license.empty() && cfg_.requireLicense) return reject("Este servidor exige a licença do launcher (atualize o launcher)");
    if (!license.empty())
        for (auto& [id, c] : clients_)
            if (c.license == license) return reject("Esta licença já está conectada no servidor");
    std::string ipOnly = from.str().substr(0, from.str().rfind(':'));
    std::vector<std::string> ids{"ip:" + ipOnly, "name:" + clean};
    if (!license.empty()) ids.push_back("license:" + AccountStore::keyOf(license));
    int64_t unixNow = (int64_t)time(nullptr);
    if (const Ban* b = admin_.findBan(ids, unixNow))
        return reject("Você está banido: " + (b->reason.empty() ? std::string("sem motivo") : b->reason) +
                      (b->expires ? " (falta " + formatDuration(b->expires - unixNow) + ")" : " (permanente)"));
    if (!admin_.whitelisted(ids)) return reject("Este servidor usa whitelist e você não está nela");
    if (!admin_.config().password.empty()) {
        auto& bad = badPassword_[from.ip];
        int64_t now = nowMs();
        if (now - bad.second > 60000) bad = {0, now};
        if (bad.first >= 5) return reject("Muitas senhas erradas; espere 1 minuto");
        if (!admin_.passwordOk(password)) {
            if (++bad.first == 5) admin_.audit("servidor", "senha-bloqueio", ipOnly + " errou a senha 5 vezes");
            return reject(password.empty() ? "Este servidor pede senha" : "Senha errada");
        }
        if (badPassword_.size() > 4096) badPassword_.clear();
    }
    if (Platform* pf = res_ ? res_->platform() : nullptr) { // deferrals (playerConnecting)
        std::string why;
        auto g = pf->connecting(from, nonce, clean, ids, why);
        if (g == Platform::Gate::Reject) return reject(why);
        if (g == Platform::Gate::Wait) { // o cliente manda o Hello de novo a cada 500 ms; cada um recebe o texto atual
            if (why.empty()) why = "Conectando...";
            if (why.size() > 1000) why.resize(1000);
            Writer w(why.size() + 32);
            writeHeader(w, 0);
            size_t at = beginMsg(w, Msg::Connecting);
            w.u32(nonce);
            w.str16(why);
            endMsg(w, at);
            udp_.send(from, w.data(), (int)w.size());
            return;
        }
    }
    if ((int)humanCount() >= cfg_.maxPlayers) return reject("Servidor cheio (" + std::to_string(cfg_.maxPlayers) + " jogadores)"); // bots não ocupam vaga
    uint16_t id = 1;
    while (clients_.count(id)) id++;
    if (id >= bots::kFirstId) return reject("Servidor cheio"); // ids do topo são dos bots: jogador nunca herda id de bot
    Client c;
    c.addr = from;
    c.id = id;
    c.nonce = nonce;
    do {
        rng_ ^= rng_ << 13; rng_ ^= rng_ >> 7; rng_ ^= rng_ << 17;
        c.token = (uint32_t)rng_;
    } while (c.token == 0);
    c.name = uniqueName(clean);
    c.license = license;
    if (!license.empty()) accounts_.login(license, c.name);
    c.lastRecv = c.joinedAt = nowMs();
    auto& ref = clients_[id] = std::move(c);
    combat_.join(id, ref.joinedAt);
    auth_.join(id, ref.joinedAt);
    sendWelcome(ref);
    log(ref.name + " entrou (id " + std::to_string(id) + ", " + from.str() + ", cliente " + version + ") · " +
        std::to_string(clients_.size()) + "/" + std::to_string(cfg_.maxPlayers));
    broadcastChat(kServerId, ref.name + " entrou no servidor");
    if (!cfg_.game.empty()) { // config do dono (server.json "game") antes de tudo
        json lista = json::array();
        for (auto& [k, v] : cfg_.game) lista.push_back(k + "=" + v);
        sendEventTo(id, "__lv:config", lista.dump());
    }
    SpawnPoint sp;
    if (res_->randomSpawn(sp)) teleportPlayer(id, sp.x, sp.y, sp.z, sp.heading);
    sendEventTo(id, "__lv:resources", json::array({res_->revision()}).dump());
    sendEventTo(id, "__lv:voice", json::array({{{"enabled", cfg_.voiceEnabled}, {"ranges", cfg_.voiceRanges}}}).dump());
    if (Platform* pf = res_->platform()) pf->onJoin(id);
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
    if (c.bot) return; // bot do servidor: sem rede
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

// Balde de fichas: kChatBurst mensagens seguidas, depois uma a cada kChatRefillMs.
bool Server::chatAllowed(Client& c, int64_t now) {
    if (c.chatRefillAt == 0) c.chatRefillAt = now, c.chatTokens = cfg_.chatBurst;
    double gained = double(now - c.chatRefillAt) / cfg_.chatRefillMs;
    c.chatTokens = std::min<double>(cfg_.chatBurst, c.chatTokens + gained);
    c.chatRefillAt = now;
    if (c.chatTokens < 1.0) return false;
    c.chatTokens -= 1.0;
    return true;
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
    admin_.clearExtraPrincipal("player." + std::to_string(id));
    persistClient(it->second);
    if (it->second.charId && !cfg_.accountsFile.empty()) {
        std::string serr;
        if (!accounts_.flush(&serr)) log("erro ao salvar contas: " + serr);
    }
    const bool wasBot = it->second.bot;
    if (notify && !wasBot) sendBye(it->second.addr, it->second.token, reason);
    if (res_ && !wasBot) res_->trigger("playerDropped", json::array({reason}), id); // GetPlayerName ainda funciona aqui
    if (res_ && wasBot) res_->trigger("sixm:botRemoved", json::array({id}), id);   // recursos limpam o que guardaram do bot
    it = clients_.find(id);
    if (it == clients_.end()) return;
    clients_.erase(it);
    if (Platform* pf = res_ ? res_->platform() : nullptr) pf->onDrop(id);
    combat_.leave(id);
    if (uint16_t veh = auth_.leave(id); veh != lvnet::sync2::kNoVehicle) v2Unseated(id, veh);
    sync_.playerLeft(id);
    log(name + " saiu (" + reason + ") · " + std::to_string(clients_.size()) + "/" + std::to_string(cfg_.maxPlayers));
    if (!wasBot) broadcastChat(kServerId, name + " saiu do servidor");
}

void Server::tick() {
    tick_++;
    int64_t now = nowMs();
    std::vector<uint16_t> dead;
    for (auto& [id, c] : clients_)
        if (now - c.lastRecv > cfg_.timeoutSeconds * 1000LL) dead.push_back(id);
    for (auto id : dead) removeClient(id, "tempo esgotado (conexão perdida)", false);
    if (now >= nextSave_) {
        nextSave_ = now + cfg_.saveIntervalSeconds * 1000LL;
        std::string serr;
        if (!saveAll(&serr)) log("erro ao salvar contas: " + serr);
    }
    botsTick(now); // bots do servidor andam antes do combate e do snapshot
    combatTick(now);
    if (cfg_.sync.enabled()) v2Tick(now);
    voidTick(now);
    std::map<uint16_t, uint64_t> snapBytes;
    for (auto& [id, c] : clients_) {
        uint64_t before = c.bytesOut;
        sendSnapshot(c);
        snapBytes[id] = c.bytesOut - before;
    }
    if (cfg_.onesync.enabled) onesyncTick(now, snapBytes);
    for (auto& [id, c] : clients_) sendVitals(c, now);
    for (auto& [id, v] : combat_.all()) v.dirty = false;
}

// OneSync: posições dos jogadores, posse/migração, e um pacote Sync por cliente dentro do orçamento
// (orçamento do tick = bytesPerSecond / tickRate menos o que o snapshot dos jogadores já usou).
void Server::onesyncTick(int64_t now, const std::map<uint16_t, uint64_t>& snapBytes) {
    std::map<uint16_t, onesync::Player> players;
    for (auto& [id, c] : clients_)
        if (c.hasState && !c.bot) players[id] = {c.state.x, c.state.y, c.state.z}; // bot não simula entidades
    sync_.setPlayers(std::move(players));
    sync_.update(now);
    const int64_t perTick = cfg_.onesync.bytesPerSecond / std::max(1, cfg_.tickRate);
    for (auto& [id, c] : clients_) {
        if (c.bot || !sync_.enabledFor(id)) continue;
        auto sb = snapBytes.find(id);
        int64_t left = perTick - (sb == snapBytes.end() ? 0 : (int64_t)sb->second);
        Writer w(kMaxPacket + 16);
        writeHeader(w, c.token);
        if (!sync_.build(id, tick_, (size_t)std::max<int64_t>(left, 0), w)) continue;
        c.bytesOut += w.size();
        sync_.stats.bytes += w.size();
        udp_.send(c.addr, w.data(), (int)w.size());
    }
}

void Server::sendSnapshot(Client& c) {
    if (c.bot) return; // bot do servidor: sem rede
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
    size_t nearPlayers = 0;
    if (c.hasState) {
        float r2 = cfg_.cullRadius * cfg_.cullRadius;
        auto dist2 = [&](float x, float y, float z) {
            float dx = x - c.state.x, dy = y - c.state.y, dz = z - c.state.z;
            return dx * dx + dy * dy + dz * dz;
        };
        for (auto& [id, o] : clients_) {
            if (id == c.id || !o.hasState || !auth_.sameBucket(c.id, id)) continue;
            float d2 = dist2(o.state.x, o.state.y, o.state.z);
            if (d2 <= r2) near.push_back({d2, id, true});
        }
        size_t players = near.size();
        uint32_t myBucket = auth_.bucketOf(c.id);
        for (auto& [id, e] : world_) {
            if (auth_.bucketOfEntity(id) != myBucket) continue;
            float d2 = dist2(e.x, e.y, e.z);
            if (d2 <= r2) near.push_back({d2, id, false});
        }
        std::sort(near.begin(), near.begin() + players, [](auto& a, auto& b) { return a.d2 < b.d2; });
        std::sort(near.begin() + players, near.end(), [](auto& a, auto& b) { return a.d2 < b.d2; });
        if ((int)near.size() > cfg_.maxEntitiesPerPlayer) near.resize(cfg_.maxEntitiesPerPlayer);
        nearPlayers = std::min(players, near.size());
    }

    // taxa adaptativa: de quantos em quantos snapshots cada jogador é atualizado para este cliente
    // (potências de 2, com fase pelo id para espalhar a carga entre os snapshots)
    const bool adaptive = cfg_.rateBudget > 0;
    int crowd = 1;
    auto intervalOf = [&](size_t i, float d2, int mult) {
        if (!adaptive || (int)i < cfg_.alwaysNearest) return 1;
        float n2 = cfg_.nearRadius * cfg_.nearRadius;
        int tier = d2 <= n2 ? 1 : d2 <= 4 * n2 ? 2 : 4;
        return std::min(tier * mult, 8);
    };
    for (; adaptive && crowd < 8; crowd *= 2) {
        float load = 0;
        for (size_t i = 0; i < nearPlayers; i++) load += 1.f / (float)intervalOf(i, near[i].d2, crowd);
        if (load <= cfg_.rateBudget) break;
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
    for (size_t ci = 0; ci < near.size(); ci++) {
        auto& cand = near[ci];
        EntityState cur;
        if (cand.player) {
            const Client& o = clients_.at(cand.id);
            cur = EntityState::from(o.state, o.name);
            cur.flags = withKind(cur.flags, EntityKind::Player);
            if (c.extCapable) cur.ext = o.ext;
            if (adaptive) {
                // Fora da vez o cliente continua com o último movimento que mandamos (não com o do baseline, que
                // pode ser mais velho e faria o jogador voltar para trás); o delta só reenvia se ainda não foi confirmado.
                int k = intervalOf(ci, cand.d2, crowd);
                auto last = c.rateLast.find(cand.id);
                if (k > 1 && last != c.rateLast.end() && (tick_ + cand.id) % (uint32_t)k != 0) {
                    const EntityState& l = last->second;
                    cur.x = l.x, cur.y = l.y, cur.z = l.z, cur.heading = l.heading;
                    cur.vx = l.vx, cur.vy = l.vy, cur.vz = l.vz;
                    cur.ext = l.ext;
                } else {
                    c.rateLast[cand.id] = cur;
                }
            }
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
        if (w.size() + 48 + cur.ext.size() + (b ? 0 : cur.name.size()) > budget) { // sem espaço: fica como estava no baseline (se existia)
            if (b) sent[cand.id] = *b;
            continue;
        }
        if (writeEntityDelta(w, cand.id, b, cur, c.extCapable)) count++;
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
    std::erase_if(c.rateLast, [&](const auto& kv) { return !inScope.count(kv.first); });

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

bool Server::deleteEntity(uint16_t id) {
    if (Platform* pf = res_ ? res_->platform() : nullptr) pf->onEntityDeleted(id);
    auth_.dropBag("entity:" + std::to_string(id));
    return world_.erase(id) > 0; // assentos: v2Tick vê que o veículo sumiu e faz todos descerem
}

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
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end()) return;
    Client& c = it->second;
    c.state.x = x, c.state.y = y, c.state.z = z, c.state.heading = heading;
    c.hasState = true;
    c.lastStateAt = nowMs();
    c.teleportGraceUntil = c.lastStateAt + 3000; // o cliente ainda manda posições antigas até processar o teleporte
    auth_.teleport(id, x, y, z, heading, c.lastStateAt);
    sendEventTo(id, "__lv:teleport", json::array({x, y, z, heading}).dump());
}

void Server::relayVoice(Client& from, uint16_t seq, uint8_t range, const uint8_t* data, int n) {
    float maxR = 0;
    for (float r : cfg_.voiceRanges) maxR = std::max(maxR, r);
    float r = std::min((float)range, maxR); // o cliente não consegue falar mais longe que o maior alcance do servidor
    if (r <= 0 || !from.hasState) return;
    float r2 = r * r;
    bool radio = from.radioTalk && from.radioCh > 0;
    for (auto& [id, to] : clients_) {
        if (id == from.id || to.bot || !to.hasState) continue;
        bool peloRadio = radio && to.radioCh == from.radioCh;
        if (!peloRadio && !auth_.sameBucket(from.id, id)) continue;
        float dx = to.state.x - from.state.x, dy = to.state.y - from.state.y, dz = to.state.z - from.state.z;
        if (!peloRadio && dx * dx + dy * dy + dz * dz > r2) continue; // só quem está perto ouve (e só para quem está perto o servidor gasta banda)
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

bool Server::setRadio(uint16_t id, int channel, int talking) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end() || it->second.bot) return false;
    Client& c = it->second;
    if (channel < 0) channel = 0;
    bool falaAntes = c.radioTalk && c.radioCh > 0;
    int canalAntes = c.radioCh;
    c.radioCh = channel;
    if (talking >= 0) c.radioTalk = talking != 0;
    if (c.radioCh == 0) c.radioTalk = false;
    bool falaAgora = c.radioTalk && c.radioCh > 0;
    if (falaAntes != falaAgora || (falaAgora && canalAntes != c.radioCh)) {
        // avisa o canal antigo e o novo (quem ouve põe ou tira essa voz do ouvido)
        std::string on = json::array({id, falaAgora}).dump(), off = json::array({id, false}).dump();
        for (auto& [oid, o] : clients_) {
            if (oid == id || o.bot) continue;
            if (canalAntes > 0 && o.radioCh == canalAntes && canalAntes != c.radioCh) sendEventTo(oid, "__lv:radio", off);
            else if (c.radioCh > 0 && o.radioCh == c.radioCh) sendEventTo(oid, "__lv:radio", on);
            else if (falaAntes && canalAntes > 0 && o.radioCh == canalAntes) sendEventTo(oid, "__lv:radio", off);
        }
    }
    return true;
}

int Server::radioChannel(uint16_t id) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    return it == clients_.end() ? 0 : it->second.radioCh;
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
    if (s.target != combat::kNoTarget && t != clients_.end() && t->second.hasState && auth_.sameBucket(c.id, s.target)) {
        auto& ts = t->second.state;
        tp = {ts.x, ts.y, ts.z};
        tpp = &tp;
        // v178: compensação de atraso. O atirador mira no boneco que VÊ, que fica atrás da posição real (rtt +
        // interpolação + o boneco andando atrás do alvo: medido no jogo 10-20 m com bots correndo em círculo).
        // Usa a posição do alvo no último 1 s (+ rtt) que fica mais perto da reta do tiro.
        float dl = std::sqrt(s.dir.x * s.dir.x + s.dir.y * s.dir.y + s.dir.z * s.dir.z);
        if (dl > 1e-3f) {
            auto perp2 = [&](float x, float y, float z) {
                float tx = x - s.origin.x, ty = y - s.origin.y, tz = z - s.origin.z;
                float along = (tx * s.dir.x + ty * s.dir.y + tz * s.dir.z) / dl;
                if (along < 0) return 1e30f;
                return std::max(0.f, tx * tx + ty * ty + tz * tz - along * along);
            };
            float best = perp2(tp.x, tp.y, tp.z);
            int64_t janela = 1000 + std::clamp(c.rtt, 0, 500);
            for (auto& [when, pos] : t->second.posHist) {
                if (now - when > janela) continue;
                float d = perp2(pos[0], pos[1], pos[2]);
                if (d < best) best = d, tp = {pos[0], pos[1], pos[2]};
            }
        }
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
    botAfterDamage(args);
    if (r.verdict == Verdict::Kill) announceDeath(s.target, s.weapon);
}

void Server::announceDeath(uint16_t victim, uint32_t weapon) {
    auto* v = combat_.get(victim);
    if (!v) return;
    // v190: abate creditado a quem acertou por último (morte vinda do jogo da vítima): a arma é a do matador
    if (v->killer != combat::kNoTarget && v->killer != victim)
        if (auto* kv = combat_.get(v->killer); kv && kv->weapon != combat::kWeaponUnknown) weapon = kv->weapon;
    json args = json::array({victim, v->killer, weapon, combat_.settings().respawnMs});
    sendEventTo(0xFFFF, "__lv:death", args.dump());
    auto vn = clients_.count(victim) ? clients_[victim].name : std::string("?");
    if (v->killer != combat::kNoTarget && clients_.count(v->killer)) log(clients_[v->killer].name + " matou " + vn);
    else log(vn + " morreu");
    if (res_) res_->trigger("lv:playerDied", args, victim);
    // v190: como o recurso baseevents do FiveM (que lá o cliente manda): as bases (ZTK metas/missões/sobrevivência,
    // ESX, QBCore) contam abates por estes dois eventos. source = a vítima. Bot (vítima ou matador): não dispara
    // (abate em bot do campo de treino não conta em metas/missões/ranking).
    auto ehBot = [&](uint16_t id) { auto it = clients_.find(id); return it != clients_.end() && it->second.bot; };
    if (res_ && !ehBot(victim) && !(v->killer != combat::kNoTarget && ehBot(v->killer))) {
        auto pos = [&](uint16_t id) {
            auto it = clients_.find(id);
            if (it == clients_.end() || !it->second.hasState) return json::array({0, 0, 0});
            return json::array({it->second.state.x, it->second.state.y, it->second.state.z});
        };
        if (v->killer != combat::kNoTarget && v->killer != victim && clients_.count(v->killer)) {
            json data = {{"killertype", 1},      {"weaponhash", weapon},     {"killerinveh", false},
                         {"killervehseat", 0},   {"killervehname", ""},      {"killerpos", pos(v->killer)}};
            res_->trigger("baseevents:onPlayerKilled", json::array({v->killer, data}), victim);
        } else {
            res_->trigger("baseevents:onPlayerDied", json::array({-1, pos(victim)}), victim);
        }
    }
    botAfterDeath(victim, weapon);
}

void Server::combatTick(int64_t now) {
    std::vector<uint16_t> due;
    combat_.forDueRespawns(now, [&](uint16_t id) { due.push_back(id); });
    for (uint16_t id : due) {
        auto it = clients_.find(id);
        if (it == clients_.end()) { combat_.leave(id); continue; }
        Client& c = it->second;
        if (c.bot) { botRespawn(id); continue; } // bot renasce na casa dele e volta ao caminho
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
    if (c.bot) return;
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
    botAfterDamage(args);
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
    if (bool handled = false; true) {
        std::string out = adminCommand(0, line, &handled);
        if (handled) return out;
    }
    if (Platform* pf = res_ ? res_->platform() : nullptr) { // set/sets/setr/add_ace/add_principal/test_ace
        bool handled = false;
        std::string out = pf->console(line, &handled);
        if (handled) return out;
    }
    if (cmd == "help" || cmd == "ajuda")
        return "comandos do console:\n  start/stop/restart/ensure <recurso>\n  refresh (procura recursos novos)\n  resources (lista)\n  entities\n  save, accounts, money, give (contas)\n  adminhelp (administração)\n"
               "  e qualquer comando registrado por recursos (RegisterCommand)";
    if (cmd == "sync") return authorityJson();
    if (cmd == "bots") return botsStatus();
    if (cmd == "syncset") {
        auto sp = arg.find(' ');
        if (sp == std::string::npos) return "uso: syncset <chave> <valor>";
        return v2Set(arg.substr(0, sp), arg.substr(sp + 1));
    }
    if (cmd == "refresh") return res_->refresh();
    if (cmd == "save") return saveAll(&err) ? "contas salvas em " + cfg_.accountsFile : "erro: " + err;
    if (cmd == "accounts") return std::to_string(accounts_.accountCount()) + " contas em " + cfg_.accountsFile;
    if (cmd == "money" || cmd == "give") { // money <id> <+/-valor> | give <id> <item> <+/-qtd>
        std::istringstream in(arg);
        int pid = 0;
        std::string item;
        long long delta = 0;
        in >> pid;
        if (cmd == "give") in >> item;
        in >> delta;
        if (!in) return cmd == "money" ? "uso: money <id> <+/-valor>" : "uso: give <id> <item> <+/-qtd>";
        Character* ch = activeCharacter((uint16_t)pid);
        if (!ch) return "jogador sem personagem carregado";
        bool ok = cmd == "money" ? accounts_.addMoney(*ch, delta, &err) : accounts_.addItem(*ch, item, delta, &err);
        if (!ok) return "erro: " + err;
        return ch->name + ": dinheiro " + std::to_string(ch->money) +
               (cmd == "give" ? ", " + item + " x" + std::to_string(ch->inventory.count(item) ? ch->inventory[item] : 0) : "");
    }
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
    if (cfg_.onesync.enabled) {
        auto& st = sync_.stats;
        char b[320];
        snprintf(b, sizeof b, "  OneSync: %zu entidades · criadas %llu (recusadas %llu) · migracoes %llu · estados ok %llu recusados %llu · enviado %.1f KB\n",
                 sync_.ents.size(), (unsigned long long)st.created, (unsigned long long)st.denied, (unsigned long long)st.migrations,
                 (unsigned long long)st.statesOk, (unsigned long long)st.statesRejected, st.bytes / 1024.0);
        s += b;
    }
    return s;
}

bool Server::kick(uint16_t id, const std::string& reason) {
    std::lock_guard lk(m_);
    if (!clients_.count(id)) return false;
    std::string name = clients_[id].name;
    removeClient(id, reason.empty() ? "Expulso pelo administrador" : reason, true);
    admin_.audit("console", "kick", name + " (#" + std::to_string(id) + ")" + (reason.empty() ? "" : ": " + reason));
    return true;
}

void Server::say(const std::string& text) {
    std::lock_guard lk(m_);
    log("[servidor] " + text);
    admin_.audit("console", "say", text);
    broadcastChat(kServerId, text);
}

size_t Server::playerCount() { return humanCount(); } // bots do servidor não contam

std::string Server::infoJson() {
    std::lock_guard lk(m_);
    std::string tags;
    for (auto& t : cfg_.tags) tags += (tags.empty() ? "\"" : ",\"") + jsonEscape(t) + "\"";
    return "{\"name\":\"" + jsonEscape(cfg_.name) + "\",\"description\":\"" + jsonEscape(cfg_.description) +
           "\",\"players\":" + std::to_string(humanCount()) + ",\"maxPlayers\":" + std::to_string(cfg_.maxPlayers) +
           ",\"tags\":[" + tags + "],\"version\":\"" + jsonEscape(cfg_.version) + "\",\"website\":\"" + jsonEscape(cfg_.website) + "\",\"discord\":\"" + jsonEscape(cfg_.discord) +
           "\",\"protocol\":" + std::to_string(kProtocol) + ",\"clientVersion\":\"" + jsonEscape(cfg_.requiredClient) + "\"" +
           ",\"tickRate\":" + std::to_string(cfg_.tickRate) + ",\"resources\":" + std::to_string(res_ ? res_->revision() : 0) +
           ",\"password\":" + (admin_.config().password.empty() ? "false" : "true") + // o launcher pergunta a senha antes de abrir o jogo
           ",\"requireLicense\":" + (cfg_.requireLicense ? "true" : "false") +
           (cfg_.loadingScreenJson.empty() ? std::string() : ",\"loadingScreen\":" + cfg_.loadingScreenJson) + "}";
}

std::string Server::playersJson() {
    std::lock_guard lk(m_);
    std::string out = "[";
    for (auto& [id, c] : clients_) {
        if (c.bot) continue;
        if (out.size() > 1) out += ",";
        out += "{\"id\":" + std::to_string(id) + ",\"name\":\"" + jsonEscape(c.name) + "\",\"ping\":" + std::to_string(c.rtt) + "}";
    }
    return out + "]";
}

void Server::httpLoop() {
    while (!stopping_) {
        uint32_t ip = 0;
        intptr_t c = tcp_.accept(250, &ip);
        if (c < 0) continue;
        const uint8_t* b = (const uint8_t*)&ip; // ordem de rede
        std::string peer = ip ? std::to_string(b[0]) + "." + std::to_string(b[1]) + "." + std::to_string(b[2]) + "." + std::to_string(b[3]) : "";
        if (httpThreads_ >= 32) { // muitos downloads ao mesmo tempo
            tcpSendAll(c, "HTTP/1.0 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            tcpClose(c);
            continue;
        }
        httpThreads_++;
        std::thread([this, c, peer] {
            serveHttp(c, peer);
            httpThreads_--;
        }).detach();
    }
}

// ------------------------------------------------------------------ lista pública (leonida-master)

static std::string urlEnc(const std::string& s) {
    static const char* hex = "0123456789ABCDEF";
    std::string o;
    for (unsigned char c : s) {
        if (isalnum(c) || c == '-' || c == '_' || c == '.' || c == '~') o += (char)c;
        else { o += '%'; o += hex[c >> 4]; o += hex[c & 15]; }
    }
    return o;
}

std::string Server::heartbeatPath() {
    std::lock_guard lk(m_);
    std::string tags;
    for (auto& t : cfg_.tags) tags += (tags.empty() ? "" : ",") + t;
    int ping = 0, n = 0;
    for (auto& [id, c] : clients_)
        if (!c.bot) { ping += c.rtt; n++; }
    return "/heartbeat?port=" + std::to_string(udp_.localPort()) + "&name=" + urlEnc(cfg_.name) +
           "&players=" + std::to_string(n) + "&max=" + std::to_string(cfg_.maxPlayers) + "&tags=" + urlEnc(tags) +
           "&version=" + urlEnc(cfg_.version) + "&description=" + urlEnc(cfg_.description.substr(0, 200)) +
           "&ping=" + std::to_string(n ? ping / n : 0);
}

bool Server::sendHeartbeat() {
    std::string hp = cfg_.master;
    if (hp.rfind("http://", 0) == 0) hp = hp.substr(7);
    if (auto sl = hp.find('/'); sl != std::string::npos) hp.resize(sl);
    std::string host = hp;
    int port = 30110;
    if (auto c = hp.rfind(':'); c != std::string::npos) {
        host = hp.substr(0, c);
        port = std::atoi(hp.c_str() + c + 1);
    }
    Address a;
    if (host.empty() || port < 1 || port > 65535 || !Address::resolve(host, (uint16_t)port, a)) {
        if (lastHeartbeatCode_ != -1) log("lista pública: endereço do master inválido: " + cfg_.master);
        lastHeartbeatCode_ = -1;
        return false;
    }
    std::string body = httpGetPlain(a, heartbeatPath(), 8000, 4096);
    int code = body.find("\"ok\":true") != std::string::npos ? 200 : 0;
    if (code != lastHeartbeatCode_)
        log(code == 200 ? "lista pública: anunciado em " + cfg_.master
                        : "lista pública: o master " + cfg_.master + " recusou ou não respondeu (abra a porta TCP " +
                              std::to_string(udp_.localPort()) + " para ele conferir o info.json)");
    lastHeartbeatCode_ = code;
    return code == 200;
}

void Server::masterLoop() {
    int64_t next = 0;
    while (!stopping_) {
        if (nowMs() >= next) {
            next = nowMs() + (sendHeartbeat() ? 30000 : 60000);
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(250));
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

void Server::serveHttp(intptr_t c, const std::string& peer) {
    std::string reqHeaders, reqBody;
    std::string line = tcpReadRequest(c, 4000, &reqHeaders, &reqBody, 1u << 20); // corpo só serve ao SetHttpHandler
    std::string path;
    if (line.rfind("GET ", 0) == 0) path = line.substr(4, line.find(' ', 4) - 4);
    std::string anyPath; // qualquer método (POST/PUT...) só vai para SetHttpHandler
    if (size_t sp = line.find(' '); sp != std::string::npos) anyPath = line.substr(sp + 1, line.find(' ', sp + 1) - sp - 1);
    std::string body, status = "200 OK", type = "application/json; charset=utf-8";
    if (path == "/info.json") body = infoJson();
    else if (path == "/players.json") body = playersJson();
    else if (path == "/resources.json") body = resourcesJson();
    else if (path == "/convars.json") { // convars replicados (setr): o cliente aplica as sixm_* ao entrar
        std::lock_guard lk(m_);
        json cv = json::object();
        for (auto& k : cfg_.replicatedConvars)
            if (auto it = cfg_.convars.find(k); it != cfg_.convars.end()) cv[k] = it->second;
        body = cv.dump();
    }
    else if (Platform* pf = res_ ? res_->platform() : nullptr; pf && pf->httpWants(anyPath)) { // SetHttpHandler
        std::string method = line.substr(0, line.find(' '));
        tcpSendAll(c, pf->httpServe(method, anyPath, peer, reqHeaders, reqBody)); // o mutex do servidor não é travado aqui: a resposta vem do tick
        tcpClose(c);
        return;
    }
    else if (auto lf = cfg_.loadingFiles.find(path); lf != cfg_.loadingFiles.end()) {
        // arquivo da tela de carregamento citado no server.json (só os citados; nada mais da pasta)
        std::ifstream in(std::filesystem::u8path(lf->second), std::ios::binary);
        std::stringstream ss;
        ss << in.rdbuf();
        body = ss.str();
        type = contentTypeFor(path);
    } else if (path.rfind("/files/", 0) == 0) {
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

// ------------------------------------------------------------------ contas

Character* Server::activeCharacter(uint16_t player) {
    std::lock_guard lk(m_);
    auto it = clients_.find(player);
    if (it == clients_.end() || !it->second.charId) return nullptr;
    Account* a = accounts_.find(it->second.license);
    return a ? accounts_.character(*a, it->second.charId) : nullptr;
}

void Server::persistClient(Client& c) {
    if (!c.charId || !c.hasState) return;
    Account* a = accounts_.find(c.license);
    Character* ch = a ? accounts_.character(*a, c.charId) : nullptr;
    float cur[4] = {c.state.x, c.state.y, c.state.z, c.state.heading}, out[4];
    // v109: nunca salva abaixo de voidZ (caiu do mapa): fica a última posição boa, ou a que já estava salva
    if (ch && auth_.savePos(c.id, cur, out)) accounts_.savePosition(*ch, out[0], out[1], out[2], out[3]);
}

// v109: leva o jogador ao ponto de nascer (limbo, preso nas correções, pedido do cliente).
// Sem spawnpoint: a última posição boa que o servidor viu. Sem nenhuma das duas: não faz nada.
bool Server::rescuePlayer(uint16_t id, const char* why) {
    auto it = clients_.find(id);
    if (it == clients_.end()) return false;
    SpawnPoint sp;
    bool ok = res_ && res_->randomSpawn(sp);
    if (!ok) {
        auto* p = auth_.get(id);
        if (p && p->hasGood) sp = SpawnPoint{p->good[0], p->good[1], p->good[2], p->good[3]}, ok = true;
    }
    if (!ok) return false;
    log(it->second.name + ": " + why + " -> ponto de nascer " + std::to_string((int)sp.x) + " " + std::to_string((int)sp.y) + " " +
        std::to_string((int)sp.z));
    teleportPlayer(id, sp.x, sp.y, sp.z, sp.heading);
    it->second.voidAskAt = nowMs();
    return true;
}

void Server::voidTick(int64_t now) {
    std::vector<std::pair<uint16_t, const char*>> todo;
    for (auto& [id, c] : clients_) {
        if (!c.hasState || c.bot) continue;
        if (auth_.voidTick(id, c.state.z, now)) todo.push_back({id, "caiu do mapa (limbo)"});
        else if (auth_.takeStuck(id)) todo.push_back({id, "preso nas correcoes"});
    }
    for (auto& [id, why] : todo) rescuePlayer(id, why);
}

bool Server::saveAll(std::string* err) {
    std::lock_guard lk(m_);
    for (auto& [id, c] : clients_) persistClient(c);
    if (cfg_.accountsFile.empty()) return true;
    return accounts_.flush(err);
}

void Server::sendAccount(Client& c, uint8_t op, const json& reply) {
    std::string body = reply.dump();
    if (body.size() > 4000) body = json{{"ok", false}, {"error", "resposta grande demais"}}.dump();
    queueReliable(c, Msg::Account, [&](Writer& w) {
        w.u8(op);
        w.str16(body);
    });
}

void Server::handleAccount(Client& c, uint8_t op, const std::string& body) {
    auto fail = [&](const std::string& e) { sendAccount(c, op, json{{"ok", false}, {"error", e}}); };
    if (c.license.empty()) return fail("Sem licença: entre pelo launcher para ter conta e personagens");
    json in = json::parse(body.empty() ? "{}" : body, nullptr, false);
    if (in.is_discarded() || !in.is_object()) return fail("Pedido inválido");
    Account& a = accounts_.login(c.license, c.name);
    std::string err;
    switch ((AccountOp)op) {
    case AccountOp::List: {
        json list = json::array();
        for (auto& ch : a.characters) list.push_back(AccountStore::summary(ch));
        return sendAccount(c, op, json{{"ok", true}, {"characters", list}, {"max", accounts_.maxCharacters}, {"active", c.charId}});
    }
    case AccountOp::Create: {
        uint32_t model = in.contains("model") && in["model"].is_number_unsigned() ? in["model"].get<uint32_t>() : 0;
        Character* ch = accounts_.createCharacter(a, in.value("name", ""), model, &err);
        if (!ch) return fail(err);
        log(c.name + " criou o personagem \"" + ch->name + "\" (#" + std::to_string(ch->id) + ")");
        return sendAccount(c, op, json{{"ok", true}, {"character", AccountStore::toJson(*ch)}});
    }
    case AccountOp::Load: {
        uint32_t id = in.contains("id") && in["id"].is_number_unsigned() ? in["id"].get<uint32_t>() : 0;
        Character* ch = accounts_.character(a, id);
        if (!ch) return fail("Personagem não encontrado");
        persistClient(c); // salva o anterior antes de trocar
        c.charId = id;
        ch = accounts_.character(a, id);
        ch->lastPlayed = (int64_t)time(nullptr);
        accounts_.touch();
        log(c.name + " carregou o personagem \"" + ch->name + "\" (#" + std::to_string(id) + ")");
        sendAccount(c, op, json{{"ok", true}, {"character", AccountStore::toJson(*ch)}});
        // v157b: servidor com tela de personagem própria (ex.: base RP: convar "conta_teleporte" = "0") não leva o jogador
        // ao personagem da conta da plataforma: quem decide onde ele nasce é o recurso (senão: teleporte antes da escolha)
        auto ct = cfg_.convars.find("conta_teleporte");
        bool levar = ct == cfg_.convars.end() || ct->second != "0";
        if (!levar) {}
        else if (ch->hasPosition && !auth_.inVoid(ch->z)) teleportPlayer(c.id, ch->x, ch->y, ch->z, ch->heading);
        else if (SpawnPoint sp; res_ && res_->randomSpawn(sp)) teleportPlayer(c.id, sp.x, sp.y, sp.z, sp.heading);
        if (res_) res_->trigger("characterLoaded", json::array({c.id, id, ch->name}), c.id);
        return;
    }
    case AccountOp::Save: {
        if (!c.charId) return fail("Nenhum personagem carregado");
        persistClient(c);
        if (!cfg_.accountsFile.empty() && !accounts_.flush(&err)) return fail("Erro ao gravar: " + err);
        Character* ch = accounts_.character(a, c.charId);
        return sendAccount(c, op, json{{"ok", true}, {"character", ch ? AccountStore::toJson(*ch) : json()}});
    }
    case AccountOp::Delete: {
        uint32_t id = in.contains("id") && in["id"].is_number_unsigned() ? in["id"].get<uint32_t>() : 0;
        if (id == c.charId) return fail("Não dá para apagar o personagem em uso");
        if (!accounts_.deleteCharacter(a, id)) return fail("Personagem não encontrado");
        log(c.name + " apagou o personagem #" + std::to_string(id));
        return sendAccount(c, op, json{{"ok", true}, {"id", id}});
    }
    default: return fail("Operação desconhecida");
    }
}

// ------------------------------------------------------------------ administração

std::vector<std::string> Server::identifiersFor(uint16_t id) {
    std::lock_guard lk(m_);
    return identifiersOf(id);
}

std::vector<std::string> Server::identifiersOf(uint16_t id) {
    auto it = clients_.find(id);
    if (it == clients_.end()) {
        std::vector<std::string> ids; // conexão ainda em deferrals (id temporário)
        if (Platform* pf = res_ ? res_->platform() : nullptr) pf->pendingInfo(id, nullptr, &ids);
        return ids;
    }
    if (it->second.bot) return {"bot:" + it->second.name}; // bot: nunca casa com conta/ban/whitelist de jogador
    std::string a = it->second.addr.str();
    std::vector<std::string> ids;
    if (!it->second.license.empty()) {
        ids.push_back("license:" + AccountStore::keyOf(it->second.license)); // primeiro, como no FiveM
        ids.push_back("license2:" + AccountStore::keyOf(it->second.license)); // Qbox/ox usam license2: no multiSIX é a mesma conta
    }
    ids.push_back("name:" + it->second.name);
    ids.push_back("ip:" + a.substr(0, a.rfind(':')));
    return ids;
}

bool Server::can(uint16_t source, const std::string& perm) {
    if (source == 0) return true;
    auto it = clients_.find(source);
    if (it == clients_.end()) return false;
    auto ids = identifiersOf(source);
    ids.push_back("player." + std::to_string(source)); // add_principal player.N grupo (QBCore)
    return admin_.allowed(admin_.groupsOf(ids, it->second.loginGroups), perm);
}

std::string Server::actorName(uint16_t source) {
    if (source == 0) return "console";
    auto it = clients_.find(source);
    return it == clients_.end() ? "#" + std::to_string(source) : it->second.name + " (#" + std::to_string(source) + ")";
}

static bool isIdentifier(const std::string& s) {
    return (s.rfind("ip:", 0) == 0 || s.rfind("name:", 0) == 0 || s.rfind("license:", 0) == 0) && s.find(':') + 1 < s.size();
}

std::string Server::adminCommand(uint16_t source, const std::string& line, bool* handled) {
    std::lock_guard lk(m_);
    *handled = false;
    std::vector<std::string> a;
    {
        std::stringstream ss(line);
        for (std::string p; ss >> p;) a.push_back(p);
    }
    if (a.empty()) return "";
    std::string cmd = a[0];
    for (auto& ch : cmd) ch = (char)std::tolower((unsigned char)ch);
    if (cmd == "senha") cmd = "password";
    static const std::set<std::string> known{"kick", "ban", "unban", "bans", "whitelist", "password", "setgroup", "perms",
                                             "audit", "players", "login", "logout", "adminhelp", "say"};
    if (!known.count(cmd)) return "";
    *handled = true;
    auto rest = [&](size_t from) { // texto livre a partir do argumento "from" (motivo)
        size_t pos = 0;
        for (size_t i = 0; i < from && pos != std::string::npos; i++) {
            pos = line.find_first_not_of(' ', pos);
            pos = line.find(' ', pos);
        }
        if (pos == std::string::npos) return std::string();
        pos = line.find_first_not_of(' ', pos);
        return pos == std::string::npos ? std::string() : line.substr(pos);
    };
    std::string actor = actorName(source);

    if (cmd == "login") { // não precisa de permissão
        if (source == 0) return "o console já tem todas as permissões";
        if (a.size() < 2) return "uso: /login <segredo>";
        std::string g = admin_.loginGroup(a[1]);
        if (g.empty()) {
            admin_.audit(actor, "login-falhou", "");
            if (++clients_[source].loginFails >= 5) { // chute de segredo: derruba
                admin_.audit("servidor", "kick", actor + ": 5 tentativas erradas de /login");
                removeClient(source, "Muitas tentativas erradas de /login", true);
                return "";
            }
            return "Segredo inválido";
        }
        clients_[source].loginFails = 0;
        clients_[source].loginGroups.insert(g);
        admin_.audit(actor, "login", "grupo " + g);
        return "Login feito: grupo " + g;
    }
    if (cmd == "logout") {
        if (source) clients_[source].loginGroups.clear();
        return "Grupos do /login removidos";
    }
    if (!can(source, "command." + cmd)) {
        admin_.audit(actor, "negado", line.substr(0, 80));
        return "Você não tem permissão para usar /" + cmd;
    }
    if (cmd == "adminhelp")
        return "admin: say <mensagem> | players | kick <id> [motivo] | ban <id|ip:x|name:x> <30m|2h|7d|perm> [motivo] | unban <#n|identificador> | bans |\n"
               "       whitelist on|off|add <ident>|remove <ident>|list | password <nova>|off | setgroup <ident> <grupo|none> |\n"
               "       perms [id] | audit [n] | login <segredo> | logout";
    if (cmd == "say") { // aviso do servidor para todos
        std::string text = rest(1);
        if (text.empty()) return "uso: say <mensagem>";
        log("[servidor] " + text);
        admin_.audit(actor, "say", text);
        broadcastChat(kServerId, text);
        return "";
    }
    if (cmd == "players") {
        std::string s = std::to_string(clients_.size()) + " jogadores:";
        for (auto& [id, c] : clients_) {
            s += "\n  #" + std::to_string(id) + " " + c.name;
            for (auto& i : identifiersOf(id)) s += "  " + i;
        }
        return s;
    }
    auto immune = [&](uint16_t target) { return source != 0 && target != source && can(target, "admin.immune"); };
    if (cmd == "kick") {
        if (a.size() < 2) return "uso: kick <id> [motivo]";
        uint16_t id = (uint16_t)std::atoi(a[1].c_str());
        if (!clients_.count(id)) return "id não encontrado: " + a[1];
        if (immune(id)) return "Esse jogador não pode ser expulso por você";
        std::string why = rest(2), name = clients_[id].name;
        removeClient(id, why.empty() ? "Expulso pelo administrador" : "Expulso: " + why, true);
        admin_.audit(actor, "kick", name + " (#" + std::to_string(id) + ")" + (why.empty() ? "" : ": " + why));
        return name + " expulso";
    }
    if (cmd == "ban") {
        if (a.size() < 3) return "uso: ban <id|ip:x.x.x.x|name:Nome> <30m|2h|7d|perm> [motivo]";
        int64_t dur = parseDuration(a[2]);
        if (dur < 0) return "duração inválida: " + a[2] + " (ex.: 30m, 2h, 7d, 1w, perm)";
        Ban b;
        uint16_t target = 0;
        if (isIdentifier(a[1])) {
            b.identifiers = {a[1]};
            for (auto& [id, c] : clients_) {
                auto ids = identifiersOf(id);
                if (std::find(ids.begin(), ids.end(), a[1]) != ids.end()) { target = id; break; }
            }
        } else {
            target = (uint16_t)std::atoi(a[1].c_str());
            if (!target || !clients_.count(target)) return "id não encontrado: " + a[1] + " (para quem está offline use ip:… ou name:…)";
            b.identifiers = identifiersOf(target);
        }
        if (target && immune(target)) return "Esse jogador não pode ser banido por você";
        b.name = target ? clients_[target].name : "";
        b.reason = rest(3);
        b.by = actor;
        b.created = (int64_t)time(nullptr);
        b.expires = dur ? b.created + dur : 0;
        int bid = admin_.addBan(b);
        std::string what = (b.name.empty() ? a[1] : b.name) + " por " + formatDuration(dur) + (b.reason.empty() ? "" : ": " + b.reason);
        admin_.audit(actor, "ban", "#" + std::to_string(bid) + " " + what);
        if (target)
            removeClient(target, "Banido (" + formatDuration(dur) + ")" + (b.reason.empty() ? "" : ": " + b.reason), true);
        return "ban #" + std::to_string(bid) + ": " + what;
    }
    if (cmd == "unban") {
        if (a.size() < 2) return "uso: unban <#n|identificador>";
        if (!admin_.removeBan(a[1])) return "nenhum ban encontrado para " + a[1];
        admin_.audit(actor, "unban", a[1]);
        return "ban removido: " + a[1];
    }
    if (cmd == "bans") {
        int64_t now = (int64_t)time(nullptr);
        auto list = admin_.activeBans(now);
        if (list.empty()) return "nenhum ban ativo";
        std::string s = std::to_string(list.size()) + " bans:";
        for (auto& b : list) {
            s += "\n  #" + std::to_string(b.id) + " " + (b.name.empty() ? "" : b.name + " ");
            for (auto& i : b.identifiers) s += i + " ";
            s += "· " + (b.expires ? "falta " + formatDuration(b.expires - now) : std::string("permanente"));
            if (!b.reason.empty()) s += " · " + b.reason;
            s += " · por " + b.by;
        }
        return s;
    }
    if (cmd == "whitelist") {
        std::string sub = a.size() > 1 ? a[1] : "list";
        if (sub == "on" || sub == "off") {
            admin_.setWhitelistEnabled(sub == "on");
            admin_.audit(actor, "whitelist", sub);
            return std::string("whitelist ") + (sub == "on" ? "ligada (quem já está dentro continua)" : "desligada");
        }
        if ((sub == "add" || sub == "remove") && a.size() > 2) {
            if (!isIdentifier(a[2])) return "identificador inválido: use ip:x.x.x.x ou name:Nome";
            bool ok = sub == "add" ? admin_.whitelistAdd(a[2]) : admin_.whitelistRemove(a[2]);
            if (ok) admin_.audit(actor, "whitelist-" + sub, a[2]);
            return ok ? sub + " " + a[2] + ": ok" : a[2] + (sub == "add" ? " já estava na whitelist" : " não estava na whitelist");
        }
        if (sub == "list") {
            std::string s = std::string("whitelist ") + (admin_.config().whitelistEnabled ? "ligada" : "desligada") + ":";
            for (auto& i : admin_.config().whitelist) s += "\n  " + i;
            return s;
        }
        return "uso: whitelist on|off|add <ident>|remove <ident>|list";
    }
    if (cmd == "password") {
        if (a.size() < 2) return std::string("senha ") + (admin_.config().password.empty() ? "desligada" : "ligada") + " · uso: password <nova>|off";
        std::string p = a[1] == "off" ? "" : rest(1);
        admin_.setPassword(p);
        admin_.audit(actor, "password", p.empty() ? "desligada" : "trocada"); // nunca grava a senha
        return p.empty() ? "senha desligada" : "senha trocada (vale para as próximas conexões)";
    }
    if (cmd == "setgroup") {
        if (a.size() < 3) return "uso: setgroup <ip:…|name:…> <grupo|none>";
        if (!isIdentifier(a[1])) return "identificador inválido: use ip:x.x.x.x ou name:Nome";
        std::string g = a[2] == "none" ? "" : a[2];
        if (!g.empty() && !admin_.hasGroup(g)) return "grupo não existe: " + g;
        if (source != 0 && !g.empty()) { // ninguém dá um grupo com mais poder do que o seu
            auto mine = admin_.groupsOf(identifiersOf(source), clients_[source].loginGroups);
            auto theirs = admin_.groupsOf({}, {g});
            for (auto& tg : theirs)
                if (!mine.count(tg)) return "Você não pode dar o grupo " + g;
        }
        admin_.setPrincipal(a[1], g);
        admin_.audit(actor, "setgroup", a[1] + " -> " + (g.empty() ? "nenhum" : g));
        return a[1] + " -> " + (g.empty() ? "sem grupo" : g) + " (só nesta execução; para ficar, coloque em admin.principals)";
    }
    if (cmd == "perms") {
        uint16_t id = a.size() > 1 ? (uint16_t)std::atoi(a[1].c_str()) : source;
        if (id == 0) return "console: todas as permissões";
        if (!clients_.count(id)) return "id não encontrado";
        auto gs = admin_.groupsOf(identifiersOf(id), clients_[id].loginGroups);
        std::string s = clients_[id].name + ": grupos";
        for (auto& g : gs) s += " " + g;
        return s;
    }
    if (cmd == "audit") {
        size_t n = a.size() > 1 ? (size_t)std::clamp(std::atoi(a[1].c_str()), 1, 100) : 15;
        auto lines = admin_.recentAudit(n);
        std::string s = lines.empty() ? "auditoria vazia" : "últimas ações:";
        for (auto& l : lines) s += "\n  " + l;
        return s;
    }
    return "";
}

// ------------------------------------------------------------------ sync v2 (servidor autoritativo; ver authority.h)

bool Server::vehiclePos(uint16_t veh, float out[3]) const {
    if (auto it = sync_.ents.find(veh); it != sync_.ents.end()) {
        for (int i = 0; i < 3; i++) out[i] = it->second.state.pos[i] / 100.f;
        return true;
    }
    if (auto it = world_.find(veh); it != world_.end() && it->second.kind == EntityKind::Vehicle) {
        out[0] = it->second.x, out[1] = it->second.y, out[2] = it->second.z;
        return true;
    }
    return false;
}

void Server::v2BroadcastBucket(const std::string& name, const json& args, uint32_t bucket) {
    std::string a = args.dump();
    for (auto& [id, c] : clients_)
        if (c.v2 && auth_.bucketOf(id) == bucket) sendEventTo(id, name, a);
}

void Server::v2Hello(Client& c, uint8_t proto) {
    if (c.v2) return; // repetido (o cliente manda até o welcome chegar; o welcome é confiável)
    if (proto != lvnet::sync2::kProto) {
        log(c.name + ": sync v2 com protocolo " + std::to_string(proto) + " (servidor " + std::to_string(lvnet::sync2::kProto) +
            "); fica no caminho antigo");
        return;
    }
    c.v2 = true;
    sendEventTo(c.id, "__v2:welcome", json::array({lvnet::sync2::kProto, cfg_.tickRate, auth_.bucketOf(c.id), v2ConfigJson()}).dump());
    v2SendBagsTo(c);
    // quem já está sentado em veículos do mesmo bucket
    for (auto& [veh, list] : auth_.seats)
        for (size_t i = 0; i < list.size(); i++)
            if (list[i] != 0xFFFF && auth_.sameBucket(c.id, list[i]))
                sendEventTo(c.id, "__v2:seat", json::array({list[i], veh, (int)i}).dump());
}

// O que o cliente precisa saber das regras (tudo vem do server.json do dono; o jogador não escolhe nada disso).
json Server::v2ConfigJson() {
    auto& a = auth_.cfg;
    return {{"tickRate", cfg_.tickRate}, {"footSpeed", a.footSpeed}, {"vehicleSpeed", a.vehicleSpeed}, {"seatRadius", a.seatRadius},
            {"clientBags", a.clientBags}, {"onesync", cfg_.onesync.enabled}, {"combat", cfg_.combat.enabled},
            {"maxHealth", cfg_.combat.maxHealth}, {"respawnMs", cfg_.combat.respawnMs}};
}

// Console "syncset <chave> <valor>": muda uma regra do v2 com o servidor rodando e avisa todos ("__v2:config").
std::string Server::v2Set(const std::string& key, const std::string& val) {
    std::lock_guard lk(m_);
    if (!cfg_.sync.enabled()) return "sync v2 desligado (\"sync\": 2 no server.json)";
    auto& a = auth_.cfg;
    double v = std::atof(val.c_str());
    if (key == "footSpeed") a.footSpeed = (float)std::clamp(v, 1.0, 1000.0);
    else if (key == "vehicleSpeed") a.vehicleSpeed = (float)std::clamp(v, 1.0, 1000.0), sync_.cfg.maxSpeed = std::max(sync_.cfg.maxSpeed, a.vehicleSpeed);
    else if (key == "climbSpeed") a.climbSpeed = (float)std::clamp(v, 1.0, 1000.0);
    else if (key == "fallSpeed") a.fallSpeed = (float)std::clamp(v, 1.0, 1000.0);
    else if (key == "slack") a.slack = (float)std::clamp(v, 0.0, 100.0);
    else if (key == "seatRadius") a.seatRadius = (float)std::clamp(v, 1.0, 100.0);
    else if (key == "kickViolations") a.kickViolations = (int)std::clamp(v, 0.0, 100000.0);
    else if (key == "clientBags") a.clientBags = val == "1" || val == "true";
    else if (key == "tickRate") cfg_.tickRate = (int)std::clamp(v, 5.0, 60.0);
    else return "chave desconhecida: " + key;
    std::string args = json::array({v2ConfigJson()}).dump();
    for (auto& [id, c] : clients_)
        if (c.v2) sendEventTo(id, "__v2:config", args);
    return "sync " + key + " = " + val;
}

void Server::v2SendBagsTo(Client& c) {
    for (auto& [bag, keys] : auth_.bags) {
        if (!auth_.bagVisibleTo(bag, c.id)) continue;
        for (auto& [k, e] : keys)
            sendEventTo(c.id, "__v2:bag", "[" + json(bag).dump() + "," + json(k).dump() + "," + e.json + "," + std::to_string(e.version) + "]");
    }
}

void Server::v2Unseated(uint16_t player, uint16_t veh) {
    if (auth_.driverOf(veh) == 0xFFFF) sync_.clearOccupied(veh); // sem motorista: o OneSync pode reatribuir o dono
    v2BroadcastBucket("__v2:seat", json::array({player, veh, -1}), auth_.bucketOfEntity(veh));
    if (res_) res_->trigger("lv:playerLeftVehicle", json::array({player, veh}), player);
}

void Server::v2Event(Client& c, const std::string& name, const json& a) {
    int64_t now = nowMs();
    if (name == "__v2:seat") {
        if (a.size() < 2 || !a[0].is_number_integer() || !a[1].is_number_integer()) return;
        int veh = a[0].get<int>(), seat = a[1].get<int>();
        if (veh < 0 || veh > 0xFFFF) return;
        if (seat < 0) {
            auto* p = auth_.get(c.id);
            if (p && p->c.vehicle == (uint16_t)veh) {
                auth_.unseat(c.id);
                v2Unseated(c.id, (uint16_t)veh);
            }
            return;
        }
        float vp[3];
        bool has = vehiclePos((uint16_t)veh, vp);
        uint16_t before = auth_.get(c.id) ? auth_.get(c.id)->c.vehicle : lvnet::sync2::kNoVehicle;
        auto r = auth_.sit(c.id, (uint16_t)veh, seat, has ? vp : nullptr);
        if (r != authority::SeatNo::Ok) {
            sendEventTo(c.id, "__v2:seatno", json::array({veh, seat, (int)r}).dump());
            return;
        }
        if (before != lvnet::sync2::kNoVehicle && before != (uint16_t)veh) v2Unseated(c.id, before);
        if (seat == 0) sync_.assignOwner((uint16_t)veh, c.id, now); // motorista simula o carro
        v2BroadcastBucket("__v2:seat", json::array({c.id, veh, seat}), auth_.bucketOfEntity((uint16_t)veh));
        if (res_) res_->trigger("lv:playerEnteredVehicle", json::array({c.id, veh, seat}), c.id);
        return;
    }
    if (name == "__v2:bag") {
        if (!cfg_.sync.clientBags || a.size() < 2 || !a[0].is_string()) return void(auth_.stats.bagDenied++);
        std::string key = a[0].get<std::string>();
        auth_.setBag("player:" + std::to_string(c.id), key, a[1].is_null() ? std::string() : a[1].dump());
        return;
    }
}

void Server::v2Tick(int64_t now) {
    // veículos que sumiram (OneSync apagou / script deletou): todos descem
    std::vector<uint16_t> gone;
    for (auto& [veh, list] : auth_.seats) {
        float vp[3];
        if (!vehiclePos(veh, vp)) gone.push_back(veh);
    }
    for (auto veh : gone) {
        uint32_t b = auth_.bucketOfEntity(veh);
        for (auto p : auth_.vehicleGone(veh)) v2BroadcastBucket("__v2:seat", json::array({p, veh, -1}), b);
    }
    // o motorista sentado continua dono (o OneSync pode ter migrado por distância/queda de pacote)
    for (auto& [veh, list] : auth_.seats)
        if (!list.empty() && list[0] != 0xFFFF) sync_.assignOwner(veh, list[0], now);
    // correções
    for (auto& [id, c] : clients_) {
        if (!c.v2 || !auth_.takeCorrection(id, now)) continue;
        auto* p = auth_.get(id);
        Writer w(64);
        writeHeader(w, c.token);
        size_t at = beginMsg(w, (Msg)lvnet::sync2::kMsgCorrect);
        w.u32(p->rejectedTime);
        w.u8(authority::reasonOf(p->lastReject));
        for (float v : p->c.pos) w.f32(v);
        w.f32(p->c.heading);
        for (float v : p->c.vel) w.f32(v);
        w.u16(p->c.vehicle);
        w.u8((uint8_t)p->c.seat);
        endMsg(w, at);
        c.bytesOut += w.size();
        udp_.send(c.addr, w.data(), (int)w.size());
    }
    // state bags alterados
    if (!auth_.pending.empty()) {
        auto changes = std::move(auth_.pending);
        auth_.pending.clear();
        for (auto& ch : changes)
            for (auto& [id, c] : clients_) {
                if (!c.v2) continue;
                if (ch.key.empty()) { // bag inteiro sumiu: manda para todos (quem não tinha ignora)
                    sendEventTo(id, "__v2:bagdrop", json::array({ch.bag}).dump());
                    continue;
                }
                if (!auth_.bagVisibleTo(ch.bag, id)) continue;
                sendEventTo(id, "__v2:bag", "[" + json(ch.bag).dump() + "," + json(ch.key).dump() + "," +
                                                (ch.json.empty() ? std::string("null") : ch.json) + "," + std::to_string(ch.version) + "]");
            }
    }
}

void Server::setPlayerBucket(uint16_t id, uint32_t bucket) {
    std::lock_guard lk(m_);
    auto it = clients_.find(id);
    if (it == clients_.end()) return;
    uint32_t old = auth_.bucketOf(id);
    if (old == bucket) return;
    uint16_t veh = auth_.setPlayerBucket(id, bucket);
    if (veh != lvnet::sync2::kNoVehicle) {
        if (auth_.driverOf(veh) == 0xFFFF) sync_.clearOccupied(veh);
        v2BroadcastBucket("__v2:seat", json::array({id, veh, -1}), auth_.bucketOfEntity(veh));
    }
    if (it->second.v2) {
        sendEventTo(id, "__v2:bucket", json::array({bucket}).dump());
        v2SendBagsTo(it->second);
    }
}

void Server::setEntityBucket(uint16_t ent, uint32_t bucket) {
    std::lock_guard lk(m_);
    auth_.setEntityBucket(ent, bucket);
    for (auto& [veh, list] : auth_.seats) // quem estava sentado e ficou noutro bucket desce
        if (veh == ent)
            for (auto p : std::vector<uint16_t>(list.begin(), list.end()))
                if (p != 0xFFFF && auth_.bucketOf(p) != bucket) {
                    auth_.unseat(p);
                    v2BroadcastBucket("__v2:seat", json::array({p, ent, -1}), auth_.bucketOf(p));
                    break;
                }
}

bool Server::setStateBag(const std::string& bag, const std::string& key, const std::string& js) {
    std::lock_guard lk(m_);
    return auth_.setBag(bag, key, js);
}

std::string Server::authorityJson() {
    std::lock_guard lk(m_);
    json j;
    j["enabled"] = cfg_.sync.enabled();
    j["tickRate"] = cfg_.tickRate;
    j["accepted"] = auth_.stats.accepted;
    j["corrections"] = auth_.stats.corrections;
    json rj = json::object();
    for (auto& [m, n] : auth_.stats.rejected) rj[authority::moveName(m)] = n;
    j["rejected"] = rj;
    j["seatsOk"] = auth_.stats.seatsOk;
    j["seatsDenied"] = auth_.stats.seatsDenied;
    j["bagSets"] = auth_.stats.bagSets;
    j["v2Clients"] = std::count_if(clients_.begin(), clients_.end(), [](auto& kv) { return kv.second.v2; });
    return j.dump();
}

} // namespace lvserver
