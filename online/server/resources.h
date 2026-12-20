#pragma once
#include "database.h"
// Recursos no estilo do FiveM: cada pasta com um fxmanifest.lua dentro de resources/ é um recurso.
// Pastas entre colchetes ([exemplos], [mapas]…) são só categorias para organizar.
//
//   resources/[exemplos]/comandos/fxmanifest.lua
//   resources/[exemplos]/comandos/server.lua
//
// O servidor roda os server_script/shared_script de cada recurso iniciado num Lua 5.4 isolado,
// cria as entidades dos mapas e serve aos clientes os client_script, shared_script, files e stream/.
#include "../script/runtime.h"
#include "platform.h"

#include <atomic>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <vector>

namespace lvserver {

class Server;

struct ResourceFile {
    std::string path; // relativo ao recurso, com "/"
    std::string abs;  // caminho no disco
    uint64_t size = 0;
    std::string sha256;
    int64_t mtime = 0; // hora de modificação quando o sha256 foi calculado (arquivo mudou no disco -> recalcula)
};

struct SpawnPoint {
    float x = 0, y = 0, z = 0, heading = 0;
};

struct Resource {
    std::string name, dir, uiPage, loadscreen; // loadscreen: arquivo da tela de carregamento (FiveM: loadscreen 'x')
    bool loadscreenManual = false;             // loadscreen_manual_shutdown 'yes' // ui_page: página da NUI (HTML/CSS/JS)
    lvscript::json manifest; // diretiva -> lista de valores
    std::vector<std::string> serverScripts, clientScripts, sharedScripts, maps, dependencies;
    std::vector<ResourceFile> files; // o que os clientes baixam
    std::unique_ptr<lvscript::Runtime> rt;
    bool started = false;
    std::vector<SpawnPoint> spawns;
};

class ResourceManager {
public:
    using LogFn = std::function<void(const std::string&)>;
    ResourceManager(Server& srv, std::string dir, LogFn log);
    ~ResourceManager();

    // Procura recursos novos/alterados na pasta (não mexe nos que estão rodando).
    std::string refresh();
    bool start(const std::string& name, std::string* err);
    bool stop(const std::string& name, std::string* err);
    bool restart(const std::string& name, std::string* err);
    bool ensure(const std::string& name, std::string* err); // inicia, ou reinicia se já estiver rodando
    void stopAll();
    std::string list();
    std::string state(const std::string& name); // "started", "stopped" ou "missing"

    void tick(int64_t nowMs); // Waits, SetTimeouts e o que ficou na fila (start/stop pedidos por scripts)

    // eventos para todos os recursos iniciados; true se algum handler chamou CancelEvent()
    bool trigger(const std::string& name, const lvscript::json& args, int source);
    // evento vindo de um cliente: só entrega se algum recurso fez RegisterNetEvent(name)
    bool triggerNet(const std::string& name, const lvscript::json& args, int source);

    // comando "/nome args" (source 0 = console). found=false se nenhum recurso registrou o comando.
    bool runCommand(int source, const std::string& line, bool* found, std::string* denied);
    std::vector<std::string> commandNames();

    bool randomSpawn(SpawnPoint& out);

    // índice para os clientes (pode ser chamado de outra thread)
    std::string resourcesJson();
    bool fileFor(const std::string& resource, const std::string& path, std::string& abs);
    uint32_t revision() const { return revision_; }

    // usados pelos natives
    Server& server() { return srv_; }
    Platform* platform() { return platform_.get(); } // nullptr se "platform" estiver desligado
    void defer(std::function<void()> fn) { pending_.push_back(std::move(fn)); }
    bool isAdmin(int source, const std::string& perm);
    void addCommand(const std::string& name, lvscript::Runtime* rt, int ref, bool restricted);

private:
    friend class Platform;
    std::unique_ptr<Platform> platform_;
    std::unique_ptr<Database> db_; // banco embutido (oxmysql do multiSIX), aberto na primeira consulta
    Database* database(std::string* err);
    void importSql(Resource& r);
    struct Command {
        std::string resource;
        lvscript::Runtime* rt = nullptr;
        int ref = 0;
        bool restricted = false;
    };
    bool parseManifest(Resource& r, std::string* err);
    void scanDir(const std::string& dir, int depth, std::vector<std::pair<std::string, std::string>>& found);
    bool startInner(const std::string& name, std::string* err, std::set<std::string>& visiting);
    void loadMap(Resource& r, const std::string& rel);
    void registerNatives(lvscript::Runtime& rt);
    void rebuildIndex();
    Resource* find(const std::string& name);
    Resource* findProv(const std::string& name); // nome exato ou quem tem provide 'nome'

    Server& srv_;
    std::string dir_;
    LogFn log_;
    std::vector<std::unique_ptr<Resource>> res_;   // ordem de descoberta
    std::vector<std::string> startOrder_;           // ordem em que foram iniciados
    std::map<std::string, Command> commands_;
    std::vector<std::function<void()>> pending_;
    int64_t now_ = 0;

    std::mutex idxMu_;
    std::string indexJson_ = "[]";
    std::map<std::string, std::string> indexFiles_; // "recurso/caminho" -> arquivo no disco
    // v189d: cópia do índice para conferir a cada /resources.json se algum arquivo mudou no disco depois do start
    // (o sha256 velho fazia o cliente recusar o download e o jogador entrava sem HUD nem scripts)
    struct IndexEntry {
        size_t res, file;
        std::string abs;
        uint64_t size;
        int64_t mtime;
    };
    nlohmann::json indexDoc_;
    std::vector<IndexEntry> indexEntries_;
    void revalidateIndexLocked(); // com idxMu_ travado
    std::atomic<uint32_t> revision_{0};
};

} // namespace lvserver
