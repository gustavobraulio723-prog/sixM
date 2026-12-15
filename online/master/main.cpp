// leonida-master — lista pública de servidores (os servidores mandam heartbeat, o launcher busca /servers.json).
// Uso: leonida-master [--port 30110] [--ttl 90] [--max-per-ip 4] [--max-servers 2000] [--rate 20] [--no-verify] [--allow-local]
#include "master.h"

#include <algorithm>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <string>

static std::atomic<bool> g_stop{false};

int main(int argc, char** argv) {
    std::signal(SIGINT, [](int) { g_stop = true; });
    std::signal(SIGTERM, [](int) { g_stop = true; });
#ifndef _WIN32
    std::signal(SIGPIPE, SIG_IGN);
#endif
    lvmaster::MasterConfig cfg;
    for (int i = 1; i < argc; i++) {
        std::string a = argv[i];
        auto next = [&] { return i + 1 < argc ? std::atoi(argv[++i]) : 0; };
        if (a == "--port" || a == "-p") cfg.port = (uint16_t)next();
        else if (a == "--ttl") cfg.ttlSeconds = std::max(30, next());
        else if (a == "--max-per-ip") cfg.maxServersPerIp = std::max(1, next());
        else if (a == "--max-servers") cfg.maxServers = std::max(1, next());
        else if (a == "--rate") cfg.heartbeatsPerMinutePerIp = std::max(2, next());
        else if (a == "--no-verify") cfg.verify = false;
        else if (a == "--allow-local") cfg.allowLoopback = true;
        else {
            std::puts("Uso: leonida-master [--port 30110] [--ttl 90] [--max-per-ip 4] [--max-servers 2000] [--rate 20] [--no-verify] [--allow-local]\n"
                      "  GET /heartbeat?port=..&name=..&players=..&max=..&tags=a,b   (os servidores mandam isso)\n"
                      "  GET /servers.json                                           (o launcher busca isso)");
            return a == "--help" || a == "-h" ? 0 : 1;
        }
    }
    std::mutex om;
    auto log = [&](const std::string& s) {
        std::lock_guard lk(om);
        std::puts(s.c_str());
        std::fflush(stdout);
    };
    lvnet::netInit();
    lvnet::TcpListener tcp;
    std::string err;
    if (!tcp.open(cfg.port, &err)) {
        log("erro: " + err);
        return 1;
    }
    lvmaster::Master m(cfg);
    log("leonida-master ouvindo em TCP " + std::to_string(cfg.port) + " · ttl " + std::to_string(cfg.ttlSeconds) + " s · até " +
        std::to_string(cfg.maxServersPerIp) + " servidores por IP" + (cfg.verify ? "" : " · SEM verificação"));
    lvmaster::serve(m, tcp, g_stop, log);
    return 0;
}
