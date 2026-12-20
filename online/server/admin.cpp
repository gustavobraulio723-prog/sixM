#include "admin.h"
#include "../net/sha256.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <cctype>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace lvserver {

using json = nlohmann::ordered_json;

AdminConfig AdminConfig::defaults() {
    AdminConfig c;
    c.groups["user"] = {{}, {}};
    c.groups["moderator"] = {{"user"}, {"command.kick", "command.ban", "command.unban", "command.bans", "command.players", "command.say", "command.perms"}};
    c.groups["admin"] = {{"moderator"}, {"*"}};
    return c;
}

int64_t parseDuration(const std::string& in) {
    std::string s;
    for (char ch : in) s += (char)std::tolower((unsigned char)ch);
    if (s == "perm" || s == "permanente" || s == "permanent" || s == "0") return 0;
    if (s.empty()) return -1;
    int64_t total = 0;
    size_t i = 0;
    while (i < s.size()) {
        size_t j = i;
        while (j < s.size() && std::isdigit((unsigned char)s[j])) j++;
        if (j == i || j - i > 9) return -1;
        int64_t n = std::stoll(s.substr(i, j - i));
        int64_t mul = 60; // número sem unidade = minutos
        if (j < s.size()) {
            switch (s[j]) {
            case 's': mul = 1; break;
            case 'm': mul = 60; break;
            case 'h': mul = 3600; break;
            case 'd': mul = 86400; break;
            case 'w': mul = 604800; break;
            default: return -1;
            }
            j++;
        }
        total += n * mul;
        i = j;
    }
    return total > 0 ? total : -1;
}

std::string formatDuration(int64_t s) {
    if (s <= 0) return "permanente";
    if (s % 86400 == 0) return std::to_string(s / 86400) + "d";
    if (s >= 86400) return std::to_string(s / 86400) + "d " + std::to_string(s % 86400 / 3600) + "h";
    if (s % 3600 == 0) return std::to_string(s / 3600) + "h";
    if (s >= 3600) return std::to_string(s / 3600) + "h " + std::to_string(s % 3600 / 60) + "min";
    if (s >= 60) return std::to_string((s + 59) / 60) + "min";
    return std::to_string(s) + "s";
}

bool permissionMatches(const std::string& rule, const std::string& perm) {
    if (rule == "*" || rule == perm) return true;
    if (rule.size() >= 2 && rule.compare(rule.size() - 2, 2, ".*") == 0)
        return perm.compare(0, rule.size() - 1, rule, 0, rule.size() - 1) == 0; // "command.*" casa "command.kick"
    return false;
}

void Admin::configure(const AdminConfig& cfg) {
    cfg_ = cfg;
    if (!cfg_.groups.count("user")) cfg_.groups["user"] = {};
}

void Admin::collect(const std::string& g, std::set<std::string>& out, int depth) const {
    if (depth > 16 || out.count(g)) return; // ciclo ou herança absurda
    auto it = cfg_.groups.find(g);
    if (it == cfg_.groups.end()) return;
    out.insert(g);
    for (auto& p : it->second.inherits) collect(p, out, depth + 1);
}

std::set<std::string> Admin::groupsOf(const std::vector<std::string>& ids, const std::set<std::string>& extra) const {
    std::set<std::string> out;
    collect("user", out, 0);
    for (auto& id : ids) {
        auto it = cfg_.principals.find(id);
        if (it != cfg_.principals.end()) collect(it->second, out, 0);
        if (auto ex = cfg_.extraPrincipals.find(id); ex != cfg_.extraPrincipals.end())
            for (auto& g : ex->second) collect(g, out, 0);
    }
    for (auto& g : extra) collect(g, out, 0);
    return out;
}

bool Admin::allowed(const std::set<std::string>& groups, const std::string& perm) const {
    bool yes = false;
    for (auto& g : groups) {
        auto it = cfg_.groups.find(g);
        if (it == cfg_.groups.end()) continue;
        for (auto& r : it->second.permissions) {
            if (!r.empty() && r[0] == '-') {
                if (permissionMatches(r.substr(1), perm)) return false; // negação vence
            } else if (permissionMatches(r, perm)) yes = true;
        }
    }
    return yes;
}

std::set<std::string> Admin::groupsOfPrincipal(const std::string& pr) const {
    if (pr.rfind("group.", 0) == 0) {
        std::set<std::string> out;
        collect("user", out, 0);
        collect(pr.substr(6), out, 0);
        return out;
    }
    if (pr.rfind("identifier.", 0) == 0) return groupsOf({pr.substr(11)}, {});
    if (pr.rfind("player.", 0) == 0 || pr.find(':') != std::string::npos) return groupsOf({pr}, {});
    std::set<std::string> out;
    collect("user", out, 0);
    collect(pr, out, 0);
    return out;
}

void Admin::setPrincipal(const std::string& identifier, const std::string& group) {
    if (group.empty()) cfg_.principals.erase(identifier);
    else cfg_.principals[identifier] = group;
}

static bool sameSecret(const std::string& a, const std::string& b) { // tempo constante
    if (a.size() != b.size()) return false;
    unsigned char d = 0;
    for (size_t i = 0; i < a.size(); i++) d |= (unsigned char)(a[i] ^ b[i]);
    return d == 0;
}

std::string Admin::loginGroup(const std::string& secret) const {
    if (secret.empty()) return "";
    std::string h = lvnet::Sha256::of(secret);
    for (auto& l : cfg_.logins) {
        std::string want = l.secretSha256;
        std::transform(want.begin(), want.end(), want.begin(), [](unsigned char c) { return (char)std::tolower(c); });
        if (sameSecret(h, want) && hasGroup(l.group)) return l.group;
    }
    return "";
}

bool Admin::passwordOk(const std::string& given) const { return cfg_.password.empty() || sameSecret(given, cfg_.password); }

bool Admin::whitelisted(const std::vector<std::string>& ids) const {
    if (!cfg_.whitelistEnabled) return true;
    for (auto& id : ids)
        if (std::find(cfg_.whitelist.begin(), cfg_.whitelist.end(), id) != cfg_.whitelist.end()) return true;
    return false;
}

bool Admin::whitelistAdd(const std::string& id) {
    if (std::find(cfg_.whitelist.begin(), cfg_.whitelist.end(), id) != cfg_.whitelist.end()) return false;
    cfg_.whitelist.push_back(id);
    return true;
}

bool Admin::whitelistRemove(const std::string& id) {
    auto it = std::find(cfg_.whitelist.begin(), cfg_.whitelist.end(), id);
    if (it == cfg_.whitelist.end()) return false;
    cfg_.whitelist.erase(it);
    return true;
}

void Admin::purgeExpired(int64_t now) {
    size_t before = bans_.size();
    bans_.erase(std::remove_if(bans_.begin(), bans_.end(), [&](const Ban& b) { return b.expires && b.expires <= now; }), bans_.end());
    if (bans_.size() != before) saveBans();
}

const Ban* Admin::findBan(const std::vector<std::string>& ids, int64_t now) {
    purgeExpired(now);
    for (auto& b : bans_)
        for (auto& i : b.identifiers)
            if (std::find(ids.begin(), ids.end(), i) != ids.end()) return &b;
    return nullptr;
}

int Admin::addBan(Ban b) {
    b.id = nextBan_++;
    bans_.push_back(std::move(b));
    saveBans();
    return bans_.back().id;
}

bool Admin::removeBan(const std::string& key) {
    std::string k = key;
    if (!k.empty() && k[0] == '#') k.erase(0, 1);
    bool numeric = !k.empty() && k.size() < 9 && std::all_of(k.begin(), k.end(), [](unsigned char c) { return std::isdigit(c); });
    size_t before = bans_.size();
    bans_.erase(std::remove_if(bans_.begin(), bans_.end(), [&](const Ban& b) {
                    if (numeric && b.id == std::stoi(k)) return true;
                    return std::find(b.identifiers.begin(), b.identifiers.end(), key) != b.identifiers.end();
                }),
                bans_.end());
    if (bans_.size() == before) return false;
    saveBans();
    return true;
}

std::vector<Ban> Admin::activeBans(int64_t now) {
    purgeExpired(now);
    return bans_;
}

std::string Admin::loadBans() {
    bans_.clear();
    nextBan_ = 1;
    if (cfg_.bansFile.empty()) return "";
    std::ifstream in(std::filesystem::u8path(cfg_.bansFile), std::ios::binary);
    if (!in) return ""; // ainda não existe
    std::stringstream ss;
    ss << in.rdbuf();
    json j = json::parse(ss.str(), nullptr, false);
    // formato: {"next": n, "bans": [...]} (ou só a lista, de versões antigas)
    if (j.is_object() && j.contains("bans") && j["bans"].is_array()) {
        if (j.contains("next") && j["next"].is_number_integer()) nextBan_ = std::max(1, j["next"].get<int>());
        json list = j["bans"];
        j = list;
    }
    if (j.is_discarded() || !j.is_array()) return cfg_.bansFile + " não é um JSON válido (bans ignorados)";
    for (auto& e : j) {
        if (!e.is_object()) continue;
        Ban b;
        b.id = e.value("id", 0);
        if (e.contains("identifiers") && e["identifiers"].is_array())
            for (auto& i : e["identifiers"])
                if (i.is_string()) b.identifiers.push_back(i.get<std::string>());
        b.name = e.value("name", "");
        b.reason = e.value("reason", "");
        b.by = e.value("by", "");
        b.created = e.value("created", (int64_t)0);
        b.expires = e.value("expires", (int64_t)0);
        if (b.identifiers.empty()) continue;
        if (b.id <= 0) b.id = nextBan_;
        nextBan_ = std::max(nextBan_, b.id + 1);
        bans_.push_back(std::move(b));
    }
    return "";
}

std::string Admin::saveBans() {
    if (cfg_.bansFile.empty()) return "";
    json list = json::array();
    for (auto& b : bans_)
        list.push_back({{"id", b.id}, {"identifiers", b.identifiers}, {"name", b.name}, {"reason", b.reason},
                     {"by", b.by}, {"created", b.created}, {"expires", b.expires}});
    std::string tmp = cfg_.bansFile + ".tmp";
    {
        std::ofstream out(std::filesystem::u8path(tmp), std::ios::binary | std::ios::trunc);
        if (!out) return "não deu para gravar " + cfg_.bansFile;
        json j = {{"next", nextBan_}, {"bans", list}}; // "next": ids nunca são reaproveitados
        out << j.dump(2) << "\n";
    }
    std::error_code ec;
    std::filesystem::rename(std::filesystem::u8path(tmp), std::filesystem::u8path(cfg_.bansFile), ec);
    return ec ? "não deu para gravar " + cfg_.bansFile : "";
}

void Admin::audit(const std::string& actor, const std::string& action, const std::string& details) {
    time_t t = time(nullptr);
    char b[32];
    strftime(b, sizeof b, "%Y-%m-%d %H:%M:%S", localtime(&t));
    std::string line = std::string(b) + " | " + actor + " | " + action + (details.empty() ? "" : " | " + details);
    for (auto& ch : line)
        if ((unsigned char)ch < 0x20) ch = ' '; // uma linha por ação, sempre
    audit_.push_back(line);
    if (audit_.size() > 500) audit_.pop_front();
    if (!cfg_.auditFile.empty()) {
        std::ofstream out(std::filesystem::u8path(cfg_.auditFile), std::ios::binary | std::ios::app);
        if (out) out << line << "\n";
    }
}

std::vector<std::string> Admin::recentAudit(size_t n) const {
    size_t from = audit_.size() > n ? audit_.size() - n : 0;
    return {audit_.begin() + (std::ptrdiff_t)from, audit_.end()};
}

} // namespace lvserver
