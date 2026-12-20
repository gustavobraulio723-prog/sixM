#pragma once
// Adaptador de teste: um "jogador" que anda sozinho em círculos/linhas, sem o jogo.
// Usado pelos bots de carga, pelos testes e como exemplo de como implementar IGameAdapter.
#include "../net/client.h"

#include <cmath>
#include <cstdio>
#include <map>
#include <string>
#include <vector>

namespace lvsim {

struct Bot : lvnet::IGameAdapter {
    float cx = 0, cy = 0, cz = 10, radius = 30, speed = 8, angle = 0; // anda em círculo ao redor de (cx, cy), na altura cz
    bool still = false;
    bool line = false; // --walk: anda reto para frente e para trás (como gente), não em círculo
    lvnet::PlayerState me;
    int64_t last = 0;
    std::map<uint16_t, std::string> joined;
    std::map<uint16_t, lvnet::PlayerState> seen;
    std::vector<std::string> chat;
    std::string disconnectReason;

    void move(int64_t nowMs) {
        float dt = last ? (nowMs - last) / 1000.f : 0;
        last = nowMs;
        if (!still && radius > 0) angle += speed / radius * dt;
        float dir = angle + 1.5707963f;
        if (line) { // vai e volta numa reta de 2*radius, de frente para onde anda
            float s = std::sin(angle);
            me.x = cx + s * radius;
            me.y = cy;
            dir = std::cos(angle) >= 0 ? 0.f : 3.14159265f;
            me.z = cz;
            me.vx = still ? 0 : std::cos(dir) * speed * std::fabs(std::cos(angle));
            me.vy = 0;
            me.heading = lvnet::wrapDeg(dir * 57.29578f);
            return;
        }
        me.x = cx + std::cos(angle) * radius;
        me.y = cy + std::sin(angle) * radius;
        me.z = cz;
        me.vx = still ? 0 : std::cos(dir) * speed;
        me.vy = still ? 0 : std::sin(dir) * speed;
        me.heading = lvnet::wrapDeg(dir * 57.29578f);
    }
    bool getLocalPlayer(lvnet::PlayerState& out) override {
        move(lvnet::nowMs());
        out = me;
        return true;
    }
    void onPlayerJoined(uint16_t id, const std::string& name, const lvnet::PlayerState& s) override {
        joined[id] = name;
        seen[id] = s;
    }
    void onPlayerUpdate(uint16_t id, const lvnet::PlayerState& s) override { seen[id] = s; }
    void onPlayerLeft(uint16_t id) override {
        joined.erase(id);
        seen.erase(id);
    }
    void onChat(uint16_t, const std::string& from, const std::string& text) override { chat.push_back(from + ": " + text); }
    void onDisconnected(const std::string& reason) override { disconnectReason = reason; }
    // O servidor moveu o bot (renascer, arena PvP): passa a andar em volta do ponto novo, como o jogo faria.
    void onServerEvent(const std::string& name, const std::string& argsJson) override {
        if (name != "__lv:teleport" && name != "__lv:respawn") return;
        float v[3];
        if (std::sscanf(argsJson.c_str(), "[%f,%f,%f", &v[0], &v[1], &v[2]) == 3) {
            cx = line ? v[0] - std::sin(angle) * radius : v[0] - std::cos(angle) * radius;
            cy = line ? v[1] : v[1] - std::sin(angle) * radius;
            cz = v[2];
        }
    }
};

} // namespace lvsim
