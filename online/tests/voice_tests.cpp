// Testes do chat de voz: configuração, 3D, transmissor (PTT/automático), mixer (jitter, perda, fim da fala)
// e o servidor repassando a voz só para quem está no alcance.
#include "../net/client.h"
#include "../server/server.h"
#include "../voice/voice_codec.h"
#include "../voice/voice_settings.h"

#include <nlohmann/json.hpp>

#include <atomic>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <stdexcept>
#include <thread>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

using namespace lvnet;
using namespace lvvoice;
namespace fs = std::filesystem;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)
template <class F>
static void test(const char* name, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) { failed++; printf("FAIL - %s: %s\n", name, e.what()); }
    fflush(stdout);
}

static void tone(float* out, int n, int offset, float freq, float amp) {
    for (int i = 0; i < n; i++) out[i] = amp * std::sin((offset + i) * 2.f * 3.14159265f * freq / kRate);
}

static double energy(const std::vector<float>& st, int ch) {
    double e = 0;
    for (size_t i = ch; i < st.size(); i += 2) e += st[i] * st[i];
    return e;
}

struct Game : IGameAdapter {
    PlayerState me;
    std::vector<std::pair<uint16_t, uint8_t>> voice;
    std::vector<std::pair<std::string, std::string>> events;
    bool getLocalPlayer(PlayerState& o) override { o = me; return true; }
    void onPlayerJoined(uint16_t, const std::string&, const PlayerState&) override {}
    void onPlayerUpdate(uint16_t, const PlayerState&) override {}
    void onPlayerLeft(uint16_t) override {}
    void onVoice(uint16_t sp, uint16_t, uint8_t range, const uint8_t*, int n) override { if (n > 0) voice.push_back({sp, range}); }
    void onServerEvent(const std::string& n, const std::string& a) override { events.push_back({n, a}); }
};

int main() {
#ifdef _WIN32
    SetConsoleOutputCP(65001);
#endif
    test("configuração: salva, relê e limita valores", [] {
        fs::path p = fs::temp_directory_path() / ("lvvoice-" + std::to_string(nowMs()) + ".json");
        Settings a;
        a.pushToTalk = false;
        a.pttKey = 0x56;
        a.inputDevice = "Microfone (USB Áudio)";
        a.micVolume = 1.5f;
        a.vadDb = -38;
        a.deafened = true;
        a.rangeIndex = 2;
        CHECK(a.save(p.string()));
        CHECK(a.save(p.string())); // sobrescreve
        Settings b;
        CHECK(b.load(p.string()));
        CHECK(b == a && !b.pushToTalk && b.inputDevice == "Microfone (USB Áudio)" && b.rangeIndex == 2);
        CHECK(b.fromJson(R"({"micVolume": 9, "vadDb": -500, "mode": "ptt", "pttKey": 9999})"));
        CHECK(b.micVolume == 2.f && b.vadDb == -80.f && b.pushToTalk && b.pttKey == 0);
        CHECK(keyName(0x4E) == "N" && keyName(0x7A) == "F11" && keyName(0x05) == "Mouse 4");
        fs::remove(p);
    });

    test("3D: lado certo, mais alto perto, nada fora do alcance", [] {
        // ouvinte na origem olhando para o norte (+y)
        Gains right = spatialize(0, 0, 0, 0, 5, 0, 0, 8);   // à direita
        Gains left = spatialize(0, 0, 0, 0, -5, 0, 0, 8);   // à esquerda
        Gains front = spatialize(0, 0, 0, 0, 0, 3, 0, 8);
        Gains gNear = spatialize(0, 0, 0, 0, 0, 1, 0, 8);
        Gains gFar = spatialize(0, 0, 0, 0, 0, 7, 0, 8);
        Gains out = spatialize(0, 0, 0, 0, 0, 9, 0, 8);
        CHECK(right.right > right.left * 3 && left.left > left.right * 3);
        CHECK(std::fabs(front.left - front.right) < 1e-4f);
        CHECK(gNear.left > front.left && front.left > gFar.left && gFar.left > 0);
        CHECK(out.left == 0 && out.right == 0);
        CHECK(gNear.left <= 1.0001f);
        // virando para o leste (90°), quem está ao norte fica à esquerda
        Gains turned = spatialize(0, 0, 0, 90, 0, 5, 0, 8);
        CHECK(turned.left > turned.right * 3);
    });

    test("transmissor: PTT só com a tecla, automático pela sensibilidade", [] {
        Transmitter t;
        float f[kFrame];
        uint8_t pkt[600];
        tone(f, kFrame, 0, 300, 0.3f);
        CHECK(t.process(f, true, false, -45, pkt, sizeof pkt) == 0);
        int n = t.process(f, true, true, -45, pkt, sizeof pkt);
        CHECK(n > 10 && n < 200 && t.talking() && t.nextSeq() == 1);
        for (int i = 0; i < 10; i++) t.process(f, true, false, -45, pkt, sizeof pkt); // solta a tecla
        CHECK(!t.talking());
        Transmitter a;
        float quiet[kFrame];
        tone(quiet, kFrame, 0, 300, 0.001f); // ~ -63 dB
        CHECK(a.process(quiet, false, false, -45, pkt, sizeof pkt) == 0 && !a.talking());
        CHECK(a.process(f, false, false, -45, pkt, sizeof pkt) > 0 && a.talking());
        CHECK(a.lastDb() > -15 && a.lastDb() < -10);
    });

    test("mixer: fora de ordem, com perda, para no fim da fala, deafen", [] {
        Transmitter t;
        Mixer m;
        std::vector<std::vector<uint8_t>> pkts;
        float f[kFrame];
        uint8_t buf[600];
        for (int i = 0; i < 25; i++) { // 0,5 s de voz
            tone(f, kFrame, i * kFrame, 440, 0.3f);
            int n = t.process(f, true, true, -45, buf, sizeof buf);
            pkts.emplace_back(buf, buf + n);
        }
        m.setListener(0, 0, 0, 0);
        // chegam trocados de ordem e o 7 se perde
        for (int i = 0; i < 25; i++) {
            int k = (i % 2 == 0 && i + 1 < 25) ? i + 1 : (i % 2 == 1 ? i - 1 : i);
            if (k == 7) continue;
            m.push(5, (uint16_t)k, 8, pkts[k].data(), (int)pkts[k].size(), nowMs());
        }
        m.setSpeakerPos(5, 3, 0, 0); // à direita, a 3 m
        CHECK(m.talking(5, nowMs()));
        std::vector<float> out(kFrame * 2 * 30);
        for (int i = 0; i < 60; i++) m.render(out.data() + i * 480 * 2, 480); // blocos de 10 ms, como a placa de som pede
        double l = energy(out, 0), r = energy(out, 1);
        CHECK(r > 100 && r > l * 3); // tocou, do lado direito
        // a fala de 0,5 s ocupa ~24-25 blocos; depois vem silêncio (acabou)
        double tail = 0;
        for (size_t i = (size_t)kFrame * 2 * 27; i < out.size(); i++) tail += out[i] * out[i];
        CHECK(tail < 1e-6);
        // sem perder continuidade: nenhum bloco do meio ficou mudo (o 7 foi recuperado)
        for (int b = 2; b < 22; b++) {
            double e = 0;
            for (int i = b * kFrame; i < (b + 1) * kFrame; i++) e += out[i * 2 + 1] * out[i * 2 + 1];
            CHECK(e > 1.0);
        }
        // ensurdecido: nada sai
        for (int i = 0; i < 5; i++) m.push(5, (uint16_t)(30 + i), 8, pkts[i].data(), (int)pkts[i].size(), nowMs());
        m.setDeafened(true);
        std::vector<float> out2(480 * 2);
        for (int i = 0; i < 20; i++) m.render(out2.data(), 480);
        CHECK(energy(out2, 0) + energy(out2, 1) == 0);
    });

    test("servidor: só quem está no alcance ouve; SetPlayerVoiceMuted; config enviada", [] {
        lvserver::Config cfg;
        cfg.port = 0;
        cfg.resourcesDir = (fs::temp_directory_path() / "lvvoice-sem-recursos").string();
        cfg.voiceRanges = {3, 8, 20};
        auto srv = std::make_unique<lvserver::Server>([](const std::string&) {});
        std::string err;
        CHECK(srv->start(cfg, &err));
        std::atomic<bool> stop{false};
        std::thread th([&] { srv->run(stop); });
        struct Join { std::atomic<bool>& s; std::thread& t; ~Join() { s = true; if (t.joinable()) t.join(); } } joiner{stop, th};
        Client a, b, c;
        Game ga, gb, gc;
        ga.me.x = 0, gb.me.x = 5, gc.me.x = 50;
        CHECK(a.connect("127.0.0.1", srv->port(), "Ana", &err) && b.connect("127.0.0.1", srv->port(), "Beto", &err) &&
              c.connect("127.0.0.1", srv->port(), "Caio", &err));
        auto pump = [&](int ms) {
            int64_t end = nowMs() + ms;
            while (nowMs() < end) {
                a.update(&ga), b.update(&gb), c.update(&gc);
                std::this_thread::sleep_for(std::chrono::milliseconds(5));
            }
        };
        pump(800);
        CHECK(a.status() == Client::Status::Connected && b.status() == Client::Status::Connected);
        bool gotCfg = false;
        for (auto& [n, args] : gb.events)
            if (n == "__lv:voice") gotCfg = nlohmann::json::parse(args)[0]["ranges"] == nlohmann::json({3, 8, 20});
        CHECK(gotCfg);
        uint8_t fake[40] = {1, 2, 3};
        for (int i = 0; i < 5; i++) a.sendVoice((uint16_t)i, 8, fake, sizeof fake); // normal: 8 m
        pump(100);
        CHECK(srv->isTalking(a.myId()));
        pump(200);
        CHECK(gb.voice.size() == 5 && gb.voice[0].first == a.myId() && gb.voice[0].second == 8);
        CHECK(gc.voice.empty()); // a 50 m: não recebe nada (nem gasta banda)
        gb.voice.clear();
        for (int i = 0; i < 5; i++) a.sendVoice((uint16_t)(10 + i), 3, fake, sizeof fake); // sussurro: 3 m
        pump(300);
        CHECK(gb.voice.empty());
        for (int i = 0; i < 5; i++) a.sendVoice((uint16_t)(20 + i), 200, fake, sizeof fake); // pede 200 m: o servidor limita a 20
        pump(300);
        CHECK(gb.voice.size() == 5 && gb.voice[0].second == 20 && gc.voice.empty());
        gb.voice.clear();
        srv->setVoiceMuted(a.myId(), true);
        for (int i = 0; i < 5; i++) a.sendVoice((uint16_t)(30 + i), 8, fake, sizeof fake);
        pump(300);
        CHECK(gb.voice.empty() && !srv->isTalking(a.myId()));
        a.disconnect(), b.disconnect(), c.disconnect();
    });

    printf("\n%d ok, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
