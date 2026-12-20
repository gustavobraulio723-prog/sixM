// Interface do 6M: visual inspirado no FiveM, foto da cidade ao fundo e painéis translúcidos.
#include "ui.h"

#include "art.h"
#include "characters.h"
#include "f8console.h"
#include "core/launcher.h"
#include "core/net.h"
#include "core/i18n.h"
#include "../online/net/discord.h"
#include "../online/net/license.h"
#include "../online/voice/voice_audio.h"
#include "../online/voice/voice_settings.h"
#include "platform.h"

#include <cstdio>
#include <cctype>
#include <functional>
#include <fstream>
#include <nlohmann/json.hpp>
#include <imgui.h>
#include <imgui_internal.h>

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shellapi.h>
#include <mmsystem.h>

#include <algorithm>
#include <chrono>
#include <ctime>
#include <cmath>
#include <condition_variable>
#include <mutex>
#include <thread>

using namespace art;
using lv::tr;
using lv::trf;
namespace col = art::col;

namespace ui {
namespace {

constexpr const char* kVersion = "1.0.0";
constexpr float kHeader = 64, kStatus = 34, kPad = 28;

enum class St { Loading, Error, GameMissing, GameInvalid, NotInstalled, Update, Repair, Ready, Busy };
enum class Page { Home, Servers, Characters, Settings, Loading, Host };
enum class Sub { All, Favorites, Recent };

struct Row {
    lv::ServerInfo info;
    int online = -1; // -1 desconhecido, 0 offline, 1 online
    int ms = -1;
    std::vector<std::string> playerNames; // do /players.json
};

struct App {
    // configuração
    fs::path cfgPath;
    lv::LauncherConfig cfg;
    std::string cfgError;
    lv::UserSettings set;

    // estado compartilhado com as threads (protegido por m)
    std::mutex m;
    St st = St::Loading;
    std::string status = tr("Verificando…"), error, gameLine, verifiedPath;
    int gameOk = 0; // 0 desconhecido, 1 ok, 2 problema
    std::string gameChip = tr("Verificando GTA VI…");
    std::optional<lv::Manifest> manifest;
    std::optional<lv::GameCheck> gc;
    bool busy = false, launching = false;
    float prog = 0;
    std::string progLabel, progDetail, progSpeed;
    std::string progFile, progRate, progEta, progBytes; // separados para a tela HTML de progresso
    int progPhase = 0; // 1 conferindo jogo, 2 conferindo cliente, 3 baixando
    int launchStep = 0; // doPlay: 1 conferindo, 2 versão do servidor, 3 abrindo o jogo, 4 janela do jogo, 5 cliente de pé
    std::string launchErr; // erro da entrada, mostrado na mesma caixinha "Conectando" (HTML)
    bool webOn = false;    // a interface HTML está ativa (senão os erros vão para `error`, da interface ImGui)
    lv::ServerInfo launchTarget;
    int webSeq = 0;
    std::vector<Row> rows;
    bool askedFirstRun = false, wantFirstRun = false;
    std::string toast;
    double toastUntil = 0;
    std::unique_ptr<lvdiscord::Presence> presence;
    std::shared_ptr<void> gameProcess; // cliente aberto pelo launcher (a presença passa a ser dele)
    int64_t menuSince = 0;

    // threads
    std::atomic<bool> cancel{false}, jobRunning{false}, stopping{false};
    std::thread job, poller;
    std::mutex pollM;
    std::condition_variable pollCv;
    bool pollNow = false;

    // só a interface
    Page page = Page::Home;
    Sub sub = Sub::All;
    std::string selKey;
    char search[128]{}, direct[128]{}, player[64]{};
    bool hideOff = false, hideEmpty = false, focusPlayer = false;
    int sort = 0;
    std::vector<std::function<void()>> later;
    std::string autoConnect; // "host:porta" de --connect (o 6M-Setup reabre o launcher assim depois de atualizar)
    bool updatedForServer = false; // --updated: o 6M-Setup já atualizou; não manda atualizar de novo (sem laço)

    // tela de carregamento (depois de Conectar, até o cliente do jogo dizer que conectou)
    lv::ServerInfo loadTarget;
    double loadStart = 0, loadPoll = 0;
    int64_t loadSince = 0; // horário (segundos desde 1970) em que o jogo foi aberto
    int loadStage = 0;     // 0 abrindo o jogo, 1 carregando o mapa, 2 conectando, 3 conectado
    std::string loadServerText; // deferrals.update do servidor ("servidor diz:" no sixm-client.log)
    float loadShown = 0;

    // chat de voz (salvo em voice.json; o cliente relê na hora)
    lvvoice::Settings voice;
    std::string voicePath;
    std::unique_ptr<lvvoice::Audio> audio;
    std::vector<lvvoice::AudioDevice> inputs, outputs;
    bool devicesLoaded = false, micTest = false;
    std::string audioError;
    int binding = 0; // 1 falar, 2 alcance, 3 mutar: esperando a tecla
    double audioRetryAt = 0;  // não tenta reabrir o microfone a cada frame se ele falhou
    bool keyWasDown[256]{};

    // tela de carregamento do servidor (baixada em segundo plano; protegida por m)
    struct LoadArt {
        lv::LoadingScreen ls;
        std::string imgBytes;   // PNG/JPEG já validado, vira textura na thread da interface
        std::wstring musicPath; // arquivo no cache, tocado com MCI
        bool lsReady = false, imgReady = false, musicReady = false;
    };
    std::shared_ptr<LoadArt> loadArt;
    lv::LoadingScreen loadLs; // cópia usada no desenho
    void* loadTex = nullptr;
    int loadTexW = 0, loadTexH = 0;
    bool loadMusic = false;

    // personagens (JSON local por enquanto; ver characters.h)
    chars::Store chars;
    std::string license;                          // licença deste PC (segredo: nunca mostrar nem logar)
    std::map<std::string, std::string> passwords; // senha por servidor, só na memória
    lv::ServerInfo pwTarget;                      // servidor esperando a senha
    bool wantPassword = false, pwShow = false;
    char pwBuf[128]{};
    bool charEditing = false;
    chars::Character charDraft;
    char charName[49]{};
    std::string charConfirmDel; // id aguardando o segundo clique em "Apagar"
};

App* A = nullptr;
bool g_web = false; // interface HTML ativa (webui)
bool g_anim = false;
std::chrono::steady_clock::time_point g_lastWake;

double now() { return ImGui::GetTime(); }

void wakeUi() { plat::wake(); }
void wakeThrottled() {
    auto t = std::chrono::steady_clock::now();
    if (t - g_lastWake > std::chrono::milliseconds(60)) {
        g_lastWake = t;
        plat::wake();
    }
}

void showToast(const std::string& t) {
    A->toast = t;
    A->toastUntil = now() + 2.2;
}

// ================================================================== tarefas em segundo plano

const char* defaultStatus(St s) {
    switch (s) {
    case St::Loading: return tr("Verificando…");
    case St::Error: return tr("Não foi possível verificar o jogo.");
    case St::GameMissing: return tr("GTA VI não encontrado neste PC.");
    case St::GameInvalid: return tr("Arquivos do GTA VI ausentes ou alterados.");
    case St::NotInstalled: return tr("GTA VI OK · falta instalar o cliente online.");
    case St::Update: return tr("Atualização do cliente disponível.");
    case St::Repair: return tr("Arquivos do cliente faltando ou alterados.");
    case St::Ready: return tr("Tudo pronto. Escolha um servidor e jogue.");
    default: return tr("Trabalhando…");
    }
}

void setSt(St s) { A->st = s; A->status = defaultStatus(s); }

void setGamePathLocked(const fs::path& p) {
    std::string s = lv::pathStr(p);
    if (A->set.gamePath != s) {
        A->set.gamePath = s;
        A->set.save();
    }
    if (A->cfg.game.path != s) {
        A->cfg.game.path = s;
        lv::saveConfigGamePath(A->cfgPath, s);
    }
}

void doRefresh(bool forceDeep) {
    std::string manifestUrl, checkUrl, installDir;
    std::vector<std::string> preferred;
    lv::GameConfig gcfg;
    {
        std::lock_guard lk(A->m);
        setSt(St::Loading);
        A->error.clear();
        A->gameOk = 0;
        A->gameChip = tr("Verificando GTA VI…");
        A->gameLine.clear();
        manifestUrl = A->cfg.manifestUrl;
        checkUrl = A->cfg.game.checkUrl;
        gcfg = A->cfg.game;
        preferred = {A->set.gamePath};
        installDir = A->set.installDir;
    }
    wakeUi();

    lv::Manifest man;
    lv::GameCheck gc;
    try {
        if (lv::icontains(manifestUrl, "SEU-DOMINIO") || lv::icontains(checkUrl, "SEU-DOMINIO") || manifestUrl.empty() || checkUrl.empty())
            throw lv::Error(tr("Configure \"manifestUrl\" e \"game.checkUrl\" no launcher.config.json (ao lado do .exe) com as URLs reais do seu servidor de arquivos."));
        man = lv::parseManifest(lv::httpGetText(manifestUrl));
        gc = lv::parseGameCheck(lv::httpGetText(checkUrl));
    } catch (const std::exception& e) {
        std::lock_guard lk(A->m);
        setSt(St::Error);
        A->gameChip = tr("GTA VI não verificado");
        A->error = e.what();
        wakeUi();
        return;
    }
    {
        std::lock_guard lk(A->m);
        A->manifest = man;
        A->gc = gc;
    }

    // Auto-atualização do launcher (uma vez por execução): troca o 6M.exe e reabre.
    static bool triedSelfUpdate = false;
    if (!triedSelfUpdate) {
        triedSelfUpdate = true;
        try {
            if (lv::selfUpdate(man, kVersion, A->cancel)) {
                wchar_t self[32768];
                DWORD n = GetModuleFileNameW(nullptr, self, 32768);
                if (n > 0 && n < 32768) {
                    STARTUPINFOW si{sizeof si};
                    PROCESS_INFORMATION pi{};
                    std::wstring cmd = L"\"" + std::wstring(self) + L"\"";
                    if (CreateProcessW(self, cmd.data(), nullptr, nullptr, FALSE, 0, nullptr, nullptr, &si, &pi)) {
                        CloseHandle(pi.hThread);
                        CloseHandle(pi.hProcess);
                        ExitProcess(0);
                    }
                }
            }
        } catch (const std::exception& e) {
            std::lock_guard lk(A->m);
            A->status = std::string(tr("Atualização do launcher falhou: ")) + e.what();
        }
    }

    auto found = lv::findGame(gcfg, gc.executable, preferred);
    if (!found) {
        std::lock_guard lk(A->m);
        if (!A->askedFirstRun && A->set.gamePath.empty() && A->cfg.game.path.empty()) {
            A->askedFirstRun = true;
            A->wantFirstRun = true; // a interface mostra a "primeira configuração"
        }
        setSt(St::GameMissing);
        A->gameOk = 2;
        A->gameChip = tr("GTA VI não encontrado");
        A->gameLine = trf("Procurando {1} (Steam, Epic, Rockstar ou pasta escolhida)", {gc.executable});
        wakeUi();
        return;
    }

    bool deep;
    {
        std::lock_guard lk(A->m);
        setGamePathLocked(*found);
        deep = forceDeep || A->verifiedPath != lv::pathStr(*found);
        setSt(St::Busy);
        A->busy = true;
        A->prog = 0;
        A->progLabel = tr("Verificando GTA VI");
        A->progDetail.clear();
        A->progSpeed.clear();
        A->status = deep ? tr("Conferindo os arquivos do GTA VI…") : tr("Conferindo o GTA VI…");
    }
    wakeUi();

    lv::VerifyResult res;
    try {
        res = lv::verifyGame(*found, gc, deep, [](const lv::VerifyProgress& p) {
            std::lock_guard lk(A->m);
            A->prog = p.total ? (float)((double)p.done / p.total) : (float)p.index / std::max(p.count, 1);
            A->progDetail = std::to_string(p.index) + "/" + std::to_string(p.count) + " · " + p.file;
            A->progSpeed = p.total ? lv::formatBytes((double)p.done) + " / " + lv::formatBytes((double)p.total) : "";
            A->progPhase = 1;
            A->progFile = p.file;
            A->progBytes = A->progSpeed;
            A->progRate.clear();
            A->progEta.clear();
            wakeThrottled();
        }, &A->cancel);
    } catch (const lv::Cancelled&) {
        std::lock_guard lk(A->m);
        A->busy = false;
        setSt(St::GameInvalid);
        A->status = tr("Verificação cancelada.");
        A->gameOk = 0;
        A->gameChip = tr("GTA VI não verificado");
        wakeUi();
        return;
    } catch (const std::exception& e) {
        std::lock_guard lk(A->m);
        A->busy = false;
        setSt(St::Error);
        A->error = std::string(tr("Falha ao ler os arquivos do jogo: ")) + e.what();
        wakeUi();
        return;
    }

    std::lock_guard lk(A->m);
    A->busy = false;
    if (!res.ok()) {
        setSt(St::GameInvalid);
        A->gameOk = 2;
        A->gameChip = trf(res.problemCount() == 1 ? "GTA VI: {1} problema" : "GTA VI: {1} problemas", {std::to_string(res.problemCount())});
        A->gameLine = lv::pathStr(*found);
        auto pr = res.problems();
        std::string msg;
        for (size_t i = 0; i < pr.size() && i < 4; i++) msg += pr[i] + "\n";
        if (pr.size() > 4) msg += trf("… e mais {1}", {std::to_string(pr.size() - 4)}) + "\n";
        A->error = msg + tr("Repare o jogo na Steam/Epic/Rockstar (verificar integridade dos arquivos) e clique em Verificar.");
        A->verifiedPath.clear();
        wakeUi();
        return;
    }
    A->verifiedPath = lv::pathStr(*found);
    A->gameOk = 1;
    A->gameChip = tr("GTA VI verificado");
    A->gameLine = trf("{1}  ·  {2} arquivos conferidos", {lv::pathStr(*found), std::to_string(res.checked)});
    switch (lv::checkStatus(man, lv::u8path(installDir))) {
    case lv::InstallStatus::Ready: setSt(St::Ready); break;
    case lv::InstallStatus::Update: setSt(St::Update); break;
    case lv::InstallStatus::Repair: setSt(St::Repair); break;
    default: setSt(St::NotInstalled); break;
    }
    wakeUi();
}

void doInstall() {
    lv::Manifest man;
    fs::path dir;
    {
        std::lock_guard lk(A->m);
        if (!A->manifest) return;
        man = *A->manifest;
        dir = lv::u8path(A->set.installDir);
        setSt(St::Busy);
        A->busy = true;
        A->prog = 0;
        A->progLabel = tr("Preparando");
        A->progDetail = tr("Conferindo arquivos do cliente…");
        A->progSpeed.clear();
        A->status = tr("Instalando o cliente online…");
        A->error.clear();
    }
    wakeUi();
    std::string err;
    bool cancelled = false;
    try {
        lv::install(man, dir, [](const lv::Progress& p) {
            std::lock_guard lk(A->m);
            if (p.phase == lv::Progress::Verifying) {
                A->progLabel = tr("Conferindo cliente");
                A->prog = (float)p.index / std::max(p.count, 1);
                A->progDetail = std::to_string(p.index) + "/" + std::to_string(p.count) + " · " + p.file;
                A->progSpeed.clear();
                A->progPhase = 2;
                A->progFile = p.file;
                A->progBytes = trf("{1} de {2} arquivos", {std::to_string(p.index), std::to_string(p.count)});
                A->progRate.clear();
                A->progEta.clear();
            } else if (p.phase == lv::Progress::Downloading) {
                A->progLabel = tr("Baixando cliente");
                A->prog = p.total ? (float)((double)p.done / p.total) : 0.f;
                A->progDetail = trf("{1} / {2} · arquivo {3}/{4}", {lv::formatBytes((double)p.done), lv::formatBytes((double)p.total),
                                                                std::to_string(p.index), std::to_string(p.count)});
                int eta = p.speed > 0 ? (int)((p.total - p.done) / p.speed) : 0;
                A->progSpeed = lv::formatBytes(p.speed) + "/s" +
                               (eta > 0 ? " · " + std::to_string(eta / 60) + "m " + std::to_string(eta % 60) + "s" : "");
                A->progPhase = 3;
                A->progFile = p.file;
                A->progBytes = trf("{1} de {2}", {lv::formatBytes((double)p.done), lv::formatBytes((double)p.total)});
                A->progRate = p.speed > 0 ? lv::formatBytes(p.speed) + "/s" : "";
                A->progEta = eta <= 0 ? "" : eta < 60 ? trf("{1} segundos", {std::to_string(eta)}) : trf("{1} min {2} s", {std::to_string(eta / 60), std::to_string(eta % 60)});
            }
            wakeThrottled();
        }, A->cancel);
    } catch (const lv::Cancelled&) {
        cancelled = true;
    } catch (const std::exception& e) {
        err = e.what();
    }
    {
        std::lock_guard lk(A->m);
        A->busy = false;
    }
    A->cancel = false;
    doRefresh(false);
    std::lock_guard lk(A->m);
    if (cancelled && (A->st == St::NotInstalled || A->st == St::Update || A->st == St::Repair))
        A->status = tr("Pausado. O download continua de onde parou.");
    if (!err.empty()) A->error = err;
    wakeUi();
}

void startLoading(const lv::ServerInfo& target);

void doPlay(lv::ServerInfo target) {
    lv::Manifest man;
    lv::GameCheck gc;
    fs::path gamePath, dir;
    std::string player;
    std::vector<std::string> args;
    lv::LaunchExtras extras;
    {
        std::lock_guard lk(A->m);
        if (!A->manifest || !A->gc) { A->launching = false; return; }
        man = *A->manifest;
        gc = *A->gc;
        gamePath = lv::u8path(A->set.gamePath);
        dir = lv::u8path(A->set.installDir);
        player = A->set.player;
        args = A->cfg.launchArgs;
        extras.license = A->license;
        extras.launcherDir = lv::pathStr(lv::exeDir());
        if (auto it = A->passwords.find(target.key()); it != A->passwords.end()) extras.password = it->second;
        if (auto* c = A->chars.find(A->chars.selected)) extras.character = c->id, extras.characterName = c->name;
        // presença no Discord: o cliente do jogo mostra a sua (sixm.ini discord/discord_app); o sixm-play recusa argumentos que não conhece
    }
    std::shared_ptr<void> proc;
    std::string err;
    auto step = [](int n) { std::lock_guard lk(A->m); A->launchStep = n; wakeUi(); };
    try {
        step(1);
        auto quick = lv::verifyGame(gamePath, gc, false);
        if (!quick.ok())
            throw lv::Error(trf("O GTA VI mudou desde a última verificação ({1} arquivo(s)). Clique em Verificar em Configurações.",
                                {std::to_string(quick.problemCount())}));
        if (lv::checkStatus(man, dir) != lv::InstallStatus::Ready)
            throw lv::Error(tr("O cliente online precisa ser instalado/atualizado primeiro."));
        fs::path vodka = lv::findVodkaDir(lv::exeDir(), lv::localAppDataDir());
        if (vodka.empty()) throw lv::Error(tr(lv::kVodkaMissingMsg));
        // Versão (como o FiveM): o servidor diz no info.json qual cliente aceita. Diferente: o 6M-Setup
        // atualiza tudo e reabre o launcher já conectando neste servidor.
        step(2);
        if (auto q = lv::queryServer(target.host, target.port, 2500); !q.info.empty()) target.applyLive(q.info);
        std::string mine = lv::installedClientBuild(vodka);
        if (!lv::clientVersionOk(target.clientVersion, mine)) {
            bool updated;
            { std::lock_guard lk(A->m); updated = A->updatedForServer; }
            if (!updated && lv::runBootstrapper({L"--update", L"--connect", lv::widen(target.key())})) {
                std::lock_guard lk(A->m);
                A->launching = false;
                A->status = tr("Atualizando o multiSIX para a versão do servidor…");
                A->later.push_back([] { plat::close(); });
                wakeUi();
                return;
            }
            throw lv::Error(trf("Este servidor usa outra versão do multiSIX (servidor {1}, você {2}). Já atualizei e continua diferente: o servidor ainda não atualizou ou está em outro canal (beta).",
                                {target.clientVersion, mine.empty() ? std::string(tr("sem cliente")) : mine}));
        }
        // Sem save da história também entra: o servidor liga o sem_save (__lv:config) e o jogador cai direto no mundo.
        if (A->cancel) throw lv::Error(tr("Entrada cancelada."));
        step(3);
        proc = lv::launchGame(dir, man, target, args, player, gamePath, extras);
    } catch (const std::exception& e) {
        err = e.what();
    }
    // Entrada (pedido do dono, v140): o launcher fica com a caixinha "Conectando" até a janela do jogo existir e o
    // cliente do 6M estar de pé (a tela de carregamento dele já cobrindo o jogo); aí o jogo vem para a frente e o
    // launcher fecha. Erro (jogo não abriu, fechou, cliente não respondeu): aparece na mesma caixinha.
    auto fail = [&](const std::string& e) {
        A->launching = false;
        A->launchStep = 0;
        A->cancel = false;
        if (A->webOn) A->launchErr = e;
        else A->error = e;
    };
    if (!err.empty()) {
        std::lock_guard lk(A->m);
        fail(err);
        wakeUi();
        return;
    }
    {
        std::lock_guard lk(A->m);
        A->set.pushHistory(target.key());
        A->set.save();
        A->gameProcess = proc;
        A->status = tr("Abrindo o GTA VI…");
    }
    wakeUi();
    auto r = plat::gameHandoff(&A->cancel, [](int n) { std::lock_guard lk(A->m); A->launchStep = n; wakeUi(); });
    std::lock_guard lk(A->m);
    switch (r) {
    case plat::Handoff::Ready:
        A->launching = false;
        A->status = tr("Jogo aberto · ") + target.display();
        A->later.push_back([] { plat::hideNow(); plat::close(); });
        break;
    case plat::Handoff::Cancelled:
        A->launching = false;
        A->launchStep = 0;
        A->cancel = false;
        A->status = tr("O jogo continua abrindo; o launcher parou de esperar.");
        break;
    case plat::Handoff::GameClosed: fail(tr("O jogo fechou enquanto abria. Veja o registro em VODKA\\mods\\sixm-client.log.")); break;
    case plat::Handoff::NoWindow: fail(tr("O GTA VI não abriu em 3 minutos. Confira se o VODKA abre sozinho e tente de novo.")); break;
    case plat::Handoff::NoClient:
        fail(tr("O jogo abriu, mas o multiSIX não respondeu em 2 minutos. Feche o jogo e use Reparar em Configurações."));
        break;
    }
    wakeUi();
}

bool startJob(std::function<void()> fn) {
    if (A->jobRunning) return false;
    if (A->job.joinable()) A->job.join();
    A->cancel = false;
    A->jobRunning = true;
    A->job = std::thread([fn = std::move(fn)] {
        try { fn(); } catch (...) {}
        A->jobRunning = false;
        wakeUi();
    });
    return true;
}

void pollerLoop() {
    std::string listUrl;
    std::vector<lv::ServerInfo> fixed;
    {
        std::lock_guard lk(A->m);
        listUrl = A->cfg.serverListUrl;
        fixed = A->cfg.servers;
    }
    int64_t nextList = 0;
    // Lista pública (leonida-master /servers.json): soma com a lista fixa do launcher.config.json,
    // sem repetir host:porta. Se o master cair, fica a lista fixa + o que já veio antes.
    auto refreshList = [&] {
        if (listUrl.empty() || GetTickCount64() < (uint64_t)nextList) return;
        nextList = (int64_t)GetTickCount64() + 60000;
        std::vector<lv::ServerInfo> pub;
        try { pub = lv::parseServerList(lv::httpGetText(listUrl, 8000, 4u << 20), true); } catch (...) { return; }
        std::lock_guard lk(A->m);
        std::vector<Row> next;
        for (auto& si : lv::mergeServerLists(fixed, pub)) {
            Row row{si};
            for (auto& old : A->rows) // mantém o status já medido até a próxima rodada
                if (old.info.key() == si.key()) { row = old; break; }
            next.push_back(row);
        }
        A->rows = std::move(next);
    };
    while (!A->stopping) {
        refreshList();
        std::vector<lv::ServerInfo> infos;
        {
            std::lock_guard lk(A->m);
            for (auto& r : A->rows) infos.push_back(r.info);
        }
        std::vector<Row> res(infos.size());
        for (size_t start = 0; start < infos.size(); start += 16) {
            std::vector<std::thread> ts;
            for (size_t i = start; i < std::min(infos.size(), start + 16); i++)
                ts.emplace_back([&, i] {
                    res[i].info = infos[i];
                    if (infos[i].infoUrl.empty()) { // padrão: status direto do servidor (http://host:porta/info.json)
                        auto q = lv::queryServer(infos[i].host, infos[i].port, 2500);
                        res[i].online = q.ping.online ? 1 : 0;
                        res[i].ms = q.ping.ms;
                        if (!q.info.empty()) res[i].info.applyLive(q.info);
                        if (!q.players.empty()) res[i].playerNames = lv::parsePlayerNames(q.players);
                    } else {
                        auto p = lv::tcpPing(infos[i].host, infos[i].port, 2500);
                        res[i].online = p.online ? 1 : 0;
                        res[i].ms = p.ms;
                        if (p.online) {
                            try { res[i].info.applyLive(lv::httpGetText(infos[i].infoUrl, 4000, 1u << 20)); } catch (...) {}
                        }
                    }
                    if (res[i].online != 1) res[i].info.players = 0;
                });
            for (auto& t : ts) t.join();
        }
        {
            std::lock_guard lk(A->m);
            for (auto& r : A->rows)
                for (auto& n : res)
                    if (n.info.key() == r.info.key()) { r = n; break; }
        }
        wakeUi();
        std::unique_lock pl(A->pollM);
        A->pollCv.wait_for(pl, std::chrono::seconds(15), [] { return A->stopping.load() || A->pollNow; });
        A->pollNow = false;
    }
}

void pollNow() {
    {
        std::lock_guard pl(A->pollM);
        A->pollNow = true;
    }
    A->pollCv.notify_all();
}

// ================================================================== ações

struct Action {
    enum Kind { None, Refresh, Locate, Install, Play } kind = None;
    std::string label, hint;
    bool enabled = false;
};

const Row* findRow(const std::string& key) {
    for (auto& r : A->rows)
        if (r.info.key() == key) return &r;
    return nullptr;
}

const Row* homeTarget() {
    if (auto r = findRow(A->set.lastServer)) return r;
    if (auto r = findRow(A->selKey)) return r;
    const Row* best = nullptr;
    for (auto& r : A->rows)
        if (!best || (r.online == 1 && (best->online != 1 || r.info.players > best->info.players))) best = &r;
    return best;
}

Action actionFor(const Row* target, bool home) {
    Action a;
    switch (A->st) {
    case St::Loading: a.label = tr("Verificando…"); break;
    case St::Busy: a.label = A->progLabel; break;
    case St::Error: a = {Action::Refresh, tr("Tentar novamente"), tr("Não foi possível verificar o jogo."), true}; break;
    case St::GameMissing: a = {Action::Locate, tr("Localizar GTA VI"), tr("O GTA VI original precisa estar instalado."), true}; break;
    case St::GameInvalid: a = {Action::Refresh, tr("Verificar de novo"), tr("Arquivos do GTA VI ausentes ou alterados."), true}; break;
    case St::NotInstalled:
        a = {Action::Install, tr("Instalar cliente · ") + lv::formatBytes(A->manifest ? (double)A->manifest->totalBytes() : 0),
             tr("Falta instalar o cliente online."), true};
        break;
    case St::Update: a = {Action::Install, tr("Atualizar cliente"), tr("Há uma atualização do cliente online."), true}; break;
    case St::Repair: a = {Action::Install, tr("Reparar cliente"), tr("Arquivos do cliente faltando ou alterados."), true}; break;
    case St::Ready:
        if (A->launching) a.label = tr("Iniciando…");
        else if (!target) a.label = tr("Escolha um servidor");
        else a = {Action::Play, home ? tr("Jogar agora") : tr("Conectar"), "", true};
        break;
    }
    return a;
}

void locateGame() {
    std::string exe, init;
    {
        std::lock_guard lk(A->m);
        if (!A->gc) { startJob([] { doRefresh(false); }); return; }
        exe = A->gc->executable;
        init = A->set.gamePath;
    }
    auto p = plat::pickFolder(lv::widen(trf("Selecione a pasta do GTA VI (a que contém {1})", {exe})), lv::u8path(init));
    if (!p) return;
    {
        std::lock_guard lk(A->m);
        if (!lv::isGameDir(*p, exe)) {
            A->error = trf("Essa pasta não contém {1}. Escolha a pasta raiz do jogo instalado.", {exe});
            return;
        }
        setGamePathLocked(*p);
    }
    startJob([] { doRefresh(false); });
}

void chooseClientDir() {
    std::string init;
    {
        std::lock_guard lk(A->m);
        if (A->busy) return;
        init = A->set.installDir;
    }
    auto p = plat::pickFolder(lv::widen(tr("Escolha a pasta do cliente Leonida Online")), lv::u8path(init));
    if (!p) return;
    {
        std::lock_guard lk(A->m);
        A->set.installDir = lv::pathStr(*p);
        A->set.save();
    }
    startJob([] { doRefresh(false); });
}

fs::path charsFile() { return lv::appDataDir() / L"LeonidaVIOnline" / L"characters.json"; }
void charsLoad() {
    try {
        A->chars.fromJson(nlohmann::json::parse(lv::readFileText(charsFile()), nullptr, false));
    } catch (...) { /* arquivo ainda não existe */ }
    A->chars.account = A->set.player;
}
void charsSave() {
    A->chars.account = A->set.player;
    try { lv::writeFileText(charsFile(), A->chars.toJson().dump(2)); } catch (...) { /* sem permissão */ }
}

void play(const lv::ServerInfo& target) {
    A->error.clear();
    if (lv::sanitizePlayer(A->set.player).empty()) {
        A->page = Page::Settings;
        A->focusPlayer = true;
        A->error = tr("Defina seu nome de jogador (3 a 20 caracteres) antes de entrar.");
        return;
    }
    if (!A->chars.find(A->chars.selected)) {
        A->page = Page::Characters;
        A->charEditing = A->chars.list.empty();
        A->error = A->chars.list.empty() ? tr("Crie um personagem antes de entrar.") : tr("Escolha um personagem antes de entrar.");
        return;
    }
    if (target.requireLicense && A->license.empty()) {
        A->error = tr("Este servidor exige a licença do launcher, e não consegui criar o arquivo de licença (sem permissão de escrita?).");
        return;
    }
    if (target.needsPassword && !A->passwords.count(target.key())) { // pergunta a senha antes de abrir o jogo
        A->pwTarget = target;
        A->pwBuf[0] = 0;
        A->wantPassword = true;
        return;
    }
    if (A->st != St::Ready || A->launching) return;
    A->launching = true;
    A->launchStep = 0;
    A->launchErr.clear();
    A->launchTarget = target;
    A->status = tr("Iniciando o jogo…");
    if (!startJob([target] { doPlay(target); })) A->launching = false;
}

void run(const Action& a, const Row* target) {
    switch (a.kind) {
    case Action::Refresh: startJob([] { doRefresh(true); }); break;
    case Action::Locate: A->later.push_back(locateGame); break;
    case Action::Install: startJob(doInstall); break;
    case Action::Play: if (target) play(target->info); break;
    default: break;
    }
}

void connectDirect() {
    std::string host;
    int port = 0;
    if (!lv::parseHostPort(A->direct, host, port)) {
        A->error = tr("Endereço inválido. Use IP:porta, por exemplo 127.0.0.1:30120.");
        return;
    }
    lv::ServerInfo s;
    s.host = host;
    s.port = port;
    if (A->st != St::Ready) {
        A->error = tr("Conclua a verificação/instalação antes de conectar.");
        return;
    }
    if (auto r = findRow(s.key())) {
        play(r->info);
        return;
    }
    // servidor fora da lista: lê o info.json primeiro (nome, senha, licença, tela de carregamento)
    s.name = tr("Conexão direta");
    A->status = trf("Consultando {1}…", {s.key()});
    std::thread([s]() mutable { // não usa startJob: play() abre o seu próprio job logo depois
        auto q = lv::queryServer(s.host, s.port, 2500);
        if (!q.info.empty()) s.applyLive(q.info);
        {
            std::lock_guard lk(A->m);
            A->later.push_back([s] { std::lock_guard lk2(A->m); play(s); });
        }
        wakeUi();
    }).detach();
}

// ================================================================== widgets

// ---- visual 6M: foto de fundo, painéis escuros translúcidos, títulos em Barlow Condensed, uma cor de destaque
constexpr ImU32 kAccent = IM_COL32(217, 174, 90, 255);   // ouro (sistema Ouro)
constexpr ImU32 kInk = IM_COL32(23, 17, 10, 255);        // texto sobre o destaque
constexpr ImU32 kPanel = IM_COL32(12, 10, 8, 196);      // painel translúcido
constexpr ImU32 kPanelHov = IM_COL32(30, 26, 20, 214);
constexpr ImU32 kSoft = IM_COL32(222, 212, 194, 255);    // texto secundário
constexpr ImU32 kSofter = IM_COL32(185, 174, 155, 255);

void panel(ImDrawList* dl, ImVec2 a, ImVec2 b, float hover = 0.f) { dl->AddRectFilled(a, b, mix(kPanel, kPanelHov, hover), s(6)); }

std::string upper(std::string t) {
    for (auto& ch : t)
        if ((unsigned char)ch < 128) ch = (char)toupper((unsigned char)ch);
    return t;
}


float anim(ImGuiID id, float target, float speed = 14.f) {
    float* v = ImGui::GetStateStorage()->GetFloatRef(id, target);
    float dt = std::min(ImGui::GetIO().DeltaTime, 0.1f);
    *v += (target - *v) * std::min(1.f, dt * speed);
    if (fabsf(target - *v) > 0.004f) g_anim = true;
    else *v = target;
    return *v;
}

bool hit(const char* id, ImVec2 a, ImVec2 b, bool* hovered = nullptr, bool enabled = true) {
    ImGui::SetCursorScreenPos(a);
    bool pressed = ImGui::InvisibleButton(id, ImVec2(std::max(b.x - a.x, 1.f), std::max(b.y - a.y, 1.f)));
    bool h = enabled && ImGui::IsItemHovered();
    if (h) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    if (hovered) *hovered = h;
    return pressed && enabled;
}

enum class Btn { Primary, Secondary, Ghost };
using IconFn = void (*)(ImDrawList*, ImVec2, float, ImU32);

bool button(ImDrawList* dl, const char* id, const char* label, ImVec2 a, ImVec2 size, Btn kind, bool enabled = true,
            IconFn icon = nullptr, ImFont* font = nullptr, float progress = -1.f) {
    ImVec2 b(a.x + size.x, a.y + size.y);
    ImGui::PushID(id);
    bool hov = false;
    bool pressed = hit("##b", a, b, &hov, enabled);
    bool held = enabled && ImGui::IsItemActive();
    float h = anim(ImGui::GetID("hv"), hov ? 1.f : 0.f);
    float r = s(4);
    font = font ? font : (kind == Btn::Primary ? F.condMd : F.semiSmall);
    ImU32 tc = col::text;
    if (kind == Btn::Primary) {
        ImU32 bg = enabled ? mix(kAccent, IM_COL32_WHITE, 0.14f * h) : alpha(kAccent, 0.4f);
        if (held) bg = mix(bg, IM_COL32_BLACK, 0.12f);
        dl->AddRectFilled(a, b, bg, r);
        if (progress >= 0) {
            dl->AddRectFilled(a, b, IM_COL32(12, 10, 8, 150), r);
            float px = a.x + (b.x - a.x) * std::clamp(progress, 0.f, 1.f);
            if (px > a.x + 2) dl->AddRectFilled(a, ImVec2(px, b.y), kAccent, r,
                                                px >= b.x - r ? ImDrawFlags_RoundCornersAll : ImDrawFlags_RoundCornersLeft);
        }
        tc = progress >= 0 ? IM_COL32_WHITE : enabled ? kInk : alpha(kInk, 0.7f);
    } else if (kind == Btn::Secondary) {
        dl->AddRectFilled(a, b, IM_COL32(255, 255, 255, (int)(24 + 22 * h)), r);
        if (held) dl->AddRectFilled(a, b, IM_COL32(0, 0, 0, 40), r);
        if (!enabled) tc = col::dim;
    } else {
        if (h > 0) dl->AddRectFilled(a, b, IM_COL32(255, 255, 255, (int)(24 * h)), r);
        tc = enabled ? mix(kSofter, col::text, h) : col::dim;
    }
    std::string up;
    if (kind == Btn::Primary) { up = upper(label); label = up.c_str(); }
    ImVec2 ts = textSize(font, label);
    float iconW = icon ? s(16) + s(9) : 0;
    float x = a.x + (size.x - ts.x - iconW) * 0.5f;
    if (icon) icon(dl, ImVec2(x + s(8), a.y + size.y * 0.5f), s(16), tc);
    text(dl, font, ImVec2(x + iconW, a.y + (size.y - ts.y) * 0.5f), tc, label);
    ImGui::PopID();
    return pressed;
}

void playIcon(ImDrawList* dl, ImVec2 c, float z, ImU32 col) { iconPlay(dl, c, z * 0.85f, col); }
void starIcon(ImDrawList* dl, ImVec2 c, float z, ImU32 col) { iconStar(dl, c, z, col, false); }
void starIconOn(ImDrawList* dl, ImVec2 c, float z, ImU32) { iconStar(dl, c, z, col::yellow, true); }

bool pill(ImDrawList* dl, const char* id, const char* label, int count, ImVec2 a, bool active) {
    ImFont* f = F.semiSmall;
    std::string cnt = count >= 0 ? std::to_string(count) : "";
    float w = textSize(f, label).x + s(28) + (count >= 0 ? textSize(F.tiny, cnt.c_str()).x + s(16) : 0);
    ImVec2 b(a.x + w, a.y + s(34));
    ImGui::PushID(id);
    bool hov;
    bool pressed = hit("##p", a, b, &hov);
    float h = anim(ImGui::GetID("hv"), hov ? 1.f : 0.f), on = anim(ImGui::GetID("on"), active ? 1.f : 0.f);
    ImGui::PopID();
    dl->AddRectFilled(a, b, mix(mix(kPanel, kPanelHov, h), kAccent, on), s(4));
    float y = a.y + (s(34) - textSize(f, label).y) * 0.5f;
    text(dl, f, ImVec2(a.x + s(14), y), mix(mix(kSofter, col::text, h), kInk, on), label);
    if (count >= 0) {
        float cx = a.x + s(14) + textSize(f, label).x + s(8);
        ImVec2 cs = textSize(F.tiny, cnt.c_str());
        dl->AddRectFilled(ImVec2(cx, a.y + s(9)), ImVec2(cx + cs.x + s(10), a.y + s(25)), mix(IM_COL32(255, 255, 255, 30), IM_COL32(23, 11, 31, 60), on), s(3));
        text(dl, F.tiny, ImVec2(cx + s(5), a.y + s(17) - cs.y * 0.5f), mix(col::text, kInk, on), cnt.c_str());
    }
    return pressed;
}

bool toggle(ImDrawList* dl, const char* id, const char* label, bool* v, ImVec2 a) {
    float tw = textSize(F.sm, label).x;
    ImVec2 b(a.x + s(40) + s(10) + tw, a.y + s(24));
    ImGui::PushID(id);
    bool hov;
    bool pressed = hit("##t", a, b, &hov);
    if (pressed) *v = !*v;
    float on = anim(ImGui::GetID("on"), *v ? 1.f : 0.f, 18.f);
    ImGui::PopID();
    ImVec2 ta(a.x, a.y + s(3)), tb(a.x + s(38), a.y + s(21));
    dl->AddRectFilled(ta, tb, mix(IM_COL32(255, 255, 255, 40), kAccent, on), s(9));
    dl->AddCircleFilled(ImVec2(ta.x + s(9) + on * s(20), a.y + s(12)), s(6.5f), mix(col::muted, IM_COL32_WHITE, on));
    text(dl, F.sm, ImVec2(a.x + s(48), a.y + (s(24) - textSize(F.sm, label).y) * 0.5f), hov ? col::text : kSoft, label);
    return pressed;
}

void inputStyle(bool push) {
    if (push) {
        ImGui::PushStyleColor(ImGuiCol_FrameBg, ImGui::ColorConvertU32ToFloat4(IM_COL32(7, 6, 5, 150)));
        ImGui::PushStyleColor(ImGuiCol_FrameBgHovered, ImGui::ColorConvertU32ToFloat4(IM_COL32(26, 22, 17, 170)));
        ImGui::PushStyleColor(ImGuiCol_FrameBgActive, ImGui::ColorConvertU32ToFloat4(IM_COL32(26, 22, 17, 190)));
        ImGui::PushStyleColor(ImGuiCol_Border, ImGui::ColorConvertU32ToFloat4(IM_COL32(255, 255, 255, 56)));
        ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(s(12), s(10)));
        ImGui::PushStyleVar(ImGuiStyleVar_FrameRounding, s(4));
        ImGui::PushStyleVar(ImGuiStyleVar_FrameBorderSize, s(1));
    } else {
        ImGui::PopStyleVar(3);
        ImGui::PopStyleColor(4);
    }
}

bool input(const char* id, const char* hint, char* buf, size_t n, ImVec2 a, float w, float leftPad = 0) {
    ImGui::SetCursorScreenPos(a);
    inputStyle(true);
    if (leftPad > 0) ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(s(12) + leftPad, s(10)));
    ImGui::SetNextItemWidth(w);
    bool enter = ImGui::InputTextWithHint(id, hint, buf, n, ImGuiInputTextFlags_EnterReturnsTrue);
    if (ImGui::IsItemActive()) {
        ImGui::GetWindowDrawList()->AddRect(ImGui::GetItemRectMin(), ImGui::GetItemRectMax(), kAccent, s(4), 0, s(1.5f));
        g_anim = true; // cursor piscando
    }
    if (leftPad > 0) ImGui::PopStyleVar();
    inputStyle(false);
    return enter;
}

void chip(ImDrawList* dl, ImVec2 a, const char* t, ImU32 fg, ImU32 bgc) {
    ImVec2 ts = textSize(F.tiny, t);
    dl->AddRectFilled(a, ImVec2(a.x + ts.x + s(14), a.y + s(20)), bgc, s(3));
    text(dl, F.tiny, ImVec2(a.x + s(7), a.y + (s(20) - ts.y) * 0.5f), fg, t);
}

int pingLevel(const Row& r) {
    if (r.online != 1) return 0;
    return r.ms < 60 ? 4 : r.ms < 100 ? 3 : r.ms < 160 ? 2 : 1;
}
ImU32 pingColor(const Row& r) {
    if (r.online == 0) return col::bad;
    if (r.online < 0) return col::dim;
    return r.ms < 60 ? col::cyan : r.ms < 120 ? col::yellow : col::orange;
}
std::string pingText(const Row& r) {
    if (r.online < 0) return "…";
    if (r.online == 0) return "offline";
    return std::to_string(r.ms) + " ms";
}
std::string playersText(const Row& r) {
    if (r.info.maxPlayers > 0) return std::to_string(r.info.players) + "/" + std::to_string(r.info.maxPlayers);
    return r.online == 1 ? std::to_string(r.info.players) : "—";
}

// ================================================================== cabeçalho e barra de status

// Botão chapado na cor de destaque (o principal de cada tela).
bool flatButton(ImDrawList* dl, const char* id, const char* label, ImVec2 a, ImVec2 size, bool enabled = true) {
    ImVec2 b(a.x + size.x, a.y + size.y);
    ImGui::PushID(id);
    bool hov = false;
    bool pressed = hit("##f", a, b, &hov, enabled);
    bool held = enabled && ImGui::IsItemActive();
    float h = anim(ImGui::GetID("hv"), hov ? 1.f : 0.f);
    ImGui::PopID();
    ImU32 bg = enabled ? mix(kAccent, IM_COL32_WHITE, 0.14f * h) : alpha(kAccent, 0.35f);
    if (held) bg = mix(bg, IM_COL32_BLACK, 0.12f);
    dl->AddRectFilled(a, b, bg, s(4));
    std::string t = upper(label);
    textCentered(dl, F.condMd, a, b, enabled ? kInk : alpha(kInk, 0.7f), t.c_str());
    return pressed;
}

float logoH() { return F.condLg->FontSize * 1.45f; }
float logoWidth() { float w = art::logoImageWidth(logoH()); return w > 0 ? w : textSize(F.condLg, "6M").x; }

void drawLogo(ImDrawList* dl, ImVec2 p) {
    // o logotipo é mais alto que o texto: centraliza na mesma linha
    if (art::drawLogoImage(dl, ImVec2(p.x, p.y + (F.condLg->FontSize - logoH()) * 0.5f), logoH())) return;
    text(dl, F.condLg, p, IM_COL32_WHITE, "6");
    text(dl, F.condLg, ImVec2(p.x + textSize(F.condLg, "6").x, p.y), kAccent, "M");
}

void header(ImDrawList* dl, ImVec2 W) {
    float H = s(kHeader);
    dl->AddRectFilled(ImVec2(0, 0), ImVec2(W.x, H), IM_COL32(12, 10, 8, 190));
    float lx = s(28);
    drawLogo(dl, ImVec2(lx, (H - F.condLg->FontSize) * 0.5f));

    // abas
    struct Nav { Page p; const char* label; };
    const Nav navs[] = {{Page::Home, tr("JOGAR")}, {Page::Servers, tr("SERVIDORES")}, {Page::Characters, tr("PERSONAGENS")}, {Page::Settings, tr("CONFIGURAÇÕES")}};
    float x = lx + logoWidth() + s(34);
    for (auto& n : navs) {
        float w = textSize(F.cond, n.label).x + s(28);
        ImVec2 a(x, 0), b(x + w, H);
        ImGui::PushID(n.label);
        bool hov;
        if (hit("nav", a, b, &hov)) A->page = n.p;
        plat::addNoDrag(a.x, a.y, b.x, b.y);
        float sel = anim(ImGui::GetID("sel"), A->page == n.p ? 1.f : 0.f), hv = anim(ImGui::GetID("hv"), hov ? 1.f : 0.f);
        ImGui::PopID();
        ImU32 c = mix(kSofter, IM_COL32_WHITE, std::max(sel, hv));
        textSpaced(dl, F.cond, ImVec2(x + s(14), (H - F.cond->FontSize) * 0.5f), c, n.label, s(1));
        if (sel > 0.01f) {
            float cw = (w - s(28)) * sel;
            dl->AddRectFilled(ImVec2(x + s(14), H - s(14)), ImVec2(x + s(14) + cw, H - s(12)), kAccent);
        }
        x += w;
    }

    // botões da janela
    float bw = s(46), bh = s(34);
    float wx = W.x - bw * 3;
    struct WB { const char* id; int k; } wbs[] = {{"min", 0}, {"max", 1}, {"close", 2}};
    for (auto& wb : wbs) {
        ImVec2 a(wx, 0), b(wx + bw, bh);
        ImGui::PushID(wb.id);
        bool hov;
        bool pressed = hit("wb", a, b, &hov);
        float hv = anim(ImGui::GetID("hv"), hov ? 1.f : 0.f, 20.f);
        ImGui::PopID();
        plat::addNoDrag(a.x, a.y, b.x, b.y);
        if (hv > 0) dl->AddRectFilled(a, b, wb.k == 2 ? alpha(IM_COL32(232, 17, 35, 255), hv) : alpha(col::hover, hv));
        ImVec2 c((a.x + b.x) * 0.5f, (a.y + b.y) * 0.5f);
        ImU32 ic = mix(col::muted, IM_COL32_WHITE, hv);
        if (wb.k == 0) iconMin(dl, c, s(14), ic);
        if (wb.k == 1) iconMax(dl, c, s(14), ic, plat::isMaximized());
        if (wb.k == 2) iconClose(dl, c, s(14), ic);
        if (pressed) A->later.push_back(wb.k == 0 ? plat::minimize : wb.k == 1 ? plat::toggleMaximize : plat::close);
        wx += bw;
    }

    // chips: jogador e status do GTA VI
    float cy = H * 0.5f, cx = W.x - bw * 3 - s(16);
    {
        const char* t = A->gameChip.c_str();
        float w = textSize(F.semiSmall, t).x + s(38);
        ImVec2 a(cx - w, cy - s(16)), b(cx, cy + s(16));
        bool hov;
        if (hit("gamechip", a, b, &hov)) A->page = Page::Settings;
        plat::addNoDrag(a.x, a.y, b.x, b.y);
        ImU32 dot = A->gameOk == 1 ? col::cyan : A->gameOk == 2 ? col::bad : col::dim;
        dl->AddRectFilled(a, b, hov ? kPanelHov : IM_COL32(255, 255, 255, 22), s(4));
        if (A->gameOk == 1) iconShield(dl, ImVec2(a.x + s(18), cy), s(16), dot);
        else { dl->AddCircleFilled(ImVec2(a.x + s(18), cy), s(7), alpha(dot, 0.25f)); dl->AddCircleFilled(ImVec2(a.x + s(18), cy), s(4), dot); }
        text(dl, F.semiSmall, ImVec2(a.x + s(30), cy - textSize(F.semiSmall, t).y * 0.5f), col::text, t);
        cx = a.x - s(10);
    }
    {
        std::string name = A->set.player.empty() ? tr("Definir nome") : A->set.player;
        name = ellipsize(F.semiSmall, name, s(140));
        float w = textSize(F.semiSmall, name.c_str()).x + s(52);
        ImVec2 a(cx - w, cy - s(16)), b(cx, cy + s(16));
        bool hov;
        if (hit("playerchip", a, b, &hov)) { A->page = Page::Settings; A->focusPlayer = A->set.player.empty(); }
        plat::addNoDrag(a.x, a.y, b.x, b.y);
        dl->AddRectFilled(a, b, hov ? kPanelHov : IM_COL32(255, 255, 255, 22), s(4));
        ImVec2 av(a.x + s(17), cy);
        ImU32 acc = accentFor(A->set.player.empty() ? "?" : A->set.player);
        dl->AddCircleFilled(av, s(12), acc);
        dl->AddCircleFilled(av, s(12), IM_COL32(0, 0, 0, 40));
        std::string ini = "?";
        if (!A->set.player.empty()) {
            unsigned int ch = 0;
            int len = ImTextCharFromUtf8(&ch, A->set.player.c_str(), nullptr);
            ini = A->set.player.substr(0, len);
            if (len == 1) ini[0] = (char)toupper((unsigned char)ini[0]);
        }
        textCentered(dl, F.semiSmall, ImVec2(av.x - s(12), av.y - s(12)), ImVec2(av.x + s(12), av.y + s(12)), IM_COL32_WHITE, ini.c_str());
        text(dl, F.semiSmall, ImVec2(a.x + s(38), cy - textSize(F.semiSmall, name.c_str()).y * 0.5f),
             A->set.player.empty() ? col::muted : col::text, name.c_str());
    }
}

void statusBar(ImDrawList* dl, ImVec2 W) {
    float H = s(kStatus), y0 = W.y - H;
    dl->AddRectFilled(ImVec2(0, y0), W, IM_COL32(12, 10, 8, 190));
    float cy = y0 + H * 0.5f;
    std::string right = trf("Cliente {1}   ·   Launcher {2}", {A->manifest ? "v" + A->manifest->version : "—", kVersion});
    float rw = textSize(F.sm, right.c_str()).x;
    text(dl, F.sm, ImVec2(W.x - s(20) - rw, cy - textSize(F.sm, right.c_str()).y * 0.5f), col::dim, right.c_str());

    if (A->busy) {
        // spinner
        float t = (float)now() * 6.f;
        dl->PathArcTo(ImVec2(s(22), cy), s(6), t, t + 4.2f, 16);
        dl->PathStroke(col::cyan, 0, s(2));
        g_anim = true;
        std::string lab = A->progLabel + " · " + std::to_string((int)(A->prog * 100)) + "%";
        text(dl, F.semiSmall, ImVec2(s(38), cy - textSize(F.semiSmall, lab.c_str()).y * 0.5f), col::text, lab.c_str());
        float bx = s(38) + textSize(F.semiSmall, lab.c_str()).x + s(14);
        float bw = std::max(s(120), W.x * 0.28f);
        ImVec2 ba(bx, cy - s(3)), bb(bx + bw, cy + s(3));
        dl->AddRectFilled(ba, bb, col::panel2, s(3));
        float fx = bx + bw * std::clamp(A->prog, 0.f, 1.f);
        if (fx > bx + 2) dl->AddRectFilled(ba, ImVec2(fx, bb.y), kAccent, s(3));
        float dx = bb.x + s(14);
        std::string det = A->progSpeed.empty() ? A->progDetail : A->progSpeed + "   " + A->progDetail;
        det = ellipsize(F.sm, det, W.x - s(20) - rw - s(60) - dx);
        text(dl, F.sm, ImVec2(dx, cy - textSize(F.sm, det.c_str()).y * 0.5f), col::muted, det.c_str());
        // cancelar
        ImVec2 ca(W.x - s(20) - rw - s(44), y0 + s(5)), cb(ca.x + s(24), y0 + H - s(5));
        bool hov;
        if (hit("cancel", ca, cb, &hov)) A->cancel = true;
        if (hov) dl->AddRectFilled(ca, cb, col::hover, s(6));
        iconClose(dl, ImVec2((ca.x + cb.x) * 0.5f, cy), s(14), hov ? col::text : col::muted);
        return;
    }
    ImU32 dot = A->st == St::Ready ? col::cyan : (A->st == St::Error || A->st == St::GameMissing || A->st == St::GameInvalid) ? col::bad
                : A->st == St::Loading ? col::dim : col::yellow;
    dl->AddCircleFilled(ImVec2(s(22), cy), s(4), dot);
    std::string st = ellipsize(F.sm, A->status, W.x - s(60) - rw - s(40));
    text(dl, F.sm, ImVec2(s(36), cy - textSize(F.sm, st.c_str()).y * 0.5f), col::muted, st.c_str());
}

float errorBanner(ImDrawList* dl, ImVec2 a, float right) {
    float w = right - a.x, tw = w - s(44) - s(48);
    ImVec2 ts = textSize(F.body, A->error.c_str(), tw);
    float h = std::max(s(46), ts.y + s(26));
    ImVec2 b(right, a.y + h);
    dl->AddRectFilled(a, b, IM_COL32(64, 24, 16, 225), s(6));
    iconWarn(dl, ImVec2(a.x + s(24), a.y + h * 0.5f), s(18), col::bad);
    text(dl, F.body, ImVec2(a.x + s(44), a.y + (h - ts.y) * 0.5f), col::text, A->error.c_str(), tw);
    ImVec2 ca(right - s(38), a.y + h * 0.5f - s(13)), cb(right - s(12), a.y + h * 0.5f + s(13));
    bool hov;
    if (hit("errclose", ca, cb, &hov)) A->error.clear();
    if (hov) dl->AddRectFilled(ca, cb, alpha(col::bad, 0.2f), s(6));
    iconClose(dl, ImVec2((ca.x + cb.x) * 0.5f, (ca.y + cb.y) * 0.5f), s(14), col::text);
    return h;
}

// ================================================================== listas

std::vector<Row> visibleRows() {
    std::vector<Row> out;
    if (A->sub == Sub::Recent) {
        for (auto& k : A->set.history) {
            if (auto found = findRow(k)) out.push_back(*found);
            else {
                Row r;
                std::string h;
                int p;
                if (!lv::parseHostPort(k, h, p)) continue;
                r.info.host = h;
                r.info.port = p;
                r.info.name = tr("Conexão direta · ") + k;
                out.push_back(r);
            }
        }
    } else {
        for (auto& r : A->rows)
            if (A->sub != Sub::Favorites || A->set.isFavorite(r.info.key())) out.push_back(r);
    }
    std::string q = A->search;
    out.erase(std::remove_if(out.begin(), out.end(), [&](const Row& r) {
        if (A->hideOff && r.online == 0) return true;
        if (A->hideEmpty && r.info.players <= 0) return true;
        if (q.empty()) return false;
        if (lv::icontains(r.info.display(), q) || lv::icontains(r.info.key(), q)) return false;
        for (auto& t : r.info.tags)
            if (lv::icontains(t, q)) return false;
        return true;
    }), out.end());
    if (A->sub != Sub::Recent) {
        std::stable_sort(out.begin(), out.end(), [](const Row& a, const Row& b) {
            bool fa = A->set.isFavorite(a.info.key()), fb = A->set.isFavorite(b.info.key());
            if (fa != fb) return fa;
            if (A->sort == 1) {
                int pa = a.online == 1 ? a.ms : 1 << 30, pb = b.online == 1 ? b.ms : 1 << 30;
                return pa < pb;
            }
            if (A->sort == 2) return lv::toLower(a.info.display()) < lv::toLower(b.info.display());
            if (a.info.players != b.info.players) return a.info.players > b.info.players;
            return a.online > b.online;
        });
    }
    return out;
}

// ================================================================== páginas

unsigned seedOf(const std::string& s) {
    unsigned h = 2166136261u;
    for (unsigned char c : s) h = (h ^ c) * 16777619u;
    return h;
}

void actionButton(ImDrawList* dl, const char* id, ImVec2 a, ImVec2 size, const Row* target, bool home, ImFont* font) {
    Action act = actionFor(target, home);
    float progress = A->busy ? A->prog : -1.f;
    std::string label = act.label;
    if (A->busy) label += " · " + std::to_string((int)(A->prog * 100)) + "%";
    IconFn ic = act.kind == Action::Play ? playIcon : act.kind == Action::Install ? iconDownload
              : act.kind == Action::Locate ? iconFolder : act.kind == Action::Refresh ? iconRefresh : nullptr;
    if (button(dl, id, label.c_str(), a, size, Btn::Primary, act.enabled, ic, font, progress)) run(act, target);
}

// Ícone de "jogar": triângulo cheio.
void triangle(ImDrawList* dl, ImVec2 c, float h, ImU32 color) {
    dl->AddTriangleFilled(ImVec2(c.x - h * 0.42f, c.y - h * 0.5f), ImVec2(c.x - h * 0.42f, c.y + h * 0.5f), ImVec2(c.x + h * 0.48f, c.y), color);
}

// Bloco clicável com título em caixa alta e um texto curto.
bool tile(ImDrawList* dl, const char* id, ImVec2 a, ImVec2 b, const char* title, const char* body, ImFont* tf, bool play = false) {
    bool hov;
    ImGui::PushID(id);
    bool pressed = hit("t", a, b, &hov);
    float h = anim(ImGui::GetID("h"), hov ? 1.f : 0.f);
    ImGui::PopID();
    panel(dl, a, b, h);
    float x = a.x + s(22), y = a.y + s(18);
    if (play) {
        triangle(dl, ImVec2(x + s(7), y + tf->FontSize * 0.5f), s(15), IM_COL32_WHITE);
        x += s(24);
    }
    textSpaced(dl, tf, ImVec2(x, y), IM_COL32_WHITE, upper(title).c_str(), s(1));
    float wrap = b.x - a.x - s(44);
    ImVec2 ts = textSize(F.body, body, wrap);
    float by = play ? b.y - s(18) - ts.y : y + tf->FontSize + s(8);
    text(dl, F.body, ImVec2(a.x + s(22), by), kSoft, body, wrap);
    return pressed;
}

void pageHome(ImVec2 a, ImVec2 b) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    float gap = s(12);
    float W = b.x - a.x, H = b.y - a.y;
    float asideW = std::clamp(W * 0.24f, s(250), s(340));
    float leftW = W - asideW - gap;
    float sideW = std::clamp(leftW * 0.21f, s(160), s(210));
    float r1 = s(186), r2 = s(112), r4 = s(118);
    float r3 = std::max(s(110), H - r1 - r2 - r4 - gap * 3);
    if (r1 + r2 + r3 + r4 + gap * 3 > H) { r1 = s(170); r4 = s(100); }
    float x0 = a.x, xs = a.x + leftW - sideW, y = a.y;

    // ---- JOGAR: último servidor (ou o melhor da lista) + Conectar
    const Row* target = homeTarget();
    ImVec2 pa(x0, y), pb(xs - gap, y + r1);
    panel(dl, pa, pb);
    dl->AddRect(pa, pb, kAccent, s(6), 0, s(1.5f));
    triangle(dl, ImVec2(pa.x + s(34), pa.y + s(22) + F.condXl->FontSize * 0.5f), s(26), kAccent);
    textSpaced(dl, F.condXl, ImVec2(pa.x + s(56), pa.y + s(20)), IM_COL32_WHITE, tr("JOGAR"), s(1));
    std::string hello = A->set.player.empty() ? std::string(tr("Defina seu nome em Configurações para entrar.")) : trf("Bem-vindo de volta, {1}.", {A->set.player});
    text(dl, F.body, ImVec2(pa.x + s(26), pa.y + s(22) + F.condXl->FontSize + s(6)), kSoft, hello.c_str());
    {
        float by = pb.y - s(22) - s(48);
        Action act = actionFor(target, false);
        float bw = std::max(s(150), textSize(F.condMd, upper(act.label).c_str()).x + s(48));
        ImVec2 ba(pb.x - s(22) - bw, by);
        if (flatButton(dl, "connect", act.label.empty() ? tr("Conectar") : act.label.c_str(), ba, ImVec2(bw, s(48)), act.enabled)) run(act, target);
        if (target) {
            serverTile(dl, ImVec2(pa.x + s(26), by + s(2)), ImVec2(pa.x + s(26) + s(64), by + s(46)), target->info.display(), s(4), F.tile);
            float tx = pa.x + s(26) + s(64) + s(14), tw = ba.x - s(16) - tx;
            text(dl, F.semi, ImVec2(tx, by + s(4)), IM_COL32_WHITE, ellipsize(F.semi, target->info.display(), tw).c_str());
            std::string sub = (A->set.lastServer == target->info.key() ? tr("Último servidor · ") : "") + target->info.key();
            text(dl, F.sm, ImVec2(tx, by + s(26)), kSofter, ellipsize(F.sm, sub, tw).c_str());
        } else {
            text(dl, F.body, ImVec2(pa.x + s(26), by + s(14)), kSofter, tr("Nenhum servidor na lista ainda."));
        }
        if (!act.hint.empty())
            text(dl, F.sm, ImVec2(pa.x + s(26), by - s(24)), kSofter, ellipsize(F.sm, act.hint, pb.x - pa.x - s(52)).c_str());
    }

    // ---- atalhos ao lado: Favoritos, Histórico, Por IP
    {
        struct Side { const char* label; IconFn icon; Sub sub; };
        const Side sides[] = {{tr("FAVORITOS"), nullptr, Sub::Favorites}, {tr("HISTÓRICO"), nullptr, Sub::Recent}, {tr("POR IP"), nullptr, Sub::All}};
        float sh = (r1 + gap + r2 - gap * 2) / 3;
        for (int i = 0; i < 3; i++) {
            ImVec2 sa(xs, y + i * (sh + gap)), sb(xs + sideW, sa.y + sh);
            bool hov;
            ImGui::PushID(i);
            bool pressed = hit("side", sa, sb, &hov);
            float h = anim(ImGui::GetID("h"), hov ? 1.f : 0.f);
            ImGui::PopID();
            panel(dl, sa, sb, h);
            ImVec2 ic(sa.x + s(28), (sa.y + sb.y) * 0.5f);
            if (i == 0) iconStar(dl, ic, s(17), kAccent, false);
            if (i == 1) iconRefresh(dl, ic, s(17), kAccent);
            if (i == 2) iconLink(dl, ic, s(17), kAccent);
            textSpaced(dl, F.cond, ImVec2(sa.x + s(48), ic.y - F.cond->FontSize * 0.5f), IM_COL32_WHITE, sides[i].label, s(1));
            if (pressed) { A->page = Page::Servers; A->sub = sides[i].sub; }
        }
    }
    y += r1 + gap;

    // ---- servidor em destaque (o mais cheio que não seja o de cima)
    {
        const Row* feat = nullptr;
        for (auto& r : A->rows) {
            if (target && r.info.key() == target->info.key()) continue;
            if (!feat || (r.online == 1 && (feat->online != 1 || r.info.players > feat->info.players))) feat = &r;
        }
        if (!feat) feat = target;
        ImVec2 fa(x0, y), fb(xs - gap, y + r2);
        bool hov = false;
        bool pressed = feat && hit("feat", fa, fb, &hov);
        bool dbl = hov && ImGui::IsMouseDoubleClicked(0);
        float h = anim(ImGui::GetID("feat_h"), hov ? 1.f : 0.f);
        panel(dl, fa, fb, h);
        if (feat) {
            std::string title = upper(feat->info.display());
            std::string tags;
            for (auto& t : feat->info.tags) tags += "  |  " + upper(t);
            float tw = fb.x - fa.x - s(48);
            float nameW = std::min(textSize(F.condLg, title.c_str()).x, tw);
            title = ellipsize(F.condLg, title, tw);
            text(dl, F.condLg, ImVec2(fa.x + s(24), fa.y + s(20)), IM_COL32_WHITE, title.c_str());
            if (!tags.empty() && nameW + s(20) < tw)
                text(dl, F.condLg, ImVec2(fa.x + s(24) + nameW, fa.y + s(20)), kSofter, ellipsize(F.condLg, tags, tw - nameW).c_str());
            std::string st = trf("{1} jogadores", {playersText(*feat)}) + "      " + feat->info.key() + "      " +
                             (feat->online == 1 ? pingText(*feat) : feat->online == 0 ? tr("desligado") : tr("verificando…"));
            text(dl, F.body, ImVec2(fa.x + s(24), fb.y - s(20) - F.body->FontSize), kSoft, ellipsize(F.body, st, tw).c_str());
            if (pressed) { A->selKey = feat->info.key(); A->page = Page::Servers; A->sub = Sub::All; }
            if (dbl && A->st == St::Ready) play(feat->info);
        } else {
            text(dl, F.body, ImVec2(fa.x + s(24), fa.y + s(20)), kSoft, tr("Adicione servidores em \"servers\" no launcher.config.json."));
        }
    }
    y += r2 + gap;

    // ---- Modo história e Meu servidor
    {
        float hw = (leftW - gap) / 2;
        if (tile(dl, "story", ImVec2(x0, y), ImVec2(x0 + hw, y + r3), tr("Modo história"),
                 tr("Abrir o GTA VI sozinho, com o 6M carregado, sem entrar em servidor."), F.condLg, true))
            showToast(tr("O modo história pelo 6M ainda não está pronto."));
        if (tile(dl, "host", ImVec2(x0 + hw + gap, y), ImVec2(x0 + leftW, y + r3), tr("Meu servidor"),
                 tr("Ligar um servidor neste PC para jogar com os amigos."), F.condLg, true))
            A->page = Page::Host;
    }
    y += r3 + gap;

    // ---- quatro atalhos
    {
        struct T { const char* title; const char* body; int act; };
        const T ts[] = {{tr("Hospedar"), tr("Colocar um servidor na internet."), 0},
                               {tr("Criar scripts"), tr("Modos de jogo em Lua para o servidor."), 1},
                               {tr("Gráficos"), tr("Resolução, qualidade e controles."), 2},
                               {tr("Código aberto"), tr("Ajude no 6M pelo GitHub."), 3}};
        float tw = (leftW - gap * 3) / 4;
        for (int i = 0; i < 4; i++) {
            ImVec2 ta(x0 + i * (tw + gap), y), tb(ta.x + tw, y + r4);
            ImGui::PushID(100 + i);
            bool pressed = tile(dl, "bt", ta, tb, ts[i].title, ts[i].body, F.condMd);
            ImGui::PopID();
            if (!pressed) continue;
            if (ts[i].act == 0) plat::openPath(L"https://github.com/gustavobraulio723-prog/sixM/blob/main/docs/TUTORIAL.md");
            if (ts[i].act == 1) plat::openPath(L"https://github.com/gustavobraulio723-prog/sixM/tree/main/online/server/resources");
            if (ts[i].act == 2) A->page = Page::Settings;
            if (ts[i].act == 3) plat::openPath(L"https://github.com/gustavobraulio723-prog/sixM");
        }
    }

    // ---- coluna da direita: novidades
    {
        ImVec2 na(a.x + leftW + gap, a.y), nb(b.x, b.y);
        panel(dl, na, nb);
        float x = na.x + s(20), cw = nb.x - na.x - s(40), ny = na.y + s(18);
        textSpaced(dl, F.condMd, ImVec2(x, ny), kSofter, tr("NOVIDADES DO 6M"), s(1));
        ny += F.condMd->FontSize + s(16);
        struct N { const char* title; const char* body; };
        const N news[] = {
            {tr("Outros jogadores aparecem no mapa"), tr("Cada jogador ganha um personagem próprio que anda e corre junto.")},
            {tr("Atualização sem fechar o jogo"), tr("O 6M troca de versão com o GTA aberto.")},
            {tr("Abre direto pelo 6M"), tr("O Conectar abre o jogo já no servidor escolhido.")},
            {tr("Servidor do Leonida Online"), tr("O servidor do projeto aceita conexões do jogo.")},
        };
        for (auto& n : news) {
            ImVec2 ts = textSize(F.semi, n.title, cw), bs = textSize(F.sm, n.body, cw);
            if (ny + ts.y + bs.y + s(4) > nb.y - s(16)) break;
            text(dl, F.semi, ImVec2(x, ny), IM_COL32_WHITE, n.title, cw);
            ny += ts.y + s(4);
            text(dl, F.sm, ImVec2(x, ny), kSoft, n.body, cw);
            ny += bs.y + s(18);
        }
    }
}

// ---- tela de carregamento: depois de Conectar, até o cliente do jogo registrar a conexão

fs::path clientLogPath() {
    wchar_t buf[MAX_PATH];
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", buf, MAX_PATH);
    if (!n || n >= MAX_PATH) return {};
    return fs::path(buf) / L"VODKA" / L"mods" / L"sixm-client.log";
}

// ---- tela de carregamento personalizada do servidor: download, validação e cache

fs::path loadCacheDir() { return lv::appDataDir() / L"LeonidaVIOnline" / L"cache" / L"loading"; }

// Baixa url (ou reaproveita o cache de até 1 dia). valid() confere os bytes; inválido nunca vai para o cache.
std::string cachedFetch(const std::string& url, size_t maxBytes, const std::function<bool(const std::string&)>& valid,
                        fs::path* outPath = nullptr, const wchar_t* ext = L".bin") {
    fs::path dir = loadCacheDir();
    fs::path f = dir / (lv::u8path(lv::sha256Bytes(url.data(), url.size()).substr(0, 32)).wstring() + ext);
    std::error_code ec;
    auto t = fs::last_write_time(f, ec);
    if (!ec && fs::file_time_type::clock::now() - t < std::chrono::hours(24)) {
        try {
            std::string b = lv::readFileText(f, maxBytes);
            if (valid(b)) { if (outPath) *outPath = f; return b; }
        } catch (...) {}
    }
    std::string b;
    try {
        b = lv::httpGetText(url, 15000, maxBytes); // lança se passar do limite
        if (!valid(b)) throw lv::Error("arquivo inválido");
    } catch (...) {
        // sem internet ou resposta ruim: usa a cópia antiga do cache, se ainda for válida
        if (ec) throw;
        std::string old = lv::readFileText(f, maxBytes);
        if (!valid(old)) throw;
        if (outPath) *outPath = f;
        return old;
    }
    lv::createDirs(dir);
    lv::writeFileText(f, b);
    if (outPath) *outPath = f;
    return b;
}

void pruneLoadCache() {
    std::error_code ec;
    for (auto& e : fs::directory_iterator(loadCacheDir(), ec)) {
        auto t = fs::last_write_time(e.path(), ec);
        if (!ec && fs::file_time_type::clock::now() - t > std::chrono::hours(24 * 30)) fs::remove(e.path(), ec);
    }
}

void fetchLoadArt(std::shared_ptr<App::LoadArt> art, lv::ServerInfo target) {
    lv::LoadingScreen ls = target.loading;
    if (ls.empty() && !target.loadingUrl.empty()) {
        try {
            ls = lv::parseLoadingScreen(cachedFetch(target.loadingUrl, lv::LoadingScreen::kMaxJsonBytes,
                                                    [](const std::string& b) { return !b.empty(); }, nullptr, L".json"));
        } catch (...) {}
    }
    {
        std::lock_guard lk(A->m);
        art->ls = ls;
        art->lsReady = true;
    }
    wakeUi();
    if (!ls.image.empty()) {
        try {
            std::string b = cachedFetch(ls.image, lv::LoadingScreen::kMaxImageBytes,
                                        [](const std::string& x) { return lv::sniffImage(x); });
            std::lock_guard lk(A->m);
            art->imgBytes = std::move(b);
            art->imgReady = true;
        } catch (...) {}
        wakeUi();
    }
    if (!ls.music.empty()) {
        try {
            fs::path p;
            cachedFetch(ls.music, lv::LoadingScreen::kMaxMusicBytes, [](const std::string& x) { return lv::sniffAudio(x); }, &p, L".mp3");
            std::lock_guard lk(A->m);
            art->musicPath = p.wstring();
            art->musicReady = true;
        } catch (...) {}
        wakeUi();
    }
    pruneLoadCache();
}

void stopLoadMusic() {
    if (A->loadMusic) mciSendStringW(L"close sixmload", nullptr, 0, nullptr);
    A->loadMusic = false;
}

void clearLoadArt() {
    stopLoadMusic();
    if (A->loadTex) art::freeTexture(A->loadTex);
    A->loadTex = nullptr;
    A->loadTexW = A->loadTexH = 0;
    A->loadLs = {};
    A->loadArt.reset();
}

// Na thread da interface: pega o que a thread de download terminou.
void pollLoadArt() {
    auto art = A->loadArt;
    if (!art) return;
    std::string img;
    std::wstring music;
    {
        std::lock_guard lk(A->m);
        if (art->lsReady) { A->loadLs = art->ls; art->lsReady = false; }
        if (art->imgReady) { img.swap(art->imgBytes); art->imgReady = false; }
        if (art->musicReady) { music = art->musicPath; art->musicReady = false; }
    }
    if (!img.empty() && !A->loadTex) {
        int w = 0, h = 0;
        A->loadTex = art::loadTexture(img.data(), img.size(), &w, &h, lv::LoadingScreen::kMaxImageSide);
        A->loadTexW = w;
        A->loadTexH = h;
    }
    if (!music.empty() && !A->loadMusic) {
        std::wstring open = L"open \"" + music + L"\" type mpegvideo alias sixmload";
        if (mciSendStringW(open.c_str(), nullptr, 0, nullptr) == 0) {
            A->loadMusic = true;
            mciSendStringW(L"setaudio sixmload volume to 350", nullptr, 0, nullptr);
            mciSendStringW(L"play sixmload repeat", nullptr, 0, nullptr);
        }
    }
}

void startLoading(const lv::ServerInfo& target) {
    // A tela de carregamento agora é desenhada dentro do jogo (cliente, carregando.rs);
    // o launcher só sai da frente.
    A->later.push_back([] {
        plat::setTopmost(false);
        plat::minimize();
    });
    // Regra do produto: o launcher NÃO tem tela de carregamento. Depois de Conectar, tudo o que o jogador vê
    // é do servidor (loadscreen do servidor, dentro do jogo). Sem chave para voltar.
    (void)target;
}

void endLoading(bool connected) {
    A->page = Page::Home;
    clearLoadArt();
    A->later.push_back([connected] {
        plat::setTopmost(false);
        if (connected) plat::minimize();
    });
}

// Lê o registro do cliente do jogo (escrito de novo a cada abertura do jogo) e acha a etapa.
void pollLoading() {
    if (now() < A->loadPoll) return;
    A->loadPoll = now() + 0.5;
    fs::path p = clientLogPath();
    std::error_code ec;
    auto t = fs::last_write_time(p, ec);
    if (ec) return;
    auto age = std::chrono::duration_cast<std::chrono::seconds>(fs::file_time_type::clock::now() - t).count();
    int64_t secs = (int64_t)time(nullptr) - age; // horário da última escrita, em segundos desde 1970
    if (secs < A->loadSince - 2) return; // registro de uma sessão anterior
    FILE* f = _wfopen(p.c_str(), L"rb");
    if (!f) return;
    std::string log;
    char chunk[65536];
    size_t got;
    while ((got = fread(chunk, 1, sizeof chunk, f)) > 0 && log.size() < (64u << 20)) log.append(chunk, got);
    fclose(f);
    int stage = 0;
    if (log.find("game image found") != std::string::npos) stage = 1;
    if (log.find("local player position available") != std::string::npos) stage = 2;
    if (log.find("connected to ") != std::string::npos) stage = 3;
    A->loadStage = std::max(A->loadStage, stage);
    size_t sd = log.rfind("servidor diz: ");
    if (stage < 3 && sd != std::string::npos) {
        size_t e = log.find_first_of("\r\n", sd);
        A->loadServerText = log.substr(sd + 14, e == std::string::npos ? std::string::npos : e - sd - 14);
    } else if (stage >= 3) A->loadServerText.clear();
}

void pageLoading(ImDrawList* dl, ImVec2 W) {
    pollLoading();
    pollLoadArt();
    g_anim = true;
    const lv::LoadingScreen& ls = A->loadLs;
    const ImU32 acc = ls.color ? IM_COL32((ls.color >> 16) & 255, (ls.color >> 8) & 255, ls.color & 255, 255) : kAccent;
    if (A->loadTex) drawImageCover(dl, A->loadTex, A->loadTexW, A->loadTexH, ImVec2(0, 0), W, 0.35f);
    else drawBackground(dl, ImVec2(0, 0), W, 0.35f);
    float gh = std::min(W.y, s(460));
    dl->AddRectFilledMultiColor(ImVec2(0, W.y - gh), W, IM_COL32(12, 10, 8, 0), IM_COL32(12, 10, 8, 0), IM_COL32(12, 10, 8, 243),
                                IM_COL32(12, 10, 8, 243));
    drawLogo(dl, ImVec2(s(48), s(30)));
    {
        const char* t = tr("CANCELAR");
        float bw = textSize(F.cond, t).x + s(40);
        ImVec2 ca(W.x - s(44) - bw, s(26)), cb(W.x - s(44), s(26) + s(44));
        bool hov;
        if (hit("cancelload", ca, cb, &hov)) { endLoading(false); return; }
        panel(dl, ca, cb, hov ? 1.f : 0.f);
        textCentered(dl, F.cond, ca, cb, IM_COL32_WHITE, t);
    }

    const char* steps[] = {tr("Abrindo o jogo"), tr("Carregando o mapa"), tr("Conectando ao servidor"), tr("Conectado")};
    // a barra anda devagar dentro de cada etapa e pula quando a etapa muda
    float base = A->loadStage / 3.f, next = std::min(1.f, (A->loadStage + 1) / 3.f);
    float within = 1.f - expf(-(float)(now() - A->loadStart) / 40.f);
    float goal = A->loadStage >= 3 ? 1.f : base + (next - base) * 0.85f * within;
    A->loadShown += (goal - A->loadShown) * std::min(1.f, ImGui::GetIO().DeltaTime * 3.f);

    float right = s(320), x = s(48), bottom = W.y - s(44);
    float colW = W.x - x * 2 - right - s(40);
    // quadro da direita: jogadores e endereço
    ImVec2 qa(W.x - s(48) - right, bottom - s(150)), qb(W.x - s(48), bottom);
    panel(dl, qa, qb);
    textSpaced(dl, F.condMd, ImVec2(qa.x + s(22), qa.y + s(20)), IM_COL32_WHITE, tr("JOGADORES"), s(1));
    std::string pl = A->loadTarget.maxPlayers > 0 ? std::to_string(A->loadTarget.players) + "/" + std::to_string(A->loadTarget.maxPlayers)
                                                  : std::to_string(A->loadTarget.players);
    text(dl, F.condLg, ImVec2(qb.x - s(22) - textSize(F.condLg, pl.c_str()).x, qa.y + s(14)), IM_COL32_WHITE, pl.c_str());
    dl->AddLine(ImVec2(qa.x + s(22), qa.y + s(58)), ImVec2(qb.x - s(22), qa.y + s(58)), IM_COL32(255, 255, 255, 36));
    text(dl, F.body, ImVec2(qa.x + s(22), qa.y + s(72)), kSoft, A->loadTarget.key().c_str());
    text(dl, F.body, ImVec2(qa.x + s(22), qa.y + s(100)), kSoft, A->loadStage >= 3 ? tr("Conectado") : tr("Aguardando o jogo"));

    // coluna da esquerda: nome do servidor, mensagem, progresso
    float y = bottom;
    float barY = y - s(4);
    dl->AddRectFilled(ImVec2(x, barY), ImVec2(x + colW, y), IM_COL32(255, 255, 255, 56), s(2));
    dl->AddRectFilled(ImVec2(x, barY), ImVec2(x + colW * std::clamp(A->loadShown, 0.f, 1.f), y), acc, s(2));
    y = barY - s(10) - F.semi->FontSize;
    text(dl, F.semi, ImVec2(x, y), IM_COL32_WHITE, A->loadServerText.empty() ? steps[std::clamp(A->loadStage, 0, 3)] : A->loadServerText.c_str());
    std::string pct = std::to_string((int)(A->loadShown * 100)) + "%";
    text(dl, F.body, ImVec2(x + colW - textSize(F.body, pct.c_str()).x, y), kSoft, pct.c_str());
    if (A->loadStage == 0 && now() - A->loadStart > 25)
        text(dl, F.sm, ImVec2(x, y - s(22)), kSofter, tr("Na primeira vez o jogo prepara os gráficos e pode demorar alguns minutos."));
    y -= s(44);
    std::string desc = !ls.text.empty() ? ls.text
                       : A->loadTarget.description.empty() ? tr("Boas-vindas! A mensagem do dono do servidor aparece aqui.") : A->loadTarget.description;
    ImVec2 ds = textSize(F.body, desc.c_str(), std::min(colW, s(560)));
    y -= ds.y;
    text(dl, F.body, ImVec2(x, y), kSoft, desc.c_str(), std::min(colW, s(560)));
    std::string name = upper(ls.title.empty() ? A->loadTarget.display() : ls.title);
    ImFont* nf = textSize(F.condHuge, name.c_str()).x <= colW ? F.condHuge : F.condXl;
    name = ellipsize(nf, name, colW);
    y -= s(14) + nf->FontSize;
    text(dl, nf, ImVec2(x, y), IM_COL32_WHITE, name.c_str());
    y -= s(6) + F.condMd->FontSize;
    textSpaced(dl, F.condMd, ImVec2(x, y), acc, tr("ENTRANDO NO SERVIDOR"), s(2));

    // regras do servidor: quadro da direita, acima do de jogadores
    if (!ls.rules.empty()) {
        float rw = right - s(44), ry = s(26) + s(44) + s(24);
        float avail = qa.y - s(16) - ry;
        float hgt = s(58);
        std::vector<std::pair<std::string, float>> lines;
        for (size_t i = 0; i < ls.rules.size(); i++) {
            std::string t = std::to_string(i + 1) + ".  " + ls.rules[i];
            float th = textSize(F.sm, t.c_str(), rw).y + s(8);
            if (hgt + th > avail) break;
            lines.push_back({t, th});
            hgt += th;
        }
        if (!lines.empty()) {
            ImVec2 ra(qa.x, qa.y - s(16) - hgt), rb(qb.x, qa.y - s(16));
            panel(dl, ra, rb);
            textSpaced(dl, F.condMd, ImVec2(ra.x + s(22), ra.y + s(18)), acc, tr("REGRAS"), s(1));
            float ly = ra.y + s(50);
            for (auto& [t, th] : lines) {
                text(dl, F.sm, ImVec2(ra.x + s(22), ly), kSoft, t.c_str(), rw);
                ly += th;
            }
        }
    }

    if (A->loadStage >= 3 && now() - A->loadStart > 1.0) {
        // deixa a barra cheia aparecer um instante antes de sair da frente do jogo
        static double doneAt = 0;
        if (doneAt < A->loadStart) doneAt = now();
        if (now() - doneAt > 1.2) endLoading(true);
    }
    if (now() - A->loadStart > 20 * 60) endLoading(false); // 20 min sem conectar: sai da frente
}

void detailsPanel(ImDrawList* dl, ImVec2 a, ImVec2 b, const Row* r) {
    panel(dl, a, b);
    if (!r) {
        iconServers(dl, ImVec2((a.x + b.x) * 0.5f, (a.y + b.y) * 0.5f - s(30)), s(34), col::dim);
        const char* t = A->sub == Sub::Favorites ? tr("Nenhum favorito ainda") : tr("Selecione um servidor");
        textCentered(dl, F.semi, ImVec2(a.x, (a.y + b.y) * 0.5f), ImVec2(b.x, (a.y + b.y) * 0.5f + s(24)), col::muted, t);
        return;
    }
    const auto& i = r->info;
    float w = b.x - a.x, bannerH = s(150);
    ImVec2 ba = a, bb(b.x, a.y + bannerH);
    drawBackground(dl, ba, bb, 0.4f, s(6), ImDrawFlags_RoundCornersTop);
    dl->AddRectFilledMultiColor(ImVec2(a.x, bb.y - s(70)), bb, IM_COL32(16, 14, 11, 0), IM_COL32(16, 14, 11, 0), IM_COL32(16, 14, 11, 230),
                                IM_COL32(16, 14, 11, 230));
    ImVec2 ta(a.x + s(22), bb.y - s(44)), tb(ta.x + s(68), ta.y + s(68));
    serverTile(dl, ta, tb, i.display(), s(4), F.h1);
    if (r->online == 1) {
        ImVec2 la(b.x - s(84), a.y + s(14));
        dl->AddRectFilled(la, ImVec2(b.x - s(14), la.y + s(24)), IM_COL32(7, 6, 5, 210), s(3));
        dl->AddCircleFilled(ImVec2(la.x + s(13), la.y + s(12)), s(4), col::cyan);
        text(dl, F.tiny, ImVec2(la.x + s(23), la.y + s(6)), col::text, tr("ONLINE"));
    }
    float y = tb.y + s(14), x = a.x + s(22), cw = w - s(44);
    text(dl, F.condLg, ImVec2(x, y), col::text, ellipsize(F.condLg, upper(i.display()), cw).c_str());
    y += s(34);
    {
        std::string addr = i.key();
        text(dl, F.sm, ImVec2(x, y), kSoft, addr.c_str());
        float aw = textSize(F.sm, addr.c_str()).x;
        ImVec2 ca(x + aw + s(6), y - s(3)), cb(ca.x + s(22), y + s(19));
        bool hov;
        if (hit("copyaddr", ca, cb, &hov)) { ImGui::SetClipboardText(addr.c_str()); showToast(tr("Endereço copiado: ") + addr); }
        iconCopy(dl, ImVec2((ca.x + cb.x) * 0.5f, (ca.y + cb.y) * 0.5f), s(14), hov ? col::cyan : col::dim);
    }
    y += s(28);

    // estatísticas
    struct Stat { const char* t; std::string v; ImU32 c; } st[3] = {
        {tr("JOGADORES"), playersText(*r), col::text}, {"PING", pingText(*r), pingColor(*r)}, {tr("VERSÃO"), i.version.empty() ? "—" : i.version, col::text}};
    float gap = s(8), sw = (cw - gap * 2) / 3;
    for (int k = 0; k < 3; k++) {
        ImVec2 sa(x + k * (sw + gap), y), sb(sa.x + sw, y + s(58));
        dl->AddRectFilled(sa, sb, IM_COL32(255, 255, 255, 18), s(4));
        textSpaced(dl, F.tiny, ImVec2(sa.x + s(12), sa.y + s(10)), kSofter, st[k].t, s(1.5f));
        text(dl, F.semi, ImVec2(sa.x + s(12), sa.y + s(28)), st[k].c, ellipsize(F.semi, st[k].v, sw - s(20)).c_str());
    }
    y += s(58) + s(16);

    // tags
    if (!i.tags.empty()) {
        float tx = x;
        for (auto& t : i.tags) {
            std::string tt = "#" + t;
            float tw = textSize(F.tiny, tt.c_str()).x + s(14);
            if (tx + tw > x + cw) { tx = x; y += s(26); }
            chip(dl, ImVec2(tx, y), tt.c_str(), col::text, alpha(kAccent, 0.22f));
            tx += tw + s(6);
        }
        y += s(32);
    }

    // quem está jogando agora (do /players.json do servidor)
    if (!r->playerNames.empty() && y + s(70) < b.y - s(190)) {
        textSpaced(dl, F.tiny, ImVec2(x, y), col::dim, tr("JOGANDO AGORA"), s(1.5f));
        y += s(20);
        float px = x, rowsUsed = 0;
        int shown = 0;
        for (auto& n : r->playerNames) {
            float tw = textSize(F.tiny, n.c_str()).x + s(14);
            if (px + tw > x + cw) {
                px = x;
                y += s(26);
                if (++rowsUsed >= 2) break;
            }
            chip(dl, ImVec2(px, y), n.c_str(), col::text, alpha(accentFor(n), 0.22f));
            px += tw + s(6);
            shown++;
        }
        if (shown < (int)r->playerNames.size()) {
            std::string more = "+" + std::to_string(r->playerNames.size() - shown);
            if (px + s(40) <= x + cw) chip(dl, ImVec2(px, y), more.c_str(), col::muted, col::panel2);
        }
        y += s(34);
    }

    // rodapé com ações
    float by = b.y - s(20) - s(52);
    float sy = by - s(12) - s(40);
    Action act = actionFor(r, false);
    float hintH = 0;
    if (!act.hint.empty() && act.kind != Action::Play) {
        hintH = s(26);
        text(dl, F.sm, ImVec2(x, sy - hintH + s(4)), col::yellow, ellipsize(F.sm, act.hint, cw).c_str());
    }
    // descrição (ocupa o espaço que sobra)
    const char* desc = i.description.empty() ? tr("Sem descrição.") : i.description.c_str();
    float descBottom = sy - hintH - s(12);
    if (descBottom > y + s(16)) {
        dl->PushClipRect(ImVec2(x, y), ImVec2(x + cw, descBottom), true);
        text(dl, F.body, ImVec2(x, y), kSoft, desc, cw);
        dl->PopClipRect();
    }
    bool fav = A->set.isFavorite(i.key());
    float hw = (cw - s(10)) * 0.5f;
    if (button(dl, "fav", fav ? tr("Favorito") : tr("Favoritar"), ImVec2(x, sy), ImVec2(hw, s(40)), Btn::Secondary, true,
               fav ? starIconOn : starIcon)) {
        A->set.toggleFavorite(i.key());
        A->set.save();
    }
    if (button(dl, "copy", tr("Copiar IP"), ImVec2(x + hw + s(10), sy), ImVec2(hw, s(40)), Btn::Secondary, true, iconCopy)) {
        ImGui::SetClipboardText(i.key().c_str());
        showToast(tr("Endereço copiado: ") + i.key());
    }
    actionButton(dl, "connect", ImVec2(x, by), ImVec2(cw, s(52)), r, false, F.condMd);
}

void pageServers(ImDrawList* dl, ImVec2 a, ImVec2 b) {
    float detW = std::clamp((b.x - a.x) * 0.32f, s(330), s(400)), gap = s(20);
    float lx0 = a.x, lx1 = b.x - detW - gap;
    float y = a.y;

    // sub-abas
    int nFav = 0;
    for (auto& r : A->rows)
        if (A->set.isFavorite(r.info.key())) nFav++;
    struct P { Sub s; const char* l; int n; } pills[] = {{Sub::All, tr("Todos"), (int)A->rows.size()}, {Sub::Favorites, tr("Favoritos"), nFav},
                                                         {Sub::Recent, tr("Recentes"), (int)A->set.history.size()}};
    float px = lx0;
    for (auto& p : pills) {
        ImGui::PushID(p.l);
        if (pill(dl, "pill", p.l, p.n, ImVec2(px, y), A->sub == p.s)) A->sub = p.s;
        px = ImGui::GetItemRectMax().x + s(8);
        ImGui::PopID();
    }
    // conexão direta
    {
        float bw = s(118), iw = std::min(s(220), std::max(s(140), lx1 - px - bw - s(30)));
        float ix = lx1 - bw - s(8) - iw;
        if (ix > px + s(10)) {
            bool enter = input("##direct", tr("IP:porta (conexão direta)"), A->direct, sizeof A->direct, ImVec2(ix, y - s(1)), iw, s(20));
            iconLink(dl, ImVec2(ix + s(20), y + s(17)), s(14), col::dim);
            if (button(dl, "directbtn", tr("Conectar"), ImVec2(lx1 - bw, y - s(1)), ImVec2(bw, s(38)), Btn::Secondary, true, playIcon) || enter)
                connectDirect();
        }
    }
    y += s(34) + s(16);

    // busca, filtros e ordenação
    float sw = std::min(s(300), (lx1 - lx0) * 0.4f);
    input("##search", tr("Buscar servidor, IP ou #tag"), A->search, sizeof A->search, ImVec2(lx0, y), sw, s(24));
    iconSearch(dl, ImVec2(lx0 + s(22), y + s(19)), s(15), col::dim);
    float tx = lx0 + sw + s(18);
    if (tx + s(330) < lx1 - s(200)) {
        toggle(dl, "hideoff", tr("Ocultar offline"), &A->hideOff, ImVec2(tx, y + s(7)));
        tx = ImGui::GetItemRectMax().x + s(18);
        toggle(dl, "hideempty", tr("Ocultar vazios"), &A->hideEmpty, ImVec2(tx, y + s(7)));
    }
    {
        const char* sorts[] = {tr("Mais jogadores"), tr("Menor ping"), tr("Nome (A–Z)")};
        float cw = s(190);
        ImVec2 ca(lx1 - cw, y), cb(lx1, y + s(38));
        bool hov;
        if (hit("sortbtn", ca, cb, &hov)) ImGui::OpenPopup("##sortpop");
        panel(dl, ca, cb, hov ? 1.f : 0.f);
        text(dl, F.sm, ImVec2(ca.x + s(12), y + s(11)), kSofter, tr("Ordenar:"));
        text(dl, F.semiSmall, ImVec2(ca.x + s(12) + textSize(F.sm, tr("Ordenar: ")).x, y + s(11)), col::text, sorts[A->sort]);
        iconChevronDown(dl, ImVec2(cb.x - s(16), y + s(19)), s(14), col::muted);
        ImGui::SetNextWindowPos(ImVec2(ca.x, cb.y + s(6)));
        ImGui::SetNextWindowSize(ImVec2(cw, 0));
        if (ImGui::BeginPopup("##sortpop")) {
            ImDrawList* pdl = ImGui::GetWindowDrawList();
            for (int k = 0; k < 3; k++) {
                ImVec2 p = ImGui::GetCursorScreenPos();
                ImGui::PushID(k);
                bool h;
                if (hit("opt", p, ImVec2(p.x + cw - s(16), p.y + s(34)), &h)) { A->sort = k; ImGui::CloseCurrentPopup(); }
                ImGui::PopID();
                if (h) pdl->AddRectFilled(p, ImVec2(p.x + cw - s(16), p.y + s(34)), kPanelHov, s(4));
                text(pdl, F.semiSmall, ImVec2(p.x + s(12), p.y + s(9)), A->sort == k ? kAccent : col::text, sorts[k]);
                if (A->sort == k) iconCheck(pdl, ImVec2(p.x + cw - s(36), p.y + s(17)), s(14), kAccent);
            }
            ImGui::EndPopup();
        }
    }
    y += s(38) + s(16);

    // lista
    std::vector<Row> rows = visibleRows();
    ImVec2 la(lx0, y), lb(lx1, b.y);
    panel(dl, la, lb);
    float hh = s(38);
    float lw = lx1 - lx0;
    float colPlayers = lx1 - s(300), colPing = lx1 - s(150), colStar = lx1 - s(48);
    float hy = y + (hh - textSize(F.tiny, "S").y) * 0.5f;
    hy = y + (hh - F.cond->FontSize) * 0.5f;
    textSpaced(dl, F.cond, ImVec2(lx0 + s(20), hy), kSofter, tr("SERVIDOR"), s(1));
    textSpaced(dl, F.cond, ImVec2(colPlayers, hy), kSofter, tr("JOGADORES"), s(1));
    textSpaced(dl, F.cond, ImVec2(colPing, hy), kSofter, "PING", s(1));
    dl->AddLine(ImVec2(lx0 + s(12), y + hh), ImVec2(lx1 - s(12), y + hh), IM_COL32(255, 255, 255, 30));

    ImGui::SetCursorScreenPos(ImVec2(lx0 + s(6), y + hh + s(4)));
    ImGui::BeginChild("list", ImVec2(lw - s(12), b.y - y - hh - s(10)), 0, ImGuiWindowFlags_NoBackground);
    ImDrawList* ldl = ImGui::GetWindowDrawList();
    float rowH = s(66);
    float rw = ImGui::GetContentRegionAvail().x;
    if (rows.empty()) {
        ImVec2 p = ImGui::GetCursorScreenPos();
        const char* t = A->sub == Sub::Favorites ? tr("Você ainda não favoritou servidores. Clique na estrela de um servidor.")
                      : A->sub == Sub::Recent ? tr("Os servidores em que você jogar aparecem aqui.") : tr("Nenhum servidor encontrado.");
        textCentered(ldl, F.body, ImVec2(p.x, p.y + s(30)), ImVec2(p.x + rw, p.y + s(60)), col::muted, t);
        ImGui::Dummy(ImVec2(rw, s(90)));
    }
    ImGuiListClipper clip;
    clip.Begin((int)rows.size(), rowH);
    while (clip.Step()) {
        for (int k = clip.DisplayStart; k < clip.DisplayEnd; k++) {
            const Row& r = rows[k];
            ImGui::PushID(r.info.key().c_str());
            ImVec2 p = ImGui::GetCursorScreenPos();
            ImVec2 q(p.x + rw, p.y + rowH);
            ImGui::SetNextItemAllowOverlap();
            bool hov;
            bool pressed = hit("row", p, q, &hov);
            bool dbl = hov && ImGui::IsMouseDoubleClicked(0);
            bool sel = A->selKey == r.info.key();
            float hv = anim(ImGui::GetID("h"), hov ? 1.f : 0.f), sv = anim(ImGui::GetID("s"), sel ? 1.f : 0.f);
            ImVec2 ra(p.x, p.y + s(3)), rb(q.x, q.y - s(3));
            if (sv > 0) {
                ldl->AddRectFilled(ra, rb, alpha(kAccent, 0.16f * sv), s(4));
                ldl->AddRectFilled(ImVec2(ra.x, ra.y + s(10)), ImVec2(ra.x + s(3), rb.y - s(10)), alpha(kAccent, sv), s(2));
            }
            if (hv > 0 && sv < 1) ldl->AddRectFilled(ra, rb, IM_COL32(255, 255, 255, (int)(18 * hv * (1 - sv))), s(4));
            serverTile(ldl, ImVec2(p.x + s(14), p.y + s(13)), ImVec2(p.x + s(54), p.y + s(53)), r.info.display(), s(4), F.h2);
            float nx = p.x + s(68), nw = colPlayers - nx - s(16);
            text(ldl, F.semi, ImVec2(nx, p.y + s(12)), col::text, ellipsize(F.semi, r.info.display(), nw).c_str());
            if (r.info.tags.empty()) {
                text(ldl, F.sm, ImVec2(nx, p.y + s(36)), kSofter, r.info.key().c_str());
            } else {
                float tx2 = nx;
                for (auto& t : r.info.tags) {
                    std::string tt = "#" + t;
                    float tw = textSize(F.tiny, tt.c_str()).x + s(14);
                    if (tx2 + tw > nx + nw) break;
                    chip(ldl, ImVec2(tx2, p.y + s(35)), tt.c_str(), col::text, alpha(kAccent, 0.2f));
                    tx2 += tw + s(5);
                }
            }
            // jogadores
            iconUsers(ldl, ImVec2(colPlayers + s(7), p.y + s(24)), s(14), col::muted);
            text(ldl, F.semi, ImVec2(colPlayers + s(20), p.y + s(14)), col::text, playersText(r).c_str());
            if (r.info.maxPlayers > 0) {
                float bx = colPlayers, bw = s(100);
                float f = std::min(1.f, (float)r.info.players / r.info.maxPlayers);
                if (f > 0.02f) ldl->AddRectFilled(ImVec2(bx, p.y + s(40)), ImVec2(bx + bw * f, p.y + s(43)), kAccent, s(2));
            }
            // ping
            iconSignal(ldl, ImVec2(colPing + s(9), p.y + rowH * 0.5f), s(15), pingLevel(r), pingColor(r));
            text(ldl, F.semi, ImVec2(colPing + s(24), p.y + rowH * 0.5f - textSize(F.semi, "0").y * 0.5f), pingColor(r), pingText(r).c_str());
            // favorito
            bool fav = A->set.isFavorite(r.info.key());
            ImVec2 sa(colStar - s(4), p.y + s(17)), sb(colStar + s(28), p.y + s(49));
            ImVec2 after = ImGui::GetCursorScreenPos();
            bool shov;
            if (hit("star", sa, sb, &shov)) { A->set.toggleFavorite(r.info.key()); A->set.save(); }
            ImGui::SetCursorScreenPos(after);
            if (shov) ldl->AddRectFilled(sa, sb, IM_COL32(255, 255, 255, 24), s(4));
            iconStar(ldl, ImVec2((sa.x + sb.x) * 0.5f, (sa.y + sb.y) * 0.5f), s(18), fav ? col::yellow : (shov ? col::text : col::dim), fav);
            if (pressed && !shov) A->selKey = r.info.key();
            if (dbl && !shov) {
                A->selKey = r.info.key();
                if (A->st == St::Ready) play(r.info);
                else run(actionFor(&r, false), &r);
            }
            ImGui::PopID();
        }
    }
    clip.End();
    ImGui::EndChild();

    // detalhes
    const Row* selRow = nullptr;
    static Row synth;
    for (auto& r : rows)
        if (r.info.key() == A->selKey) { synth = r; selRow = &synth; break; }
    if (!selRow && !rows.empty() && A->selKey.empty()) { A->selKey = rows[0].info.key(); synth = rows[0]; selRow = &synth; }
    if (!selRow)
        if (auto r = findRow(A->selKey)) selRow = r;
    detailsPanel(dl, ImVec2(lx1 + gap, a.y), b, selRow);
}

// ================================================================== personagens

bool charSlider(ImDrawList* dl, const char* id, const char* label, float* v, ImVec2 a, float w) {
    text(dl, F.sm, a, kSoft, label);
    char pct[8];
    snprintf(pct, sizeof pct, "%d", (int)lroundf(*v * 100));
    text(dl, F.sm, ImVec2(a.x + w - textSize(F.sm, pct).x, a.y), col::text, pct);
    float ty = a.y + s(30);
    ImVec2 ha(a.x, ty - s(10)), hb(a.x + w, ty + s(10));
    ImGui::PushID(id);
    bool hov;
    hit("##s", ha, hb, &hov);
    bool changed = false;
    if (ImGui::IsItemActive()) {
        float nv = std::clamp((ImGui::GetIO().MousePos.x - a.x) / w, 0.f, 1.f);
        changed = nv != *v;
        *v = nv;
    }
    float h = anim(ImGui::GetID("hv"), hov || ImGui::IsItemActive() ? 1.f : 0.f);
    ImGui::PopID();
    dl->AddRectFilled(ImVec2(a.x, ty - s(2)), ImVec2(a.x + w, ty + s(2)), IM_COL32(255, 255, 255, 40), s(2));
    dl->AddRectFilled(ImVec2(a.x, ty - s(2)), ImVec2(a.x + w * *v, ty + s(2)), kAccent, s(2));
    dl->AddCircleFilled(ImVec2(a.x + w * *v, ty), s(7) + s(2) * h, IM_COL32_WHITE);
    return changed;
}

// "<  Estilo 3  >" — escolhe um índice entre 0 e n-1
void charStepper(ImDrawList* dl, const char* id, const char* label, int* v, int n, ImVec2 a, float w) {
    text(dl, F.sm, a, kSoft, label);
    float y = a.y + s(22), bh = s(36);
    ImGui::PushID(id);
    if (button(dl, "prev", "<", ImVec2(a.x, y), ImVec2(bh, bh), Btn::Secondary)) *v = (*v + n - 1) % n;
    if (button(dl, "next", ">", ImVec2(a.x + w - bh, y), ImVec2(bh, bh), Btn::Secondary)) *v = (*v + 1) % n;
    ImGui::PopID();
    char buf[32];
    snprintf(buf, sizeof buf, "%d / %d", *v + 1, n);
    textCentered(dl, F.semiSmall, ImVec2(a.x + bh, y), ImVec2(a.x + w - bh, y + bh), col::text, buf);
}

void charEditor(ImDrawList* dl, ImVec2 a, ImVec2 b) {
    panel(dl, a, b);
    auto& d = A->charDraft;
    float x = a.x + s(28), w = b.x - a.x - s(56), y = a.y + s(24);
    textSpaced(dl, F.condLg, ImVec2(x, y), col::text, tr("NOVO PERSONAGEM"), s(1));
    y += F.condLg->FontSize + s(20);

    text(dl, F.semiSmall, ImVec2(x, y), col::text, tr("Nome"));
    input("##charname", tr("Nome do personagem"), A->charName, sizeof A->charName, ImVec2(x, y + s(24)), std::min(s(360), w));
    float sx = x + std::min(s(360), w) + s(24);
    if (sx + s(220) <= x + w) {
        text(dl, F.semiSmall, ImVec2(sx, y), col::text, tr("Sexo"));
        if (pill(dl, "male", tr("Masculino"), -1, ImVec2(sx, y + s(26)), d.sex == 0)) d.sex = 0;
        if (pill(dl, "female", tr("Feminino"), -1, ImVec2(sx + textSize(F.semiSmall, tr("Masculino")).x + s(40), y + s(26)), d.sex == 1)) d.sex = 1;
        y += s(84);
    } else {
        y += s(76);
        if (pill(dl, "male", tr("Masculino"), -1, ImVec2(x, y), d.sex == 0)) d.sex = 0;
        if (pill(dl, "female", tr("Feminino"), -1, ImVec2(x + textSize(F.semiSmall, tr("Masculino")).x + s(40), y), d.sex == 1)) d.sex = 1;
        y += s(50);
    }

    bool two = w > s(560);
    float gap = s(32), cw = two ? (w - gap) * 0.5f : w;
    textSpaced(dl, F.cond, ImVec2(x, y), kAccent, tr("ROSTO"), s(1));
    y += F.cond->FontSize + s(12);
    for (int i = 0; i < chars::kFaceCount; ++i) {
        int c = two ? i % 2 : 0;
        float yy = y + (two ? i / 2 : i) * s(54);
        charSlider(dl, chars::kFaceKeys[i], chars::kFaceLabels[i], &d.face[i], ImVec2(x + c * (cw + gap), yy), cw);
    }
    y += (two ? (chars::kFaceCount + 1) / 2 : chars::kFaceCount) * s(54) + s(10);

    struct Step { const char* id; const char* label; int* v; int n; };
    Step hair[] = {{"hs", tr("Estilo"), &d.hairStyle, chars::kHairStyles}, {"hc", tr("Cor"), &d.hairColor, chars::kHairColors}};
    Step outfit[] = {{"top", tr("Parte de cima"), &d.top, chars::kTops}, {"legs", tr("Calça"), &d.legs, chars::kLegs}, {"shoes", tr("Calçado"), &d.shoes, chars::kShoes}};
    auto group = [&](const char* title, Step* it, int n) {
        textSpaced(dl, F.cond, ImVec2(x, y), kAccent, title, s(1));
        y += F.cond->FontSize + s(12);
        int per = two ? 3 : 1;
        float iw = (w - gap * (per - 1)) / per;
        for (int i = 0; i < n; ++i)
            charStepper(dl, it[i].id, it[i].label, it[i].v, it[i].n, ImVec2(x + (i % per) * (iw + gap), y + (i / per) * s(70)), iw);
        y += ((n + per - 1) / per) * s(70) + s(6);
    };
    group(tr("CABELO"), hair, 2);
    group(tr("ROUPAS"), outfit, 3);
    text(dl, F.sm, ImVec2(x, y), col::dim, tr("A aparência dentro do jogo ainda não é aplicada: por enquanto só fica salva aqui."));
    y += s(30);

    std::string nm = chars::sanitizeName(A->charName);
    bool full = (int)A->chars.list.size() >= chars::kMaxCharacters;
    if (flatButton(dl, "charsave", tr("Criar personagem"), ImVec2(x, y), ImVec2(s(220), s(46)), !nm.empty() && !full)) {
        d.name = nm;
        if (A->chars.create(d)) {
            charsSave();
            A->charEditing = false;
            showToast(tr("Personagem criado: ") + nm);
        }
    }
    if (button(dl, "charcancel", tr("Cancelar"), ImVec2(x + s(236), y), ImVec2(s(140), s(46)), Btn::Ghost)) A->charEditing = false;
    if (full) text(dl, F.sm, ImVec2(x + s(392), y + s(14)), col::yellow, tr("Limite de personagens atingido."));
    else if (nm.empty() && A->charName[0]) text(dl, F.sm, ImVec2(x + s(392), y + s(14)), col::yellow, tr("Nome: 2 a 24 letras."));
    ImGui::SetCursorScreenPos(ImVec2(a.x, y + s(70)));
    ImGui::Dummy(ImVec2(1, 1));
}

void charDetails(ImDrawList* dl, ImVec2 a, ImVec2 b, const chars::Character& c) {
    panel(dl, a, b);
    float x = a.x + s(28), y = a.y + s(24), w = b.x - a.x - s(56);
    textSpaced(dl, F.condXl, ImVec2(x, y), col::text, ellipsize(F.condXl, upper(c.name), w).c_str(), s(1));
    y += F.condXl->FontSize + s(8);
    bool sel = A->chars.selected == c.id;
    chip(dl, ImVec2(x, y), c.sex == 1 ? tr("FEMININO") : tr("MASCULINO"), col::text, IM_COL32(255, 255, 255, 30));
    if (sel) chip(dl, ImVec2(x + s(100), y), tr("SELECIONADO"), kInk, kAccent);
    y += s(44);
    for (int i = 0; i < chars::kFaceCount; ++i) {
        float yy = y + i * s(28), lw = std::min(s(200), w * 0.4f), bw = std::min(s(260), w - lw);
        text(dl, F.sm, ImVec2(x, yy), kSoft, chars::kFaceLabels[i]);
        dl->AddRectFilled(ImVec2(x + lw, yy + s(8)), ImVec2(x + lw + bw, yy + s(12)), IM_COL32(255, 255, 255, 34), s(2));
        dl->AddRectFilled(ImVec2(x + lw, yy + s(8)), ImVec2(x + lw + bw * c.face[i], yy + s(12)), kAccent, s(2));
    }
    y += chars::kFaceCount * s(28) + s(14);
    char buf[128];
    snprintf(buf, sizeof buf, tr("Cabelo %d, cor %d   |   Roupa: cima %d, calça %d, calçado %d"), c.hairStyle + 1, c.hairColor + 1, c.top + 1,
             c.legs + 1, c.shoes + 1);
    text(dl, F.sm, ImVec2(x, y), kSoft, ellipsize(F.sm, buf, w).c_str());

    float by = b.y - s(24) - s(46);
    if (flatButton(dl, "charuse", sel ? tr("Selecionado") : tr("Usar este personagem"), ImVec2(x, by), ImVec2(s(250), s(46)), !sel)) {
        A->chars.selected = c.id;
        charsSave();
        A->error.clear();
    }
    bool confirm = A->charConfirmDel == c.id;
    std::string id = c.id; // c pode sumir ao apagar
    if (button(dl, "chardel", confirm ? tr("Confirmar: apagar") : tr("Apagar"), ImVec2(x + s(266), by), ImVec2(s(170), s(46)), Btn::Secondary)) {
        if (confirm) {
            A->chars.remove(id);
            A->charConfirmDel.clear();
            charsSave();
            showToast(tr("Personagem apagado."));
        } else A->charConfirmDel = id;
    }
}

void pageCharacters(ImVec2 a, ImVec2 b) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    float lw = std::clamp((b.x - a.x) * 0.3f, s(280), s(380)), gap = s(18);
    ImVec2 la = a, lb(a.x + lw, b.y);
    panel(dl, la, lb);
    float x = la.x + s(20), y = la.y + s(20);
    textSpaced(dl, F.condLg, ImVec2(x, y), col::text, tr("PERSONAGENS"), s(1));
    char cnt[16];
    snprintf(cnt, sizeof cnt, "%d/%d", (int)A->chars.list.size(), chars::kMaxCharacters);
    text(dl, F.sm, ImVec2(lb.x - s(20) - textSize(F.sm, cnt).x, y + s(8)), kSofter, cnt);
    y += F.condLg->FontSize + s(16);
    if (A->chars.list.empty())
        text(dl, F.sm, ImVec2(x, y), kSoft, tr("Nenhum personagem nesta conta."));
    static std::string viewing;
    if (!A->chars.find(viewing)) viewing = A->chars.selected;
    for (auto& c : A->chars.list) {
        ImVec2 ca(x, y), cb(lb.x - s(20), y + s(62));
        ImGui::PushID(c.id.c_str());
        bool hov;
        if (hit("row", ca, cb, &hov)) { viewing = c.id; A->charEditing = false; A->charConfirmDel.clear(); }
        float h = anim(ImGui::GetID("hv"), hov || viewing == c.id ? 1.f : 0.f);
        ImGui::PopID();
        dl->AddRectFilled(ca, cb, IM_COL32(255, 255, 255, (int)(10 + 26 * h)), s(4));
        if (A->chars.selected == c.id) dl->AddRectFilled(ca, ImVec2(ca.x + s(4), cb.y), kAccent, s(2));
        text(dl, F.condMd, ImVec2(ca.x + s(16), ca.y + s(8)), col::text, ellipsize(F.condMd, upper(c.name), cb.x - ca.x - s(32)).c_str());
        text(dl, F.sm, ImVec2(ca.x + s(16), ca.y + s(36)), kSofter,
             A->chars.selected == c.id ? (c.sex ? tr("Feminino  |  selecionado") : tr("Masculino  |  selecionado")) : (c.sex ? tr("Feminino") : tr("Masculino")));
        y += s(70);
    }
    bool full = (int)A->chars.list.size() >= chars::kMaxCharacters;
    if (flatButton(dl, "charnew", tr("Novo personagem"), ImVec2(x, lb.y - s(20) - s(46)), ImVec2(lb.x - x - s(20), s(46)), !full)) {
        A->charEditing = true;
        A->charDraft = {};
        A->charName[0] = 0;
        A->charConfirmDel.clear();
    }

    ImVec2 ra(lb.x + gap, a.y), rb = b;
    if (A->charEditing) {
        ImGui::SetCursorScreenPos(ra);
        ImGui::BeginChild("chareditor", ImVec2(rb.x - ra.x, rb.y - ra.y), 0, ImGuiWindowFlags_NoBackground);
        ImVec2 o = ImGui::GetCursorScreenPos();
        float w = ImGui::GetContentRegionAvail().x;
        // altura aproximada do editor para o painel cobrir tudo (rola se a janela for baixa)
        float need = s(900);
        charEditor(ImGui::GetWindowDrawList(), o, ImVec2(o.x + w, o.y + std::max(need, rb.y - ra.y)));
        ImGui::EndChild();
    } else if (auto c = A->chars.find(viewing)) {
        charDetails(dl, ra, rb, *c);
    } else {
        panel(dl, ra, rb);
        textCentered(dl, F.body, ra, rb, kSoft, tr("Crie um personagem para jogar."));
    }
}

float settingsCard(ImDrawList* dl, ImVec2 a, float w, float h, IconFn icon, ImU32 accent, const char* title, const char* sub) {
    ImVec2 b(a.x + w, a.y + h);
    panel(dl, a, b);
    icon(dl, ImVec2(a.x + s(36), a.y + s(36)), s(18), accent == col::pink || accent == col::purple ? kAccent : accent);
    textSpaced(dl, F.condMd, ImVec2(a.x + s(62), a.y + s(20)), col::text, upper(title).c_str(), s(1));
    text(dl, F.sm, ImVec2(a.x + s(62), a.y + s(46)), kSoft, sub);
    return a.y + s(76);
}

// ================================================================== Meu servidor (leonida-server.exe local)
// O launcher cria meu-servidor.json ao lado do 6M.exe e abre o leonida-server.exe da mesma pasta,
// com a saída (stdout/stderr) num pipe que vira o log da tela. Parar = "quit" no console do servidor;
// se ele não sair em 4 s, o processo é encerrado. Jogadores vêm do /players.json do próprio servidor.

struct HostState {
    std::mutex m;
    std::vector<std::string> log;
    std::vector<std::string> players;
    HANDLE proc = nullptr, in = nullptr;
    std::thread reader, poller;
    std::atomic<bool> running{false}, pollStop{false};
    int port = 30120;
    int exitCode = -1;
};
HostState* H = nullptr;

struct HostForm {
    bool loaded = false;
    char name[64] = "Meu servidor 6M", pass[33]{};
    int maxPlayers = 32, port = 30120;
    std::vector<std::pair<std::string, bool>> res; // pasta resources/ ao lado do launcher
};
HostForm HF;

fs::path hostExe() { return lv::exeDir() / L"leonida-server.exe"; }
fs::path hostCfg() { return lv::exeDir() / L"meu-servidor.json"; }

void hostLog(const std::string& l) {
    std::lock_guard lk(H->m);
    H->log.push_back(l);
    if (H->log.size() > 2000) H->log.erase(H->log.begin(), H->log.begin() + 500);
}

void hostLoadForm() {
    HF.loaded = true;
    nlohmann::json j;
    try {
        std::ifstream f(hostCfg());
        if (f) j = nlohmann::json::parse(f, nullptr, false);
    } catch (...) {}
    if (j.is_object()) {
        snprintf(HF.name, sizeof HF.name, "%s", j.value("name", std::string(HF.name)).c_str());
        HF.maxPlayers = std::clamp(j.value("maxPlayers", HF.maxPlayers), 1, 64);
        HF.port = std::clamp(j.value("port", HF.port), 1024, 65535);
        if (j.contains("convars") && j["convars"].is_object())
            snprintf(HF.pass, sizeof HF.pass, "%s", j["convars"].value("sv_password", std::string()).c_str());
    }
    std::vector<std::string> on;
    bool hasList = j.is_object() && j.contains("resources") && j["resources"].is_array();
    if (hasList)
        for (auto& r : j["resources"]) if (r.is_string()) on.push_back(r.get<std::string>());
    HF.res.clear();
    std::error_code ec;
    for (auto& d : fs::directory_iterator(lv::exeDir() / L"resources", ec)) {
        if (!d.is_directory(ec)) continue;
        std::string n = lv::pathStr(d.path().filename());
        bool en = !hasList || std::find(on.begin(), on.end(), n) != on.end();
        HF.res.push_back({n, en});
    }
    std::sort(HF.res.begin(), HF.res.end());
}

bool hostWriteCfg(std::string* err) {
    // mantém o que já estiver no arquivo (convars, admins…) e troca só os campos da tela
    nlohmann::json j = nlohmann::json::object();
    try {
        std::ifstream f(hostCfg());
        if (f) { auto p = nlohmann::json::parse(f, nullptr, false); if (p.is_object()) j = p; }
    } catch (...) {}
    j["name"] = std::string(HF.name);
    j["port"] = HF.port;
    j["maxPlayers"] = HF.maxPlayers;
    j["resourcesDir"] = "resources";
    nlohmann::json rs = nlohmann::json::array();
    for (auto& [n, on] : HF.res) if (on) rs.push_back(n);
    j["resources"] = rs;
    if (!j.contains("convars") || !j["convars"].is_object()) j["convars"] = nlohmann::json::object();
    // O leonida-server ainda NÃO confere senha (o protocolo não tem esse campo): fica guardada como convar.
    j["convars"]["sv_password"] = std::string(HF.pass);
    std::ofstream f(hostCfg(), std::ios::binary | std::ios::trunc);
    if (!f) { if (err) *err = tr("Não foi possível gravar ") + lv::pathStr(hostCfg()); return false; }
    f << j.dump(2);
    return true;
}

void hostJoinThreads() {
    H->pollStop = true;
    if (H->reader.joinable()) H->reader.join();
    if (H->poller.joinable()) H->poller.join();
}

bool hostStart(std::string* err) {
    if (H->running) return true;
    hostJoinThreads();
    { // servidor que fechou sozinho: solta os handles antigos antes de abrir outro
        std::lock_guard lk(H->m);
        if (H->in) CloseHandle(H->in);
        if (H->proc) CloseHandle(H->proc);
        H->in = H->proc = nullptr;
    }
    if (!fs::exists(hostExe())) { if (err) *err = trf("leonida-server.exe não está na pasta do 6M ({1}).", {lv::pathStr(lv::exeDir())}); return false; }
    if (!hostWriteCfg(err)) return false;
    SECURITY_ATTRIBUTES sa{sizeof sa, nullptr, TRUE};
    HANDLE outR = nullptr, outW = nullptr, inR = nullptr, inW = nullptr;
    if (!CreatePipe(&outR, &outW, &sa, 0) || !CreatePipe(&inR, &inW, &sa, 0)) { if (err) *err = tr("Falha ao criar o pipe do servidor."); return false; }
    SetHandleInformation(outR, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(inW, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOW si{};
    si.cb = sizeof si;
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdOutput = outW;
    si.hStdError = outW;
    si.hStdInput = inR;
    PROCESS_INFORMATION pi{};
    std::wstring cmd = L"\"" + hostExe().wstring() + L"\" --config \"" + hostCfg().wstring() + L"\"";
    std::wstring dir = lv::exeDir().wstring();
    BOOL ok = CreateProcessW(nullptr, cmd.data(), nullptr, nullptr, TRUE, CREATE_NO_WINDOW, nullptr, dir.c_str(), &si, &pi);
    CloseHandle(outW);
    CloseHandle(inR);
    if (!ok) {
        CloseHandle(outR);
        CloseHandle(inW);
        if (err) *err = trf("Não foi possível abrir o leonida-server.exe (erro {1}).", {std::to_string(GetLastError())});
        return false;
    }
    CloseHandle(pi.hThread);
    {
        std::lock_guard lk(H->m);
        H->log.clear();
        H->players.clear();
        H->proc = pi.hProcess;
        H->in = inW;
        H->port = HF.port;
        H->exitCode = -1;
    }
    H->running = true;
    H->pollStop = false;
    hostLog("> " + lv::narrow(cmd));
    H->reader = std::thread([outR, proc = pi.hProcess] {
        std::string buf;
        char tmp[4096];
        DWORD n = 0;
        while (ReadFile(outR, tmp, sizeof tmp, &n, nullptr) && n > 0) {
            buf.append(tmp, n);
            size_t p;
            while ((p = buf.find('\n')) != std::string::npos) {
                std::string l = buf.substr(0, p);
                if (!l.empty() && l.back() == '\r') l.pop_back();
                hostLog(l);
                buf.erase(0, p + 1);
            }
            wakeThrottled();
        }
        if (!buf.empty()) hostLog(buf);
        CloseHandle(outR);
        WaitForSingleObject(proc, 5000);
        DWORD code = 0;
        GetExitCodeProcess(proc, &code);
        {
            std::lock_guard lk(H->m);
            H->exitCode = (int)code;
            H->players.clear();
        }
        hostLog(trf("— servidor encerrado (código {1})", {std::to_string(code)}));
        H->running = false;
        wakeUi();
    });
    H->poller = std::thread([port = HF.port] {
        std::string url = "http://127.0.0.1:" + std::to_string(port) + "/players.json";
        while (!H->pollStop && H->running) {
            for (int i = 0; i < 20 && !H->pollStop && H->running; i++) std::this_thread::sleep_for(std::chrono::milliseconds(100));
            if (H->pollStop || !H->running) break;
            std::string body;
            try { body = lv::httpGetText(url, 1500, 1u << 20); } catch (...) { continue; }
            auto names = lv::parsePlayerNames(body);
            {
                std::lock_guard lk(H->m);
                H->players = names;
            }
            wakeUi();
        }
    });
    return true;
}

void hostSend(const std::string& line) {
    std::lock_guard lk(H->m);
    if (!H->in) return;
    std::string l = line + "\n";
    DWORD w = 0;
    WriteFile(H->in, l.data(), (DWORD)l.size(), &w, nullptr);
}

// Bloqueia até 4 s: rode fora da thread da interface.
void hostStop() {
    HANDLE proc, in;
    {
        std::lock_guard lk(H->m);
        proc = H->proc;
        in = H->in;
    }
    if (proc && H->running) {
        hostSend("quit");
        if (WaitForSingleObject(proc, 4000) != WAIT_OBJECT_0) {
            hostLog(tr("— não respondeu ao quit; encerrando o processo"));
            TerminateProcess(proc, 1);
            WaitForSingleObject(proc, 2000);
        }
    }
    hostJoinThreads();
    std::lock_guard lk(H->m);
    if (in) CloseHandle(in);
    if (proc) CloseHandle(proc);
    H->in = H->proc = nullptr;
    H->running = false;
}

std::atomic<bool> g_hostBusy{false};
void hostAsync(std::function<void()> fn) {
    if (g_hostBusy.exchange(true)) return;
    std::thread([fn] {
        fn();
        g_hostBusy = false;
        wakeUi();
    }).detach();
}

void pageHost(ImVec2 a, ImVec2 b) {
    if (!HF.loaded) hostLoadForm();
    ImDrawList* dl = ImGui::GetWindowDrawList();
    bool running = H->running, busy = g_hostBusy;
    float gap = s(18), leftW = std::min(s(440), (b.x - a.x) * 0.42f);

    textSpaced(dl, F.condXl, a, col::text, tr("MEU SERVIDOR"), s(1));
    text(dl, F.body, ImVec2(a.x, a.y + F.condXl->FontSize + s(4)), kSoft, tr("Um servidor 6M rodando neste PC. Seus amigos entram pelo seu IP e porta."));
    float top = a.y + F.condXl->FontSize + s(44);

    // ---- formulário
    ImVec2 fa(a.x, top), fb(a.x + leftW, b.y);
    panel(dl, fa, fb);
    float x = fa.x + s(22), w = leftW - s(44), y = fa.y + s(20);
    ImGui::BeginDisabled(running || busy);
    auto label = [&](const char* t) { text(dl, F.semiSmall, ImVec2(x, y), col::text, t); y += s(24); };
    label(tr("Nome do servidor"));
    input("##hname", tr("Meu servidor 6M"), HF.name, sizeof HF.name, ImVec2(x, y), w);
    y += s(54);
    float hw = (w - s(12)) / 2;
    text(dl, F.semiSmall, ImVec2(x, y), col::text, tr("Máx. jogadores"));
    text(dl, F.semiSmall, ImVec2(x + hw + s(12), y), col::text, tr("Porta (UDP e TCP)"));
    y += s(24);
    inputStyle(true);
    ImGui::SetCursorScreenPos(ImVec2(x, y));
    ImGui::SetNextItemWidth(hw);
    if (ImGui::InputInt("##hmax", &HF.maxPlayers, 1, 8)) HF.maxPlayers = std::clamp(HF.maxPlayers, 1, 64);
    ImGui::SetCursorScreenPos(ImVec2(x + hw + s(12), y));
    ImGui::SetNextItemWidth(hw);
    if (ImGui::InputInt("##hport", &HF.port, 0, 0)) HF.port = std::clamp(HF.port, 1024, 65535);
    inputStyle(false);
    y += s(54);
    label(tr("Senha (opcional)"));
    input("##hpass", tr("sem senha"), HF.pass, sizeof HF.pass, ImVec2(x, y), w);
    y += s(44);
    text(dl, F.sm, ImVec2(x, y), col::dim, tr("O servidor ainda não confere a senha: ela só fica salva."), w);
    y += s(30);
    label(tr("Recursos ligados"));
    float listBottom = fb.y - s(20);
    if (HF.res.empty()) {
        text(dl, F.sm, ImVec2(x, y), col::dim, tr("Nenhuma pasta em resources/ ao lado do 6M."), w);
    } else {
        ImGui::SetCursorScreenPos(ImVec2(x, y));
        ImGui::BeginChild("##hres", ImVec2(w, std::max(s(40), listBottom - y)), 0, ImGuiWindowFlags_NoBackground);
        ImDrawList* cl = ImGui::GetWindowDrawList();
        for (size_t i = 0; i < HF.res.size(); i++) {
            ImGui::PushID((int)i);
            bool v = HF.res[i].second;
            if (toggle(cl, "r", HF.res[i].first.c_str(), &v, ImGui::GetCursorScreenPos())) HF.res[i].second = v;
            ImGui::PopID();
            ImGui::Dummy(ImVec2(1, s(6)));
        }
        ImGui::EndChild();
    }
    ImGui::EndDisabled();

    // ---- estado + botões
    float rx = fb.x + gap, rw = b.x - rx;
    ImVec2 sa(rx, top), sb(b.x, top + s(96));
    panel(dl, sa, sb);
    std::vector<std::string> players, log;
    int exitCode;
    {
        std::lock_guard lk(H->m);
        players = H->players;
        log = H->log;
        exitCode = H->exitCode;
    }
    ImU32 dot = running ? col::cyan : exitCode > 0 ? col::bad : col::dim;
    dl->AddCircleFilled(ImVec2(sa.x + s(26), sa.y + s(34)), s(6), dot);
    std::string st = busy ? tr("AGUARDE…") : running ? tr("LIGADO") : tr("DESLIGADO");
    textSpaced(dl, F.condLg, ImVec2(sa.x + s(42), sa.y + s(34) - F.condLg->FontSize * 0.5f), col::text, st.c_str(), s(1));
    std::string sub = running ? "127.0.0.1:" + std::to_string(H->port) + "  ·  " + std::to_string(players.size()) + "/" +
                                    std::to_string(HF.maxPlayers) + tr(" jogadores")
                              : "leonida-server.exe · " + lv::pathStr(lv::exeDir());
    text(dl, F.sm, ImVec2(sa.x + s(24), sa.y + s(62)), kSoft, ellipsize(F.sm, sub, rw * 0.5f).c_str());

    float bh = s(46), by = sa.y + (s(96) - bh) / 2, bx = sb.x - s(24);
    auto place = [&](float bw) { bx -= bw; ImVec2 p(bx, by); bx -= s(10); return p; };
    if (!running) {
        if (flatButton(dl, "hstart", tr("Ligar servidor"), place(s(200)), ImVec2(s(200), bh), !busy)) {
            std::string err;
            if (!hostStart(&err)) A->error = err;
            else { A->error.clear(); showToast(tr("Servidor ligando…")); }
        }
    } else {
        if (flatButton(dl, "hjoin", tr("Entrar"), place(s(150)), ImVec2(s(150), bh), !busy && A->st == St::Ready)) {
            lv::ServerInfo si;
            si.host = "127.0.0.1";
            si.port = H->port;
            si.name = HF.name;
            si.maxPlayers = HF.maxPlayers;
            play(si);
        }
        if (button(dl, "hrestart", tr("Reiniciar"), place(s(130)), ImVec2(s(130), bh), Btn::Secondary, !busy, iconRefresh))
            hostAsync([] {
                hostStop();
                std::string err;
                if (!hostStart(&err)) hostLog(tr("erro: ") + err);
            });
        if (button(dl, "hstop", tr("Parar"), place(s(110)), ImVec2(s(110), bh), Btn::Secondary, !busy)) hostAsync(hostStop);
    }

    // ---- jogadores
    float midY = sb.y + gap;
    float pw = std::min(s(280), rw * 0.34f);
    ImVec2 pa(b.x - pw, midY), pb(b.x, b.y);
    panel(dl, pa, pb);
    textSpaced(dl, F.condMd, ImVec2(pa.x + s(20), pa.y + s(18)), kSofter, tr("JOGADORES"), s(1));
    float py = pa.y + s(18) + F.condMd->FontSize + s(14);
    if (players.empty())
        text(dl, F.sm, ImVec2(pa.x + s(20), py), col::dim, running ? tr("Ninguém conectado ainda.") : tr("Servidor desligado."), pw - s(40));
    for (auto& n : players) {
        if (py > pb.y - s(30)) break;
        dl->AddCircleFilled(ImVec2(pa.x + s(24), py + s(9)), s(3.5f), kAccent);
        text(dl, F.sm, ImVec2(pa.x + s(36), py), col::text, ellipsize(F.sm, n, pw - s(56)).c_str());
        py += s(26);
    }

    // ---- log
    ImVec2 la(rx, midY), lb(pa.x - gap, b.y);
    panel(dl, la, lb);
    textSpaced(dl, F.condMd, ImVec2(la.x + s(20), la.y + s(18)), kSofter, tr("LOG DO SERVIDOR"), s(1));
    float ly = la.y + s(18) + F.condMd->FontSize + s(12);
    ImGui::SetCursorScreenPos(ImVec2(la.x + s(20), ly));
    ImGui::BeginChild("##hlog", ImVec2(lb.x - la.x - s(40), lb.y - ly - s(running ? 72 : 16)), 0, ImGuiWindowFlags_NoBackground);
    ImGui::PushFont(F.sm);
    ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(kSoft));
    bool atEnd = ImGui::GetScrollY() >= ImGui::GetScrollMaxY() - 4;
    for (auto& l : log) ImGui::TextUnformatted(l.c_str());
    if (log.empty()) ImGui::TextDisabled(tr("Ligue o servidor para ver o log aqui."));
    if (atEnd) ImGui::SetScrollHereY(1.f);
    ImGui::PopStyleColor();
    ImGui::PopFont();
    ImGui::EndChild();
    // console do servidor (status, say, kick, ensure…)
    static char cmd[160]{};
    if (running) {
        float iw = lb.x - la.x - s(40);
        if (input("##hcmd", tr("Comando do servidor (status, say, kick…) + Enter"), cmd, sizeof cmd, ImVec2(la.x + s(20), lb.y - s(56)), iw) && cmd[0]) {
            hostLog("> " + std::string(cmd));
            hostSend(cmd);
            cmd[0] = 0;
            ImGui::SetKeyboardFocusHere(-1);
        }
    }
}

void pathBox(ImDrawList* dl, ImVec2 a, float w, const std::string& p, const char* empty) {
    ImVec2 b(a.x + w, a.y + s(40));
    dl->AddRectFilled(a, b, IM_COL32(7, 6, 5, 150), s(4));
    iconFolder(dl, ImVec2(a.x + s(20), a.y + s(20)), s(15), kSofter);
    std::string t = p.empty() ? empty : ellipsize(F.sm, p, w - s(48));
    text(dl, F.sm, ImVec2(a.x + s(38), a.y + (s(40) - textSize(F.sm, "A").y) * 0.5f), p.empty() ? col::dim : col::text, t.c_str());
}

// ---- chat de voz

void saveVoice() {
    A->voice.clamp();
    if (!A->voice.save(A->voicePath)) showToast(tr("Não consegui salvar a configuração de voz"));
}

void loadDevices() {
    std::string err;
    if (!lvvoice::Audio::listDevices(A->inputs, A->outputs, &err)) A->audioError = err;
    A->devicesLoaded = true;
}

// liga o microfone só enquanto a tela de Configurações está aberta (medidor e teste)
void updateAudio(bool wanted) {
    if (!A->audio) A->audio = std::make_unique<lvvoice::Audio>();
    auto& au = *A->audio;
    bool want = wanted && A->voice.enabled;
    if (!want) {
        if (au.capturing() || au.playing()) au.stop();
        A->micTest = false;
        au.loopback = false;
        return;
    }
    bool needPlay = A->micTest;
    if ((!au.capturing() || au.playing() != needPlay) && now() >= A->audioRetryAt) {
        A->audioRetryAt = now() + 3.0;
        std::string err;
        au.loopback = needPlay;
        if (!au.start(A->voice.inputDevice, A->voice.outputDevice, true, needPlay, &err)) A->audioError = err;
        else A->audioError.clear();
    }
    au.loopbackGain = A->voice.micVolume;
    while (au.available() > 0) { // o launcher só mede o nível; descarta as amostras
        float tmp[1024];
        au.read(tmp, 1024);
    }
    g_anim = true; // medidor anima
}

bool slider(ImDrawList* dl, const char* id, ImVec2 a, float w, float* v, float lo, float hi) {
    ImGui::PushID(id);
    bool hov;
    hit("##s", a, ImVec2(a.x + w, a.y + s(24)), &hov);
    bool changed = false;
    if (ImGui::IsItemActive()) {
        float t = std::clamp((ImGui::GetIO().MousePos.x - a.x) / w, 0.f, 1.f);
        float nv = lo + (hi - lo) * t;
        if (nv != *v) *v = nv, changed = true;
    }
    bool done = ImGui::IsItemDeactivated();
    ImGui::PopID();
    float t = std::clamp((*v - lo) / (hi - lo), 0.f, 1.f), cy = a.y + s(12);
    dl->AddRectFilled(ImVec2(a.x, cy - s(3)), ImVec2(a.x + w, cy + s(3)), col::panel2, s(3));
    gradRect(dl, ImVec2(a.x, cy - s(3)), ImVec2(a.x + w * t, cy + s(3)), col::pink, col::orange, s(3));
    dl->AddCircleFilled(ImVec2(a.x + w * t, cy), s(hov ? 9 : 8), IM_COL32_WHITE);
    dl->AddCircle(ImVec2(a.x + w * t, cy), s(hov ? 9 : 8), col::pink, 0, s(2));
    (void)changed;
    return done; // salva ao soltar
}

void keyBind(ImDrawList* dl, const char* id, const char* label, int which, int* vk, ImVec2 a, float w) {
    text(dl, F.sm, a, col::muted, label);
    bool waiting = A->binding == which;
    std::string t = waiting ? tr("Aperte uma tecla…") : lvvoice::keyName(*vk);
    if (button(dl, id, t.c_str(), ImVec2(a.x, a.y + s(20)), ImVec2(w, s(36)), waiting ? Btn::Primary : Btn::Secondary, true)) {
        A->binding = waiting ? 0 : which;
        for (int k = 0; k < 256; k++) A->keyWasDown[k] = (GetAsyncKeyState(k) & 0x8000) != 0; // ignora o clique atual
    }
}

void pollKeyBind() {
    if (!A->binding) return;
    g_anim = true;
    for (int k = 2; k < 255; k++) { // 1 = clique esquerdo (é o que abriu a captura)
        bool down = (GetAsyncKeyState(k) & 0x8000) != 0;
        bool wasDown = A->keyWasDown[k];
        A->keyWasDown[k] = down;
        if (!down || wasDown) continue;
        if (k == 0x10 || k == 0x11 || k == 0x12) continue; // espera o lado (esquerdo/direito)
        int* target = A->binding == 1 ? &A->voice.pttKey : A->binding == 2 ? &A->voice.rangeKey : &A->voice.muteKey;
        if (k == VK_ESCAPE) { A->binding = 0; return; }
        *target = (k == VK_DELETE || k == VK_BACK) && A->binding == 3 ? 0 : k;
        A->binding = 0;
        saveVoice();
        return;
    }
}

bool deviceCombo(const char* id, const char* label, std::string* sel, const std::vector<lvvoice::AudioDevice>& list, ImVec2 a, float w) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    text(dl, F.sm, a, col::muted, label);
    ImGui::SetCursorScreenPos(ImVec2(a.x, a.y + s(20)));
    ImGui::SetNextItemWidth(w);
    inputStyle(true);
    ImGui::PushStyleColor(ImGuiCol_Button, ImGui::ColorConvertU32ToFloat4(col::panel2));
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImGui::ColorConvertU32ToFloat4(col::hover));
    ImGui::PushStyleColor(ImGuiCol_Header, ImGui::ColorConvertU32ToFloat4(alpha(col::pink, 0.35f)));
    ImGui::PushStyleColor(ImGuiCol_HeaderHovered, ImGui::ColorConvertU32ToFloat4(alpha(col::pink, 0.22f)));
    ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(s(6), s(6)));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(s(8), s(8)));
    ImGui::PushFont(F.sm);
    std::string cur = sel->empty() ? tr("Padrão do Windows") : *sel;
    bool changed = false;
    if (ImGui::BeginCombo(id, cur.c_str())) {
        if (ImGui::Selectable(tr("Padrão do Windows"), sel->empty())) *sel = "", changed = true;
        for (auto& d : list) {
            std::string n = d.name + (d.isDefault ? tr("  (padrão)") : "");
            if (ImGui::Selectable(n.c_str(), *sel == d.name)) *sel = d.name, changed = true;
        }
        ImGui::EndCombo();
    }
    ImGui::PopFont();
    ImGui::PopStyleVar(2);
    ImGui::PopStyleColor(4);
    inputStyle(false);
    return changed;
}

void micIcon(ImDrawList* dl, ImVec2 c, float z, ImU32 col) { iconMic(dl, c, z, col); }

void voiceCard(ImDrawList* dl, ImVec2 p, float cw, float h) {
    auto& v = A->voice;
    float y = settingsCard(dl, p, cw, h, micIcon, col::cyan, tr("Chat de voz (proximidade 3D)"),
                           tr("Você ouve quem está perto, mais alto quanto mais perto, do lado em que a pessoa está."));
    float x = p.x + s(24), w = cw - s(48);
    bool en = v.enabled;
    if (toggle(dl, "venabled", tr("Ativar o chat de voz"), &en, ImVec2(x, y))) { v.enabled = en; saveVoice(); }
    if (!A->audioError.empty()) text(dl, F.sm, ImVec2(x + s(250), y + s(4)), col::bad, ellipsize(F.sm, A->audioError, w - s(250)).c_str());
    y += s(40);
    // modo
    text(dl, F.sm, ImVec2(x, y), col::muted, tr("Modo de transmissão"));
    if (pill(dl, "vptt", tr("Pressionar para falar"), -1, ImVec2(x, y + s(20)), v.pushToTalk)) { v.pushToTalk = true; saveVoice(); }
    float p1 = textSize(F.semiSmall, tr("Pressionar para falar")).x + s(28) + s(10);
    if (pill(dl, "vauto", tr("Automático (detecção de voz)"), -1, ImVec2(x + p1, y + s(20)), !v.pushToTalk)) { v.pushToTalk = false; saveVoice(); }
    y += s(68);
    // teclas
    float kw = std::min(s(170), (w - s(24)) / 3);
    keyBind(dl, "kptt", tr("Falar (segurar)"), 1, &v.pttKey, ImVec2(x, y), kw);
    keyBind(dl, "krange", tr("Trocar alcance"), 2, &v.rangeKey, ImVec2(x + kw + s(12), y), kw);
    keyBind(dl, "kmute", tr("Mutar microfone"), 3, &v.muteKey, ImVec2(x + (kw + s(12)) * 2, y), kw);
    y += s(70);
    if (A->binding) text(dl, F.sm, ImVec2(x, y - s(8)), col::yellow, tr("Esc cancela · Delete tira o atalho de mutar"));
    y += s(8);
    // dispositivos
    float dw = std::min((w - s(12)) / 2, s(330));
    if (deviceCombo("##vin", tr("Microfone (entrada)"), &v.inputDevice, A->inputs, ImVec2(x, y), dw)) { saveVoice(); A->audio->stop(); A->audioRetryAt = 0; }
    if (deviceCombo("##vout", tr("Saída de som"), &v.outputDevice, A->outputs, ImVec2(x + dw + s(12), y), dw)) { saveVoice(); A->audio->stop(); A->audioRetryAt = 0; }
    y += s(78);
    // volumes
    float sw = std::min((w - s(24)) / 2, s(320));
    char b1[64], b2[64];
    snprintf(b1, sizeof b1, tr("Volume do microfone: %d%%"), (int)std::lround(v.micVolume * 100));
    snprintf(b2, sizeof b2, tr("Volume das vozes: %d%%"), (int)std::lround(v.outputVolume * 100));
    text(dl, F.sm, ImVec2(x, y), col::muted, b1);
    text(dl, F.sm, ImVec2(x + sw + s(24), y), col::muted, b2);
    if (slider(dl, "vmic", ImVec2(x, y + s(22)), sw, &v.micVolume, 0.f, 2.f)) saveVoice();
    if (slider(dl, "vout", ImVec2(x + sw + s(24), y + s(22)), sw, &v.outputVolume, 0.f, 2.f)) saveVoice();
    y += s(64);
    // medidor + sensibilidade
    char b3[96];
    snprintf(b3, sizeof b3, v.pushToTalk ? tr("Nível do microfone") : tr("Nível do microfone · sensibilidade %.0f dB (arraste a marca)"), v.vadDb);
    text(dl, F.sm, ImVec2(x, y), col::muted, b3);
    {
        ImVec2 ma(x, y + s(22)), mb(x + w, y + s(40));
        float lvl = A->audio && A->audio->capturing() ? A->audio->inputDb() + 20.f * std::log10(std::max(v.micVolume, 0.01f)) : -100.f;
        auto tx = [&](float db) { return ma.x + (mb.x - ma.x) * std::clamp((db + 80.f) / 80.f, 0.f, 1.f); };
        dl->AddRectFilled(ma, mb, col::panel2, s(6));
        bool open = v.pushToTalk ? lvl > -60.f : lvl > v.vadDb;
        if (lvl > -80.f) gradRect(dl, ma, ImVec2(tx(lvl), mb.y), open ? col::cyan : col::dim, open ? col::pink : col::muted, s(6));
        if (!v.pushToTalk) {
            float mx = tx(v.vadDb);
            dl->AddRectFilled(ImVec2(mx - s(2), ma.y - s(4)), ImVec2(mx + s(2), mb.y + s(4)), col::yellow, s(2));
            ImGui::PushID("vad");
            hit("##m", ImVec2(ma.x, ma.y - s(6)), ImVec2(mb.x, mb.y + s(6)));
            if (ImGui::IsItemActive()) v.vadDb = std::clamp((ImGui::GetIO().MousePos.x - ma.x) / (mb.x - ma.x) * 80.f - 80.f, -80.f, -5.f);
            if (ImGui::IsItemDeactivated()) saveVoice();
            ImGui::PopID();
        }
        if (!(A->audio && A->audio->capturing()))
            text(dl, F.tiny, ImVec2(ma.x + s(10), ma.y + s(3)), col::dim,
                 !v.enabled ? tr("chat de voz desligado") : A->audioError.empty() ? tr("abrindo o microfone…") : tr("microfone indisponível (confira a entrada escolhida)"));
    }
    y += s(58);
    // mutar / ensurdecer
    bool mm = v.micMuted, df = v.deafened;
    if (toggle(dl, "vmute", tr("Desativar microfone"), &mm, ImVec2(x, y))) { v.micMuted = mm; saveVoice(); }
    if (toggle(dl, "vdeaf", tr("Desativar som (não ouvir ninguém)"), &df, ImVec2(x + s(230), y))) { v.deafened = df; saveVoice(); }
    y += s(40);
    if (button(dl, "vtest", A->micTest ? tr("Parar teste") : tr("Testar microfone"), ImVec2(x, y), ImVec2(s(180), s(38)), A->micTest ? Btn::Primary : Btn::Secondary,
               v.enabled))
        A->micTest = !A->micTest;
    if (button(dl, "vdev", tr("Atualizar dispositivos"), ImVec2(x + s(190), y), ImVec2(s(200), s(38)), Btn::Secondary, true, iconRefresh)) {
        loadDevices();
        A->audio->stop();
    }
    text(dl, F.sm, ImVec2(x, y + s(50)), col::dim,
         ellipsize(F.sm, A->micTest ? tr("Fale: você deve se ouvir na saída escolhida (use fone para não dar eco).")
                                    : tr("As mudanças valem na hora, mesmo com o jogo aberto."), w).c_str());
}

void pageSettings(ImVec2 a, ImVec2 b) {
    ImGui::SetCursorScreenPos(a);
    ImGui::BeginChild("settings", ImVec2(b.x - a.x, b.y - a.y), 0, ImGuiWindowFlags_NoBackground);
    ImDrawList* dl = ImGui::GetWindowDrawList();
    ImVec2 o = ImGui::GetCursorScreenPos();
    float w = ImGui::GetContentRegionAvail().x - s(10);
    bool two = w > s(980);
    float gap = s(18), cw = two ? (w - gap) * 0.5f : w;
    float y = o.y;
    textSpaced(dl, F.condXl, ImVec2(o.x, y), col::text, tr("CONFIGURAÇÕES"), s(1));
    text(dl, F.body, ImVec2(o.x, y + F.condXl->FontSize + s(4)), kSoft, tr("Jogador, pasta do GTA VI, cliente online e preferências do 6M."));
    y += F.condXl->FontSize + s(44);

    float colY[2] = {y, y};
    auto place = [&](float h) -> ImVec2 {
        int c = two && colY[1] < colY[0] ? 1 : 0;
        ImVec2 p(o.x + c * (cw + gap), colY[c]);
        colY[c] += h + gap;
        return p;
    };

    // perfil
    {
        float h = s(196);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconUsers, col::pink, tr("Perfil"), tr("Como você aparece para os outros jogadores."));
        text(dl, F.semiSmall, ImVec2(p.x + s(24), y2), col::text, tr("Nome de jogador"));
        if (A->focusPlayer) { ImGui::SetKeyboardFocusHere(); A->focusPlayer = false; }
        input("##player", tr("Seu nome no online"), A->player, 21, ImVec2(p.x + s(24), y2 + s(24)), std::min(s(360), cw - s(48)));
        if (ImGui::IsItemEdited()) A->set.player = A->player;
        if (ImGui::IsItemDeactivated()) A->set.save();
        bool valid = !lv::sanitizePlayer(A->player).empty() && lv::sanitizePlayer(A->player) == std::string(A->player);
        float vy = y2 + s(80);
        if (valid) iconCheck(dl, ImVec2(p.x + s(32), vy + s(8)), s(14), col::cyan);
        else iconWarn(dl, ImVec2(p.x + s(32), vy + s(8)), s(14), col::yellow);
        text(dl, F.sm, ImVec2(p.x + s(46), vy), valid ? col::muted : col::yellow,
             valid ? tr("Nome válido.") : tr("Use 3 a 20 caracteres: letras, números, espaço, - e _."));
    }
    // jogo original
    {
        float h = s(262);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconShield, A->gameOk == 1 ? col::cyan : A->gameOk == 2 ? col::bad : col::muted,
                                tr("GTA VI (jogo original)"), tr("Obrigatório: o online só abre com o jogo instalado e íntegro."));
        text(dl, F.semiSmall, ImVec2(p.x + s(24), y2), col::text, tr("Pasta de instalação"));
        pathBox(dl, ImVec2(p.x + s(24), y2 + s(24)), cw - s(48), A->set.gamePath, tr("Não definida (escolha em Localizar)"));
        float by = y2 + s(76);
        if (button(dl, "locate", tr("Localizar"), ImVec2(p.x + s(24), by), ImVec2(s(130), s(38)), Btn::Secondary, !A->busy, iconFolder))
            A->later.push_back(locateGame);
        if (button(dl, "verify", tr("Verificar arquivos"), ImVec2(p.x + s(164), by), ImVec2(s(176), s(38)), Btn::Secondary, !A->busy, iconRefresh))
            startJob([] { doRefresh(true); });
        std::string line = A->gameChip + (A->gameLine.empty() ? "" : "  ·  " + A->gameLine);
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(52)), A->gameOk == 2 ? col::bad : col::muted, ellipsize(F.sm, line, cw - s(48)).c_str());
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(72)), col::dim,
             ellipsize(F.sm, tr("Também pode ser definida em game.path no launcher.config.json."), cw - s(48)).c_str());
    }
    // cliente
    {
        float h = s(244);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconDownload, A->st == St::Ready ? col::cyan : col::orange, tr("Cliente 6M"),
                                tr("Arquivos baixados pelo launcher para o modo online."));
        text(dl, F.semiSmall, ImVec2(p.x + s(24), y2), col::text, tr("Pasta do cliente"));
        pathBox(dl, ImVec2(p.x + s(24), y2 + s(24)), cw - s(48), A->set.installDir, "—");
        float by = y2 + s(76);
        if (button(dl, "chdir", tr("Alterar"), ImVec2(p.x + s(24), by), ImVec2(s(110), s(38)), Btn::Secondary, !A->busy, iconFolder))
            A->later.push_back(chooseClientDir);
        if (button(dl, "opendir", tr("Abrir pasta"), ImVec2(p.x + s(144), by), ImVec2(s(130), s(38)), Btn::Secondary, true))
            A->later.push_back([d = A->set.installDir] { try { lv::createDirs(lv::u8path(d)); } catch (...) {} plat::openPath(lv::u8path(d)); });
        bool canRepair = !A->busy && A->manifest && (A->st == St::Ready || A->st == St::Repair || A->st == St::Update);
        if (button(dl, "repair", tr("Reparar arquivos"), ImVec2(p.x + s(284), by), ImVec2(s(160), s(38)), Btn::Secondary, canRepair, iconRefresh))
            startJob(doInstall);
        std::string v = A->manifest ? tr("Versão disponível: v") + A->manifest->version + " · " + lv::formatBytes((double)A->manifest->totalBytes())
                                    : tr("Versão disponível: —");
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(52)), col::muted, v.c_str());
    }
    // launcher
    {
        float h = s(272);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconGear, col::purple, "Launcher", tr("Preferências e arquivo de configuração."));
        bool v = A->set.closeOnPlay;
        if (toggle(dl, "closeplay", tr("Fechar o launcher ao iniciar o jogo"), &v, ImVec2(p.x + s(24), y2))) {
            A->set.closeOnPlay = v;
            A->set.save();
        }
        bool dv = A->set.showDiscord;
        if (toggle(dl, "showdiscord", tr("Mostrar no Discord o que estou jogando"), &dv, ImVec2(p.x + s(24), y2 + s(34)))) {
            A->set.showDiscord = dv;
            A->set.save();
        }
        if (A->cfg.discord.applicationId.empty())
            text(dl, F.sm, ImVec2(p.x + s(24) + s(330), y2 + s(38)), col::dim, tr("(defina discord.applicationId na config)"));
        else if (A->presence && A->presence->connected())
            text(dl, F.sm, ImVec2(p.x + s(24) + s(330), y2 + s(38)), col::cyan, tr("conectado ao Discord"));
        float by = y2 + s(76);
        if (button(dl, "opencfg", tr("Abrir launcher.config.json"), ImVec2(p.x + s(24), by), ImVec2(s(240), s(38)), Btn::Secondary, true))
            A->later.push_back([] { plat::openPath(A->cfgPath); });
        if (button(dl, "reloadsrv", tr("Atualizar servidores"), ImVec2(p.x + s(274), by), ImVec2(s(190), s(38)), Btn::Secondary, true, iconRefresh)) {
            pollNow();
            showToast(tr("Atualizando servidores…"));
        }
        std::string about = std::string("6M · Launcher ") + kVersion + " (C++ / DirectX 11)";
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(56)), col::muted, about.c_str());
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(76)), col::dim,
             ellipsize(F.sm, tr("Projeto independente. Não afiliado a nenhuma empresa de jogos."), cw - s(48)).c_str());
    }
    // chat de voz
    {
        if (!A->devicesLoaded) loadDevices();
        float h = s(600);
        ImVec2 p = place(h);
        voiceCard(dl, p, cw, h);
    }
    float endY = std::max(colY[0], colY[1]);
    ImGui::SetCursorScreenPos(ImVec2(o.x, endY));
    ImGui::Dummy(ImVec2(1, 1));
    ImGui::EndChild();
}

void firstRunModal() {
    if (A->wantFirstRun) {
        A->wantFirstRun = false;
        ImGui::OpenPopup("##firstrun");
    }
    ImVec2 W = ImGui::GetIO().DisplaySize;
    ImVec2 sz(s(540), s(372));
    ImGui::SetNextWindowPos(ImVec2((W.x - sz.x) * 0.5f, (W.y - sz.y) * 0.5f));
    ImGui::SetNextWindowSize(sz);
    ImGui::PushStyleColor(ImGuiCol_PopupBg, ImVec4(0, 0, 0, 0));
    ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(0, 0, 0, 0));
    bool open = ImGui::BeginPopupModal("##firstrun", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove);
    ImGui::PopStyleColor(2);
    if (!open) return;
    ImDrawList* dl = ImGui::GetWindowDrawList();
    ImVec2 a = ImGui::GetWindowPos(), b(a.x + sz.x, a.y + sz.y);
    dl->AddRectFilled(a, b, IM_COL32(16, 14, 11, 245), s(6));
    drawBackground(dl, a, ImVec2(b.x, a.y + s(120)), 0.45f, s(6), ImDrawFlags_RoundCornersTop);
    dl->AddRectFilledMultiColor(ImVec2(a.x, a.y + s(60)), ImVec2(b.x, a.y + s(120)), IM_COL32(16, 14, 11, 0), IM_COL32(16, 14, 11, 0),
                                IM_COL32(16, 14, 11, 245), IM_COL32(16, 14, 11, 245));
    float x = a.x + s(32), y = a.y + s(140);
    textSpaced(dl, F.condLg, ImVec2(x, y), col::text, tr("ONDE ESTÁ O GTA VI?"), s(1));
    y += s(40);
    std::string msg = trf("Para jogar online você precisa do GTA VI original instalado. Selecione a pasta de instalação do jogo (a que contém {1}).\nDá para mudar depois em Configurações ou no campo game.path do launcher.config.json.",
                          {A->gc ? A->gc->executable : std::string(tr("o executável"))});
    text(dl, F.body, ImVec2(x, y), kSoft, msg.c_str(), sz.x - s(64));
    float by = b.y - s(32) - s(48);
    if (button(dl, "pick", tr("Selecionar pasta"), ImVec2(x, by), ImVec2(s(220), s(48)), Btn::Primary, true, iconFolder)) {
        ImGui::CloseCurrentPopup();
        A->later.push_back(locateGame);
    }
    if (button(dl, "notnow", tr("Agora não"), ImVec2(x + s(232), by), ImVec2(s(140), s(48)), Btn::Ghost, true)) ImGui::CloseCurrentPopup();
    ImGui::EndPopup();
}

// Senha do servidor: perguntada ao clicar em Conectar quando o info.json diz "password": true.
// Fica só na memória (por servidor) e vai para o jogo pelo placeholder {password} de launchArgs.
void passwordModal() {
    if (A->wantPassword) {
        A->wantPassword = false;
        A->pwShow = false;
        ImGui::OpenPopup("##senha");
    }
    ImVec2 W = ImGui::GetIO().DisplaySize;
    ImVec2 sz(s(480), s(270));
    ImGui::SetNextWindowPos(ImVec2((W.x - sz.x) * 0.5f, (W.y - sz.y) * 0.5f));
    ImGui::SetNextWindowSize(sz);
    ImGui::PushStyleColor(ImGuiCol_PopupBg, ImVec4(0, 0, 0, 0));
    ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(0, 0, 0, 0));
    bool open = ImGui::BeginPopupModal("##senha", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove);
    ImGui::PopStyleColor(2);
    if (!open) return;
    ImDrawList* dl = ImGui::GetWindowDrawList();
    ImVec2 a = ImGui::GetWindowPos(), b(a.x + sz.x, a.y + sz.y);
    dl->AddRectFilled(a, b, IM_COL32(16, 14, 11, 245), s(6));
    dl->AddRect(a, b, alpha(col::pink, 0.5f), s(6));
    float x = a.x + s(28), y = a.y + s(26), w = sz.x - s(56);
    textSpaced(dl, F.condLg, ImVec2(x, y), col::text, tr("SENHA DO SERVIDOR"), s(1));
    y += s(40);
    text(dl, F.body, ImVec2(x, y), kSoft, ellipsize(F.body, trf("{1} pede senha para entrar.", {A->pwTarget.display()}), w).c_str());
    y += s(36);
    ImGui::SetCursorScreenPos(ImVec2(x, y));
    ImGui::SetNextItemWidth(w);
    inputStyle(true);
    if (ImGui::IsWindowAppearing()) ImGui::SetKeyboardFocusHere();
    bool enter = ImGui::InputTextWithHint("##pw", tr("Senha"), A->pwBuf, sizeof A->pwBuf,
                                          ImGuiInputTextFlags_EnterReturnsTrue | (A->pwShow ? 0 : ImGuiInputTextFlags_Password));
    inputStyle(false);
    y += s(52);
    bool show = A->pwShow;
    if (toggle(dl, "pwshow", tr("Mostrar senha"), &show, ImVec2(x, y))) A->pwShow = show;
    float by = b.y - s(26) - s(44);
    bool go = button(dl, "pwok", tr("Entrar"), ImVec2(x, by), ImVec2(s(180), s(44)), Btn::Primary, A->pwBuf[0] != 0) || (enter && A->pwBuf[0]);
    if (go) {
        A->passwords[A->pwTarget.key()] = A->pwBuf;
        memset(A->pwBuf, 0, sizeof A->pwBuf);
        ImGui::CloseCurrentPopup();
        lv::ServerInfo t = A->pwTarget;
        A->later.push_back([t] { std::lock_guard lk(A->m); play(t); });
    }
    if (button(dl, "pwcancel", tr("Cancelar"), ImVec2(x + s(192), by), ImVec2(s(140), s(44)), Btn::Ghost, true) ||
        ImGui::IsKeyPressed(ImGuiKey_Escape)) {
        memset(A->pwBuf, 0, sizeof A->pwBuf);
        ImGui::CloseCurrentPopup();
    }
    ImGui::EndPopup();
}

void updatePresence() {
    bool want = A->set.showDiscord && !A->cfg.discord.applicationId.empty();
    if (!want) { A->presence.reset(); return; }
    if (!A->presence) {
        A->presence = std::make_unique<lvdiscord::Presence>(A->cfg.discord.applicationId);
        A->menuSince = lvdiscord::unixNow();
    }
    // Jogo aberto (janela do vodka.exe): a presença é do cliente do jogo (multiplayer/crates/client/src/discord.rs,
    // mesmo app do Discord). O launcher limpa a sua e não escreve por cima enquanto o jogo roda (dois processos
    // mandando atividade do mesmo app fariam a presença piscar). Conferido a cada 2 s (EnumWindows é barato, mas não a cada quadro).
    static int64_t lastCheck = 0;
    static bool jogoAberto = false;
    int64_t agora = lvdiscord::unixNow();
    if (agora - lastCheck >= 2) {
        lastCheck = agora;
        bool antes = jogoAberto;
        jogoAberto = plat::gameRunning();
        if (antes && !jogoAberto) A->menuSince = agora; // voltou do jogo: "No launcher" conta de novo
    }
    if (jogoAberto) { A->presence->clear(); return; }
    lvdiscord::Activity a;
    a.largeImage = A->cfg.discord.largeImage;
    a.largeText = "multiSIX";
    a.details = tr("No launcher");
    a.buttons.push_back({"multisix.net", A->cfg.discord.downloadUrl.empty() ? std::string("https://multisix.net") : A->cfg.discord.downloadUrl});
    a.buttons.push_back({"Join the Discord", "https://discord.gg/T4jbvQJPBG"});
    a.startTime = A->menuSince;
    if (A->launching) { // conectando: até a janela do jogo aparecer (depois o cliente assume)
        a.details = tr("Abrindo o GTA VI…");
        a.state = A->launchTarget.name.empty() ? std::string("multiSIX") : A->launchTarget.name;
        if (a.state.size() > 120) a.state.resize(120);
        A->presence->set(a);
        return;
    }
    a.state = A->busy ? (A->progPhase == 3 ? tr("Baixando o cliente") : tr("Verificando o GTA VI"))
            : A->page == Page::Servers ? tr("Escolhendo servidor")
            : A->page == Page::Characters ? tr("Escolhendo personagem")
            : A->page == Page::Settings ? tr("Nas configurações")
            : A->page == Page::Host ? tr("Hospedando um servidor") : tr("Na tela inicial");
    A->presence->set(a);
}

void toastDraw(ImDrawList* dl, ImVec2 W) {
    if (A->toast.empty()) return;
    double left = A->toastUntil - now();
    if (left <= 0) { A->toast.clear(); return; }
    g_anim = true;
    float t = (float)std::min(1.0, std::min(left / 0.25, (2.2 - left) / 0.2));
    ImVec2 ts = textSize(F.semiSmall, A->toast.c_str());
    float w = ts.x + s(52), h = s(42);
    ImVec2 a((W.x - w) * 0.5f, W.y - s(kStatus) - s(24) - h + (1 - t) * s(10)), b(a.x + w, a.y + h);
    dl->AddRectFilled(a, b, alpha(IM_COL32(16, 14, 11, 240), t), s(4));
    dl->AddRectFilled(a, ImVec2(a.x + s(3), b.y), alpha(kAccent, t), s(2), ImDrawFlags_RoundCornersLeft);
    iconCheck(dl, ImVec2(a.x + s(22), a.y + h * 0.5f), s(14), alpha(kAccent, t));
    text(dl, F.semiSmall, ImVec2(a.x + s(36), a.y + (h - ts.y) * 0.5f), alpha(col::text, t), A->toast.c_str());
}

// ================================================================== console F8 (igual ao FiveM)

art::F8Console g_con;

void consoleCommand(const std::string& line) {
    std::string cmd = line.substr(0, line.find(' '));
    std::string arg = line.find(' ') == std::string::npos ? "" : line.substr(line.find(' ') + 1);
    for (auto& ch : cmd) ch = (char)tolower((unsigned char)ch);
    if (cmd == "connect") {
        if (arg.empty()) return g_con.print(tr("uso: connect ip[:porta]   (ex.: connect 26.12.34.56:30120)"), col::bad);
        snprintf(A->direct, sizeof A->direct, "%s", arg.c_str());
        A->error.clear();
        connectDirect();
        if (!A->error.empty()) g_con.print(tr("erro: ") + A->error, col::bad);
        else g_con.print(tr("abrindo o jogo e conectando em ") + arg + "…", col::cyan);
    } else if (cmd == "name" || cmd == "nome") {
        std::string n = lv::sanitizePlayer(arg);
        if (n.empty()) return g_con.print(tr("uso: name <seu nome> (3 a 20 letras, números, espaço, - ou _)"), col::bad);
        A->set.player = n;
        snprintf(A->player, sizeof A->player, "%s", n.c_str());
        A->set.save();
        g_con.print(tr("nome de jogador: ") + n, col::cyan);
    } else if (cmd == "servers" || cmd == "list") {
        if (A->rows.empty()) g_con.print(tr("nenhum servidor na lista"), col::muted);
        for (auto& r : A->rows)
            g_con.print(r.info.key() + "  " + r.info.display() +
                            (r.online == 1 ? "  · " + std::to_string(r.info.players) + "/" + std::to_string(r.info.maxPlayers) + " · " + std::to_string(r.ms) + " ms"
                                           : r.online == 0 ? "  · offline" : ""),
                        r.online == 0 ? col::muted : col::text);
    } else if (cmd == "refresh") {
        startJob([] { doRefresh(true); });
        g_con.print(tr("verificando o jogo e atualizando a lista…"), col::muted);
    } else if (cmd == "status") {
        g_con.print(A->status + (A->gameLine.empty() ? "" : " · " + A->gameLine));
    } else if (cmd == "quit" || cmd == "exit") {
        plat::close();
    } else if (cmd == "help" || cmd == "ajuda") {
        g_con.print(tr("connect <ip:porta>   abre o jogo já conectado nesse servidor (porta padrão 30120)"));
        g_con.print(tr("name <nome>          muda seu nome de jogador"));
        g_con.print("servers · refresh · status · clear · quit");
        g_con.print(tr("Comandos dos scripts (car, dv, pos…) são digitados no F8 do jogo, depois de entrar no servidor."), col::muted);
    } else {
        g_con.print(trf("comando desconhecido: {1} (digite help)", {cmd}), col::bad);
    }
}

// Prepara o console (usado pelo F8 do ImGui e pelo console da interface HTML) uma única vez.
void consoleInit() {
    if (g_con.onCommand) return;
    g_con.onCommand = consoleCommand;
    g_con.print(tr("6M — console (F8). Digite help."), col::pink);
}

// Linha digitada no console da interface HTML: mesmo caminho do F8 (eco, `clear`, comandos).
void consoleLine(std::string line) {
    consoleInit();
    while (!line.empty() && (line.back() == ' ' || line.back() == '\r' || line.back() == '\n')) line.pop_back();
    while (!line.empty() && line.front() == ' ') line.erase(0, 1);
    if (line.empty() || line.size() > 400) return;
    g_con.print("> " + line, col::cyan);
    if (line == "clear" || line == "cls") g_con.clear();
    else consoleCommand(line);
}

void setupStyle() {
    ImGuiStyle& st = ImGui::GetStyle();
    st = ImGuiStyle();
    ImGui::StyleColorsDark(&st);
    st.WindowPadding = ImVec2(0, 0);
    st.WindowBorderSize = 0;
    st.ChildBorderSize = 0;
    st.PopupBorderSize = 1;
    st.PopupRounding = 12;
    st.ItemSpacing = ImVec2(0, 0);
    st.ScrollbarSize = 8;
    st.ScrollbarRounding = 8;
    st.FrameRounding = 10;
    st.WindowRounding = 0;
    st.AntiAliasedFill = st.AntiAliasedLines = true;
    st.WindowPadding = ImVec2(0, 0);
    auto c = [](ImU32 v) { return ImGui::ColorConvertU32ToFloat4(v); };
    ImVec4* k = st.Colors;
    k[ImGuiCol_WindowBg] = c(col::bg);
    k[ImGuiCol_ChildBg] = ImVec4(0, 0, 0, 0);
    k[ImGuiCol_PopupBg] = c(col::panel2);
    k[ImGuiCol_Border] = c(col::border);
    k[ImGuiCol_Text] = c(col::text);
    k[ImGuiCol_TextDisabled] = c(col::dim);
    k[ImGuiCol_TextSelectedBg] = c(alpha(col::pink, 0.35f));
    k[ImGuiCol_ScrollbarBg] = ImVec4(0, 0, 0, 0);
    k[ImGuiCol_ScrollbarGrab] = c(col::border);
    k[ImGuiCol_ScrollbarGrabHovered] = c(alpha(col::pink, 0.6f));
    k[ImGuiCol_ScrollbarGrabActive] = c(col::pink);
    k[ImGuiCol_ModalWindowDimBg] = ImVec4(0.03f, 0.025f, 0.02f, 0.78f);
    k[ImGuiCol_NavHighlight] = c(alpha(col::cyan, 0.6f));
    st.ScaleAllSizes(art::S);
    st.ItemSpacing = ImVec2(0, 0);
}

// sixm.ini do jogo (definidos mais abaixo, na parte da interface HTML)
std::string iniGet(const std::string& key);
bool iniSet(const std::string& key, const std::string& val);

} // namespace

// ================================================================== API

void init(const std::string& autoConnect, bool updated) {
    lv::cleanupSelfUpdate();
    A = new App();
    A->autoConnect = autoConnect;
    A->updatedForServer = updated;
    H = new HostState();
    A->cfgPath = lv::exeDir() / L"launcher.config.json";
    A->cfg = lv::LauncherConfig::load(A->cfgPath, &A->cfgError);
    A->set = lv::UserSettings::load();
    lv::setLang(lv::parseLang(A->set.language));
    if (A->cfg.launchArgs.empty())
        A->cfg.launchArgs = {"-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}", "-password", "{password}", "-charname", "{charactername}", "-vodka", "{launcherdir}\\jogo"};
    for (auto& s : A->cfg.servers) A->rows.push_back({s});
    A->selKey = A->set.lastServer;
    snprintf(A->player, sizeof A->player, "%s", A->set.player.c_str());
    A->voicePath = lvvoice::Settings::defaultPath();
    if (!A->voice.load(A->voicePath)) A->voice.save(A->voicePath); // cria com os padrões
    charsLoad();
    A->license = lvnet::loadOrCreateLicense(lv::appDataDir() / L"LeonidaVIOnline" / L"license.key");
    if (!A->cfgError.empty()) A->error = A->cfgError;
    setupStyle();
    std::string cfgErr = A->cfgError;
    startJob([cfgErr] {
        doRefresh(false);
        if (!cfgErr.empty()) {
            std::lock_guard lk(A->m);
            if (A->error.empty()) A->error = cfgErr;
        }
    });
    A->poller = std::thread(pollerLoop);
    // o jogo (cliente 6M) lê o idioma do sixm.ini (chave idioma = en|pt|fr)
    std::string code = lv::langCode();
    A->later.push_back([code] { if (iniGet("idioma") != code) iniSet("idioma", code); });
}

void frame() {
    std::unique_lock lk(A->m);
    g_anim = false;
    plat::beginNoDrag();
    ImGuiIO& io = ImGui::GetIO();
    ImVec2 W = io.DisplaySize;
    ImGui::SetNextWindowPos(ImVec2(0, 0));
    ImGui::SetNextWindowSize(W);
    ImGui::Begin("##root", nullptr,
                 ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoBringToFrontOnFocus |
                     ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoScrollWithMouse | ImGuiWindowFlags_NoNav |
                     ImGuiWindowFlags_NoBackground);
    ImDrawList* dl = ImGui::GetWindowDrawList();
    if (!A->autoConnect.empty() && A->st == St::Ready && !A->jobRunning && !A->launching) { // --connect
        snprintf(A->direct, sizeof A->direct, "%s", A->autoConnect.c_str());
        A->autoConnect.clear();
        A->later.push_back([] { std::lock_guard lk2(A->m); connectDirect(); });
    }
    if (A->page == Page::Loading) A->page = Page::Home; // página de carregamento removida de vez
    if (false) {
        pageLoading(dl, W);
        toastDraw(ImGui::GetForegroundDrawList(), W);
        ImGui::End();
        return;
    }
    drawBackground(dl, ImVec2(0, 0), W, 0.5f);
    // as outras páginas têm listas e textos longos: fundo mais escuro para ler bem
    dl->AddRectFilled(ImVec2(0, 0), W, A->page == Page::Home ? IM_COL32(12, 10, 8, 97) : IM_COL32(12, 10, 8, 150));

    header(dl, W);
    ImVec2 ca(s(kPad), s(kHeader) + s(20)), cb(W.x - s(kPad), W.y - s(kStatus) - s(20));
    if (!A->error.empty()) ca.y += errorBanner(dl, ca, cb.x) + s(16);
    switch (A->page) {
    case Page::Home: pageHome(ca, cb); break;
    case Page::Servers: pageServers(dl, ca, cb); break;
    case Page::Characters: pageCharacters(ca, cb); break;
    case Page::Settings: pageSettings(ca, cb); break;
    case Page::Host: pageHost(ca, cb); break;
    case Page::Loading: break;
    }
    statusBar(dl, W);
    pollKeyBind();
    updateAudio(A->page == Page::Settings);
    updatePresence();
    toastDraw(ImGui::GetForegroundDrawList(), W);
    if (!g_web) {
        firstRunModal();
        passwordModal();
    }
    ImGui::End();
    consoleInit();
    if (g_con.draw(W)) g_anim = true;
}

void afterFrame() {
    std::vector<std::function<void()>> todo;
    {
        std::lock_guard lk(A->m);
        todo.swap(A->later);
    }
    for (auto& f : todo) f();
}

bool animating() { return g_anim; }
void rescale() { setupStyle(); }
float headerHeight() { return s(kHeader); }
const char* windowTitle() { return "6M"; }

void shutdown() {
    if (!A) return;
    A->stopping = true;
    A->cancel = true;
    A->pollCv.notify_all();
    A->presence.reset();
    A->audio.reset();
    if (H) hostStop(); // não deixa o leonida-server.exe órfão e sem janela
    if (A->poller.joinable()) A->poller.join();
    if (A->job.joinable()) A->job.join();
    std::lock_guard lk(A->m);
    A->set.save();
}


// ================================================================== interface HTML (webui)

namespace {
using njson = nlohmann::json;
std::string g_webGoto; // a página HTML deve abrir esta tela ("settings:conta", "servers")
bool g_webFocusName = false;
uint64_t g_iniAt = 0;

fs::path sixmIniPath() {
    fs::path v = lv::findVodkaDir(lv::exeDir(), lv::localAppDataDir());
    return v.empty() ? fs::path() : v / L"mods" / L"sixm.ini";
}
std::string iniGet(const std::string& key) {
    fs::path p = sixmIniPath();
    if (p.empty()) return {};
    std::string t;
    try { t = lv::readFileText(p); } catch (...) { return {}; }
    size_t pos = 0;
    while (pos < t.size()) {
        size_t e = t.find('\n', pos);
        std::string line = t.substr(pos, e == std::string::npos ? std::string::npos : e - pos);
        pos = e == std::string::npos ? t.size() : e + 1;
        size_t k = line.find_first_not_of(" \t");
        if (k == std::string::npos || line[k] == '#' || line[k] == ';') continue;
        size_t eq = line.find('=');
        if (eq == std::string::npos) continue;
        auto trim = [](std::string x) { x.erase(0, x.find_first_not_of(" \t\r")); x.erase(x.find_last_not_of(" \t\r") + 1); return x; };
        if (trim(line.substr(0, eq)) == key) return trim(line.substr(eq + 1));
    }
    return {};
}
bool iniSet(const std::string& key, const std::string& val) {
    fs::path p = sixmIniPath();
    if (p.empty()) return false;
    std::string t;
    try { t = lv::readFileText(p); } catch (...) {}
    std::string out;
    bool done = false;
    size_t pos = 0;
    while (pos < t.size()) {
        size_t e = t.find('\n', pos);
        std::string line = t.substr(pos, e == std::string::npos ? std::string::npos : e - pos);
        pos = e == std::string::npos ? t.size() : e + 1;
        size_t eq = line.find('=');
        std::string k = eq == std::string::npos ? "" : line.substr(0, eq);
        k.erase(0, k.find_first_not_of(" \t"));
        k.erase(k.find_last_not_of(" \t") + 1);
        if (!done && k == key && line.find_first_not_of(" \t") != std::string::npos && line[line.find_first_not_of(" \t")] != '#') {
            out += key + " = " + val + "\n";
            done = true;
        } else out += line + (e == std::string::npos ? "" : "\n");
    }
    if (!done) out += (out.empty() || out.back() == '\n' ? "" : "\n") + key + " = " + val + "\n";
    try { lv::writeFileText(p, out); } catch (...) { return false; }
    return true;
}

const char* stName(St s) {
    switch (s) {
    case St::Loading: return "loading";
    case St::Error: return "error";
    case St::GameMissing: return "gameMissing";
    case St::GameInvalid: return "gameInvalid";
    case St::NotInstalled: return "notInstalled";
    case St::Update: return "update";
    case St::Repair: return "repair";
    case St::Ready: return "ready";
    default: return "busy";
    }
}

njson rowJson(const Row& r) {
    njson j;
    j["key"] = r.info.key();
    j["name"] = r.info.display();
    j["desc"] = r.info.description;
    j["players"] = r.info.players;
    j["max"] = r.info.maxPlayers;
    j["tags"] = r.info.tags;
    j["online"] = r.online;
    j["ms"] = r.ms;
    j["fav"] = A->set.isFavorite(r.info.key());
    j["password"] = r.info.needsPassword;
    j["version"] = r.info.version;
    njson names = njson::array();
    for (size_t i = 0; i < r.playerNames.size() && i < 24; i++) names.push_back(r.playerNames[i]);
    j["names"] = names;
    return j;
}
} // namespace

void setWebActive(bool on) {
    if (g_web != on && A) { std::lock_guard lk(A->m); A->webOn = on; }
    g_web = on;
}

bool webWanted() {
    if (!g_web || !A) return false;
    std::lock_guard lk(A->m);
    if (A->page == Page::Settings) { A->page = Page::Home; g_webGoto = "settings:conta"; g_webFocusName = A->focusPlayer; A->focusPlayer = false; }
    if (A->page == Page::Servers) { A->page = Page::Home; g_webGoto = "servers"; }
    if (A->page == Page::Loading) A->page = Page::Home;
    return A->page == Page::Home;
}

std::string webState() {
    std::lock_guard lk(A->m);
    njson j;
    j["type"] = "state";
    j["seq"] = A->webSeq;
    j["st"] = stName(A->st);
    j["status"] = A->status;
    j["error"] = A->error;
    j["busy"] = A->busy;
    j["launching"] = A->launching;
    j["launchStep"] = A->launchStep;
    j["launchTarget"] = A->launchTarget.display();
    j["launchKey"] = A->launchTarget.key();
    j["launchErr"] = A->launchErr;
    j["prog"] = A->prog;
    j["progLabel"] = A->progLabel;
    j["progPhase"] = A->progPhase;
    j["progFile"] = A->progFile;
    j["progRate"] = A->progRate;
    j["progEta"] = A->progEta;
    j["progBytes"] = A->progBytes;
    Action act = actionFor(homeTarget(), true);
    j["action"] = {{"kind", (int)act.kind}, {"label", act.label}, {"hint", act.hint}, {"enabled", act.enabled}};
    if (A->manifest) j["installSize"] = lv::formatBytes((double)A->manifest->totalBytes());
    j["player"] = A->set.player;
    j["playerValid"] = !lv::sanitizePlayer(A->set.player).empty() && lv::sanitizePlayer(A->set.player) == A->set.player;
    j["gameOk"] = A->gameOk;
    j["gameChip"] = A->gameChip;
    j["gameLine"] = A->gameLine;
    j["gamePath"] = A->set.gamePath;
    j["installDir"] = A->set.installDir;
    j["closeOnPlay"] = A->set.closeOnPlay;
    j["smoothStart"] = A->set.smoothStart;
    j["showDiscord"] = A->set.showDiscord;
    j["discordConfigured"] = !A->cfg.discord.applicationId.empty();
    j["launcherVersion"] = kVersion;
    j["clientVersion"] = A->manifest ? A->manifest->version : "";
    j["lastServer"] = A->set.lastServer;
    j["selKey"] = A->selKey;
    if (auto t = homeTarget()) j["homeKey"] = t->info.key();
    j["history"] = A->set.history;
    njson rows = njson::array();
    for (auto& r : A->rows) rows.push_back(rowJson(r));
    for (auto& k : A->set.history) // conexões diretas do histórico que não estão na lista
        if (!findRow(k)) {
            Row r;
            if (!lv::parseHostPort(k, r.info.host, r.info.port)) continue;
            r.info.name = tr("Conexão direta · ") + k;
            njson x = rowJson(r);
            x["direct"] = true;
            rows.push_back(x);
        }
    j["rows"] = rows;
    auto& v = A->voice;
    j["voice"] = {{"enabled", v.enabled}, {"ptt", v.pushToTalk}, {"pttKey", v.pttKey}, {"rangeKey", v.rangeKey}, {"muteKey", v.muteKey},
                  {"pttName", lvvoice::keyName(v.pttKey)}, {"rangeName", v.rangeKey ? lvvoice::keyName(v.rangeKey) : ""},
                  {"muteName", v.muteKey ? lvvoice::keyName(v.muteKey) : ""}, {"input", v.inputDevice}, {"output", v.outputDevice},
                  {"mic", v.micVolume}, {"out", v.outputVolume}, {"vad", v.vadDb}, {"range", v.rangeIndex}};
    njson ins = njson::array(), outs = njson::array();
    for (auto& d : A->inputs) ins.push_back(d.name);
    for (auto& d : A->outputs) outs.push_back(d.name);
    j["inputs"] = ins;
    j["outputs"] = outs;
    j["audioError"] = A->audioError;
    static njson iniCache;
    if (GetTickCount64() >= g_iniAt) { // lê o disco no máximo a cada 2 s
        g_iniAt = GetTickCount64() + 2000;
        iniCache = {{"found", !sixmIniPath().empty()}, {"chat_janela", iniGet("chat_janela") == "1"}, {"probe", iniGet("probe") == "1"}};
    }
    j["ini"] = iniCache;
    j["chars"] = (int)A->chars.list.size();
    if (auto* c = A->chars.find(A->chars.selected)) j["charName"] = c->name;
    j["wantFirstRun"] = A->wantFirstRun;
    j["gameExe"] = A->gc ? A->gc->executable : "";
    j["wantPassword"] = A->wantPassword;
    j["pwTarget"] = A->pwTarget.display();
    j["toast"] = now() < A->toastUntil ? A->toast : "";
    j["goto"] = g_webGoto;
    j["focusName"] = g_webFocusName;
    j["lang"] = lv::langCode();
    {   // console da interface HTML: últimas 200 linhas; `n` muda a cada linha nova ou limpeza
        consoleInit();
        const auto& ls = g_con.lines();
        njson linhas = njson::array();
        for (size_t i = ls.size() > 200 ? ls.size() - 200 : 0; i < ls.size(); ++i) {
            ImU32 c = ls[i].first;
            const char* k = c == col::pink ? "pink" : c == col::cyan ? "cyan" : c == col::bad ? "bad" : c == col::muted ? "muted" : "";
            linhas.push_back({k, ls[i].second});
        }
        j["con"] = {{"n", g_con.total()}, {"lines", linhas}};
    }
    return j.dump();
}

void webCommand(const std::string& text) {
    njson m = njson::parse(text, nullptr, false);
    if (!m.is_object()) return;
    std::string cmd = m.value("cmd", "");
    auto str = [&](const char* k) { return m.contains(k) && m[k].is_string() ? m[k].get<std::string>() : std::string(); };
    // janela: sem trava (mexe só no Windows)
    if (cmd == "drag") { plat::nonClientDrag(m.value("ht", 2)); return; }
    if (cmd == "min") { plat::minimize(); return; }
    if (cmd == "max") { plat::toggleMaximize(); return; }
    if (cmd == "close") { plat::close(); return; }
    std::unique_lock lk(A->m);
    if (cmd == "hello") { A->webSeq++; g_webGoto.clear(); }
    else if (cmd == "console") { consoleLine(str("line")); A->webSeq++; }
    else if (cmd == "gotoDone") { g_webGoto.clear(); g_webFocusName = false; }
    else if (cmd == "select") { A->selKey = str("key"); }
    else if (cmd == "fav") { A->set.toggleFavorite(str("key")); A->set.save(); }
    else if (cmd == "play") {
        std::string k = str("key");
        A->selKey = k;
        Action act = actionFor(findRow(k), true);
        if (act.kind == Action::Play) {
            if (auto r = findRow(k)) play(r->info);
            else { snprintf(A->direct, sizeof A->direct, "%s", k.c_str()); connectDirect(); }
        } else if (act.enabled) run(act, findRow(k));
    }
    else if (cmd == "connect") { snprintf(A->direct, sizeof A->direct, "%s", str("addr").c_str()); connectDirect(); }
    else if (cmd == "cancel") { A->cancel = true; }
    else if (cmd == "dismissLaunch") { A->launchErr.clear(); }
    else if (cmd == "locate") { A->later.push_back(locateGame); }
    else if (cmd == "verify") { if (!A->busy) startJob([] { doRefresh(true); }); }
    else if (cmd == "install") { if (!A->busy && A->manifest) startJob(doInstall); }
    else if (cmd == "chdir") { A->later.push_back(chooseClientDir); }
    else if (cmd == "opendir") { A->later.push_back([d = A->set.installDir] { try { lv::createDirs(lv::u8path(d)); } catch (...) {} plat::openPath(lv::u8path(d)); }); }
    else if (cmd == "opencfg") { A->later.push_back([] { plat::openPath(A->cfgPath); }); }
    else if (cmd == "refresh") { pollNow(); showToast(tr("Atualizando servidores…")); }
    else if (cmd == "dismissError") { A->error.clear(); }
    else if (cmd == "player") {
        std::string n = str("name");
        if (n.size() > 20) n.resize(20);
        A->set.player = n;
        snprintf(A->player, sizeof A->player, "%s", n.c_str());
        A->set.save();
        charsSave();
    }
    else if (cmd == "setBool") {
        std::string k = str("key");
        bool v = m.value("value", false);
        if (k == "closeOnPlay") A->set.closeOnPlay = v;
        else if (k == "smoothStart") A->set.smoothStart = v;
        else if (k == "showDiscord") A->set.showDiscord = v;
        A->set.save();
    }
    else if (cmd == "voice") {
        auto& v = A->voice;
        if (m.contains("enabled")) v.enabled = m["enabled"].get<bool>();
        if (m.contains("ptt")) v.pushToTalk = m["ptt"].get<bool>();
        if (m.contains("pttKey")) v.pttKey = m["pttKey"].get<int>();
        if (m.contains("rangeKey")) v.rangeKey = m["rangeKey"].get<int>();
        if (m.contains("muteKey")) v.muteKey = m["muteKey"].get<int>();
        if (m.contains("input")) v.inputDevice = m["input"].get<std::string>();
        if (m.contains("output")) v.outputDevice = m["output"].get<std::string>();
        if (m.contains("mic")) v.micVolume = m["mic"].get<float>();
        if (m.contains("out")) v.outputVolume = m["out"].get<float>();
        if (m.contains("vad")) v.vadDb = m["vad"].get<float>();
        if (m.contains("range")) v.rangeIndex = m["range"].get<int>();
        saveVoice();
    }
    else if (cmd == "devices") { loadDevices(); }
    else if (cmd == "lang") { // en | pt | fr: vale na hora no launcher e no próximo jogo (sixm.ini, idioma)
        lv::Lang l = lv::parseLang(str("code"));
        lv::setLang(l);
        A->set.language = lv::langCode(l);
        A->set.save();
        if (!A->busy && !A->launching) A->status = defaultStatus(A->st);
        if (A->gameOk == 1) A->gameChip = tr("GTA VI verificado");
        std::string code = A->set.language;
        A->later.push_back([code] { iniSet("idioma", code); g_iniAt = 0; });
    }
    else if (cmd == "ini") { if (!iniSet(str("key"), m.value("value", false) ? "1" : "0")) showToast(tr("Não achei o sixm.ini (instale o cliente primeiro)")); g_iniAt = 0; }
    else if (cmd == "native") { // telas que continuam no ImGui
        std::string p = str("page");
        if (p == "characters") A->page = Page::Characters;
        else if (p == "host") A->page = Page::Host;
    }
    else if (cmd == "firstRunDone") { A->wantFirstRun = false; if (m.value("locate", false)) A->later.push_back(locateGame); }
    else if (cmd == "password") {
        A->wantPassword = false;
        std::string pw = str("pw");
        if (!pw.empty()) {
            A->passwords[A->pwTarget.key()] = pw;
            lv::ServerInfo t = A->pwTarget;
            A->later.push_back([t] { std::lock_guard lk2(A->m); play(t); });
        }
    }
    else if (cmd == "openUrl") {
        std::string u = str("url");
        if (u.rfind("https://", 0) == 0) A->later.push_back([u] { ShellExecuteW(nullptr, L"open", lv::widen(u).c_str(), nullptr, nullptr, SW_SHOWNORMAL); });
    }
    lk.unlock();
    plat::wake();
}

} // namespace ui
