// Gravação segura de arquivo (v122c).
//
// Antes: grava em <arquivo>.tmp e renomeia por cima. Isso aguenta o servidor fechar no meio, mas NÃO aguenta o PC
// travar/desligar: o Windows grava primeiro o tamanho e o nome, e o conteúdo fica no cache. Depois de um travamento
// o arquivo aparece com o tamanho certo e só zeros (aconteceu com dados/personagens.json da Base RP em 17/12).
//
// Agora:
//   1. grava <arquivo>.tmp e força o conteúdo para o disco (FlushFileBuffers / fsync) antes de qualquer troca;
//   2. se o <arquivo> atual está bom (não vazio, não só zeros), copia ele para <arquivo>.bak;
//   3. troca .tmp -> <arquivo> com MOVEFILE_WRITE_THROUGH (a troca também vai para o disco antes de voltar).
// Quem lê pode cair para <arquivo>.bak se o <arquivo> estiver estragado (ver arquivoEstragado()).
#pragma once
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <string>
#include <system_error>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <fcntl.h>
#include <unistd.h>
#endif

// Vazio ou só bytes zero: o que sobra de um arquivo cujo conteúdo não chegou ao disco.
inline bool arquivoEstragado(const std::string& conteudo) {
    if (conteudo.empty()) return true;
    for (char c : conteudo)
        if (c != '\0') return false;
    return true;
}

inline bool lerArquivoInteiro(const std::filesystem::path& p, std::string& out) {
    std::ifstream f(p, std::ios::binary);
    if (!f) return false;
    out.assign(std::istreambuf_iterator<char>(f), std::istreambuf_iterator<char>());
    return true;
}

// Grava `len` bytes em `dst` do jeito descrito no topo. false = nada mudou em `dst`.
inline bool gravarSeguro(const std::filesystem::path& dst, const char* data, size_t len, std::string* err = nullptr) {
    namespace fs = std::filesystem;
    std::error_code ec;
    fs::create_directories(dst.parent_path(), ec);
    fs::path tmp = dst;
    tmp += ".tmp";
    fs::path bak = dst;
    bak += ".bak";
    bool ok = false;
#ifdef _WIN32
    HANDLE h = CreateFileW(tmp.wstring().c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h != INVALID_HANDLE_VALUE) {
        ok = true;
        size_t feito = 0;
        while (ok && feito < len) {
            DWORD n = 0, pedaco = (DWORD)std::min<size_t>(len - feito, 1u << 20);
            ok = WriteFile(h, data + feito, pedaco, &n, nullptr) && n == pedaco;
            feito += n;
        }
        ok = ok && FlushFileBuffers(h);
        CloseHandle(h);
    }
#else
    int fd = ::open(tmp.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd >= 0) {
        ok = true;
        size_t feito = 0;
        while (ok && feito < len) {
            ssize_t n = ::write(fd, data + feito, len - feito);
            ok = n > 0;
            if (ok) feito += (size_t)n;
        }
        ok = ok && ::fsync(fd) == 0;
        ::close(fd);
    }
#endif
    if (!ok) {
        fs::remove(tmp, ec);
        if (err) *err = "não consegui gravar " + tmp.string();
        return false;
    }
    std::string atual;
    if (lerArquivoInteiro(dst, atual) && !arquivoEstragado(atual)) {
        fs::copy_file(dst, bak, fs::copy_options::overwrite_existing, ec); // o último arquivo bom
        ec.clear();
    }
#ifdef _WIN32
    ok = MoveFileExW(tmp.wstring().c_str(), dst.wstring().c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != 0;
#else
    fs::rename(tmp, dst, ec);
    ok = !ec;
#endif
    if (!ok) {
        fs::remove(tmp, ec);
        if (err) *err = "não consegui trocar " + dst.string();
    }
    return ok;
}
