#include "platform.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shellapi.h>
#include <shobjidl.h>

#include <algorithm>
#include <cwchar>
#include <cwctype>
#include <vector>

namespace plat {

static HWND g_hwnd = nullptr;
struct R { float x0, y0, x1, y1; };
static std::vector<R> g_cur, g_next;

void setWindow(void* hwnd) { g_hwnd = (HWND)hwnd; }
void nonClientDrag(int ht) {
    if (!g_hwnd) return;
    ReleaseCapture();
    POINT pt;
    GetCursorPos(&pt);
    SendMessageW(g_hwnd, WM_NCLBUTTONDOWN, (WPARAM)ht, MAKELPARAM(pt.x, pt.y));
}
void wake() { if (g_hwnd) PostMessageW(g_hwnd, WM_APP, 0, 0); }

std::optional<std::filesystem::path> pickFolder(const std::wstring& title, const std::filesystem::path& initial) {
    IFileOpenDialog* dlg = nullptr;
    if (FAILED(CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dlg)))) return std::nullopt;
    std::optional<std::filesystem::path> out;
    DWORD opts = 0;
    dlg->GetOptions(&opts);
    dlg->SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
    dlg->SetTitle(title.c_str());
    if (!initial.empty()) {
        IShellItem* item = nullptr;
        if (SUCCEEDED(SHCreateItemFromParsingName(initial.c_str(), nullptr, IID_PPV_ARGS(&item)))) {
            dlg->SetFolder(item);
            item->Release();
        }
    }
    if (SUCCEEDED(dlg->Show(g_hwnd))) {
        IShellItem* item = nullptr;
        if (SUCCEEDED(dlg->GetResult(&item))) {
            PWSTR p = nullptr;
            if (SUCCEEDED(item->GetDisplayName(SIGDN_FILESYSPATH, &p))) out = std::filesystem::path(p);
            CoTaskMemFree(p);
            item->Release();
        }
    }
    dlg->Release();
    return out;
}

void openPath(const std::filesystem::path& p) { ShellExecuteW(g_hwnd, L"open", p.c_str(), nullptr, nullptr, SW_SHOWNORMAL); }
void minimize() { ShowWindow(g_hwnd, SW_MINIMIZE); }
void toggleMaximize() { ShowWindow(g_hwnd, IsZoomed(g_hwnd) ? SW_RESTORE : SW_MAXIMIZE); }
bool isMaximized() { return g_hwnd && IsZoomed(g_hwnd); }
void close() { PostMessageW(g_hwnd, WM_CLOSE, 0, 0); }
void setTopmost(bool on) {
    if (g_hwnd) SetWindowPos(g_hwnd, on ? HWND_TOPMOST : HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}
void restore() { if (g_hwnd) ShowWindow(g_hwnd, SW_RESTORE); }

void beginNoDrag() { g_cur.swap(g_next); g_next.clear(); }
void addNoDrag(float x0, float y0, float x1, float y1) { g_next.push_back({x0, y0, x1, y1}); }
bool isNoDrag(float x, float y) {
    for (auto& r : g_cur)
        if (x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1) return true;
    return false;
}

// ---------------------------------------------------------------- abertura sem cortes

namespace {

// Nome do executável do processo (só o arquivo, minúsculas). Vazio se não der para abrir.
std::wstring processExeName(DWORD pid) {
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!h) return L"";
    wchar_t buf[MAX_PATH];
    DWORD n = MAX_PATH;
    std::wstring out;
    if (QueryFullProcessImageNameW(h, 0, buf, &n)) {
        out.assign(buf, n);
        size_t s = out.find_last_of(L"\\/");
        if (s != std::wstring::npos) out.erase(0, s + 1);
        for (auto& c : out) c = (wchar_t)towlower(c);
    }
    CloseHandle(h);
    return out;
}

struct FindGame {
    HWND game = nullptr;
    DWORD pid = 0;
};

// A janela do jogo: de primeiro nível, visível, sem dono, de pelo menos 640x360, do vodka.exe.
// (O vodka-launcher.exe no modo --play não abre janela; o 6M-chat.exe antigo não é vodka.exe.)
BOOL CALLBACK eachWindow(HWND h, LPARAM lp) {
    auto* f = (FindGame*)lp;
    if (!IsWindowVisible(h) || GetWindow(h, GW_OWNER) || h == g_hwnd) return TRUE;
    RECT r;
    if (!GetWindowRect(h, &r) || r.right - r.left < 640 || r.bottom - r.top < 360) return TRUE;
    if (GetWindowLongW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW) return TRUE;
    DWORD pid = 0;
    GetWindowThreadProcessId(h, &pid);
    if (!pid || pid == GetCurrentProcessId()) return TRUE;
    if (processExeName(pid) != L"vodka.exe") return TRUE;
    f->game = h;
    f->pid = pid;
    return FALSE;
}

void pumpMessages() {
    MSG m;
    while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

LRESULT CALLBACK curtainProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
    if (msg == WM_NCHITTEST) return HTTRANSPARENT;
    return DefWindowProcW(h, msg, wp, lp);
}

// Cortina preta, por cima de tudo, que não pega foco nem clique. alpha 0 no começo.
HWND makeCurtain(const RECT& r) {
    static bool registered = false;
    HINSTANCE inst = GetModuleHandleW(nullptr);
    if (!registered) {
        WNDCLASSEXW wc{sizeof wc};
        wc.lpfnWndProc = curtainProc;
        wc.hInstance = inst;
        wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
        wc.hCursor = LoadCursorW(nullptr, (LPCWSTR)IDC_ARROW);
        wc.lpszClassName = L"MultiSixCurtain";
        RegisterClassExW(&wc);
        registered = true;
    }
    HWND c = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                             L"MultiSixCurtain", L"", WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, nullptr,
                             nullptr, inst, nullptr);
    if (!c) return nullptr;
    SetLayeredWindowAttributes(c, 0, 0, LWA_ALPHA);
    ShowWindow(c, SW_SHOWNOACTIVATE);
    return c;
}

void fade(HWND c, int from, int to, int ms) {
    if (!c) return;
    ULONGLONG t0 = GetTickCount64();
    for (;;) {
        double t = std::min(1.0, (double)(GetTickCount64() - t0) / ms);
        double e = t * t * (3 - 2 * t); // suave nas pontas
        SetLayeredWindowAttributes(c, 0, (BYTE)(from + (to - from) * e), LWA_ALPHA);
        pumpMessages();
        if (t >= 1.0) break;
        Sleep(10);
    }
}

// Lê o cabeçalho da camada do 6M no processo do jogo (tela.rs / 0002-6m-mod-overlay.patch).
struct Overlay {
    HANDLE map = nullptr;
    const volatile unsigned char* base = nullptr;
    bool open(DWORD pid) {
        if (base) return true;
        wchar_t name[64];
        swprintf(name, 64, L"Local\\6M-overlay-%lu", (unsigned long)pid);
        map = OpenFileMappingW(FILE_MAP_READ, FALSE, name);
        if (!map) return false;
        base = (const volatile unsigned char*)MapViewOfFile(map, FILE_MAP_READ, 0, 0, 64);
        if (!base) { CloseHandle(map); map = nullptr; return false; }
        if (*(const volatile unsigned*)base != 0x4F4D3653u) { close(); return false; }
        return true;
    }
    unsigned long long presents() const { return base ? *(const volatile unsigned long long*)(base + 40) : 0; }
    bool visible() const { return base && *(const volatile unsigned*)(base + 24) != 0; }
    void close() {
        if (base) UnmapViewOfFile((LPCVOID)base);
        if (map) CloseHandle(map);
        base = nullptr;
        map = nullptr;
    }
    ~Overlay() { close(); }
};

} // namespace

void hideNow() { if (g_hwnd) ShowWindow(g_hwnd, SW_HIDE); }

bool gameRunning() {
    FindGame f;
    EnumWindows(eachWindow, (LPARAM)&f);
    return f.game != nullptr;
}

Handoff gameHandoff(const std::atomic<bool>* cancel, void (*onStage)(int)) {
    // 1) espera a janela do jogo (até 3 min: primeira abertura pode compilar shaders antes)
    FindGame f;
    ULONGLONG t0 = GetTickCount64();
    while (!f.game) {
        if (cancel && cancel->load()) return Handoff::Cancelled;
        if (GetTickCount64() - t0 > 180000) return Handoff::NoWindow;
        Sleep(100);
        EnumWindows(eachWindow, (LPARAM)&f);
    }
    if (onStage) onStage(4);
    AllowSetForegroundWindow(f.pid); // o jogo pode pegar o foco sozinho

    // 2) cortina no monitor do jogo; o launcher fica por cima dela
    MONITORINFO mi{sizeof mi};
    GetMonitorInfoW(MonitorFromWindow(f.game, MONITOR_DEFAULTTOPRIMARY), &mi);
    HWND curtain = makeCurtain(mi.rcMonitor);
    if (g_hwnd) SetWindowPos(g_hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    fade(curtain, 0, 255, 220);

    // 3) espera o cliente do 6M: imagem nossa publicada (a tela de carregamento cobre o jogo desde o 1º quadro,
    //    win.rs) e pelo menos 2 quadros do VODKA com ela. Sem camada nenhuma em 120 s: o cliente não subiu.
    HANDLE proc = OpenProcess(SYNCHRONIZE, FALSE, f.pid);
    Overlay ov;
    ULONGLONG seenWindow = GetTickCount64(), firstPresent = 0, lastZ = 0;
    unsigned long long presentsAtVisible = 0;
    bool visibleSeen = false;
    Handoff res = Handoff::Ready;
    for (;;) {
        pumpMessages();
        ULONGLONG now = GetTickCount64();
        if (cancel && cancel->load()) { res = Handoff::Cancelled; break; }
        if (proc && WaitForSingleObject(proc, 0) == WAIT_OBJECT_0) { res = Handoff::GameClosed; break; }
        bool mapped = ov.open(f.pid);
        unsigned long long pr = mapped ? ov.presents() : 0;
        if (pr > 0 && !firstPresent) firstPresent = now;
        if (mapped && ov.visible() && !visibleSeen) { visibleSeen = true; presentsAtVisible = pr; }
        if (visibleSeen && pr >= presentsAtVisible + 2) break;            // nossa tela já está nos quadros do jogo
        if (firstPresent && !visibleSeen && now - firstPresent > 15000) break; // cliente de pé, sem tela para cobrir
        if (!firstPresent && now - seenWindow > 120000) { res = Handoff::NoClient; break; }
        // O VODKA põe a janela do jogo em HWND_TOPMOST quando ela ganha o foco (host.rs): a cortina e o
        // launcher voltam para cima dela enquanto esperamos (sem ativar nada).
        if (now - lastZ >= 200) {
            lastZ = now;
            if (curtain) SetWindowPos(curtain, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            if (g_hwnd) SetWindowPos(g_hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
        Sleep(16);
    }
    if (proc) CloseHandle(proc);
    if (res == Handoff::Ready && onStage) onStage(5);

    // 4) troca: launcher some por trás da cortina, jogo recebe o foco, cortina se dissolve
    if (g_hwnd) {
        SetWindowPos(g_hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        if (res == Handoff::Ready) ShowWindowAsync(g_hwnd, SW_HIDE);
    }
    if (res == Handoff::Ready && IsWindow(f.game)) {
        if (IsIconic(f.game)) ShowWindow(f.game, SW_RESTORE);
        SetForegroundWindow(f.game);
    }
    Sleep(60);
    pumpMessages();
    fade(curtain, 255, 0, res == Handoff::Ready ? 380 : 150);
    if (curtain) DestroyWindow(curtain);
    pumpMessages();
    return res;
}

} // namespace plat
