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

#include "core/launcher.h"
#include "core/net.h"
#include "setup/setup_plan.h"

#include <thread>

using namespace lv;

static const char* kHostingUrl = "https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/";
// Chave pública (X||Y, P-256) da assinatura das listas. A privada fica fora do repositório (scripts/release.sh).
static const char* kReleasePubKey =
    "4ed9943b751b37da567e67246a3995e22a627ac47d81899e6f9aab6647a39f66"
    "1ea791b56576ec3113e81380f04aad1ca3a30b807b49a6ef8afd6adae7b8df45";

enum { WM_STATUS = WM_APP + 1, WM_DONE };
static HWND gWnd, gText, gBar, gBtn;
static std::atomic<bool> gCancel{false};
static bool gFinished = false, gOk = false;
static fs::path gLauncherExe;

struct Opts {
    std::string manifestUrl, channel, connect;
    fs::path dest;
    bool update = false, repair = false, selfUpdated = false;
};
static Opts gOpt;
static void status(const std::string& s, int pct = -1) {
    PostMessageW(gWnd, WM_STATUS, (WPARAM)pct, (LPARAM) new std::wstring(widen(s)));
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
                    status(std::string(e.what()) + "\nO GitHub ainda entrega a versão velha; tentando de novo em " + std::to_string(s) + " s (" + std::to_string(tentativa + 1) + "/12)...");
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
        openLauncher(gOpt.update);
        PostMessageW(gWnd, WM_CLOSE, 1, 0); // tudo certo: some sozinho, como o iniciador do FiveM
    } else if (quit) {
        PostMessageW(gWnd, WM_CLOSE, 1, 0);
    } else {
        status(gOk ? "Pronto! O multiSIX está instalado em " + pathStr(dest) + "." + gameMsg : "Deu erro: " + err, gOk ? 100 : -1);
        PostMessageW(gWnd, WM_DONE, 0, 0);
    }
    CoUninitialize();
}

static LRESULT CALLBACK wndProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_STATUS: {
        std::unique_ptr<std::wstring> s((std::wstring*)lp);
        SetWindowTextW(gText, s->c_str());
        if ((int)wp >= 0) SendMessageW(gBar, PBM_SETPOS, wp, 0);
        return 0;
    }
    case WM_DONE:
        gFinished = true;
        SetWindowTextW(gBtn, gOk ? L"Abrir o 6M" : L"Fechar");
        return 0;
    case WM_COMMAND:
        if (LOWORD(wp) == 1) {
            if (!gFinished) {
                gCancel = true;
                SetWindowTextW(gText, L"Cancelando...");
            } else {
                if (gOk) openLauncher(gOpt.update);
                DestroyWindow(h);
            }
        }
        return 0;
    case WM_CLOSE:
        if (!gFinished && wp != 1) {
            if (MessageBoxW(h, L"Cancelar a instalação?", L"6M", MB_YESNO | MB_ICONQUESTION) == IDYES) gCancel = true;
            return 0;
        }
        DestroyWindow(h);
        return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int show) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    INITCOMMONCONTROLSEX icc{sizeof icc, ICC_PROGRESS_CLASS};
    InitCommonControlsEx(&icc);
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
    WNDCLASSW wc{};
    wc.lpfnWndProc = wndProc;
    wc.hInstance = inst;
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = L"SixMSetup";
    RegisterClassW(&wc);
    UINT dpi = GetDpiForSystem();
    auto S = [&](int v) { return MulDiv(v, (int)dpi, 96); };
    RECT r{0, 0, S(520), S(200)};
    AdjustWindowRect(&r, WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, FALSE);
    gWnd = CreateWindowW(L"SixMSetup", L"multiSIX", WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, CW_USEDEFAULT,
                         CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, nullptr, nullptr, inst, nullptr);
    NONCLIENTMETRICSW ncm{sizeof ncm};
    SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof ncm, &ncm, 0);
    ncm.lfMessageFont.lfHeight = -S(14);
    HFONT font = CreateFontIndirectW(&ncm.lfMessageFont);
    gText = CreateWindowW(L"STATIC", L"Começando...", WS_CHILD | WS_VISIBLE, S(20), S(16), S(480), S(100), gWnd, nullptr, inst, nullptr);
    gBar = CreateWindowW(PROGRESS_CLASSW, nullptr, WS_CHILD | WS_VISIBLE, S(20), S(122), S(480), S(18), gWnd, nullptr, inst, nullptr);
    gBtn = CreateWindowW(L"BUTTON", L"Cancelar", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON, S(370), S(152), S(130), S(32), gWnd, (HMENU)1, inst, nullptr);
    for (HWND c : {gText, gBtn}) SendMessageW(c, WM_SETFONT, (WPARAM)font, TRUE);
    SendMessageW(gBar, PBM_SETRANGE, 0, MAKELPARAM(0, 100));
    ShowWindow(gWnd, show);
    std::thread(work).detach();
    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    return 0;
}
