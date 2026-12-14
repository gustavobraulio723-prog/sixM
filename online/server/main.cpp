// leonida-server — servidor dedicado do Leonida VI Online (Windows e Linux).
// Uso: leonida-server [--config server.json] [--port 30120]
#include "server.h"

#include <atomic>
#include <csignal>
#include <cstdio>
#include <iostream>
#include <mutex>
#include <string>
#include <thread>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

static std::atomic<bool> g_stop{false};
static std::mutex g_out;

static void say(const std::string& s) {
    std::lock_guard lk(g_out);
    std::fputs((s + "\n").c_str(), stdout);
    std::fflush(stdout);
}

#ifdef _WIN32
static BOOL WINAPI onCtrl(DWORD) {
    g_stop = true;
    return TRUE;
}
#endif

int main(int argc, char** argv) {
#ifdef _WIN32
    SetConsoleOutputCP(CP_UTF8);
    SetConsoleCtrlHandler(onCtrl, TRUE);
#else
    std::signal(SIGINT, [](int) { g_stop = true; });
    std::signal(SIGTERM, [](int) { g_stop = true; });
    std::signal(SIGPIPE, SIG_IGN);
#endif
    std::string cfgPath = "server.json";
    int portOverride = 0;
    for (int i = 1; i < argc; i++) {
        std::string a = argv[i];
        if ((a == "--config" || a == "-c") && i + 1 < argc) cfgPath = argv[++i];
        else if ((a == "--port" || a == "-p") && i + 1 < argc) portOverride = std::atoi(argv[++i]);
        else if (a == "--help" || a == "-h") {
            say("Uso: leonida-server [--config server.json] [--port 30120]\n"
                "Na primeira execução cria o server.json com os padrões. Abra a porta em UDP e TCP no firewall.");
            return 0;
        }
    }
    std::string err;
    lvserver::Config cfg = lvserver::Config::load(cfgPath, &err);
    if (!err.empty()) {
        say("erro: " + err);
        return 1;
    }
    if (portOverride > 0 && portOverride < 65536) cfg.port = (uint16_t)portOverride;

    lvserver::Server server(say);
    if (!server.start(cfg, &err)) {
        say("erro: " + err);
        return 1;
    }
    say("comandos: status | say <mensagem> | kick <id> [motivo] | quit");

    // console (se não houver terminal, o servidor segue rodando normalmente)
    std::thread console([&] {
        std::string line;
        while (!g_stop && std::getline(std::cin, line)) {
            if (line.empty()) continue;
            std::string cmd = line.substr(0, line.find(' '));
            std::string arg = line.find(' ') == std::string::npos ? "" : line.substr(line.find(' ') + 1);
            if (cmd == "status") say(server.status());
            else if (cmd == "say") server.say(arg);
            else if (cmd == "kick") {
                std::string id = arg.substr(0, arg.find(' '));
                std::string why = arg.find(' ') == std::string::npos ? "" : arg.substr(arg.find(' ') + 1);
                say(server.kick((uint16_t)std::atoi(id.c_str()), why) ? "expulso" : "id não encontrado");
            } else if (cmd == "quit" || cmd == "exit" || cmd == "stop") g_stop = true;
            else say("comandos: status | say <mensagem> | kick <id> [motivo] | quit");
        }
    });
    console.detach();

    server.run(g_stop);
    server.shutdown();
    return 0;
}
