#include "platform.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shellapi.h>
#include <shobjidl.h>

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

} // namespace plat
