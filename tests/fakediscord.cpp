// "Discord" falso para testes: abre \\.\pipe\discord-ipc-0, responde READY e grava cada atividade recebida.
// Uso: fakediscord.exe saida.jsonl
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <cstdio>
#include <cstring>
#include <string>
int main(int argc, char** argv) {
    const char* out = argc > 1 ? argv[1] : "discord.jsonl";
    for (;;) {
        HANDLE p = CreateNamedPipeA("\\\\.\\pipe\\discord-ipc-0", PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, nullptr);
        if (p == INVALID_HANDLE_VALUE) return 1;
        if (!ConnectNamedPipe(p, nullptr) && GetLastError() != ERROR_PIPE_CONNECTED) { CloseHandle(p); continue; }
        CreateThread(nullptr, 0, [](LPVOID arg) -> DWORD {
            HANDLE p = (HANDLE)((void**)arg)[0];
            const char* out = (const char*)((void**)arg)[1];
            for (;;) {
                unsigned hdr[2]; DWORD n = 0;
                if (!ReadFile(p, hdr, 8, &n, nullptr) || n != 8) break;
                std::string body(hdr[1], '\0'); DWORD off = 0;
                while (off < hdr[1] && ReadFile(p, &body[off], hdr[1] - off, &n, nullptr) && n) off += n;
                FILE* f = fopen(out, "ab"); if (f) { fprintf(f, "%u %s\n", hdr[0], body.c_str()); fclose(f); }
                if (hdr[0] == 0) {
                    std::string r = R"({"cmd":"DISPATCH","evt":"READY","data":{"user":{"username":"brau","global_name":"Brau"}}})";
                    unsigned h2[2] = {1, (unsigned)r.size()}; DWORD w;
                    WriteFile(p, h2, 8, &w, nullptr); WriteFile(p, r.data(), (DWORD)r.size(), &w, nullptr);
                }
            }
            CloseHandle(p);
            return 0;
        }, new void*[2]{p, (void*)out}, 0, nullptr);
    }
}
