#pragma once
// API de plataforma no estilo do FiveM para quem escreve recursos (ligada com "platform": true no
// server.json ou usando um server.cfg). Nada aqui é gameplay: são as peças que o dono do servidor usa.
//
//   State bags   GlobalState / Player(src).state / Entity(id).state, AddStateBagChangeHandler
//   KVP          SetResourceKvp*/GetResourceKvp*/DeleteResourceKvp/StartFindKvp (arquivo por recurso)
//   Convars      SetConvar, SetConvarReplicated (setr: vai para os clientes), GetConvarFloat/Bool
//   ACE          add_ace / remove_ace / add_principal / remove_principal (console, server.cfg, ExecuteCommand)
//   HTTP         PerformHttpRequest (só http://), SetHttpHandler (http://ip:porta/<recurso>/...)
//   Deferrals    AddEventHandler('playerConnecting', function(name, setKickReason, deferrals) ...)
//   Buckets      Set/GetPlayerRoutingBucket, Set/GetEntityRoutingBucket (filtra o que cada um vê)
//
// Tudo roda na thread principal do servidor (com o mutex do Server travado), exceto o que diz o contrário.
#include "../net/socket.h"
#include "../script/runtime.h"

#include <atomic>
#include <condition_variable>
#include <deque>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <vector>

namespace lvserver {

class Server;
class ResourceManager;
struct AdminConfig;

// "add_ace group.admin command.kick allow" etc. Devolve false (e o motivo) se a linha não é de ACE ou é inválida.
// handled = a linha era um desses comandos.
bool applyAceLine(AdminConfig& a, const std::string& line, bool* handled, std::string* msg);

// URL http://host[:porta]/caminho -> partes. false se não for http://
bool splitHttpUrl(const std::string& url, std::string& host, uint16_t& port, std::string& path);

class Platform {
public:
    Platform(Server& srv, ResourceManager& rm);
    ~Platform();

    void registerNatives(lvscript::Runtime& rt); // natives + prelúdio da plataforma (chamar antes de finishSetup)
    static const char* prelude();               // Lua rodado depois do prelúdio base
    void tick(int64_t nowMs);
    void onResourceStop(const std::string& name);

    // ---- conexão (deferrals)
    enum class Gate { Admit, Wait, Reject };
    // why: motivo (Reject) ou o último deferrals.update (Wait)
    Gate connecting(const lvnet::Address& from, uint32_t nonce, const std::string& name, const std::vector<std::string>& ids, std::string& why);
    bool pendingInfo(int tempId, std::string* name, std::vector<std::string>* ids) const;

    // ---- jogadores
    void onJoin(uint16_t id); // manda state bags e convars replicados
    void onDrop(uint16_t id);
    void onEntityDeleted(uint16_t id);

    // ---- HTTP (chamado da thread do HTTP; bloqueia até a resposta ou 10 s)
    bool httpWants(const std::string& path);
    std::string httpServe(const std::string& method, const std::string& path, const std::string& peer, const std::string& rawHeaders = "", const std::string& body = "");

    // ---- console: set/sets/setr/add_ace/... handled=false se não for daqui
    std::string console(const std::string& line, bool* handled);

    // ---- state bags (usados pelos natives e pelos testes)
    lvscript::json bagGet(const std::string& bag, const std::string& key) const;
    bool bagSet(const std::string& bag, const std::string& key, const lvscript::json& v, bool replicated, std::string* err);
    lvscript::json replicatedBags() const;

    // ---- KVP
    struct Kvp {
        lvscript::json data = lvscript::json::object();
        bool dirty = false;
    };
    Kvp& kvp(const std::string& resource);
    void flushKvp(bool force);

    Server& srv;
    ResourceManager& rm;

    struct Pending {
        int tempId = 0;
        lvnet::Address addr;
        uint32_t nonce = 0;
        std::string name;
        std::vector<std::string> ids;
        bool deferred = false, done = false, rejected = false;
        std::string reason, message;
        int64_t startedAt = 0, finishedAt = 0;
    };
    std::map<int, Pending> pending_; // tempId -> conexão em andamento
    std::map<std::string, std::map<std::string, std::pair<lvscript::json, bool>>> bags_; // bag -> chave -> (valor, replicado)
    std::map<std::string, Kvp> kvp_;
    std::map<std::string, std::pair<std::vector<std::string>, size_t>> kvpFind_; // handle -> (chaves, posição)
    int nextFind_ = 1;
    int nextTemp_ = 40000;
    int64_t now_ = 0, nextFlush_ = 0;

    // HTTP de saída (PerformHttpRequest): threads devolvem para cá; tick entrega
    struct HttpDone {
        std::string resource;
        const void* rt = nullptr;
        int ref = 0;
        int status = 0;
        std::string body, error;
        lvscript::json headers;
    };
    std::mutex outMu_;
    std::vector<HttpDone> outDone_;
    std::shared_ptr<std::atomic<int>> outRunning_;

    // HTTP de entrada (SetHttpHandler)
    struct HttpReq {
        int id = 0;
        std::string resource, method, path, peer, reqBody;
        lvscript::json reqHeaders = lvscript::json::object();
        bool taken = false, answered = false;
        int status = 200;
        lvscript::json headers = lvscript::json::object();
        std::string body;
    };
    mutable std::mutex inMu_;
    std::condition_variable inCv_;
    std::set<std::string> httpResources_;
    std::deque<std::shared_ptr<HttpReq>> inQueue_;
    std::map<int, std::shared_ptr<HttpReq>> inFlight_;
    int nextReq_ = 1;
    void answer(int id, int status, const lvscript::json& headers, const std::string& body);
};

} // namespace lvserver
