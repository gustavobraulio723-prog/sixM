#pragma once
// Microfone e alto-falante do chat de voz (miniaudio: WASAPI no Windows). 48 kHz, captura mono, saída estéreo.
#include <atomic>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace lvvoice {

struct AudioDevice {
    std::string name;
    bool isDefault = false;
};

class Audio {
public:
    Audio();
    ~Audio();
    Audio(const Audio&) = delete;
    Audio& operator=(const Audio&) = delete;

    // Lista microfones e saídas de som. false se o sistema de áudio não abrir.
    static bool listDevices(std::vector<AudioDevice>& inputs, std::vector<AudioDevice>& outputs, std::string* err = nullptr);

    // Nome vazio = dispositivo padrão do Windows. Pode abrir só a captura ou só a saída.
    bool start(const std::string& input, const std::string& output, bool capture, bool playback, std::string* err);
    void stop();
    bool capturing() const;
    bool playing() const;

    // amostras do microfone ainda não lidas (mono, 48 kHz)
    size_t available();
    int read(float* out, int n);
    float inputDb() const { return inputDb_.load(); } // nível do microfone (pico recente, dBFS)

    // saída: preenche "frames" quadros estéreo intercalados (thread de áudio)
    std::function<void(float* stereo, int frames)> render;
    // teste do microfone: toca o que entra na saída (com este ganho), sem passar por render
    std::atomic<bool> loopback{false};
    std::atomic<float> loopbackGain{1.f};

    std::string inputName() const;
    std::string outputName() const;

    struct Impl;

private:
    std::unique_ptr<Impl> d_;
    std::atomic<float> inputDb_{-100.f};
    friend struct Impl;
};

} // namespace lvvoice
