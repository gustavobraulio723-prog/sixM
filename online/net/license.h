#pragma once
// Licença do jogador: identificador gerado UMA vez no computador do jogador (pelo launcher) e
// guardado num arquivo local. Vai no Hello; o servidor usa para achar a conta e os personagens,
// sem depender do save do jogo. É um segredo (quem tem a licença entra na conta): não mostre nem logue.
//
// Formato: "lv1-" + 64 caracteres hex (32 bytes aleatórios).
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <random>
#include <sstream>
#include <string>

namespace lvnet {

inline bool isValidLicense(const std::string& s) {
    if (s.size() != 68 || s.compare(0, 4, "lv1-") != 0) return false;
    for (size_t i = 4; i < s.size(); i++) {
        char c = s[i];
        if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return false;
    }
    return true;
}

inline std::string generateLicense() {
    std::random_device rd; // no Windows (MinGW/MSVC) e no Linux usa a fonte do sistema
    static const char* hex = "0123456789abcdef";
    std::string s = "lv1-";
    for (int i = 0; i < 8; i++) { // 8 x 4 bytes = 32 bytes = 64 hex
        uint32_t v = rd();
        for (int k = 0; k < 4; k++) {
            uint8_t b = (uint8_t)(v >> (k * 8));
            s += hex[b >> 4];
            s += hex[b & 15];
        }
    }
    return s;
}

// Lê a licença do arquivo; se não existir ou estiver inválida, gera uma nova e grava (tmp + rename).
// Devolve "" só se não conseguir gravar.
inline std::string loadOrCreateLicense(const std::filesystem::path& file) {
    {
        std::ifstream in(file, std::ios::binary);
        if (in) {
            std::string s;
            std::getline(in, s);
            while (!s.empty() && (s.back() == '\r' || s.back() == '\n' || s.back() == ' ')) s.pop_back();
            if (isValidLicense(s)) return s;
        }
    }
    std::string lic = generateLicense();
    std::error_code ec;
    if (file.has_parent_path()) std::filesystem::create_directories(file.parent_path(), ec);
    auto tmp = file;
    tmp += ".tmp";
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        if (!out) return "";
        out << lic << "\n";
        if (!out.flush()) return "";
    }
    std::filesystem::rename(tmp, file, ec);
    return ec ? "" : lic;
}

} // namespace lvnet
