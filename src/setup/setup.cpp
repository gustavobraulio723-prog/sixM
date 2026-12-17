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
#include "setup/setup_plan.h"
#include "webui.h"

#include <thread>

using namespace lv;

static const char* kHostingUrl = "https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/";
// Chave pública (X||Y, P-256) da assinatura das listas. A privada fica fora do repositório (scripts/release.sh).
static const char* kReleasePubKey =
    "4ed9943b751b37da567e67246a3995e22a627ac47d81899e6f9aab6647a39f66"
    "1ea791b56576ec3113e81380f04aad1ca3a30b807b49a6ef8afd6adae7b8df45";

enum { WM_STATUS = WM_APP + 1, WM_DONE, WM_RETRY };
static HWND gWnd;
static std::atomic<bool> gCancel{false};
static bool gFinished = false, gOk = false;
static fs::path gLauncherExe;
static std::atomic<bool> gWebMode{false}; // a janela é o splash.html (WebView2) e não a janela GDI+
static RECT gWebRect{};

struct Opts {
    std::string manifestUrl, channel, connect;
    fs::path dest;
    bool update = false, repair = false, selfUpdated = false;
};
static Opts gOpt;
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
        if (h == INVALID_HANDLE_VALUE) throw Error("Não consegui gravar " + pathStr(part));
        Sha256 sha;
        int64_t got = 0;
        try {
            httpStream(url, 0,
                       [&](int st) { if (st != 200) throw Error("Download falhou (HTTP " + std::to_string(st) + "): " + f.path); },
                       [&](const char* d, size_t n) {
                           DWORD w = 0;
                           if (!WriteFile(h, d, (DWORD)n, &w, nullptr) || w != n) throw Error("Disco cheio? Falha ao gravar " + f.path);
                           sha.update(d, n);
                           got += (int64_t)n;
                           if (got > f.size) throw Stale("Arquivo maior que o esperado: " + f.path);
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
            throw Stale("O arquivo " + f.path + " veio corrompido (SHA-256 não bate). Tente de novo.");
        }
    }
    if (!MoveFileExW(part.c_str(), dest.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        removeFile(part);
        throw Error("Não consegui trocar " + f.path + ". Feche o jogo, o VODKA e o 6M e rode o instalador de novo.");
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

// Pasta do GTA VI: o launcher do 6M guarda em game.path do launcher.config.json (saveConfigGamePath).
// O VODKA pede a pasta do jogo dele mesmo na primeira vez em "Play" (README do VODKA).
static std::string askGamePath(const fs::path& cfg, const std::string& exe) {
    std::string cur;
    try {
        auto j = nlohmann::json::parse(readFileText(cfg), nullptr, false);
        if (j.is_object() && j.contains("game") && j["game"].is_object()) cur = j["game"].value("path", "");
    } catch (...) {}
    if (!cur.empty() && setup::looksLikeGameDir(u8path(cur), exe)) return setup::fixBindingsFile(u8path(cur)), cur;
    std::wstring msg = L"Agora escolha a pasta do GTA VI.\n\nÉ a pasta onde está o arquivo " + widen(exe) + L".";
    MessageBoxW(gWnd, msg.c_str(), L"6M - pasta do jogo", MB_OK | MB_ICONINFORMATION);
    for (;;) {
        std::string p = pickFolder(L"Escolha a pasta do GTA VI (com " + widen(exe) + L")");
        if (p.empty()) return {};
        if (setup::looksLikeGameDir(u8path(p), exe)) {
            saveConfigGamePath(cfg, p);
            setup::fixBindingsFile(u8path(p));
            return p;
        }
        std::wstring m = L"Nessa pasta não tem o " + widen(exe) + L".\n\nQuer escolher outra pasta?";
        if (MessageBoxW(gWnd, m.c_str(), L"6M - pasta do jogo", MB_YESNO | MB_ICONWARNING) != IDYES) return {};
    }
}

// Atalho na área de trabalho (recria toda vez: conserta atalho antigo que apontava direto para o 6M.exe).
static void shortcut(const fs::path& target, const wchar_t* name, const wchar_t* desc) {
    fs::path desk = knownDir(FOLDERID_Desktop);
    if (desk.empty()) throw Error("Não achei a área de trabalho.");
    IShellLinkW* sl = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&sl)))) throw Error("Não consegui criar o atalho.");
    sl->SetPath(target.c_str());
    sl->SetWorkingDirectory(target.parent_path().c_str());
    sl->SetIconLocation(target.c_str(), 0);
    sl->SetDescription(desc);
    IPersistFile* pf = nullptr;
    HRESULT hr = sl->QueryInterface(IID_PPV_ARGS(&pf));
    if (SUCCEEDED(hr)) hr = pf->Save((desk / (std::wstring(name) + L".lnk")).c_str(), TRUE), pf->Release();
    sl->Release();
    if (FAILED(hr)) throw Error("Não consegui criar o atalho na área de trabalho.");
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
    status(head + "Conferindo " + f.path + "...", (int)(base * 100 / total));
    auto act = setup::decide(f, fileSize(p), [&] { return sha256File(p, &gCancel); });
    if (act != setup::Action::Download) return false;
    download(fileUrl(m, f), p, f, [&](int64_t got) {
        static DWORD last = 0;
        if (GetTickCount() - last < 150) return;
        last = GetTickCount();
        status(head + "Baixando " + f.path + "  " + formatBytes((double)got) + " de " + formatBytes((double)f.size),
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
        if (!MoveFileExW(target.c_str(), old.c_str(), MOVEFILE_REPLACE_EXISTING)) throw Error("Não consegui atualizar o 6M-Setup.exe.");
    }
    try {
        status("Atualizando o próprio 6M-Setup...");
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
        throw Error("Não consegui reabrir o 6M-Setup atualizado.");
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
            status("Esperando o launcher fechar...");
            if (!waitLauncherClosed(20000)) throw Error("Feche o launcher do 6M e abra de novo.");
        }

        setup::Manifest m;
        int changed = 0;
        for (int tentativa = 0;; tentativa++) {
            try {
                changed = 0;
            status("Procurando atualizações (canal " + channel + ")...");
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
                throw Error(std::string("Não consegui baixar a lista de arquivos: ") + e.what());
            }
            if (!verifySignature(text, sig))
                throw Stale("A lista de arquivos não tem a assinatura do multiSIX (arquivo adulterado ou cache velho). Tente de novo em 5 minutos.");
            m = setup::parseManifest(text);
            if (m.channel != channel) throw Error("A lista baixada é do canal " + m.channel + ", não " + channel + ".");
            std::string instVer, instChan;
            try {
                auto j = nlohmann::json::parse(readFileText(dest / L"installed.json"), nullptr, false);
                if (j.is_object()) instVer = j.value("version", ""), instChan = j.value("channel", "");
            } catch (...) {}
            if (setup::isRollback(instVer, instChan, m))
                throw Stale("A lista baixada (" + m.version + ") é mais velha que a instalada (" + instVer + "). Tente de novo em 5 minutos.");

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
        if (fileSize(gLauncherExe) <= 0) throw Error("O launcher não foi instalado: " + m.launcher);
        status("Pasta do GTA VI...", 100);
        std::string g = askGamePath(gLauncherExe.parent_path() / L"launcher.config.json", m.gameExecutable);
        gameMsg = g.empty() ? "\nVocê não escolheu a pasta do GTA VI: o 6M vai perguntar quando abrir." : "";
        fs::path boot = m.bootstrapper.empty() ? u8path(selfPath()) : safeJoin(dest, m.bootstrapper);
        shortcut(boot, L"6M", L"multiSIX - multiplayer do GTA VI");
        if (fileSize(dest / L"vodka-launcher.exe") > 0) shortcut(dest / L"vodka-launcher.exe", L"GTA VI (história)", L"GTA VI no modo história (para criar o primeiro save)");
        writeFileText(dest / L"channel.txt", channel + "\n");
        nlohmann::json inst = {{"version", m.version}, {"channel", channel}, {"clientBuild", m.clientBuild}};
        writeFileText(dest / L"installed.json", inst.dump(2));
        status(changed ? "Atualizado (" + std::to_string(changed) + " arquivo(s)). Abrindo o 6M..." : "Tudo em dia. Abrindo o 6M...", 100);
    } catch (const Cancelled&) {
        if (!quit && !offline) err = "Instalação cancelada.";
    } catch (const std::exception& e) {
        err = e.what();
    }
    gOk = err.empty() && !quit;
    if (gOk && gameMsg.empty()) {
        if (!gWebMode) openLauncher(gOpt.update); // no splash, a janela abre o launcher quando a animação terminar
        PostMessageW(gWnd, WM_CLOSE, 1, 0); // tudo certo: some sozinho, como o iniciador do FiveM
    } else if (quit) {
        PostMessageW(gWnd, WM_CLOSE, 1, 0);
    } else {
        status(gOk ? "Pronto! O multiSIX está instalado em " + pathStr(dest) + "." + gameMsg : "Deu erro: " + err, gOk ? 100 : -1);
        PostMessageW(gWnd, WM_DONE, 0, 0);
    }
    CoUninitialize();
}

// ================================================================== janela (sistema Ouro, docs/design/SISTEMA.md)
// Janela própria sem moldura, pintada com GDI+ (texto suave, transparência), fontes e logotipo embutidos.
// Telas: trabalhando (procurando / conferindo / baixando), esperando para tentar de novo, erro e pronto.
// Animação: entrada em cascata, barra que anda com suavização, troca de tela com fade. Respeita
// "mostrar animações no Windows" desligado (aí tudo aparece pronto).
namespace ui {
using namespace Gdiplus;

enum class Phase { Work, Retry, Error, Done };
static Phase phase = Phase::Work;
static std::wstring detail = L"Começando...";
static double target = 0, shown = 0; // progresso 0..1
static bool busy = true;             // sem porcentagem: linha que corre
static int retrySecs = 0, retryTry = 0;
static ULONGLONG t0 = 0, phaseT = 0;
static bool motion = true;
static bool hovBtn = false, hovClose = false, hovMin = false, cancelling = false;
static PrivateFontCollection* fonts = nullptr;
static Image* logo = nullptr;
static float dpi = 1.f;
static const int W = 720, H = 420;

static Color C(BYTE r, BYTE g, BYTE b, BYTE a = 255) { return Color(a, r, g, b); }
static const Color kBg = C(12, 10, 8), kSurface = C(19, 17, 13), kLine = C(243, 236, 224, 20), kGoldLine = C(233, 201, 127, 46);
static const Color kGold = C(195, 148, 67), kGoldHi = C(233, 201, 127), kBone = C(243, 236, 224), kSand = C(185, 174, 155),
                   kDust = C(124, 115, 101), kBad = C(224, 100, 74), kOnGold = C(23, 17, 10);

static float ease(float t) { t = std::clamp(t, 0.f, 1.f); return 1 - std::pow(1 - t, 4.f); } // saída suave (quártica)
static float since(ULONGLONG t) { return motion ? (GetTickCount64() - t) / 1000.f : 99.f; }

static void* res(int id, DWORD* size) {
    HRSRC r = FindResourceW(nullptr, MAKEINTRESOURCEW(id), (LPCWSTR)RT_RCDATA);
    HGLOBAL g = r ? LoadResource(nullptr, r) : nullptr;
    *size = r ? SizeofResource(nullptr, r) : 0;
    return g ? LockResource(g) : nullptr;
}

static void load() {
    fonts = new PrivateFontCollection();
    for (int id : {201, 202, 203, 204, 205}) { // setup.rc: serif, serif itálico, barlow cond. semi/bold, inter
        DWORD n = 0;
        if (void* d = res(id, &n)) fonts->AddMemoryFont(d, (INT)n);
    }
    DWORD n = 0;
    if (void* d = res(210, &n)) {
        IStream* st = SHCreateMemStream((const BYTE*)d, n);
        if (st) { logo = Image::FromStream(st); st->Release(); }
    }
    BOOL anim = TRUE;
    SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &anim, 0);
    motion = anim != FALSE;
}

static FontFamily* family(const wchar_t* name) {
    static std::map<std::wstring, FontFamily*> cache;
    auto& f = cache[name];
    if (!f) {
        f = new FontFamily(name, fonts);
        if (f->GetLastStatus() != Ok) { delete f; f = new FontFamily(L"Segoe UI"); }
    }
    return f;
}
static Font font(const wchar_t* fam, float px, int style = FontStyleRegular) { return Font(family(fam), px * dpi, style, UnitPixel); }

// texto com espaçamento entre letras (rótulos em caixa alta)
static float spaced(Graphics& g, const std::wstring& t, const Font& f, float x, float y, const Color& c, float track) {
    SolidBrush b(c);
    StringFormat sf(StringFormat::GenericTypographic());
    for (wchar_t ch : t) {
        wchar_t s[2] = {ch, 0};
        RectF r;
        g.MeasureString(s, 1, &f, PointF(0, 0), &sf, &r);
        g.DrawString(s, 1, &f, PointF(x, y), &sf, &b);
        x += (ch == L' ' ? f.GetSize() * 0.28f : r.Width) + track * dpi;
    }
    return x;
}
static float width(Graphics& g, const std::wstring& t, const Font& f) {
    RectF r;
    StringFormat sf(StringFormat::GenericTypographic());
    sf.SetFormatFlags(sf.GetFormatFlags() | StringFormatFlagsMeasureTrailingSpaces);
    g.MeasureString(t.c_str(), (INT)t.size(), &f, PointF(0, 0), &sf, &r);
    return r.Width;
}
static Color fade(Color c, float a) { return Color((BYTE)(c.GetA() * std::clamp(a, 0.f, 1.f)), c.GetR(), c.GetG(), c.GetB()); }

// um elemento que entra: aparece e sobe `rise` px; i = posição na cascata
struct In { float a, dy; };
static In enter(int i, float rise = 14) {
    float t = ease((since(phaseT) - i * 0.07f) / 0.9f);
    return {t, (1 - t) * rise * dpi};
}

static RectF btnRect() { return RectF((W - 32 - 176) * dpi, (H - 32 - 48) * dpi, 176 * dpi, 48 * dpi); }
static RectF closeRect() { return RectF((W - 52) * dpi, 0, 52 * dpi, 44 * dpi); }
static RectF minRect() { return RectF((W - 104) * dpi, 0, 52 * dpi, 44 * dpi); }

static void title(Graphics& g, const std::wstring& a, const std::wstring& em, const std::wstring& end, float x, float y, float alpha) {
    Font f = font(L"Instrument Serif", 54), fi = font(L"Instrument Serif", 54, FontStyleItalic);
    SolidBrush b(fade(kBone, alpha)), bg(fade(kGoldHi, alpha));
    StringFormat sf(StringFormat::GenericTypographic());
    sf.SetFormatFlags(sf.GetFormatFlags() | StringFormatFlagsMeasureTrailingSpaces);
    g.DrawString(a.c_str(), (INT)a.size(), &f, PointF(x, y), &sf, &b);
    x += width(g, a, f);
    g.DrawString(em.c_str(), (INT)em.size(), &fi, PointF(x, y), &sf, &bg);
    x += width(g, em, fi);
    g.DrawString(end.c_str(), (INT)end.size(), &f, PointF(x, y), &sf, &b);
}

static void paint(HDC hdc) {
    Bitmap buf((INT)(W * dpi), (INT)(H * dpi), PixelFormat32bppPARGB);
    Graphics g(&buf);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
    g.SetInterpolationMode(InterpolationModeHighQualityBicubic);
    g.Clear(kBg);
    const float s = dpi, pad = 40 * s;

    // luz baixa de fim de tarde, à direita
    {
        GraphicsPath p;
        p.AddEllipse(RectF(W * 0.45f * s, H * 0.55f * s, W * 0.9f * s, H * 0.9f * s));
        PathGradientBrush pg(&p);
        Color center = C(195, 148, 67, 30), edge = C(195, 148, 67, 0);
        INT n = 1;
        pg.SetCenterColor(center);
        pg.SetSurroundColors(&edge, &n);
        g.FillPath(&pg, &p);
    }

    // barra do topo: logo, rótulo e botões da janela
    float la = ease(since(t0) / 0.7f);
    if (logo) {
        float h = 30 * s, w = h * logo->GetWidth() / (float)logo->GetHeight();
        ImageAttributes ia;
        ColorMatrix cm = {{{1, 0, 0, 0, 0}, {0, 1, 0, 0, 0}, {0, 0, 1, 0, 0}, {0, 0, 0, la, 0}, {0, 0, 0, 0, 1}}};
        ia.SetColorMatrix(&cm);
        g.DrawImage(logo, RectF(pad, 16 * s, w, h), 0, 0, (REAL)logo->GetWidth(), (REAL)logo->GetHeight(), UnitPixel, &ia);
    }
    Font label = font(L"Barlow Condensed SemiBold", 12);
    std::wstring chan = L"INSTALADOR  ·  " + widen([] { std::string c = gOpt.channel.empty() ? "stable" : gOpt.channel; for (auto& ch : c) ch = (char)toupper((unsigned char)ch); return c; }());
    spaced(g, chan, label, (W - 104 - 16) * s - width(g, chan, label) - 26 * s, 21 * s, fade(kDust, la), 1.6f);
    for (int i = 0; i < 2; i++) {
        RectF r = i ? closeRect() : minRect();
        bool hv = i ? hovClose : hovMin;
        if (hv) { SolidBrush hb(i ? C(224, 100, 74, 200) : C(243, 236, 224, 14)); g.FillRectangle(&hb, r); }
        Pen pn(fade(hv && i ? kBone : kSand, la), 1.2f * s);
        float cx = r.X + r.Width / 2, cy = r.Y + r.Height / 2, k = 5 * s;
        if (i) { g.DrawLine(&pn, cx - k, cy - k, cx + k, cy + k); g.DrawLine(&pn, cx - k, cy + k, cx + k, cy - k); }
        else g.DrawLine(&pn, cx - k, cy, cx + k, cy);
    }
    { Pen ln(kLine, 1); g.DrawLine(&ln, 0.f, 62 * s, W * s, 62 * s); }

    // títulos por tela
    std::wstring a, em, end, eyebrow;
    switch (phase) {
    case Phase::Work:
        if (cancelling) a = L"Cancelando", em = L"", end = L"…", eyebrow = L"UM MOMENTO";
        else if (detail.find(L"Baixando") != std::wstring::npos) a = L"Baixando o ", em = L"multiSIX", end = L".", eyebrow = L"DOWNLOAD";
        else if (detail.find(L"Conferindo") != std::wstring::npos) a = L"Conferindo ", em = L"tudo", end = L".", eyebrow = L"VERIFICAÇÃO";
        else if (detail.find(L"Pasta do GTA") != std::wstring::npos) a = L"Onde está o ", em = L"GTA VI", end = L"?", eyebrow = L"ÚLTIMO PASSO";
        else if (detail.find(L"Abrindo") != std::wstring::npos) a = L"Tudo ", em = L"pronto", end = L".", eyebrow = L"ABRINDO O 6M";
        else a = L"Preparando o ", em = L"multiSIX", end = L".", eyebrow = L"BEM-VINDO";
        break;
    case Phase::Retry: a = L"Só mais um ", em = L"instante", end = L".", eyebrow = L"TENTATIVA " + std::to_wstring(retryTry) + L" DE 12"; break;
    case Phase::Error: a = L"Algo deu ", em = L"errado", end = L".", eyebrow = L"NÃO FOI DESTA VEZ"; break;
    case Phase::Done: a = L"Tudo ", em = L"pronto", end = L".", eyebrow = L"INSTALADO"; break;
    }
    float y = 108 * s;
    In e0 = enter(0), e1 = enter(1, 18), e2 = enter(2);
    {
        Color eb = phase == Phase::Error ? kBad : kGold;
        Pen pn(fade(eb, e0.a), 1);
        g.DrawLine(&pn, pad, y + 8 * s + e0.dy, pad + 28 * s, y + 8 * s + e0.dy);
        spaced(g, eyebrow, label, pad + 40 * s, y + e0.dy, fade(kSand, e0.a), 1.9f);
    }
    title(g, a, em, end, pad - 3 * s, y + 26 * s + e1.dy, e1.a);

    // detalhe (texto da etapa / do erro), em até 3 linhas
    {
        std::wstring d = detail;
        if (phase == Phase::Retry) d = L"A lista nova ainda não chegou no GitHub. Tentamos de novo sozinhos — não precisa fazer nada.";
        Font body = font(L"Inter", 14);
        SolidBrush b(fade(phase == Phase::Error ? kBone : kSand, e2.a));
        StringFormat sf;
        sf.SetTrimming(StringTrimmingEllipsisWord);
        RectF r(pad, y + 104 * s + e2.dy, (W * 0.66f) * s, 64 * s);
        g.DrawString(d.c_str(), (INT)d.size(), &body, r, &sf, &b);
    }

    // número grande à direita: porcentagem ou segundos que faltam
    In e3 = enter(3);
    if (phase == Phase::Work || phase == Phase::Retry) {
        std::wstring big = phase == Phase::Retry ? std::to_wstring(retrySecs) : (busy ? L"" : std::to_wstring((int)std::lround(shown * 100)));
        std::wstring unit = phase == Phase::Retry ? L"s" : L"%";
        if (!big.empty()) {
            Font nf = font(L"Barlow Condensed SemiBold", 88), uf = font(L"Barlow Condensed SemiBold", 24);
            StringFormat sf(StringFormat::GenericTypographic());
            float nw = width(g, big, nf), uw = width(g, unit, uf);
            float x = W * s - pad - nw - uw - 4 * s, by = (H - 150) * s + e3.dy;
            SolidBrush nb(fade(kGoldHi, e3.a)), ub(fade(kDust, e3.a));
            g.DrawString(big.c_str(), (INT)big.size(), &nf, PointF(x, by), &sf, &nb);
            g.DrawString(unit.c_str(), (INT)unit.size(), &uf, PointF(x + nw + 4 * s, by + 58 * s), &sf, &ub);
        }
    }

    // barra de progresso: linha de ouro de 2 px na base, de ponta a ponta
    float barY = (H - 2) * s;
    { SolidBrush tr(kLine); g.FillRectangle(&tr, 0.f, barY, W * s, 2 * s); }
    if (phase == Phase::Work && busy && !cancelling) { // sem porcentagem: um trecho de ouro que corre
        float t = std::fmod(since(t0) / 1.6f, 1.f), x = (-0.3f + t * 1.6f) * W * s;
        LinearGradientBrush gb(PointF(x, 0), PointF(x + W * 0.3f * s, 0), C(195, 148, 67, 0), kGoldHi);
        g.FillRectangle(&gb, x, barY, W * 0.3f * s, 2 * s);
    } else {
        float p = phase == Phase::Retry ? retrySecs / 10.f : (phase == Phase::Error ? 0.f : (float)shown);
        if (p > 0) {
            LinearGradientBrush gb(PointF(0, 0), PointF(W * s, 0), C(156, 116, 49), kGoldHi);
            g.FillRectangle(&gb, 0.f, barY, W * p * s, 2 * s);
        }
    }

    // botão: Cancelar (contorno) / Abrir o 6M (ouro) / Fechar
    In e4 = enter(4, 8);
    if (!cancelling) {
        RectF r = btnRect();
        r.Y += e4.dy;
        bool primary = phase == Phase::Done;
        std::wstring t = phase == Phase::Done ? L"ABRIR O 6M" : (phase == Phase::Error ? L"FECHAR" : L"CANCELAR");
        if (primary) { SolidBrush fb(fade(hovBtn ? C(243, 223, 174) : kGold, e4.a)); g.FillRectangle(&fb, r); }
        else {
            if (hovBtn) { SolidBrush fb(fade(C(243, 236, 224, 16), e4.a)); g.FillRectangle(&fb, r); }
            Pen pn(fade(hovBtn ? kGold : kGoldLine, e4.a), 1);
            g.DrawRectangle(&pn, r.X, r.Y, r.Width - 1, r.Height - 1);
        }
        Font bf = font(L"Barlow Condensed", 14, FontStyleBold);
        float tw = width(g, t, bf) + t.size() * 1.6f * s;
        spaced(g, t, bf, r.X + (r.Width - tw) / 2, r.Y + (r.Height - bf.GetHeight(&g)) / 2, fade(primary ? kOnGold : kBone, e4.a), 1.6f);
    }
    // rodapé à esquerda
    spaced(g, L"MULTISIX  ·  MULTIPLAYER DO GTA VI", label, pad, (H - 32 - 30) * s + e4.dy, fade(kDust, e4.a), 1.6f);

    Graphics out(hdc);
    out.DrawImage(&buf, 0, 0);
}

static bool animating() {
    return motion && (since(phaseT) < 1.5f || since(t0) < 1.f || std::abs(target - shown) > 0.0005 || (busy && phase == Phase::Work));
}
static void setPhase(Phase p) {
    if (p != phase) phase = p, phaseT = GetTickCount64();
}

static LRESULT CALLBACK wndProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_STATUS: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        detail = *s;
        if ((int)wp >= 0) target = (int)wp / 100.0, busy = false;
        else if (phase != Phase::Work) busy = true;
        if (phase == Phase::Retry) busy = true;
        setPhase(Phase::Work);
        SetTimer(h, 1, 16, nullptr);
        InvalidateRect(h, nullptr, FALSE);
        return 0;
    }
    case WM_RETRY: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        retrySecs = LOWORD(wp), retryTry = HIWORD(wp);
        setPhase(Phase::Retry);
        SetTimer(h, 1, 16, nullptr);
        InvalidateRect(h, nullptr, FALSE);
        return 0;
    }
    case WM_DONE:
        gFinished = true;
        setPhase(gOk ? Phase::Done : Phase::Error);
        if (gOk) target = 1, busy = false;
        SetTimer(h, 1, 16, nullptr);
        InvalidateRect(h, nullptr, FALSE);
        return 0;
    case WM_TIMER:
        if (motion) shown += (target - shown) * 0.12; else shown = target;
        if (std::abs(target - shown) < 0.0005) shown = target;
        InvalidateRect(h, nullptr, FALSE);
        if (!animating()) KillTimer(h, 1);
        return 0;
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        paint(dc);
        EndPaint(h, &ps);
        return 0;
    }
    case WM_NCHITTEST: { // arrasta pela faixa do topo
        POINT p{GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        ScreenToClient(h, &p);
        if (p.y < 62 * dpi && !closeRect().Contains((REAL)p.x, (REAL)p.y) && !minRect().Contains((REAL)p.x, (REAL)p.y)) return HTCAPTION;
        return HTCLIENT;
    }
    case WM_MOUSEMOVE: {
        float x = (float)GET_X_LPARAM(lp), y = (float)GET_Y_LPARAM(lp);
        bool b = btnRect().Contains(x, y), c = closeRect().Contains(x, y), m = minRect().Contains(x, y);
        if (b != hovBtn || c != hovClose || m != hovMin) {
            hovBtn = b, hovClose = c, hovMin = m;
            InvalidateRect(h, nullptr, FALSE);
            TRACKMOUSEEVENT tme{sizeof tme, TME_LEAVE, h, 0};
            TrackMouseEvent(&tme);
        }
        SetCursor(LoadCursorW(nullptr, b || c || m ? (LPCWSTR)IDC_HAND : (LPCWSTR)IDC_ARROW));
        return 0;
    }
    case WM_MOUSELEAVE:
        hovBtn = hovClose = hovMin = false;
        InvalidateRect(h, nullptr, FALSE);
        return 0;
    case WM_SETCURSOR:
        if (LOWORD(lp) == HTCLIENT) return TRUE; // o WM_MOUSEMOVE escolhe
        break;
    case WM_LBUTTONUP: {
        float x = (float)GET_X_LPARAM(lp), y = (float)GET_Y_LPARAM(lp);
        if (minRect().Contains(x, y)) { ShowWindow(h, SW_MINIMIZE); return 0; }
        if (closeRect().Contains(x, y)) { PostMessageW(h, WM_CLOSE, 0, 0); return 0; }
        if (btnRect().Contains(x, y) && !cancelling) {
            if (!gFinished) {
                gCancel = true;
                cancelling = true;
                detail = L"Parando o download com segurança.";
                setPhase(Phase::Work);
                SetTimer(h, 1, 16, nullptr);
            } else {
                if (gOk) openLauncher(gOpt.update);
                DestroyWindow(h);
            }
        }
        return 0;
    }
    case WM_CLOSE:
        if (!gFinished && wp != 1) {
            if (MessageBoxW(h, L"Cancelar a instalação?", L"multiSIX", MB_YESNO | MB_ICONQUESTION) == IDYES) gCancel = true, cancelling = true;
            InvalidateRect(h, nullptr, FALSE);
            return 0;
        }
        DestroyWindow(h);
        return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

} // namespace ui

static HWND createClassic(HINSTANCE inst, int show) {
    static bool reg = false;
    if (!reg) {
        reg = true;
        ui::load();
        WNDCLASSW wc{};
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = ui::wndProc;
        wc.hInstance = inst;
        wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
        wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
        wc.lpszClassName = L"SixMSetup";
        RegisterClassW(&wc);
    }
    ui::dpi = GetDpiForSystem() / 96.f;
    int w = (int)(ui::W * ui::dpi), h = (int)(ui::H * ui::dpi);
    RECT wa{};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &wa, 0);
    HWND hw = CreateWindowExW(WS_EX_APPWINDOW, L"SixMSetup", L"multiSIX", WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
                              wa.left + (wa.right - wa.left - w) / 2, wa.top + (wa.bottom - wa.top - h) / 2, w, h, nullptr, nullptr, inst, nullptr);
    gWnd = hw;
    ui::t0 = ui::phaseT = GetTickCount64();
    if (ui::motion) AnimateWindow(hw, 220, AW_BLEND); // aparece suave
    ShowWindow(hw, show);
    SetTimer(hw, 1, 16, nullptr);
    return hw;
}

// ================================================================== splash (o mesmo splash.html aprovado do launcher novo)
// Quando o launcher já está instalado, o 6M-Setup não mostra a janela antiga: abre o splash.html do launcher num WebView2,
// do tamanho e na posição do launcher, e a porcentagem é o progresso real da verificação/atualização. No fim abre o 6M.exe
// com --handoff --rect: ele começa no último quadro do splash na mesma posição e faz o fade para o início.
// Primeira instalação, erro, espera para tentar de novo ou pergunta da pasta do jogo: volta para a janela GDI+.
namespace web {
enum { WM_SPLASHDONE = WM_APP + 30, WM_HANDOFF = WM_APP + 20 };
static HINSTANCE inst;
static int showCmd;
static HWND wnd;
static bool shown = false, finishing = false, launched = false, switching = false;
static ULONGLONG t0;
static int lastPct = -1;

static void toClassic(UINT msg, WPARAM wp, LPARAM lp) {
    gWebMode = false;
    switching = true;
    HWND old = wnd;
    createClassic(inst, showCmd);
    webui::stop();
    DestroyWindow(old);
    switching = false;
    if (msg) PostMessageW(gWnd, msg, wp, lp);
}

static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_STATUS: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        int p = (int)wp;
        if (p >= 0 && p != lastPct && !finishing) {
            lastPct = p;
            webui::exec(L"window.__splash&&__splash.set(" + std::to_wstring(std::min(p, 99) / 100.0) + L")");
        }
        return 0;
    }
    case WM_RETRY:
    case WM_DONE: // erro / precisa do jogador: a janela GDI+ explica
        toClassic(msg, wp, lp);
        return 0;
    case WM_TIMER:
        if (wp == 1 && !shown) {
            if (webui::painted()) {
                shown = true;
                ShowWindow(h, SW_SHOW);
                SetForegroundWindow(h);
            } else if (webui::failed() || GetTickCount64() - t0 > 5000) {
                KillTimer(h, 1);
                toClassic(0, 0, 0);
            }
        }
        if (wp == 2) { // o splash não respondeu: abre o launcher assim mesmo
            KillTimer(h, 2);
            PostMessageW(h, WM_SPLASHDONE, 0, 0);
        }
        if (wp == 3) DestroyWindow(h); // o launcher não avisou: some assim mesmo
        return 0;
    case WM_CLOSE:
        if (wp == 1 && gOk && !finishing) { // tudo certo: termina a animação (100%) e passa para o launcher
            finishing = true;
            if (!shown) { PostMessageW(h, WM_SPLASHDONE, 0, 0); return 0; } // nem chegou a aparecer: direto
            webui::exec(L"if(window.__splash){__splash.onDone=function(){chrome.webview.postMessage({cmd:'splashdone'})};__splash.set(1)}"
                        L"else chrome.webview.postMessage({cmd:'splashdone'})");
            SetTimer(h, 2, 6000, nullptr);
            return 0;
        }
        if (wp == 1 && finishing) return 0;
        DestroyWindow(h);
        return 0;
    case WM_SPLASHDONE:
        if (launched) return 0;
        launched = true;
        KillTimer(h, 2);
        openLauncher(gOpt.update);
        if (!shown) { DestroyWindow(h); return 0; }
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
        if (!switching) { webui::stop(); PostQuitMessage(0); }
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

// Devolve false se não dá para usar o splash (sem launcher instalado ainda, sem WebView2Loader.dll...).
static bool start(HINSTANCE i, int show) {
    inst = i, showCmd = show;
    fs::path dir = gOpt.dest / L"6M-launcher";
    if (fileSize(dir / L"ui" / L"splash.html") <= 0 || fileSize(dir / L"WebView2Loader.dll") <= 0) return false;
    // cópia do WebView2Loader.dll no %TEMP%: a atualização pode trocar o original enquanto o splash está aberto
    wchar_t tmp[MAX_PATH];
    if (!GetTempPathW(MAX_PATH, tmp)) return false;
    {
        WIN32_FIND_DATAW fd;
        HANDLE f = FindFirstFileW((std::wstring(tmp) + L"6M-Setup-wv2-*.dll").c_str(), &fd);
        if (f != INVALID_HANDLE_VALUE) {
            do DeleteFileW((std::wstring(tmp) + fd.cFileName).c_str()); while (FindNextFileW(f, &fd));
            FindClose(f);
        }
    }
    std::wstring loader = std::wstring(tmp) + L"6M-Setup-wv2-" + std::to_wstring(GetCurrentProcessId()) + L".dll";
    if (!CopyFileW((dir / L"WebView2Loader.dll").c_str(), loader.c_str(), FALSE)) return false;

    WNDCLASSW wc{};
    wc.lpfnWndProc = proc;
    wc.hInstance = i;
    wc.hIcon = LoadIconW(i, MAKEINTRESOURCEW(1));
    wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
    wc.lpszClassName = L"SixMSetupWeb";
    RegisterClassW(&wc);
    // mesmo tamanho e posição do launcher (1280x720 lógicos, centralizado no monitor principal)
    float sc = GetDpiForSystem() / 96.f;
    RECT wa{};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &wa, 0);
    int w = std::min<int>((int)(1280 * sc), wa.right - wa.left), h = std::min<int>((int)(720 * sc), wa.bottom - wa.top);
    int x = wa.left + (wa.right - wa.left - w) / 2, y = wa.top + (wa.bottom - wa.top - h) / 2;
    gWebRect = {x, y, x + w, y + h};
    // escondida até o splash pintar o primeiro quadro (nada de clarão branco/preto)
    wnd = CreateWindowExW(WS_EX_APPWINDOW, L"SixMSetupWeb", L"multiSIX", WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU, x, y, w, h, nullptr, nullptr, i, nullptr);
    if (!wnd) return false;
    gWnd = wnd;
    gWebMode = true;
    if (!webui::startAt(wnd, (dir / L"ui").wstring(), L"splash.html", loader, L"webview-setup", [](const std::string& m) {
            if (m.find("splashdone") != std::string::npos) PostMessageW(wnd, WM_SPLASHDONE, 0, 0);
        })) {
        gWebMode = false;
        DestroyWindow(wnd);
        gWnd = nullptr;
        return false;
    }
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
    if (!web::start(inst, show)) createClassic(inst, show);
    std::thread(work).detach();
    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    Gdiplus::GdiplusShutdown(gtok);
    return 0;
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int show) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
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
        MessageBoxW(nullptr, L"Não achei a pasta %LOCALAPPDATA% deste usuário.", L"6M", MB_ICONERROR);
        return 1;
    }
    { // apaga o 6M-Setup.exe.old de uma auto-atualização anterior (pode falhar se ainda estiver saindo)
        fs::path old = u8path(selfPath());
        old += L".old";
        DeleteFileW(old.c_str());
    }
    return runWindow(inst, show);
}
