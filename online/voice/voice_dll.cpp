// sixm_voice.dll: o chat de voz 3D do 6M para o cliente do jogo (multiplayer/crates/client, Rust).
//
// O cliente Rust carrega este DLL da pasta mods (ao lado do sixm_client.dll) e faz a parte da rede:
// manda os pacotes de voz que saem daqui (Msg::Voice) e entrega os que chegam do servidor. Este DLL
// faz o resto, com o mesmo motor do cliente de teste (voice_codec/voice_audio): microfone e fone
// (WASAPI via miniaudio), Opus, push-to-talk ou automático, volume pela distância e lado pela
// direção. Configuração: a mesma do launcher (%LOCALAPPDATA%\LeonidaVI\voice.json), relida quando
// muda. Não lê nem escreve nada do jogo: posições e direção chegam do cliente.
//
// Todas as funções são chamadas da mesma thread (o laço do cliente); o áudio tem a sua.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <deque>
#include <memory>
#include <string>
#include <vector>

#include "voice_audio.h"
#include "voice_codec.h"
#include "voice_settings.h"

using namespace lvvoice;

namespace {

int64_t nowMs() {
    return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

std::string fmt(const char* f, ...) {
    char b[512];
    va_list ap;
    va_start(ap, f);
    vsnprintf(b, sizeof b, f, ap);
    va_end(ap);
    return b;
}

const char* kRangeNames[] = {"Sussurrar", "Normal", "Gritar", "Alcance 4", "Alcance 5", "Alcance 6", "Alcance 7", "Alcance 8"};

struct Engine {
    Settings set;
    std::string path = Settings::defaultPath(), sig;
    Audio audio;
    Transmitter tx;
    Mixer mixer;
    std::vector<float> ranges{3.f, 8.f, 20.f};
    bool serverVoice = true;
    bool prevRange = false, prevMute = false, wasConnected = false;
    int64_t nextReload = 0, nextRetry = 0, nextPrune = 0;
    std::vector<float> frame = std::vector<float>(kFrame);
    struct Packet {
        uint16_t seq;
        uint8_t range;
        std::vector<uint8_t> data;
    };
    std::deque<Packet> out;
    std::deque<std::string> notes;

    void note(const std::string& s) {
        if (notes.size() < 32) notes.push_back(s);
    }

    void openAudio() {
        audio.stop();
        std::string err;
        if (!set.enabled) {
            note("voz: desligada no launcher");
            return;
        }
        if (!audio.start(set.inputDevice, set.outputDevice, true, true, &err))
            note("voz: " + err);
        else
            note("voz: microfone \"" + audio.inputName() + "\" · saída \"" + audio.outputName() + "\" · " +
                 (set.pushToTalk ? "aperte " + keyName(set.pttKey) + " para falar" : fmt("automático (%.0f dB)", set.vadDb)));
    }

    void apply(bool force) {
        Settings n;
        n.load(path);
        std::string s = n.toJson();
        if (!force && s == sig) return;
        bool devices = force || n.enabled != set.enabled || n.inputDevice != set.inputDevice || n.outputDevice != set.outputDevice;
        set = n;
        sig = s;
        if (devices) openAudio();
    }

    static bool down(int vk) { return vk > 0 && (GetAsyncKeyState(vk) & 0x8000) != 0; }

    void update(bool connected) {
        int64_t now = nowMs();
        if (now >= nextReload) {
            nextReload = now + 1000;
            apply(false);
            if (set.enabled && (!audio.capturing() || !audio.playing()) && now >= nextRetry) { // fone plugado depois
                nextRetry = now + 15000;
                std::string e;
                if (audio.start(set.inputDevice, set.outputDevice, true, true, &e))
                    note("voz: microfone \"" + audio.inputName() + "\" · saída \"" + audio.outputName() + "\"");
            }
        }
        if (now >= nextPrune) {
            nextPrune = now + 5000;
            mixer.prune(now);
        }
        if (set.rangeIndex >= (int)ranges.size()) set.rangeIndex = (int)ranges.size() - 1;
        if (set.rangeIndex < 0) set.rangeIndex = 0;
        bool rk = down(set.rangeKey), mk = down(set.muteKey);
        if (rk && !prevRange && set.enabled) {
            set.rangeIndex = (set.rangeIndex + 1) % (int)ranges.size();
            set.save(path);
            sig = set.toJson();
            note(fmt("Voz: alcance %s (%.0f m)", kRangeNames[std::min(set.rangeIndex, 7)], ranges[set.rangeIndex]));
        }
        if (mk && !prevMute && set.enabled) {
            set.micMuted = !set.micMuted;
            set.save(path);
            sig = set.toJson();
            note(set.micMuted ? "Voz: microfone desativado" : "Voz: microfone ativado");
        }
        prevRange = rk, prevMute = mk;

        bool canTalk = set.enabled && serverVoice && !set.micMuted && !set.deafened && connected;
        bool ptt = down(set.pttKey);
        uint8_t rangeM = (uint8_t)std::clamp(std::lround(ranges[set.rangeIndex]), 1L, 250L);
        uint8_t pkt[1200];
        while (audio.available() >= (size_t)kFrame) {
            audio.read(frame.data(), kFrame);
            for (auto& x : frame) x = std::clamp(x * set.micVolume, -1.f, 1.f);
            int n = tx.process(frame.data(), set.pushToTalk, ptt && canTalk, canTalk ? set.vadDb : 1000.f, pkt, sizeof pkt);
            if (n > 0 && canTalk && out.size() < 50) out.push_back({(uint16_t)(tx.nextSeq() - 1), rangeM, std::vector<uint8_t>(pkt, pkt + n)});
        }
        if (!canTalk && tx.talking()) { // soltou/mutou: fecha o microfone na hora
            std::fill(frame.begin(), frame.end(), 0.f);
            for (int i = 0; i < 30 && tx.talking(); i++) tx.process(frame.data(), true, false, 0, pkt, sizeof pkt);
        }
        mixer.setVolume(set.outputVolume);
        mixer.setDeafened(set.deafened || !set.enabled || !serverVoice);
        if (!connected && wasConnected) {
            mixer.clear();
            out.clear();
        }
        wasConnected = connected;
    }
};

Engine* E = nullptr;

} // namespace

#define EXPORT extern "C" __declspec(dllexport)

// Abre o microfone e o fone com a configuração do launcher. 1 = pronto (mesmo sem dispositivo:
// as mensagens de sixm_voice_note dizem o que houve).
EXPORT int sixm_voice_open() {
    if (E) return 1;
    try {
        E = new Engine();
        // o cliente lê a rede a cada 50 ms: começa com 120 ms guardados e segura 200 ms de atraso
        E->mixer.setBuffering(6, 200);
        E->audio.render = [](float* o, int n) {
            if (E) E->mixer.render(o, n);
        };
        E->apply(true);
        return 1;
    } catch (...) {
        delete E;
        E = nullptr;
        return 0;
    }
}

EXPORT void sixm_voice_close() {
    if (!E) return;
    E->audio.stop();
    delete E;
    E = nullptr;
}

// Evento __lv:voice do servidor: voz ligada e os alcances (m), na ordem sussurrar/normal/gritar.
EXPORT void sixm_voice_server(int enabled, const float* ranges, int count) {
    if (!E) return;
    E->serverVoice = enabled != 0;
    if (ranges && count > 0) {
        std::vector<float> r;
        for (int i = 0; i < count && i < 8; i++)
            if (std::isfinite(ranges[i]) && ranges[i] > 0) r.push_back(std::min(ranges[i], 250.f));
        if (!r.empty()) E->ranges = r;
    }
    if (!E->serverVoice) E->note("voz: desativada neste servidor");
}

// Quem ouve: posição e direção (graus, 0 = norte/+y, sentido horário).
EXPORT void sixm_voice_listener(float x, float y, float z, float headingDeg) {
    if (E) E->mixer.setListener(x, y, z, headingDeg);
}

EXPORT void sixm_voice_speaker(uint16_t id, float x, float y, float z) {
    if (E) E->mixer.setSpeakerPos(id, x, y, z);
}

// Pacote de voz que chegou do servidor (Msg::Voice S->C).
EXPORT void sixm_voice_incoming(uint16_t speaker, uint16_t seq, uint8_t range, const uint8_t* opus, int size) {
    if (E && opus && size > 0 && size <= 1000) E->mixer.push(speaker, seq, range, opus, size, nowMs());
}

// Processa o microfone e as teclas. Chamar a cada volta do laço.
EXPORT void sixm_voice_update(int connected) {
    if (E) E->update(connected != 0);
}

// Próximo pacote para mandar ao servidor (Msg::Voice C->S). Devolve o tamanho, 0 se não há.
EXPORT int sixm_voice_take(uint8_t* out, int max, uint16_t* seq, uint8_t* range) {
    if (!E || E->out.empty() || !out || !seq || !range) return 0;
    auto& p = E->out.front();
    int n = (int)p.data.size();
    if (n > max) {
        E->out.pop_front();
        return 0;
    }
    std::memcpy(out, p.data.data(), n);
    *seq = p.seq;
    *range = p.range;
    E->out.pop_front();
    return n;
}

// Próxima mensagem (UTF-8) para o log/chat. Devolve o tamanho, 0 se não há.
EXPORT int sixm_voice_note(char* out, int max) {
    if (!E || E->notes.empty() || !out || max <= 1) return 0;
    std::string s = E->notes.front();
    E->notes.pop_front();
    int n = (int)std::min<size_t>(s.size(), (size_t)max - 1);
    std::memcpy(out, s.data(), n);
    out[n] = 0;
    return n;
}

// 1 enquanto este jogador está transmitindo.
EXPORT int sixm_voice_talking() {
    return E && E->tx.talking() ? 1 : 0;
}

// Estado para o HUD dos scripts: alcance atual (índice e metros), falando agora (o microfone está
// mandando voz) e bits: 1 = voz ligada (launcher + servidor), 2 = microfone mudo, 4 = som mudo.
// Devolve 0 se a voz não abriu. Opcional para o cliente: DLL antigo não tem esta função.
EXPORT int sixm_voice_state(int* rangeIndex, float* rangeM, int* talking, int* flags) {
    if (!E) return 0;
    int i = std::clamp(E->set.rangeIndex, 0, (int)E->ranges.size() - 1);
    if (rangeIndex) *rangeIndex = i;
    if (rangeM) *rangeM = E->ranges.empty() ? 0.f : E->ranges[i];
    if (talking) *talking = E->tx.talking() ? 1 : 0;
    if (flags) *flags = ((E->set.enabled && E->serverVoice) ? 1 : 0) | (E->set.micMuted ? 2 : 0) | (E->set.deafened ? 4 : 0);
    return 1;
}
