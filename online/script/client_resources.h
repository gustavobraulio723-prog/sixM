#pragma once
// Lado do cliente dos recursos: baixa do servidor (http://ip:porta/resources.json e /files/…) os
// client_script, shared_script, files e stream/ de cada recurso iniciado, confere o SHA-256, guarda em
// cache e roda os scripts Lua de cliente — igual ao que o FiveM faz ao entrar num servidor.
#include "../net/socket.h"
#include "runtime.h"

#include <atomic>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace lvscript {

// O que o cliente (jogo, adaptador ou cliente de teste) oferece aos scripts.
struct ClientHost {
    virtual ~ClientHost() = default;
    virtual void sendServerEvent(const std::string& name, const std::string& argsJson) = 0;
    virtual void sendChat(const std::string& text) = 0;      // vai para o servidor (comandos do servidor incluídos)
    virtual int localId() = 0;                                // id do jogador local no servidor (0 se desconectado)
    virtual bool entityPos(int id, float& x, float& y, float& z, float& heading) = 0; // local, outros jogadores e entidades
    virtual void teleportLocal(float x, float y, float z, float heading) = 0;
    virtual std::string playerName(int id) = 0;
    virtual std::vector<int> players() = 0;                   // jogadores no raio + você
    virtual std::vector<int> entities(int kind) = 0;          // 1 veículos, 2 props, 3 peds (do servidor, no raio)
    virtual std::string entityModel(int id) = 0;
    virtual void chatMessage(const std::string& author, const std::string& text, uint32_t rgb) = 0; // chat:addMessage
    virtual void notify(const std::string& text) = 0;         // ShowNotification
    virtual void drawText(float x, float y, const std::string& text, float scale, uint32_t rgba) = 0; // DrawText2D (por frame)
};

struct ClientResource {
    std::string name, version, description;
    std::vector<std::string> shared, client;
    std::unique_ptr<Runtime> rt;
};

class ClientResources {
public:
    ClientResources(ClientHost& host, std::string cacheDir, LogFn log);
    ~ClientResources();

    // Baixa (em segundo plano) o que o servidor publicou. Ao terminar, poll() reinicia os scripts.
    void sync(const lvnet::Address& server);
    // Chamar a cada frame, na thread principal.
    void poll(int64_t nowMs);
    void stopAll();

    // evento vindo do servidor (TriggerClientEvent) — entrega a quem fez RegisterNetEvent
    void onServerEvent(const std::string& name, const json& args);
    // TriggerEvent local (scripts e o próprio cliente)
    void triggerLocal(const std::string& name, const json& args);
    // "/comando args" registrado por um client_script; false se não existir (aí vai para o servidor)
    bool runLocalCommand(const std::string& line);

    struct Progress {
        bool busy = false;
        int filesDone = 0, filesTotal = 0;
        uint64_t bytesDone = 0, bytesTotal = 0;
        std::string current, error;
    };
    Progress progress();
    std::vector<std::string> running();
    size_t localCommandCount() const { return commands_.size(); }

    ClientHost& host() { return host_; }
    void addCommand(const std::string& name, Runtime* rt, int ref);

private:
    void syncThread(lvnet::Address server);
    void startScripts();
    void registerNatives(Runtime& rt);

    ClientHost& host_;
    std::string cacheRoot_, cacheDir_;
    LogFn log_;
    std::vector<ClientResource> res_;
    struct Command {
        Runtime* rt;
        int ref;
    };
    std::map<std::string, Command> commands_;
    int64_t now_ = 0;

    std::thread worker_;
    std::mutex m_;
    Progress prog_;
    bool ready_ = false;   // download terminou: poll() inicia os scripts
    json index_;
    std::atomic<bool> cancel_{false};
};

} // namespace lvscript
