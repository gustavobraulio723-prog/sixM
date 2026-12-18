#pragma once
// Núcleo do launcher: manifest do cliente, instalação com resume, verificação do GTA VI,
// localização do jogo, configuração, servidores e abertura do jogo em modo online.
#include "common.h"

#include <memory>

namespace lv {

// ---------------------------------------------------------------- cliente online (manifest.json)

struct ManifestFile {
    std::string path;
    uint64_t size = 0;
    std::string sha256;
};

// Auto-atualização do próprio launcher (opcional no manifest): "launcher": {"version","url","size","sha256"}.
// "url" pode ser absoluta (https) ou relativa ao "baseUrl".
struct LauncherUpdate {
    std::string version, url;
    uint64_t size = 0;
    std::string sha256;
};

struct Manifest {
    std::string version, executable, baseUrl;
    std::vector<ManifestFile> files;
    std::optional<LauncherUpdate> launcher;
    uint64_t totalBytes() const;
    std::string fileUrl(const std::string& rel) const;
};

Manifest parseManifest(const std::string& json);

// Compara versões "1.2.10" numericamente: <0, 0, >0.
int compareVersions(const std::string& a, const std::string& b);
// Se o manifest anuncia um launcher mais novo que current: baixa, confere tamanho e SHA-256 e troca o .exe
// em execução (o antigo vira "<exe>.old"). Devolve true se trocou (quem chama deve reabrir o launcher).
bool selfUpdate(const Manifest& m, const std::string& current, const std::atomic<bool>& cancel);
// Apaga o "<exe>.old" deixado por uma atualização anterior.
void cleanupSelfUpdate();

enum class InstallStatus { NotInstalled, Update, Repair, Ready };
InstallStatus checkStatus(const Manifest& m, const fs::path& installDir);

struct Progress {
    enum Phase { Verifying, Downloading, Done } phase = Verifying;
    std::string file;
    int index = 0, count = 0;
    uint64_t done = 0, total = 0;
    double speed = 0; // bytes/s
};
using ProgressFn = std::function<void(const Progress&)>;

struct InstallResult {
    int downloaded = 0;
    uint64_t bytes = 0;
};
// Verifica, baixa só o que falta (com resume e SHA-256) e grava o estado. Lança Cancelled/Error.
InstallResult install(const Manifest& m, const fs::path& installDir, const ProgressFn& onProgress,
                      const std::atomic<bool>& cancel);

// ---------------------------------------------------------------- jogo original (gamecheck.json)

struct GameCheckFile {
    std::string path;
    uint64_t size = 0;
    std::string sha256; // vazio = só confere existência e tamanho
};

struct GameCheck {
    std::string gameVersion, executable;
    std::vector<GameCheckFile> files;
};

GameCheck parseGameCheck(const std::string& json);

struct VerifyResult {
    std::vector<std::string> missing, sizeMismatch, hashMismatch;
    int checked = 0;
    bool ok() const { return missing.empty() && sizeMismatch.empty() && hashMismatch.empty(); }
    int problemCount() const { return int(missing.size() + sizeMismatch.size() + hashMismatch.size()); }
    std::vector<std::string> problems() const;
};

struct VerifyProgress {
    std::string file;
    int index = 0, count = 0;
    uint64_t done = 0, total = 0;
};
// deep=false: existência + tamanho. deep=true: também SHA-256 dos arquivos que têm hash.
VerifyResult verifyGame(const fs::path& gameDir, const GameCheck& gc, bool deep,
                        const std::function<void(const VerifyProgress&)>& onProgress = {},
                        const std::atomic<bool>* cancel = nullptr);

// ---------------------------------------------------------------- configuração

struct RegistryRef {
    std::string hive = "HKLM", key, value;
};

struct GameConfig {
    std::string name = "Grand Theft Auto VI";
    std::string path; // pasta do jogo (definida na primeira configuração; editável à mão)
    std::string checkUrl;
    std::string steamFolderName, epicDisplayName;
    std::vector<std::string> searchPaths;
    std::vector<RegistryRef> registryKeys;
};

// Tela de carregamento do servidor (como a loadscreen do FiveM). Vem no info.json em "loadingScreen":
// um objeto {"image","title","text","color":"#rrggbb","music","rules":[]} ou uma URL HTTPS para esse JSON.
// image/music são URLs HTTPS; o launcher baixa, guarda em cache e valida. Campos vazios = visual padrão.
struct LoadingScreen {
    static constexpr size_t kMaxImageBytes = 8u << 20, kMaxMusicBytes = 12u << 20, kMaxJsonBytes = 64u << 10;
    static constexpr int kMaxImageSide = 4096;
    std::string image, title, text, music;
    uint32_t color = 0; // 0xRRGGBB | 0xFF000000 quando definida; 0 = cor padrão
    std::vector<std::string> rules;
    bool empty() const { return image.empty() && title.empty() && text.empty() && music.empty() && !color && rules.empty(); }
};
// Lê o objeto loadingScreen (texto JSON). Corta textos longos, ignora URLs não-HTTPS e cores inválidas.
LoadingScreen parseLoadingScreen(const std::string& json);
// Confere se os bytes são PNG ou JPEG e lê largura/altura do cabeçalho. Falso se não for imagem aceita.
bool sniffImage(const std::string& bytes, int* w = nullptr, int* h = nullptr);
// Confere se os bytes parecem MP3/WAV (o que o MCI do Windows toca sem codec extra) (música da tela de carregamento).
bool sniffAudio(const std::string& bytes);

struct ServerInfo {
    std::string name, host = "127.0.0.1";
    int port = 30120;
    std::string description, version, infoUrl;
    int players = 0, maxPlayers = 0;
    std::vector<std::string> tags;
    bool needsPassword = false;  // info.json "password": true -> o launcher pergunta a senha antes de abrir o jogo
    bool requireLicense = false; // info.json "requireLicense": true -> só entra quem vem pelo launcher (licença)
    std::string clientVersion;   // info.json "clientVersion": build obrigatório (12 hex do SHA-256 do sixm-core.bin); vazio = qualquer
    LoadingScreen loading;   // do info.json ("loadingScreen" objeto)
    std::string loadingUrl;  // ou URL HTTPS de um JSON com o mesmo formato

    std::string key() const { return host + ":" + std::to_string(port); }
    std::string display() const { return name.empty() ? key() : name; }
    // Atualiza com o info.json do servidor: {"name","description","players","maxPlayers","tags":[],"version"}
    void applyLive(const std::string& json);
};

// allowEmpty: "[]" vale (lista pública sem ninguém online) em vez de dar erro.
std::vector<ServerInfo> parseServerList(const std::string& json, bool allowEmpty = false);
// Junta a lista fixa do launcher.config.json com a lista pública (master): a fixa vem primeiro e,
// se o mesmo host:porta estiver nas duas, vale a entrada fixa. No máximo maxPublic entradas públicas.
std::vector<ServerInfo> mergeServerLists(const std::vector<ServerInfo>& fixed, const std::vector<ServerInfo>& pub, size_t maxPublic = 500);
// Nomes do /players.json do servidor ([{"id","name","ping"}]).
std::vector<std::string> parsePlayerNames(const std::string& json);
bool parseHostPort(const std::string& text, std::string& host, int& port);

// Discord Rich Presence: crie um aplicativo em discord.com/developers e cole o Application ID aqui.
struct DiscordConfig {
    std::string applicationId; // vazio = sem presença no Discord
    std::string largeImage = "logo"; // chave da imagem em Rich Presence → Art Assets
    std::string downloadUrl;   // https (opcional): botão "Baixar o Leonida VI Online"
};

struct LauncherConfig {
    std::string name = "Leonida VI Online";
    std::string manifestUrl = "https://SEU-DOMINIO.com/leonida/manifest.json";
    std::string serverListUrl;
    std::vector<ServerInfo> servers;
    std::vector<std::string> launchArgs;
    GameConfig game;
    DiscordConfig discord;

    // Cria o arquivo com os padrões se não existir. error recebe a mensagem se o JSON for inválido.
    static LauncherConfig load(const fs::path& file, std::string* error = nullptr);
    static std::string defaultJson();
};
// Grava só game.path no arquivo, preservando o resto (ordem e campos extras).
bool saveConfigGamePath(const fs::path& file, const std::string& gamePath);

struct UserSettings {
    std::string installDir, player, gamePath, lastServer;
    std::vector<std::string> favorites, history; // chaves "host:porta"
    bool closeOnPlay = false;
    bool smoothStart = false; // v140: ignorado (a entrada sempre segura o launcher até o jogo e o cliente estarem de pé)
    bool showDiscord = true; // mostrar no Discord o que está jogando
    std::string language = "en"; // idioma do launcher e do jogo: en (padrão) | pt | fr (src/core/i18n.h)

    static fs::path file();
    static UserSettings load();
    void save() const;
    bool isFavorite(const std::string& key) const;
    void toggleFavorite(const std::string& key);
    void pushHistory(const std::string& key);
};

// ---------------------------------------------------------------- localizar e abrir o jogo

bool isGameDir(const fs::path& dir, const std::string& executable);
std::optional<fs::path> findGame(const GameConfig& cfg, const std::string& executable,
                                 const std::vector<std::string>& preferred);

std::string sanitizePlayer(const std::string& name); // vazio se inválido
// O que o launcher sabe da conta e passa ao cliente do jogo pelos placeholders de launchArgs:
//   {license}       licença deste PC (online/net/license.h) — é segredo: só vai no argumento, nunca em log
//   {password}      senha do servidor digitada agora (não é gravada em disco)
//   {character}     id do personagem escolhido na aba Personagens
//   {charactername} nome desse personagem
// Se um desses ficar vazio, o argumento some junto com a opção logo antes dele ("-password", "{password}").
//   {launcherdir}   pasta do 6M.exe (o instalador põe o VODKA do 6M em {launcherdir}\jogo)
struct LaunchExtras {
    std::string license, password, character, characterName, launcherDir;
};

std::vector<std::string> buildArgs(const std::vector<std::string>& tmpl, const std::string& host, int port,
                                   const std::string& player, const std::string& gamePath, const LaunchExtras& extras = {});
std::wstring quoteArg(const std::wstring& a);
// Abre o executável do cliente com os argumentos do modo online (sem shell).
// Devolve o processo aberto (fecha sozinho quando o último shared_ptr some).
std::shared_ptr<void> launchGame(const fs::path& installDir, const Manifest& m, const ServerInfo& server,
                                 const std::vector<std::string>& tmpl, const std::string& player, const fs::path& gamePath,
                                 const LaunchExtras& extras = {});

// Onde está o VODKA do 6M (pasta com vodka.exe e vodka-launcher.exe), na mesma ordem do find_vodka do
// sixm-play: {launcherDir}\jogo, %LOCALAPPDATA%\Programs\6M\jogo, %LOCALAPPDATA%\VODKA. Vazio = não achou.
bool isVodkaDir(const fs::path& d);
fs::path findVodkaDir(const fs::path& launcherDir, const fs::path& localAppData);
fs::path localAppDataDir();
extern const char* const kVodkaMissingMsg;

// ---------------------------------------------------------------- bootstrapper (6M-Setup) e primeira vez

// Build do cliente instalado: 12 primeiros hex do SHA-256 de <vodka>\mods\sixm-core.bin ("" se não existe).
// É o mesmo texto que o cliente manda no Hello ("1.0.0+<12 hex>") e que o servidor anuncia em "clientVersion".
std::string installedClientBuild(const fs::path& vodkaDir);
// O cliente instalado serve para este servidor? (servidor sem "clientVersion" aceita qualquer um)
bool clientVersionOk(const std::string& required, const std::string& installed);

// Pastas onde o VODKA guarda os saves da história (o jogo conta SARC* em 7952987A\saves ao abrir):
// %APPDATA%\app.skuza.vodka\data\7952987A\saves e a mesma coisa em %LOCALAPPDATA%.
std::vector<fs::path> storySaveDirs(const fs::path& appData, const fs::path& localAppData);
// Tem algum SARC* (pasta ou arquivo) até 4 níveis abaixo de dir?
bool hasStorySave(const fs::path& dir, int depth = 4);
// Algum save da história neste PC (nas pastas acima)? Nunca copia save de ninguém: só olha.
bool playerHasStorySave();

// Onde fica o 6M-Setup.exe instalado (%LOCALAPPDATA%\VODKA\6M-Setup.exe). Vazio se não existe.
fs::path installedBootstrapper();
// Abre o 6M-Setup.exe com estes argumentos (ele confere/atualiza tudo e reabre o launcher). false se não deu.
bool runBootstrapper(const std::vector<std::wstring>& args);

} // namespace lv
