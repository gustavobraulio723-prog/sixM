#include "accounts.h"
#include "server.h"
#include "../net/sha256.h"

#include <algorithm>
#include <cmath>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <sstream>

using json = nlohmann::json;
namespace fs = std::filesystem;

namespace lvserver {

static int64_t unixNow() { return (int64_t)time(nullptr); }

std::string AccountStore::keyOf(const std::string& license) { return lvnet::Sha256::of("lv-account:" + license); }

json AccountStore::summary(const Character& c) {
    return {{"id", c.id}, {"name", c.name}, {"model", c.model}, {"money", c.money}, {"bank", c.bank},
            {"lastPlayed", c.lastPlayed}};
}

json AccountStore::toJson(const Character& c) {
    json j = summary(c);
    j["created"] = c.created;
    j["hasPosition"] = c.hasPosition;
    j["pos"] = {c.x, c.y, c.z, c.heading};
    j["inventory"] = json::object();
    for (auto& [k, v] : c.inventory) j["inventory"][k] = v;
    return j;
}

static Character charFromJson(const json& j) {
    Character c;
    c.id = j.value("id", 0u);
    c.name = j.value("name", "");
    c.model = j.value("model", 0u);
    c.money = j.value("money", (int64_t)0);
    c.bank = j.value("bank", (int64_t)0);
    c.created = j.value("created", (int64_t)0);
    c.lastPlayed = j.value("lastPlayed", (int64_t)0);
    c.hasPosition = j.value("hasPosition", false);
    if (j.contains("pos") && j["pos"].is_array() && j["pos"].size() == 4) {
        c.x = j["pos"][0].get<float>();
        c.y = j["pos"][1].get<float>();
        c.z = j["pos"][2].get<float>();
        c.heading = j["pos"][3].get<float>();
    }
    if (j.contains("inventory") && j["inventory"].is_object())
        for (auto& [k, v] : j["inventory"].items())
            if (v.is_number_integer() && v.get<int64_t>() > 0) c.inventory[k] = v.get<int64_t>();
    return c;
}

bool AccountStore::load(const std::string& file, std::string* err) {
    std::ifstream in(file, std::ios::binary);
    if (!in) return false;
    std::stringstream ss;
    ss << in.rdbuf();
    json j = json::parse(ss.str(), nullptr, false);
    if (j.is_discarded() || !j.is_object() || !j.contains("accounts") || !j["accounts"].is_object()) {
        if (err) *err = file + " corrompido";
        return false;
    }
    accounts_.clear();
    nextCharId_ = std::max<uint32_t>(1, j.value("nextCharId", 1u));
    for (auto& [key, aj] : j["accounts"].items()) {
        if (!aj.is_object()) continue;
        Account a;
        a.key = key;
        a.lastName = aj.value("lastName", "");
        a.created = aj.value("created", (int64_t)0);
        a.lastSeen = aj.value("lastSeen", (int64_t)0);
        if (aj.contains("characters") && aj["characters"].is_array())
            for (auto& cj : aj["characters"])
                if (cj.is_object()) {
                    Character c = charFromJson(cj);
                    if (c.id == 0) continue;
                    nextCharId_ = std::max(nextCharId_, c.id + 1);
                    a.characters.push_back(std::move(c));
                }
        accounts_[key] = std::move(a);
    }
    return true;
}

bool AccountStore::open(const std::string& path, std::string* err) {
    path_ = path;
    accounts_.clear();
    nextCharId_ = 1;
    dirty_ = false;
    std::error_code ec;
    if (!fs::exists(path, ec)) {
        if (fs::exists(path + ".bak", ec)) return load(path + ".bak", err) ? (dirty_ = true) : false;
        return true; // primeiro uso: banco vazio
    }
    std::string e1;
    if (load(path, &e1)) return true;
    if (load(path + ".bak", nullptr)) { // o principal estragou: usa a cópia anterior
        dirty_ = true;
        if (err) *err = e1 + " — usando " + path + ".bak";
        return true;
    }
    if (err) *err = e1;
    return false;
}

bool AccountStore::flush(std::string* err, bool force) {
    if (!dirty_ && !force) return true;
    if (path_.empty()) return true;
    json root = {{"version", 1}, {"nextCharId", nextCharId_}, {"accounts", json::object()}};
    for (auto& [key, a] : accounts_) {
        json aj = {{"lastName", a.lastName}, {"created", a.created}, {"lastSeen", a.lastSeen}, {"characters", json::array()}};
        for (auto& c : a.characters) aj["characters"].push_back(toJson(c));
        root["accounts"][key] = std::move(aj);
    }
    std::string tmp = path_ + ".tmp";
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        out << root.dump(1) << "\n";
        out.flush();
        if (!out) {
            if (err) *err = "não consegui gravar " + tmp;
            return false;
        }
    }
    std::error_code ec;
    if (fs::exists(path_, ec)) fs::copy_file(path_, path_ + ".bak", fs::copy_options::overwrite_existing, ec);
    ec.clear();
    fs::rename(tmp, path_, ec); // troca atômica (no Windows a libstdc++ usa MoveFileEx com REPLACE_EXISTING)
    if (ec) {
        if (err) *err = "não consegui trocar " + path_ + ": " + ec.message();
        return false;
    }
    dirty_ = false;
    return true;
}

Account* AccountStore::find(const std::string& license) {
    auto it = accounts_.find(keyOf(license));
    return it == accounts_.end() ? nullptr : &it->second;
}

Account& AccountStore::login(const std::string& license, const std::string& playerName) {
    std::string key = keyOf(license);
    auto [it, fresh] = accounts_.try_emplace(key);
    Account& a = it->second;
    if (fresh) {
        a.key = key;
        a.created = unixNow();
    }
    a.lastName = playerName;
    a.lastSeen = unixNow();
    dirty_ = true;
    return a;
}

Character* AccountStore::createCharacter(Account& a, const std::string& name, uint32_t model, std::string* err) {
    std::string clean = sanitizeName(name);
    if (clean.empty()) {
        if (err) *err = "Nome inválido (3 a 20 letras, números, espaço, - ou _)";
        return nullptr;
    }
    if ((int)a.characters.size() >= maxCharacters) {
        if (err) *err = "Limite de " + std::to_string(maxCharacters) + " personagens";
        return nullptr;
    }
    for (auto& c : a.characters)
        if (c.name == clean) {
            if (err) *err = "Você já tem um personagem com esse nome";
            return nullptr;
        }
    Character c;
    c.id = nextCharId_++;
    c.name = clean;
    c.model = model;
    c.money = startMoney;
    c.bank = startBank;
    c.created = unixNow();
    a.characters.push_back(std::move(c));
    dirty_ = true;
    return &a.characters.back();
}

Character* AccountStore::character(Account& a, uint32_t id) {
    for (auto& c : a.characters)
        if (c.id == id) return &c;
    return nullptr;
}

bool AccountStore::deleteCharacter(Account& a, uint32_t id) {
    auto it = std::find_if(a.characters.begin(), a.characters.end(), [&](const Character& c) { return c.id == id; });
    if (it == a.characters.end()) return false;
    a.characters.erase(it);
    dirty_ = true;
    return true;
}

void AccountStore::savePosition(Character& c, float x, float y, float z, float heading) {
    if (!std::isfinite(x) || !std::isfinite(y) || !std::isfinite(z) || !std::isfinite(heading)) return;
    if (c.hasPosition && c.x == x && c.y == y && c.z == z && c.heading == heading) return;
    c.x = x, c.y = y, c.z = z, c.heading = heading;
    c.hasPosition = true;
    c.lastPlayed = unixNow();
    dirty_ = true;
}

bool AccountStore::addMoney(Character& c, int64_t delta, std::string* err) {
    if (c.money + delta < 0) {
        if (err) *err = "Dinheiro insuficiente";
        return false;
    }
    c.money += delta;
    dirty_ = true;
    return true;
}

bool AccountStore::addItem(Character& c, const std::string& item, int64_t delta, std::string* err) {
    if (item.empty() || item.size() > 64) {
        if (err) *err = "Item inválido";
        return false;
    }
    int64_t have = c.inventory.count(item) ? c.inventory[item] : 0;
    if (have + delta < 0) {
        if (err) *err = "Quantidade insuficiente de " + item;
        return false;
    }
    if (have + delta == 0) c.inventory.erase(item);
    else c.inventory[item] = have + delta;
    dirty_ = true;
    return true;
}

} // namespace lvserver
