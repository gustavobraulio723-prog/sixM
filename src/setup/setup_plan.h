#pragma once
// 6M-Setup: lê hosting/setup-manifest.json e decide o que fazer com cada arquivo (sem rede, testável).
#include "core/common.h"
#include <nlohmann/json.hpp>

namespace lv::setup {

struct File {
    std::string path, sha256;
    int64_t size = 0;
    bool keep = false; // true = arquivo do jogador (sixm.ini, launcher.config.json): nunca sobrescreve
};

struct Manifest {
    std::string version, baseUrl, launcher, gameExecutable;
    std::vector<File> files;
    int64_t totalBytes() const {
        int64_t t = 0;
        for (auto& f : files) t += f.size;
        return t;
    }
};

inline bool protectedName(const std::string& p) {
    std::string l = toLower(p);
    return l.find("account") != std::string::npos || l.find("conta") != std::string::npos ||
           l.find("license.key") != std::string::npos;
}

inline Manifest parseManifest(const std::string& text) {
    auto j = nlohmann::json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_object()) throw Error("Lista de arquivos do instalador inválida.");
    Manifest m;
    m.version = j.value("version", "");
    m.baseUrl = j.value("baseUrl", "");
    m.launcher = j.value("launcher", "");
    m.gameExecutable = j.value("gameExecutable", "game_scarlett_master.exe");
    checkUrl(m.baseUrl);
    if (m.baseUrl.empty() || m.baseUrl.back() != '/') throw Error("baseUrl precisa terminar com /");
    if (!j.contains("files") || !j["files"].is_array() || j["files"].empty()) throw Error("Lista de arquivos vazia.");
    for (auto& e : j["files"]) {
        File f;
        f.path = e.value("path", "");
        f.sha256 = toLower(e.value("sha256", ""));
        f.size = e.value("size", (int64_t)-1);
        f.keep = e.value("keep", false);
        if (f.path.empty() || f.size < 0 || !isHex64(f.sha256)) throw Error("Arquivo inválido na lista: " + f.path);
        safeJoin(fs::path(L"C:\\x"), f.path); // recusa .. e caminhos absolutos
        if (protectedName(f.path)) throw Error("A lista não pode trazer contas/licença: " + f.path);
        m.files.push_back(f);
    }
    if (m.launcher.empty()) throw Error("Falta \"launcher\" na lista.");
    return m;
}

enum class Action { Download, SkipSame, KeepPlayer };

// existingSize < 0 = não existe. sha só é calculado (lazy) quando o tamanho bate.
inline Action decide(const File& f, int64_t existingSize, const std::function<std::string()>& existingSha) {
    if (existingSize >= 0 && f.keep) return Action::KeepPlayer;
    if (existingSize == f.size && toLower(existingSha()) == f.sha256) return Action::SkipSame;
    return Action::Download;
}

// A pasta escolhida é a do jogo? (tem o executável)
inline bool looksLikeGameDir(const fs::path& d, const std::string& exe) { return fileSize(d / widen(exe)) > 0; }

} // namespace lv::setup
