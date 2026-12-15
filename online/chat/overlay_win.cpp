// 6M-chat.exe: chat do 6M por cima da janela do jogo.
//
// É um programa separado: não entra no processo do jogo, não lê nem escreve memória dele e não
// desenha dentro dele. É uma janela transparente, sempre por cima, que fica alinhada com a janela
// do jogo. Lê o histórico que o cliente do 6M grava em <mods>\sixm-chat.txt e manda o que o
// jogador digita pelo <mods>\sixm-cmd.txt ("N say texto" / "N /comando"), que o cliente já lê.
// Funciona com o jogo em janela ou em tela cheia sem borda; em tela cheia exclusiva o Windows
// não deixa outra janela aparecer por cima.
//
// 6M-chat.exe -mods <pasta mods do VODKA> [-vodka <pasta do VODKA>] [-gamepath <pasta do jogo>]
//             [-tecla T] [-teste]
//   O jogo é reconhecido pela janela em primeiro plano: o programa dela precisa estar dentro da
//   pasta do VODKA ou da pasta do jogo. -teste trata qualquer janela como o jogo e não fecha
//   sozinho (para testar sem o jogo). Fecha sozinho 60 s depois que o jogo some, ou depois de
//   15 min se o jogo nunca aparecer. Log em <mods>\6M-chat.log.
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <tlhelp32.h>
#include <shellapi.h>

#include <algorithm>
#include <chrono>
#include <cstdarg>
#include <cstdio>
#include <cwchar>
#include <cwctype>
#include <map>
#include <string>
#include <vector>

#include "chat_core.h"

namespace {

using namespace chat6m;

std::string toUtf8(const std::wstring& w) {
    if (w.empty()) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), s.data(), n, nullptr, nullptr);
    return s;
}
std::wstring toWide(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}
uint64_t nowMs() {
    return (uint64_t)std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch()).count();
}
bool readFile(const std::wstring& path, std::string& out) {
    HANDLE h = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, 0, nullptr);
    if (h == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER sz{};
    GetFileSizeEx(h, &sz);
    out.assign((size_t)std::min<LONGLONG>(sz.QuadPart, 1 << 20), '\0');
    DWORD got = 0;
    BOOL ok = out.empty() || ReadFile(h, out.data(), (DWORD)out.size(), &got, nullptr);
    CloseHandle(h);
    out.resize(got);
    return ok;
}

struct Config {
    std::wstring mods, vodka, gamepath;
    int key = 'T';
    bool test = false;
};

struct Msg {
    Line line;
    std::wstring full;  // "autor: texto" ou o texto
    size_t authorLen = 0; // quantos caracteres de full são o autor (com ": ")
};

struct VisualLine {
    const Msg* msg;
    size_t start, end;
};

struct App {
    Config cfg;
    HWND hwnd = nullptr;
    FILE* log = nullptr;
    uint64_t startMs = nowMs();

    // jogo
    HWND game = nullptr;           // janela do jogo vista por último em primeiro plano
    bool gameFocused = false;
    uint64_t gameSeenMs = 0;       // último momento com processo do jogo vivo
    bool everSeen = false;
    std::map<DWORD, bool> pidIsGame; // cache por processo
    uint64_t nextScanMs = 0;
    bool keyWasDown = false;

    // chat
    std::vector<Msg> msgs;
    FILETIME chatTime{};
    uint64_t lastNewMs = 0;
    uint64_t nextChatCheckMs = 0;
    int scroll = 0; // linhas visuais acima do fim

    // digitação
    bool typing = false;
    std::wstring input;
    Outbox outbox;
    Recall recall;
    uint64_t lastSeq = 0;
    uint64_t caretMs = 0;

    // desenho
    int fontPx = 18;
    HFONT font = nullptr;
    int fontForPx = 0;
    float shown = 0; // opacidade atual (0 = escondida)
    RECT lastRect{};

    void logf(const char* fmt, ...) {
        if (!log) return;
        SYSTEMTIME t;
        GetLocalTime(&t);
        fprintf(log, "%02d:%02d:%02d ", t.wHour, t.wMinute, t.wSecond);
        va_list ap;
        va_start(ap, fmt);
        vfprintf(log, fmt, ap);
        va_end(ap);
        fputc('\n', log);
        fflush(log);
    }
};

App A;

std::wstring imagePath(DWORD pid) {
    std::wstring out;
    HANDLE p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!p) return out;
    wchar_t buf[MAX_PATH * 2];
    DWORD n = MAX_PATH * 2;
    if (QueryFullProcessImageNameW(p, 0, buf, &n)) out.assign(buf, n);
    CloseHandle(p);
    return out;
}

bool underGameDirs(const std::wstring& path) {
    return pathUnder(path, A.cfg.vodka) || pathUnder(path, A.cfg.gamepath);
}

bool isLauncherExe(const std::wstring& path) {
    std::wstring low = path;
    for (auto& c : low) c = (wchar_t)towlower(c);
    return low.size() >= 19 && low.compare(low.size() - 19, 19, L"\\vodka-launcher.exe") == 0;
}

// A janela em primeiro plano é do jogo?
bool foregroundIsGame(HWND fg) {
    if (!fg || fg == A.hwnd) return false;
    DWORD pid = 0;
    GetWindowThreadProcessId(fg, &pid);
    if (pid == GetCurrentProcessId()) return false;
    if (A.cfg.test) return true;
    auto it = A.pidIsGame.find(pid);
    if (it != A.pidIsGame.end()) return it->second;
    std::wstring img = imagePath(pid);
    bool g = !img.empty() && underGameDirs(img) && !isLauncherExe(img);
    A.pidIsGame[pid] = g;
    A.logf("janela em primeiro plano: %s -> %s", toUtf8(img.empty() ? L"(sem acesso)" : img).c_str(), g ? "jogo" : "outra");
    return g;
}

// Algum processo do jogo ainda está aberto?
bool gameProcessAlive() {
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return true;
    PROCESSENTRY32W pe{sizeof(pe)};
    bool alive = false;
    for (BOOL ok = Process32FirstW(snap, &pe); ok && !alive; ok = Process32NextW(snap, &pe)) {
        if (pe.th32ProcessID == GetCurrentProcessId() || pe.th32ProcessID == 0) continue;
        std::wstring img = imagePath(pe.th32ProcessID);
        if (!img.empty() && underGameDirs(img)) alive = true;
    }
    CloseHandle(snap);
    return alive;
}

void loadChat(bool force) {
    std::wstring path = A.cfg.mods + L"\\sixm-chat.txt";
    WIN32_FILE_ATTRIBUTE_DATA fa{};
    if (!GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &fa)) {
        if (!A.msgs.empty()) A.msgs.clear();
        return;
    }
    if (!force && CompareFileTime(&fa.ftLastWriteTime, &A.chatTime) == 0) return;
    A.chatTime = fa.ftLastWriteTime;
    // Histórico de uma partida anterior (arquivo mais velho que este programa) não aparece.
    ULARGE_INTEGER t;
    t.LowPart = fa.ftLastWriteTime.dwLowDateTime;
    t.HighPart = fa.ftLastWriteTime.dwHighDateTime;
    uint64_t fileMs = t.QuadPart / 10000 - 11644473600000ULL;
    if (fileMs + 2000 < A.startMs) return;
    std::string text;
    if (!readFile(path, text)) return;
    std::vector<Msg> fresh;
    for (auto& raw : splitLines(text)) {
        Msg m;
        m.line = parseLine(raw);
        if (m.line.kind == Kind::Own) {
            m.full = toWide(m.line.text);
        } else if (!m.line.author.empty()) {
            std::wstring a = toWide(m.line.author) + L": ";
            m.authorLen = a.size();
            m.full = a + toWide(m.line.text);
        } else {
            m.full = toWide(m.line.text);
        }
        fresh.push_back(std::move(m));
    }
    bool changed = fresh.size() != A.msgs.size() || (!fresh.empty() && fresh.back().full != A.msgs.back().full);
    A.msgs = std::move(fresh);
    if (changed) {
        A.lastNewMs = nowMs();
        A.scroll = 0;
    }
}

bool writeCommand(const std::string& typed) {
    std::wstring path = A.cfg.mods + L"\\sixm-cmd.txt";
    std::string cur;
    readFile(path, cur);
    uint64_t seq = nextSeq(seqInFile(cur), A.lastSeq, nowMs());
    std::string line = commandLine(seq, typed);
    if (line.empty()) return false;
    std::wstring tmp = path + L".chat.tmp";
    HANDLE h = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr);
    if (h == INVALID_HANDLE_VALUE) {
        A.logf("não consegui escrever %s (%lu)", toUtf8(tmp).c_str(), GetLastError());
        return false;
    }
    DWORD w = 0;
    WriteFile(h, line.data(), (DWORD)line.size(), &w, nullptr);
    CloseHandle(h);
    if (!MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING)) {
        A.logf("não consegui trocar %s (%lu)", toUtf8(path).c_str(), GetLastError());
        DeleteFileW(tmp.c_str());
        return false;
    }
    A.lastSeq = seq;
    A.logf("enviado %llu (%s)", (unsigned long long)seq, typed[0] == '/' ? "comando" : "mensagem");
    return true;
}

// ---------- desenho (alfa por pixel com UpdateLayeredWindow)

struct Canvas {
    int w = 0, h = 0;
    HDC dc = nullptr;
    HBITMAP bmp = nullptr, old = nullptr;
    uint32_t* px = nullptr;
    void make(HDC screen, int W, int H) {
        free();
        w = W; h = H;
        BITMAPINFO bi{};
        bi.bmiHeader = {sizeof(BITMAPINFOHEADER), W, -H, 1, 32, BI_RGB};
        dc = CreateCompatibleDC(screen);
        bmp = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, (void**)&px, nullptr, 0);
        old = (HBITMAP)SelectObject(dc, bmp);
    }
    void free() {
        if (dc) { SelectObject(dc, old); DeleteObject(bmp); DeleteDC(dc); }
        dc = nullptr; bmp = nullptr; px = nullptr;
    }
    void clear(uint32_t v = 0) { std::fill(px, px + size_t(w) * h, v); }
};

Canvas canvas, mask;

// "over" com cor premultiplicada; a = 0..255
inline void blend(int x, int y, int r, int g, int b, int a) {
    if (x < 0 || y < 0 || x >= canvas.w || y >= canvas.h || a <= 0) return;
    uint32_t& d = canvas.px[size_t(y) * canvas.w + x];
    int da = d >> 24, dr = (d >> 16) & 255, dg = (d >> 8) & 255, db = d & 255;
    int inv = 255 - a;
    int na = a + da * inv / 255;
    int nr = r * a / 255 + dr * inv / 255;
    int ng = g * a / 255 + dg * inv / 255;
    int nb = b * a / 255 + db * inv / 255;
    d = uint32_t(na) << 24 | uint32_t(nr) << 16 | uint32_t(ng) << 8 | uint32_t(nb);
}

void fillRect(int x0, int y0, int x1, int y1, int r, int g, int b, int a) {
    for (int y = std::max(0, y0); y < std::min(canvas.h, y1); y++)
        for (int x = std::max(0, x0); x < std::min(canvas.w, x1); x++) blend(x, y, r, g, b, a);
}

// Pinta o que foi escrito em branco no mask com sombra e cor; opacity 0..1.
void compositeMask(COLORREF color, float opacity) {
    int r = GetRValue(color), g = GetGValue(color), b = GetBValue(color);
    for (int pass = 0; pass < 2; pass++) {
        int off = pass == 0 ? std::max(1, A.fontPx / 14) : 0;
        for (int y = 0; y < mask.h; y++)
            for (int x = 0; x < mask.w; x++) {
                int cov = mask.px[size_t(y) * mask.w + x] & 255; // texto branco: canal azul = cobertura
                if (!cov) continue;
                if (pass == 0) blend(x + off, y + off, 0, 0, 0, int(cov * 0.85f * opacity));
                else blend(x, y, r, g, b, int(cov * opacity));
            }
    }
}

void ensureFont() {
    if (A.font && A.fontForPx == A.fontPx) return;
    if (A.font) DeleteObject(A.font);
    A.font = CreateFontW(-A.fontPx, 0, 0, 0, FW_SEMIBOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                         CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, DEFAULT_PITCH, L"Segoe UI");
    A.fontForPx = A.fontPx;
}

int textWidth(HDC dc, const wchar_t* s, size_t n) {
    if (!n) return 0;
    SIZE sz{};
    GetTextExtentPoint32W(dc, s, (int)n, &sz);
    return sz.cx;
}

std::vector<VisualLine> wrap(HDC dc, int maxW) {
    std::vector<VisualLine> out;
    for (auto& m : A.msgs) {
        size_t pos = 0, len = m.full.size();
        if (!len) continue;
        while (pos < len) {
            int fit = 0;
            SIZE sz{};
            GetTextExtentExPointW(dc, m.full.c_str() + pos, (int)(len - pos), maxW, &fit, nullptr, &sz);
            size_t end = pos + std::max(1, fit);
            if (end < len) {
                size_t sp = m.full.rfind(L' ', end);
                if (sp != std::wstring::npos && sp > pos) end = sp + 1;
            }
            out.push_back({&m, pos, std::min(end, len)});
            pos = end;
        }
    }
    return out;
}

constexpr COLORREF kWhite = RGB(245, 245, 250);
constexpr COLORREF kPlayer = RGB(64, 214, 255);  // ciano (Vice City, igual ao launcher)
constexpr COLORREF kServer = RGB(255, 79, 163);  // rosa
constexpr COLORREF kOwn = RGB(170, 170, 180);


void render() {
    RECT gr{};
    if (A.cfg.test && !A.game) {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &gr, 0);
    } else {
        if (!A.game || !GetClientRect(A.game, &gr)) return;
        POINT p0{gr.left, gr.top}, p1{gr.right, gr.bottom};
        ClientToScreen(A.game, &p0);
        ClientToScreen(A.game, &p1);
        gr = {p0.x, p0.y, p1.x, p1.y};
    }
    int gw = gr.right - gr.left, gh = gr.bottom - gr.top;
    if (gw < 200 || gh < 150) return;
    A.fontPx = std::clamp(gh * 18 / 1080, 13, 34);
    ensureFont();

    const int pad = A.fontPx / 2, lineH = A.fontPx * 13 / 10;
    const int width = std::clamp(gw * 30 / 100, 380, 900);
    const int maxLines = 10;
    const int inputH = A.typing ? lineH + pad : 0;

    HDC screen = GetDC(nullptr);
    HDC measure = CreateCompatibleDC(screen);
    HGDIOBJ oldF = SelectObject(measure, A.font);
    auto lines = wrap(measure, width - 2 * pad);
    int total = (int)lines.size();
    A.scroll = std::clamp(A.scroll, 0, std::max(0, total - maxLines));
    int first = std::max(0, total - maxLines - A.scroll);
    int count = std::min(maxLines, total - first);
    int msgH = count > 0 ? count * lineH + 2 * pad : 0;
    int height = msgH + (A.typing ? inputH + (msgH ? pad / 2 : 0) : 0);
    if (height <= 0) {
        SelectObject(measure, oldF);
        DeleteDC(measure);
        ReleaseDC(nullptr, screen);
        ShowWindow(A.hwnd, SW_HIDE);
        return;
    }
    if (canvas.w != width || canvas.h != height) {
        canvas.make(screen, width, height);
        mask.make(screen, width, height);
    }
    canvas.clear();
    float op = A.shown;

    // fundo das mensagens
    if (msgH) fillRect(0, 0, width, msgH, 10, 6, 22, int(115 * op));

    // texto: uma passada por cor no mask
    HGDIOBJ oldM = SelectObject(mask.dc, A.font);
    SetBkMode(mask.dc, TRANSPARENT);
    SetTextColor(mask.dc, RGB(255, 255, 255));
    auto drawClass = [&](COLORREF col, auto pick) {
        mask.clear(0);
        bool any = false;
        for (int i = 0; i < count; i++) {
            const VisualLine& vl = lines[first + i];
            const Msg& m = *vl.msg;
            int y = pad + i * lineH + (lineH - A.fontPx) / 2 - A.fontPx / 8;
            size_t aEnd = std::min(vl.end, std::max(vl.start, m.authorLen));
            int x = pad;
            // parte do autor nesta linha
            if (aEnd > vl.start) {
                if (pick(m, true)) { TextOutW(mask.dc, x, y, m.full.c_str() + vl.start, int(aEnd - vl.start)); any = true; }
                x += textWidth(measure, m.full.c_str() + vl.start, aEnd - vl.start);
            }
            if (vl.end > aEnd && pick(m, false)) {
                TextOutW(mask.dc, x, y, m.full.c_str() + aEnd, int(vl.end - aEnd));
                any = true;
            }
        }
        GdiFlush();
        if (any) compositeMask(col, op);
    };
    drawClass(kPlayer, [](const Msg& m, bool author) { return author && m.line.kind == Kind::Player; });
    drawClass(kServer, [](const Msg& m, bool author) { return author && m.line.kind == Kind::Server; });
    drawClass(kOwn, [](const Msg& m, bool author) { return !author && m.line.kind == Kind::Own; });
    drawClass(kWhite, [](const Msg& m, bool author) { return !author && m.line.kind != Kind::Own; });

    // caixa de digitar
    if (A.typing) {
        int y0 = height - inputH;
        fillRect(0, y0, width, height, 18, 10, 36, int(200 * op));
        fillRect(0, y0, 3, height, 255, 79, 163, int(255 * op));
        mask.clear(0);
        std::wstring shownText = A.input;
        bool caretOn = ((nowMs() - A.caretMs) / 530) % 2 == 0;
        int maxW = width - 2 * pad - A.fontPx;
        while (!shownText.empty() && textWidth(measure, shownText.c_str(), shownText.size()) > maxW) shownText.erase(0, 1);
        int ty = y0 + (inputH - A.fontPx) / 2 - A.fontPx / 8;
        if (!shownText.empty()) TextOutW(mask.dc, pad + 4, ty, shownText.c_str(), (int)shownText.size());
        if (caretOn) {
            int cx = pad + 4 + textWidth(measure, shownText.c_str(), shownText.size());
            RECT c{cx + 1, y0 + inputH / 5, cx + 3, y0 + inputH * 4 / 5};
            FillRect(mask.dc, &c, (HBRUSH)GetStockObject(WHITE_BRUSH));
        }
        if (A.input.empty()) {
            SetTextColor(mask.dc, RGB(120, 120, 120));
            const wchar_t* hint = L"mensagem ou /comando   (Enter manda, Esc fecha)";
            TextOutW(mask.dc, pad + 10, ty, hint, (int)wcslen(hint));
            SetTextColor(mask.dc, RGB(255, 255, 255));
        }
        GdiFlush();
        compositeMask(kWhite, op);
    }
    SelectObject(mask.dc, oldM);
    SelectObject(measure, oldF);
    DeleteDC(measure);

    POINT dst{gr.left + gw * 2 / 100, gr.top + gh * 4 / 100};
    SIZE sz{width, height};
    POINT src{0, 0};
    BLENDFUNCTION bf{AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
    UpdateLayeredWindow(A.hwnd, screen, &dst, &sz, canvas.dc, &src, 0, &bf, ULW_ALPHA);
    ReleaseDC(nullptr, screen);
    if (!IsWindowVisible(A.hwnd)) ShowWindow(A.hwnd, SW_SHOWNOACTIVATE);
    SetWindowPos(A.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

// ---------- abrir / fechar a digitação

void setClickThrough(bool through) {
    LONG_PTR ex = GetWindowLongPtrW(A.hwnd, GWL_EXSTYLE);
    if (through) ex |= WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    else ex &= ~(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
    SetWindowLongPtrW(A.hwnd, GWL_EXSTYLE, ex);
}

void openInput() {
    A.typing = true;
    A.input.clear();
    A.recall.reset();
    A.caretMs = nowMs();
    A.shown = 1;
    setClickThrough(false);
    render();
    // O Windows só deixa trocar o primeiro plano a partir da thread que está nele.
    HWND fg = GetForegroundWindow();
    DWORD fgThread = GetWindowThreadProcessId(fg, nullptr), me = GetCurrentThreadId();
    if (fgThread && fgThread != me) AttachThreadInput(me, fgThread, TRUE);
    SetForegroundWindow(A.hwnd);
    SetFocus(A.hwnd);
    if (fgThread && fgThread != me) AttachThreadInput(me, fgThread, FALSE);
    if (GetForegroundWindow() != A.hwnd) {
        // segunda tentativa: um Alt solto destrava o SetForegroundWindow
        INPUT in[2]{};
        in[0].type = in[1].type = INPUT_KEYBOARD;
        in[0].ki.wVk = in[1].ki.wVk = VK_MENU;
        in[1].ki.dwFlags = KEYEVENTF_KEYUP;
        SendInput(2, in, sizeof(INPUT));
        SetForegroundWindow(A.hwnd);
        SetFocus(A.hwnd);
    }
    A.logf("chat aberto (primeiro plano: %s)", GetForegroundWindow() == A.hwnd ? "ok" : "o Windows não deixou");
}

void closeInput(bool send) {
    if (!A.typing) return;
    if (send) {
        std::string t = clean(toUtf8(A.input));
        if (!t.empty() && t != "/") {
            A.outbox.push(t);
            A.recall.add(t);
        }
    }
    A.typing = false;
    A.input.clear();
    A.scroll = 0;
    A.lastNewMs = nowMs(); // fica um pouco na tela depois de fechar
    setClickThrough(true);
    if (A.game && IsWindow(A.game)) SetForegroundWindow(A.game);
    render();
}

void insertText(const std::wstring& s) {
    for (wchar_t c : s) {
        if (c < 0x20 || c == 0x7F) continue;
        std::wstring next = A.input + c;
        if (toUtf8(next).size() > kMaxBytes) break;
        A.input = next;
    }
}

void paste() {
    if (!OpenClipboard(A.hwnd)) return;
    if (HANDLE h = GetClipboardData(CF_UNICODETEXT)) {
        if (auto* p = (const wchar_t*)GlobalLock(h)) {
            std::wstring s(p);
            GlobalUnlock(h);
            for (auto& c : s) if (c == L'\r' || c == L'\n' || c == L'\t') c = L' ';
            insertText(s);
        }
    }
    CloseClipboard();
}

// Tecla de abrir (só com o jogo em primeiro plano, sem Ctrl/Alt).
void keyPressed() {
    uint64_t now = nowMs();
    static uint64_t last = 0;
    if (now - last < 250) return; // WM_INPUT e o estado da tecla podem ver o mesmo toque
    if (A.typing || !A.gameFocused || (GetAsyncKeyState(VK_CONTROL) & 0x8000) || (GetAsyncKeyState(VK_MENU) & 0x8000)) return;
    last = now;
    openInput();
}

// ---------- laço (timer de 33 ms)

void tick() {
    uint64_t now = nowMs();
    HWND fg = GetForegroundWindow();
    if (fg != A.hwnd) {
        bool g = foregroundIsGame(fg);
        A.gameFocused = g;
        if (g) A.game = fg;
        if (A.typing && fg) closeInput(false); // clicou em outra janela
    }
    if (A.game && !IsWindow(A.game)) A.game = nullptr;

    // tecla de abrir: chega por WM_INPUT (entrada bruta do Windows, sem gancho); aqui só a reserva
    // por estado da tecla, para um toque que dure mais que um tick
    bool down = (GetAsyncKeyState(A.cfg.key) & 0x8000) != 0;
    if (down && !A.keyWasDown) keyPressed();
    A.keyWasDown = down;

    if (now >= A.nextChatCheckMs) {
        A.nextChatCheckMs = now + 250;
        loadChat(false);
    }
    std::string due = A.outbox.due(now);
    if (!due.empty()) writeCommand(due);

    if (now >= A.nextScanMs) {
        A.nextScanMs = now + 2000;
        if (A.pidIsGame.size() > 256) A.pidIsGame.clear();
        if (gameProcessAlive()) {
            if (!A.everSeen) A.logf("jogo aberto");
            A.everSeen = true;
            A.gameSeenMs = now;
        } else if (!A.cfg.test) {
            if (A.everSeen && now - A.gameSeenMs > 60000) { A.logf("jogo fechado, saindo"); PostQuitMessage(0); }
            if (!A.everSeen && now - A.startMs > 15 * 60000) { A.logf("o jogo não abriu em 15 min, saindo"); PostQuitMessage(0); }
        }
    }

    // visível: digitando, ou mensagem nova há menos de 10 s com o jogo em primeiro plano
    float target = 0;
    if (A.typing) target = 1;
    else if (A.gameFocused && !A.msgs.empty() && now - A.lastNewMs < 10000) target = 1;
    if (target > A.shown) A.shown = target;
    else if (target < A.shown) A.shown = std::max(0.f, A.shown - 0.033f); // some em ~1 s
    if (A.shown <= 0) {
        if (IsWindowVisible(A.hwnd)) ShowWindow(A.hwnd, SW_HIDE);
        return;
    }
    render();
}

LRESULT CALLBACK wndProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    switch (m) {
    case WM_TIMER:
        tick();
        return 0;
    case WM_INPUT: {
        RAWINPUT ri;
        UINT sz = sizeof(ri);
        if (GetRawInputData((HRAWINPUT)l, RID_INPUT, &ri, &sz, sizeof(RAWINPUTHEADER)) != (UINT)-1 && ri.header.dwType == RIM_TYPEKEYBOARD &&
            ri.data.keyboard.VKey == A.cfg.key && (ri.data.keyboard.Flags & RI_KEY_BREAK) == 0) {
            HWND fg = GetForegroundWindow();
            if (fg != A.hwnd) {
                A.gameFocused = foregroundIsGame(fg);
                if (A.gameFocused) A.game = fg;
            }
            keyPressed();
        }
        return DefWindowProcW(h, m, w, l);
    }
    case WM_MOUSEACTIVATE:
        return A.typing ? MA_ACTIVATE : MA_NOACTIVATE;
    case WM_KEYDOWN:
        if (!A.typing) break;
        if (w == VK_ESCAPE) closeInput(false);
        else if (w == VK_RETURN) closeInput(true);
        else if (w == VK_BACK) { if (!A.input.empty()) A.input.pop_back(); }
        else if (w == VK_UP) A.input = toWide(A.recall.up(toUtf8(A.input)));
        else if (w == VK_DOWN) A.input = toWide(A.recall.down());
        else if (w == VK_PRIOR) A.scroll += 5;
        else if (w == VK_NEXT) A.scroll = std::max(0, A.scroll - 5);
        else if (w == 'V' && (GetKeyState(VK_CONTROL) & 0x8000)) paste();
        A.caretMs = nowMs();
        render();
        return 0;
    case WM_CHAR:
        if (A.typing && w >= 0x20 && !(GetKeyState(VK_CONTROL) & 0x8000)) {
            insertText(std::wstring(1, (wchar_t)w));
            A.caretMs = nowMs();
            render();
        }
        return 0;
    case WM_MOUSEWHEEL:
        if (A.typing) {
            A.scroll = std::max(0, A.scroll + (GET_WHEEL_DELTA_WPARAM(w) > 0 ? 2 : -2));
            render();
        }
        return 0;
    case WM_KILLFOCUS:
        if (A.typing && (HWND)w != h) closeInput(false);
        return 0;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, m, w, l);
}

std::wstring exeDir() {
    wchar_t buf[MAX_PATH * 2];
    DWORD n = GetModuleFileNameW(nullptr, buf, MAX_PATH * 2);
    std::wstring p(buf, n);
    return p.substr(0, p.find_last_of(L"\\/"));
}

bool isDir(const std::wstring& p) {
    DWORD a = GetFileAttributesW(p.c_str());
    return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY);
}

} // namespace

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int) {
    int argc = 0;
    wchar_t** argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    for (int i = 1; i < argc; i++) {
        std::wstring a = argv[i];
        auto val = [&]() -> std::wstring { return i + 1 < argc ? argv[++i] : L""; };
        if (a == L"-mods") A.cfg.mods = val();
        else if (a == L"-vodka") A.cfg.vodka = val();
        else if (a == L"-gamepath") A.cfg.gamepath = val();
        else if (a == L"-tecla") { int k = parseKey(toUtf8(val())); if (k) A.cfg.key = k; }
        else if (a == L"-teste") A.cfg.test = true;
    }
    LocalFree(argv);
    // sem -mods: pasta jogo\mods ao lado (instalador) ou mods ao lado
    if (A.cfg.mods.empty()) {
        std::wstring d = exeDir();
        A.cfg.mods = isDir(d + L"\\jogo\\mods") ? d + L"\\jogo\\mods" : d + L"\\mods";
    }
    if (A.cfg.vodka.empty()) A.cfg.vodka = A.cfg.mods.substr(0, A.cfg.mods.find_last_of(L"\\/"));

    HANDLE single = CreateMutexW(nullptr, TRUE, L"Local\\6M-chat");
    if (GetLastError() == ERROR_ALREADY_EXISTS) return 0;

    A.log = _wfopen((A.cfg.mods + L"\\6M-chat.log").c_str(), L"w");
    A.logf("6M-chat: mods %s, vodka %s, jogo %s, tecla %d%s", toUtf8(A.cfg.mods).c_str(), toUtf8(A.cfg.vodka).c_str(),
           toUtf8(A.cfg.gamepath).c_str(), A.cfg.key, A.cfg.test ? ", modo teste" : "");
    if (!isDir(A.cfg.mods)) A.logf("a pasta mods não existe; o chat fica vazio até ela aparecer");

    // coordenadas em pixels reais, iguais às da janela do jogo
    using SetCtx = BOOL(WINAPI*)(HANDLE);
    if (auto f = (SetCtx)(void*)GetProcAddress(GetModuleHandleW(L"user32.dll"), "SetProcessDpiAwarenessContext"))
        f((HANDLE)-4); // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2

    WNDCLASSEXW wc{sizeof(wc)};
    wc.lpfnWndProc = wndProc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(nullptr, IDC_IBEAM);
    wc.lpszClassName = L"6M-chat";
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    RegisterClassExW(&wc);
    A.hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, wc.lpszClassName,
                             L"6M chat", WS_POPUP, 0, 0, 10, 10, nullptr, nullptr, inst, nullptr);
    if (!A.hwnd) return 1;
    RAWINPUTDEVICE rid{0x01, 0x06, RIDEV_INPUTSINK, A.hwnd}; // teclado, mesmo sem foco
    if (!RegisterRawInputDevices(&rid, 1, sizeof(rid))) A.logf("entrada bruta do teclado indisponível (%lu); usando o estado da tecla", GetLastError());
    loadChat(true);
    SetTimer(A.hwnd, 1, 33, nullptr);
    MSG msg;
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (A.log) fclose(A.log);
    if (single) CloseHandle(single);
    return 0;
}
