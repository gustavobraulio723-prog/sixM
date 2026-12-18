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
// Cada página é um WebView2 (Chromium do Edge) numa janela fora da tela (todas na mesma janela, por DirectComposition).
// v140: a janela é capturada com Windows.Graphics.Capture (multisix_nuicap.dll, em Rust; só quando ela muda, imagem
// crua da GPU); sem a DLL ou sem WGC volta para o CapturePreview (PNG por página, lento). A imagem vai para a memória
// compartilhada numa troca tripla sem trava (como `multiplayer/crates/client/src/tripla.rs`), com o retângulo que
// mudou: o cliente nunca lê uma imagem pela metade e copia só o pedaço novo. Layout (proto 4):
//   +0 u32 'NUI1'  +4 u32 meio (bits 0-1 imagem, bit 2 NOVA)  +8 u32 entregas  +44 u32 proto
//   +64 + i*32: imagem i: largura, altura, x, y, w, h (o que mudou desde a imagem do cliente), vazia (sem pixel visível)
//   +4096 + i * kMaxW*kMaxH*4: imagem i, RGBA pré-multiplicado, linhas de `largura` pixels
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
static constexpr size_t kHeader = 4096;
static constexpr uint32_t kMaxW = 3840, kMaxH = 2160;
static constexpr size_t kSlot = (size_t)kMaxW * kMaxH * 4;
static constexpr uint32_t kNova = 4;
// v120c: versão do protocolo da memória compartilhada (cabeçalho[11]) e do {"ev":"ready","proto":n}. O cliente
// (multiplayer/crates/client/src/nui_html.rs, PROTO) compara: diferente = arquivos de versões diferentes.
// 3 = de volta ao cabeçalho e à entrega do v112c (CapturePreview, quadro inteiro). Mudou o cabeçalho? Suba aqui e lá.
// 4 = v140: troca tripla com retângulo por imagem (cabeçalho acima).
static constexpr uint32_t kProto = 4;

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
        if (wgc) return flushVazia(), watchWgc(); // WGC entrega sozinho quando a janela muda
        ULONGLONG now = GetTickCount64();
        if (now >= activeUntil && now - lastCapture < 66) return;
        lastCapture = now;
        captureAll();
    }
    std::map<int, NuiManager::Reply> replies;
    int nextId = 1;
    std::string focusRes;
    bool mouseFocus = false;

    // ---- v140: troca tripla (igual a tripla.rs do cliente)
    struct R {
        uint32_t x = 0, y = 0, w = 0, h = 0;
        bool empty() const { return w == 0 || h == 0; }
    };
    static R uni(R a, R b) {
        if (a.empty()) return b;
        if (b.empty()) return a;
        uint32_t x0 = std::min(a.x, b.x), y0 = std::min(a.y, b.y);
        uint32_t x1 = std::max(a.x + a.w, b.x + b.w), y1 = std::max(a.y + a.h, b.y + b.h);
        return {x0, y0, x1 - x0, y1 - y0};
    }
    std::mutex pub; // publish() roda na linha da janela (CapturePreview) ou na da captura (WGC)
    uint32_t back = 0;
    bool tudo = true;
    R levado, pend[3];
    uint32_t pw = 0, ph = 0; // tamanho da última entrega
    std::vector<uint8_t> prev, cur;

    // O que mudou entre `prev` e `cur` (linhas inteiras primeiro: imagem parada custa um memcmp).
    R diff(uint32_t w, uint32_t h) const {
        size_t row = (size_t)w * 4;
        uint32_t top = 0;
        while (top < h && !memcmp(&prev[top * row], &cur[top * row], row)) top++;
        if (top == h) return {};
        uint32_t bot = h - 1;
        while (bot > top && !memcmp(&prev[bot * row], &cur[bot * row], row)) bot--;
        uint32_t l = w, r = 0;
        for (uint32_t y = top; y <= bot; y++) {
            const uint32_t* a = (const uint32_t*)&prev[y * row];
            const uint32_t* b = (const uint32_t*)&cur[y * row];
            uint32_t x = 0;
            while (x < l && a[x] == b[x]) x++;
            if (x < l) l = x;
            uint32_t x2 = w;
            while (x2 > r && a[x2 - 1] == b[x2 - 1]) x2--;
            if (x2 > r) r = x2;
        }
        if (r <= l) return {};
        return {l, top, r - l, bot - top + 1};
    }

    // `cur` (w x h, RGBA pré-multiplicado) é a imagem nova: entrega o que mudou.
    void publishCur(uint32_t w, uint32_t h) {
        if (!shm || !w || !h || w > kMaxW || h > kMaxH || cur.size() != (size_t)w * h * 4) return;
        auto* hd = (volatile uint32_t*)shm;
        R mudou;
        if (w != pw || h != ph || prev.size() != cur.size()) {
            pw = w, ph = h;
            for (auto& p : pend) p = {0, 0, w, h};
            tudo = true;
            mudou = {0, 0, w, h};
        } else {
            mudou = diff(w, h);
            if (mudou.empty() && hd[2] > 0) return; // igual à anterior
        }
        for (auto& p : pend) p = uni(p, mudou);
        R c = pend[back];
        pend[back] = {};
        uint8_t* slot = shm + kHeader + back * kSlot;
        for (uint32_t y = c.y; y < c.y + c.h; y++) memcpy(slot + ((size_t)y * w + c.x) * 4, &cur[((size_t)y * w + c.x) * 4], (size_t)c.w * 4);
        bool vazio = true;
        for (size_t i = 3; i < cur.size(); i += 4)
            if (cur[i]) {
                vazio = false;
                break;
            }
        auto* meio = (volatile LONG*)(shm + 4);
        R r = tudo ? R{0, 0, w, h} : ((*meio & kNova) ? uni(levado, mudou) : mudou);
        tudo = false;
        volatile uint32_t* m = (volatile uint32_t*)(shm + 64 + back * 32);
        m[0] = w; m[1] = h; m[2] = r.x; m[3] = r.y; m[4] = r.w; m[5] = r.h; m[6] = vazio ? 1 : 0;
        LONG antes = InterlockedExchange(meio, (LONG)(back | kNova));
        levado = r;
        back = (uint32_t)antes & 3;
        hd[2] = hd[2] + 1;
        prev.swap(cur);
    }

    // CapturePreview: junta as páginas (por ordem) em `cur` e entrega.
    void publish() {
        std::lock_guard lk(pub);
        cur.assign((size_t)w * h * 4, 0);
        uint8_t* dst = cur.data();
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
        publishCur((uint32_t)w, (uint32_t)h);
    }

    // ---- v140: captura da janela inteira com Windows.Graphics.Capture (multisix_nuicap.dll)
    using CapCb = void (*)(void*, const uint8_t*, uint32_t, uint32_t, uint32_t);
    using CapStart = void* (*)(intptr_t, CapCb, void*, char*, uint32_t);
    using CapStop = void (*)(void*);
    CapStop capStop = nullptr;
    void* cap = nullptr;
    std::atomic<bool> wgc{false};
    std::atomic<uint64_t> wgcFrames{0};
    std::atomic<uint32_t> wgcTransparent{0}; // ‰ de pixels com alfa 0 na última imagem do WGC
    ULONGLONG wgcStarted = 0;
    int check = 0; // 0 = conferir o alfa do WGC quando uma página carregar, 1 = conferindo, 2 = conferido

    static void onWgc(void* user, const uint8_t* bgra, uint32_t pitch, uint32_t fw, uint32_t fh) {
        auto* self = (Host*)user;
        if (!self->wgc.load()) return;
        std::lock_guard lk(self->pub);
        uint32_t cw = std::min<uint32_t>(fw, (uint32_t)self->w), ch = std::min<uint32_t>(fh, (uint32_t)self->h);
        uint32_t W = (uint32_t)self->w, H = (uint32_t)self->h;
        self->cur.assign((size_t)W * H * 4, 0);
        size_t zero = 0;
        for (uint32_t y = 0; y < ch; y++) {
            const uint8_t* s = bgra + (size_t)y * pitch;
            uint8_t* d = &self->cur[(size_t)y * W * 4];
            for (uint32_t x = 0; x < cw; x++, s += 4, d += 4) {
                d[0] = s[2], d[1] = s[1], d[2] = s[0], d[3] = s[3]; // BGRA -> RGBA (os dois pré-multiplicados)
                zero += s[3] == 0;
            }
        }
        size_t total = (size_t)W * H;
        self->wgcTransparent = (uint32_t)((zero + (total - (size_t)cw * ch)) * 1000 / std::max<size_t>(total, 1));
        self->wgcFrames++;
        // Uma imagem toda vazia logo depois de uma com página (a v113c via isso com a captura pela placa: piscava)
        // só vale se continuar vazia por kVazioMs (tick() entrega); uma imagem nova antes disso cancela.
        bool vazia = zero == (size_t)cw * ch;
        if (vazia && self->temPagina) {
            if (!self->vaziaDesde) self->vaziaDesde = GetTickCount64();
            return;
        }
        self->vaziaDesde = 0;
        self->temPagina = !vazia;
        self->publishCur(W, H);
    }
    static constexpr ULONGLONG kVazioMs = 150;
    bool temPagina = false;     // a última imagem entregue pelo WGC tinha página
    ULONGLONG vaziaDesde = 0;   // imagem vazia segurada desde (0 = nenhuma)
    void flushVazia() {
        std::lock_guard lk(pub);
        if (!vaziaDesde || GetTickCount64() - vaziaDesde < kVazioMs) return;
        vaziaDesde = 0;
        temPagina = false;
        publishCur((uint32_t)w, (uint32_t)h); // `cur` ainda é a imagem vazia
    }

    void startWgc() {
        wchar_t exe[MAX_PATH];
        GetModuleFileNameW(nullptr, exe, MAX_PATH);
        std::wstring dir = exe;
        dir = dir.substr(0, dir.find_last_of(L"\\/") + 1);
        HMODULE m = LoadLibraryW((dir + L"multisix_nuicap.dll").c_str());
        auto start = m ? (CapStart)(void*)GetProcAddress(m, "nuicap_start") : nullptr;
        capStop = m ? (CapStop)(void*)GetProcAddress(m, "nuicap_stop") : nullptr;
        if (!start || !capStop) {
            emit({{"ev", "log"}, {"text", "nui: captura CapturePreview (multisix_nuicap.dll nao encontrado ao lado do multisix-nui.exe)"}});
            return;
        }
        char err[512] = {};
        wgc = true;
        cap = start((intptr_t)hwnd, &Host::onWgc, this, err, sizeof err);
        if (!cap) {
            wgc = false;
            emit({{"ev", "log"}, {"text", std::string("nui: captura CapturePreview (WGC nao abriu: ") + err + ")"}});
            return;
        }
        wgcStarted = GetTickCount64();
        emit({{"ev", "log"}, {"text", "nui: captura WGC ligada (Windows.Graphics.Capture, so quando a pagina muda)"}});
    }

    void stopWgc(const std::string& why) {
        if (!wgc.exchange(false)) return;
        if (cap && capStop) capStop(cap);
        cap = nullptr;
        emit({{"ev", "log"}, {"text", "nui: captura WGC desligada (" + why + "); volto para o CapturePreview"}});
        std::lock_guard lk(pub);
        lastPng.clear(); // a próxima captura entrega tudo de novo
    }

    bool anyLoaded() {
        for (auto& n : nui.drawOrder())
            if (nui.loaded(n)) return true;
        return false;
    }

    // WGC ligado: confere uma vez que ele entrega imagem e transparência (comparando com um CapturePreview).
    void watchWgc() {
        if (!wgc || check == 2 || !anyLoaded()) return;
        ULONGLONG now = GetTickCount64();
        if (check == 0 && now - wgcStarted > 1500) {
            if (wgcFrames == 0 && now - wgcStarted > 4000) return stopWgc("nenhuma imagem em 4 s"), void(check = 2);
            if (wgcFrames == 0) return;
            check = 1;
            auto names = nui.drawOrder();
            capturing = (int)names.size();
            auto bits = std::make_shared<std::map<std::string, Bitmap>>();
            for (auto& n : names) {
                nui.capture(n, [this, n, bits](bool ok, std::string png) {
                    Bitmap b;
                    if (ok && decodePng(png, b)) (*bits)[n] = std::move(b);
                    if (--capturing > 0) return;
                    // ‰ de pixels transparentes no CapturePreview (as páginas juntas: transparente onde todas são)
                    size_t total = (size_t)w * h, zero = 0;
                    for (size_t y = 0; y < (size_t)h; y++)
                        for (size_t x = 0; x < (size_t)w; x++) {
                            bool z = true;
                            for (auto& [nm, bm] : *bits)
                                if (x < bm.w && y < bm.h && bm.px[(y * bm.w + x) * 4 + 3]) z = false;
                            zero += z;
                        }
                    uint32_t prevT = (uint32_t)(zero * 1000 / std::max<size_t>(total, 1)), wgcT = wgcTransparent.load();
                    check = 2;
                    if (bits->empty()) return;
                    if (prevT >= 50 && wgcT < 5)
                        stopWgc("a imagem do WGC veio sem transparencia: " + std::to_string(wgcT / 10.0) + "% transparente, CapturePreview " + std::to_string(prevT / 10.0) + "%");
                    else
                        emit({{"ev", "log"}, {"text", "nui: captura WGC conferida: " + std::to_string(wgcT / 10) + "% transparente (CapturePreview " + std::to_string(prevT / 10) + "%)"}});
                });
            }
        }
    }

    void captureAll() {
        if (capturing > 0 || wgc) return;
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
                std::lock_guard lk(pub);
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
    if (host.shmSize < kHeader + 3 * kSlot) {
        emit({{"ev", "log"}, {"text", "nui: memória compartilhada pequena demais (cliente de outra versão)"}});
        if (host.shmSize >= 64) ((volatile uint32_t*)host.shm)[11] = kProto;
        emit({{"ev", "ready"}, {"proto", kProto}});
        return 3;
    }
    {
        auto* hd = (volatile uint32_t*)host.shm;
        hd[0] = 0; // o cliente só lê com o magic: arruma o resto antes
        hd[11] = kProto;
        hd[1] = 1; // meio: imagem 1 (0 é daqui, 2 do cliente)
        hd[2] = 0;
        hd[0] = kMagic;
    }
    WNDCLASSW wc{};
    wc.lpfnWndProc = wndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = L"multisix-nui";
    RegisterClassW(&wc);
    // v140: WS_EX_NOREDIRECTIONBITMAP: a janela é só o DirectComposition das páginas (com a transparência delas);
    // sem isso a captura WGC pegaria o fundo da janela, opaco.
    host.hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, wc.lpszClassName, L"multiSIX NUI", WS_POPUP, -host.w - 64, 0, host.w, host.h,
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
    host.startWgc();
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
    host.stopWgc("saindo");
    host.nui.destroyAll();
    return 0;
}
