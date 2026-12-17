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
#include <mmsystem.h>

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
// v114c: versão do protocolo da memória compartilhada (cabeçalho[11]) e do {"ev":"ready","proto":n}. O cliente
// (multiplayer/crates/client/src/nui_html.rs, PROTO) compara: diferente = arquivos de versões diferentes.
// 2 = cabeçalho do v113c (seq, w, h, dirty x/y/w/h, rows, input, mode). Mudou o cabeçalho? Suba aqui e lá.
static constexpr uint32_t kProto = 2;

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

// Escreve na memória compartilhada só as partes que mudaram (v113c). Antes: a tela inteira (3440x1440 = 20 MB)
// a cada captura, e o cliente misturava tudo de novo. Agora o cabeçalho leva o retângulo que mudou.
//   bytes 16..32: x, y, w, h do que mudou desde o quadro seq-2 (w = 0: tudo)
//   bytes 32: linhas com algum pixel visível (0 = nada na tela)   36: último "t" de entrada já aplicado
//   bytes 40: modo (1 = placa de vídeo, 2 = CapturePreview)
struct Publisher {
    uint8_t* shm = nullptr;
    size_t shmSize = 0;
    uint32_t seq = 0;
    int w = 0, h = 0;              // tamanho do último quadro publicado
    std::vector<uint8_t> prev;      // último quadro, no formato de origem (para comparar com memcmp)
    std::vector<uint32_t> rowAlpha; // pixels visíveis por linha
    bool prevBgra = false;
    uint32_t inputApplied = 0, mode = 0;
    // estatísticas (10 s)
    uint64_t frames = 0, pixels = 0;
    double copyMs = 0;

    // Publica um quadro w x h; row(y) = ponteiro para a linha y (RGBA, ou BGRA se bgra).
    template <class Row>
    bool publish(int fw, int fh, bool bgra, Row&& row) {
        if (!shm || kHeader + (size_t)fw * fh * 4 > shmSize) return false;
        LARGE_INTEGER t0, t1, fq;
        QueryPerformanceCounter(&t0);
        bool full = fw != w || fh != h || bgra != prevBgra || prev.size() != (size_t)fw * fh * 4;
        if (full) {
            w = fw, h = fh, prevBgra = bgra;
            prev.assign((size_t)fw * fh * 4, 0);
            rowAlpha.assign(fh, 0);
        }
        auto* hd = (volatile uint32_t*)shm;
        uint8_t* dst = shm + kHeader;
        const size_t stride = (size_t)fw * 4;
        int x0 = fw, x1 = -1, y0 = fh, y1 = -1;
        bool started = false;
        for (int y = 0; y < fh; y++) {
            const uint8_t* s = row(y);
            uint8_t* p = &prev[y * stride];
            int a = 0, b = fw - 1;
            if (!full) {
                if (memcmp(s, p, stride) == 0) continue;
                const uint32_t *s32 = (const uint32_t*)s, *p32 = (const uint32_t*)p;
                while (a < fw && s32[a] == p32[a]) a++;
                while (b > a && s32[b] == p32[b]) b--;
            }
            if (!started) {
                started = true;
                seq += 1; // ímpar: escrevendo
                hd[1] = seq;
            }
            memcpy(p + a * 4, s + a * 4, (size_t)(b - a + 1) * 4);
            uint8_t* d = dst + y * stride;
            if (bgra) {
                for (int x = a; x <= b; x++) {
                    const uint8_t* q = s + x * 4;
                    uint8_t* o = d + x * 4;
                    o[0] = q[2], o[1] = q[1], o[2] = q[0], o[3] = q[3];
                }
            } else {
                memcpy(d + a * 4, s + a * 4, (size_t)(b - a + 1) * 4);
            }
            uint32_t vis = 0;
            for (int x = 0; x < fw; x++) vis += p[x * 4 + 3] != 0;
            rowAlpha[y] = vis;
            x0 = std::min(x0, a), x1 = std::max(x1, b), y0 = std::min(y0, y), y1 = std::max(y1, y);
        }
        if (!started && !full) return false; // nada mudou: nem mexe na memória
        if (!started) seq += 1, hd[1] = seq;
        uint32_t rows = 0;
        for (auto v : rowAlpha) rows += v != 0;
        if (full || x1 < 0) x0 = 0, y0 = 0, x1 = fw - 1, y1 = fh - 1;
        hd[4] = (uint32_t)x0, hd[5] = (uint32_t)y0, hd[6] = full ? 0u : (uint32_t)(x1 - x0 + 1), hd[7] = (uint32_t)(y1 - y0 + 1);
        hd[8] = rows;
        hd[9] = inputApplied;
        hd[10] = mode;
        hd[2] = (uint32_t)fw;
        hd[3] = (uint32_t)fh;
        hd[0] = kMagic;
        seq += 1; // par: pronto
        hd[1] = seq;
        QueryPerformanceCounter(&t1);
        QueryPerformanceFrequency(&fq);
        copyMs += (t1.QuadPart - t0.QuadPart) * 1000.0 / fq.QuadPart;
        frames++;
        pixels += (uint64_t)(x1 - x0 + 1) * (y1 - y0 + 1);
        return true;
    }
};

static double nowMs() {
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&f);
    return t.QuadPart * 1000.0 / f.QuadPart;
}

struct Host {
    HWND hwnd = nullptr;
    NuiManager nui;
    Publisher pub;
    int w = 1920, h = 1080;
    std::map<std::string, Bitmap> last; // última captura de cada página (CapturePreview)
    std::vector<uint8_t> cur;           // páginas juntadas (CapturePreview)
    int capturing = 0;
    double captureStart = 0, captureMs = 0, nextCapture = 0;
    uint64_t captures = 0;
    std::map<int, NuiManager::Reply> replies;
    int nextId = 1;
    std::string focusRes;
    bool mouseFocus = false;
    bool gpu = false;             // captura pela placa ligada
    uint32_t lastInput = 0;       // último "t" de entrada recebido do cliente
    uint64_t gpuFrames = 0, gpuTotal = 0; // quadros da placa recebidos (10 s / sempre)
    size_t checkedPages = 0;      // páginas conferidas (placa x CapturePreview)
    double checkAt = 0;           // quando conferir
    bool probing = false;         // a próxima captura do CapturePreview só serve para conferir a placa
    double statsAt = 0;
    // v116c: quadro vazio da placa só vai para o jogo se continuar vazio por kBlankHoldMs (antes um quadro
    // transparente no meio fazia a página sumir e voltar: a tela piscava)
    double blankSince = 0;
    int blankW = 0, blankH = 0;
    uint64_t blanksHeld = 0;
    std::vector<uint8_t> zeros;
    // v116c: a placa tem que acompanhar a página animando (>= kMinGpuFps); senão volta para o CapturePreview
    double winStart = 0;
    uint64_t winFrames = 0;
    bool winAnimAll = false;
    static constexpr double kBlankHoldMs = 300, kWindowMs = 2000, kMinGpuFps = 20;

    void publishCpu() {
        size_t n = (size_t)w * h * 4;
        cur.assign(n, 0);
        bool first = true;
        for (auto& name : nui.drawOrder()) {
            auto it = last.find(name);
            if (it == last.end()) continue;
            const Bitmap& b = it->second;
            UINT cw = std::min<UINT>(b.w, (UINT)w), ch = std::min<UINT>(b.h, (UINT)h);
            for (UINT y = 0; y < ch; y++) {
                const uint8_t* s = &b.px[(size_t)y * b.w * 4];
                uint8_t* d = &cur[(size_t)y * w * 4];
                if (first) { // primeira página: cópia direta
                    memcpy(d, s, (size_t)cw * 4);
                    continue;
                }
                for (UINT x = 0; x < cw; x++, s += 4, d += 4) {
                    unsigned a = s[3];
                    if (a == 0) continue;
                    if (a == 255) {
                        memcpy(d, s, 4);
                        continue;
                    }
                    unsigned ia = 255 - a;
                    for (int k = 0; k < 4; k++) d[k] = (uint8_t)(s[k] + (d[k] * ia + 127) / 255);
                }
            }
            first = false;
        }
        pub.mode = 2;
        pub.inputApplied = lastInput;
        pub.publish(w, h, false, [&](int y) { return &cur[(size_t)y * w * 4]; });
    }

    // Visível em quantos % dos pixels (para conferir a placa contra o CapturePreview).
    static double visible(const uint8_t* px, size_t n, size_t step) {
        size_t vis = 0, tot = 0;
        for (size_t i = 0; i < n; i += step, tot++) vis += px[i * 4 + 3] != 0;
        return tot ? (double)vis / tot : 0;
    }

    void captureAll() {
        if (capturing > 0) return;
        auto names = nui.drawOrder();
        if (names.empty()) {
            if (!last.empty() || pub.w == 0) last.clear(), publishCpu();
            return;
        }
        for (auto it = last.begin(); it != last.end();) // páginas que sumiram
            it = std::find(names.begin(), names.end(), it->first) == names.end() ? last.erase(it) : std::next(it);
        capturing = (int)names.size();
        captureStart = nowMs();
        for (auto& n : names) {
            nui.capture(n, [this, n](bool ok, std::string png) {
                Bitmap b;
                if (ok && decodePng(png, b)) last[n] = std::move(b);
                if (--capturing == 0) captured();
            });
        }
    }

    void captured() {
        captureMs += nowMs() - captureStart;
        captures++;
        if (!probing) return publishCpu();
        probing = false;
        // confere: a imagem da placa tem que mostrar o mesmo que o CapturePreview (senão volta para o caminho antigo)
        double cpu = 0;
        for (auto& [n, b] : last) cpu = std::max(cpu, visible(b.px.data(), b.px.size() / 4, 7));
        double g = pub.w == w && pub.h == h ? visible(pub.shm + kHeader, (size_t)w * h, 7) : 0;
        bool bad = (cpu > 0.02 && g < cpu * 0.25) || (g > 0.95 && cpu < 0.6) || gpuTotal == 0;
        emit({{"ev", "log"},
              {"text", "nui-host: conferindo a placa: visivel " + std::to_string((int)(g * 100)) + "% (placa) x " + std::to_string((int)(cpu * 100)) +
                           "% (CapturePreview) -> " + (bad ? "diferente, volto para o CapturePreview" : "ok")}});
        if (bad) {
            gpu = false;
            nui.gpuStop();
            publishCpu();
        }
    }

    // Quadro todo transparente? (amostra de 1 em 13 pixels por linha, 1 em 4 linhas: rápido)
    static bool blankFrame(const uint8_t* px, UINT pitch, UINT fw, UINT fh) {
        for (UINT y = 0; y < fh; y += 4) {
            const uint8_t* r = px + (size_t)y * pitch;
            for (UINT x = 0; x < fw; x += 13)
                if (r[x * 4 + 3]) return false;
        }
        return true;
    }
    // O último quadro publicado tinha alguma coisa visível.
    bool shownSomething() const { return pub.shm && pub.w > 0 && ((volatile uint32_t*)pub.shm)[8] != 0 && !nui.drawOrder().empty(); }

    // Uma volta do laço (~1 ms): quadro novo da placa, ou CapturePreview a cada 33 ms sem a placa.
    void tick() {
        double t = nowMs();
        if (gpu) {
            nui.gpuPoll([&](const uint8_t* px, UINT pitch, UINT fw, UINT fh) {
                gpuFrames++, gpuTotal++, winFrames++;
                pub.mode = 1;
                pub.inputApplied = lastInput;
                if (blankFrame(px, pitch, fw, fh) && shownSomething()) {
                    // vazio de repente: segura (pode ser um quadro pela metade); publica só se continuar vazio
                    if (blankSince == 0) blankSince = t;
                    blankW = (int)fw, blankH = (int)fh;
                    blanksHeld++;
                    return;
                }
                blankSince = 0;
                pub.publish((int)fw, (int)fh, true, [&](int y) { return px + (size_t)y * pitch; });
            });
            if (blankSince > 0 && t - blankSince >= kBlankHoldMs) {
                blankSince = 0; // continuou vazio: a página sumiu de verdade
                zeros.assign((size_t)blankW * 4, 0);
                pub.publish(blankW, blankH, true, [&](int) { return zeros.data(); });
            }
            // a placa acompanha a página animando? (janela de 2 s inteira com animação)
            bool anim = nui.animating() > 0;
            if (winStart == 0 || !anim) winStart = t, winFrames = 0, winAnimAll = anim;
            else if (t - winStart >= kWindowMs) {
                double fps = winFrames * 1000.0 / (t - winStart);
                if (winAnimAll && fps < kMinGpuFps && gpuTotal > 0) {
                    char buf[200];
                    snprintf(buf, sizeof buf, "nui-host: a placa entregou so %.1f quadros/s com a pagina animando (2 s); troco para o CapturePreview", fps);
                    emit({{"ev", "log"}, {"text", buf}});
                    gpu = false;
                    nui.gpuStop();
                    nextCapture = 0;
                    blankSince = 0;
                    return;
                }
                winStart = t, winFrames = 0, winAnimAll = anim;
            }
            // página nova carregada: confere uma vez (1,5 s depois) contra o CapturePreview
            size_t loaded = 0;
            for (auto& n : nui.drawOrder()) loaded += nui.loaded(n);
            if (loaded > checkedPages) {
                checkedPages = loaded;
                checkAt = t + 1500;
            }
            if (checkAt > 0 && t >= checkAt && capturing == 0) {
                checkAt = 0;
                probing = true;
                captureAll();
                if (capturing == 0) probing = false;
            }
        } else if (t >= nextCapture && capturing == 0) {
            nextCapture = t + 33; // até 30 por segundo; a próxima só depois desta terminar
            captureAll();
        }
        if (t >= statsAt) {
            if (statsAt > 0 && !nui.drawOrder().empty()) {
                char buf[256];
                snprintf(buf, sizeof buf, "nui-host: modo %s, %.1f quadros/s publicados (%llu/10s), %llu da placa, %llu vazios segurados, captura %.1f ms, copia %.2f ms/quadro, area %.0f%%, animando %d",
                         gpu ? "placa" : "CapturePreview", pub.frames / 10.0, (unsigned long long)pub.frames, (unsigned long long)gpuFrames,
                         (unsigned long long)blanksHeld, captures ? captureMs / captures : 0.0, pub.frames ? pub.copyMs / pub.frames : 0.0,
                         pub.frames && w * h ? 100.0 * pub.pixels / pub.frames / ((double)w * h) : 0.0, nui.animating());
                emit({{"ev", "log"}, {"text", buf}});
            }
            statsAt = t + 10000;
            pub.frames = pub.pixels = 0, pub.copyMs = 0, gpuFrames = 0, captures = 0, captureMs = 0, blanksHeld = 0;
        }
    }

    void command(const json& c) {
        std::string op = c.value("op", "");
        if (c.contains("t")) lastInput = std::max<uint32_t>(lastInput, c.value("t", 0u));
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
                pub.w = 0; // próximo quadro inteiro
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
        host.pub.shm = (uint8_t*)MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, 0);
        if (host.pub.shm && VirtualQuery(host.pub.shm, &mi, sizeof mi)) host.pub.shmSize = mi.RegionSize;
    }
    if (!host.pub.shm) {
        emit({{"ev", "log"}, {"text", "nui: não abri a memória compartilhada do cliente"}});
        return 3;
    }
    if (host.pub.shmSize >= kHeader) ((volatile uint32_t*)host.pub.shm)[11] = kProto;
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
    // v118c: CapturePreview (até 30x/s) é o padrão; a placa de vídeo só com SIXM_NUI_PLACA=1 (nui_placa = 1 no
    // sixm.ini). Desde a v113c a placa parava de entregar quadros da página e o jogo piscava.
    const char* placa = getenv("SIXM_NUI_PLACA");
    host.gpu = placa && strcmp(placa, "1") == 0 && getenv("SIXM_NUI_CPU") == nullptr && host.nui.gpuStart();
    emit({{"ev", "log"}, {"text", host.gpu ? std::string("nui-host: captura pela placa de video (Windows.Graphics.Capture)")
                                           : "nui-host: captura pelo CapturePreview (" + (host.nui.gpuError().empty() ? std::string("placa desligada; nui_placa = 1 liga") : host.nui.gpuError()) + ")"}});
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
    // laço de ~1 ms: mensagens da janela/WebView2 + quadro novo da placa (antes: um timer de 66 ms)
    timeBeginPeriod(1);
    MSG m;
    for (bool run = true; run;) {
        MsgWaitForMultipleObjectsEx(0, nullptr, 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) {
            if (m.message == WM_QUIT) {
                run = false;
                break;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if (run) host.tick();
    }
    timeEndPeriod(1);
    host.nui.destroyAll();
    return 0;
}
