#include "nui_win.h"
#include "nui_gpu.h"

#include <dcomp.h>
#include <windowsx.h>

#include "WebView2.h"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <cctype>
#include <atomic>
#include <deque>
#include <vector>

using json = nlohmann::json;

// ------------------------------------------------------------------ utilidades

static std::wstring W(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}

static std::string U8(const wchar_t* w) {
    if (!w || !*w) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, nullptr, 0, nullptr, nullptr);
    std::string s(n > 0 ? n - 1 : 0, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w, -1, s.data(), n, nullptr, nullptr);
    return s;
}

template <class T>
struct Com { // ponteiro COM mínimo
    T* p = nullptr;
    Com() = default;
    ~Com() { reset(); }
    Com(const Com&) = delete;
    Com& operator=(const Com&) = delete;
    void reset(T* n = nullptr) {
        if (n) n->AddRef();
        if (p) p->Release();
        p = n;
    }
    T** put() {
        reset();
        return &p;
    }
    T* operator->() const { return p; }
    explicit operator bool() const { return p != nullptr; }
};

// handler COM a partir de uma lambda: Callback<ICoreWebView2XxxHandler, Args...>
template <class I, class... A>
struct Callback : I {
    std::function<HRESULT(A...)> fn;
    std::atomic<ULONG> rc{1};
    explicit Callback(std::function<HRESULT(A...)> f) : fn(std::move(f)) {}
    virtual ~Callback() = default;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** out) override {
        if (riid == IID_IUnknown) {
            *out = static_cast<IUnknown*>(this);
            AddRef();
            return S_OK;
        }
        *out = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++rc; }
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG r = --rc;
        if (!r) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE Invoke(A... a) override { return fn ? fn(a...) : S_OK; }
};
template <class I, class... A, class F>
static I* make(F&& f) {
    return new Callback<I, A...>(std::function<HRESULT(A...)>(std::forward<F>(f)));
}

// Liga a página ao Lua: GetParentResourceName(), window 'message' e fetch/XHR para https://<recurso>/...
static std::string bridgeScript(const std::string& resource) {
    std::string js = R"JS(
(() => {
  const RES = %RES%;
  window.GetParentResourceName = () => RES;
  const wv = window.chrome && window.chrome.webview;
  if (!wv) return;
  const pending = new Map();
  let nextId = 1;
  wv.addEventListener('message', (e) => {
    const m = e.data;
    if (!m || typeof m !== 'object') return;
    if (m.__lv === 'reply') {
      const done = pending.get(m.id);
      if (done) { pending.delete(m.id); done(m); }
    } else if (m.__lv === 'msg') {
      window.dispatchEvent(new MessageEvent('message', { data: m.data }));
    }
  });
  const target = (url) => {
    const r = /^https?:\/\/([^\/?#]+)\/([^?#]*)/i.exec(String(url || ''));
    return r && r[1].toLowerCase() === RES.toLowerCase() ? decodeURIComponent(r[2]) : null;
  };
  const call = (name, body) => new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    wv.postMessage({ __lv: 'cb', id, name, body: body == null ? '' : String(body) });
  });
  const realFetch = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const url = typeof input === 'string' ? input : (input && input.url);
    const name = target(url);
    if (name === null) return realFetch(input, init);
    return call(name, init && init.body).then((m) => new Response(m.data, {
      status: m.ok ? 200 : 404, headers: { 'Content-Type': 'application/json' } }));
  };
  // $.post do jQuery e outros que usam XMLHttpRequest
  const RealXHR = window.XMLHttpRequest;
  window.XMLHttpRequest = function () {
    const real = new RealXHR();
    let name = null;
    const self = this;
    const fire = (ev) => { const f = self['on' + ev]; if (typeof f === 'function') f.call(self, new Event(ev)); (self.__l[ev] || []).forEach((g) => g.call(self, new Event(ev))); };
    this.__l = {};
    this.readyState = 0; this.status = 0; this.responseText = ''; this.response = '';
    this.open = (m, url, ...rest) => { name = target(url); if (name === null) { real.open(m, url, ...rest); } this.readyState = 1; };
    this.setRequestHeader = (...a) => { if (name === null) real.setRequestHeader(...a); };
    this.getResponseHeader = (h) => name === null ? real.getResponseHeader(h) : (/content-type/i.test(h) ? 'application/json' : null);
    this.getAllResponseHeaders = () => name === null ? real.getAllResponseHeaders() : 'content-type: application/json\r\n';
    this.addEventListener = (ev, f) => { (this.__l[ev] = this.__l[ev] || []).push(f); if (name === null) real.addEventListener(ev, f); };
    this.abort = () => { if (name === null) real.abort(); };
    this.send = (body) => {
      if (name === null) {
        real.onreadystatechange = () => { self.readyState = real.readyState; self.status = real.status; self.responseText = real.responseText; self.response = real.response; fire('readystatechange'); if (real.readyState === 4) fire('load'); };
        return real.send(body);
      }
      call(name, body).then((m) => { self.readyState = 4; self.status = m.ok ? 200 : 404; self.responseText = self.response = m.data; fire('readystatechange'); fire('load'); fire('loadend'); });
    };
  };
  // v116c: avisa quando a página está animando (multisix-nui.exe mede se a captura pela placa acompanha)
  let animN = -1, animAt = 0;
  setInterval(() => {
    let n = 0;
    try { n = document.getAnimations().filter((a) => a.playState === 'running').length; } catch (_) {}
    const t = Date.now();
    if (n !== animN || (n > 0 && t - animAt > 1000)) { animN = n; animAt = t; wv.postMessage({ __lv: 'anim', n }); }
  }, 250);
})();
)JS";
    js.replace(js.find("%RES%"), 5, json(resource).dump());
    return js;
}

static std::string hostFor(const std::string& resource) {
    std::string h = "nui-";
    for (unsigned char c : resource) h += isalnum(c) ? (char)tolower(c) : '-';
    return h + ".leonida";
}

// ------------------------------------------------------------------ implementação

struct Frame {
    std::string resource, folder, page;
    Com<ICoreWebView2CompositionController> comp;
    Com<ICoreWebView2Controller> ctl;
    Com<ICoreWebView2> web;
    Com<IDCompositionVisual> visual;
    IInspectable* wvisual = nullptr; // modo GPU: visual do Windows.UI.Composition (nui_gpu.h)
    bool loaded = false, dead = false;
    int anim = 0; // animações rodando na página (aviso do bridgeScript, v116c)
    std::deque<std::string> queue; // SendNUIMessage antes da página terminar de carregar
    int order = 0;
};

struct NuiManager::Impl {
    HWND hwnd = nullptr;
    HMODULE loader = nullptr;
    Com<ICoreWebView2Environment> env;
    Com<IDCompositionDevice> dcomp;
    Com<IDCompositionTarget> target;
    Com<IDCompositionVisual> root;
    std::map<std::string, std::shared_ptr<Frame>> frames;
    std::vector<std::tuple<std::string, std::string, std::string>> waiting; // create() antes do ambiente ficar pronto
    std::map<std::string, std::deque<std::string>> early;                    // SendNUIMessage antes disso
    int nextOrder = 0;
    bool tracking = false;
    std::unique_ptr<nuigpu::Capture> gpu; // multisix-nui.exe: páginas capturadas pela placa
    bool gpuPages = false;                // as páginas vão para visuais do Windows.UI.Composition
    NuiManager* self = nullptr;

    RECT client() const {
        RECT r{};
        GetClientRect(hwnd, &r);
        return r;
    }
    void commit() {
        if (dcomp) dcomp->Commit();
    }
    void post(Frame& f, const json& j) {
        if (!f.web) return;
        std::wstring s = W(j.dump());
        f.web->PostWebMessageAsJson(s.c_str());
    }
    void makeFrame(const std::string& res, const std::string& folder, const std::string& page);
};

NuiManager::NuiManager() : d_(std::make_unique<Impl>()) { d_->self = this; }

NuiManager::~NuiManager() {
    destroyAll();
    d_->root.reset();
    d_->target.reset();
    d_->dcomp.reset();
    d_->env.reset();
}

bool NuiManager::ready() const { return (bool)d_->env; }

size_t NuiManager::frames() const { return d_->frames.size(); }

int NuiManager::animating() const {
    int n = 0;
    for (auto& [k, f] : d_->frames) n += f->loaded ? f->anim : 0;
    return n;
}

bool NuiManager::loaded(const std::string& resource) const {
    auto it = d_->frames.find(resource);
    return it != d_->frames.end() && it->second->loaded;
}

bool NuiManager::init(HWND hwnd, const std::wstring& userDataDir) {
    d_->hwnd = hwnd;
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    std::wstring dir = exe;
    dir = dir.substr(0, dir.find_last_of(L"\\/") + 1);
    d_->loader = LoadLibraryW((dir + L"WebView2Loader.dll").c_str());
    if (!d_->loader) {
        status_ = "NUI desligada: WebView2Loader.dll não está ao lado do LeonidaClient.exe";
        return false;
    }
    using CreateFn = HRESULT(STDAPICALLTYPE*)(PCWSTR, PCWSTR, ICoreWebView2EnvironmentOptions*, ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler*);
    auto create = (CreateFn)(void*)GetProcAddress(d_->loader, "CreateCoreWebView2EnvironmentWithOptions");
    if (!create) {
        status_ = "NUI desligada: WebView2Loader.dll inválido";
        return false;
    }
    if (FAILED(DCompositionCreateDevice(nullptr, __uuidof(IDCompositionDevice), (void**)d_->dcomp.put())) ||
        FAILED(d_->dcomp->CreateTargetForHwnd(hwnd, TRUE, d_->target.put())) || FAILED(d_->dcomp->CreateVisual(d_->root.put())) ||
        FAILED(d_->target->SetRoot(d_->root.p))) {
        status_ = "NUI desligada: DirectComposition indisponível";
        return false;
    }
    d_->commit();
    status_ = "NUI: iniciando o WebView2…";
    Impl* d = d_.get();
    HRESULT hr = create(nullptr, userDataDir.c_str(), nullptr,
                        make<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, HRESULT, ICoreWebView2Environment*>(
                            [this, d](HRESULT r, ICoreWebView2Environment* e) -> HRESULT {
                                if (FAILED(r) || !e) {
                                    status_ = "NUI desligada: instale o Microsoft Edge WebView2 Runtime (go.microsoft.com/fwlink/p/?LinkId=2124703)";
                                    if (log) log(status_);
                                    return S_OK;
                                }
                                d->env.reset(e);
                                status_ = "NUI pronta (WebView2)";
                                auto w = std::move(d->waiting);
                                d->waiting.clear();
                                for (auto& [res, folder, page] : w) d->makeFrame(res, folder, page);
                                return S_OK;
                            }));
    if (FAILED(hr)) {
        status_ = "NUI desligada: WebView2 Runtime não encontrado (instale o Microsoft Edge WebView2 Runtime)";
        return false;
    }
    return true;
}

void NuiManager::Impl::makeFrame(const std::string& res, const std::string& folder, const std::string& page) {
    Com<ICoreWebView2Environment3> env3;
    if (FAILED(env->QueryInterface(IID_ICoreWebView2Environment3, (void**)env3.put()))) {
        if (self->log) self->log("NUI: WebView2 Runtime antigo demais (atualize o Edge WebView2)");
        return;
    }
    auto f = std::make_shared<Frame>();
    f->resource = res;
    f->folder = folder;
    f->page = page;
    f->order = nextOrder++;
    if (auto e = early.find(res); e != early.end()) {
        f->queue = std::move(e->second);
        early.erase(e);
    }
    frames[res] = f;
    std::weak_ptr<Frame> wf = f;
    Impl* d = this;
    env3->CreateCoreWebView2CompositionController(
        hwnd, make<ICoreWebView2CreateCoreWebView2CompositionControllerCompletedHandler, HRESULT, ICoreWebView2CompositionController*>(
                  [d, wf](HRESULT r, ICoreWebView2CompositionController* cc) -> HRESULT {
                      auto f = wf.lock();
                      if (!f || f->dead) return S_OK; // o recurso parou enquanto criava
                      if (FAILED(r) || !cc) {
                          if (d->self->log) d->self->log("NUI: não consegui abrir a página de " + f->resource);
                          return S_OK;
                      }
                      f->comp.reset(cc);
                      cc->QueryInterface(IID_ICoreWebView2Controller, (void**)f->ctl.put());
                      if (!f->ctl) return S_OK;
                      RECT rc = d->client();
                      if (d->gpuPages) {
                          // ordem: recursos iniciados depois ficam por cima (a placa junta)
                          f->wvisual = d->gpu->addPage(rc.right - rc.left, rc.bottom - rc.top);
                          if (!f->wvisual || FAILED(cc->put_RootVisualTarget(f->wvisual))) {
                              if (d->self->log) d->self->log("NUI: visual da placa falhou para " + f->resource);
                          }
                      } else {
                          d->dcomp->CreateVisual(f->visual.put());
                          // ordem: recursos iniciados depois ficam por cima
                          d->root->AddVisual(f->visual.p, TRUE, nullptr);
                          cc->put_RootVisualTarget(f->visual.p);
                      }
                      f->ctl->put_Bounds(rc);
                      Com<ICoreWebView2Controller2> c2;
                      if (SUCCEEDED(f->ctl->QueryInterface(IID_ICoreWebView2Controller2, (void**)c2.put())))
                          c2->put_DefaultBackgroundColor(COREWEBVIEW2_COLOR{0, 0, 0, 0}); // transparente
                      Com<ICoreWebView2Controller3> c3;
                      if (SUCCEEDED(f->ctl->QueryInterface(IID_ICoreWebView2Controller3, (void**)c3.put()))) {
                          c3->put_ShouldDetectMonitorScaleChanges(FALSE);
                          c3->put_RasterizationScale(GetDpiForWindow(d->hwnd) / 96.0);
                      }
                      f->ctl->put_IsVisible(TRUE);
                      f->ctl->get_CoreWebView2(f->web.put());
                      if (!f->web) return S_OK;
                      Com<ICoreWebView2Settings> st;
                      if (SUCCEEDED(f->web->get_Settings(st.put()))) {
                          st->put_IsStatusBarEnabled(FALSE);
                          st->put_IsZoomControlEnabled(FALSE);
                          st->put_AreDevToolsEnabled(TRUE); // F12 com a página em foco: inspecionar, como o nui_devtools
                      }
                      std::wstring host = W(hostFor(f->resource));
                      Com<ICoreWebView2_3> w3;
                      if (SUCCEEDED(f->web->QueryInterface(IID_ICoreWebView2_3, (void**)w3.put())))
                          w3->SetVirtualHostNameToFolderMapping(host.c_str(), W(f->folder).c_str(), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW);
                      f->web->AddScriptToExecuteOnDocumentCreated(W(bridgeScript(f->resource)).c_str(), nullptr);
                      EventRegistrationToken tok;
                      f->web->add_WebMessageReceived(
                          make<ICoreWebView2WebMessageReceivedEventHandler, ICoreWebView2*, ICoreWebView2WebMessageReceivedEventArgs*>(
                              [d, wf](ICoreWebView2*, ICoreWebView2WebMessageReceivedEventArgs* a) -> HRESULT {
                                  auto f = wf.lock();
                                  if (!f) return S_OK;
                                  LPWSTR raw = nullptr;
                                  if (FAILED(a->get_WebMessageAsJson(&raw))) return S_OK;
                                  json m = json::parse(U8(raw), nullptr, false);
                                  CoTaskMemFree(raw);
                                  if (m.is_object() && m.value("__lv", "") == "anim") {
                                      f->anim = m.value("n", 0);
                                      return S_OK;
                                  }
                                  if (!m.is_object() || m.value("__lv", "") != "cb") return S_OK;
                                  int id = m.value("id", 0);
                                  std::string name = m.value("name", ""), body = m.value("body", "");
                                  auto reply = [d, wf, id](bool ok, const std::string& data) {
                                      if (auto f2 = wf.lock()) d->post(*f2, json{{"__lv", "reply"}, {"id", id}, {"ok", ok}, {"data", data}});
                                  };
                                  if (d->self->onCallback) d->self->onCallback(f->resource, name, body, reply);
                                  else reply(false, "null");
                                  return S_OK;
                              }),
                          &tok);
                      f->web->add_NavigationCompleted(
                          make<ICoreWebView2NavigationCompletedEventHandler, ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs*>(
                              [d, wf](ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs* a) -> HRESULT {
                                  auto f = wf.lock();
                                  if (!f) return S_OK;
                                  BOOL ok = FALSE;
                                  a->get_IsSuccess(&ok);
                                  if (!ok && d->self->log) d->self->log("NUI: a página " + f->page + " de " + f->resource + " não carregou");
                                  f->loaded = true;
                                  while (!f->queue.empty()) {
                                      d->post(*f, json{{"__lv", "msg"}, {"data", json::parse(f->queue.front(), nullptr, false)}});
                                      f->queue.pop_front();
                                  }
                                  return S_OK;
                              }),
                          &tok);
                      f->ctl->add_AcceleratorKeyPressed(
                          make<ICoreWebView2AcceleratorKeyPressedEventHandler, ICoreWebView2Controller*, ICoreWebView2AcceleratorKeyPressedEventArgs*>(
                              [d](ICoreWebView2Controller*, ICoreWebView2AcceleratorKeyPressedEventArgs* a) -> HRESULT {
                                  COREWEBVIEW2_KEY_EVENT_KIND k;
                                  UINT vk = 0;
                                  a->get_KeyEventKind(&k);
                                  a->get_VirtualKey(&vk);
                                  if (vk == VK_F8 && (k == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || k == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)) {
                                      a->put_Handled(TRUE); // F8 sempre volta para o jogo/console
                                      if (d->self->onForceUnfocus) d->self->onForceUnfocus();
                                  }
                                  return S_OK;
                              }),
                          &tok);
                      cc->add_CursorChanged(make<ICoreWebView2CursorChangedEventHandler, ICoreWebView2CompositionController*, IUnknown*>(
                                                [d](ICoreWebView2CompositionController*, IUnknown*) -> HRESULT {
                                                    POINT p;
                                                    GetCursorPos(&p);
                                                    SetCursorPos(p.x, p.y); // força um WM_SETCURSOR
                                                    return S_OK;
                                                }),
                                            &tok);
                      std::wstring url = L"https://" + host + L"/" + W(f->page);
                      f->web->Navigate(url.c_str());
                      d->commit();
                      return S_OK;
                  }));
}

void NuiManager::create(const std::string& resource, const std::string& folder, const std::string& page) {
    destroy(resource);
    if (!d_->env) {
        if (d_->dcomp) d_->waiting.push_back({resource, folder, page}); // o ambiente ainda está sendo criado
        return;
    }
    d_->makeFrame(resource, folder, page);
}

void NuiManager::destroy(const std::string& resource) {
    d_->waiting.erase(std::remove_if(d_->waiting.begin(), d_->waiting.end(), [&](auto& t) { return std::get<0>(t) == resource; }), d_->waiting.end());
    d_->early.erase(resource);
    auto it = d_->frames.find(resource);
    if (it == d_->frames.end()) return;
    auto f = it->second;
    f->dead = true;
    if (f->ctl) f->ctl->Close();
    if (f->visual && d_->root) d_->root->RemoveVisual(f->visual.p);
    if (f->wvisual) {
        if (d_->gpu) d_->gpu->removePage(f->wvisual);
        f->wvisual->Release();
        f->wvisual = nullptr;
    }
    d_->frames.erase(it);
    d_->commit();
    if (focusRes_ == resource) focus(resource, false, false);
}

void NuiManager::destroyAll() {
    std::vector<std::string> names;
    for (auto& [n, f] : d_->frames) names.push_back(n);
    for (auto& n : names) destroy(n);
    d_->waiting.clear();
}

void NuiManager::send(const std::string& resource, const std::string& msg) {
    auto it = d_->frames.find(resource);
    if (it == d_->frames.end()) {
        for (auto& t : d_->waiting)
            if (std::get<0>(t) == resource && d_->early[resource].size() < 256) d_->early[resource].push_back(msg); // ainda criando
        return;
    }
    Frame& f = *it->second;
    if (!f.loaded) {
        if (f.queue.size() < 256) f.queue.push_back(msg);
        return;
    }
    d_->post(f, json{{"__lv", "msg"}, {"data", json::parse(msg, nullptr, false)}});
}

void NuiManager::focus(const std::string& resource, bool focus, bool cursor) {
    auto it = d_->frames.find(resource);
    if (focus && (it == d_->frames.end() || !it->second->comp)) focus = false; // sem página (NUI desligada): não prende o mouse
    focused_ = focus;
    cursor_ = cursor;
    focusRes_ = focus ? resource : "";
    if (focus && it != d_->frames.end() && it->second->ctl) {
        it->second->ctl->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); // teclado vai para a página
    } else {
        SetFocus(d_->hwnd);
    }
    POINT p;
    GetCursorPos(&p);
    SetCursorPos(p.x, p.y);
}

void NuiManager::resize() {
    RECT rc = d_->client();
    for (auto& [n, f] : d_->frames) {
        if (f->ctl) f->ctl->put_Bounds(rc);
        if (f->wvisual && d_->gpu) d_->gpu->resizePage(f->wvisual, rc.right - rc.left, rc.bottom - rc.top);
    }
    if (d_->gpu && d_->gpu->ready() && !d_->gpu->start(rc.right - rc.left, rc.bottom - rc.top) && log) log("NUI: captura pela placa parou: " + d_->gpu->error);
    d_->commit();
}

bool NuiManager::gpuStart() {
    if (!d_->frames.empty()) return false; // só antes da primeira página
    d_->gpu = std::make_unique<nuigpu::Capture>();
    RECT rc = d_->client();
    if (!d_->gpu->init() || !d_->gpu->start(rc.right - rc.left, rc.bottom - rc.top)) {
        gpuError_ = d_->gpu->error;
        d_->gpu.reset();
        return false;
    }
    d_->gpuPages = true;
    return true;
}

bool NuiManager::gpuPoll(const std::function<void(const uint8_t*, UINT, UINT, UINT)>& fn) { return d_->gpu && d_->gpu->poll(fn); }

void NuiManager::gpuStop() {
    if (d_->gpu) d_->gpu->stop(); // as páginas continuam nos visuais; a captura volta a ser o CapturePreview
}

bool NuiManager::handle(HWND hwnd, UINT msg, WPARAM w, LPARAM l, LRESULT& result) {
    if (msg == WM_SIZE) {
        resize();
        return false;
    }
    if (msg == WM_DPICHANGED) {
        for (auto& [n, f] : d_->frames) {
            Com<ICoreWebView2Controller3> c3;
            if (f->ctl && SUCCEEDED(f->ctl->QueryInterface(IID_ICoreWebView2Controller3, (void**)c3.put()))) c3->put_RasterizationScale(HIWORD(w) / 96.0);
        }
        return false;
    }
    if (!focused_) return false;
    auto it = d_->frames.find(focusRes_);
    Frame* f = it == d_->frames.end() ? nullptr : it->second.get();
    if (msg == WM_SETCURSOR && LOWORD(l) == HTCLIENT) {
        HCURSOR c = nullptr;
        if (cursor_ && f && f->comp) f->comp->get_Cursor(&c);
        SetCursor(cursor_ ? (c ? c : LoadCursor(nullptr, IDC_ARROW)) : nullptr);
        result = TRUE;
        return true;
    }
    if (!f || !f->comp || !cursor_) {
        // foco sem cursor: o mouse não mexe no jogo nem na página
        return msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST;
    }
    COREWEBVIEW2_MOUSE_EVENT_KIND kind;
    switch (msg) {
    case WM_MOUSEMOVE: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE; break;
    case WM_LBUTTONDOWN: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN; break;
    case WM_LBUTTONUP: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP; break;
    case WM_LBUTTONDBLCLK: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOUBLE_CLICK; break;
    case WM_RBUTTONDOWN: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN; break;
    case WM_RBUTTONUP: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP; break;
    case WM_RBUTTONDBLCLK: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOUBLE_CLICK; break;
    case WM_MBUTTONDOWN: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN; break;
    case WM_MBUTTONUP: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP; break;
    case WM_MBUTTONDBLCLK: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOUBLE_CLICK; break;
    case WM_MOUSEWHEEL: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL; break;
    case WM_MOUSEHWHEEL: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL; break;
    case WM_MOUSELEAVE: kind = COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE; break;
    default: return false;
    }
    POINT p{GET_X_LPARAM(l), GET_Y_LPARAM(l)};
    UINT32 data = 0;
    if (msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL) {
        ScreenToClient(hwnd, &p); // a roda vem em coordenadas de tela
        data = (UINT32)(int)GET_WHEEL_DELTA_WPARAM(w);
    }
    if (msg == WM_MOUSELEAVE) {
        p = {0, 0};
        d_->tracking = false;
    } else if (!d_->tracking) {
        TRACKMOUSEEVENT t{sizeof t, TME_LEAVE, hwnd, 0};
        TrackMouseEvent(&t);
        d_->tracking = true;
    }
    if (msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN) SetCapture(hwnd);
    if (msg == WM_LBUTTONUP || msg == WM_RBUTTONUP || msg == WM_MBUTTONUP) ReleaseCapture();
    f->comp->SendMouseInput(kind, (COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS)GET_KEYSTATE_WPARAM(w), data, p);
    result = 0;
    return true;
}

// ------------------------------------------------------------------ captura (multisix-nui.exe)

struct MemStream { // IStream em memória (CreateStreamOnHGlobal)
    IStream* s = nullptr;
    MemStream() { CreateStreamOnHGlobal(nullptr, TRUE, &s); }
    ~MemStream() { if (s) s->Release(); }
};

void NuiManager::capture(const std::string& resource, std::function<void(bool, std::string)> done) {
    auto it = d_->frames.find(resource);
    if (it == d_->frames.end() || !it->second->web || !it->second->loaded) return done(false, {});
    auto ms = std::make_shared<MemStream>();
    if (!ms->s) return done(false, {});
    HRESULT hr = it->second->web->CapturePreview(
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, ms->s,
        make<ICoreWebView2CapturePreviewCompletedHandler, HRESULT>([ms, done](HRESULT r) -> HRESULT {
            if (FAILED(r)) return done(false, {}), S_OK;
            STATSTG st{};
            ms->s->Stat(&st, STATFLAG_NONAME);
            std::string png((size_t)st.cbSize.QuadPart, '\0');
            LARGE_INTEGER zero{};
            ms->s->Seek(zero, STREAM_SEEK_SET, nullptr);
            ULONG got = 0;
            ms->s->Read(png.data(), (ULONG)png.size(), &got);
            png.resize(got);
            done(true, std::move(png));
            return S_OK;
        }));
    if (FAILED(hr)) done(false, {});
}

void NuiManager::script(const std::string& resource, const std::string& js) {
    auto it = d_->frames.find(resource);
    if (it != d_->frames.end() && it->second->web) it->second->web->ExecuteScript(W(js).c_str(), nullptr);
}

std::vector<std::string> NuiManager::drawOrder() const {
    std::vector<std::pair<int, std::string>> v;
    for (auto& [n, f] : d_->frames) v.push_back({f->order, n});
    std::sort(v.begin(), v.end());
    std::vector<std::string> out;
    for (auto& [o, n] : v) out.push_back(n);
    return out;
}
