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

// Um blip (ícone no mapa) pedido por um client_script (AddBlipForCoord...). sprite 0 / colour -1 / scale 0 = não mexe.
struct BlipInfo {
    float x = 0, y = 0, z = 0;
    uint32_t sprite = 0;
    int colour = -1;
    float scale = 0;
    std::string name;
};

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

    virtual bool isTalking(int id) { return false; } // NetworkIsPlayerTalking (chat de voz)

    // Blips e GPS (AddBlipForCoord, SetBlip*, RemoveBlip, SetNewWaypoint). Padrão: nada. No jogo o cliente 6M
    // leva isto ao multiplayer/crates/client/src/blip.rs (mesmo formato dos eventos __lv:blip / __lv:waypoint).
    virtual void blipSet(int id, const BlipInfo& b) {}   // criado ou mudou
    virtual void blipRemove(int id) {}
    virtual void waypoint(bool on, float x, float y, float z) {}

    // NUI (ui_page do recurso: página HTML/CSS/JS por cima do jogo). Padrão: sem NUI.
    virtual void nuiCreate(const std::string& resource, const std::string& folder, const std::string& page) {}
    virtual void nuiDestroy(const std::string& resource) {}
    virtual void nuiSend(const std::string& resource, const std::string& json) {}       // SendNUIMessage
    virtual void nuiFocus(const std::string& resource, bool focus, bool cursor) {}     // SetNuiFocus
};

struct ClientResource {
    std::string name, version, description, uiPage;
    std::map<std::string, int> nuiCallbacks; // RegisterNUICallback: nome -> função
    std::vector<std::string> shared, client, exports; // exports: declarados no fxmanifest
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

    // fetch('https://<recurso>/<nome>', {body}) vindo da página: chama o RegisterNUICallback e responde com reply(json)
    using NuiReply = std::function<void(bool ok, const std::string& json)>;
    void nuiCallback(const std::string& resource, const std::string& name, const std::string& bodyJson, NuiReply reply);
    bool nuiFocused() const { return nuiFocus_; }
    std::string cacheDir() const { return cacheDir_; }
    ClientResource* find(const std::string& name);
    void setNuiFocus(const std::string& resource, bool focus, bool cursor);
    int addNuiReply(NuiReply r) { int id = nextReply_++; replies_[id] = std::move(r); return id; }
    void finishNuiReply(int id, bool ok, const std::string& json);
    void addCommand(const std::string& name, Runtime* rt, int ref);

    // blips dos client_scripts (ids começam em 1; saem todos no stopAll)
    int blipAdd(const std::string& resource, const BlipInfo& b);
    BlipInfo* blip(int id);
    void blipChanged(int id);
    bool blipRemove(int id);
    size_t blipCount() const { return blips_.size(); }
    std::string blipText; // BeginTextCommandSetBlipName / AddTextComponentString / EndTextCommandSetBlipName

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
    bool nuiFocus_ = false;
    std::map<int, NuiReply> replies_;
    int nextReply_ = 1;
    std::map<int, std::pair<std::string, BlipInfo>> blips_;
    int nextBlip_ = 1;

    std::thread worker_;
    std::mutex m_;
    Progress prog_;
    bool ready_ = false;   // download terminou: poll() inicia os scripts
    json index_;
    std::atomic<bool> cancel_{false};
};

} // namespace lvscript
