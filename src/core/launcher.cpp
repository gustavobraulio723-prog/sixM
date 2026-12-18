#include "launcher.h"
#include "net.h"
#include "i18n.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <cctype>
#include <cstring>
#include <ctime>
#include <cwchar>
#include <windows.h>
#include <shellapi.h>

#include <nlohmann/json.hpp>

#include <algorithm>
#include <chrono>
#include <cwctype>
#include <regex>
#include <set>
#include <thread>

using json = nlohmann::json;
using ojson = nlohmann::ordered_json;

namespace lv {

static const char* kStateFile = ".leonida-state.json";

namespace {
template <class J>
std::string str(const J& j, const char* k, const std::string& def = "") {
    auto it = j.find(k);
    return (it != j.end() && it->is_string()) ? it->template get<std::string>() : def;
}
template <class J>
int64_t num(const J& j, const char* k, int64_t def = 0) {
    auto it = j.find(k);
    return (it != j.end() && it->is_number_integer()) ? it->template get<int64_t>() : def;
}
template <class J>
std::vector<std::string> strs(const J& j, const char* k) {
    std::vector<std::string> out;
    auto it = j.find(k);
    if (it != j.end() && it->is_array())
        for (auto& v : *it)
            if (v.is_string()) out.push_back(v.template get<std::string>());
    return out;
}
json parseObj(const std::string& text, const char* what) {
    json j = json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_object()) throw Error(trf("{1} não é um JSON válido", {what}));
    return j;
}
double seconds(std::chrono::steady_clock::time_point t0) {
    return std::max(std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count(), 0.001);
}
} // namespace

// ================================================================ manifest

uint64_t Manifest::totalBytes() const {
    uint64_t t = 0;
    for (auto& f : files) t += f.size;
    return t;
}

std::string Manifest::fileUrl(const std::string& rel) const {
    static const char* hex = "0123456789ABCDEF";
    std::string out = baseUrl;
    if (out.empty() || out.back() != '/') out += '/';
    for (unsigned char c : rel) {
        if (isalnum(c) || c == '-' || c == '_' || c == '.' || c == '~' || c == '/') out += (char)c;
        else if (c == '\\') out += '/';
        else { out += '%'; out += hex[c >> 4]; out += hex[c & 15]; }
    }
    return out;
}

Manifest parseManifest(const std::string& text) {
    json j = parseObj(text, "Manifest");
    Manifest m;
    m.version = str(j, "version");
    m.executable = str(j, "executable");
    m.baseUrl = str(j, "baseUrl");
    if (m.version.empty()) throw Error(tr("Manifest sem \"version\""));
    if (m.executable.empty()) throw Error(tr("Manifest sem \"executable\""));
    checkUrl(m.baseUrl);
    auto it = j.find("files");
    if (it == j.end() || !it->is_array() || it->empty()) throw Error(tr("Manifest sem \"files\""));
    std::set<std::string> seen;
    for (auto& f : *it) {
        ManifestFile mf;
        mf.path = str(f, "path");
        int64_t sz = num(f, "size", -1);
        mf.sha256 = toLower(str(f, "sha256"));
        if (mf.path.empty()) throw Error(tr("Arquivo sem \"path\" no manifest"));
        if (sz < 0) throw Error(trf("Tamanho inválido: {1}", {mf.path}));
        if (!isHex64(mf.sha256)) throw Error(trf("sha256 inválido: {1}", {mf.path}));
        safeJoin(L"C:\\root", mf.path);
        if (!seen.insert(toLower(mf.path)).second) throw Error(trf("Arquivo duplicado no manifest: {1}", {mf.path}));
        mf.size = (uint64_t)sz;
        m.files.push_back(std::move(mf));
    }
    if (!seen.count(toLower(m.executable))) throw Error(tr("O \"executable\" precisa estar na lista de \"files\""));
    auto lu = j.find("launcher");
    if (lu != j.end() && lu->is_object()) {
        LauncherUpdate u;
        u.version = str(*lu, "version");
        u.url = str(*lu, "url");
        int64_t sz = num(*lu, "size", -1);
        u.sha256 = toLower(str(*lu, "sha256"));
        if (u.version.empty() || u.url.empty() || sz <= 0 || !isHex64(u.sha256))
            throw Error(tr("\"launcher\" no manifest precisa de version, url, size e sha256"));
        if (u.url.find("://") == std::string::npos) u.url = m.fileUrl(u.url);
        checkUrl(u.url);
        u.size = (uint64_t)sz;
        m.launcher = u;
    }
    return m;
}

int compareVersions(const std::string& a, const std::string& b) {
    size_t i = 0, k = 0;
    while (i < a.size() || k < b.size()) {
        uint64_t x = 0, y = 0;
        while (i < a.size() && isdigit((unsigned char)a[i])) x = x * 10 + (a[i++] - '0');
        while (k < b.size() && isdigit((unsigned char)b[k])) y = y * 10 + (b[k++] - '0');
        if (x != y) return x < y ? -1 : 1;
        while (i < a.size() && !isdigit((unsigned char)a[i])) ++i;
        while (k < b.size() && !isdigit((unsigned char)b[k])) ++k;
    }
    return 0;
}

static std::string readStateVersion(const fs::path& dir) {
    try {
        json j = json::parse(readFileText(dir / kStateFile), nullptr, false);
        return j.is_object() ? str(j, "version") : "";
    } catch (...) {
        return "";
    }
}

InstallStatus checkStatus(const Manifest& m, const fs::path& dir) {
    std::string v = readStateVersion(dir);
    if (v.empty()) return InstallStatus::NotInstalled;
    if (v != m.version) return InstallStatus::Update;
    for (auto& f : m.files)
        if (fileSize(safeJoin(dir, f.path)) != (int64_t)f.size) return InstallStatus::Repair;
    return InstallStatus::Ready;
}

static void downloadFile(const std::string& url, const fs::path& dest, uint64_t size, const std::string& sha,
                         const std::function<void(uint64_t, bool)>& onBytes, const std::atomic<bool>& cancel) {
    fs::path part = dest;
    part += L".part";
    createDirs(dest.parent_path());
    int64_t have = std::max<int64_t>(fileSize(part), 0);
    if ((uint64_t)have > size) {
        removeFile(part);
        have = 0;
    }
    if ((uint64_t)have < size || size == 0) {
        File out;
        httpStream(
            url, have,
            [&](int st) {
                if (st == 416) {
                    removeFile(part);
                    throw Error(tr("Servidor recusou o resume; tentando de novo do zero"));
                }
                if (st != 200 && st != 206)
                    throw Error(trf("HTTP {1} ao baixar {2}", {std::to_string(st), pathStr(dest.filename())}));
                bool append = st == 206 && have > 0;
                if (!append) have = 0; // servidor ignorou o Range: recomeça
                out.open(part, append ? File::Append : File::Write);
                if (have > 0) onBytes((uint64_t)have, true);
            },
            [&](const char* d, size_t n) {
                out.write(d, n);
                onBytes(n, false);
            },
            &cancel);
    }
    int64_t fin = fileSize(part);
    if (fin != (int64_t)size)
        throw Error(trf("Tamanho incorreto em {1} ({2} != {3})", {pathStr(dest.filename()), std::to_string(fin), std::to_string(size)}));
    if (sha256File(part, &cancel) != sha) {
        removeFile(part);
        throw Error(trf("Hash incorreto em {1} (arquivo corrompido ou adulterado)", {pathStr(dest.filename())}));
    }
    if (!MoveFileExW(part.c_str(), dest.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
        throw Error(trf("Não foi possível gravar {1} (arquivo em uso?)", {pathStr(dest)}));
}

static fs::path selfExe() {
    std::wstring buf(32768, L'\0');
    DWORD n = GetModuleFileNameW(nullptr, buf.data(), (DWORD)buf.size());
    buf.resize(n);
    return fs::path(buf);
}

void cleanupSelfUpdate() {
    fs::path old = selfExe();
    old += L".old";
    DeleteFileW(old.c_str());
}

bool selfUpdate(const Manifest& m, const std::string& current, const std::atomic<bool>& cancel) {
    if (!m.launcher || compareVersions(m.launcher->version, current) <= 0) return false;
    const auto& u = *m.launcher;
    fs::path exe = selfExe(), fresh = exe, old = exe;
    fresh += L".new";
    old += L".old";
    if (fileSize(exe) == (int64_t)u.size && sha256File(exe, &cancel) == u.sha256) return false; // já é este
    downloadFile(u.url, fresh, u.size, u.sha256, [](uint64_t, bool) {}, cancel);
    DeleteFileW(old.c_str());
    // Windows deixa renomear um .exe em execução (mas não sobrescrever).
    if (!MoveFileExW(exe.c_str(), old.c_str(), MOVEFILE_REPLACE_EXISTING))
        throw Error(tr("Não foi possível trocar o launcher (pasta sem permissão de escrita?)"));
    if (!MoveFileExW(fresh.c_str(), exe.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        MoveFileExW(old.c_str(), exe.c_str(), MOVEFILE_REPLACE_EXISTING);
        throw Error(tr("Não foi possível gravar o launcher novo"));
    }
    return true;
}

InstallResult install(const Manifest& m, const fs::path& dir, const ProgressFn& onProgress, const std::atomic<bool>& cancel) {
    createDirs(dir);
    auto report = [&](const Progress& p) { if (onProgress) onProgress(p); };

    // 1) verificação: descobre o que falta ou está corrompido
    std::vector<const ManifestFile*> todo;
    int count = (int)m.files.size();
    for (int i = 0; i < count; i++) {
        if (cancel) throw Cancelled();
        auto& f = m.files[i];
        fs::path dest = safeJoin(dir, f.path);
        report({Progress::Verifying, f.path, i + 1, count, 0, 0, 0});
        bool ok = fileSize(dest) == (int64_t)f.size && sha256File(dest, &cancel) == f.sha256;
        if (!ok) todo.push_back(&f);
    }

    // 2) download
    uint64_t total = 0, done = 0;
    for (auto* f : todo) total += f->size;
    auto t0 = std::chrono::steady_clock::now();
    auto lastEmit = t0 - std::chrono::seconds(1);
    for (int i = 0; i < (int)todo.size(); i++) {
        auto& f = *todo[i];
        fs::path dest = safeJoin(dir, f.path);
        auto emit = [&](bool force) {
            auto now = std::chrono::steady_clock::now();
            if (!force && now - lastEmit < std::chrono::milliseconds(100)) return;
            lastEmit = now;
            report({Progress::Downloading, f.path, i + 1, (int)todo.size(), done, total, done / seconds(t0)});
        };
        for (int attempt = 1;; attempt++) {
            uint64_t counted = 0;
            try {
                downloadFile(m.fileUrl(f.path), dest, f.size, f.sha256, [&](uint64_t n, bool resume) {
                    done += n;
                    counted += n;
                    emit(resume);
                }, cancel);
                break;
            } catch (const Cancelled&) {
                throw;
            } catch (const Error&) {
                done -= counted; // o resume recontará
                if (attempt >= 3) throw;
                for (int k = 0; k < attempt * 10; k++) {
                    if (cancel) throw Cancelled();
                    std::this_thread::sleep_for(std::chrono::milliseconds(100));
                }
            }
        }
        emit(true);
    }

    json st = {{"version", m.version}, {"installedAt", (int64_t)time(nullptr)}};
    writeFileText(dir / kStateFile, st.dump(2));
    report({Progress::Done, "", (int)todo.size(), (int)todo.size(), total, total, 0});
    return {(int)todo.size(), total};
}

// ================================================================ jogo original

GameCheck parseGameCheck(const std::string& text) {
    json j = parseObj(text, "gamecheck.json");
    GameCheck g;
    g.gameVersion = str(j, "gameVersion");
    g.executable = str(j, "executable");
    if (g.executable.empty()) throw Error(tr("gamecheck sem \"executable\""));
    auto it = j.find("files");
    if (it == j.end() || !it->is_array() || it->empty()) throw Error(tr("gamecheck sem \"files\""));
    std::set<std::string> seen;
    for (auto& f : *it) {
        GameCheckFile gf;
        gf.path = str(f, "path");
        int64_t sz = num(f, "size", -1);
        gf.sha256 = toLower(str(f, "sha256"));
        if (gf.path.empty()) throw Error(tr("Arquivo sem \"path\" no gamecheck"));
        safeJoin(L"C:\\root", gf.path);
        if (sz < 0) throw Error(trf("Tamanho inválido no gamecheck: {1}", {gf.path}));
        if (!gf.sha256.empty() && !isHex64(gf.sha256)) throw Error(trf("sha256 inválido no gamecheck: {1}", {gf.path}));
        if (!seen.insert(toLower(gf.path)).second) throw Error(trf("Arquivo duplicado no gamecheck: {1}", {gf.path}));
        gf.size = (uint64_t)sz;
        g.files.push_back(std::move(gf));
    }
    if (!seen.count(toLower(g.executable))) throw Error(tr("O \"executable\" precisa estar em \"files\""));
    return g;
}

std::vector<std::string> VerifyResult::problems() const {
    std::vector<std::string> out;
    for (auto& f : missing) out.push_back("ausente: " + f);
    for (auto& f : sizeMismatch) out.push_back("tamanho diferente: " + f);
    for (auto& f : hashMismatch) out.push_back("alterado: " + f);
    return out;
}

VerifyResult verifyGame(const fs::path& dir, const GameCheck& gc, bool deep,
                        const std::function<void(const VerifyProgress&)>& onProgress, const std::atomic<bool>* cancel) {
    VerifyResult r;
    uint64_t total = 0, done = 0;
    if (deep)
        for (auto& f : gc.files)
            if (!f.sha256.empty()) total += f.size;
    int count = (int)gc.files.size();
    for (int i = 0; i < count; i++) {
        if (cancel && *cancel) throw Cancelled();
        auto& f = gc.files[i];
        fs::path full = safeJoin(dir, f.path);
        if (onProgress) onProgress({f.path, i + 1, count, done, total});
        r.checked++;
        int64_t sz = fileSize(full);
        if (sz < 0) { r.missing.push_back(f.path); continue; }
        if ((uint64_t)sz != f.size) { r.sizeMismatch.push_back(f.path); continue; }
        if (deep && !f.sha256.empty()) {
            std::string got = sha256File(full, cancel, [&](uint64_t n) {
                done += n;
                if (onProgress) onProgress({f.path, i + 1, count, done, total});
            });
            if (got != f.sha256) r.hashMismatch.push_back(f.path);
        }
    }
    return r;
}

// ================================================================ configuração

void ServerInfo::applyLive(const std::string& text) {
    json j = json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_object()) return;
    if (auto v = str(j, "name"); !v.empty()) name = v;
    if (j.contains("description")) description = str(j, "description");
    if (j.contains("version")) version = str(j, "version");
    players = (int)std::max<int64_t>(num(j, "players", players), 0);
    maxPlayers = (int)std::max<int64_t>(num(j, "maxPlayers", maxPlayers), 0);
    if (j.contains("tags")) {
        tags = strs(j, "tags");
        if (tags.size() > 8) tags.resize(8);
    }
    if (auto it = j.find("password"); it != j.end() && it->is_boolean()) needsPassword = it->get<bool>();
    if (auto it = j.find("requireLicense"); it != j.end() && it->is_boolean()) requireLicense = it->get<bool>();
    if (j.contains("clientVersion")) {
        std::string v = str(j, "clientVersion");
        if (size_t plus = v.find('+'); plus != std::string::npos) v = v.substr(plus + 1);
        clientVersion.clear();
        for (char c : v) {
            if (!std::isxdigit((unsigned char)c)) { clientVersion.clear(); break; }
            if (clientVersion.size() < 12) clientVersion += (char)std::tolower((unsigned char)c);
        }
        if (clientVersion.size() < 12) clientVersion.clear(); // texto estranho = não exige nada (o servidor recusa se precisar)
    }
    if (auto it = j.find("loadingScreen"); it != j.end()) {
        loading = {};
        loadingUrl.clear();
        if (it->is_object()) loading = parseLoadingScreen(it->dump());
        else if (it->is_string()) {
            std::string u = it->get<std::string>();
            try { checkUrl(u); loadingUrl = u; } catch (...) {}
        }
    }
}

static std::string clip(std::string s, size_t max) {
    if (s.size() <= max) return s;
    size_t n = max;
    while (n > 0 && ((unsigned char)s[n] & 0xC0) == 0x80) n--; // não corta no meio de um caractere UTF-8
    s.resize(n);
    return s + "…";
}

LoadingScreen parseLoadingScreen(const std::string& text) {
    LoadingScreen ls;
    if (text.size() > LoadingScreen::kMaxJsonBytes) return ls;
    json j = json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_object()) return ls;
    auto url = [&](const char* k) {
        std::string u = str(j, k);
        if (u.empty() || u.size() > 2048) return std::string();
        try { checkUrl(u); } catch (...) { return std::string(); }
        return u;
    };
    ls.image = url("image");
    ls.music = url("music");
    ls.title = clip(str(j, "title"), 80);
    ls.text = clip(str(j, "text"), 1200);
    std::string c = str(j, "color");
    if (c.size() == 7 && c[0] == '#' && std::all_of(c.begin() + 1, c.end(), [](char ch) { return std::isxdigit((unsigned char)ch); }))
        ls.color = 0xFF000000u | (uint32_t)std::stoul(c.substr(1), nullptr, 16);
    for (auto& r : strs(j, "rules")) {
        if (ls.rules.size() >= 12) break;
        if (!r.empty()) ls.rules.push_back(clip(r, 200));
    }
    return ls;
}

bool sniffImage(const std::string& b, int* w, int* h) {
    auto u8 = [&](size_t i) { return (uint32_t)(unsigned char)b[i]; };
    int W = 0, H = 0;
    if (b.size() >= 24 && b.compare(0, 8, "\x89PNG\r\n\x1a\n") == 0 && b.compare(12, 4, "IHDR") == 0) {
        W = (int)(u8(16) << 24 | u8(17) << 16 | u8(18) << 8 | u8(19));
        H = (int)(u8(20) << 24 | u8(21) << 16 | u8(22) << 8 | u8(23));
    } else if (b.size() >= 4 && u8(0) == 0xFF && u8(1) == 0xD8 && u8(2) == 0xFF) {
        // percorre os segmentos até o SOF (C0..CF, menos C4/C8/CC)
        size_t i = 2;
        while (i + 9 < b.size()) {
            if (u8(i) != 0xFF) return false;
            uint32_t m = u8(i + 1);
            if (m == 0xFF) { i++; continue; }
            if (m == 0xD8 || (m >= 0xD0 && m <= 0xD7) || m == 0x01) { i += 2; continue; }
            uint32_t len = u8(i + 2) << 8 | u8(i + 3);
            if (len < 2) return false;
            if (m >= 0xC0 && m <= 0xCF && m != 0xC4 && m != 0xC8 && m != 0xCC) {
                H = (int)(u8(i + 5) << 8 | u8(i + 6));
                W = (int)(u8(i + 7) << 8 | u8(i + 8));
                break;
            }
            i += 2 + len;
        }
    } else {
        return false;
    }
    if (W <= 0 || H <= 0 || W > LoadingScreen::kMaxImageSide || H > LoadingScreen::kMaxImageSide) return false;
    if (w) *w = W;
    if (h) *h = H;
    return true;
}

bool sniffAudio(const std::string& b) {
    if (b.size() < 12) return false;
    if (b.compare(0, 3, "ID3") == 0) return true;                                         // MP3 com tag
    if ((unsigned char)b[0] == 0xFF && ((unsigned char)b[1] & 0xE0) == 0xE0) return true; // quadro MP3
    return b.compare(0, 4, "RIFF") == 0 && b.compare(8, 4, "WAVE") == 0;
}

template <class J>
static ServerInfo serverFrom(const J& s) {
    ServerInfo si;
    si.name = str(s, "name");
    si.host = str(s, "host");
    si.port = (int)num(s, "port", 0);
    si.description = str(s, "description");
    si.version = str(s, "version");
    si.infoUrl = str(s, "infoUrl");
    if (auto it = s.find("loadingScreen"); it != s.end()) {
        if (it->is_object()) si.loading = parseLoadingScreen(it->dump());
        else if (it->is_string()) {
            // URL ruim só desliga a tela personalizada; o servidor continua na lista
            std::string u = it->template get<std::string>();
            try { if (u.size() <= 2048) { checkUrl(u); si.loadingUrl = u; } } catch (...) {}
        }
    }
    si.tags = strs(s, "tags");
    si.players = (int)std::max<int64_t>(num(s, "players", 0), 0);
    si.maxPlayers = (int)std::max<int64_t>(num(s, "maxPlayers", 0), 0);
    if (si.host.empty() || si.port < 1 || si.port > 65535) throw Error(trf("Servidor inválido na lista: {1}", {si.display()}));
    if (!si.infoUrl.empty()) checkUrl(si.infoUrl);
    return si;
}

std::vector<ServerInfo> parseServerList(const std::string& text, bool allowEmpty) {
    json j = json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_array()) throw Error(tr("Lista de servidores não é um JSON válido"));
    std::vector<ServerInfo> out;
    for (auto& s : j) out.push_back(serverFrom(s));
    if (out.empty() && !allowEmpty) throw Error(tr("Lista de servidores vazia"));
    return out;
}

std::vector<ServerInfo> mergeServerLists(const std::vector<ServerInfo>& fixed, const std::vector<ServerInfo>& pub, size_t maxPublic) {
    std::vector<ServerInfo> out;
    std::set<std::string> seen;
    for (auto& s : fixed)
        if (seen.insert(toLower(s.key())).second) out.push_back(s);
    size_t n = 0;
    for (auto& s : pub) {
        if (n >= maxPublic) break;
        if (seen.insert(toLower(s.key())).second) { out.push_back(s); n++; }
    }
    return out;
}

std::vector<std::string> parsePlayerNames(const std::string& text) {
    std::vector<std::string> out;
    json j = json::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_array()) return out;
    for (auto& p : j)
        if (p.is_object() && out.size() < 256) {
            auto n = str(p, "name");
            if (!n.empty()) out.push_back(n.substr(0, 40));
        }
    return out;
}

bool parseHostPort(const std::string& text, std::string& host, int& port) {
    std::string t = text;
    t.erase(0, t.find_first_not_of(" \t"));
    t.erase(t.find_last_not_of(" \t") + 1);
    port = 30120;
    std::string portStr;
    if (!t.empty() && t.front() == '[') { // [IPv6]:porta
        size_t e = t.find(']');
        if (e == std::string::npos) return false;
        std::string rest = t.substr(e + 1);
        t = t.substr(1, e - 1);
        if (!rest.empty()) {
            if (rest[0] != ':') return false;
            portStr = rest.substr(1);
        }
    } else if (std::count(t.begin(), t.end(), ':') == 1) {
        size_t c = t.find(':');
        portStr = t.substr(c + 1);
        t = t.substr(0, c);
    }
    if (!portStr.empty() || (text.find(']') != std::string::npos && text.back() == ':')) {
        if (portStr.empty() || portStr.size() > 5 || !std::all_of(portStr.begin(), portStr.end(), ::isdigit)) return false;
        port = std::stoi(portStr);
    }
    if (t.empty() || port < 1 || port > 65535 || t.find_first_of(" /\\") != std::string::npos) return false;
    host = t;
    return true;
}

std::string LauncherConfig::defaultJson() {
    ojson j = {
        {"name", "Leonida VI Online"},
        {"manifestUrl", "https://SEU-DOMINIO.com/leonida/manifest.json"},
        {"serverListUrl", ""},
        {"servers", ojson::array({ojson{{"name", "Leonida Online #1"}, {"host", "127.0.0.1"}, {"port", 30120}}})},
        {"launchArgs", {"-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}", "-password", "{password}", "-charname", "{charactername}", "-vodka", "{launcherdir}\\jogo"}},
        {"game", ojson{{"name", "Grand Theft Auto VI"},
                       {"path", ""},
                       {"checkUrl", "https://SEU-DOMINIO.com/leonida/gamecheck.json"},
                       {"steamFolderName", ""},
                       {"epicDisplayName", ""},
                       {"searchPaths", ojson::array()},
                       {"registryKeys", ojson::array()}}},
        {"discord", ojson{{"applicationId", "1583578304621969410"}, {"largeImage", "logo"}, {"downloadUrl", ""}}},
    };
    return j.dump(2);
}

LauncherConfig LauncherConfig::load(const fs::path& file, std::string* error) {
    std::string text;
    if (fileSize(file) < 0) {
        text = defaultJson();
        try { writeFileText(file, text); } catch (...) { /* pasta somente leitura */ }
    } else {
        try { text = readFileText(file); } catch (const std::exception& e) {
            if (error) *error = e.what();
            text = defaultJson();
        }
    }
    ojson j = ojson::parse(text, nullptr, false);
    if (j.is_discarded() || !j.is_object()) {
        if (error) *error = tr("launcher.config.json não é um JSON válido. Corrija o arquivo (ao lado do .exe).");
        j = ojson::parse(defaultJson());
    }
    LauncherConfig c;
    c.name = str(j, "name", c.name);
    c.manifestUrl = str(j, "manifestUrl");
    c.serverListUrl = str(j, "serverListUrl");
    c.launchArgs = strs(j, "launchArgs");
    if (auto it = j.find("servers"); it != j.end() && it->is_array())
        for (auto& s : *it) {
            try { c.servers.push_back(serverFrom(s)); } catch (const std::exception& e) {
                if (error && error->empty()) *error = std::string("launcher.config.json: ") + e.what();
            }
        }
    if (auto it = j.find("game"); it != j.end() && it->is_object()) {
        auto& g = *it;
        c.game.name = str(g, "name", c.game.name);
        c.game.path = str(g, "path");
        c.game.checkUrl = str(g, "checkUrl");
        c.game.steamFolderName = str(g, "steamFolderName");
        c.game.epicDisplayName = str(g, "epicDisplayName");
        c.game.searchPaths = strs(g, "searchPaths");
        if (auto r = g.find("registryKeys"); r != g.end() && r->is_array())
            for (auto& k : *r)
                if (k.is_object()) c.game.registryKeys.push_back({str(k, "hive", "HKLM"), str(k, "key"), str(k, "value")});
    }
    if (auto it = j.find("discord"); it != j.end() && it->is_object()) {
        c.discord.applicationId = str(*it, "applicationId");
        c.discord.largeImage = str(*it, "largeImage", "logo");
        c.discord.downloadUrl = str(*it, "downloadUrl");
        auto& id = c.discord.applicationId;
        if (!id.empty() && (id.size() < 15 || id.size() > 21 || !std::all_of(id.begin(), id.end(), ::isdigit))) {
            if (error && error->empty()) *error = "discord.applicationId inválido: use o Application ID (só números) do Discord Developer Portal";
            id.clear();
        }
        if (!c.discord.downloadUrl.empty() && c.discord.downloadUrl.rfind("https://", 0) != 0) c.discord.downloadUrl.clear();
    }
    // aplicativo oficial do multiSIX no Discord (Rich Presence); a config do jogador pode trocar, vazio usa este
    if (c.discord.applicationId.empty()) c.discord.applicationId = "1583578304621969410";
    if (c.discord.largeImage.empty()) c.discord.largeImage = "logo";
    if (!c.serverListUrl.empty()) {
        try { checkUrl(c.serverListUrl); } catch (const std::exception& e) {
            if (error && error->empty()) *error = std::string("serverListUrl: ") + e.what();
            c.serverListUrl.clear();
        }
    }
    return c;
}

bool saveConfigGamePath(const fs::path& file, const std::string& gamePath) {
    try {
        ojson j = fileSize(file) >= 0 ? ojson::parse(readFileText(file), nullptr, false) : ojson::parse(LauncherConfig::defaultJson());
        if (j.is_discarded() || !j.is_object()) return false; // não sobrescreve um arquivo que o usuário quebrou
        if (!j.contains("game") || !j["game"].is_object()) j["game"] = ojson::object();
        j["game"]["path"] = gamePath;
        writeFileText(file, j.dump(2));
        return true;
    } catch (...) {
        return false;
    }
}

fs::path UserSettings::file() { return appDataDir() / L"LeonidaVIOnline" / L"settings.json"; }

UserSettings UserSettings::load() {
    UserSettings s;
    s.installDir = pathStr(userProfileDir() / L"Games" / L"Leonida VI Online");
    try {
        json j = json::parse(readFileText(file()), nullptr, false);
        if (j.is_object()) {
            s.installDir = str(j, "installDir", s.installDir);
            s.player = str(j, "player");
            s.gamePath = str(j, "gamePath");
            s.lastServer = str(j, "lastServer");
            s.favorites = strs(j, "favorites");
            s.history = strs(j, "history");
            if (auto it = j.find("closeOnPlay"); it != j.end() && it->is_boolean()) s.closeOnPlay = it->get<bool>();
            if (auto it = j.find("smoothStart"); it != j.end() && it->is_boolean()) s.smoothStart = it->get<bool>();
            if (auto it = j.find("showDiscord"); it != j.end() && it->is_boolean()) s.showDiscord = it->get<bool>();
            s.language = langCode(parseLang(str(j, "language", "en")));
        }
    } catch (...) { /* primeira execução */ }
    return s;
}

void UserSettings::save() const {
    json j = {{"installDir", installDir}, {"player", player},         {"gamePath", gamePath},       {"lastServer", lastServer},
              {"favorites", favorites},   {"history", history},       {"closeOnPlay", closeOnPlay},
              {"showDiscord", showDiscord}, {"smoothStart", smoothStart}, {"language", language}};
    try { writeFileText(file(), j.dump(2)); } catch (...) { /* sem permissão */ }
}

bool UserSettings::isFavorite(const std::string& key) const {
    return std::find(favorites.begin(), favorites.end(), key) != favorites.end();
}

void UserSettings::toggleFavorite(const std::string& key) {
    auto it = std::find(favorites.begin(), favorites.end(), key);
    if (it != favorites.end()) favorites.erase(it);
    else favorites.push_back(key);
}

void UserSettings::pushHistory(const std::string& key) {
    history.erase(std::remove(history.begin(), history.end(), key), history.end());
    history.insert(history.begin(), key);
    if (history.size() > 10) history.resize(10);
    lastServer = key;
}

// ================================================================ localizar o jogo

bool isGameDir(const fs::path& dir, const std::string& exe) {
    try {
        return !dir.empty() && dirExists(dir) && fileSize(safeJoin(dir, exe)) >= 0;
    } catch (...) {
        return false;
    }
}

static std::wstring regString(const std::string& hive, const std::string& key, const std::string& value) {
    HKEY root = toLower(hive) == "hkcu" ? HKEY_CURRENT_USER : HKEY_LOCAL_MACHINE;
    std::wstring k = widen(key), v = widen(value);
    DWORD size = 0;
    if (RegGetValueW(root, k.c_str(), v.c_str(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, nullptr, nullptr, &size) != ERROR_SUCCESS || size < 2)
        return {};
    std::wstring out(size / sizeof(wchar_t), L'\0');
    if (RegGetValueW(root, k.c_str(), v.c_str(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, nullptr, out.data(), &size) != ERROR_SUCCESS)
        return {};
    out.resize(wcslen(out.c_str()));
    return out;
}

static std::wstring expandEnv(const std::wstring& s) {
    DWORD n = ExpandEnvironmentStringsW(s.c_str(), nullptr, 0);
    if (!n) return s;
    std::wstring out(n, L'\0');
    ExpandEnvironmentStringsW(s.c_str(), out.data(), n);
    out.resize(wcslen(out.c_str()));
    return out;
}

static std::vector<fs::path> steamCandidates(const GameConfig& cfg) {
    std::vector<fs::path> out;
    if (cfg.steamFolderName.empty()) return out;
    std::wstring steam = regString("HKCU", "Software\\Valve\\Steam", "SteamPath");
    if (steam.empty()) return out;
    std::vector<fs::path> libs{fs::path(steam)};
    try {
        std::string vdf = readFileText(fs::path(steam) / L"steamapps" / L"libraryfolders.vdf");
        std::regex re("\"path\"\\s+\"(.+?)\"");
        for (std::sregex_iterator it(vdf.begin(), vdf.end(), re), end; it != end; ++it) {
            std::string p = (*it)[1];
            std::string clean;
            for (size_t i = 0; i < p.size(); i++) {
                if (p[i] == '\\' && i + 1 < p.size() && p[i + 1] == '\\') i++;
                clean += p[i];
            }
            libs.push_back(u8path(clean));
        }
    } catch (...) { /* sem libraryfolders.vdf */ }
    for (auto& l : libs) out.push_back(l / L"steamapps" / L"common" / u8path(cfg.steamFolderName));
    return out;
}

static std::vector<fs::path> epicCandidates(const GameConfig& cfg) {
    std::vector<fs::path> out;
    if (cfg.epicDisplayName.empty()) return out;
    fs::path dir = fs::path(expandEnv(L"%ProgramData%")) / L"Epic" / L"EpicGamesLauncher" / L"Data" / L"Manifests";
    std::error_code ec;
    for (auto& e : fs::directory_iterator(dir, ec)) {
        if (e.path().extension() != L".item") continue;
        try {
            json j = json::parse(readFileText(e.path(), 4u << 20), nullptr, false);
            if (j.is_object() && icontains(str(j, "DisplayName"), cfg.epicDisplayName) &&
                str(j, "DisplayName").size() == cfg.epicDisplayName.size()) {
                auto loc = str(j, "InstallLocation");
                if (!loc.empty()) out.push_back(u8path(loc));
            }
        } catch (...) {}
    }
    return out;
}

std::optional<fs::path> findGame(const GameConfig& cfg, const std::string& exe, const std::vector<std::string>& preferred) {
    std::vector<fs::path> cands;
    for (auto& p : preferred)
        if (!p.empty()) cands.push_back(u8path(p));
    if (!cfg.path.empty()) cands.push_back(u8path(cfg.path));
    for (auto& p : cfg.searchPaths)
        if (!p.empty()) cands.push_back(fs::path(expandEnv(widen(p))));
    for (auto& p : steamCandidates(cfg)) cands.push_back(p);
    for (auto& p : epicCandidates(cfg)) cands.push_back(p);
    for (auto& r : cfg.registryKeys) {
        auto v = regString(r.hive, r.key, r.value);
        if (!v.empty()) cands.push_back(fs::path(v));
    }
    for (auto& c : cands)
        if (isGameDir(c, exe)) {
            std::error_code ec;
            fs::path abs = fs::absolute(c, ec);
            return ec ? c : abs;
        }
    return std::nullopt;
}

// ================================================================ abrir o jogo

std::string sanitizePlayer(const std::string& name) {
    std::wstring w = widen(name), out;
    for (wchar_t c : w)
        if (iswalnum(c) || c == L' ' || c == L'_' || c == L'-') out += c;
    while (!out.empty() && out.front() == L' ') out.erase(out.begin());
    if (out.size() > 20) out.resize(20);
    while (!out.empty() && out.back() == L' ') out.pop_back();
    return out.size() >= 3 ? narrow(out) : std::string();
}

std::vector<std::string> buildArgs(const std::vector<std::string>& tmpl, const std::string& host, int port,
                                   const std::string& player, const std::string& gamePath, const LaunchExtras& ex) {
    auto rep = [](std::string s, const std::string& from, const std::string& to) {
        for (size_t p = 0; (p = s.find(from, p)) != std::string::npos; p += to.size()) s.replace(p, from.size(), to);
        return s;
    };
    std::vector<std::string> out;
    for (auto a : tmpl) {
        a = rep(a, "{host}", host);
        a = rep(a, "{port}", std::to_string(port));
        a = rep(a, "{player}", player);
        a = rep(a, "{gamepath}", gamePath);
        a = rep(a, "{launcherdir}", ex.launcherDir); // pasta do 6M.exe (o instalador põe o jogo em {launcherdir}\jogo)
        // opcionais: vazio = some o argumento e a opção antes dele
        bool optional = false;
        for (auto& [ph, val] : {std::pair<const char*, const std::string*>{"{license}", &ex.license}, {"{password}", &ex.password},
                                {"{charactername}", &ex.characterName}, {"{character}", &ex.character}}) {
            if (a.find(ph) == std::string::npos) continue;
            optional = true;
            a = rep(a, ph, *val);
        }
        if (optional && a.empty()) {
            if (!out.empty() && !out.back().empty() && out.back()[0] == '-') out.pop_back();
            continue;
        }
        out.push_back(a);
    }
    return out;
}

// Regras do CRT do Windows (CommandLineToArgvW) para que cada argumento chegue intacto.
std::wstring quoteArg(const std::wstring& a) {
    if (!a.empty() && a.find_first_of(L" \t\n\v\"") == std::wstring::npos) return a;
    std::wstring out = L"\"";
    for (size_t i = 0;; i++) {
        size_t bs = 0;
        while (i < a.size() && a[i] == L'\\') { i++; bs++; }
        if (i == a.size()) { out.append(bs * 2, L'\\'); break; }
        if (a[i] == L'"') { out.append(bs * 2 + 1, L'\\'); out += L'"'; }
        else { out.append(bs, L'\\'); out += a[i]; }
    }
    return out + L"\"";
}

std::shared_ptr<void> launchGame(const fs::path& dir, const Manifest& m, const ServerInfo& server,
                                 const std::vector<std::string>& tmpl, const std::string& player, const fs::path& gamePath,
                                 const LaunchExtras& extras) {
    std::string name = sanitizePlayer(player);
    if (name.empty()) throw Error(tr("Nome de jogador inválido (3 a 20 letras, números, espaço, - ou _)"));
    fs::path exe = safeJoin(dir, m.executable);
    if (fileSize(exe) < 0) throw Error(tr("Executável do cliente não encontrado. Use \"Reparar\"."));
    std::wstring cmd = quoteArg(exe.wstring());
    for (auto& a : buildArgs(tmpl, server.host, server.port, name, pathStr(gamePath), extras)) cmd += L" " + quoteArg(widen(a));
    STARTUPINFOW si{};
    si.cb = sizeof si;
    PROCESS_INFORMATION pi{};
    if (!CreateProcessW(exe.c_str(), cmd.data(), nullptr, nullptr, FALSE, 0, nullptr, dir.c_str(), &si, &pi))
        throw Error(trf("Não foi possível abrir o jogo (erro {1})", {std::to_string(GetLastError())}));
    CloseHandle(pi.hThread);
    return std::shared_ptr<void>(pi.hProcess, [](void* h) { CloseHandle((HANDLE)h); });
}

bool isVodkaDir(const fs::path& d) { return fileSize(d / L"vodka.exe") > 0 && fileSize(d / L"vodka-launcher.exe") > 0; }

fs::path findVodkaDir(const fs::path& launcherDir, const fs::path& local) {
    std::vector<fs::path> c;
    if (!launcherDir.empty()) c.push_back(launcherDir / L"jogo"), c.push_back(launcherDir), c.push_back(launcherDir.parent_path());
    if (!local.empty()) c.push_back(local / L"Programs" / L"6M" / L"jogo"), c.push_back(local / L"VODKA");
    for (auto& d : c)
        if (isVodkaDir(d)) return d;
    return {};
}

fs::path localAppDataDir() {
    wchar_t buf[MAX_PATH];
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", buf, MAX_PATH);
    return n && n < MAX_PATH ? fs::path(buf) : fs::path();
}

const char* const kVodkaMissingMsg =
    "O VODKA do 6M não está instalado neste PC (falta a pasta %LOCALAPPDATA%\\VODKA com o vodka.exe). "
    "Feche o launcher e rode o 6M-Setup.exe: ele baixa e instala tudo sozinho.";

std::string installedClientBuild(const fs::path& vodkaDir) {
    fs::path core = vodkaDir / L"mods" / L"sixm-core.bin";
    if (vodkaDir.empty() || fileSize(core) <= 0) return "";
    try { return toLower(sha256File(core)).substr(0, 12); } catch (...) { return ""; }
}

bool clientVersionOk(const std::string& required, const std::string& installed) {
    return required.empty() || toLower(required) == toLower(installed);
}

std::vector<fs::path> storySaveDirs(const fs::path& appData, const fs::path& local) {
    std::vector<fs::path> out;
    for (auto& base : {appData, local})
        if (!base.empty()) out.push_back(base / L"app.skuza.vodka" / L"data" / L"7952987A" / L"saves");
    return out;
}

bool hasStorySave(const fs::path& dir, int depth) {
    std::error_code ec;
    for (fs::directory_iterator it(dir, ec), end; !ec && it != end; it.increment(ec)) {
        std::wstring n = it->path().filename().wstring();
        if (n.rfind(L"SARC", 0) == 0) return true;
        if (depth > 0 && it->is_directory(ec) && hasStorySave(it->path(), depth - 1)) return true;
    }
    return false;
}

bool playerHasStorySave() {
    for (auto& d : storySaveDirs(appDataDir(), localAppDataDir()))
        if (hasStorySave(d)) return true;
    return false;
}

fs::path installedBootstrapper() {
    fs::path p = localAppDataDir() / L"VODKA" / L"6M-Setup.exe";
    return localAppDataDir().empty() || fileSize(p) <= 0 ? fs::path() : p;
}

bool runBootstrapper(const std::vector<std::wstring>& args) {
    fs::path exe = installedBootstrapper();
    if (exe.empty()) return false;
    std::wstring cmd;
    for (auto& a : args) cmd += (cmd.empty() ? L"" : L" ") + quoteArg(a);
    HINSTANCE r = ShellExecuteW(nullptr, L"open", exe.c_str(), cmd.c_str(), exe.parent_path().c_str(), SW_SHOWNORMAL);
    return (INT_PTR)r > 32;
}

} // namespace lv
