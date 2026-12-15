// 6M-Setup.exe — instalador pequeno: baixa o VODKA do 6M, os mods e o launcher para %LOCALAPPDATA%\VODKA,
// confere o SHA-256 de cada arquivo, pergunta a pasta do GTA VI e cria o atalho "6M" na área de trabalho.
// Lista de arquivos: hosting/setup-manifest.json (gerada por scripts/pack-installer.sh).
// Uso: 6M-Setup.exe [-manifest URL] [-dest PASTA]
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <commctrl.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <shellapi.h>

#include "core/launcher.h"
#include "core/net.h"
#include "setup/setup_plan.h"

#include <thread>

using namespace lv;

static const char* kManifestUrl = "https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/setup-manifest.json";

enum { WM_STATUS = WM_APP + 1, WM_DONE };
static HWND gWnd, gText, gBar, gBtn;
static std::atomic<bool> gCancel{false};
static bool gFinished = false, gOk = false;
static fs::path gLauncherExe;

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
                           if (got > f.size) throw Error("Arquivo maior que o esperado: " + f.path);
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
            throw Error("O arquivo " + f.path + " veio corrompido (SHA-256 não bate). Tente de novo.");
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

static void shortcut(const fs::path& target) {
    fs::path desk = knownDir(FOLDERID_Desktop);
    if (desk.empty()) throw Error("Não achei a área de trabalho.");
    IShellLinkW* sl = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&sl)))) throw Error("Não consegui criar o atalho.");
    sl->SetPath(target.c_str());
    sl->SetWorkingDirectory(target.parent_path().c_str());
    sl->SetIconLocation(target.c_str(), 0);
    sl->SetDescription(L"6M - multiplayer do GTA VI");
    IPersistFile* pf = nullptr;
    HRESULT hr = sl->QueryInterface(IID_PPV_ARGS(&pf));
    if (SUCCEEDED(hr)) hr = pf->Save((desk / L"6M.lnk").c_str(), TRUE), pf->Release();
    sl->Release();
    if (FAILED(hr)) throw Error("Não consegui criar o atalho na área de trabalho.");
}

static void work(std::string manifestUrl, fs::path dest) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    std::string err, gameMsg;
    try {
        status("Buscando a lista de arquivos...");
        auto m = setup::parseManifest(httpGetText(manifestUrl));
        createDirs(dest);
        int64_t total = std::max<int64_t>(1, m.totalBytes()), done = 0;
        for (size_t i = 0; i < m.files.size(); i++) {
            if (gCancel) throw Cancelled();
            auto& f = m.files[i];
            fs::path p = safeJoin(dest, f.path);
            std::string head = "(" + std::to_string(i + 1) + "/" + std::to_string(m.files.size()) + ") ";
            status(head + "Conferindo " + f.path + "...", (int)(done * 100 / total));
            auto act = setup::decide(f, fileSize(p), [&] { return sha256File(p, &gCancel); });
            if (act == setup::Action::Download) {
                int64_t base = done;
                download(m.baseUrl + f.path, p, f, [&](int64_t got) {
                    static DWORD last = 0;
                    if (GetTickCount() - last < 150) return;
                    last = GetTickCount();
                    status(head + "Baixando " + f.path + "  " + formatBytes((double)got) + " de " + formatBytes((double)f.size),
                           (int)((base + got) * 100 / total));
                });
            }
            done += f.size;
        }
        gLauncherExe = safeJoin(dest, m.launcher);
        if (fileSize(gLauncherExe) <= 0) throw Error("O launcher não foi instalado: " + m.launcher);
        status("Pasta do GTA VI...", 100);
        std::string g = askGamePath(gLauncherExe.parent_path() / L"launcher.config.json", m.gameExecutable);
        gameMsg = g.empty() ? "\nVocê não escolheu a pasta do GTA VI: o 6M vai perguntar quando abrir."
                            : "\nPasta do GTA VI: " + g;
        status("Criando o atalho \"6M\" na área de trabalho...", 100);
        shortcut(gLauncherExe);
    } catch (const Cancelled&) {
        err = "Instalação cancelada.";
    } catch (const std::exception& e) {
        err = e.what();
    }
    gOk = err.empty();
    std::string fin = gOk ? "Pronto! O 6M está instalado em " + pathStr(dest) + "." + gameMsg +
                                "\nAbra pelo atalho \"6M\" na área de trabalho. Na primeira vez o VODKA também pode pedir a pasta do jogo."
                          : "Deu erro: " + err;
    status(fin, gOk ? 100 : -1);
    PostMessageW(gWnd, WM_DONE, 0, 0);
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
                if (gOk) ShellExecuteW(nullptr, L"open", gLauncherExe.c_str(), nullptr, gLauncherExe.parent_path().c_str(), SW_SHOWNORMAL);
                DestroyWindow(h);
            }
        }
        return 0;
    case WM_CLOSE:
        if (!gFinished) {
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
    std::string url = kManifestUrl;
    fs::path dest = localAppDataDir() / L"VODKA";
    for (int i = 1; i + 1 < __argc; i++) {
        std::wstring a = __wargv[i];
        if (a == L"-manifest") url = narrow(__wargv[++i]);
        else if (a == L"-dest") dest = __wargv[++i];
    }
    if (localAppDataDir().empty() && dest == fs::path(L"VODKA")) {
        MessageBoxW(nullptr, L"Não achei a pasta %LOCALAPPDATA% deste usuário.", L"6M", MB_ICONERROR);
        return 1;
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
    gWnd = CreateWindowW(L"SixMSetup", L"Instalador do 6M", WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, CW_USEDEFAULT,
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
    std::thread(work, url, dest).detach();
    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    return 0;
}
