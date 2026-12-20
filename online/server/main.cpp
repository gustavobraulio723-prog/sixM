// leonida-server — servidor dedicado do Leonida VI Online (Windows e Linux).
// Uso: leonida-server [--config server.json] [--port 30120]
#include "server.h"

#include <atomic>
#include <chrono>
#include <cstdlib>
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
    // v189d: o segundo Ctrl+C / SIGTERM sai na hora (o primeiro já pediu para salvar e parar)
    std::signal(SIGINT, [](int) { if (g_stop) std::_Exit(130); g_stop = true; });
    std::signal(SIGTERM, [](int) { if (g_stop) std::_Exit(143); g_stop = true; });
    std::signal(SIGPIPE, SIG_IGN);
#endif
    std::string cfgPath = "server.json";
    int portOverride = 0;
    for (int i = 1; i < argc; i++) {
        std::string a = argv[i];
        if ((a == "--config" || a == "-c") && i + 1 < argc) cfgPath = argv[++i];
        else if (a == "+exec" && i + 1 < argc) cfgPath = argv[++i]; // como no FiveM: +exec server.cfg
        else if ((a == "--port" || a == "-p") && i + 1 < argc) portOverride = std::atoi(argv[++i]);
        else if (a == "--help" || a == "-h") {
            say("Uso: leonida-server [--config server.json|server.cfg] [+exec server.cfg] [--port 30120]\n"
                "Na primeira execução cria o server.json com os padrões. Abra a porta em UDP e TCP no firewall.");
            return 0;
        }
    }
    std::string err;
    bool isCfg = cfgPath.size() > 4 && cfgPath.substr(cfgPath.size() - 4) == ".cfg";
    lvserver::Config cfg = isCfg ? lvserver::Config::loadCfg(cfgPath, &err) : lvserver::Config::load(cfgPath, &err);
    if (!err.empty()) {
        say("erro: " + err);
        return 1;
    }
    if (portOverride > 0 && portOverride < 65536) cfg.port = (uint16_t)portOverride;

    lvserver::Server server(say);
    if (!isCfg) server.setConfigPath(cfgPath); // v124c: troca de versão do cliente sem reiniciar
    if (!server.start(cfg, &err)) {
        say("erro: " + err);
        return 1;
    }
    const char* help = "comandos: status | say <mensagem> | resources | ensure/start/stop/restart <recurso> | refresh | entities | quit\n"
                       "   admin: players | kick <id> [motivo] | ban <id|ip:x|name:x> <30m|2h|7d|perm> [motivo] | unban <#n|ident> | bans\n"
                       "          whitelist on|off|add|remove|list | password <nova>|off | setgroup <ident> <grupo|none> | perms [id] | audit [n]\n"
                       "          (comandos criados com RegisterCommand também funcionam aqui, sem a barra)";
    say(help);

    // console (se não houver terminal, o servidor segue rodando normalmente)
    std::thread console([&] {
        std::string line;
        while (!g_stop && std::getline(std::cin, line)) {
            if (line.empty()) continue;
            std::string cmd = line.substr(0, line.find(' '));
            std::string arg = line.find(' ') == std::string::npos ? "" : line.substr(line.find(' ') + 1);
            if (cmd == "status") say(server.status());
            else if (cmd == "say") server.say(arg);
            else if (cmd == "quit" || cmd == "exit") g_stop = true;
            else if (cmd == "help" || cmd == "ajuda") say(help);
            else if (std::string out = server.console(line); !out.empty()) say(out);
        }
    });
    console.detach();

    server.run(g_stop);
    server.shutdown(); // recursos parados e contas salvas
    // v189d: o resto (fechar threads de download, ~Server) pode travar: uma conexão HTTP parada, um SetHttpHandler
    // esperando o tick que não roda mais, o console preso no stdin (fifo). Sem isso o processo não saía com SIGTERM.
    std::thread([] {
        std::this_thread::sleep_for(std::chrono::seconds(3));
        std::fflush(stdout);
        std::_Exit(0);
    }).detach();
    return 0;
}
