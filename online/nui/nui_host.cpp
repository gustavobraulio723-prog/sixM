// multisix-nui.exe — NUI em HTML para dentro do jogo (como o subprocesso CEF do FiveM).
//
// O cliente do jogo (sixm_client.dll, nui_html.rs) abre este programa com:
//     multisix-nui.exe <nome do mapeamento de memória> <largura> <altura> <pasta de dados>
// e conversa por stdin/stdout, uma linha JSON por mensagem:
//   cliente -> aqui: {"op":"create","res":r,"folder":pasta,"page":"html/index.html"} | {"op":"destroy","res":r}
//                    {"op":"send","res":r,"json":"..."}  (SendNUIMessage -> window 'message')
//                    {"op":"focus","res":r,"keys":true,"mouse":true}
//                    {"op":"mouse","kind":"move|down|up|wheel","x":..,"y":..,"button":0|1|2,"delta":120}
//                    {"op":"key","kind":"char|down|up","ch":"a","vk":13}
//                    {"op":"reply","id":n,"ok":true,"data":"..."}  (resposta do RegisterNUICallback)
//                    {"op":"size","w":..,"h":..} | {"op":"quit"}
//   aqui -> cliente: {"ev":"ready"} | {"ev":"log","text":..} | {"ev":"cb","id":n,"res":r,"name":..,"body":..}
// Cada página é um WebView2 (Chromium do Edge) numa janela fora da tela. ~15 vezes por segundo as páginas são
// capturadas (CapturePreview), juntadas por ordem e copiadas para a memória compartilhada (RGBA pré-multiplicado):
//   [u32 'NUI1'][u32 seq (ímpar = escrevendo)][u32 w][u32 h][48 bytes livres][w*h*4 pixels]
#include "../sim/nui_win.h"

#include <objbase.h>
#include <wincodec.h>
#include <windowsx.h>

#include <nlohmann/json.hpp>

#include <atomic>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <map>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

using json = nlohmann::json;

static constexpr UINT WM_CMD = WM_APP + 1;
static constexpr uint32_t kMagic = 0x3149554E; // "NUI1"
static constexpr size_t kHeader = 64;
// v120c: versão do protocolo da memória compartilhada (cabeçalho[11]) e do {"ev":"ready","proto":n}. O cliente
// (multiplayer/crates/client/src/nui_html.rs, PROTO) compara: diferente = arquivos de versões diferentes.
// 3 = de volta ao cabeçalho e à entrega do v112c (CapturePreview, quadro inteiro). Mudou o cabeçalho? Suba aqui e lá.
static constexpr uint32_t kProto = 3;

static std::mutex g_out;
static void emit(const json& j) {
    std::lock_guard lk(g_out);
    std::string s = j.dump() + "\n";
    fwrite(s.data(), 1, s.size(), stdout);
    fflush(stdout);
}

struct Bitmap {
    UINT w = 0, h = 0;
    std::vector<uint8_t> px; // RGBA pré-multiplicado
};

static IWICImagingFactory* g_wic = nullptr;

static bool decodePng(const std::string& png, Bitmap& out) {
    if (!g_wic || png.empty()) return false;
    IWICStream* st = nullptr;
    IWICBitmapDecoder* dec = nullptr;
    IWICBitmapFrameDecode* fr = nullptr;
    IWICFormatConverter* cv = nullptr;
    bool ok = false;
    if (SUCCEEDED(g_wic->CreateStream(&st)) && SUCCEEDED(st->InitializeFromMemory((BYTE*)png.data(), (DWORD)png.size())) &&
        SUCCEEDED(g_wic->CreateDecoderFromStream(st, nullptr, WICDecodeMetadataCacheOnDemand, &dec)) && SUCCEEDED(dec->GetFrame(0, &fr)) &&
        SUCCEEDED(g_wic->CreateFormatConverter(&cv)) &&
        SUCCEEDED(cv->Initialize(fr, GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom)) &&
        SUCCEEDED(cv->GetSize(&out.w, &out.h))) {
        out.px.resize((size_t)out.w * out.h * 4);
        ok = SUCCEEDED(cv->CopyPixels(nullptr, out.w * 4, (UINT)out.px.size(), out.px.data()));
    }
    if (cv) cv->Release();
    if (fr) fr->Release();
    if (dec) dec->Release();
    if (st) st->Release();
    return ok;
}

struct Host {
    HWND hwnd = nullptr;
    NuiManager nui;
    uint8_t* shm = nullptr;
    size_t shmSize = 0;
    int w = 1920, h = 1080;
    std::map<std::string, Bitmap> last; // última captura de cada página
    std::map<std::string, std::string> lastPng; // v136: a última captura em PNG (igual à anterior: não refaz a imagem)
    int capturing = 0;
    // v136: com o mouse/teclado/mensagens mexendo nas páginas captura a cada 16 ms (60/s); parado, a cada 66 ms como antes
    ULONGLONG activeUntil = 0, lastCapture = 0;
    void touch() { activeUntil = GetTickCount64() + 1500; }
    void tick() {
        ULONGLONG now = GetTickCount64();
        if (now >= activeUntil && now - lastCapture < 66) return;
        lastCapture = now;
        captureAll();
    }
    uint32_t seq = 0;
    std::map<int, NuiManager::Reply> replies;
    int nextId = 1;
    std::string focusRes;
    bool mouseFocus = false;

    void publish() {
        if (!shm) return;
        size_t need = kHeader + (size_t)w * h * 4;
        if (need > shmSize) return;
        auto* hd = (volatile uint32_t*)shm;
        seq += 1; // ímpar: escrevendo
        hd[1] = seq;
        uint8_t* dst = shm + kHeader;
        memset(dst, 0, (size_t)w * h * 4);
        for (auto& name : nui.drawOrder()) {
            auto it = last.find(name);
            if (it == last.end()) continue;
            const Bitmap& b = it->second;
            UINT cw = std::min<UINT>(b.w, (UINT)w), ch = std::min<UINT>(b.h, (UINT)h);
            for (UINT y = 0; y < ch; y++) {
                const uint8_t* s = &b.px[(size_t)y * b.w * 4];
                uint8_t* d = dst + (size_t)y * w * 4;
                for (UINT x = 0; x < cw; x++, s += 4, d += 4) {
                    unsigned a = s[3];
                    if (a == 0) continue;
                    unsigned ia = 255 - a;
                    for (int k = 0; k < 4; k++) d[k] = (uint8_t)(s[k] + (d[k] * ia + 127) / 255);
                }
            }
        }
        hd[2] = (uint32_t)w;
        hd[3] = (uint32_t)h;
        hd[0] = kMagic;
        seq += 1; // par: pronto
        hd[1] = seq;
    }

    void captureAll() {
        if (capturing > 0) return;
        auto names = nui.drawOrder();
        if (names.empty()) {
            if (!last.empty()) last.clear(), publish();
            return;
        }
        for (auto it = last.begin(); it != last.end();) // páginas que sumiram
            it = std::find(names.begin(), names.end(), it->first) == names.end() ? (lastPng.erase(it->first), last.erase(it)) : std::next(it);
        capturing = (int)names.size();
        auto changed = std::make_shared<bool>(false);
        for (auto& n : names) {
            nui.capture(n, [this, n, changed](bool ok, std::string png) {
                if (ok && lastPng[n] != png) {
                    Bitmap b;
                    if (decodePng(png, b)) last[n] = std::move(b), lastPng[n] = std::move(png), *changed = true;
                }
                if (--capturing == 0 && *changed) publish();
            });
        }
    }

    void command(const json& c) {
        std::string op = c.value("op", "");
        if (op != "reply" && op != "quit") touch();
        if (op == "create") nui.create(c.value("res", ""), c.value("folder", ""), c.value("page", ""));
        else if (op == "destroy") nui.destroy(c.value("res", ""));
        else if (op == "send") nui.send(c.value("res", ""), c.value("json", "null"));
        else if (op == "focus") {
            focusRes = c.value("keys", false) || c.value("mouse", false) ? c.value("res", "") : "";
            mouseFocus = c.value("mouse", false);
            nui.focus(c.value("res", ""), c.value("keys", false) || c.value("mouse", false), mouseFocus);
        } else if (op == "reply") {
            auto it = replies.find(c.value("id", 0));
            if (it != replies.end()) {
                it->second(c.value("ok", true), c.value("data", "null"));
                replies.erase(it);
            }
        } else if (op == "size") {
            int nw = std::clamp(c.value("w", w), 64, 3840), nh = std::clamp(c.value("h", h), 64, 2160);
            if (nw != w || nh != h) {
                w = nw, h = nh;
                SetWindowPos(hwnd, nullptr, -w - 64, 0, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                nui.resize();
            }
        } else if (op == "mouse") {
            std::string k = c.value("kind", "move");
            int x = c.value("x", 0), y = c.value("y", 0), b = c.value("button", 0);
            UINT msg = WM_MOUSEMOVE;
            WPARAM wp = 0;
            if (k == "down") msg = b == 1 ? WM_RBUTTONDOWN : b == 2 ? WM_MBUTTONDOWN : WM_LBUTTONDOWN, wp = b == 1 ? MK_RBUTTON : b == 2 ? MK_MBUTTON : MK_LBUTTON;
            else if (k == "up") msg = b == 1 ? WM_RBUTTONUP : b == 2 ? WM_MBUTTONUP : WM_LBUTTONUP;
            else if (k == "wheel") {
                msg = WM_MOUSEWHEEL;
                wp = MAKEWPARAM(0, (short)c.value("delta", 120));
                POINT p{x, y};
                ClientToScreen(hwnd, &p); // a roda vai em coordenadas de tela
                x = p.x, y = p.y;
            }
            LRESULT r = 0;
            nui.handle(hwnd, msg, wp, MAKELPARAM((short)x, (short)y), r);
        } else if (op == "key" && !focusRes.empty()) {
            // A janela daqui nunca está em primeiro plano: o teclado entra como eventos na própria página.
            std::string k = c.value("kind", "char");
            if (k == "char") {
                nui.script(focusRes, "(()=>{const t=" + json(c.value("ch", "")).dump() +
                                         ";const e=document.activeElement;document.dispatchEvent(new KeyboardEvent('keydown',{key:t,bubbles:true}));"
                                         "if(e&&(e.isContentEditable||'value' in e)&&!document.execCommand('insertText',false,t)&&'value' in e){"
                                         "try{const a=e.selectionStart??e.value.length,b=e.selectionEnd??a;e.value=e.value.slice(0,a)+t+e.value.slice(b);"
                                         "e.selectionStart=e.selectionEnd=a+t.length;}catch(_){e.value+=t;}e.dispatchEvent(new Event('input',{bubbles:true}));}"
                                         "document.dispatchEvent(new KeyboardEvent('keyup',{key:t,bubbles:true}));})()");
            } else {
                static const std::map<int, const char*> names{{8, "Backspace"}, {9, "Tab"}, {13, "Enter"}, {27, "Escape"}, {37, "ArrowLeft"},
                                                              {38, "ArrowUp"}, {39, "ArrowRight"}, {40, "ArrowDown"}, {46, "Delete"}};
                int vk = c.value("vk", 0);
                auto it = names.find(vk);
                std::string key = it == names.end() ? std::string(1, (char)vk) : it->second;
                std::string type = k == "down" ? "keydown" : "keyup";
                std::string extra = (k == "down" && vk == 8) ? "if(e&&'value' in e&&!document.execCommand('delete')){e.value=e.value.slice(0,-1);e.dispatchEvent(new Event('input',{bubbles:true}));}" : "";
                nui.script(focusRes, "(()=>{const e=document.activeElement;" + extra + "(e||document).dispatchEvent(new KeyboardEvent('" + type +
                                         "',{key:" + json(key).dump() + ",keyCode:" + std::to_string(vk) + ",which:" + std::to_string(vk) +
                                         ",bubbles:true}));if('" + type + "'==='keydown'&&" + std::to_string(vk) +
                                         "===13&&e&&e.form&&e.tagName==='INPUT')e.form.requestSubmit&&e.form.requestSubmit();})()");
            }
        } else if (op == "quit") PostQuitMessage(0);
    }
};

static Host* g_host = nullptr;

static LRESULT CALLBACK wndProc(HWND hwnd, UINT msg, WPARAM w, LPARAM l) {
    if (msg == WM_CMD) {
        auto* s = (std::string*)l;
        json c = json::parse(*s, nullptr, false);
        delete s;
        if (g_host && c.is_object()) g_host->command(c);
        return 0;
    }
    if (msg == WM_TIMER && g_host) {
        g_host->tick();
        return 0;
    }
    if (g_host) {
        LRESULT r = 0;
        if (g_host->nui.handle(hwnd, msg, w, l, r)) return r;
    }
    if (msg == WM_DESTROY) PostQuitMessage(0);
    return DefWindowProcW(hwnd, msg, w, l);
}

int wmain(int argc, wchar_t** argv) {
    if (argc < 5) {
        fprintf(stderr, "uso: multisix-nui.exe <mapeamento> <largura> <altura> <pasta de dados>\n");
        return 2;
    }
    // o Chromium não pode parar de desenhar só porque a janela está fora da tela
    SetEnvironmentVariableW(L"WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                            L"--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding");
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&g_wic));
    Host host;
    g_host = &host;
    host.w = std::clamp(_wtoi(argv[2]), 64, 3840);
    host.h = std::clamp(_wtoi(argv[3]), 64, 2160);
    HANDLE map = OpenFileMappingW(FILE_MAP_ALL_ACCESS, FALSE, argv[1]);
    if (map) {
        MEMORY_BASIC_INFORMATION mi{};
        host.shm = (uint8_t*)MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, 0);
        if (host.shm && VirtualQuery(host.shm, &mi, sizeof mi)) host.shmSize = mi.RegionSize;
    }
    if (!host.shm) {
        emit({{"ev", "log"}, {"text", "nui: não abri a memória compartilhada do cliente"}});
        return 3;
    }
    if (host.shmSize >= kHeader) ((volatile uint32_t*)host.shm)[11] = kProto;
    WNDCLASSW wc{};
    wc.lpfnWndProc = wndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = L"multisix-nui";
    RegisterClassW(&wc);
    host.hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, wc.lpszClassName, L"multiSIX NUI", WS_POPUP, -host.w - 64, 0, host.w, host.h,
                                nullptr, nullptr, wc.hInstance, nullptr);
    ShowWindow(host.hwnd, SW_SHOWNOACTIVATE);
    host.nui.log = [](const std::string& s) { emit({{"ev", "log"}, {"text", s}}); };
    host.nui.onCallback = [&host](const std::string& res, const std::string& name, const std::string& body, NuiManager::Reply reply) {
        int id = host.nextId++;
        host.replies[id] = std::move(reply);
        emit({{"ev", "cb"}, {"id", id}, {"res", res}, {"name", name}, {"body", body}});
    };
    if (!host.nui.init(host.hwnd, argv[4])) {
        emit({{"ev", "log"}, {"text", host.nui.status()}});
        return 4;
    }
    SetTimer(host.hwnd, 1, 16, nullptr); // v136: 16 ms (ver Host::tick)
    emit({{"ev", "ready"}, {"proto", kProto}});
    DWORD mainThread = GetCurrentThreadId();
    HWND target = host.hwnd;
    std::thread([target, mainThread] {
        std::string line;
        while (std::getline(std::cin, line)) {
            if (line.empty()) continue;
            PostMessageW(target, WM_CMD, 0, (LPARAM) new std::string(line));
        }
        PostThreadMessageW(mainThread, WM_QUIT, 0, 0); // o cliente fechou: sai junto
    }).detach();
    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    host.nui.destroyAll();
    return 0;
}
