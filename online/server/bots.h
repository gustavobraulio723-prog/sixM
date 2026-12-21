#pragma once
// Bots do servidor: "jogadores" que vivem dentro do leonida-server (sem rede, sem processo à parte).
// Cada bot ocupa um id de jogador e entra nos snapshots como um jogador remoto normal (puppet nos clientes),
// então tiro, dano, morte e killfeed passam pelo mesmo combate autoritativo dos jogadores.
// Criados/removidos pelos recursos (natives SixmBot*, ver bots.cpp e /pesquisa/bots-api.md).
//
// Este arquivo é só a lógica do movimento (parado ou andando por pontos), sem rede: testável.
#include <cstdint>
#include <cmath>
#include <cstddef>
#include <string>
#include <vector>

namespace lvserver::bots {

struct Point {
    float x = 0, y = 0, z = 0;
};

// ids dos bots: o topo da faixa de jogadores (1..1023; 1024+ são entidades do mundo). Jogadores pegam o menor id
// livre de baixo para cima, então um jogador nunca herda o id (nem o cache de conta dos scripts) de um bot.
constexpr unsigned kMaxBots = 256;
constexpr unsigned kFirstId = 1024 - kMaxBots; // 768..1023

constexpr int kRespawnServer = -2; // usa combat.respawnMs do server.json
constexpr int kRespawnNever = -1;  // só renasce com SixmBotRespawn

struct Options { // SixmBotCreate(..., opts)
    int respawnMs = kRespawnServer, health = 0, armor = 0, protectMs = 0;
    long long bucket = -1; // routing bucket (-1 = não muda: 0)
    uint32_t weapon = 0;   // v192: arma na mão (hash do GTA VI); os clientes põem no boneco (boneco_arma)
};

// Heading do jogo (graus, 0 = norte/+y, anti-horário: frente = (-sin h, cos h)) para andar na direção (dx, dy).
inline float headingTo(float dx, float dy) {
    float h = std::atan2(-dx, dy) * 57.2957795f;
    if (h < 0) h += 360.f;
    if (h >= 360.f) h -= 360.f;
    return h;
}

struct Brain {
    std::string owner; // recurso que criou (o bot some quando ele para)
    Point home;        // onde renasce
    float homeHeading = 0;
    int respawnMs = kRespawnServer;
    int health = 0, armor = 0; // vida/colete ao nascer (0 vida = a máxima do servidor)
    uint32_t weapon = 0;       // v192: arma na mão que vai nos Vitals (0 = desarmado)
    int protectMs = 0;         // proteção depois de nascer (jogadores têm combat.spawnProtectionMs; bot de treino: 0)
    bool removing = false;     // SixmBotRemove pedido (sai no próximo passo do servidor)

    // caminho
    std::vector<Point> path;
    float speed = 1.5f; // m/s
    bool loop = true;
    size_t next = 0;
    bool moving = false;

    // estado atual (o que vai para os clientes)
    Point pos;
    float heading = 0;
    float vx = 0, vy = 0, vz = 0;

    void setPath(std::vector<Point> pts, float spd, bool lp) {
        path = std::move(pts);
        speed = std::isfinite(spd) && spd > 0 ? std::fmin(spd, 12.f) : 1.5f;
        loop = lp;
        next = 0;
        moving = !path.empty();
    }
    void stop() {
        path.clear();
        moving = false;
        next = 0;
        vx = vy = vz = 0;
    }
    // renasceu: volta para o começo do caminho (se tiver)
    void restart() {
        next = 0;
        moving = !path.empty();
        vx = vy = vz = 0;
    }
    // avança dt segundos. Morto: fica parado.
    void step(float dt, bool dead) {
        vx = vy = vz = 0;
        if (dead || !moving || path.empty() || !(dt > 0)) return;
        float budget = speed * dt;
        for (int guard = 0; guard < 16 && budget > 0 && moving; guard++) {
            const Point& t = path[next];
            float dx = t.x - pos.x, dy = t.y - pos.y, dz = t.z - pos.z;
            float dh = std::sqrt(dx * dx + dy * dy);
            if (dh > 1e-3f) heading = headingTo(dx, dy);
            if (dh <= budget) {
                pos = t;
                budget -= dh;
                advance();
            } else {
                float f = budget / dh;
                pos.x += dx * f, pos.y += dy * f, pos.z += dz * f;
                budget = 0;
            }
        }
        if (!moving) return;
        // velocidade = para onde vai agora (o cliente interpola/extrapola com ela)
        const Point& t = path[next];
        float dx = t.x - pos.x, dy = t.y - pos.y, dz = t.z - pos.z;
        float dh = std::sqrt(dx * dx + dy * dy);
        if (dh > 1e-3f) {
            vx = dx / dh * speed, vy = dy / dh * speed, vz = dz / dh * speed;
            heading = headingTo(dx, dy);
        }
    }

private:
    void advance() {
        if (++next < path.size()) return;
        if (loop) next = 0;
        else {
            next = path.size() - 1;
            moving = false;
        }
    }
};

} // namespace lvserver::bots

namespace lvscript { class Runtime; }
namespace lvserver {
// natives SixmBot* (bots.cpp), registradas em todo recurso do servidor
void registerBotNatives(lvscript::Runtime& rt);
}
