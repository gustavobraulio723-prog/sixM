#pragma once
// Chat de voz 3D (proximidade, estilo pma-voice/Mumble do FiveM):
//  - Transmitter: microfone -> ganho -> push-to-talk ou detecção de voz -> Opus (20 ms, ~24 kbps)
//  - Mixer: pacotes de cada jogador -> buffer de jitter -> Opus (com correção de perda) ->
//           volume pela distância + lado esquerdo/direito pela direção -> estéreo
#include "voice_settings.h"

#include <cstdint>
#include <deque>
#include <map>
#include <memory>
#include <mutex>
#include <vector>

struct OpusEncoder;
struct OpusDecoder;

namespace lvvoice {

// Volume em cada ouvido para uma voz em (sx, sy) ouvida por quem está em (lx, ly) olhando para "heading"
// (graus, 0 = norte/+y, sentido horário). Fora do alcance: 0.
struct Gains {
    float left = 0, right = 0;
};
Gains spatialize(float lx, float ly, float lz, float headingDeg, float sx, float sy, float sz, float range);

class Transmitter {
public:
    Transmitter();
    ~Transmitter();
    // Processa um bloco de 20 ms (kFrame amostras, já com o ganho do microfone).
    // wantTalk = tecla do push-to-talk apertada (ignorado no modo automático).
    // Devolve o tamanho do pacote Opus em out (0 = não transmitiu neste bloco).
    int process(const float* frame, bool pushToTalk, bool wantTalk, float vadDb, uint8_t* out, int max);
    bool talking() const { return talking_; }
    float lastDb() const { return lastDb_; }
    uint16_t nextSeq() const { return seq_; }

private:
    OpusEncoder* enc_ = nullptr;
    bool talking_ = false;
    int hangFrames_ = 0;
    float lastDb_ = -100;
    uint16_t seq_ = 0;
};

class Mixer {
public:
    Mixer();
    ~Mixer();
    // pacote recebido (thread principal)
    void push(uint16_t speaker, uint16_t seq, uint8_t range, const uint8_t* data, int n, int64_t nowMs);
    void setListener(float x, float y, float z, float headingDeg);
    void setSpeakerPos(uint16_t speaker, float x, float y, float z);
    void setVolume(float v) { volume_ = v; }
    void setDeafened(bool d) { deafened_ = d; }
    // Buffer de jitter: quantos pacotes esperar antes de começar a tocar (padrão 3 = 60 ms) e,
    // com holdMs > 0, quanto tempo segurar em silêncio (sem pular a sequência) quando os pacotes
    // atrasam no meio da fala. O cliente do jogo lê a rede a cada 50 ms, então chega em rajadas.
    void setBuffering(int startPackets, int holdMs) { startPackets_ = startPackets < 1 ? 1 : startPackets; holdMs_ = holdMs; }
    // estéreo intercalado (L, R), chamado pela thread de áudio
    void render(float* out, int frames);
    bool talking(uint16_t speaker, int64_t nowMs);
    std::vector<uint16_t> speakers(int64_t nowMs); // quem está falando agora
    void removeSpeaker(uint16_t speaker);
    void clear();
    void prune(int64_t nowMs); // tira quem está calado há muito tempo

private:
    struct Speaker {
        OpusDecoder* dec = nullptr;
        std::map<uint16_t, std::vector<uint8_t>> packets; // por número de sequência
        bool playing = false;
        uint16_t expected = 0;
        int missing = 0;
        std::vector<float> pcm; // decodificado e ainda não tocado
        size_t pcmPos = 0;
        float x = 0, y = 0, z = 0, range = 8;
        bool hasPos = false;
        Gains cur, target;
        int64_t lastPacket = 0, arrived = 0;
        ~Speaker();
    };
    bool nextFrame(Speaker& s); // decodifica os próximos 20 ms (ou para, se acabou a fala)
    std::mutex m_;
    std::map<uint16_t, std::unique_ptr<Speaker>> sp_;
    float lx_ = 0, ly_ = 0, lz_ = 0, lh_ = 0;
    float volume_ = 1;
    bool deafened_ = false;
    int startPackets_ = 3, holdMs_ = 0;
};

} // namespace lvvoice
