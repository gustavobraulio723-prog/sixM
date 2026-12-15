#pragma once
// Personagens da conta (tela "Personagens" do launcher).
// Por enquanto ficam num JSON local (%APPDATA%\LeonidaVIOnline\characters.json).
// O formato de cada personagem (toJson/fromJson) é o mesmo que o servidor vai mandar/receber depois:
//   lista:   {"type":"characters","account":"...","selected":"id","characters":[Character...]}
//   criar:   {"type":"character.create","character":Character}   (o servidor devolve com "id")
//   apagar:  {"type":"character.delete","id":"..."}
//   escolher:{"type":"character.select","id":"..."}
// Para trocar pelo servidor basta mudar load()/save()/create()/remove() de Store; a tela não muda.
//
// IMPORTANTE: os valores de rosto/cabelo/roupa são só índices e números 0..1 do launcher.
// Como eles viram aparência DENTRO do GTA VI é DESCONHECIDO (nenhuma nativa/offset de aparência medido
// em game.rs/HANDOFF.md). Nada disto é aplicado no jogo ainda.
#include <nlohmann/json.hpp>

#include <algorithm>
#include <chrono>
#include <cctype>
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>

namespace chars {
using json = nlohmann::json;

constexpr int kFaceCount = 6;
inline const char* const kFaceLabels[kFaceCount] = {"Formato do rosto", "Tom de pele", "Olhos", "Nariz", "Queixo", "Sobrancelhas"};
inline const char* const kFaceKeys[kFaceCount] = {"shape", "skin", "eyes", "nose", "jaw", "brows"};
constexpr int kHairStyles = 12, kHairColors = 10, kTops = 16, kLegs = 12, kShoes = 10;

struct Character {
    std::string id, name;
    int sex = 0;                 // 0 masculino, 1 feminino
    float face[kFaceCount] = {0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.5f};
    int hairStyle = 0, hairColor = 0;
    int top = 0, legs = 0, shoes = 0;
    int64_t created = 0;         // segundos desde 1970
};

inline json toJson(const Character& c) {
    json face = json::object();
    for (int i = 0; i < kFaceCount; ++i) face[kFaceKeys[i]] = c.face[i];
    return {{"id", c.id}, {"name", c.name}, {"sex", c.sex == 1 ? "female" : "male"}, {"face", face},
            {"hair", {{"style", c.hairStyle}, {"color", c.hairColor}}},
            {"outfit", {{"top", c.top}, {"legs", c.legs}, {"shoes", c.shoes}}}, {"created", c.created}};
}

inline bool fromJson(const json& j, Character& c) {
    if (!j.is_object() || !j.contains("name") || !j["name"].is_string()) return false;
    auto num = [](const json& o, const char* k, double d) { return o.is_object() && o.contains(k) && o[k].is_number() ? o[k].get<double>() : d; };
    c.id = j.value("id", std::string());
    c.name = j["name"].get<std::string>();
    c.sex = j.value("sex", std::string("male")) == "female" ? 1 : 0;
    json face = j.value("face", json::object());
    for (int i = 0; i < kFaceCount; ++i) c.face[i] = std::clamp((float)num(face, kFaceKeys[i], 0.5), 0.f, 1.f);
    json hair = j.value("hair", json::object()), out = j.value("outfit", json::object());
    c.hairStyle = std::clamp((int)num(hair, "style", 0), 0, kHairStyles - 1);
    c.hairColor = std::clamp((int)num(hair, "color", 0), 0, kHairColors - 1);
    c.top = std::clamp((int)num(out, "top", 0), 0, kTops - 1);
    c.legs = std::clamp((int)num(out, "legs", 0), 0, kLegs - 1);
    c.shoes = std::clamp((int)num(out, "shoes", 0), 0, kShoes - 1);
    c.created = (int64_t)num(j, "created", 0);
    return true;
}

// Nome: 2 a 24 caracteres, letras/números/espaço/'-. Devolve vazio se inválido.
inline std::string sanitizeName(const std::string& in) {
    std::string o;
    for (unsigned char ch : in) {
        if (ch >= 128 || isalnum(ch) || ch == ' ' || ch == '-' || ch == '\'' || ch == '.') {
            if (ch == ' ' && (o.empty() || o.back() == ' ')) continue;
            o += (char)ch;
        }
    }
    while (!o.empty() && o.back() == ' ') o.pop_back();
    if (o.size() < 2 || o.size() > 24 * 2) return {};
    return o;
}

constexpr int kMaxCharacters = 5;

struct Store {
    std::string account, selected;
    std::vector<Character> list;

    json toJson() const {
        json arr = json::array();
        for (auto& c : list) arr.push_back(chars::toJson(c));
        return {{"type", "characters"}, {"version", 1}, {"account", account}, {"selected", selected}, {"characters", arr}};
    }
    void fromJson(const json& j) {
        list.clear();
        selected.clear();
        if (!j.is_object()) return;
        account = j.value("account", account);
        selected = j.value("selected", std::string());
        if (j.contains("characters") && j["characters"].is_array())
            for (auto& e : j["characters"]) {
                Character c;
                if (chars::fromJson(e, c) && !c.id.empty()) list.push_back(c);
            }
        if (!find(selected)) selected.clear();
    }
    const Character* find(const std::string& id) const {
        for (auto& c : list)
            if (c.id == id) return &c;
        return nullptr;
    }
    // local: gera o id; no servidor isso vem na resposta
    bool create(Character c) {
        if ((int)list.size() >= kMaxCharacters) return false;
        c.name = sanitizeName(c.name);
        if (c.name.empty()) return false;
        c.created = (int64_t)std::chrono::duration_cast<std::chrono::seconds>(std::chrono::system_clock::now().time_since_epoch()).count();
        char buf[32];
        uint64_t t = (uint64_t)std::chrono::steady_clock::now().time_since_epoch().count();
        std::snprintf(buf, sizeof buf, "c%llx", (unsigned long long)(t ^ (list.size() * 0x9E3779B97F4A7C15ull)));
        c.id = buf;
        list.push_back(c);
        selected = c.id;
        return true;
    }
    void remove(const std::string& id) {
        list.erase(std::remove_if(list.begin(), list.end(), [&](const Character& c) { return c.id == id; }), list.end());
        if (selected == id) selected = list.empty() ? std::string() : list.front().id;
    }
};

} // namespace chars
