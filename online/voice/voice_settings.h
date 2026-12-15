#pragma once
// Configuração do chat de voz, compartilhada entre o launcher (que edita) e o cliente (que usa).
// Fica em %LOCALAPPDATA%\LeonidaVI\voice.json; o cliente relê o arquivo quando ele muda, então
// mexer no launcher com o jogo aberto já vale na hora.
#include <cmath>
#include <string>
#include <vector>

namespace lvvoice {

constexpr int kRate = 48000;  // Hz
constexpr int kFrame = 960;   // amostras por pacote (20 ms)

struct Settings {
    bool enabled = true;
    bool pushToTalk = true;      // false = automático (detecção de voz)
    int pttKey = 0x42;           // B (código de tecla virtual do Windows). N é a buzina do VODKA (bindings.ini)
    int rangeKey = 0x7A;         // F11: troca o alcance (sussurrar / normal / gritar)
    int muteKey = 0;             // 0 = sem atalho
    std::string inputDevice;     // vazio = padrão do Windows
    std::string outputDevice;
    float micVolume = 1.0f;      // 0..2
    float outputVolume = 1.0f;   // 0..2
    float vadDb = -45.0f;        // automático: abre o microfone acima disso (dBFS)
    bool micMuted = false;       // não transmite
    bool deafened = false;       // não ouve ninguém (e também não transmite, como no Discord)
    int rangeIndex = 1;          // 0 sussurrar, 1 normal, 2 gritar

    static std::string defaultPath();
    bool load(const std::string& path);       // false se não existir (mantém os padrões)
    bool save(const std::string& path) const;
    std::string toJson() const;
    bool fromJson(const std::string& text);
    void clamp();
    bool operator==(const Settings& o) const { return toJson() == o.toJson(); }
    bool operator!=(const Settings& o) const { return !(*this == o); }
};

// Nome legível de uma tecla virtual do Windows ("N", "F11", "Mouse 4", "Caps Lock"…).
std::string keyName(int vk);

// Nível RMS em dBFS (-100 para silêncio).
inline float levelDb(const float* s, int n) {
    double acc = 0;
    for (int i = 0; i < n; i++) acc += (double)s[i] * s[i];
    double rms = n ? std::sqrt(acc / n) : 0;
    return rms > 1e-5 ? (float)(20.0 * std::log10(rms)) : -100.f;
}

} // namespace lvvoice
