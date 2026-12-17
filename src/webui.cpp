#include "webui.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shlobj.h>

#include <atomic>
#include <string>

#include "WebView2.h"

namespace {

std::wstring W(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}
std::string U8(const wchar_t* w) {
    if (!w || !*w) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, nullptr, 0, nullptr, nullptr);
    std::string s(n > 0 ? n - 1 : 0, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w, -1, s.data(), n, nullptr, nullptr);
    return s;
}

template <class I, class... A>
struct Callback : I {
    std::function<HRESULT(A...)> fn;
    std::atomic<ULONG> rc{1};
    explicit Callback(std::function<HRESULT(A...)> f) : fn(std::move(f)) {}
    virtual ~Callback() = default;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** out) override {
        if (riid == IID_IUnknown) { *out = static_cast<IUnknown*>(this); AddRef(); return S_OK; }
        *out = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++rc; }
    ULONG STDMETHODCALLTYPE Release() override { ULONG r = --rc; if (!r) delete this; return r; }
    HRESULT STDMETHODCALLTYPE Invoke(A... a) override { return fn ? fn(a...) : S_OK; }
};
template <class I, class... A, class F>
I* make(F&& f) { return new Callback<I, A...>(std::function<HRESULT(A...)>(std::forward<F>(f))); }

HWND g_hwnd = nullptr;
HMODULE g_loader = nullptr;
ICoreWebView2Environment* g_env = nullptr;
ICoreWebView2Controller* g_ctl = nullptr;
ICoreWebView2* g_web = nullptr;
bool g_ready = false, g_failed = false, g_visible = true;
std::function<void(const std::string&)> g_onMsg;

std::wstring exeDir() {
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    std::wstring d = exe;
    return d.substr(0, d.find_last_of(L"\\/") + 1);
}

void fail() {
    g_failed = true;
    if (g_ctl) { g_ctl->Close(); g_ctl->Release(); g_ctl = nullptr; }
    PostMessageW(g_hwnd, WM_APP, 0, 0);
}

void created(ICoreWebView2Controller* c) {
    g_ctl = c;
    c->AddRef();
    c->get_CoreWebView2(&g_web);
    if (!g_web) { fail(); return; }
    ICoreWebView2Controller2* c2 = nullptr;
    if (SUCCEEDED(c->QueryInterface(IID_ICoreWebView2Controller2, (void**)&c2))) {
        COREWEBVIEW2_COLOR black{255, 0, 0, 0};
        c2->put_DefaultBackgroundColor(black);
        c2->Release();
    }
    ICoreWebView2Settings* st = nullptr;
    if (SUCCEEDED(g_web->get_Settings(&st)) && st) {
#ifdef NDEBUG
        st->put_AreDevToolsEnabled(FALSE);
        st->put_AreDefaultContextMenusEnabled(FALSE);
#endif
        st->put_IsZoomControlEnabled(FALSE);
        st->put_IsStatusBarEnabled(FALSE);
        ICoreWebView2Settings3* s3 = nullptr;
        if (SUCCEEDED(st->QueryInterface(IID_ICoreWebView2Settings3, (void**)&s3))) {
#ifdef NDEBUG
            s3->put_AreBrowserAcceleratorKeysEnabled(FALSE);
#endif
            s3->Release();
        }
        st->Release();
    }
    ICoreWebView2_3* w3 = nullptr;
    if (SUCCEEDED(g_web->QueryInterface(IID_ICoreWebView2_3, (void**)&w3))) {
        w3->SetVirtualHostNameToFolderMapping(L"launcher.multisix", (exeDir() + L"ui").c_str(), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW);
        w3->Release();
    } else { fail(); return; }
    EventRegistrationToken tok;
    g_web->add_WebMessageReceived(make<ICoreWebView2WebMessageReceivedEventHandler, ICoreWebView2*, ICoreWebView2WebMessageReceivedEventArgs*>(
                                      [](ICoreWebView2*, ICoreWebView2WebMessageReceivedEventArgs* a) -> HRESULT {
                                          LPWSTR s = nullptr;
                                          if (SUCCEEDED(a->get_WebMessageAsJson(&s)) && s) {
                                              std::string m = U8(s);
                                              CoTaskMemFree(s);
                                              if (m.find("\"cmd\":\"hello\"") != std::string::npos) g_ready = true;
                                              if (g_onMsg) g_onMsg(m);
                                              PostMessageW(g_hwnd, WM_APP, 0, 0);
                                          }
                                          return S_OK;
                                      }),
                                  &tok);
    g_web->add_NavigationCompleted(make<ICoreWebView2NavigationCompletedEventHandler, ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs*>(
                                       [](ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs* a) -> HRESULT {
                                           BOOL ok = FALSE;
                                           a->get_IsSuccess(&ok);
                                           if (!ok) fail(); // ui\ ausente ou quebrada: volta para o ImGui
                                           return S_OK;
                                       }),
                                   &tok);
    webui::resize();
    c->put_IsVisible(g_visible);
    g_web->Navigate(L"https://launcher.multisix/index.html");
}

} // namespace

namespace webui {

bool start(void* hwnd, std::function<void(const std::string&)> onMessage) {
    g_hwnd = (HWND)hwnd;
    g_onMsg = std::move(onMessage);
    if (GetFileAttributesW((exeDir() + L"ui\\index.html").c_str()) == INVALID_FILE_ATTRIBUTES) { g_failed = true; return false; }
    g_loader = LoadLibraryW((exeDir() + L"WebView2Loader.dll").c_str());
    if (!g_loader) { g_failed = true; return false; }
    using CreateFn = HRESULT(STDAPICALLTYPE*)(PCWSTR, PCWSTR, ICoreWebView2EnvironmentOptions*, ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler*);
    auto create = (CreateFn)(void*)GetProcAddress(g_loader, "CreateCoreWebView2EnvironmentWithOptions");
    if (!create) { g_failed = true; return false; }
    wchar_t* la = nullptr;
    std::wstring data;
    if (SUCCEEDED(SHGetKnownFolderPath(FOLDERID_LocalAppData, 0, nullptr, &la)) && la) {
        data = std::wstring(la) + L"\\LeonidaVIOnline\\webview-launcher";
        CoTaskMemFree(la);
    }
    HRESULT hr = create(nullptr, data.empty() ? nullptr : data.c_str(), nullptr,
                        make<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, HRESULT, ICoreWebView2Environment*>(
                            [](HRESULT r, ICoreWebView2Environment* e) -> HRESULT {
                                if (FAILED(r) || !e) { fail(); return S_OK; }
                                g_env = e;
                                e->AddRef();
                                HRESULT h = e->CreateCoreWebView2Controller(
                                    g_hwnd, make<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler, HRESULT, ICoreWebView2Controller*>(
                                                [](HRESULT r2, ICoreWebView2Controller* c) -> HRESULT {
                                                    if (FAILED(r2) || !c) fail();
                                                    else created(c);
                                                    return S_OK;
                                                }));
                                if (FAILED(h)) fail();
                                return S_OK;
                            }));
    if (FAILED(hr)) { g_failed = true; return false; }
    return true;
}

bool ready() { return g_ready && !g_failed; }
bool failed() { return g_failed; }
bool visible() { return g_visible && ready(); }

void show(bool on) {
    if (g_visible == on) return;
    g_visible = on;
    if (g_ctl) {
        g_ctl->put_IsVisible(on);
        if (on) g_ctl->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        else SetFocus(g_hwnd);
    }
}

void focus() { if (g_ctl && g_visible) g_ctl->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); }

void resize() {
    if (!g_ctl) return;
    RECT rc;
    GetClientRect(g_hwnd, &rc);
    g_ctl->put_Bounds(rc);
}

void post(const std::string& json) {
    if (g_web && g_ready) g_web->PostWebMessageAsJson(W(json).c_str());
}

void stop() {
    if (g_ctl) { g_ctl->Close(); g_ctl->Release(); g_ctl = nullptr; }
    if (g_web) { g_web->Release(); g_web = nullptr; }
    if (g_env) { g_env->Release(); g_env = nullptr; }
}

} // namespace webui
