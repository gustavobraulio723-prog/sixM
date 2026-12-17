#pragma once
// 6M-Setup: lê hosting/setup-manifest.json e decide o que fazer com cada arquivo (sem rede, testável).
#include "core/common.h"
#include <nlohmann/json.hpp>
#include <cctype>

namespace lv::setup {

struct File {
    std::string path, sha256;
    int64_t size = 0;
    bool keep = false; // true = arquivo do jogador (sixm.ini, launcher.config.json): nunca sobrescreve
};

// Canais de atualização (como o production/beta do FiveM). Cada canal tem a sua lista assinada:
// stable -> hosting/setup-manifest.json, beta -> hosting/setup-manifest-beta.json (+ ".sig" ao lado).
inline bool validChannel(const std::string& c) { return c == "stable" || c == "beta"; }
inline std::string manifestFileFor(const std::string& channel) {
    return channel == "stable" ? "setup-manifest.json" : "setup-manifest-" + channel + ".json";
}
constexpr int kManifestFormat = 2; // "manifestVersion" que este 6M-Setup entende

struct Manifest {
    std::string version, baseUrl, launcher, gameExecutable;
    std::string channel = "stable", bootstrapper; // bootstrapper: caminho do próprio 6M-Setup.exe na lista (opcional)
    std::string clientBuild;                      // 12 hex do SHA-256 do sixm-core.bin (o que o servidor exige)
    int manifestVersion = 1;
    std::vector<File> files;
    const File* find(const std::string& p) const {
        for (auto& f : files)
            if (f.path == p) return &f;
        return nullptr;
    }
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
    m.channel = j.value("channel", "stable");
    m.bootstrapper = j.value("bootstrapper", "");
    m.clientBuild = j.value("clientBuild", "");
    m.manifestVersion = j.value("manifestVersion", 1);
    if (m.manifestVersion > kManifestFormat)
        throw Error("Este 6M-Setup é antigo demais para a lista nova. Baixe o 6M-Setup.exe de novo.");
    if (!validChannel(m.channel)) throw Error("Canal desconhecido na lista: " + m.channel);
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
    if (!m.bootstrapper.empty() && !m.find(m.bootstrapper)) throw Error("O 6M-Setup.exe não está na lista: " + m.bootstrapper);
    return m;
}

// Versão da lista: "AAAA.MM.DD.HHMM" (mesmo tamanho), então comparar texto = comparar data.
// Recusa voltar para uma lista mais velha do mesmo canal (alguém servindo arquivo antigo).
inline bool isRollback(const std::string& installedVersion, const std::string& installedChannel, const Manifest& m) {
    return !installedVersion.empty() && installedChannel == m.channel && installedVersion.size() == m.version.size() &&
           m.version < installedVersion;
}

// "a1b2..." -> bytes. Vazio se não for hex de tamanho par.
inline std::string unhex(const std::string& h) {
    auto v = [](char c) -> int {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return c - 'a' + 10;
        if (c >= 'A' && c <= 'F') return c - 'A' + 10;
        return -1;
    };
    std::string out;
    std::string t;
    for (char c : h)
        if (!std::isspace((unsigned char)c)) t += c;
    if (t.size() % 2) return "";
    for (size_t i = 0; i < t.size(); i += 2) {
        int a = v(t[i]), b = v(t[i + 1]);
        if (a < 0 || b < 0) return "";
        out += (char)(a * 16 + b);
    }
    return out;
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

// bindings.ini do VODKA (pasta do jogo): seta para cima = DpadUp abre o celular do GTA VI e o bloqueio
// dentro do jogo não pega (medido). `DpadUp = none` e tira `Right` do `DpadRight` (seta direita = Lucia), mantém o resto
// (CRLF também). false = nada a mudar. Igual ao sixm-play (multiplayer/crates/play).
inline bool fixBindings(const std::string& in, std::string& out) {
    out.clear();
    bool changed = false;
    size_t i = 0;
    while (i < in.size()) {
        size_t nl = in.find('\n', i);
        size_t end = nl == std::string::npos ? in.size() : nl + 1;
        std::string line = in.substr(i, end - i);
        size_t bodyLen = line.size();
        while (bodyLen && (line[bodyLen - 1] == '\n' || line[bodyLen - 1] == '\r')) bodyLen--;
        std::string body = line.substr(0, bodyLen), eol = line.substr(bodyLen);
        size_t eq = body.find('=');
        auto trim = [](std::string v) {
            size_t a = v.find_first_not_of(" \t"), b = v.find_last_not_of(" \t");
            return a == std::string::npos ? std::string() : v.substr(a, b - a + 1);
        };
        std::string key = eq == std::string::npos ? "" : toLower(trim(body.substr(0, eq)));
        if (eq != std::string::npos && trim(body)[0] != '#' && (key == "dpadup" || key == "dpadright")) {
            // DpadUp: tudo sai (celular). DpadRight: sai só Right (troca para a Lucia), E fica.
            std::string val = trim(body.substr(eq + 1)), kept;
            size_t p = 0;
            while (p <= val.size()) {
                size_t c = val.find(',', p);
                if (c == std::string::npos) c = val.size();
                std::string k = trim(val.substr(p, c - p)), kl = toLower(k);
                if (!k.empty() && kl != "none" && key != "dpadup" && kl != "right") kept += (kept.empty() ? "" : ", ") + k;
                p = c + 1;
            }
            if (kept.empty()) kept = "none";
            if (kept != val) {
                out += body.substr(0, eq) + "= " + kept + eol;
                changed = true;
            } else {
                out += line;
            }
        } else {
            out += line;
        }
        i = end;
    }
    return changed;
}

// Aplica em <pasta>\bindings.ini com uma cópia única bindings-backup-multisix.ini. Sem arquivo: nada
// (o VODKA cria o padrão no 1º uso; o sixm-play corrige no próximo início).
inline void fixBindingsFile(const fs::path& dir) {
    try {
        fs::path f = dir / L"bindings.ini";
        if (fileSize(f) <= 0) return;
        std::string in = readFileText(f), out;
        if (!fixBindings(in, out)) return;
        fs::path bak = dir / L"bindings-backup-multisix.ini";
        if (fileSize(bak) < 0) writeFileText(bak, in);
        writeFileText(f, out);
    } catch (...) {}
}

} // namespace lv::setup
