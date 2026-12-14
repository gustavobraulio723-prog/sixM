#pragma once
// Utilidades básicas do núcleo (Windows): texto UTF-8/UTF-16, caminhos seguros, arquivos.
#include <atomic>
#include <cstdint>
#include <filesystem>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

namespace fs = std::filesystem;

namespace lv {

struct Error : std::runtime_error {
    using std::runtime_error::runtime_error;
};
struct Cancelled : std::runtime_error {
    Cancelled() : std::runtime_error("Cancelado") {}
};

std::wstring widen(const std::string& s);
std::string narrow(const std::wstring& s);
inline fs::path u8path(const std::string& s) { return fs::path(widen(s)); }
inline std::string pathStr(const fs::path& p) { return narrow(p.wstring()); }

// Junta root + caminho relativo do manifest, recusando "..", caminhos absolutos, ":" e NUL.
fs::path safeJoin(const fs::path& root, const std::string& rel);
// Só HTTPS (HTTP apenas em localhost, para testes).
void checkUrl(const std::string& url);
bool isHex64(const std::string& s);
std::string toLower(std::string s);
bool icontains(const std::string& hay, const std::string& needle);

fs::path exeDir();
fs::path appDataDir();     // %APPDATA%
fs::path userProfileDir(); // %USERPROFILE%

int64_t fileSize(const fs::path& p); // -1 se não existe ou não é arquivo
bool dirExists(const fs::path& p);
std::string readFileText(const fs::path& p, size_t maxBytes = 32u << 20);
void writeFileText(const fs::path& p, const std::string& data); // grava de forma atômica
void removeFile(const fs::path& p);
void createDirs(const fs::path& p);

std::string formatBytes(double n);

// Arquivo binário simples sobre CreateFileW (suporta caminhos Unicode).
class File {
public:
    enum Mode { Read, Write, Append };
    File() = default;
    File(const fs::path& p, Mode m) { open(p, m); }
    ~File() { close(); }
    File(const File&) = delete;
    File& operator=(const File&) = delete;
    void open(const fs::path& p, Mode m);
    size_t read(void* buf, size_t n);
    void write(const void* buf, size_t n);
    void close();
    bool isOpen() const { return h_ != nullptr; }

private:
    void* h_ = nullptr;
};

} // namespace lv
