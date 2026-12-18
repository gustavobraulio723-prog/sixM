#include "common.h"
#include "i18n.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shlobj.h>

#include <algorithm>
#include <cwctype>
#include <cstring>
#include <cstdio>

namespace lv {

std::wstring widen(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}

std::string narrow(const std::wstring& w) {
    if (w.empty()) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), s.data(), n, nullptr, nullptr);
    return s;
}

fs::path safeJoin(const fs::path& root, const std::string& rel) {
    if (rel.empty() || rel.find('\0') != std::string::npos)
        throw Error(tr("Caminho inválido no manifest"));
    if (rel[0] == '/' || rel[0] == '\\' || rel.find(':') != std::string::npos)
        throw Error(trf("Caminho absoluto no manifest: {1}", {rel}));
    fs::path out = root;
    size_t i = 0;
    while (i <= rel.size()) {
        size_t j = rel.find_first_of("/\\", i);
        if (j == std::string::npos) j = rel.size();
        std::string seg = rel.substr(i, j - i);
        if (seg == "..") throw Error(trf("Caminho fora da pasta de instalação: {1}", {rel}));
        if (!seg.empty() && seg != ".") out /= u8path(seg);
        i = j + 1;
    }
    if (out == root) throw Error(trf("Caminho inválido no manifest: {1}", {rel}));
    return out;
}

static bool startsWith(const std::string& s, const char* p) { return s.rfind(p, 0) == 0; }

void checkUrl(const std::string& url) {
    std::string u = toLower(url);
    if (startsWith(u, "https://") && u.size() > 8) return;
    for (const char* h : {"http://localhost", "http://127.0.0.1", "http://[::1]"}) {
        if (startsWith(u, h)) {
            size_t n = strlen(h);
            if (u.size() == n || u[n] == ':' || u[n] == '/') return;
        }
    }
    throw Error(tr("Somente HTTPS é permitido (HTTP apenas em localhost para testes)"));
}

bool isHex64(const std::string& s) {
    return s.size() == 64 && std::all_of(s.begin(), s.end(), [](char c) { return isxdigit((unsigned char)c) != 0; });
}

std::string toLower(std::string s) {
    for (auto& c : s) c = (char)tolower((unsigned char)c);
    return s;
}

bool icontains(const std::string& hay, const std::string& needle) {
    if (needle.empty()) return true;
    std::wstring h = widen(hay), n = widen(needle);
    for (auto& c : h) c = (wchar_t)towlower(c);
    for (auto& c : n) c = (wchar_t)towlower(c);
    return h.find(n) != std::wstring::npos;
}

static fs::path knownFolder(REFKNOWNFOLDERID id) {
    PWSTR p = nullptr;
    fs::path out;
    if (SUCCEEDED(SHGetKnownFolderPath(id, 0, nullptr, &p))) out = p;
    CoTaskMemFree(p);
    return out;
}

fs::path exeDir() {
    std::wstring buf(MAX_PATH, L'\0');
    for (;;) {
        DWORD n = GetModuleFileNameW(nullptr, buf.data(), (DWORD)buf.size());
        if (n < buf.size()) { buf.resize(n); break; }
        buf.resize(buf.size() * 2);
    }
    return fs::path(buf).parent_path();
}
fs::path appDataDir() { return knownFolder(FOLDERID_RoamingAppData); }
fs::path userProfileDir() { return knownFolder(FOLDERID_Profile); }

int64_t fileSize(const fs::path& p) {
    WIN32_FILE_ATTRIBUTE_DATA d{};
    if (!GetFileAttributesExW(p.c_str(), GetFileExInfoStandard, &d)) return -1;
    if (d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) return -1;
    return ((int64_t)d.nFileSizeHigh << 32) | d.nFileSizeLow;
}

bool dirExists(const fs::path& p) {
    DWORD a = GetFileAttributesW(p.c_str());
    return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY);
}

void createDirs(const fs::path& p) {
    std::error_code ec;
    fs::create_directories(p, ec);
    if (!dirExists(p)) throw Error(trf("Não foi possível criar a pasta {1}", {pathStr(p)}));
}

void removeFile(const fs::path& p) { DeleteFileW(p.c_str()); }

std::string readFileText(const fs::path& p, size_t maxBytes) {
    File f(p, File::Read);
    std::string out;
    char buf[65536];
    size_t n;
    while ((n = f.read(buf, sizeof buf)) > 0) {
        out.append(buf, n);
        if (out.size() > maxBytes) throw Error(trf("Arquivo grande demais: {1}", {pathStr(p)}));
    }
    return out;
}

void writeFileText(const fs::path& p, const std::string& data) {
    if (p.has_parent_path()) createDirs(p.parent_path());
    fs::path tmp = p;
    tmp += L".tmp";
    {
        File f(tmp, File::Write);
        f.write(data.data(), data.size());
    }
    if (!MoveFileExW(tmp.c_str(), p.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        removeFile(tmp);
        throw Error(trf("Não foi possível salvar {1}", {pathStr(p)}));
    }
}

std::string formatBytes(double n) {
    char b[64];
    if (n >= 1073741824.0) snprintf(b, sizeof b, "%.2f GB", n / 1073741824.0);
    else if (n >= 1048576.0) snprintf(b, sizeof b, "%.1f MB", n / 1048576.0);
    else if (n >= 1024.0) snprintf(b, sizeof b, "%.0f KB", n / 1024.0);
    else snprintf(b, sizeof b, "%.0f B", n);
    return b;
}

void File::open(const fs::path& p, Mode m) {
    close();
    DWORD access = m == Read ? GENERIC_READ : GENERIC_WRITE;
    DWORD share = m == Read ? (FILE_SHARE_READ | FILE_SHARE_WRITE) : 0;
    DWORD disp = m == Read ? OPEN_EXISTING : m == Write ? CREATE_ALWAYS : OPEN_ALWAYS;
    HANDLE h = CreateFileW(p.c_str(), access, share, nullptr, disp, FILE_ATTRIBUTE_NORMAL | FILE_FLAG_SEQUENTIAL_SCAN, nullptr);
    if (h == INVALID_HANDLE_VALUE) throw Error(trf("Não foi possível abrir {1}", {pathStr(p)}));
    h_ = h;
    if (m == Append) {
        LARGE_INTEGER z{};
        SetFilePointerEx(h, z, nullptr, FILE_END);
    }
}

size_t File::read(void* buf, size_t n) {
    DWORD got = 0;
    if (!ReadFile((HANDLE)h_, buf, (DWORD)std::min<size_t>(n, 1u << 30), &got, nullptr)) throw Error(tr("Falha de leitura"));
    return got;
}

void File::write(const void* buf, size_t n) {
    const char* p = (const char*)buf;
    while (n > 0) {
        DWORD put = 0;
        if (!WriteFile((HANDLE)h_, p, (DWORD)std::min<size_t>(n, 1u << 30), &put, nullptr) || put == 0)
            throw Error(tr("Falha de escrita (disco cheio ou sem permissão?)"));
        p += put;
        n -= put;
    }
}

void File::close() {
    if (h_) CloseHandle((HANDLE)h_);
    h_ = nullptr;
}

} // namespace lv
