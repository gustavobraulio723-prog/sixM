// Interface do Leonida VI Online: visual inspirado no FiveM com cores de Vice City.
#include "ui.h"

#include "art.h"
#include "f8console.h"
#include "core/launcher.h"
#include "core/net.h"
#include "../online/net/discord.h"
#include "platform.h"

#include <cstdio>
#include <cctype>
#include <functional>
#include <imgui.h>
#include <imgui_internal.h>

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <mutex>
#include <thread>

using namespace art;
namespace col = art::col;

namespace ui {
namespace {

constexpr const char* kVersion = "1.0.0";
constexpr float kHeader = 64, kStatus = 34, kPad = 28;

enum class St { Loading, Error, GameMissing, GameInvalid, NotInstalled, Update, Repair, Ready, Busy };
enum class Page { Home, Servers, Settings };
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
    std::string status = "Verificando…", error, gameLine, verifiedPath;
    int gameOk = 0; // 0 desconhecido, 1 ok, 2 problema
    std::string gameChip = "Verificando GTA VI…";
    std::optional<lv::Manifest> manifest;
    std::optional<lv::GameCheck> gc;
    bool busy = false, launching = false;
    float prog = 0;
    std::string progLabel, progDetail, progSpeed;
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
};

App* A = nullptr;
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
    case St::Loading: return "Verificando…";
    case St::Error: return "Não foi possível verificar o jogo.";
    case St::GameMissing: return "GTA VI não encontrado neste PC.";
    case St::GameInvalid: return "Arquivos do GTA VI ausentes ou alterados.";
    case St::NotInstalled: return "GTA VI OK · falta instalar o cliente online.";
    case St::Update: return "Atualização do cliente disponível.";
    case St::Repair: return "Arquivos do cliente faltando ou alterados.";
    case St::Ready: return "Tudo pronto. Escolha um servidor e jogue.";
    default: return "Trabalhando…";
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
        A->gameChip = "Verificando GTA VI…";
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
            throw lv::Error("Configure \"manifestUrl\" e \"game.checkUrl\" no launcher.config.json (ao lado do .exe) "
                            "com as URLs reais do seu servidor de arquivos.");
        man = lv::parseManifest(lv::httpGetText(manifestUrl));
        gc = lv::parseGameCheck(lv::httpGetText(checkUrl));
    } catch (const std::exception& e) {
        std::lock_guard lk(A->m);
        setSt(St::Error);
        A->gameChip = "GTA VI não verificado";
        A->error = e.what();
        wakeUi();
        return;
    }
    {
        std::lock_guard lk(A->m);
        A->manifest = man;
        A->gc = gc;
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
        A->gameChip = "GTA VI não encontrado";
        A->gameLine = "Procurando " + gc.executable + " (Steam, Epic, Rockstar ou pasta escolhida)";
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
        A->progLabel = "Verificando GTA VI";
        A->progDetail.clear();
        A->progSpeed.clear();
        A->status = deep ? "Conferindo os arquivos do GTA VI…" : "Conferindo o GTA VI…";
    }
    wakeUi();

    lv::VerifyResult res;
    try {
        res = lv::verifyGame(*found, gc, deep, [](const lv::VerifyProgress& p) {
            std::lock_guard lk(A->m);
            A->prog = p.total ? (float)((double)p.done / p.total) : (float)p.index / std::max(p.count, 1);
            A->progDetail = std::to_string(p.index) + "/" + std::to_string(p.count) + " · " + p.file;
            A->progSpeed = p.total ? lv::formatBytes((double)p.done) + " / " + lv::formatBytes((double)p.total) : "";
            wakeThrottled();
        }, &A->cancel);
    } catch (const lv::Cancelled&) {
        std::lock_guard lk(A->m);
        A->busy = false;
        setSt(St::GameInvalid);
        A->status = "Verificação cancelada.";
        A->gameOk = 0;
        A->gameChip = "GTA VI não verificado";
        wakeUi();
        return;
    } catch (const std::exception& e) {
        std::lock_guard lk(A->m);
        A->busy = false;
        setSt(St::Error);
        A->error = std::string("Falha ao ler os arquivos do jogo: ") + e.what();
        wakeUi();
        return;
    }

    std::lock_guard lk(A->m);
    A->busy = false;
    if (!res.ok()) {
        setSt(St::GameInvalid);
        A->gameOk = 2;
        A->gameChip = "GTA VI: " + std::to_string(res.problemCount()) + (res.problemCount() == 1 ? " problema" : " problemas");
        A->gameLine = lv::pathStr(*found);
        auto pr = res.problems();
        std::string msg;
        for (size_t i = 0; i < pr.size() && i < 4; i++) msg += pr[i] + "\n";
        if (pr.size() > 4) msg += "… e mais " + std::to_string(pr.size() - 4) + "\n";
        A->error = msg + "Repare o jogo na Steam/Epic/Rockstar (verificar integridade dos arquivos) e clique em Verificar.";
        A->verifiedPath.clear();
        wakeUi();
        return;
    }
    A->verifiedPath = lv::pathStr(*found);
    A->gameOk = 1;
    A->gameChip = "GTA VI verificado";
    A->gameLine = lv::pathStr(*found) + "  ·  " + std::to_string(res.checked) + " arquivos conferidos";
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
        A->progLabel = "Preparando";
        A->progDetail = "Conferindo arquivos do cliente…";
        A->progSpeed.clear();
        A->status = "Instalando o cliente online…";
        A->error.clear();
    }
    wakeUi();
    std::string err;
    bool cancelled = false;
    try {
        lv::install(man, dir, [](const lv::Progress& p) {
            std::lock_guard lk(A->m);
            if (p.phase == lv::Progress::Verifying) {
                A->progLabel = "Conferindo cliente";
                A->prog = (float)p.index / std::max(p.count, 1);
                A->progDetail = std::to_string(p.index) + "/" + std::to_string(p.count) + " · " + p.file;
                A->progSpeed.clear();
            } else if (p.phase == lv::Progress::Downloading) {
                A->progLabel = "Baixando cliente";
                A->prog = p.total ? (float)((double)p.done / p.total) : 0.f;
                A->progDetail = lv::formatBytes((double)p.done) + " / " + lv::formatBytes((double)p.total) + " · arquivo " +
                                std::to_string(p.index) + "/" + std::to_string(p.count);
                int eta = p.speed > 0 ? (int)((p.total - p.done) / p.speed) : 0;
                A->progSpeed = lv::formatBytes(p.speed) + "/s" +
                               (eta > 0 ? " · " + std::to_string(eta / 60) + "m " + std::to_string(eta % 60) + "s" : "");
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
        A->status = "Pausado. O download continua de onde parou.";
    if (!err.empty()) A->error = err;
    wakeUi();
}

void doPlay(lv::ServerInfo target) {
    lv::Manifest man;
    lv::GameCheck gc;
    fs::path gamePath, dir;
    std::string player;
    std::vector<std::string> args;
    {
        std::lock_guard lk(A->m);
        if (!A->manifest || !A->gc) { A->launching = false; return; }
        man = *A->manifest;
        gc = *A->gc;
        gamePath = lv::u8path(A->set.gamePath);
        dir = lv::u8path(A->set.installDir);
        player = A->set.player;
        args = A->cfg.launchArgs;
        if (A->set.showDiscord && !A->cfg.discord.applicationId.empty()) {
            args.insert(args.end(), {"-discord", A->cfg.discord.applicationId});
            if (!A->cfg.discord.largeImage.empty()) args.insert(args.end(), {"-discordImage", A->cfg.discord.largeImage});
            if (!A->cfg.discord.downloadUrl.empty()) args.insert(args.end(), {"-discordDownload", A->cfg.discord.downloadUrl});
        }
    }
    std::shared_ptr<void> proc;
    std::string err;
    try {
        auto quick = lv::verifyGame(gamePath, gc, false);
        if (!quick.ok())
            throw lv::Error("O GTA VI mudou desde a última verificação (" + std::to_string(quick.problemCount()) +
                            " arquivo(s)). Clique em Verificar em Configurações.");
        if (lv::checkStatus(man, dir) != lv::InstallStatus::Ready)
            throw lv::Error("O cliente online precisa ser instalado/atualizado primeiro.");
        proc = lv::launchGame(dir, man, target, args, player, gamePath);
    } catch (const std::exception& e) {
        err = e.what();
    }
    std::lock_guard lk(A->m);
    A->launching = false;
    if (!err.empty()) {
        A->error = err;
    } else {
        A->set.pushHistory(target.key());
        A->set.save();
        A->gameProcess = proc;
        if (A->presence) A->presence->clear(); // o cliente assume a presença no Discord
        A->status = "Jogo iniciado · conectando em " + target.display() + "…";
        showToast("Abrindo o jogo em " + target.display());
        if (A->set.closeOnPlay) plat::close();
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
    {
        std::lock_guard lk(A->m);
        listUrl = A->cfg.serverListUrl;
    }
    if (!listUrl.empty()) {
        try {
            auto list = lv::parseServerList(lv::httpGetText(listUrl, 10000));
            std::lock_guard lk(A->m);
            A->rows.clear();
            for (auto& s : list) A->rows.push_back({s});
        } catch (...) { /* mantém a lista da configuração */ }
    }
    while (!A->stopping) {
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
    case St::Loading: a.label = "Verificando…"; break;
    case St::Busy: a.label = A->progLabel; break;
    case St::Error: a = {Action::Refresh, "Tentar novamente", "Não foi possível verificar o jogo.", true}; break;
    case St::GameMissing: a = {Action::Locate, "Localizar GTA VI", "O GTA VI original precisa estar instalado.", true}; break;
    case St::GameInvalid: a = {Action::Refresh, "Verificar de novo", "Arquivos do GTA VI ausentes ou alterados.", true}; break;
    case St::NotInstalled:
        a = {Action::Install, "Instalar cliente · " + lv::formatBytes(A->manifest ? (double)A->manifest->totalBytes() : 0),
             "Falta instalar o cliente online.", true};
        break;
    case St::Update: a = {Action::Install, "Atualizar cliente", "Há uma atualização do cliente online.", true}; break;
    case St::Repair: a = {Action::Install, "Reparar cliente", "Arquivos do cliente faltando ou alterados.", true}; break;
    case St::Ready:
        if (A->launching) a.label = "Iniciando…";
        else if (!target) a.label = "Escolha um servidor";
        else a = {Action::Play, home ? "Jogar agora" : "Conectar", "", true};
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
    auto p = plat::pickFolder(L"Selecione a pasta do GTA VI (a que contém " + lv::widen(exe) + L")", lv::u8path(init));
    if (!p) return;
    {
        std::lock_guard lk(A->m);
        if (!lv::isGameDir(*p, exe)) {
            A->error = "Essa pasta não contém " + exe + ". Escolha a pasta raiz do jogo instalado.";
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
    auto p = plat::pickFolder(L"Escolha a pasta do cliente Leonida Online", lv::u8path(init));
    if (!p) return;
    {
        std::lock_guard lk(A->m);
        A->set.installDir = lv::pathStr(*p);
        A->set.save();
    }
    startJob([] { doRefresh(false); });
}

void play(const lv::ServerInfo& target) {
    A->error.clear();
    if (lv::sanitizePlayer(A->set.player).empty()) {
        A->page = Page::Settings;
        A->focusPlayer = true;
        A->error = "Defina seu nome de jogador (3 a 20 caracteres) antes de entrar.";
        return;
    }
    if (A->st != St::Ready || A->launching) return;
    A->launching = true;
    A->status = "Iniciando o jogo…";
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
        A->error = "Endereço inválido. Use IP:porta, por exemplo 127.0.0.1:30120.";
        return;
    }
    lv::ServerInfo s;
    s.host = host;
    s.port = port;
    if (auto r = findRow(s.key())) s = r->info;
    else s.name = "Conexão direta";
    if (A->st != St::Ready) {
        A->error = "Conclua a verificação/instalação antes de conectar.";
        return;
    }
    play(s);
}

// ================================================================== widgets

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
    float r = s(10);
    font = font ? font : (kind == Btn::Primary ? F.semi : F.semiSmall);
    ImU32 tc = col::text;
    if (kind == Btn::Primary) {
        if (enabled) glowRect(dl, a, b, col::pink, r, 0.55f + 0.6f * h);
        ImU32 c0 = enabled ? mix(col::pink, IM_COL32_WHITE, 0.12f * h) : mix(col::panel2, col::pink, 0.25f);
        ImU32 c1 = enabled ? mix(col::orange, IM_COL32_WHITE, 0.12f * h) : mix(col::panel2, col::orange, 0.2f);
        if (held) { c0 = mix(c0, IM_COL32_BLACK, 0.12f); c1 = mix(c1, IM_COL32_BLACK, 0.12f); }
        gradRect(dl, a, b, c0, c1, r);
        if (progress >= 0) {
            dl->AddRectFilled(a, b, IM_COL32(10, 6, 20, 150), r);
            float px = a.x + (b.x - a.x) * std::clamp(progress, 0.f, 1.f);
            if (px > a.x + 2) gradRect(dl, a, ImVec2(px, b.y), col::pink, col::orange, r,
                                       true, px >= b.x - r ? ImDrawFlags_RoundCornersAll : ImDrawFlags_RoundCornersLeft);
        }
        if (!enabled && progress < 0) tc = alpha(col::text, 0.6f);
        dl->AddRect(a, b, IM_COL32(255, 255, 255, (int)(40 + 50 * h)), r);
    } else if (kind == Btn::Secondary) {
        dl->AddRectFilled(a, b, mix(col::panel2, col::hover, h), r);
        dl->AddRect(a, b, mix(col::border, alpha(col::pink, 0.7f), h), r, 0, s(1));
        if (!enabled) tc = col::dim;
    } else {
        if (h > 0) dl->AddRectFilled(a, b, alpha(col::hover, h), r);
        tc = enabled ? mix(col::muted, col::text, h) : col::dim;
    }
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
    dl->AddRectFilled(a, b, mix(mix(col::panel, col::hover, h), alpha(col::pink, 0.22f), on), s(17));
    dl->AddRect(a, b, mix(col::border, col::pink, on), s(17), 0, s(1));
    float y = a.y + (s(34) - textSize(f, label).y) * 0.5f;
    text(dl, f, ImVec2(a.x + s(14), y), mix(col::muted, col::text, std::max(on, h)), label);
    if (count >= 0) {
        float cx = a.x + s(14) + textSize(f, label).x + s(8);
        ImVec2 cs = textSize(F.tiny, cnt.c_str());
        dl->AddRectFilled(ImVec2(cx, a.y + s(9)), ImVec2(cx + cs.x + s(10), a.y + s(25)), mix(col::border, col::pink, on), s(8));
        text(dl, F.tiny, ImVec2(cx + s(5), a.y + s(17) - cs.y * 0.5f), col::text, cnt.c_str());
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
    dl->AddRectFilled(ta, tb, mix(col::panel2, col::pink, on), s(9));
    dl->AddRect(ta, tb, mix(col::border, col::pink, on), s(9));
    dl->AddCircleFilled(ImVec2(ta.x + s(9) + on * s(20), a.y + s(12)), s(6.5f), mix(col::muted, IM_COL32_WHITE, on));
    text(dl, F.sm, ImVec2(a.x + s(48), a.y + (s(24) - textSize(F.sm, label).y) * 0.5f), hov ? col::text : col::muted, label);
    return pressed;
}

void inputStyle(bool push) {
    if (push) {
        ImGui::PushStyleColor(ImGuiCol_FrameBg, ImGui::ColorConvertU32ToFloat4(col::panel2));
        ImGui::PushStyleColor(ImGuiCol_FrameBgHovered, ImGui::ColorConvertU32ToFloat4(col::hover));
        ImGui::PushStyleColor(ImGuiCol_FrameBgActive, ImGui::ColorConvertU32ToFloat4(col::hover));
        ImGui::PushStyleColor(ImGuiCol_Border, ImGui::ColorConvertU32ToFloat4(col::border));
        ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(s(12), s(10)));
        ImGui::PushStyleVar(ImGuiStyleVar_FrameRounding, s(10));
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
        ImGui::GetWindowDrawList()->AddRect(ImGui::GetItemRectMin(), ImGui::GetItemRectMax(), alpha(col::pink, 0.8f), s(10), 0, s(1.5f));
        g_anim = true; // cursor piscando
    }
    if (leftPad > 0) ImGui::PopStyleVar();
    inputStyle(false);
    return enter;
}

void chip(ImDrawList* dl, ImVec2 a, const char* t, ImU32 fg, ImU32 bgc) {
    ImVec2 ts = textSize(F.tiny, t);
    dl->AddRectFilled(a, ImVec2(a.x + ts.x + s(14), a.y + s(20)), bgc, s(10));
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

float logoWidth() {
    return textSize(F.logo, "LEONIDA").x + textSize(F.logo, " VI").x;
}

void drawLogo(ImDrawList* dl, ImVec2 p) {
    textGlow(dl, F.logo, p, IM_COL32_WHITE, col::pink, "LEONIDA");
    float x = p.x + textSize(F.logo, "LEONIDA ").x;
    textGradient(dl, F.logo, ImVec2(x, p.y), col::pink, col::orange, "VI");
    textSpaced(dl, F.tiny, ImVec2(p.x + s(2), p.y + F.logo->FontSize + s(1)), col::cyan, "ONLINE", s(5.2f));
}

void header(ImDrawList* dl, ImVec2 W) {
    float H = s(kHeader);
    dl->AddRectFilled(ImVec2(0, 0), ImVec2(W.x, H), alpha(col::bar, 0.94f));
    dl->AddRectFilledMultiColor(ImVec2(0, H - s(1)), ImVec2(W.x * 0.5f, H), alpha(col::pink, 0.5f), alpha(col::purple, 0.35f),
                                alpha(col::purple, 0.35f), alpha(col::pink, 0.5f));
    dl->AddRectFilledMultiColor(ImVec2(W.x * 0.5f, H - s(1)), ImVec2(W.x, H), alpha(col::purple, 0.35f), alpha(col::cyan, 0.3f),
                                alpha(col::cyan, 0.3f), alpha(col::purple, 0.35f));
    float lx = s(26);
    drawLogo(dl, ImVec2(lx, (H - F.logo->FontSize) * 0.5f - s(6)));

    // abas
    struct Nav { Page p; const char* label; IconFn icon; };
    static const Nav navs[] = {{Page::Home, "Início", iconHome}, {Page::Servers, "Servidores", iconServers},
                               {Page::Settings, "Configurações", iconGear}};
    float x = lx + logoWidth() + s(46);
    for (auto& n : navs) {
        float w = s(16) + s(10) + textSize(F.semi, n.label).x + s(32);
        ImVec2 a(x, 0), b(x + w, H);
        ImGui::PushID(n.label);
        bool hov;
        if (hit("nav", a, b, &hov)) A->page = n.p;
        plat::addNoDrag(a.x, a.y, b.x, b.y);
        float sel = anim(ImGui::GetID("sel"), A->page == n.p ? 1.f : 0.f), hv = anim(ImGui::GetID("hv"), hov ? 1.f : 0.f);
        ImGui::PopID();
        ImU32 c = mix(col::muted, col::text, std::max(sel, hv * 0.8f));
        n.icon(dl, ImVec2(x + s(16) + s(8), H * 0.5f), s(16), sel > 0.5f ? mix(c, col::cyan, sel) : c);
        text(dl, F.semi, ImVec2(x + s(16) + s(26), (H - textSize(F.semi, n.label).y) * 0.5f), c, n.label);
        if (sel > 0.01f) {
            float cw = (w - s(24)) * sel, cx = x + w * 0.5f;
            glowRect(dl, ImVec2(cx - cw / 2, H - s(4)), ImVec2(cx + cw / 2, H - s(1)), col::pink, s(2), 0.6f * sel);
            gradRect(dl, ImVec2(cx - cw / 2, H - s(3)), ImVec2(cx + cw / 2, H), col::pink, col::cyan, s(1.5f));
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
        dl->AddRectFilled(a, b, hov ? col::hover : col::panel, s(16));
        dl->AddRect(a, b, alpha(dot, 0.5f), s(16), 0, s(1));
        if (A->gameOk == 1) iconShield(dl, ImVec2(a.x + s(18), cy), s(16), dot);
        else { dl->AddCircleFilled(ImVec2(a.x + s(18), cy), s(7), alpha(dot, 0.25f)); dl->AddCircleFilled(ImVec2(a.x + s(18), cy), s(4), dot); }
        text(dl, F.semiSmall, ImVec2(a.x + s(30), cy - textSize(F.semiSmall, t).y * 0.5f), col::text, t);
        cx = a.x - s(10);
    }
    {
        std::string name = A->set.player.empty() ? "Definir nome" : A->set.player;
        name = ellipsize(F.semiSmall, name, s(140));
        float w = textSize(F.semiSmall, name.c_str()).x + s(52);
        ImVec2 a(cx - w, cy - s(16)), b(cx, cy + s(16));
        bool hov;
        if (hit("playerchip", a, b, &hov)) { A->page = Page::Settings; A->focusPlayer = A->set.player.empty(); }
        plat::addNoDrag(a.x, a.y, b.x, b.y);
        dl->AddRectFilled(a, b, hov ? col::hover : col::panel, s(16));
        dl->AddRect(a, b, col::border, s(16), 0, s(1));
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
    dl->AddRectFilled(ImVec2(0, y0), W, col::bar);
    dl->AddLine(ImVec2(0, y0), ImVec2(W.x, y0), col::border);
    float cy = y0 + H * 0.5f;
    std::string right = std::string("Cliente ") + (A->manifest ? "v" + A->manifest->version : "—") + "   ·   Launcher " + kVersion;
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
        if (fx > bx + 2) gradRect(dl, ba, ImVec2(fx, bb.y), col::cyan, col::pink, s(3));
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
    dl->AddRectFilled(a, b, IM_COL32(60, 14, 36, 235), s(12));
    dl->AddRect(a, b, alpha(col::bad, 0.55f), s(12), 0, s(1));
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
                r.info.name = "Conexão direta · " + k;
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

void sceneCard(ImDrawList* dl, ImVec2 a, ImVec2 b, unsigned seed, bool palms, float rounding, ImU32 maskCol, bool top = true, bool bottom = true) {
    viceScene(dl, a, b, seed, palms, true);
    roundMask(dl, a, b, rounding, maskCol, alpha(col::border, 0.9f), top, bottom);
}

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

void pageHome(ImVec2 a, ImVec2 b) {
    ImGui::SetCursorScreenPos(a);
    ImGui::BeginChild("home", ImVec2(b.x - a.x, b.y - a.y), 0, ImGuiWindowFlags_NoBackground);
    ImDrawList* dl = ImGui::GetWindowDrawList();
    ImVec2 o = ImGui::GetCursorScreenPos();
    float w = ImGui::GetContentRegionAvail().x;
    if (ImGui::GetScrollMaxY() > 0) w -= s(10);
    float y = o.y;

    // ---- herói
    float heroH = std::clamp((b.y - a.y) * 0.46f, s(270), s(400));
    ImVec2 ha(o.x, y), hb(o.x + w, y + heroH);
    viceScene(dl, ha, hb, 7, true, true);
    dl->AddRectFilledMultiColor(ha, ImVec2(ha.x + w * 0.62f, hb.y), IM_COL32(8, 4, 20, 235), IM_COL32(8, 4, 20, 0),
                                IM_COL32(8, 4, 20, 0), IM_COL32(8, 4, 20, 235));
    dl->AddRectFilledMultiColor(ImVec2(ha.x, hb.y - heroH * 0.3f), hb, IM_COL32(10, 6, 20, 0), IM_COL32(10, 6, 20, 0),
                                IM_COL32(10, 6, 20, 200), IM_COL32(10, 6, 20, 200));
    roundMask(dl, ha, hb, s(18), col::bg, alpha(col::border, 0.9f));

    float tx = ha.x + s(44), ty = ha.y + heroH * 0.14f;
    textSpaced(dl, F.tiny, ImVec2(tx + s(2), ty), col::cyan, "BEM-VINDO A", s(3.5f));
    ty += s(20);
    textGlow(dl, F.hero, ImVec2(tx, ty), IM_COL32_WHITE, col::pink, "LEONIDA");
    textGradient(dl, F.hero, ImVec2(tx + textSize(F.hero, "LEONIDA ").x, ty), col::pink, col::orange, "VI");
    ty += F.hero->FontSize * 0.98f;
    textSpaced(dl, F.semi, ImVec2(tx + s(3), ty), col::cyan, "ONLINE", s(10));
    ty += s(34);
    const char* sub = "O multiplayer da comunidade para o GTA VI. Escolha um servidor, chame os amigos e entre na cidade.";
    float subW = std::min(s(440), w * 0.5f);
    text(dl, F.body, ImVec2(tx, ty), IM_COL32(220, 210, 240, 255), sub, subW);
    ty += textSize(F.body, sub, subW).y + s(22);

    const Row* target = homeTarget();
    actionButton(dl, "heroplay", ImVec2(tx, ty), ImVec2(s(250), s(52)), target, true, F.h2);
    if (button(dl, "herosrv", "Ver servidores", ImVec2(tx + s(266), ty), ImVec2(s(170), s(52)), Btn::Secondary, true, iconServers, F.semi))
        A->page = Page::Servers;
    ty += s(52) + s(12);
    Action act = actionFor(target, true);
    std::string note = act.kind == Action::Play && target ? "Entrar em " + target->info.display() + "  ·  " + playersText(*target) + " jogadores"
                       : act.hint;
    if (!note.empty()) text(dl, F.sm, ImVec2(tx + s(2), ty), col::muted, ellipsize(F.sm, note, w * 0.5f).c_str());

    // cartão do último servidor
    if (w > s(900)) {
        const Row* last = findRow(A->set.lastServer);
        if (!last) last = target;
        ImVec2 ca(hb.x - s(28) - s(330), hb.y - s(28) - s(118)), cb(hb.x - s(28), hb.y - s(28));
        bool hov;
        bool pressed = last && hit("lastcard", ca, cb, &hov);
        if (!last) hov = false;
        float hv = anim(ImGui::GetID("lastcard_h"), hov ? 1.f : 0.f);
        dl->AddRectFilled(ca, cb, IM_COL32(12, 6, 26, (int)(205 + 30 * hv)), s(14));
        dl->AddRect(ca, cb, mix(alpha(col::border, 0.9f), col::pink, hv), s(14), 0, s(1));
        textSpaced(dl, F.tiny, ImVec2(ca.x + s(18), ca.y + s(16)), col::muted,
                   A->set.lastServer.empty() ? "EM ALTA AGORA" : "ÚLTIMO SERVIDOR", s(2.5f));
        if (last) {
            serverTile(dl, ImVec2(ca.x + s(18), ca.y + s(42)), ImVec2(ca.x + s(70), ca.y + s(94)), last->info.display(), s(12), F.tile);
            text(dl, F.semi, ImVec2(ca.x + s(84), ca.y + s(44)), col::text, ellipsize(F.semi, last->info.display(), s(230)).c_str());
            iconUsers(dl, ImVec2(ca.x + s(92), ca.y + s(80)), s(13), col::muted);
            text(dl, F.sm, ImVec2(ca.x + s(104), ca.y + s(72)), col::text, playersText(*last).c_str());
            iconSignal(dl, ImVec2(ca.x + s(170), ca.y + s(79)), s(14), pingLevel(*last), pingColor(*last));
            text(dl, F.sm, ImVec2(ca.x + s(184), ca.y + s(72)), pingColor(*last), pingText(*last).c_str());
            if (pressed) { A->selKey = last->info.key(); A->page = Page::Servers; }
        } else {
            text(dl, F.sm, ImVec2(ca.x + s(18), ca.y + s(50)), col::muted, "Nenhum servidor na lista ainda.");
        }
    }
    y = hb.y + s(22);

    // ---- cartões de status
    int online = 0, playersNow = 0;
    for (auto& r : A->rows)
        if (r.online == 1) { online++; playersNow += r.info.players; }
    struct Card { IconFn icon; ImU32 accent; const char* title; std::string value, sub; const char* btn; int act; };
    std::string gameVal = A->gameOk == 1 ? "Verificado" : A->st == St::GameMissing ? "Não encontrado"
                        : A->gameOk == 2 ? "Arquivos com problema" : A->st == St::Busy && A->progLabel == "Verificando GTA VI" ? "Verificando…" : "Não verificado";
    std::string cliVal = A->st == St::Ready ? "Instalado" + (A->manifest ? " · v" + A->manifest->version : "")
                       : A->st == St::NotInstalled ? "Não instalado" : A->st == St::Update ? "Atualização disponível"
                       : A->st == St::Repair ? "Precisa de reparo" : A->busy ? A->progLabel + " · " + std::to_string((int)(A->prog * 100)) + "%" : "—";
    Card cards[3] = {
        {iconShield, A->gameOk == 1 ? col::cyan : A->gameOk == 2 ? col::bad : col::muted, "GTA VI", gameVal,
         A->set.gamePath.empty() ? "Pasta ainda não definida" : A->set.gamePath,
         A->st == St::GameMissing ? "Localizar" : "Verificar", A->st == St::GameMissing ? 2 : 1},
        {iconDownload, A->st == St::Ready ? col::cyan : col::orange, "CLIENTE ONLINE", cliVal, A->set.installDir,
         (A->st == St::NotInstalled || A->st == St::Update || A->st == St::Repair) ? "Instalar" : nullptr, 3},
        {iconServers, col::pink, "SERVIDORES", std::to_string(online) + (online == 1 ? " online" : " online") + " de " + std::to_string(A->rows.size()),
         std::to_string(playersNow) + " jogadores agora", "Ver todos", 4},
    };
    float gap = s(16);
    int ncol = w > s(760) ? 3 : 1;
    float cw = (w - gap * (ncol - 1)) / ncol, ch = s(86);
    for (int i = 0; i < 3; i++) {
        float cx = o.x + (i % ncol) * (cw + gap), cy = y + (i / ncol) * (ch + gap);
        ImVec2 ca(cx, cy), cb(cx + cw, cy + ch);
        auto& c = cards[i];
        dl->AddRectFilled(ca, cb, col::panel, s(14));
        dl->AddRect(ca, cb, col::border, s(14), 0, s(1));
        dl->AddRectFilled(ImVec2(ca.x, ca.y + s(18)), ImVec2(ca.x + s(3), cb.y - s(18)), c.accent, s(2));
        ImVec2 ic(ca.x + s(40), ca.y + ch * 0.5f);
        dl->AddCircleFilled(ic, s(20), alpha(c.accent, 0.14f));
        c.icon(dl, ic, s(20), c.accent);
        float bx = cb.x - s(18);
        if (c.btn) {
            float bw = textSize(F.semiSmall, c.btn).x + s(26);
            ImGui::PushID(i);
            if (button(dl, "cardbtn", c.btn, ImVec2(bx - bw, ca.y + ch * 0.5f - s(17)), ImVec2(bw, s(34)), Btn::Secondary,
                       !A->busy || c.act == 4)) {
                if (c.act == 1) startJob([] { doRefresh(true); });
                if (c.act == 2) A->later.push_back(locateGame);
                if (c.act == 3) startJob(doInstall);
                if (c.act == 4) { A->page = Page::Servers; A->sub = Sub::All; }
            }
            ImGui::PopID();
            bx -= bw + s(12);
        }
        float tw = bx - (ca.x + s(72));
        textSpaced(dl, F.tiny, ImVec2(ca.x + s(72), ca.y + s(14)), col::muted, c.title, s(2));
        text(dl, F.h2, ImVec2(ca.x + s(72), ca.y + s(30)), col::text, ellipsize(F.h2, c.value, tw).c_str());
        text(dl, F.sm, ImVec2(ca.x + s(72), ca.y + s(56)), col::dim, ellipsize(F.sm, c.sub, tw).c_str());
    }
    y += (ncol == 3 ? ch : ch * 3 + gap * 2) + s(26);

    // ---- destaques
    text(dl, F.h2, ImVec2(o.x, y), col::text, "Em destaque");
    {
        const char* t = "Ver todos";
        float tw = textSize(F.semiSmall, t).x;
        ImVec2 la(o.x + w - tw - s(26), y), lb(o.x + w, y + s(24));
        bool hov;
        if (hit("seeall", la, lb, &hov)) A->page = Page::Servers;
        text(dl, F.semiSmall, ImVec2(la.x, y + s(2)), hov ? col::cyan : col::muted, t);
        iconArrowRight(dl, ImVec2(lb.x - s(8), y + s(10)), s(14), hov ? col::cyan : col::muted);
    }
    y += s(36);
    std::vector<const Row*> feat;
    for (auto& r : A->rows) feat.push_back(&r);
    std::stable_sort(feat.begin(), feat.end(), [](const Row* x, const Row* z) {
        if ((x->online == 1) != (z->online == 1)) return x->online == 1;
        return x->info.players > z->info.players;
    });
    int n = std::max(1, (int)((w + gap) / (s(270) + gap)));
    n = std::min<int>(n, (int)feat.size());
    float fw = n > 0 ? (w - gap * (n - 1)) / n : w, fh = s(176);
    if (feat.empty()) {
        text(dl, F.body, ImVec2(o.x, y), col::muted, "Nenhum servidor configurado. Adicione em \"servers\" no launcher.config.json.");
        fh = s(30);
    }
    for (int i = 0; i < n; i++) {
        const Row& r = *feat[i];
        ImVec2 ca(o.x + i * (fw + gap), y), cb(ca.x + fw, y + fh);
        ImGui::PushID(r.info.key().c_str());
        bool hov;
        bool pressed = hit("feat", ca, cb, &hov);
        bool dbl = hov && ImGui::IsMouseDoubleClicked(0);
        float hv = anim(ImGui::GetID("h"), hov ? 1.f : 0.f);
        ImGui::PopID();
        float lift = s(3) * hv;
        ca.y -= lift;
        cb.y -= lift;
        if (hv > 0) glowRect(dl, ca, cb, accentFor(r.info.display()), s(14), hv * 0.8f);
        dl->AddRectFilled(ca, cb, col::panel, s(14));
        ImVec2 ba = ca, bb(cb.x, ca.y + s(92));
        sceneCard(dl, ba, bb, seedOf(r.info.display()), false, s(14), col::bg, true, false);
        dl->AddRectFilledMultiColor(ImVec2(ba.x, bb.y - s(40)), bb, IM_COL32(20, 13, 38, 0), IM_COL32(20, 13, 38, 0),
                                    col::panel, col::panel);
        serverTile(dl, ImVec2(ca.x + s(16), bb.y - s(30)), ImVec2(ca.x + s(62), bb.y + s(16)), r.info.display(), s(10), F.tile);
        dl->AddRect(ImVec2(ca.x + s(16), bb.y - s(30)), ImVec2(ca.x + s(62), bb.y + s(16)), col::panel, s(10), 0, s(2));
        if (r.online == 1) {
            ImVec2 la(cb.x - s(70), ca.y + s(12));
            dl->AddRectFilled(la, ImVec2(cb.x - s(12), la.y + s(22)), IM_COL32(8, 4, 20, 200), s(11));
            dl->AddCircleFilled(ImVec2(la.x + s(12), la.y + s(11)), s(3.5f), col::cyan);
            text(dl, F.tiny, ImVec2(la.x + s(20), la.y + s(5)), col::text, "ONLINE");
        }
        text(dl, F.semi, ImVec2(ca.x + s(74), bb.y + s(2)), col::text, ellipsize(F.semi, r.info.display(), fw - s(90)).c_str());
        float tagX = ca.x + s(16), tagY = bb.y + s(28);
        if (r.info.tags.empty()) text(dl, F.sm, ImVec2(tagX, tagY + s(2)), col::dim, r.info.key().c_str());
        for (auto& t : r.info.tags) {
            std::string tt = "#" + t;
            float tw = textSize(F.tiny, tt.c_str()).x + s(14);
            if (tagX + tw > cb.x - s(16)) break;
            chip(dl, ImVec2(tagX, tagY), tt.c_str(), col::cyan, alpha(col::cyan, 0.1f));
            tagX += tw + s(6);
        }
        float ry = cb.y - s(30);
        iconUsers(dl, ImVec2(ca.x + s(24), ry + s(8)), s(14), col::muted);
        text(dl, F.semiSmall, ImVec2(ca.x + s(38), ry), col::text, playersText(r).c_str());
        if (r.info.maxPlayers > 0) {
            float bx = ca.x + s(40) + textSize(F.semiSmall, playersText(r).c_str()).x + s(10), bw = s(70);
            dl->AddRectFilled(ImVec2(bx, ry + s(7)), ImVec2(bx + bw, ry + s(11)), col::panel2, s(2));
            float f = std::min(1.f, (float)r.info.players / r.info.maxPlayers);
            if (f > 0.02f) gradRect(dl, ImVec2(bx, ry + s(7)), ImVec2(bx + bw * f, ry + s(11)), col::cyan, col::pink, s(2));
        }
        std::string pt = pingText(r);
        float pw = textSize(F.semiSmall, pt.c_str()).x;
        text(dl, F.semiSmall, ImVec2(cb.x - s(16) - pw, ry), pingColor(r), pt.c_str());
        iconSignal(dl, ImVec2(cb.x - s(30) - pw, ry + s(8)), s(14), pingLevel(r), pingColor(r));
        dl->AddRect(ca, cb, mix(col::border, accentFor(r.info.display()), hv), s(14), 0, s(1));
        if (pressed) { A->selKey = r.info.key(); A->page = Page::Servers; A->sub = Sub::All; }
        if (dbl && A->st == St::Ready) play(r.info);
    }
    y += fh + s(10);
    ImGui::SetCursorScreenPos(ImVec2(o.x, y));
    ImGui::Dummy(ImVec2(1, 1));
    ImGui::EndChild();
}

void detailsPanel(ImDrawList* dl, ImVec2 a, ImVec2 b, const Row* r) {
    dl->AddRectFilled(a, b, col::panel, s(16));
    if (!r) {
        dl->AddRect(a, b, col::border, s(16), 0, s(1));
        iconServers(dl, ImVec2((a.x + b.x) * 0.5f, (a.y + b.y) * 0.5f - s(30)), s(34), col::dim);
        const char* t = A->sub == Sub::Favorites ? "Nenhum favorito ainda" : "Selecione um servidor";
        textCentered(dl, F.semi, ImVec2(a.x, (a.y + b.y) * 0.5f), ImVec2(b.x, (a.y + b.y) * 0.5f + s(24)), col::muted, t);
        return;
    }
    const auto& i = r->info;
    float w = b.x - a.x, bannerH = s(150);
    ImVec2 ba = a, bb(b.x, a.y + bannerH);
    viceScene(dl, ba, bb, seedOf(i.display()), true, true);
    dl->AddRectFilledMultiColor(ImVec2(a.x, bb.y - s(60)), bb, IM_COL32(20, 13, 38, 0), IM_COL32(20, 13, 38, 0), col::panel, col::panel);
    roundMask(dl, ba, ImVec2(bb.x, bb.y + s(16)), s(16), col::bg, 0, true, false);
    ImVec2 ta(a.x + s(22), bb.y - s(44)), tb(ta.x + s(68), ta.y + s(68));
    serverTile(dl, ta, tb, i.display(), s(14), F.h1);
    dl->AddRect(ta, tb, col::panel, s(14), 0, s(3));
    if (r->online == 1) {
        ImVec2 la(b.x - s(84), a.y + s(14));
        dl->AddRectFilled(la, ImVec2(b.x - s(14), la.y + s(24)), IM_COL32(8, 4, 20, 210), s(12));
        dl->AddCircleFilled(ImVec2(la.x + s(13), la.y + s(12)), s(4), col::cyan);
        text(dl, F.tiny, ImVec2(la.x + s(23), la.y + s(6)), col::text, "ONLINE");
    }
    float y = tb.y + s(14), x = a.x + s(22), cw = w - s(44);
    text(dl, F.h2, ImVec2(x, y), col::text, ellipsize(F.h2, i.display(), cw).c_str());
    y += s(28);
    {
        std::string addr = i.key();
        text(dl, F.sm, ImVec2(x, y), col::muted, addr.c_str());
        float aw = textSize(F.sm, addr.c_str()).x;
        ImVec2 ca(x + aw + s(6), y - s(3)), cb(ca.x + s(22), y + s(19));
        bool hov;
        if (hit("copyaddr", ca, cb, &hov)) { ImGui::SetClipboardText(addr.c_str()); showToast("Endereço copiado: " + addr); }
        iconCopy(dl, ImVec2((ca.x + cb.x) * 0.5f, (ca.y + cb.y) * 0.5f), s(14), hov ? col::cyan : col::dim);
    }
    y += s(28);

    // estatísticas
    struct Stat { const char* t; std::string v; ImU32 c; } st[3] = {
        {"JOGADORES", playersText(*r), col::text}, {"PING", pingText(*r), pingColor(*r)}, {"VERSÃO", i.version.empty() ? "—" : i.version, col::text}};
    float gap = s(8), sw = (cw - gap * 2) / 3;
    for (int k = 0; k < 3; k++) {
        ImVec2 sa(x + k * (sw + gap), y), sb(sa.x + sw, y + s(58));
        dl->AddRectFilled(sa, sb, col::panel2, s(10));
        textSpaced(dl, F.tiny, ImVec2(sa.x + s(12), sa.y + s(10)), col::dim, st[k].t, s(1.5f));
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
            chip(dl, ImVec2(tx, y), tt.c_str(), col::cyan, alpha(col::cyan, 0.1f));
            tx += tw + s(6);
        }
        y += s(32);
    }

    // quem está jogando agora (do /players.json do servidor)
    if (!r->playerNames.empty() && y + s(70) < b.y - s(190)) {
        textSpaced(dl, F.tiny, ImVec2(x, y), col::dim, "JOGANDO AGORA", s(1.5f));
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
    const char* desc = i.description.empty() ? "Sem descrição." : i.description.c_str();
    float descBottom = sy - hintH - s(12);
    if (descBottom > y + s(16)) {
        dl->PushClipRect(ImVec2(x, y), ImVec2(x + cw, descBottom), true);
        text(dl, F.body, ImVec2(x, y), IM_COL32(205, 194, 230, 255), desc, cw);
        dl->PopClipRect();
    }
    bool fav = A->set.isFavorite(i.key());
    float hw = (cw - s(10)) * 0.5f;
    if (button(dl, "fav", fav ? "Favorito" : "Favoritar", ImVec2(x, sy), ImVec2(hw, s(40)), Btn::Secondary, true,
               fav ? starIconOn : starIcon)) {
        A->set.toggleFavorite(i.key());
        A->set.save();
    }
    if (button(dl, "copy", "Copiar IP", ImVec2(x + hw + s(10), sy), ImVec2(hw, s(40)), Btn::Secondary, true, iconCopy)) {
        ImGui::SetClipboardText(i.key().c_str());
        showToast("Endereço copiado: " + i.key());
    }
    actionButton(dl, "connect", ImVec2(x, by), ImVec2(cw, s(52)), r, false, F.h2);
    dl->AddRect(a, b, col::border, s(16), 0, s(1));
}

void pageServers(ImDrawList* dl, ImVec2 a, ImVec2 b) {
    float detW = std::clamp((b.x - a.x) * 0.32f, s(330), s(400)), gap = s(20);
    float lx0 = a.x, lx1 = b.x - detW - gap;
    float y = a.y;

    // sub-abas
    int nFav = 0;
    for (auto& r : A->rows)
        if (A->set.isFavorite(r.info.key())) nFav++;
    struct P { Sub s; const char* l; int n; } pills[] = {{Sub::All, "Todos", (int)A->rows.size()}, {Sub::Favorites, "Favoritos", nFav},
                                                         {Sub::Recent, "Recentes", (int)A->set.history.size()}};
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
            bool enter = input("##direct", "IP:porta (conexão direta)", A->direct, sizeof A->direct, ImVec2(ix, y - s(1)), iw, s(20));
            iconLink(dl, ImVec2(ix + s(20), y + s(17)), s(14), col::dim);
            if (button(dl, "directbtn", "Conectar", ImVec2(lx1 - bw, y - s(1)), ImVec2(bw, s(38)), Btn::Secondary, true, playIcon) || enter)
                connectDirect();
        }
    }
    y += s(34) + s(16);

    // busca, filtros e ordenação
    float sw = std::min(s(300), (lx1 - lx0) * 0.4f);
    input("##search", "Buscar servidor, IP ou #tag", A->search, sizeof A->search, ImVec2(lx0, y), sw, s(24));
    iconSearch(dl, ImVec2(lx0 + s(22), y + s(19)), s(15), col::dim);
    float tx = lx0 + sw + s(18);
    if (tx + s(330) < lx1 - s(200)) {
        toggle(dl, "hideoff", "Ocultar offline", &A->hideOff, ImVec2(tx, y + s(7)));
        tx = ImGui::GetItemRectMax().x + s(18);
        toggle(dl, "hideempty", "Ocultar vazios", &A->hideEmpty, ImVec2(tx, y + s(7)));
    }
    {
        static const char* sorts[] = {"Mais jogadores", "Menor ping", "Nome (A–Z)"};
        float cw = s(190);
        ImVec2 ca(lx1 - cw, y), cb(lx1, y + s(38));
        bool hov;
        if (hit("sortbtn", ca, cb, &hov)) ImGui::OpenPopup("##sortpop");
        dl->AddRectFilled(ca, cb, hov ? col::hover : col::panel2, s(10));
        dl->AddRect(ca, cb, col::border, s(10), 0, s(1));
        text(dl, F.sm, ImVec2(ca.x + s(12), y + s(11)), col::dim, "Ordenar:");
        text(dl, F.semiSmall, ImVec2(ca.x + s(12) + textSize(F.sm, "Ordenar: ").x, y + s(11)), col::text, sorts[A->sort]);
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
                if (h) pdl->AddRectFilled(p, ImVec2(p.x + cw - s(16), p.y + s(34)), col::hover, s(8));
                text(pdl, F.semiSmall, ImVec2(p.x + s(12), p.y + s(9)), A->sort == k ? col::cyan : col::text, sorts[k]);
                if (A->sort == k) iconCheck(pdl, ImVec2(p.x + cw - s(36), p.y + s(17)), s(14), col::cyan);
            }
            ImGui::EndPopup();
        }
    }
    y += s(38) + s(16);

    // lista
    std::vector<Row> rows = visibleRows();
    ImVec2 la(lx0, y), lb(lx1, b.y);
    dl->AddRectFilled(la, lb, alpha(col::panel, 0.92f), s(16));
    dl->AddRect(la, lb, col::border, s(16), 0, s(1));
    float hh = s(38);
    float lw = lx1 - lx0;
    float colPlayers = lx1 - s(300), colPing = lx1 - s(150), colStar = lx1 - s(48);
    float hy = y + (hh - textSize(F.tiny, "S").y) * 0.5f;
    textSpaced(dl, F.tiny, ImVec2(lx0 + s(20), hy), col::dim, "SERVIDOR", s(2));
    textSpaced(dl, F.tiny, ImVec2(colPlayers, hy), col::dim, "JOGADORES", s(2));
    textSpaced(dl, F.tiny, ImVec2(colPing, hy), col::dim, "PING", s(2));
    dl->AddLine(ImVec2(lx0 + s(12), y + hh), ImVec2(lx1 - s(12), y + hh), col::border);

    ImGui::SetCursorScreenPos(ImVec2(lx0 + s(6), y + hh + s(4)));
    ImGui::BeginChild("list", ImVec2(lw - s(12), b.y - y - hh - s(10)), 0, ImGuiWindowFlags_NoBackground);
    ImDrawList* ldl = ImGui::GetWindowDrawList();
    float rowH = s(66);
    float rw = ImGui::GetContentRegionAvail().x;
    if (rows.empty()) {
        ImVec2 p = ImGui::GetCursorScreenPos();
        const char* t = A->sub == Sub::Favorites ? "Você ainda não favoritou servidores. Clique na estrela de um servidor."
                      : A->sub == Sub::Recent ? "Os servidores em que você jogar aparecem aqui." : "Nenhum servidor encontrado.";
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
                gradRect(ldl, ra, rb, alpha(col::pink, 0.22f * sv), alpha(col::purple, 0.06f * sv), s(12));
                ldl->AddRect(ra, rb, alpha(col::pink, 0.6f * sv), s(12), 0, s(1));
                gradRect(ldl, ImVec2(ra.x, ra.y + s(12)), ImVec2(ra.x + s(3), rb.y - s(12)), col::pink, col::orange, s(2), false);
            }
            if (hv > 0 && sv < 1) ldl->AddRectFilled(ra, rb, alpha(col::hover, hv * 0.7f * (1 - sv)), s(12));
            serverTile(ldl, ImVec2(p.x + s(14), p.y + s(13)), ImVec2(p.x + s(54), p.y + s(53)), r.info.display(), s(10), F.h2);
            float nx = p.x + s(68), nw = colPlayers - nx - s(16);
            text(ldl, F.semi, ImVec2(nx, p.y + s(12)), col::text, ellipsize(F.semi, r.info.display(), nw).c_str());
            if (r.info.tags.empty()) {
                text(ldl, F.sm, ImVec2(nx, p.y + s(36)), col::dim, r.info.key().c_str());
            } else {
                float tx2 = nx;
                for (auto& t : r.info.tags) {
                    std::string tt = "#" + t;
                    float tw = textSize(F.tiny, tt.c_str()).x + s(14);
                    if (tx2 + tw > nx + nw) break;
                    chip(ldl, ImVec2(tx2, p.y + s(35)), tt.c_str(), col::cyan, alpha(col::cyan, 0.09f));
                    tx2 += tw + s(5);
                }
            }
            // jogadores
            iconUsers(ldl, ImVec2(colPlayers + s(7), p.y + s(24)), s(14), col::muted);
            text(ldl, F.semi, ImVec2(colPlayers + s(20), p.y + s(14)), col::text, playersText(r).c_str());
            if (r.info.maxPlayers > 0) {
                float bx = colPlayers, bw = s(100);
                ldl->AddRectFilled(ImVec2(bx, p.y + s(40)), ImVec2(bx + bw, p.y + s(44)), col::panel2, s(2));
                float f = std::min(1.f, (float)r.info.players / r.info.maxPlayers);
                if (f > 0.02f) gradRect(ldl, ImVec2(bx, p.y + s(40)), ImVec2(bx + bw * f, p.y + s(44)), col::cyan, col::pink, s(2));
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
            if (shov) ldl->AddRectFilled(sa, sb, col::hover, s(8));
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

float settingsCard(ImDrawList* dl, ImVec2 a, float w, float h, IconFn icon, ImU32 accent, const char* title, const char* sub) {
    ImVec2 b(a.x + w, a.y + h);
    dl->AddRectFilled(a, b, col::panel, s(16));
    dl->AddRect(a, b, col::border, s(16), 0, s(1));
    dl->AddCircleFilled(ImVec2(a.x + s(38), a.y + s(38)), s(18), alpha(accent, 0.15f));
    icon(dl, ImVec2(a.x + s(38), a.y + s(38)), s(18), accent);
    text(dl, F.h2, ImVec2(a.x + s(68), a.y + s(18)), col::text, title);
    text(dl, F.sm, ImVec2(a.x + s(68), a.y + s(42)), col::muted, sub);
    return a.y + s(76);
}

void pathBox(ImDrawList* dl, ImVec2 a, float w, const std::string& p, const char* empty) {
    ImVec2 b(a.x + w, a.y + s(40));
    dl->AddRectFilled(a, b, col::panel2, s(10));
    dl->AddRect(a, b, col::border, s(10), 0, s(1));
    iconFolder(dl, ImVec2(a.x + s(20), a.y + s(20)), s(15), col::dim);
    std::string t = p.empty() ? empty : ellipsize(F.sm, p, w - s(48));
    text(dl, F.sm, ImVec2(a.x + s(38), a.y + (s(40) - textSize(F.sm, "A").y) * 0.5f), p.empty() ? col::dim : col::text, t.c_str());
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
    text(dl, F.h1, ImVec2(o.x, y), col::text, "Configurações");
    text(dl, F.body, ImVec2(o.x, y + s(36)), col::muted, "Jogador, pasta do GTA VI, cliente online e preferências do launcher.");
    y += s(76);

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
        float y2 = settingsCard(dl, p, cw, h, iconUsers, col::pink, "Perfil", "Como você aparece para os outros jogadores.");
        text(dl, F.semiSmall, ImVec2(p.x + s(24), y2), col::text, "Nome de jogador");
        if (A->focusPlayer) { ImGui::SetKeyboardFocusHere(); A->focusPlayer = false; }
        input("##player", "Seu nome no online", A->player, 21, ImVec2(p.x + s(24), y2 + s(24)), std::min(s(360), cw - s(48)));
        if (ImGui::IsItemEdited()) A->set.player = A->player;
        if (ImGui::IsItemDeactivated()) A->set.save();
        bool valid = !lv::sanitizePlayer(A->player).empty() && lv::sanitizePlayer(A->player) == std::string(A->player);
        float vy = y2 + s(80);
        if (valid) iconCheck(dl, ImVec2(p.x + s(32), vy + s(8)), s(14), col::cyan);
        else iconWarn(dl, ImVec2(p.x + s(32), vy + s(8)), s(14), col::yellow);
        text(dl, F.sm, ImVec2(p.x + s(46), vy), valid ? col::muted : col::yellow,
             valid ? "Nome válido." : "Use 3 a 20 caracteres: letras, números, espaço, - e _.");
    }
    // jogo original
    {
        float h = s(262);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconShield, A->gameOk == 1 ? col::cyan : A->gameOk == 2 ? col::bad : col::muted,
                                "GTA VI (jogo original)", "Obrigatório: o online só abre com o jogo instalado e íntegro.");
        text(dl, F.semiSmall, ImVec2(p.x + s(24), y2), col::text, "Pasta de instalação");
        pathBox(dl, ImVec2(p.x + s(24), y2 + s(24)), cw - s(48), A->set.gamePath, "Não definida (escolha em Localizar)");
        float by = y2 + s(76);
        if (button(dl, "locate", "Localizar", ImVec2(p.x + s(24), by), ImVec2(s(130), s(38)), Btn::Secondary, !A->busy, iconFolder))
            A->later.push_back(locateGame);
        if (button(dl, "verify", "Verificar arquivos", ImVec2(p.x + s(164), by), ImVec2(s(176), s(38)), Btn::Secondary, !A->busy, iconRefresh))
            startJob([] { doRefresh(true); });
        std::string line = A->gameChip + (A->gameLine.empty() ? "" : "  ·  " + A->gameLine);
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(52)), A->gameOk == 2 ? col::bad : col::muted, ellipsize(F.sm, line, cw - s(48)).c_str());
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(72)), col::dim,
             ellipsize(F.sm, "Também pode ser definida em game.path no launcher.config.json.", cw - s(48)).c_str());
    }
    // cliente
    {
        float h = s(244);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconDownload, A->st == St::Ready ? col::cyan : col::orange, "Cliente Leonida Online",
                                "Arquivos baixados pelo launcher para o modo online.");
        text(dl, F.semiSmall, ImVec2(p.x + s(24), y2), col::text, "Pasta do cliente");
        pathBox(dl, ImVec2(p.x + s(24), y2 + s(24)), cw - s(48), A->set.installDir, "—");
        float by = y2 + s(76);
        if (button(dl, "chdir", "Alterar", ImVec2(p.x + s(24), by), ImVec2(s(110), s(38)), Btn::Secondary, !A->busy, iconFolder))
            A->later.push_back(chooseClientDir);
        if (button(dl, "opendir", "Abrir pasta", ImVec2(p.x + s(144), by), ImVec2(s(130), s(38)), Btn::Secondary, true))
            A->later.push_back([d = A->set.installDir] { try { lv::createDirs(lv::u8path(d)); } catch (...) {} plat::openPath(lv::u8path(d)); });
        bool canRepair = !A->busy && A->manifest && (A->st == St::Ready || A->st == St::Repair || A->st == St::Update);
        if (button(dl, "repair", "Reparar arquivos", ImVec2(p.x + s(284), by), ImVec2(s(160), s(38)), Btn::Secondary, canRepair, iconRefresh))
            startJob(doInstall);
        std::string v = A->manifest ? "Versão disponível: v" + A->manifest->version + " · " + lv::formatBytes((double)A->manifest->totalBytes())
                                    : "Versão disponível: —";
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(52)), col::muted, v.c_str());
    }
    // launcher
    {
        float h = s(272);
        ImVec2 p = place(h);
        float y2 = settingsCard(dl, p, cw, h, iconGear, col::purple, "Launcher", "Preferências e arquivo de configuração.");
        bool v = A->set.closeOnPlay;
        if (toggle(dl, "closeplay", "Fechar o launcher ao iniciar o jogo", &v, ImVec2(p.x + s(24), y2))) {
            A->set.closeOnPlay = v;
            A->set.save();
        }
        bool dv = A->set.showDiscord;
        if (toggle(dl, "showdiscord", "Mostrar no Discord o que estou jogando", &dv, ImVec2(p.x + s(24), y2 + s(34)))) {
            A->set.showDiscord = dv;
            A->set.save();
        }
        if (A->cfg.discord.applicationId.empty())
            text(dl, F.sm, ImVec2(p.x + s(24) + s(330), y2 + s(38)), col::dim, "(defina discord.applicationId na config)");
        else if (A->presence && A->presence->connected())
            text(dl, F.sm, ImVec2(p.x + s(24) + s(330), y2 + s(38)), col::cyan, "conectado ao Discord");
        float by = y2 + s(76);
        if (button(dl, "opencfg", "Abrir launcher.config.json", ImVec2(p.x + s(24), by), ImVec2(s(240), s(38)), Btn::Secondary, true))
            A->later.push_back([] { plat::openPath(A->cfgPath); });
        if (button(dl, "reloadsrv", "Atualizar servidores", ImVec2(p.x + s(274), by), ImVec2(s(190), s(38)), Btn::Secondary, true, iconRefresh)) {
            pollNow();
            showToast("Atualizando servidores…");
        }
        std::string about = std::string("Leonida VI Online · Launcher ") + kVersion + " (C++ / DirectX 11)";
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(56)), col::muted, about.c_str());
        text(dl, F.sm, ImVec2(p.x + s(24), by + s(76)), col::dim,
             ellipsize(F.sm, "Projeto independente. Não afiliado a nenhuma empresa de jogos.", cw - s(48)).c_str());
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
    glowRect(dl, a, b, col::pink, s(18), 0.9f);
    dl->AddRectFilled(a, b, col::panel, s(18));
    viceScene(dl, a, ImVec2(b.x, a.y + s(110)), 3, true, true);
    dl->AddRectFilledMultiColor(ImVec2(a.x, a.y + s(60)), ImVec2(b.x, a.y + s(110)), IM_COL32(20, 13, 38, 0), IM_COL32(20, 13, 38, 0),
                                col::panel, col::panel);
    roundMask(dl, a, ImVec2(b.x, a.y + s(130)), s(18), IM_COL32(5, 3, 10, 255), 0, true, false);
    dl->AddRect(a, b, alpha(col::pink, 0.6f), s(18), 0, s(1));
    ImVec2 ic(a.x + s(48), a.y + s(110));
    dl->AddCircleFilled(ic, s(26), col::panel2);
    dl->AddCircle(ic, s(26), col::pink, 0, s(1.5f));
    iconFolder(dl, ic, s(24), col::pink);
    float x = a.x + s(32), y = a.y + s(150);
    text(dl, F.h1, ImVec2(x, y), col::text, "Onde está o GTA VI?");
    y += s(40);
    std::string msg = "Para jogar online você precisa do GTA VI original instalado. Selecione a pasta de instalação do jogo"
                      " (a que contém " + (A->gc ? A->gc->executable : std::string("o executável")) + ").\n"
                      "Dá para mudar depois em Configurações ou no campo game.path do launcher.config.json.";
    text(dl, F.body, ImVec2(x, y), col::muted, msg.c_str(), sz.x - s(64));
    float by = b.y - s(32) - s(48);
    if (button(dl, "pick", "Selecionar pasta", ImVec2(x, by), ImVec2(s(220), s(48)), Btn::Primary, true, iconFolder)) {
        ImGui::CloseCurrentPopup();
        A->later.push_back(locateGame);
    }
    if (button(dl, "notnow", "Agora não", ImVec2(x + s(232), by), ImVec2(s(140), s(48)), Btn::Ghost, true)) ImGui::CloseCurrentPopup();
    ImGui::EndPopup();
}

void updatePresence() {
    bool want = A->set.showDiscord && !A->cfg.discord.applicationId.empty();
    if (!want) { A->presence.reset(); return; }
    if (!A->presence) {
        A->presence = std::make_unique<lvdiscord::Presence>(A->cfg.discord.applicationId);
        A->menuSince = lvdiscord::unixNow();
    }
    if (A->gameProcess) {
        if (WaitForSingleObject((HANDLE)A->gameProcess.get(), 0) == WAIT_TIMEOUT) return; // jogo aberto: presença é do cliente
        A->gameProcess.reset();
        A->menuSince = lvdiscord::unixNow();
    }
    lvdiscord::Activity a;
    a.largeImage = A->cfg.discord.largeImage;
    a.largeText = "Leonida VI Online";
    a.details = "No launcher";
    a.state = A->busy ? (A->progLabel.find("Baixando") != std::string::npos ? "Baixando o cliente" : "Verificando o GTA VI")
            : A->page == Page::Servers ? "Escolhendo servidor"
            : A->page == Page::Settings ? "Nas configurações" : "Na tela inicial";
    a.startTime = A->menuSince;
    if (!A->cfg.discord.downloadUrl.empty()) a.buttons.push_back({"Baixar o Leonida VI Online", A->cfg.discord.downloadUrl});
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
    dl->AddRectFilled(a, b, alpha(IM_COL32(24, 15, 46, 255), t), s(21));
    dl->AddRect(a, b, alpha(col::cyan, 0.6f * t), s(21), 0, s(1));
    iconCheck(dl, ImVec2(a.x + s(22), a.y + h * 0.5f), s(14), alpha(col::cyan, t));
    text(dl, F.semiSmall, ImVec2(a.x + s(36), a.y + (h - ts.y) * 0.5f), alpha(col::text, t), A->toast.c_str());
}

// ================================================================== console F8 (igual ao FiveM)

art::F8Console g_con;

void consoleCommand(const std::string& line) {
    std::string cmd = line.substr(0, line.find(' '));
    std::string arg = line.find(' ') == std::string::npos ? "" : line.substr(line.find(' ') + 1);
    for (auto& ch : cmd) ch = (char)tolower((unsigned char)ch);
    if (cmd == "connect") {
        if (arg.empty()) return g_con.print("uso: connect ip[:porta]   (ex.: connect 26.12.34.56:30120)", col::bad);
        snprintf(A->direct, sizeof A->direct, "%s", arg.c_str());
        A->error.clear();
        connectDirect();
        if (!A->error.empty()) g_con.print("erro: " + A->error, col::bad);
        else g_con.print("abrindo o jogo e conectando em " + arg + "…", col::cyan);
    } else if (cmd == "name" || cmd == "nome") {
        std::string n = lv::sanitizePlayer(arg);
        if (n.empty()) return g_con.print("uso: name <seu nome> (3 a 20 letras, números, espaço, - ou _)", col::bad);
        A->set.player = n;
        snprintf(A->player, sizeof A->player, "%s", n.c_str());
        A->set.save();
        g_con.print("nome de jogador: " + n, col::cyan);
    } else if (cmd == "servers" || cmd == "list") {
        if (A->rows.empty()) g_con.print("nenhum servidor na lista", col::muted);
        for (auto& r : A->rows)
            g_con.print(r.info.key() + "  " + r.info.display() +
                            (r.online == 1 ? "  · " + std::to_string(r.info.players) + "/" + std::to_string(r.info.maxPlayers) + " · " + std::to_string(r.ms) + " ms"
                                           : r.online == 0 ? "  · offline" : ""),
                        r.online == 0 ? col::muted : col::text);
    } else if (cmd == "refresh") {
        startJob([] { doRefresh(true); });
        g_con.print("verificando o jogo e atualizando a lista…", col::muted);
    } else if (cmd == "status") {
        g_con.print(A->status + (A->gameLine.empty() ? "" : " · " + A->gameLine));
    } else if (cmd == "quit" || cmd == "exit") {
        plat::close();
    } else if (cmd == "help" || cmd == "ajuda") {
        g_con.print("connect <ip:porta>   abre o jogo já conectado nesse servidor (porta padrão 30120)");
        g_con.print("name <nome>          muda seu nome de jogador");
        g_con.print("servers · refresh · status · clear · quit");
        g_con.print("Comandos dos scripts (car, dv, pos…) são digitados no F8 do jogo, depois de entrar no servidor.", col::muted);
    } else {
        g_con.print("comando desconhecido: " + cmd + " (digite help)", col::bad);
    }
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
    k[ImGuiCol_ModalWindowDimBg] = ImVec4(0.02f, 0.01f, 0.05f, 0.72f);
    k[ImGuiCol_NavHighlight] = c(alpha(col::cyan, 0.6f));
    st.ScaleAllSizes(art::S);
    st.ItemSpacing = ImVec2(0, 0);
}

} // namespace

// ================================================================== API

void init() {
    A = new App();
    A->cfgPath = lv::exeDir() / L"launcher.config.json";
    A->cfg = lv::LauncherConfig::load(A->cfgPath, &A->cfgError);
    A->set = lv::UserSettings::load();
    if (A->cfg.launchArgs.empty())
        A->cfg.launchArgs = {"-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}"};
    for (auto& s : A->cfg.servers) A->rows.push_back({s});
    A->selKey = A->set.lastServer;
    snprintf(A->player, sizeof A->player, "%s", A->set.player.c_str());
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
    dl->AddRectFilled(ImVec2(0, 0), W, col::bg);
    glowBlob(dl, ImVec2(W.x * 0.12f, s(40)), s(520), col::purple, 0.22f);
    glowBlob(dl, ImVec2(W.x * 0.98f, W.y * 0.95f), s(600), col::pink, 0.10f);

    header(dl, W);
    ImVec2 ca(s(kPad), s(kHeader) + s(20)), cb(W.x - s(kPad), W.y - s(kStatus) - s(20));
    if (!A->error.empty()) ca.y += errorBanner(dl, ca, cb.x) + s(16);
    switch (A->page) {
    case Page::Home: pageHome(ca, cb); break;
    case Page::Servers: pageServers(dl, ca, cb); break;
    case Page::Settings: pageSettings(ca, cb); break;
    }
    statusBar(dl, W);
    updatePresence();
    toastDraw(ImGui::GetForegroundDrawList(), W);
    firstRunModal();
    ImGui::End();
    if (!g_con.onCommand) {
        g_con.onCommand = consoleCommand;
        g_con.print("Leonida VI Online — console (F8). Digite help.", col::pink);
    }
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
const char* windowTitle() { return "Leonida VI Online"; }

void shutdown() {
    if (!A) return;
    A->stopping = true;
    A->cancel = true;
    A->pollCv.notify_all();
    A->presence.reset();
    if (A->poller.joinable()) A->poller.join();
    if (A->job.joinable()) A->job.join();
    std::lock_guard lk(A->m);
    A->set.save();
}

} // namespace ui
