#pragma once
#include <tuple>
#include <cctype>
// Servidor de sincronização do Leonida VI Online.
// Autoritativo sobre quem está conectado e o que cada um vê: recebe o estado dos jogadores,
// valida, e envia a cada tick só o que mudou (delta) e só quem está perto (culling por raio).
#include "admin.h"
#include "../net/protocol.h"
#include "../net/socket.h"
#include "accounts.h"
#include "authority.h"
#include "bots.h"
#include "combat.h"
#include "onesync.h"

#include <array>
#include <atomic>
#include <deque>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <vector>

namespace lvserver {

class ResourceManager;

// Veículo, prop ou ped criado por script (CreateVehicle/CreateObject/CreatePed) ou por um mapa.
struct WorldEntity {
    lvnet::EntityKind kind = lvnet::EntityKind::Object;
    std::string model;
    std::string owner; // recurso que criou (some quando ele para)
    float x = 0, y = 0, z = 0, pitch = 0, roll = 0, yaw = 0;
};
constexpr uint16_t kFirstWorldEntity = 1024;

// Build do cliente a partir do texto de versão do Hello ("1.0.0+<12 hex>" -> "<12 hex>"; "<hex>" -> "<12 hex>").
// Sem build (cliente antigo) -> "". Sempre minúsculo.
inline std::string clientBuildOf(const std::string& v) {
    std::string b = v.substr(v.find('+') == std::string::npos ? 0 : v.find('+') + 1), out;
    for (char c : b) {
        if (!std::isxdigit((unsigned char)c)) return "";
        out += (char)std::tolower((unsigned char)c);
    }
    return out.size() >= 12 ? out.substr(0, 12) : "";
}
// Texto do Reject (cabe em str8) quando a versão do cliente não é a do servidor.
inline std::string clientVersionMessage(const std::string& got, const std::string& want) {
    std::string mine = clientBuildOf(got);
    return "Versao diferente do servidor: atualize o multiSIX (feche o jogo e abra o 6M de novo, ele se atualiza sozinho). "
           "Servidor: " + want + ", voce: " + (mine.empty() ? std::string("antiga") : mine);
}

struct Config {
    std::string name = "Meu servidor Leonida VI";
    std::string description = "Servidor do Leonida VI Online.";
    std::string motd = "Bem-vindo! Respeite os outros jogadores.";
    std::vector<std::string> tags{"freeroam", "pt-br"};
    std::string version = "1.0.0";
    // Versão obrigatória do cliente do jogo (como o FiveM recusa build diferente). Vazio = aceita qualquer uma.
    // Formato: os 12 primeiros hex do SHA-256 do sixm-core.bin (o cliente manda "1.0.0+<12 hex>" no Hello),
    // ou "1.0.0+<12 hex>". O scripts/release.sh imprime o valor certo. Vai no info.json em "clientVersion":
    // o launcher compara antes de abrir o jogo e se atualiza sozinho.
    std::string requiredClient;
    std::string website;  // https://… (opcional) — vira botão na presença do Discord
    std::string discord;  // convite https://discord.gg/… (opcional) — idem
    uint16_t port = 30120;
    // lista pública: "host:porta" do leonida-master (vazio = servidor não aparece na lista pública)
    std::string master;
    int maxPlayers = 64;
    int tickRate = 30;          // snapshots por segundo
    int chatBurst = lvnet::kChatBurst;       // chat/comandos seguidos permitidos por jogador
    int chatRefillMs = lvnet::kChatRefillMs; // depois da rajada, um a mais a cada N ms
    float cullRadius = 424.f;   // metros: só sincroniza quem está dentro desse raio
    int maxEntitiesPerPlayer = 512; // jogadores primeiro, depois veículos/props/peds
    // taxa adaptativa (só jogadores): até nearRadius vai em todo snapshot, até 2x a cada 2, além disso a cada 4.
    // Os alwaysNearest mais próximos vão sempre em todo snapshot. Se a soma passar de rateBudget jogadores por
    // snapshot (multidão), os demais vão 2x/4x/8x mais devagar; nunca menos que 1 a cada 8 snapshots. 0 = desligado.
    float nearRadius = 100.f;
    int alwaysNearest = 8;
    float rateBudget = 24.f;
    float maxSpeed = 150.f;     // m/s; acima disso o movimento é recusado (anti-teleporte)
    int timeoutSeconds = 15;
    // recursos (estilo FiveM): pasta com os recursos, quais iniciar, quem pode usar comandos restritos
    std::string resourcesDir = "resources";
    std::vector<std::string> resources;          // "ensure" na ordem, ao iniciar
    std::vector<std::string> admins;             // (antigo) nomes que viram grupo "admin" — prefira admin.principals
    AdminConfig admin = AdminConfig::defaults(); // senha, whitelist, grupos, logins, bans, auditoria
    std::map<std::string, std::string> convars;
    // "game" no server.json: config de jogo/mundo do DONO (mundo_branco, cru_transito, sem_save, thread_proprio,
    // primeira_vez_auto, ...). Vai para o cliente como __lv:config ["chave=valor", ...] ao entrar; passa por cima do sixm.ini.
    // Padrões: puppets/spawn/walk = 1 para ninguém ficar invisível só porque o sixm.ini do jogador não tem as chaves.
    std::map<std::string, std::string> game{{"puppets", "1"}, {"spawn", "1"}, {"walk", "1"}};
    // chat de voz 3D (proximidade)
    bool voiceEnabled = true;
    std::vector<float> voiceRanges{3.f, 8.f, 20.f}; // sussurrar, normal, gritar (metros)
    // contas/personagens (persistência do servidor, sem save do jogo)
    std::string accountsFile = "accounts.json"; // "" = só em memória (nada é gravado)
    int saveIntervalSeconds = 60;  // salva posições e grava o arquivo a cada N s (e sempre ao sair)
    bool requireLicense = false;   // true = recusa quem não mandar licença no Hello
    // tela de carregamento enviada no info.json (formato em src/core/launcher.h, LoadingScreen):
    // objeto {"image","title","text","color","music","rules":[]} ou URL HTTPS de um JSON assim. Vazio = não manda.
    std::string loadingScreenJson;
    // arquivos locais citados no loadingScreen ("image"/"music": "loading/fundo.jpg", relativo à pasta do
    // server.json): endereço servido em HTTP simples ("/server-files/loading/fundo.jpg") -> caminho no disco
    std::map<std::string, std::string> loadingFiles;
    int maxCharacters = 5;
    int64_t startMoney = 500;
    combat::Settings combat;                     // "combat": {...} no server.json (vida, colete, respawn, armas)
    onesync::Config onesync;                     // "onesync": true ou {...} no server.json (desligado por padrão; ver onesync.h)
    authority::Config sync;                      // "sync": 2 ou {"version": 2, ...}: servidor autoritativo (ver authority.h); liga o OneSync
    // API de plataforma estilo FiveM (platform.h): state bags, KVP, PerformHttpRequest, deferrals,
    // routing buckets, SetHttpHandler, SetConvar/setr, ACE em tempo real. Desligado por padrão
    // ("platform": true no server.json, ou automaticamente ao usar um server.cfg).
    bool platform = false;
    std::string kvpDir = "kvp";                  // KVP dos recursos: <kvpDir>/<recurso>.json
    std::set<std::string> replicatedConvars;     // "setr": vão também para os clientes

    static std::string defaultJson();
    // Lê o arquivo; se não existir, cria com os padrões. error recebe a mensagem se o JSON for inválido.
    static Config load(const std::string& path, std::string* error);
    // Igual a load, mas a partir do texto JSON (path só serve de base para caminhos relativos).
    static Config fromText(const std::string& text, const std::string& path, std::string* error);
    // server.cfg no estilo do FiveM (platform.cpp): set/sets/setr, ensure/start, add_ace, add_principal,
    // sv_hostname, sv_maxclients, endpoint_add_udp, exec. Liga "platform".
    static Config loadCfg(const std::string& path, std::string* error);
};

// "loading/fundo.jpg": caminho relativo seguro (sem .., sem barra inicial, sem esquema)
bool isLocalLoadingPath(const std::string& p);

class Server {
public:
    using LogFn = std::function<void(const std::string&)>;
    friend class ResourceManager;
    friend class Platform;
    explicit Server(LogFn log = {});
    ~Server();

    bool start(const Config& cfg, std::string* err);
    void run(const std::atomic<bool>& stop); // laço principal (bloqueia)
    void shutdown(const std::string& reason = "Servidor encerrado");

    // comandos do console
    std::string status();
    bool kick(uint16_t id, const std::string& reason);
    void say(const std::string& text);
    // v124c: o arquivo de config (server.json) para reler a versão exigida do cliente sem reiniciar
    void setConfigPath(const std::string& path) { cfgPath_ = path; }

    std::string infoJson();
    std::string playersJson();
    size_t playerCount();
    uint16_t port() const { return udp_.localPort(); }

    // recursos e scripts
    ResourceManager& resources() { return *res_; }
    std::string console(const std::string& line); // comandos do console (ensure, stop, restart, refresh, resources, comandos dos scripts…)
    uint16_t createEntity(const WorldEntity& e);  // 0 se o limite estourou
    bool deleteEntity(uint16_t id);
    void sendEventTo(uint16_t player, const std::string& name, const std::string& argsJson); // 0xFFFF = todos
    void sendChatTo(uint16_t player, const std::string& text);
    void teleportPlayer(uint16_t id, float x, float y, float z, float heading);
    std::string resourcesJson();
    bool setVoiceMuted(uint16_t id, bool muted);
    // v193: rádio — canal (0 = fora) e "falando no rádio" (botão apertado). Quem fala no rádio é ouvido por todo
    // o canal, longe ou perto; o cliente põe essa voz no ouvido (__lv:radio [id, falando]).
    bool setRadio(uint16_t id, int channel, int talking); // talking: -1 = não muda
    int radioChannel(uint16_t id);
    bool isTalking(uint16_t id);
    uint64_t voiceRelayed() const { return voiceRelayed_; }
    combat::Combat& combat() { return combat_; }
    void damagePlayer(uint16_t victim, uint16_t attacker, float amount); // dano por script (mesmas regras de colete/morte)
    void killPlayer(uint16_t victim);                                    // mata por script (assassino = ninguém)

    // contas
    AccountStore& accounts() { return accounts_; }
    Character* activeCharacter(uint16_t player); // nullptr se não tiver personagem carregado
    bool saveAll(std::string* err = nullptr);     // posições dos conectados + grava o arquivo
    // administração (ver admin.h). source 0 = console (pode tudo).
    Admin& admin() { return admin_; }
    bool can(uint16_t source, const std::string& perm);
    std::vector<std::string> identifiersOf(uint16_t id);  // sem trava (chamar com o servidor travado)
    std::vector<std::string> identifiersFor(uint16_t id); // com trava (testes e console)
    // comandos de admin (kick, ban, unban, bans, whitelist, password, setgroup, perms, audit, players, login…).
    // handled=false se a linha não é um deles. Usado pelo console e pelo chat ("/kick 3").
    std::string adminCommand(uint16_t source, const std::string& line, bool* handled);

    // para testes: executa um passo (recebe pacotes e, se for a hora, um tick)
    void step(int waitMs);

private:
    struct Snap {
        uint32_t tick = 0;
        lvnet::View view;
    };
    struct RelOut {
        uint16_t rid;
        std::vector<uint8_t> msg; // mensagem completa (tipo+tamanho+dados)
        int64_t lastSend = 0;
    };
    struct Client {
        // v169: evento grande do cliente chegando em pedaços (__sixm:big): id -> (nome, total, partes)
        std::map<int64_t, std::tuple<std::string, int, std::vector<std::string>>> bigIn;
        // v178: posições aceitas no último 1,5 s (compensação de atraso do tiro: o atirador viu o alvo no passado)
        std::deque<std::pair<int64_t, std::array<float, 3>>> posHist;
        lvnet::Address addr;
        uint16_t id = 0;
        uint32_t token = 0, nonce = 0;
        std::string name;
        lvnet::PlayerState state;
        bool hasState = false;
        std::string ext;        // extensão do State (carro, assento, pulo...), repassada como está
        bool extCapable = false; // já mandou extensão: entende kExt nos snapshots
        int64_t lastRecv = 0, joinedAt = 0, lastStateAt = 0;
        uint32_t echoTime = 0;
        int64_t echoAt = 0;
        uint32_t ackTick = 0;
        int rtt = 0;
        int violations = 0;
        std::array<Snap, 32> history{};
        std::map<uint16_t, lvnet::EntityState> rateLast; // taxa adaptativa: último movimento enviado de cada jogador
        std::deque<RelOut> relOut;
        uint16_t nextRid = 1;
        std::deque<uint16_t> relSeen;
        uint64_t bytesOut = 0, bytesIn = 0;
        int64_t teleportGraceUntil = 0;
        int eventsThisSecond = 0;
        int64_t eventWindow = 0;
        bool voiceMuted = false;   // SetPlayerVoiceMuted
        int64_t lastVoiceAt = 0;
        int voiceThisSecond = 0;
        int64_t voiceWindow = 0;
        uint8_t voiceRange = 0;
        int radioCh = 0;
        bool radioTalk = false;
        double chatTokens = lvnet::kChatBurst; // balde de fichas do limite de chat
        int64_t chatRefillAt = 0;
        bool chatWarned = false;
        std::string license;  // vazio = sem conta
        uint32_t charId = 0;  // personagem carregado
        std::set<std::string> loginGroups; // grupos ganhos com /login nesta sessão
        int loginFails = 0;                // /login errados seguidos (5 = expulso)
        int64_t vitalsSentAt = 0;
        int64_t voidAskAt = -1000000; // v109: último resgate do limbo (pedido do cliente tem intervalo)
        bool v2 = false; // mandou V2Hello (sync v2): recebe correções, bags, assentos
        bool bot = false;   // bot do servidor (bots.cpp): sem rede, nada é enviado a ele
        bots::Brain brain;  // só para bots
    };

    void receive();
    void handlePacket(const lvnet::Address& from, const uint8_t* data, int n);
    void handleHello(const lvnet::Address& from, lvnet::Reader& r);
    void tick();
    void handleAccount(Client& c, uint8_t op, const std::string& body);
    void sendAccount(Client& c, uint8_t op, const nlohmann::json& reply);
    bool rescuePlayer(uint16_t id, const char* why);
    void voidTick(int64_t now);
    void persistClient(Client& c); // posição atual -> personagem (em memória)
    void sendSnapshot(Client& c);
    void onesyncTick(int64_t now, const std::map<uint16_t, uint64_t>& snapBytes);
    void sendWelcome(Client& c);
    void queueReliable(Client& c, lvnet::Msg type, const std::function<void(lvnet::Writer&)>& body);
    void broadcastChat(uint16_t from, const std::string& text);
    bool chatAllowed(Client& c, int64_t now);
    void sendBye(const lvnet::Address& to, uint32_t token, const std::string& reason);
    void removeClient(uint16_t id, const std::string& reason, bool notify);
    std::string uniqueName(const std::string& wanted);
    void httpLoop();
    void masterLoop();
public:
    // monta a URL do heartbeat (caminho + query) com o estado atual; exposto para testes
    std::string heartbeatPath();
    bool sendHeartbeat(); // true se o master aceitou
private:
    void serveHttp(intptr_t c, const std::string& peer = ""); // peer: IP de quem pediu (SetHttpHandler vê em req.address)
    void log(const std::string& s);
    void handleShot(Client& c, lvnet::Reader& b, int64_t now);
    void announceDeath(uint16_t victim, uint32_t weapon);
    void combatTick(int64_t now);
    void sendVitals(Client& c, int64_t now);
    // sync v2 (authority.h)
    void v2Tick(int64_t now);
    void v2Hello(Client& c, uint8_t proto);
    void v2Event(Client& c, const std::string& name, const nlohmann::json& args);
    void v2Unseated(uint16_t player, uint16_t veh);
    void v2SendBagsTo(Client& c);
    void v2BroadcastBucket(const std::string& name, const nlohmann::json& args, uint32_t bucket);
    bool vehiclePos(uint16_t veh, float out[3]) const;
    nlohmann::json v2ConfigJson();

    Config cfg_;
    std::string cfgPath_;
    int64_t cfgCheckAt_ = 0;
    long long cfgStamp_ = 0;
    void recarregarVersao(int64_t now);
    LogFn log_;
    lvnet::UdpSocket udp_;
    lvnet::TcpListener tcp_;
    std::thread http_, master_;
    int lastHeartbeatCode_ = 0;
    std::atomic<bool> stopping_{false};
    std::recursive_mutex m_;
    std::map<uint16_t, Client> clients_; // por id
    uint32_t tick_ = 0;
    int64_t nextTick_ = 0, startedAt_ = 0;
    uint64_t rng_ = 0;
    std::map<uint16_t, WorldEntity> world_;
    uint16_t nextEntity_ = kFirstWorldEntity;
    std::unique_ptr<ResourceManager> res_;
    std::atomic<int> httpThreads_{0};
    uint64_t voiceRelayed_ = 0;
    void relayVoice(Client& from, uint16_t seq, uint8_t range, const uint8_t* data, int n);
    AccountStore accounts_;
    int64_t nextSave_ = 0;
    Admin admin_;
    std::map<uint32_t, std::pair<int, int64_t>> badPassword_; // ip -> (falhas, início da janela)
    std::string actorName(uint16_t source);
    combat::Combat combat_;
    onesync::World sync_; // OneSync (só com cfg_.onesync.enabled)
    authority::Authority auth_; // sync v2 (só com cfg_.sync.enabled())
public:
    // sync v2 / scripts: dimensões, state bags, assentos (seguros sem v2: tudo no bucket 0)
    authority::Authority& authorityState() { return auth_; }
    bool v2Enabled() const { return cfg_.sync.enabled(); }
    void setPlayerBucket(uint16_t id, uint32_t bucket);
    void setEntityBucket(uint16_t ent, uint32_t bucket);
    bool setStateBag(const std::string& bag, const std::string& key, const std::string& json); // json "" = apagar
    std::string authorityJson(); // números para o console / testes
    std::string v2Set(const std::string& key, const std::string& value); // console "syncset": muda regra e avisa os clientes

    const onesync::World& onesyncWorld() const { return sync_; } // testes e status

    // bots do servidor (bots.cpp; API Lua SixmBot*). Aparecem aos clientes como jogadores normais.
    uint16_t botCreate(const std::string& name, float x, float y, float z, float heading, const std::string& owner,
                       const bots::Options& opt = {}); // 0 = servidor cheio / nome inválido
    bool botRemove(uint16_t id, bool onlyMarked = false); // na hora (não chamar dentro de um laço em clients_)
    bool botMove(uint16_t id, std::vector<bots::Point> path, float speed, bool loop);
    bool botStop(uint16_t id);
    bool botSetHome(uint16_t id, float x, float y, float z, float heading);
    bool botRespawn(uint16_t id, const float* at = nullptr); // at = {x,y,z,heading} ou nullptr = casa
    bool isBot(uint16_t id);
    bool botMarkRemoving(uint16_t id); // SixmBotRemove: some de isBot/SixmBotList já; sai de verdade no próximo passo
    std::vector<uint16_t> botIds(const std::string& owner = ""); // "" = de todos os recursos
    const bots::Brain* botBrain(uint16_t id); // testes
    void botsOwnerStopped(const std::string& resource);
    std::string botsStatus();
    size_t humanCount(); // conectados de verdade (sem bots)
private:
    void botsTick(int64_t now);
    void botAfterDamage(const nlohmann::json& args);
    void botAfterDeath(uint16_t victim, uint32_t weapon);
    int64_t botsLastTick_ = 0;
    uint16_t botNextId_ = 0;
public:
};

std::string sanitizeName(const std::string& in); // vazio se inválido (3 a 20 caracteres)
std::string jsonEscape(const std::string& s);

} // namespace lvserver
