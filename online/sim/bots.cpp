// leonida-bots — coloca N jogadores falsos num servidor para testar sincronização e carga.
// Uso: leonida-bots --host 127.0.0.1 --port 30120 --count 20 [--spread 200] [--name Bot]
#include "../net/client.h"
#include "bot.h"

#include <chrono>
#include <cstdio>
#include <memory>
#include <random>
#include <string>
#include <thread>
#include <vector>

int main(int argc, char** argv) {
    std::string host = "127.0.0.1", prefix = "Bot";
    int port = 30120, count = 10;
    float spread = 200, cx = 0, cy = 0;
    for (int i = 1; i + 1 < argc; i++) {
        std::string a = argv[i];
        if (a == "--host") host = argv[++i];
        else if (a == "--port") port = std::atoi(argv[++i]);
        else if (a == "--count") count = std::atoi(argv[++i]);
        else if (a == "--spread") spread = (float)std::atof(argv[++i]);
        else if (a == "--name") prefix = argv[++i];
        else if (a == "--center") { cx = (float)std::atof(argv[++i]); if (i + 1 < argc) cy = (float)std::atof(argv[++i]); }
    }
    struct P { lvnet::Client net; lvsim::Bot bot; };
    std::vector<std::unique_ptr<P>> ps;
    std::mt19937 rng(std::random_device{}());
    std::uniform_real_distribution<float> u(-1, 1);
    for (int i = 0; i < count; i++) {
        auto p = std::make_unique<P>();
        p->bot.cx = cx + u(rng) * spread;
        p->bot.cy = cy + u(rng) * spread;
        p->bot.radius = 10 + (u(rng) + 1) * 30;
        p->bot.speed = 5 + (u(rng) + 1) * 10;
        p->bot.angle = u(rng) * 3.14f;
        std::string err;
        if (!p->net.connect(host, (uint16_t)port, prefix + std::to_string(i + 1), &err)) {
            std::printf("erro: %s\n", err.c_str());
            return 1;
        }
        ps.push_back(std::move(p));
    }
    std::printf("%d bots conectando em %s:%d…\n", count, host.c_str(), port);
    int64_t lastPrint = 0;
    for (;;) {
        for (auto& p : ps) p->net.update(&p->bot);
        int64_t now = lvnet::nowMs();
        if (now - lastPrint > 2000) {
            int ok = 0, seen = 0;
            float in = 0, out = 0, rtt = 0;
            for (auto& p : ps) {
                if (p->net.status() == lvnet::Client::Status::Connected) ok++;
                seen += (int)p->bot.joined.size();
                auto st = p->net.stats();
                in += st.inKbps; out += st.outKbps; rtt += st.rttMs;
            }
            std::printf("conectados %d/%d · vê em média %.1f jogadores · ping médio %.0f ms · download %.0f kbps/bot · upload %.0f kbps/bot · %s\n",
                        ok, count, count ? (float)seen / count : 0.f, count ? rtt / count : 0.f, count ? in / count : 0.f,
                        count ? out / count : 0.f, ps.empty() ? "" : ps[0]->net.statusText().c_str());
            std::fflush(stdout);
            lastPrint = now;
            bool allDown = true;
            for (auto& p : ps) allDown &= p->net.status() == lvnet::Client::Status::Disconnected;
            if (allDown) {
                std::printf("todos os bots foram desconectados: %s\n", ps[0]->net.statusText().c_str());
                return 1;
            }
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(10));
    }
}
