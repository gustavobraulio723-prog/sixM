#include "voice_settings.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace fs = std::filesystem;
using json = nlohmann::json;

static fs::path P(const std::string& s) { return fs::path((const char8_t*)s.c_str()); }

namespace lvvoice {

std::string Settings::defaultPath() {
#ifdef _WIN32
    const char* base = getenv("LOCALAPPDATA");
    return std::string(base ? base : ".") + "\\LeonidaVI\\voice.json";
#else
    const char* home = getenv("HOME");
    return std::string(home ? home : ".") + "/.config/LeonidaVI/voice.json";
#endif
}

void Settings::clamp() {
    micVolume = std::clamp(std::isfinite(micVolume) ? micVolume : 1.f, 0.f, 2.f);
    outputVolume = std::clamp(std::isfinite(outputVolume) ? outputVolume : 1.f, 0.f, 2.f);
    vadDb = std::clamp(std::isfinite(vadDb) ? vadDb : -45.f, -80.f, -5.f);
    rangeIndex = std::clamp(rangeIndex, 0, 7);
    auto key = [](int& k) { if (k < 0 || k > 0xFE) k = 0; };
    key(pttKey);
    key(rangeKey);
    key(muteKey);
    if (inputDevice.size() > 256) inputDevice.resize(256);
    if (outputDevice.size() > 256) outputDevice.resize(256);
}

std::string Settings::toJson() const {
    json j = {{"enabled", enabled},
              {"mode", pushToTalk ? "ptt" : "auto"},
              {"pttKey", pttKey},
              {"rangeKey", rangeKey},
              {"muteKey", muteKey},
              {"inputDevice", inputDevice},
              {"outputDevice", outputDevice},
              {"micVolume", std::round((double)micVolume * 100) / 100},
              {"outputVolume", std::round((double)outputVolume * 100) / 100},
              {"vadDb", std::round((double)vadDb * 10) / 10},
              {"micMuted", micMuted},
              {"deafened", deafened},
              {"rangeIndex", rangeIndex}};
    return j.dump(2);
}

bool Settings::fromJson(const std::string& text) {
    json j = json::parse(text, nullptr, false);
    if (!j.is_object()) return false;
    auto b = [&](const char* k, bool& v) { if (j.contains(k) && j[k].is_boolean()) v = j[k].get<bool>(); };
    auto i = [&](const char* k, int& v) { if (j.contains(k) && j[k].is_number_integer()) v = j[k].get<int>(); };
    auto f = [&](const char* k, float& v) { if (j.contains(k) && j[k].is_number()) v = j[k].get<float>(); };
    auto s = [&](const char* k, std::string& v) { if (j.contains(k) && j[k].is_string()) v = j[k].get<std::string>(); };
    b("enabled", enabled);
    if (j.contains("mode") && j["mode"].is_string()) pushToTalk = j["mode"].get<std::string>() != "auto";
    i("pttKey", pttKey);
    i("rangeKey", rangeKey);
    i("muteKey", muteKey);
    s("inputDevice", inputDevice);
    s("outputDevice", outputDevice);
    f("micVolume", micVolume);
    f("outputVolume", outputVolume);
    f("vadDb", vadDb);
    b("micMuted", micMuted);
    b("deafened", deafened);
    i("rangeIndex", rangeIndex);
    clamp();
    return true;
}

bool Settings::load(const std::string& path) {
    std::ifstream in(P(path), std::ios::binary);
    if (!in) return false;
    std::stringstream ss;
    ss << in.rdbuf();
    return fromJson(ss.str());
}

bool Settings::save(const std::string& path) const {
    std::error_code ec;
    fs::create_directories(P(path).parent_path(), ec);
    std::string tmp = path + ".tmp";
    {
        std::ofstream out(P(tmp), std::ios::binary | std::ios::trunc);
        if (!out) return false;
        out << toJson() << "\n";
        if (!out) return false;
    }
    fs::rename(P(tmp), P(path), ec); // troca atômica: o cliente nunca lê um arquivo pela metade
    if (ec) { // alguns rename() não substituem um arquivo que já existe
        ec.clear();
        fs::remove(P(path), ec);
        fs::rename(P(tmp), P(path), ec);
    }
    return !ec;
}

std::string keyName(int vk) {
    if (vk == 0) return "Nenhuma";
    if ((vk >= '0' && vk <= '9') || (vk >= 'A' && vk <= 'Z')) return std::string(1, (char)vk);
    if (vk >= 0x70 && vk <= 0x87) return "F" + std::to_string(vk - 0x6F);
    if (vk >= 0x60 && vk <= 0x69) return "Num " + std::to_string(vk - 0x60);
    switch (vk) {
    case 0x01: return "Mouse esquerdo";
    case 0x02: return "Mouse direito";
    case 0x04: return "Mouse meio";
    case 0x05: return "Mouse 4";
    case 0x06: return "Mouse 5";
    case 0x08: return "Backspace";
    case 0x09: return "Tab";
    case 0x0D: return "Enter";
    case 0x10: return "Shift";
    case 0x11: return "Ctrl";
    case 0x12: return "Alt";
    case 0x14: return "Caps Lock";
    case 0x20: return "Espaço";
    case 0x21: return "Page Up";
    case 0x22: return "Page Down";
    case 0x23: return "End";
    case 0x24: return "Home";
    case 0x25: return "Seta esquerda";
    case 0x26: return "Seta cima";
    case 0x27: return "Seta direita";
    case 0x28: return "Seta baixo";
    case 0x2D: return "Insert";
    case 0x2E: return "Delete";
    case 0xA0: return "Shift esquerdo";
    case 0xA1: return "Shift direito";
    case 0xA2: return "Ctrl esquerdo";
    case 0xA3: return "Ctrl direito";
    case 0xA4: return "Alt esquerdo";
    case 0xA5: return "Alt direito";
    case 0xC0: return "'";
    case 0xBA: return "Ç";
    case 0xBC: return ",";
    case 0xBE: return ".";
    case 0xBF: return ";";
    case 0xBD: return "-";
    case 0xBB: return "=";
    case 0xDB: return "´";
    case 0xDD: return "[";
    case 0xDC: return "]";
    case 0xE2: return "\\";
    }
    char b[16];
    snprintf(b, sizeof b, "Tecla %d", vk);
    return b;
}

} // namespace lvvoice
