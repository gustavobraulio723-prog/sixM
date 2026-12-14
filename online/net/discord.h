#pragma once
// Discord Rich Presence (o "Jogando Leonida VI Online" no perfil, como o FiveM mostra).
// Fala direto com o app do Discord pelo IPC local (\\.\pipe\discord-ipc-N), sem SDK e sem internet.
// Tudo roda numa thread própria: se o Discord não estiver aberto, tenta de novo a cada 15 s, sem travar nada.
#include <atomic>
#include <condition_variable>
#include <cstdint>
#include <mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>

namespace lvdiscord {

struct Activity {
    std::string details;          // 1ª linha (ex.: nome do servidor)
    std::string state;            // 2ª linha (ex.: "Jogando")
    std::string largeImage;       // chave da imagem enviada em Rich Presence → Art Assets
    std::string largeText;        // texto ao passar o mouse na imagem grande
    std::string smallImage, smallText;
    int64_t startTime = 0;        // unix (s): mostra "há 12:34"
    std::string partyId;          // com partySize/partyMax mostra "(14 de 64)"
    int partySize = 0, partyMax = 0;
    std::vector<std::pair<std::string, std::string>> buttons; // até 2: rótulo, URL https
    bool operator==(const Activity&) const = default;
};

class Presence {
public:
    explicit Presence(std::string applicationId);
    ~Presence();
    Presence(const Presence&) = delete;
    Presence& operator=(const Presence&) = delete;

    void set(const Activity& a); // só envia se mudou; respeita o limite do Discord
    void clear();
    bool connected() const { return connected_; }
    std::string user() const; // nome de quem está logado no Discord (vazio se não conectado)

    // para testes: troca o caminho do pipe (padrão \\.\pipe\discord-ipc-0..9)
    static void setPipePrefixForTests(const std::string& prefix);
    static std::string buildActivityJson(const Activity& a, int pid, const std::string& nonce); // exposto para testes

private:
    void loop();
    std::string appId_;
    std::thread th_;
    std::atomic<bool> stop_{false}, connected_{false};
    mutable std::mutex m_;
    std::condition_variable cv_;
    Activity want_;
    bool wantSet_ = false, wantClear_ = false, dirty_ = false;
    std::string user_;
};

int64_t unixNow();

} // namespace lvdiscord
