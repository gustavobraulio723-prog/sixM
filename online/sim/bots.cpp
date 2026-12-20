// leonida-bots — coloca N jogadores falsos num servidor para testar sincronização e carga.
// Uso: leonida-bots --host 127.0.0.1 --port 30120 --count 20 [--spread 200] [--name Bot] [--seconds 20] [--observers 4] [--walk] [--build <requiredClient>]
// Os primeiros "observers" bots também medem a interpolação: cada bot anda num círculo conhecido, então dá para
// comparar onde o observador desenha cada jogador com onde ele realmente está (erro fora do caminho, atraso, congelados).
#include "../net/client.h"
#include "bot.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <memory>
#include <random>
#include <string>
#include <thread>
#include <vector>

int main(int argc, char** argv) {
    std::string host = "127.0.0.1", prefix = "Bot";
    bool walk = false;
    std::string build;
    int port = 30120, count = 10, seconds = 0, observers = 4;
    float spread = 200, cx = 0, cy = 0;
    for (int i = 1; i + 1 < argc; i++) {
        std::string a = argv[i];
        if (a == "--host") host = argv[++i];
        else if (a == "--port") port = std::atoi(argv[++i]);
        else if (a == "--count") count = std::atoi(argv[++i]);
        else if (a == "--spread") spread = (float)std::atof(argv[++i]);
        else if (a == "--name") prefix = argv[++i];
        else if (a == "--seconds") seconds = std::atoi(argv[++i]);
        else if (a == "--observers") observers = std::atoi(argv[++i]);
        else if (a == "--build") build = argv[++i]; // versão do cliente que o servidor exige (requiredClient)
        else if (a == "--walk") walk = true; // velocidade de quem anda a pe (abaixo do limite do servidor)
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
        p->bot.line = walk;
        p->bot.speed = walk ? 4 + (u(rng) + 1) * 2 : 5 + (u(rng) + 1) * 10;
        p->bot.angle = u(rng) * 3.14f;
        std::string err;
        if (!build.empty()) p->net.version = std::string(lvnet::kVersion) + "+" + build;
        if (!p->net.connect(host, (uint16_t)port, prefix + std::to_string(i + 1), &err)) {
            std::printf("erro: %s\n", err.c_str());
            return 1;
        }
        ps.push_back(std::move(p));
    }
    std::printf("%d bots conectando em %s:%d…\n", count, host.c_str(), port);
    int64_t lastPrint = 0;
    // medição da interpolação (depois de 4 s, para todo mundo já ter entrado)
    const int64_t started = lvnet::nowMs();
    std::vector<uint32_t> offPath(2001, 0), lagMs(2001, 0); // histogramas: cm e ms (último balde = isso ou mais)
    uint64_t samples = 0, frozenSamples = 0;
    struct Seen { float x = 0, y = 0; int64_t changedAt = 0; };
    std::vector<std::map<uint16_t, Seen>> lastSeen((size_t)std::max(observers, 0));
    float sumIn = 0, sumOut = 0, sumSee = 0;
    int windows = 0;
    auto histStats = [](const std::vector<uint32_t>& h, double& mean, int& p95, int& mx) {
        uint64_t n = 0, acc = 0;
        double sum = 0;
        mean = 0, p95 = 0, mx = 0;
        for (size_t i = 0; i < h.size(); i++) { n += h[i]; sum += (double)i * h[i]; if (h[i]) mx = (int)i; }
        if (!n) return;
        mean = sum / (double)n;
        for (size_t i = 0; i < h.size(); i++) { acc += h[i]; if ((double)acc >= (double)n * 0.95) { p95 = (int)i; break; } }
    };
    for (;;) {
        for (auto& p : ps) p->net.update(&p->bot);
        int64_t now = lvnet::nowMs();
        if (now - started > 4000) {
            for (size_t o = 0; o < lastSeen.size() && o < ps.size(); o++) {
                auto& ob = ps[o]->bot;
                for (auto& [id, st] : ob.seen) {
                    auto nm = ob.joined.find(id);
                    if (nm == ob.joined.end() || nm->second.compare(0, prefix.size(), prefix) != 0) continue;
                    int k = std::atoi(nm->second.c_str() + prefix.size()) - 1; // "Bot12" -> índice 11
                    if (k < 0 || k >= (int)ps.size() || nm->second != prefix + std::to_string(k + 1)) continue;
                    const lvsim::Bot& own = ps[(size_t)k]->bot;
                    float dx = st.x - own.cx, dy = st.y - own.cy;
                    float off = std::fabs(std::sqrt(dx * dx + dy * dy) - own.radius);
                    // atraso = ângulo que falta até onde o dono está agora, convertido em tempo
                    float da = std::remainder(own.angle - std::atan2(dy, dx), 6.2831853f);
                    float lag = da * own.radius / own.speed * 1000.f;
                    offPath[(size_t)std::clamp(off * 100.f, 0.f, 2000.f)]++;
                    lagMs[(size_t)std::clamp(lag, 0.f, 2000.f)]++;
                    samples++;
                    Seen& ls = lastSeen[o][id];
                    if (ls.x != st.x || ls.y != st.y || !ls.changedAt) ls = {st.x, st.y, now};
                    else if (now - ls.changedAt > 1000) frozenSamples++; // todo bot anda: parado há mais de 1 s = sem atualização
                }
            }
        }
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
            if (now - started > 4000 && count) {
                sumIn += in / count, sumOut += out / count, sumSee += (float)seen / count, windows++;
            }
            if (seconds > 0 && now - started >= seconds * 1000LL) {
                double m1, m2;
                int p1, x1, p2, x2;
                histStats(offPath, m1, p1, x1);
                histStats(lagMs, m2, p2, x2);
                std::printf("--- resumo (%d bots, raio de espalhamento %.0f m, %d s) ---\n", count, spread, seconds);
                std::printf("média por bot: download %.0f kbps · upload %.0f kbps · vê %.1f jogadores\n",
                            windows ? sumIn / windows : 0.f, windows ? sumOut / windows : 0.f, windows ? sumSee / windows : 0.f);
                std::printf("interpolação (%d observadores, %llu amostras): fora do caminho média %.1f cm · p95 %d cm · máx %d cm | "
                            "atraso média %.0f ms · p95 %d ms · máx %d ms | amostras congeladas (>1 s sem mudar) %.2f%%\n",
                            (int)std::min(lastSeen.size(), ps.size()), (unsigned long long)samples, m1, p1, x1, m2, p2, x2,
                            samples ? 100.0 * (double)frozenSamples / (double)samples : 0.0);
                for (auto& p : ps) p->net.disconnect();
                return 0;
            }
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
