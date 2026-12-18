// Leonida VI Online — launcher (Win32 + DirectX 11 + Dear ImGui).
// Janela sem borda com sombra do DWM, renderização só quando algo muda (CPU ~0% parado).
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <windowsx.h>
#include <d3d11.h>
#include <dwmapi.h>
#include <objbase.h>

#include <algorithm>
#include <cstdio>

#include <imgui.h>
#include <imgui_impl_dx11.h>
#include <imgui_impl_win32.h>

#include "art.h"
#include "platform.h"
#include "ui.h"
#include "webui.h"
#include <string>
#include "core/launcher.h"
#include "core/i18n.h"

extern IMGUI_IMPL_API LRESULT ImGui_ImplWin32_WndProcHandler(HWND, UINT, WPARAM, LPARAM);

static ID3D11Device* g_dev = nullptr;
static ID3D11DeviceContext* g_ctx = nullptr;
static IDXGISwapChain* g_swap = nullptr;
static ID3D11RenderTargetView* g_rtv = nullptr;
static UINT g_resizeW = 0, g_resizeH = 0;
static bool g_occluded = false;
static UINT g_newDpi = 0;

static void createRT() {
    ID3D11Texture2D* back = nullptr;
    g_swap->GetBuffer(0, IID_PPV_ARGS(&back));
    if (back) {
        g_dev->CreateRenderTargetView(back, nullptr, &g_rtv);
        back->Release();
    }
}
static void cleanupRT() {
    if (g_rtv) { g_rtv->Release(); g_rtv = nullptr; }
}

static bool createDevice(HWND hwnd) {
    DXGI_SWAP_CHAIN_DESC sd{};
    sd.BufferCount = 2;
    sd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    sd.BufferDesc.RefreshRate = {60, 1};
    sd.Flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH;
    sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    sd.OutputWindow = hwnd;
    sd.SampleDesc.Count = 1;
    sd.Windowed = TRUE;
    sd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
    const D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0};
    D3D_FEATURE_LEVEL got;
    HRESULT hr = D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, levels, 2, D3D11_SDK_VERSION, &sd,
                                               &g_swap, &g_dev, &got, &g_ctx);
    if (hr == DXGI_ERROR_UNSUPPORTED) // sem GPU compatível: renderizador por software (WARP)
        hr = D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_WARP, nullptr, 0, levels, 2, D3D11_SDK_VERSION, &sd, &g_swap,
                                           &g_dev, &got, &g_ctx);
    if (FAILED(hr)) return false;
    createRT();
    return true;
}

static void cleanupDevice() {
    cleanupRT();
    if (g_swap) g_swap->Release();
    if (g_ctx) g_ctx->Release();
    if (g_dev) g_dev->Release();
}

static float dpiScale(HWND hwnd) {
    using Fn = UINT(WINAPI*)(HWND);
    static Fn getDpi = (Fn)(void*)GetProcAddress(GetModuleHandleW(L"user32.dll"), "GetDpiForWindow");
    UINT dpi = getDpi ? getDpi(hwnd) : 96;
    return dpi ? dpi / 96.f : 1.f;
}

static LRESULT hitTest(HWND hwnd, LPARAM lp) {
    POINT pt{GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    ScreenToClient(hwnd, &pt);
    RECT rc;
    GetClientRect(hwnd, &rc);
    if (!IsZoomed(hwnd)) {
        int b = (int)(6 * art::S);
        bool l = pt.x < b, r = pt.x >= rc.right - b, t = pt.y < b, d = pt.y >= rc.bottom - b;
        if (t && l) return HTTOPLEFT;
        if (t && r) return HTTOPRIGHT;
        if (d && l) return HTBOTTOMLEFT;
        if (d && r) return HTBOTTOMRIGHT;
        if (l) return HTLEFT;
        if (r) return HTRIGHT;
        if (d) return HTBOTTOM;
        if (t && !plat::isNoDrag((float)pt.x, (float)pt.y)) return HTTOP;
    }
    if (pt.y < ui::headerHeight() && !plat::isNoDrag((float)pt.x, (float)pt.y)) return HTCAPTION;
    return HTCLIENT;
}

static LRESULT WINAPI WndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (ImGui_ImplWin32_WndProcHandler(hwnd, msg, wp, lp)) return true;
    switch (msg) {
    case WM_NCCALCSIZE:
        if (wp == TRUE) {
            if (IsZoomed(hwnd)) { // maximizada: não deixa a área cliente passar da tela
                auto* p = (NCCALCSIZE_PARAMS*)lp;
                int fx = GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                int fy = GetSystemMetrics(SM_CYFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                p->rgrc[0].left += fx;
                p->rgrc[0].right -= fx;
                p->rgrc[0].top += fy;
                p->rgrc[0].bottom -= fy;
            }
            return 0;
        }
        break;
    case WM_NCHITTEST: return hitTest(hwnd, lp);
    case WM_NCACTIVATE: return DefWindowProcW(hwnd, msg, wp, -1); // não redesenha a moldura padrão
    case WM_GETMINMAXINFO: {
        auto* mm = (MINMAXINFO*)lp;
        mm->ptMinTrackSize = {(LONG)(1040 * art::S), (LONG)(585 * art::S)};
        return 0;
    }
    case WM_SIZE:
        if (wp == SIZE_MINIMIZED) return 0;
        g_resizeW = LOWORD(lp);
        g_resizeH = HIWORD(lp);
        webui::resize();
        return 0;
    case WM_DPICHANGED: {
        g_newDpi = HIWORD(wp);
        auto* r = (RECT*)lp;
        SetWindowPos(hwnd, nullptr, r->left, r->top, r->right - r->left, r->bottom - r->top, SWP_NOZORDER | SWP_NOACTIVATE);
        return 0;
    }
    case WM_SYSCOMMAND:
        if ((wp & 0xfff0) == SC_KEYMENU) return 0;
        break;
    case WM_CLOSE:
        ShowWindow(hwnd, SW_HIDE); // some na hora; o encerramento das threads acontece por trás
        ui::shutdown();
        DestroyWindow(hwnd);
        return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    case WM_APP: return 0; // "acorda" o loop
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int) {
    // Como o FiveM: toda abertura passa pelo bootstrapper (6M-Setup.exe em %LOCALAPPDATA%\VODKA), que confere a
    // lista assinada, atualiza/repara VODKA, launcher, cliente, play e voz e reabre o launcher com --from-setup.
    // Atalho antigo apontando direto para o 6M.exe também passa por ele. --no-setup pula (desenvolvimento).
    lv::setLang(lv::parseLang(lv::UserSettings::load().language)); // idioma salvo (padrão: inglês)
    std::string autoConnect;
    bool fromSetup = false, updated = false, handoff = false;
    RECT given{};
    for (int i = 1; i < __argc; i++) {
        std::wstring a = __wargv[i];
        if (a == L"--from-setup" || a == L"--no-setup") fromSetup = true;
        else if (a == L"--updated") updated = true;
        else if (a == L"--handoff") handoff = true; // o 6M-Setup já mostrou o splash: começa dele já cheio
        else if (a == L"--rect" && i + 1 < __argc) { // mesma posição/tamanho da janela do 6M-Setup
            int x, y, w, h;
            if (swscanf(__wargv[++i], L"%d,%d,%d,%d", &x, &y, &w, &h) == 4 && w > 200 && h > 200) given = {x, y, x + w, y + h};
        }
        else if (a == L"--connect" && i + 1 < __argc) autoConnect = lv::narrow(__wargv[++i]);
    }
    if (!fromSetup) {
        std::vector<std::wstring> fwd;
        if (!autoConnect.empty()) fwd = {L"--connect", lv::widen(autoConnect)};
        if (lv::runBootstrapper(fwd)) return 0;
    }
    // uma instância só: se já estiver aberto, traz para a frente
    SetLastError(0);
    HANDLE mutex = CreateMutexW(nullptr, TRUE, L"LeonidaVIOnline.Launcher");
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        if (HWND other = FindWindowW(L"LeonidaVIOnline", nullptr)) {
            ShowWindow(other, SW_RESTORE);
            SetForegroundWindow(other);
        }
        return 0;
    }
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    ImGui_ImplWin32_EnableDpiAwareness();

    WNDCLASSEXW wc{sizeof wc};
    wc.style = CS_CLASSDC;
    wc.lpfnWndProc = WndProc;
    wc.hInstance = inst;
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    wc.hIconSm = wc.hIcon;
    wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
    wc.hbrBackground = CreateSolidBrush(RGB(7, 6, 5)); // fundo do splash
    wc.lpszClassName = L"LeonidaVIOnline";
    RegisterClassExW(&wc);

    // tamanho inicial: 1280x720 (16:9, o palco do HTML é 1920x1080) lógicos, centralizado no monitor principal
    POINT origin{0, 0};
    HMONITOR mon = MonitorFromPoint(origin, MONITOR_DEFAULTTOPRIMARY);
    MONITORINFO mi{sizeof mi};
    GetMonitorInfoW(mon, &mi);
    RECT work = mi.rcWork;
    HWND hwnd = CreateWindowExW(WS_EX_APPWINDOW, wc.lpszClassName, L"multiSIX", WS_OVERLAPPEDWINDOW, work.left, work.top,
                                1280, 720, nullptr, nullptr, inst, nullptr);
    float scale = dpiScale(hwnd);
    art::S = scale;
    int ww = std::min<int>((int)(1280 * scale), work.right - work.left);
    int wh = std::min<int>((int)(720 * scale), work.bottom - work.top);
    if (given.right > given.left)
        SetWindowPos(hwnd, nullptr, given.left, given.top, given.right - given.left, given.bottom - given.top, SWP_NOZORDER | SWP_NOACTIVATE);
    else
        SetWindowPos(hwnd, nullptr, work.left + (work.right - work.left - ww) / 2, work.top + (work.bottom - work.top - wh) / 2, ww, wh,
                     SWP_NOZORDER | SWP_NOACTIVATE);
    MARGINS m{0, 0, 1, 0};
    DwmExtendFrameIntoClientArea(hwnd, &m); // sombra e cantos do Windows 11 sem a barra padrão
    BOOL dark = TRUE;
    DwmSetWindowAttribute(hwnd, 20 /*DWMWA_USE_IMMERSIVE_DARK_MODE*/, &dark, sizeof dark);
    SetWindowPos(hwnd, nullptr, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);

    if (!createDevice(hwnd)) {
        cleanupDevice();
        MessageBoxW(nullptr, lv::widen(lv::tr("Não foi possível iniciar o DirectX 11.\nAtualize o driver de vídeo.")).c_str(), L"Leonida VI Online", MB_ICONERROR);
        return 1;
    }
    plat::setWindow(hwnd);

    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr; // não grava imgui.ini
    io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
    scale = dpiScale(hwnd);
    art::buildFonts(scale);
    ImGui_ImplWin32_Init(hwnd);
    ImGui_ImplDX11_Init(g_dev, g_ctx);
    art::loadBackground(g_dev);
    ui::init(autoConnect, updated);

    // interface HTML (multiSIX plus-a); --imgui força a antiga
    bool wantWeb = true;
    for (int i = 1; i < __argc; i++) if (std::wstring(__wargv[i]) == L"--imgui") wantWeb = false;
    // ?lang=en|pt|fr: a página já abre no idioma certo (antes do primeiro estado chegar)
    std::wstring query = L"?lang=" + lv::widen(lv::langCode()) + (handoff ? L"&handoff" : L"");
    if (wantWeb) webui::start(hwnd, [](const std::string& m) { ui::webCommand(m); }, query);
    std::string lastState;

    // A janela fica escondida até o splash HTML pintar o primeiro quadro: nada de tela antiga (ImGui) piscando antes.
    // A interface antiga só aparece se o WebView2 falhar de verdade, ou depois de 10 s sem resposta.
    bool shown = false;
    ULONGLONG showT0 = GetTickCount64(), readyAt = 0;
    SetTimer(hwnd, 77, 50, nullptr);
    auto maybeShow = [&] {
        if (shown) return;
        ULONGLONG now = GetTickCount64();
        if (webui::ready() && !readyAt) readyAt = now;
        bool ok = !wantWeb || webui::failed() || webui::painted() || (readyAt && now - readyAt > 600) || now - showT0 > 10000;
        if (!ok) return;
        shown = true;
        KillTimer(hwnd, 77);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);
        webui::focus();
        // o 6M-Setup estava mostrando o mesmo splash na mesma posição: agora ele pode sumir
        if (HWND st = FindWindowW(L"SixMSetupWeb", nullptr)) PostMessageW(st, WM_APP + 20, 0, 0);
    };

    int framesLeft = 4;
    bool running = true;
    while (running) {
        // Parado: dorme até chegar entrada, um aviso das threads (WM_APP) ou o cursor piscar.
        bool caretTick = false;
        if (framesLeft <= 0 && !ui::animating()) {
            DWORD timeout = io.WantTextInput ? 500 : INFINITE;
            caretTick = MsgWaitForMultipleObjectsEx(0, nullptr, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_TIMEOUT;
        }
        MSG msg;
        bool had = false;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if (msg.message == WM_QUIT) running = false;
            if (msg.message != 0x0118 /*WM_SYSTIMER: piscar do cursor do sistema*/) had = true;

        }
        if (!running) break;
        maybeShow();
        if (wantWeb && !webui::failed()) {
            bool active = webui::ready();
            ui::setWebActive(active);
            bool want = ui::webWanted();
            webui::show(want);
            if (active && want) {
                std::string st = ui::webState();
                if (st != lastState) { lastState = st; webui::post(st); }
            } else if (!active || !want) lastState.clear();
        } else ui::setWebActive(false);
        if (had) framesLeft = std::max(framesLeft, 3); // alguns frames para o ImGui assentar hover/cliques
        if (caretTick) framesLeft = std::max(framesLeft, 1);
        if (framesLeft <= 0 && !ui::animating()) continue; // nada mudou: não desenha

        if (!shown) { framesLeft = 0; continue; } // escondida: não desenha nada da interface antiga
        if (IsIconic(hwnd) || (g_occluded && g_swap->Present(0, DXGI_PRESENT_TEST) == DXGI_STATUS_OCCLUDED)) {
            framesLeft = 0;
            Sleep(10);
            continue;
        }
        g_occluded = false;

        if (g_newDpi) {
            art::buildFonts(g_newDpi / 96.f);
            ImGui_ImplDX11_InvalidateDeviceObjects();
            ui::rescale();
            g_newDpi = 0;
        }
        if (g_resizeW && g_resizeH) {
            cleanupRT();
            g_swap->ResizeBuffers(0, g_resizeW, g_resizeH, DXGI_FORMAT_UNKNOWN, 0);
            g_resizeW = g_resizeH = 0;
            createRT();
        }

        ImGui_ImplDX11_NewFrame();
        ImGui_ImplWin32_NewFrame();
        ImGui::NewFrame();
        ui::frame();
        ImGui::Render();
        const float clear[4] = {10 / 255.f, 6 / 255.f, 20 / 255.f, 1};
        g_ctx->OMSetRenderTargets(1, &g_rtv, nullptr);
        g_ctx->ClearRenderTargetView(g_rtv, clear);
        ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
        HRESULT hr = g_swap->Present(1, 0); // vsync
        g_occluded = hr == DXGI_STATUS_OCCLUDED;
        framesLeft--;
#ifdef LV_FRAMEDEBUG
        {
            static int frames = 0;
            static DWORD t0 = GetTickCount();
            frames++;
            if (GetTickCount() - t0 > 2000) {
                fprintf(stderr, "frames=%d anim=%d wantText=%d\n", frames, (int)ui::animating(), (int)io.WantTextInput);
                frames = 0;
                t0 = GetTickCount();
            }
        }
#endif
        ui::afterFrame();
    }

    webui::stop();
    ImGui_ImplDX11_Shutdown();
    ImGui_ImplWin32_Shutdown();
    ImGui::DestroyContext();
    cleanupDevice();
    CoUninitialize();
    if (mutex) CloseHandle(mutex);
    return 0;
}
