// 6M-Setup.exe — o bootstrapper do multiSIX (como o iniciador do FiveM). Roda em TODA abertura:
//  1. baixa a lista do canal (stable/beta) e confere a assinatura ECDSA P-256 (chave pública abaixo);
//  2. atualiza a si mesmo, depois VODKA, launcher, cliente (sixm-core.bin), loader, sixm-play e voz em
//     %LOCALAPPDATA%\VODKA, conferindo o SHA-256 de cada arquivo e consertando o que estiver diferente;
//  3. nunca mexe na pasta do jogo (só o remendo do bindings.ini que já existia) e nunca copia saves;
//  4. reabre o launcher (6M.exe --from-setup [--connect host:porta]).
// Lista: hosting/setup-manifest[-beta].json + .sig, gerada por scripts/release.sh.
// Uso: 6M-Setup.exe [--channel stable|beta] [--connect host:porta] [--update] [--repair] [-manifest URL] [-dest PASTA]
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <bcrypt.h>
#include <commctrl.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <shellapi.h>
#include <shlwapi.h>
#include <windowsx.h>
#include <algorithm>
#include <cmath>
#include <map>
namespace Gdiplus { using std::min; using std::max; }
#include <gdiplus.h>

#include "core/launcher.h"
#include "core/net.h"
#include "core/i18n.h"
#include "setup/setup_plan.h"
#include "webui.h"

#include <thread>
#include <condition_variable>
#include <mutex>

using namespace lv;

static const char* kHostingUrl = "https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/";
// Chave pública (X||Y, P-256) da assinatura das listas. A privada fica fora do repositório (scripts/release.sh).
static const char* kReleasePubKey =
    "4ed9943b751b37da567e67246a3995e22a627ac47d81899e6f9aab6647a39f66"
    "1ea791b56576ec3113e81380f04aad1ca3a30b807b49a6ef8afd6adae7b8df45";

enum { WM_STATUS = WM_APP + 1, WM_DONE, WM_RETRY };
static HWND gWnd;
static std::atomic<bool> gCancel{false};
static std::atomic<bool> gFinished{false}, gOk{false};
static fs::path gLauncherExe;
static std::atomic<bool> gWebMode{false}; // a janela é o splash.html (WebView2) e não a janela GDI+
static RECT gWebRect{};

struct Opts {
    std::string manifestUrl, channel, connect;
    fs::path dest;
    bool update = false, repair = false, selfUpdated = false;
};
static Opts gOpt;
// fase para a tela nativa mínima (0 instalando, 1 conferindo, 2 baixando, 3 pasta do GTA VI)
static std::atomic<int> gPhase{0};
static void status(const std::string& s, int pct = -1) {
    PostMessageW(gWnd, WM_STATUS, (WPARAM)pct, (LPARAM) new std::wstring(widen(s)));
}
// espera antes de tentar de novo: segundos que faltam e a tentativa (1..12), com o motivo
static void statusRetry(const std::string& why, int secs, int attempt) {
    PostMessageW(gWnd, WM_RETRY, MAKEWPARAM(secs, attempt), (LPARAM) new std::wstring(widen(why)));
}

static fs::path knownDir(REFKNOWNFOLDERID id) {
    PWSTR p = nullptr;
    fs::path out;
    if (SUCCEEDED(SHGetKnownFolderPath(id, 0, nullptr, &p))) out = p;
    CoTaskMemFree(p);
    return out;
}

// v106c: erro que vem de cache velho do GitHub logo depois de um release (lista nova x arquivo velho, ou o contrário).
// Quem chama relê a lista e tenta de novo por ~2 min.
struct Stale : Error {
    using Error::Error;
};

static void download(const std::string& url, const fs::path& dest, const setup::File& f,
                     const std::function<void(int64_t)>& progress) {
    fs::path part = dest;
    part += L".part";
    createDirs(dest.parent_path());
    removeFile(part);
    {
        HANDLE h = CreateFileW(part.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (h == INVALID_HANDLE_VALUE) throw Error(trf("Não consegui gravar {1}", {pathStr(part)}));
        Sha256 sha;
        int64_t got = 0;
        try {
            httpStream(url, 0,
                       [&](int st) { if (st != 200) throw Error(trf("Download falhou (HTTP {1}): {2}", {std::to_string(st), f.path})); },
                       [&](const char* d, size_t n) {
                           DWORD w = 0;
                           if (!WriteFile(h, d, (DWORD)n, &w, nullptr) || w != n) throw Error(trf("Disco cheio? Falha ao gravar {1}", {f.path}));
                           sha.update(d, n);
                           got += (int64_t)n;
                           if (got > f.size) throw Stale(trf("Arquivo maior que o esperado: {1}", {f.path}));
                           progress(got);
                       },
                       &gCancel, 60000);
        } catch (...) {
            CloseHandle(h);
            removeFile(part);
            throw;
        }
        CloseHandle(h);
        if (got != f.size || sha.hex() != f.sha256) {
            removeFile(part);
            throw Stale(trf("O arquivo {1} veio corrompido (SHA-256 não bate). Tente de novo.", {f.path}));
        }
    }
    if (!MoveFileExW(part.c_str(), dest.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        removeFile(part);
        throw Error(trf("Não consegui trocar {1}. Feche o jogo, o VODKA e o 6M e rode o instalador de novo.", {f.path}));
    }
}

static std::string pickFolder(const std::wstring& title) {
    std::string out;
    IFileOpenDialog* dlg = nullptr;
    if (FAILED(CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dlg)))) return out;
    DWORD o = 0;
    dlg->GetOptions(&o);
    dlg->SetOptions(o | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
    dlg->SetTitle(title.c_str());
    if (SUCCEEDED(dlg->Show(gWnd))) {
        IShellItem* it = nullptr;
        if (SUCCEEDED(dlg->GetResult(&it))) {
            PWSTR p = nullptr;
            if (SUCCEEDED(it->GetDisplayName(SIGDN_FILESYSPATH, &p))) out = narrow(p);
            CoTaskMemFree(p);
            it->Release();
        }
    }
    dlg->Release();
    return out;
}

// ---- tela nova (WebView2): pergunta da pasta do jogo e espera do clique em "Instalar"
enum { WM_ASKGAME = WM_APP + 40, WM_WEBCMD, WM_RTDONE };
static std::mutex gAskMu;
static std::condition_variable gAskCv;
static bool gAskHas = false;
static std::string gAskReply;
static HANDLE gStartEv = nullptr;      // "Instalar" clicado (primeira instalação)
static bool gFirstRun = false;
static std::atomic<bool> gUserCancel{false};
static std::string gAskExe = "game_scarlett_master.exe";

static std::string askGameWeb(const std::string& found, const std::string& exe) {
    { std::lock_guard<std::mutex> l(gAskMu); gAskHas = false; }
    PostMessageW(gWnd, WM_ASKGAME, 0, (LPARAM) new std::wstring(widen(found + "|" + exe)));
    std::unique_lock<std::mutex> l(gAskMu);
    gAskCv.wait(l, [] { return gAskHas || gCancel; });
    if (gCancel) throw Cancelled();
    return gAskReply;
}
static void replyGame(const std::string& p) {
    { std::lock_guard<std::mutex> l(gAskMu); gAskReply = p; gAskHas = true; }
    gAskCv.notify_all();
}

// Procura o GTA VI sozinho: config do launcher (Steam/Epic/registro) e as pastas mais comuns em cada disco.
static std::string detectGame(const fs::path& cfg, const std::string& exe) {
    try {
        LauncherConfig c = LauncherConfig::load(cfg);
        if (c.game.steamFolderName.empty()) c.game.steamFolderName = "Grand Theft Auto VI";
        if (auto f = findGame(c.game, exe, {})) return pathStr(*f);
    } catch (...) {}
    static const wchar_t* rel[] = {L"Program Files\\Rockstar Games\\Grand Theft Auto VI", L"Program Files\\Rockstar Games\\GTA VI",
                                   L"Program Files (x86)\\Steam\\steamapps\\common\\Grand Theft Auto VI", L"SteamLibrary\\steamapps\\common\\Grand Theft Auto VI",
                                   L"Steam\\steamapps\\common\\Grand Theft Auto VI", L"Program Files\\Epic Games\\GTAVI", L"Epic Games\\GTAVI",
                                   L"XboxGames\\Grand Theft Auto VI\\Content", L"Games\\Grand Theft Auto VI", L"Jogos\\Grand Theft Auto VI",
                                   L"Grand Theft Auto VI", L"GTA VI", L"GTA6", L"GTAVI"};
    DWORD drives = GetLogicalDrives();
    for (int d = 2; d < 26; d++) {
        if (!(drives & (1u << d))) continue;
        wchar_t root[4] = {wchar_t(L'A' + d), L':', L'\\', 0};
        if (GetDriveTypeW(root) != DRIVE_FIXED) continue;
        for (auto r : rel) {
            fs::path p = fs::path(root) / r;
            if (setup::looksLikeGameDir(p, exe)) return pathStr(p);
        }
    }
    return {};
}

// Pasta do GTA VI: o launcher do 6M guarda em game.path do launcher.config.json (saveConfigGamePath).
// O VODKA pede a pasta do jogo dele mesmo na primeira vez em "Play" (README do VODKA).
static std::string askGamePath(const fs::path& cfg, const std::string& exe) {
    std::string cur;
    try {
        auto j = nlohmann::json::parse(readFileText(cfg), nullptr, false);
        if (j.is_object() && j.contains("game") && j["game"].is_object()) cur = j["game"].value("path", "");
    } catch (...) {}
    if (!cur.empty() && setup::looksLikeGameDir(u8path(cur), exe)) return setup::fixBindingsFile(u8path(cur)), cur;
    if (gWebMode) {
        std::string p = askGameWeb(detectGame(cfg, exe), exe);
        if (p.empty() || !setup::looksLikeGameDir(u8path(p), exe)) return {};
        saveConfigGamePath(cfg, p);
        setup::fixBindingsFile(u8path(p));
        return p;
    }
    std::wstring msg = widen(trf("Agora escolha a pasta do GTA VI.\n\nÉ a pasta onde está o arquivo {1}.", {exe}));
    MessageBoxW(gWnd, msg.c_str(), widen(tr("6M - pasta do jogo")).c_str(), MB_OK | MB_ICONINFORMATION);
    for (;;) {
        std::string p = pickFolder(widen(trf("Escolha a pasta do GTA VI (com {1})", {exe})));
        if (p.empty()) return {};
        if (setup::looksLikeGameDir(u8path(p), exe)) {
            saveConfigGamePath(cfg, p);
            setup::fixBindingsFile(u8path(p));
            return p;
        }
        std::wstring m = widen(trf("Nessa pasta não tem o {1}.\n\nQuer escolher outra pasta?", {exe}));
        if (MessageBoxW(gWnd, m.c_str(), widen(tr("6M - pasta do jogo")).c_str(), MB_YESNO | MB_ICONWARNING) != IDYES) return {};
    }
}

// Atalho na área de trabalho (recria toda vez: conserta atalho antigo que apontava direto para o 6M.exe).
static void shortcutIn(const fs::path& desk, const fs::path& target, const wchar_t* name, const wchar_t* desc) {
    if (desk.empty()) throw Error(tr("Não achei a área de trabalho."));
    IShellLinkW* sl = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&sl)))) throw Error(tr("Não consegui criar o atalho."));
    sl->SetPath(target.c_str());
    sl->SetWorkingDirectory(target.parent_path().c_str());
    sl->SetIconLocation(target.c_str(), 0);
    sl->SetDescription(desc);
    IPersistFile* pf = nullptr;
    HRESULT hr = sl->QueryInterface(IID_PPV_ARGS(&pf));
    if (SUCCEEDED(hr)) hr = pf->Save((desk / (std::wstring(name) + L".lnk")).c_str(), TRUE), pf->Release();
    sl->Release();
    if (FAILED(hr)) throw Error(tr("Não consegui criar o atalho na área de trabalho."));
}
static void shortcut(const fs::path& target, const wchar_t* name, const wchar_t* desc) { shortcutIn(knownDir(FOLDERID_Desktop), target, name, desc); }
// v119c: o atalho agora é "multiSIX" (ícone novo). Os antigos "6M.lnk" da área de trabalho / menu iniciar somem
// (nome novo = o Windows não reaproveita o ícone velho do cache).
static void multisixShortcuts(const fs::path& boot) {
    for (auto id : {FOLDERID_Desktop, FOLDERID_Programs}) {
        fs::path d = knownDir(id);
        if (d.empty()) continue;
        DeleteFileW((d / L"6M.lnk").c_str());
        if (id == FOLDERID_Desktop) shortcutIn(d, boot, L"multiSIX", widen(tr("multiSIX - multiplayer do GTA VI")).c_str());
        else try { shortcutIn(d, boot, L"multiSIX", widen(tr("multiSIX - multiplayer do GTA VI")).c_str()); } catch (...) {}
    }
}

// Assinatura ECDSA P-256 (r||s, 64 bytes em hex no .sig) sobre o SHA-256 dos bytes exatos da lista.
static bool verifySignature(const std::string& data, const std::string& sigHex) {
    std::string pub = setup::unhex(kReleasePubKey), sig = setup::unhex(sigHex), hash = setup::unhex(sha256Bytes(data.data(), data.size()));
    if (pub.size() != 64 || sig.size() != 64 || hash.size() != 32) return false;
    BCRYPT_ALG_HANDLE alg = nullptr;
    BCRYPT_KEY_HANDLE key = nullptr;
    bool ok = false;
    if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_ECDSA_P256_ALGORITHM, nullptr, 0) == 0) {
        std::string blob(sizeof(BCRYPT_ECCKEY_BLOB), '\0');
        auto* h = (BCRYPT_ECCKEY_BLOB*)blob.data();
        h->dwMagic = BCRYPT_ECDSA_PUBLIC_P256_MAGIC;
        h->cbKey = 32;
        blob += pub;
        if (BCryptImportKeyPair(alg, nullptr, BCRYPT_ECCPUBLIC_BLOB, &key, (PUCHAR)blob.data(), (ULONG)blob.size(), 0) == 0) {
            ok = BCryptVerifySignature(key, nullptr, (PUCHAR)hash.data(), 32, (PUCHAR)sig.data(), 64, 0) == 0;
            BCryptDestroyKey(key);
        }
        BCryptCloseAlgorithmProvider(alg, 0);
    }
    return ok;
}

static const wchar_t* kLauncherMutex = L"LeonidaVIOnline.Launcher";
static bool launcherRunning() {
    HANDLE h = OpenMutexW(SYNCHRONIZE, FALSE, kLauncherMutex);
    if (!h) return false;
    CloseHandle(h);
    return true;
}
static bool waitLauncherClosed(int ms) {
    for (int t = 0; t < ms && launcherRunning(); t += 250) Sleep(250);
    return !launcherRunning();
}

static std::string selfPath() {
    wchar_t b[MAX_PATH * 2];
    DWORD n = GetModuleFileNameW(nullptr, b, MAX_PATH * 2);
    return n ? narrow(std::wstring(b, n)) : "";
}

static std::vector<std::wstring> passArgs(bool selfUpdated) {
    std::vector<std::wstring> a;
    if (!gOpt.channel.empty()) a.insert(a.end(), {L"--channel", widen(gOpt.channel)});
    if (!gOpt.connect.empty()) a.insert(a.end(), {L"--connect", widen(gOpt.connect)});
    if (gOpt.update) a.push_back(L"--update");
    if (gOpt.repair) a.push_back(L"--repair");
    if (selfUpdated) a.push_back(L"--selfupdated");
    if (gOpt.manifestUrl.rfind(kHostingUrl, 0) != 0) a.insert(a.end(), {L"-manifest", widen(gOpt.manifestUrl)});
    return a;
}
static std::wstring joinArgs(const std::vector<std::wstring>& v) {
    std::wstring s;
    for (auto& a : v) s += (s.empty() ? L"" : L" ") + quoteArg(a);
    return s;
}

// URL do arquivo com o SHA no fim: o cache do raw.githubusercontent.com não entrega o arquivo velho.
static std::string fileUrl(const setup::Manifest& m, const setup::File& f) { return m.baseUrl + f.path + "?v=" + f.sha256.substr(0, 16); }

static bool syncOne(const setup::Manifest& m, const setup::File& f, const fs::path& dest, int64_t base, int64_t total, const std::string& head) {
    fs::path p = safeJoin(dest, f.path);
    gPhase = 1;
    status(head + trf("Conferindo {1}...", {f.path}), (int)(base * 100 / total));
    auto act = setup::decide(f, fileSize(p), [&] { return sha256File(p, &gCancel); });
    if (act != setup::Action::Download) return false;
    download(fileUrl(m, f), p, f, [&](int64_t got) {
        static DWORD last = 0;
        if (GetTickCount() - last < 150) return;
        last = GetTickCount();
        gPhase = 2;
        status(head + trf("Baixando {1}  {2} de {3}", {f.path, formatBytes((double)got), formatBytes((double)f.size)}),
               (int)((base + got) * 100 / total));
    });
    return true;
}

// Devolve true se o processo deve terminar já (abriu o 6M-Setup novo).
static bool selfUpdate(const setup::Manifest& m, const fs::path& dest) {
    if (m.bootstrapper.empty()) return false;
    const setup::File& f = *m.find(m.bootstrapper);
    fs::path target = safeJoin(dest, f.path), me = u8path(selfPath());
    std::error_code ec;
    bool runningInstalled = fs::equivalent(me, target, ec);
    if (fileSize(target) == f.size && toLower(sha256File(target)) == f.sha256) return false;
    if (gOpt.selfUpdated && runningInstalled) return false; // já trocou uma vez nesta abertura: segue com o que tem
    if (runningInstalled) {
        // Windows deixa renomear o .exe em execução: o antigo vira .old e o novo entra no lugar.
        fs::path old = target;
        old += L".old";
        removeFile(old);
        if (!MoveFileExW(target.c_str(), old.c_str(), MOVEFILE_REPLACE_EXISTING)) throw Error(tr("Não consegui atualizar o 6M-Setup.exe."));
    }
    try {
        status(tr("Atualizando o próprio 6M-Setup..."));
        download(fileUrl(m, f), target, f, [](int64_t) {});
    } catch (...) {
        if (runningInstalled) {
            fs::path old = target;
            old += L".old";
            MoveFileExW(old.c_str(), target.c_str(), MOVEFILE_REPLACE_EXISTING);
        }
        throw;
    }
    if (!runningInstalled) return false; // rodando de Downloads: o instalado já é o novo, este segue
    std::wstring args = joinArgs(passArgs(true));
    if ((INT_PTR)ShellExecuteW(nullptr, L"open", target.c_str(), args.c_str(), target.parent_path().c_str(), SW_SHOWNORMAL) <= 32)
        throw Error(tr("Não consegui reabrir o 6M-Setup atualizado."));
    return true;
}

static std::string readSmall(const fs::path& p) {
    try {
        std::string t = readFileText(p, 4096);
        while (!t.empty() && (t.back() == '\n' || t.back() == '\r' || t.back() == ' ')) t.pop_back();
        return t;
    } catch (...) { return ""; }
}

static void openLauncher(bool afterUpdate) {
    waitLauncherClosed(20000);
    std::vector<std::wstring> a{L"--from-setup"};
    if (!gOpt.connect.empty()) a.insert(a.end(), {L"--connect", widen(gOpt.connect)});
    if (afterUpdate) a.push_back(L"--updated");
    if (gWebMode) { // o launcher novo abre na mesma posição, já no último quadro do splash, e só faz o fade para o início
        a.push_back(L"--handoff");
        a.push_back(L"--rect");
        a.push_back(std::to_wstring(gWebRect.left) + L"," + std::to_wstring(gWebRect.top) + L"," + std::to_wstring(gWebRect.right - gWebRect.left) +
                    L"," + std::to_wstring(gWebRect.bottom - gWebRect.top));
    }
    AllowSetForegroundWindow(ASFW_ANY);
    std::wstring args = joinArgs(a);
    ShellExecuteW(nullptr, L"open", gLauncherExe.c_str(), args.c_str(), gLauncherExe.parent_path().c_str(), SW_SHOWNORMAL);
}

static void work() {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    std::string err, gameMsg;
    bool quit = false, offline = false;
    fs::path dest = gOpt.dest;
    try {
        if (gStartEv && WaitForSingleObject(gStartEv, INFINITE) == WAIT_OBJECT_0 && gCancel) throw Cancelled();
        createDirs(dest);
        // canal: --channel > o que ficou gravado > stable
        std::string channel = gOpt.channel.empty() ? readSmall(dest / L"channel.txt") : gOpt.channel;
        if (!setup::validChannel(channel)) channel = "stable";
        gOpt.channel = channel;
        if (gOpt.manifestUrl.empty()) gOpt.manifestUrl = std::string(kHostingUrl) + setup::manifestFileFor(channel);

        if (launcherRunning()) {
            if (!gOpt.update && !gOpt.repair) { // launcher já aberto: só traz para a frente
                if (HWND w = FindWindowW(L"LeonidaVIOnline", nullptr)) ShowWindow(w, SW_RESTORE), SetForegroundWindow(w);
                quit = true;
                throw Cancelled();
            }
            status(tr("Esperando o launcher fechar..."));
            if (!waitLauncherClosed(20000)) throw Error(tr("Feche o launcher do 6M e abra de novo."));
        }

        setup::Manifest m;
        int changed = 0;
        for (int tentativa = 0;; tentativa++) {
            try {
                changed = 0;
            status(trf("Procurando atualizações (canal {1})...", {channel}));
            std::string text, sig;
            std::string bust = "?t=" + std::to_string(GetTickCount64());
            try {
                text = httpGetText(gOpt.manifestUrl + bust);
                sig = httpGetText(gOpt.manifestUrl + ".sig" + bust, 20000, 4096);
            } catch (const std::exception& e) {
                if (fileSize(dest / L"installed.json") > 0 && fileSize(dest / L"6M-launcher" / L"6M.exe") > 0) {
                    offline = true; // sem internet: abre o que já está instalado (o servidor recusa se a versão for outra)
                    gLauncherExe = dest / L"6M-launcher" / L"6M.exe";
                    throw Cancelled();
                }
                throw Error(trf("Não consegui baixar a lista de arquivos: {1}", {e.what()}));
            }
            if (!verifySignature(text, sig))
                throw Stale(tr("A lista de arquivos não tem a assinatura do multiSIX (arquivo adulterado ou cache velho). Tente de novo em 5 minutos."));
            m = setup::parseManifest(text);
            if (m.channel != channel) throw Error(trf("A lista baixada é do canal {1}, não {2}.", {m.channel, channel}));
            std::string instVer, instChan;
            try {
                auto j = nlohmann::json::parse(readFileText(dest / L"installed.json"), nullptr, false);
                if (j.is_object()) instVer = j.value("version", ""), instChan = j.value("channel", "");
            } catch (...) {}
            if (setup::isRollback(instVer, instChan, m))
                throw Stale(trf("A lista baixada ({1}) é mais velha que a instalada ({2}). Tente de novo em 5 minutos.", {m.version, instVer}));

            if (selfUpdate(m, dest)) {
                quit = true;
                throw Cancelled();
            }

            int64_t total = std::max<int64_t>(1, m.totalBytes()), done = 0;
            for (size_t i = 0; i < m.files.size(); i++) {
                if (gCancel) throw Cancelled();
                auto& f = m.files[i];
                if (f.path != m.bootstrapper)
                    changed += syncOne(m, f, dest, done, total, "(" + std::to_string(i + 1) + "/" + std::to_string(m.files.size()) + ") ");
                done += f.size;
            }
                break;
            } catch (const Stale& e) {
                // v106c: cache velho do GitHub: relê a lista (novo ?t=) e tenta de novo, 12 x 10 s.
                if (tentativa >= 11 || gCancel) throw;
                for (int s = 10; s > 0 && !gCancel; s--) {
                    statusRetry(e.what(), s, tentativa + 1);
                    Sleep(1000);
                }
            }
        }
        gLauncherExe = safeJoin(dest, m.launcher);
        if (fileSize(gLauncherExe) <= 0) throw Error(trf("O launcher não foi instalado: {1}", {m.launcher}));
        gPhase = 3;
        status(tr("Pasta do GTA VI..."), 100);
        std::string g = askGamePath(gLauncherExe.parent_path() / L"launcher.config.json", m.gameExecutable);
        gameMsg = g.empty() ? std::string("\n") + tr("Você não escolheu a pasta do GTA VI: o 6M vai perguntar quando abrir.") : "";
        fs::path boot = m.bootstrapper.empty() ? u8path(selfPath()) : safeJoin(dest, m.bootstrapper);
        multisixShortcuts(boot);
        if (fileSize(dest / L"vodka-launcher.exe") > 0) shortcut(dest / L"vodka-launcher.exe", widen(tr("GTA VI (história)")).c_str(), widen(tr("GTA VI no modo história (para criar o primeiro save)")).c_str());
        writeFileText(dest / L"channel.txt", channel + "\n");
        nlohmann::json inst = {{"version", m.version}, {"channel", channel}, {"clientBuild", m.clientBuild}};
        writeFileText(dest / L"installed.json", inst.dump(2));
        status(changed ? trf("Atualizado ({1} arquivo(s)). Abrindo o 6M...", {std::to_string(changed)}) : std::string(tr("Tudo em dia. Abrindo o 6M...")), 100);
    } catch (const Cancelled&) {
        if (!quit && !offline) err = tr("Instalação cancelada.");
    } catch (const std::exception& e) {
        err = e.what();
    }
    gOk = err.empty() && !quit;
    gFinished = true;
    if (gUserCancel) {
        PostMessageW(gWnd, WM_CLOSE, 1, 0);
    } else if (gWebMode && gOk && (gFirstRun || !gameMsg.empty())) { // tela "Tudo pronto" com o botão Abrir o multiSIX
        PostMessageW(gWnd, WM_DONE, 1, (LPARAM) new std::wstring(widen(gameMsg.empty() ? "" :
            tr("Você escolhe a pasta do GTA VI quando abrir o multiSIX. O atalho multiSIX está na área de trabalho."))));
    } else if (gWebMode && !gOk && !quit) {
        PostMessageW(gWnd, WM_DONE, 0, (LPARAM) new std::wstring(widen(err)));
    } else if (gOk && gameMsg.empty()) {
        if (!gWebMode) openLauncher(gOpt.update); // no splash, a janela abre o launcher quando a animação terminar
        PostMessageW(gWnd, WM_CLOSE, 1, 0); // tudo certo: some sozinho, como o iniciador do FiveM
    } else if (quit) {
        PostMessageW(gWnd, WM_CLOSE, 1, 0);
    } else {
        status(gOk ? trf("Pronto! O multiSIX está instalado em {1}.", {pathStr(dest)}) + gameMsg : trf("Deu erro: {1}", {err}), gOk ? 100 : -1);
        PostMessageW(gWnd, WM_DONE, gOk, 0);
    }
    CoUninitialize();
}

// ================================================================== telas (v119c: tudo no visual novo)
// A janela é uma página só (setup.html = splash aprovado + telas do instalador), embutida no .exe e extraída para
// %TEMP%\6M-Setup-ui-<pid>\ com o WebView2Loader.dll. Telas: boas-vindas, progresso (splash com a % real), pasta do
// GTA VI, erro com "Tentar de novo" e "Tudo pronto". Sem o WebView2 Runtime no PC: uma tela nativa mínima instala o
// Evergreen bootstrapper da Microsoft em silêncio e depois segue na página. Se nem assim abrir, a tela nativa mínima
// faz a instalação inteira (logo + uma linha + %).
static fs::path gUiDir;

static bool resToFile(int id, const fs::path& p) {
    HRSRC r = FindResourceW(nullptr, MAKEINTRESOURCEW(id), (LPCWSTR)RT_RCDATA);
    HGLOBAL g = r ? LoadResource(nullptr, r) : nullptr;
    const void* d = g ? LockResource(g) : nullptr;
    DWORD n = r ? SizeofResource(nullptr, r) : 0;
    if (!d || !n) return false;
    HANDLE h = CreateFileW(p.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) return false;
    DWORD w = 0;
    bool ok = WriteFile(h, d, n, &w, nullptr) && w == n;
    CloseHandle(h);
    return ok;
}

static bool extractUi() {
    wchar_t tmp[MAX_PATH];
    if (!GetTempPathW(MAX_PATH, tmp)) return false;
    std::error_code ec;
    for (auto& e : fs::directory_iterator(fs::path(tmp), ec)) { // sobras de aberturas anteriores (6M-Setup-ui-*, 6M-Setup-wv2-*.dll)
        std::wstring n = e.path().filename().wstring();
        if (n.rfind(L"6M-Setup-ui-", 0) == 0 || n.rfind(L"6M-Setup-wv2-", 0) == 0) { std::error_code e2; fs::remove_all(e.path(), e2); }
    }
    gUiDir = fs::path(tmp) / (L"6M-Setup-ui-" + std::to_wstring(GetCurrentProcessId()));
    fs::create_directories(gUiDir, ec);
    return resToFile(230, gUiDir / L"setup.html") && resToFile(220, gUiDir / L"WebView2Loader.dll");
}

static bool runtimeOk() {
    HMODULE m = LoadLibraryW((gUiDir / L"WebView2Loader.dll").c_str());
    if (!m) return false;
    using Fn = HRESULT(STDAPICALLTYPE*)(PCWSTR, LPWSTR*);
    auto f = (Fn)(void*)GetProcAddress(m, "GetAvailableCoreWebView2BrowserVersionString");
    LPWSTR v = nullptr;
    bool ok = f && SUCCEEDED(f(nullptr, &v)) && v && *v;
    if (v) CoTaskMemFree(v);
    return ok; // a DLL fica carregada: o webui usa a mesma
}

// ---------------------------------------------------------------- tela nativa mínima
namespace nat {
using namespace Gdiplus;
static HWND wnd;
static std::wstring line; // texto da linha (o primeiro vem de runWindow, já no idioma certo)
static int pct = -1;
static bool bad = false, done = false;
static Image* logo = nullptr;
static PrivateFontCollection* fonts = nullptr;
static const int W = 560, H = 320;
static float dpi = 1;

static void paint(HDC hdc) {
    Bitmap buf((INT)(W * dpi), (INT)(H * dpi), PixelFormat32bppPARGB);
    Graphics g(&buf);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
    g.SetInterpolationMode(InterpolationModeHighQualityBicubic);
    g.Clear(Color(255, 7, 6, 5));
    float s = dpi;
    if (logo) {
        float w = 230 * s, h = w * logo->GetHeight() / (float)logo->GetWidth();
        g.DrawImage(logo, RectF((W * s - w) / 2, 84 * s, w, h));
    }
    FontFamily* fam = nullptr;
    INT found = 0;
    if (fonts && fonts->GetFamilyCount() > 0) { static FontFamily ff; fonts->GetFamilies(1, &ff, &found); fam = &ff; }
    FontFamily seg(L"Segoe UI");
    Font f(found ? fam : &seg, 12.5f * s, FontStyleRegular, UnitPixel);
    StringFormat sf;
    sf.SetAlignment(StringAlignmentCenter);
    std::wstring t = line + (pct >= 0 && !bad && !done ? L"  ·  " + std::to_wstring(pct) + L"%" : L"");
    SolidBrush b(bad ? Color(255, 224, 100, 74) : Color(255, 185, 154, 94));
    g.DrawString(t.c_str(), (INT)t.size(), &f, RectF(30 * s, 196 * s, (W - 60) * s, 80 * s), &sf, &b);
    Pen x(Color(120, 255, 255, 255), 1.1f * s);
    g.DrawLine(&x, (W - 28) * s, 16 * s, (W - 18) * s, 26 * s);
    g.DrawLine(&x, (W - 28) * s, 26 * s, (W - 18) * s, 16 * s);
    Graphics(hdc).DrawImage(&buf, 0, 0);
}
static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp);
static void create(HINSTANCE inst) {
    fonts = new PrivateFontCollection();
    HRSRC r = FindResourceW(nullptr, MAKEINTRESOURCEW(205), (LPCWSTR)RT_RCDATA);
    if (r) fonts->AddMemoryFont(LockResource(LoadResource(nullptr, r)), (INT)SizeofResource(nullptr, r));
    if (HRSRC lr = FindResourceW(nullptr, MAKEINTRESOURCEW(210), (LPCWSTR)RT_RCDATA)) {
        IStream* st = SHCreateMemStream((const BYTE*)LockResource(LoadResource(nullptr, lr)), SizeofResource(nullptr, lr));
        if (st) { logo = Image::FromStream(st); st->Release(); }
    }
    WNDCLASSW wc{};
    wc.style = CS_DROPSHADOW;
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
    wc.lpszClassName = L"SixMSetupMini";
    RegisterClassW(&wc);
    dpi = GetDpiForSystem() / 96.f;
    RECT wa{};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &wa, 0);
    int w = (int)(W * dpi), hh = (int)(H * dpi);
    wnd = CreateWindowExW(WS_EX_APPWINDOW, L"SixMSetupMini", L"multiSIX", WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
                          wa.left + (wa.right - wa.left - w) / 2, wa.top + (wa.bottom - wa.top - hh) / 2, w, hh, nullptr, nullptr, inst, nullptr);
    gWnd = wnd;
    ShowWindow(wnd, SW_SHOW);
}
static void set(const std::wstring& l, int p = -1, bool isBad = false) { line = l, pct = p, bad = isBad; if (wnd) InvalidateRect(wnd, nullptr, FALSE); }
} // namespace nat

namespace web { static bool start(HINSTANCE i, int show); static HINSTANCE inst; }

// texto curto da tela nativa a partir do status do instalador
static std::wstring shortStatus(const std::wstring&) {
    int p = gPhase;
    return widen(tr(p == 2 ? "Baixando o multiSIX" : p == 1 ? "Conferindo os arquivos" : p == 3 ? "Pasta do GTA VI" : "Instalando o multiSIX"));
}

static void installRuntimeThread() {
    bool ok = false;
    try {
        fs::path exe = gUiDir / L"MicrosoftEdgeWebview2Setup.exe";
        HANDLE h = CreateFileW(exe.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (h == INVALID_HANDLE_VALUE) throw Error("temp");
        try {
            httpStream("https://go.microsoft.com/fwlink/p/?LinkId=2124703", 0,
                       [](int st) { if (st != 200) throw Error("HTTP " + std::to_string(st)); },
                       [&](const char* d, size_t n) { DWORD w = 0; if (!WriteFile(h, d, (DWORD)n, &w, nullptr) || w != n) throw Error("disco"); }, &gCancel, 60000);
        } catch (...) { CloseHandle(h); throw; }
        CloseHandle(h);
        PostMessageW(gWnd, WM_STATUS, (WPARAM)-1, (LPARAM) new std::wstring(widen(tr("Instalando o componente do Windows (WebView2)"))));
        std::wstring cmd = L"\"" + exe.wstring() + L"\" /silent /install";
        STARTUPINFOW si{sizeof si};
        PROCESS_INFORMATION pi{};
        if (CreateProcessW(nullptr, cmd.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr, gUiDir.c_str(), &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 10 * 60 * 1000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
        ok = runtimeOk();
    } catch (...) {}
    PostMessageW(gWnd, WM_RTDONE, ok, 0);
}

static void startWork() {
    gFinished = false, gOk = false, gCancel = false;
    std::thread(work).detach();
}

static LRESULT CALLBACK nat::proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_STATUS: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        if (!s->empty() && s->find(L"WebView2") != std::wstring::npos) set(*s);
        else set(shortStatus(*s), (int)wp);
        return 0;
    }
    case WM_RETRY: delete (std::wstring*)lp; set(widen(trf("Nova tentativa em {1} s", {std::to_string(LOWORD(wp))}))); return 0;
    case WM_DONE: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        done = true;
        if (wp) set(widen(tr("Tudo pronto. Abrindo o multiSIX…"))), openLauncher(gOpt.update), SetTimer(h, 9, 1500, nullptr);
        else set(widen(trf("Algo deu errado. {1}\nFeche e abra o instalador de novo.", {s ? narrow(*s) : std::string()})), -1, true);
        return 0;
    }
    case WM_TIMER: if (wp == 9) DestroyWindow(h); return 0;
    case WM_RTDONE:
        if (wp && web::start(web::inst, SW_SHOW)) { // runtime instalado: segue na página (esta some quando a página pintar)
            return 0;
        }
        set(widen(tr("Instalando o multiSIX")), 0);
        startWork();
        return 0;
    case WM_CLOSE:
        if (wp == 1 || gFinished || done) { DestroyWindow(h); return 0; }
        if (MessageBoxW(h, widen(tr("Parar a instalação?")).c_str(), L"multiSIX", MB_YESNO | MB_ICONQUESTION) == IDYES) gCancel = true, gUserCancel = true, replyGame("");
        return 0;
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: { PAINTSTRUCT ps; HDC dc = BeginPaint(h, &ps); paint(dc); EndPaint(h, &ps); return 0; }
    case WM_NCHITTEST: {
        POINT p{GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        ScreenToClient(h, &p);
        if (p.x > (W - 44) * dpi && p.y < 40 * dpi) return HTCLIENT;
        return HTCAPTION;
    }
    case WM_LBUTTONUP: PostMessageW(h, WM_CLOSE, 0, 0); return 0;
    case WM_DESTROY: if (gWnd == h) PostQuitMessage(0); return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

// ---------------------------------------------------------------- a página
namespace web {
enum { WM_SPLASHDONE = WM_APP + 30, WM_HANDOFF = WM_APP + 20 };
static HWND wnd;
static bool shown = false, finishing = false, launched = false, started = false;
static ULONGLONG t0;
static int lastPct = -1;

static void js(const std::wstring& s) { webui::exec(s); }
static std::wstring jstr(const std::wstring& s) {
    std::wstring o = L"\"";
    for (wchar_t c : s) {
        if (c == L'"' || c == L'\\') o += L'\\', o += c;
        else if (c == L'\n') o += L"\\n";
        else if (c < 32) o += L' ';
        else o += c;
    }
    return o + L"\"";
}

static void fallbackNative() { // a página não abriu: a tela nativa mínima faz a instalação
    gWebMode = false;
    HWND old = wnd;
    wnd = nullptr;
    nat::create(inst);
    webui::stop();
    if (old) DestroyWindow(old);
    if (gStartEv) SetEvent(gStartEv);
    if (!started) started = true, startWork();
}

static void onCmd(const std::string& m) {
    auto j = nlohmann::json::parse(m, nullptr, false);
    std::string c = j.is_object() ? j.value("cmd", "") : "";
    if (c == "drag") { ReleaseCapture(); SendMessageW(wnd, WM_NCLBUTTONDOWN, HTCAPTION, 0); }
    else if (c == "min") ShowWindow(wnd, SW_MINIMIZE);
    else if (c == "close") { if (gFinished || !started) DestroyWindow(wnd); }
    else if (c == "cancel") {
        gUserCancel = true, gCancel = true;
        replyGame("");
        if (gStartEv) SetEvent(gStartEv);
        if (!started || gFinished) DestroyWindow(wnd);
    } else if (c == "install") { if (gStartEv) SetEvent(gStartEv); }
    else if (c == "browse") {
        std::string p = pickFolder(widen(tr("Escolha a pasta do GTA VI")));
        if (!p.empty()) {
            if (setup::looksLikeGameDir(u8path(p), gAskExe)) js(L"S.gameOk(" + jstr(widen(p)) + L")");
            else js(L"S.gameBad(" + jstr(widen(p)) + L")");
        }
    } else if (c == "usegame") replyGame(j.value("path", ""));
    else if (c == "skipgame") replyGame("");
    else if (c == "retry") { if (gFinished) { lastPct = -1; finishing = false; startWork(); } }
    else if (c == "open") { if (!launched) PostMessageW(wnd, WM_SPLASHDONE, 0, 0); }
    else if (c == "splashdone") PostMessageW(wnd, WM_SPLASHDONE, 0, 0);
}

static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_WEBCMD: { std::unique_ptr<std::string> s((std::string*)lp); onCmd(*s); return 0; }
    case WM_STATUS: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        int p = (int)wp;
        if (p >= 0 && p != lastPct && !finishing) {
            lastPct = p;
            js(L"S.progress(" + std::to_wstring(std::min(p, 99) / 100.0) + L")");
        }
        return 0;
    }
    case WM_RETRY: delete (std::wstring*)lp; js(L"S.retry(" + std::to_wstring(LOWORD(wp)) + L"," + std::to_wstring(HIWORD(wp)) + L")"); return 0;
    case WM_ASKGAME: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        size_t bar = s->rfind(L'|');
        gAskExe = narrow(s->substr(bar + 1));
        js(L"S.game(" + jstr(s->substr(0, bar)) + L"," + jstr(s->substr(bar + 1)) + L")");
        return 0;
    }
    case WM_DONE: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        if (wp) js(L"S.done(" + jstr(s ? *s : L"") + L")");
        else js(L"S.error(" + jstr(s ? *s : L"") + L")");
        return 0;
    }
    case WM_TIMER:
        if (wp == 1 && !shown) {
            if (webui::painted()) {
                shown = true;
                KillTimer(h, 1);
                if (gFirstRun) js(L"S.welcome(" + jstr(gOpt.dest.wstring()) + L")");
                else js(L"S.progress(0)");
                ShowWindow(h, SW_SHOW);
                SetForegroundWindow(h);
                gWnd = h;
                if (nat::wnd) { HWND n = nat::wnd; nat::wnd = nullptr; DestroyWindow(n); }
                if (!started) started = true, startWork();
            } else if (webui::failed() || GetTickCount64() - t0 > 12000) {
                KillTimer(h, 1);
                fallbackNative();
            }
        }
        if (wp == 2) { KillTimer(h, 2); PostMessageW(h, WM_SPLASHDONE, 0, 0); }
        if (wp == 3) DestroyWindow(h);
        return 0;
    case WM_CLOSE:
        if (wp == 1 && gUserCancel) { DestroyWindow(h); return 0; }
        if (wp == 1 && gOk && !finishing) { // atualização: termina a animação (100%) e passa para o launcher
            finishing = true;
            js(L"S.progress(.99);__splash.onDone=function(){chrome.webview.postMessage({cmd:'splashdone'})};__splash.set(1)");
            SetTimer(h, 2, 6000, nullptr);
            return 0;
        }
        if (wp == 1 && finishing) return 0;
        if (wp == 1 || gFinished || !started) DestroyWindow(h);
        else js(L"document.getElementById('b-x').click()");
        return 0;
    case WM_SPLASHDONE:
        if (launched) return 0;
        launched = true;
        KillTimer(h, 2);
        openLauncher(gOpt.update);
        SetTimer(h, 3, 20000, nullptr); // espera o launcher aparecer por cima (WM_HANDOFF)
        return 0;
    case WM_HANDOFF:
        if (launched) DestroyWindow(h);
        return 0;
    case WM_SIZE: webui::resize(); return 0;
    case WM_ERASEBKGND: {
        RECT rc;
        GetClientRect(h, &rc);
        HBRUSH b = CreateSolidBrush(RGB(7, 6, 5));
        FillRect((HDC)wp, &rc, b);
        DeleteObject(b);
        return 1;
    }
    case WM_DESTROY:
        if (wnd == h) { gCancel = true; replyGame(""); webui::stop(); PostQuitMessage(0); }
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

static bool start(HINSTANCE i, int) {
    inst = i;
    static bool reg = false;
    if (!reg) {
        reg = true;
        WNDCLASSW wc{};
        wc.lpfnWndProc = proc;
        wc.hInstance = i;
        wc.hIcon = LoadIconW(i, MAKEINTRESOURCEW(1));
        wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
        wc.lpszClassName = L"SixMSetupWeb";
        RegisterClassW(&wc);
    }
    // mesmo tamanho e posição do launcher (1280x720 lógicos): no fim ele abre por cima, no mesmo lugar
    float sc = GetDpiForSystem() / 96.f;
    RECT wa{};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &wa, 0);
    int w = std::min<int>((int)(1280 * sc), wa.right - wa.left), h = std::min<int>((int)(720 * sc), wa.bottom - wa.top);
    int x = wa.left + (wa.right - wa.left - w) / 2, y = wa.top + (wa.bottom - wa.top - h) / 2;
    gWebRect = {x, y, x + w, y + h};
    wnd = CreateWindowExW(WS_EX_APPWINDOW, L"SixMSetupWeb", L"multiSIX", WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, x, y, w, h, nullptr, nullptr, i, nullptr);
    if (!wnd) return false;
    gWebMode = true;
    if (!webui::startAt(wnd, gUiDir.wstring(), L"setup.html?lang=" + widen(langCode()), (gUiDir / L"WebView2Loader.dll").wstring(), L"webview-setup",
                        [](const std::string& m) { PostMessageW(wnd, WM_WEBCMD, 0, (LPARAM) new std::string(m)); })) {
        gWebMode = false;
        DestroyWindow(wnd);
        wnd = nullptr;
        return false;
    }
    if (!nat::wnd) gWnd = wnd; // com a tela nativa aberta, ela segue recebendo até a página pintar
    webui::resize();
    t0 = GetTickCount64();
    SetTimer(wnd, 1, 30, nullptr);
    return true;
}
} // namespace web

static int runWindow(HINSTANCE inst, int show) {
    Gdiplus::GdiplusStartupInput gsi;
    ULONG_PTR gtok = 0;
    Gdiplus::GdiplusStartup(&gtok, &gsi, nullptr);
    web::inst = inst;
    gFirstRun = !(fileSize(gOpt.dest / L"installed.json") > 0 && fileSize(gOpt.dest / L"6M-launcher" / L"6M.exe") > 0);
    if (gFirstRun) gStartEv = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    bool ui = extractUi();
    if (ui && runtimeOk()) {
        if (!web::start(inst, show)) web::fallbackNative();
    } else if (ui) { // sem WebView2 Runtime: instala primeiro (tela nativa mínima)
        nat::create(inst);
        std::thread(installRuntimeThread).detach();
    } else {
        web::fallbackNative();
    }
    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    Gdiplus::GdiplusShutdown(gtok);
    std::error_code ec;
    if (!gUiDir.empty()) fs::remove_all(gUiDir, ec); // a DLL ainda carregada fica; a próxima abertura limpa
    return 0;
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int show) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    setLang(parseLang(UserSettings::load().language)); // o idioma escolhido no launcher (padrão: inglês)
    nat::line = widen(tr("Preparando o instalador"));
    gOpt.dest = localAppDataDir() / L"VODKA";
    for (int i = 1; i < __argc; i++) {
        std::wstring a = __wargv[i];
        bool more = i + 1 < __argc;
        if ((a == L"-manifest" || a == L"--manifest") && more) gOpt.manifestUrl = narrow(__wargv[++i]);
        else if ((a == L"-dest" || a == L"--dest") && more) gOpt.dest = __wargv[++i];
        else if (a == L"--channel" && more) gOpt.channel = toLower(narrow(__wargv[++i]));
        else if (a == L"--connect" && more) gOpt.connect = narrow(__wargv[++i]);
        else if (a == L"--update") gOpt.update = true;
        else if (a == L"--repair") gOpt.repair = true;
        else if (a == L"--selfupdated") gOpt.selfUpdated = true;
    }
    if (!gOpt.channel.empty() && !setup::validChannel(gOpt.channel)) gOpt.channel.clear();
    { std::string h; int pt = 0; if (!gOpt.connect.empty() && !parseHostPort(gOpt.connect, h, pt)) gOpt.connect.clear(); }
    if (localAppDataDir().empty() && gOpt.dest == fs::path(L"VODKA")) {
        MessageBoxW(nullptr, widen(tr("Não achei a pasta %LOCALAPPDATA% deste usuário.")).c_str(), L"multiSIX", MB_ICONERROR);
        return 1;
    }
    {
        fs::path old = u8path(selfPath());
        old += L".old";
        DeleteFileW(old.c_str());
    }
    return runWindow(inst, show);
}
