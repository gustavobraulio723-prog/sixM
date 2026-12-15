// LeonidaClient.exe — cliente de TESTE do Leonida VI Online (não usa o jogo).
// Mostra o mapa visto de cima com você e os outros jogadores sincronizados em tempo real.
// Aceita os mesmos argumentos que o launcher passa: -online -connect host:porta -name Nome -gamepath ...
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <shellapi.h>

#include <imgui.h>
#include <imgui_impl_dx11.h>
#include <imgui_impl_win32.h>

#include "../../src/art.h"
#include "../../src/f8console.h"
#include "../net/client.h"
#include "../net/discord.h"
#include "../script/client_resources.h"
#include "bot.h"
#include "nui_win.h"
#include "../net/license.h"
#include "../voice/voice_audio.h"
#include "../voice/voice_codec.h"
#include <objbase.h>
#include <filesystem>
#include <fstream>

#include <algorithm>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <deque>
#include <map>
#include <memory>
#include <random>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

extern IMGUI_IMPL_API LRESULT ImGui_ImplWin32_WndProcHandler(HWND, UINT, WPARAM, LPARAM);
using namespace art;

static ID3D11Device* g_dev;
static ID3D11DeviceContext* g_ctx;
static IDXGISwapChain* g_swap;
static ID3D11RenderTargetView* g_rtv;
static UINT g_rw, g_rh;

// ------------------------------------------------------------------ jogador local (teclado)

struct WorldEnt {
    lvnet::EntityKind kind;
    std::string model;
    lvnet::PlayerState st; // vx = pitch, vy = roll, heading = yaw
};

struct LocalGame : lvnet::IGameAdapter {
    lvnet::PlayerState me;
    std::map<uint16_t, lvnet::PlayerState> others;
    std::map<uint16_t, WorldEnt> world;
    std::deque<std::pair<ImU32, std::string>> chat;
    std::vector<std::pair<std::string, std::string>> events; // eventos do servidor, tratados depois do update()
    bool teleport = false;
    art::F8Console* con = nullptr;
    lvvoice::Mixer* mixer = nullptr;

    bool getLocalPlayer(lvnet::PlayerState& out) override {
        out = me;
        if (teleport) { out.flags |= 2; teleport = false; }
        return true;
    }
    void onPlayerJoined(uint16_t id, const std::string& name, const lvnet::PlayerState& s) override {
        others[id] = s;
        (void)name;
    }
    void onPlayerUpdate(uint16_t id, const lvnet::PlayerState& s) override { others[id] = s; }
    void onPlayerLeft(uint16_t id) override {
        others.erase(id);
        if (mixer) mixer->removeSpeaker(id);
    }
    void onVoice(uint16_t speaker, uint16_t seq, uint8_t range, const uint8_t* d, int n) override {
        if (mixer) mixer->push(speaker, seq, range, d, n, lvnet::nowMs());
    }
    void onEntityCreated(uint16_t id, lvnet::EntityKind k, const std::string& model, const lvnet::PlayerState& s) override { world[id] = {k, model, s}; }
    void onEntityUpdate(uint16_t id, const lvnet::PlayerState& s) override {
        if (auto it = world.find(id); it != world.end()) it->second.st = s;
    }
    void onEntityRemoved(uint16_t id) override { world.erase(id); }
    void onServerEvent(const std::string& name, const std::string& args) override { events.push_back({name, args}); }
    void onChat(uint16_t from, const std::string& name, const std::string& text) override {
        chat.push_back({from == 0xFFFF ? col::yellow : accentFor(name), (from == 0xFFFF ? "" : name + ": ") + text});
        while (chat.size() > 80) chat.pop_front();
        if (con) con->print(chat.back().second, chat.back().first);
    }
    void onDisconnected(const std::string& reason) override {
        chat.push_back({col::bad, reason});
        if (con) con->print("desconectado: " + reason, col::bad);
        world.clear();
    }
};

// O que os client_scripts dos recursos enxergam (natives do cliente).
struct ViewerHost : lvscript::ClientHost {
    lvnet::Client* net;
    LocalGame* game;
    struct Toast { std::string text; int64_t until; };
    std::deque<Toast> toasts;
    struct Draw { float x, y; std::string text; float scale; uint32_t rgba; };
    std::vector<Draw> draws;

    void sendServerEvent(const std::string& n, const std::string& a) override { net->sendEvent(n, a); }
    void sendChat(const std::string& t) override { net->sendChat(t); }
    int localId() override { return net->myId(); }
    bool entityPos(int id, float& x, float& y, float& z, float& h) override {
        const lvnet::PlayerState* p = nullptr;
        if (id == net->myId()) p = &game->me;
        else if (auto it = game->others.find((uint16_t)id); it != game->others.end()) p = &it->second;
        else if (auto w = game->world.find((uint16_t)id); w != game->world.end()) p = &w->second.st;
        if (!p) { x = y = z = h = 0; return false; }
        x = p->x, y = p->y, z = p->z, h = p->heading;
        return true;
    }
    void teleportLocal(float x, float y, float z, float h) override {
        game->me.x = x, game->me.y = y, game->me.z = z, game->me.heading = h;
        game->teleport = true;
    }
    std::string playerName(int id) override { return id == net->myId() ? net->myName() : net->nameOf((uint16_t)id); }
    std::vector<int> players() override {
        std::vector<int> v{net->myId()};
        for (auto& [id, p] : game->others) v.push_back(id);
        return v;
    }
    std::vector<int> entities(int kind) override {
        std::vector<int> v;
        for (auto& [id, e] : game->world)
            if ((int)e.kind == kind) v.push_back(id);
        return v;
    }
    std::string entityModel(int id) override {
        auto it = game->world.find((uint16_t)id);
        return it == game->world.end() ? "" : it->second.model;
    }
    void chatMessage(const std::string& author, const std::string& text, uint32_t rgb) override {
        ImU32 c = IM_COL32((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255, 255);
        game->chat.push_back({c, author.empty() ? text : author + ": " + text});
        while (game->chat.size() > 80) game->chat.pop_front();
        if (game->con) game->con->print(game->chat.back().second, c);
    }
    void notify(const std::string& text) override {
        toasts.push_back({text, lvnet::nowMs() + 4500});
        while (toasts.size() > 4) toasts.pop_front();
    }
    void drawText(float x, float y, const std::string& t, float scale, uint32_t rgba) override {
        if (draws.size() < 200) draws.push_back({x, y, t, scale, rgba});
    }
    NuiManager* nui = nullptr;
    std::function<bool(int)> talking;
    bool isTalking(int id) override { return talking && talking(id); }
    void nuiCreate(const std::string& r, const std::string& folder, const std::string& page) override {
        if (nui) nui->create(r, folder, page);
    }
    void nuiDestroy(const std::string& r) override {
        if (nui) nui->destroy(r);
    }
    void nuiSend(const std::string& r, const std::string& j) override {
        if (nui) nui->send(r, j);
    }
    void nuiFocus(const std::string& r, bool f, bool c) override {
        if (!nui) return;
        nui->focus(r, f, c);
        if (f && !nui->focused()) notify(r + " usa uma página HTML (NUI), mas a NUI está desligada neste PC: " + nui->status());
    }
};

// LeonidaClient.exe -nuiselftest: abre uma página de teste no WebView2 e confere a ida e volta
// (fetch -> RegisterNUICallback -> resposta -> SendNUIMessage -> window 'message'). Resultado em nui-selftest.txt.
static int nuiSelfTest(HINSTANCE inst) {
    wchar_t exe[MAX_PATH];
    GetModuleFileNameW(nullptr, exe, MAX_PATH);
    std::wstring dir = exe;
    dir = dir.substr(0, dir.find_last_of(L"\\/") + 1);
    std::string result = "falhou: tempo esgotado";
    auto finish = [&](const std::string& r) {
        result = r;
        PostQuitMessage(0);
    };
    wchar_t tmp[MAX_PATH];
    GetTempPathW(MAX_PATH, tmp);
    std::wstring page = std::wstring(tmp) + L"leonida-nui-selftest";
    CreateDirectoryW(page.c_str(), nullptr);
    {
        std::ofstream(std::filesystem::path(page + L"\\index.html")) << R"(<!doctype html><html><body style="background:transparent">
<div id="t" style="color:#ff4fd8;font:32px sans-serif">NUI ok</div>
<script>
window.addEventListener('message', (e) => {
  if (e.data && e.data.x === 5)
    fetch(`https://${GetParentResourceName()}/got`, { method: 'POST', body: JSON.stringify({ x: e.data.x }) });
});
window.addEventListener('load', () => {
  fetch(`https://${GetParentResourceName()}/ping`, { method: 'POST', body: JSON.stringify({ a: 1 }) })
    .then((r) => r.json())
    .then((d) => fetch(`https://${GetParentResourceName()}/log`, { method: 'POST', body: JSON.stringify({ pong: d.pong }) }));
});
</script></body></html>)";
    }
    WNDCLASSEXW wc{sizeof wc, CS_CLASSDC, DefWindowProcW, 0, 0, inst, nullptr, nullptr, nullptr, nullptr, L"LeonidaNuiTest", nullptr};
    RegisterClassExW(&wc);
    HWND hwnd = CreateWindowW(wc.lpszClassName, L"NUI selftest", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 800, 600, nullptr, nullptr, inst, nullptr);
    NuiManager nui;
    bool pinged = false;
    nui.log = [&](const std::string& m) { result = "log: " + m; };
    nui.onCallback = [&](const std::string& res, const std::string& name, const std::string& body, NuiManager::Reply reply) {
        nlohmann::json b = nlohmann::json::parse(body, nullptr, false);
        if (name == "ping" && res == "selftest" && b.is_object() && b.value("a", 0) == 1) {
            reply(true, R"({"pong":2})");
            pinged = true;
        } else if (name == "log") {
            reply(true, "true");
            if (b.is_object() && b.value("pong", 0) == 2) nui.send("selftest", R"({"x":5})");
            else finish("falhou: resposta do callback não chegou certa na página (" + body + ")");
        } else if (name == "got") {
            reply(true, "true");
            finish(pinged && b.is_object() && b.value("x", 0) == 5 ? "ok" : "falhou: SendNUIMessage (" + body + ")");
        } else {
            reply(false, "null");
        }
    };
    const char* la = getenv("LOCALAPPDATA");
    std::string ud = std::string(la ? la : ".") + "\\LeonidaVI\\nui-selftest";
    if (!nui.init(hwnd, std::wstring(ud.begin(), ud.end()))) {
        result = "sem NUI: " + nui.status();
    } else {
        int n = WideCharToMultiByte(CP_UTF8, 0, page.c_str(), -1, nullptr, 0, nullptr, nullptr);
        std::string pageU8(n - 1, '\0');
        WideCharToMultiByte(CP_UTF8, 0, page.c_str(), -1, pageU8.data(), n, nullptr, nullptr);
        nui.create("selftest", pageU8, "index.html");
        SetTimer(hwnd, 1, 90000, nullptr);
        MSG msg;
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
            if (msg.message == WM_TIMER && msg.hwnd == hwnd && msg.wParam == 1) { // o WebView2 também usa timers nesta thread
                if (!nui.ready()) result = "falhou: " + nui.status();
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    std::ofstream(std::filesystem::path(dir + L"nui-selftest.txt")) << result << "\n";
    nui.destroyAll();
    DestroyWindow(hwnd);
    return result == "ok" ? 0 : 1;
}

struct BotPlayer {
    lvnet::Client net;
    lvsim::Bot bot;
};

// ------------------------------------------------------------------ DirectX

static void createRT() {
    ID3D11Texture2D* back = nullptr;
    g_swap->GetBuffer(0, IID_PPV_ARGS(&back));
    g_dev->CreateRenderTargetView(back, nullptr, &g_rtv);
    back->Release();
}

static bool createDevice(HWND hwnd) {
    DXGI_SWAP_CHAIN_DESC sd{};
    sd.BufferCount = 2;
    sd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    sd.OutputWindow = hwnd;
    sd.SampleDesc.Count = 1;
    sd.Windowed = TRUE;
    sd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
    const D3D_FEATURE_LEVEL lv[] = {D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0};
    D3D_FEATURE_LEVEL got;
    HRESULT hr = D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, lv, 2, D3D11_SDK_VERSION, &sd, &g_swap, &g_dev, &got, &g_ctx);
    if (hr == DXGI_ERROR_UNSUPPORTED)
        hr = D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_WARP, nullptr, 0, lv, 2, D3D11_SDK_VERSION, &sd, &g_swap, &g_dev, &got, &g_ctx);
    if (FAILED(hr)) return false;
    createRT();
    return true;
}

static NuiManager* g_nui = nullptr;

static LRESULT WINAPI WndProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (g_nui) {
        LRESULT r = 0;
        if (g_nui->handle(h, m, w, l, r)) return r; // página da NUI com foco: mouse vai para ela
    }
    if (ImGui_ImplWin32_WndProcHandler(h, m, w, l)) return true;
    switch (m) {
    case WM_SIZE:
        if (w != SIZE_MINIMIZED) { g_rw = LOWORD(l); g_rh = HIWORD(l); }
        return 0;
    case WM_SYSCOMMAND:
        if ((w & 0xfff0) == SC_KEYMENU) return 0;
        break;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    }
    return DefWindowProcW(h, m, w, l);
}

// ------------------------------------------------------------------ desenho

static void arrow(ImDrawList* dl, ImVec2 c, float headingDeg, float size, ImU32 col) {
    // heading: 0 = norte (para cima na tela), sentido horário
    float a = (headingDeg - 90.f) * 3.14159265f / 180.f;
    ImVec2 f(cosf(a), sinf(a)), r(-f.y, f.x);
    ImVec2 tip(c.x + f.x * size, c.y + f.y * size);
    ImVec2 l(c.x - f.x * size * 0.7f + r.x * size * 0.65f, c.y - f.y * size * 0.7f + r.y * size * 0.65f);
    ImVec2 rr(c.x - f.x * size * 0.7f - r.x * size * 0.65f, c.y - f.y * size * 0.7f - r.y * size * 0.65f);
    ImVec2 back(c.x - f.x * size * 0.3f, c.y - f.y * size * 0.3f);
    ImVec2 pts[4] = {tip, l, back, rr};
    dl->AddConcavePolyFilled(pts, 4, col);
}

// veículo visto de cima: retângulo girado pelo heading
static void vehicleShape(ImDrawList* dl, ImVec2 c, float headingDeg, float len, float wid, ImU32 fill, ImU32 edge) {
    float a = (headingDeg - 90.f) * 3.14159265f / 180.f;
    ImVec2 f(cosf(a), sinf(a)), r(-f.y, f.x);
    auto P = [&](float u, float v) { return ImVec2(c.x + f.x * u + r.x * v, c.y + f.y * u + r.y * v); };
    ImVec2 pts[4] = {P(len / 2, -wid / 2), P(len / 2, wid / 2), P(-len / 2, wid / 2), P(-len / 2, -wid / 2)};
    dl->AddConvexPolyFilled(pts, 4, fill);
    dl->AddPolyline(pts, 4, edge, ImDrawFlags_Closed, 1.5f);
    dl->AddLine(P(len * 0.18f, -wid / 2), P(len * 0.18f, wid / 2), edge, 1.5f); // para-brisa: mostra a frente
}

static std::string fmt(const char* f, ...) {
    char b[512];
    va_list ap;
    va_start(ap, f);
    vsnprintf(b, sizeof b, f, ap);
    va_end(ap);
    return b;
}

static bool parseHostPort(const std::string& t, std::string& host, int& port) {
    size_t c = t.rfind(':');
    host = c == std::string::npos ? t : t.substr(0, c);
    port = c == std::string::npos ? 30120 : std::atoi(t.c_str() + c + 1);
    return !host.empty() && port > 0 && port < 65536;
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED); // o WebView2 (NUI) precisa de STA
    if (wcsstr(GetCommandLineW(), L"-nuiselftest")) return nuiSelfTest(inst);
    // argumentos do launcher
    std::string host = "127.0.0.1", name;
    std::string discordId, discordImage = "logo", discordDownload;
    int port = 30120;
    bool autoConnect = false;
    std::string cliPassword, cliLicense;
    {
        int argc = 0;
        LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
        auto u8 = [](const wchar_t* w) {
            int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, nullptr, 0, nullptr, nullptr);
            std::string s(n > 0 ? n - 1 : 0, '\0');
            WideCharToMultiByte(CP_UTF8, 0, w, -1, s.data(), n, nullptr, nullptr);
            return s;
        };
        for (int i = 1; i < argc; i++) {
            std::string a = u8(argv[i]);
            if (a == "-connect" && i + 1 < argc) autoConnect = parseHostPort(u8(argv[++i]), host, port);
            else if (a == "-name" && i + 1 < argc) name = u8(argv[++i]);
            else if (a == "-password" && i + 1 < argc) cliPassword = u8(argv[++i]);
            else if (a == "-license" && i + 1 < argc) cliLicense = u8(argv[++i]);
            else if (a == "-discord" && i + 1 < argc) discordId = u8(argv[++i]);
            else if (a == "-discordImage" && i + 1 < argc) discordImage = u8(argv[++i]);
            else if (a == "-discordDownload" && i + 1 < argc) discordDownload = u8(argv[++i]);
        }
        LocalFree(argv);
    }

    WNDCLASSEXW wc{sizeof wc, CS_CLASSDC, WndProc, 0, 0, inst, LoadIconW(inst, MAKEINTRESOURCEW(1)), nullptr, nullptr, nullptr,
                   L"LeonidaClient", nullptr};
    RegisterClassExW(&wc);
    ImGui_ImplWin32_EnableDpiAwareness();
    HWND hwnd = CreateWindowW(wc.lpszClassName, L"Leonida VI Online — cliente de teste", WS_OVERLAPPEDWINDOW, 60, 60, 1280, 780,
                              nullptr, nullptr, inst, nullptr);
    if (!createDevice(hwnd)) {
        MessageBoxW(nullptr, L"Não foi possível iniciar o DirectX 11.", L"Leonida VI Online", MB_ICONERROR);
        return 1;
    }
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr;
    float scale = ImGui_ImplWin32_GetDpiScaleForHwnd(hwnd);
    buildFonts(scale);
    {
        ImGuiStyle& st = ImGui::GetStyle();
        ImGui::StyleColorsDark(&st);
        st.WindowRounding = 14;
        st.FrameRounding = 8;
        st.WindowBorderSize = 1;
        st.WindowPadding = ImVec2(16, 14);
        st.FramePadding = ImVec2(10, 7);
        st.ItemSpacing = ImVec2(8, 8);
        auto c = [](ImU32 v) { return ImGui::ColorConvertU32ToFloat4(v); };
        st.Colors[ImGuiCol_WindowBg] = c(alpha(col::panel, 0.92f));
        st.Colors[ImGuiCol_Border] = c(col::border);
        st.Colors[ImGuiCol_FrameBg] = c(col::panel2);
        st.Colors[ImGuiCol_FrameBgHovered] = c(col::hover);
        st.Colors[ImGuiCol_FrameBgActive] = c(col::hover);
        st.Colors[ImGuiCol_Button] = c(alpha(col::pink, 0.85f));
        st.Colors[ImGuiCol_ButtonHovered] = c(col::pink);
        st.Colors[ImGuiCol_ButtonActive] = c(col::orange);
        st.Colors[ImGuiCol_Text] = c(col::text);
        st.Colors[ImGuiCol_TextDisabled] = c(col::muted);
        st.Colors[ImGuiCol_Separator] = c(col::border);
        st.Colors[ImGuiCol_ScrollbarGrab] = c(col::border);
        st.ScaleAllSizes(scale);
    }
    ImGui_ImplWin32_Init(hwnd);
    ImGui_ImplDX11_Init(g_dev, g_ctx);
    ShowWindow(hwnd, SW_SHOWDEFAULT);
    NuiManager nui;
    {
        const char* la = getenv("LOCALAPPDATA");
        std::string ud = std::string(la ? la : ".") + "\\LeonidaVI\\nui";
        nui.init(hwnd, std::wstring(ud.begin(), ud.end()));
        g_nui = &nui;
    }

    lvnet::Client net;
    // conta: a mesma licença do launcher 6M (arquivo license.key); -license troca, -password = senha do servidor
    {
        const wchar_t* la = _wgetenv(L"APPDATA"); // mesma pasta do launcher (FOLDERID_RoamingAppData)
        std::filesystem::path base = la ? std::filesystem::path(la) : std::filesystem::path(L".");
        net.license = lvnet::isValidLicense(cliLicense) ? cliLicense : lvnet::loadOrCreateLicense(base / "LeonidaVIOnline" / "license.key");
        net.password = cliPassword;
    }
    LocalGame game;
    ViewerHost vhost;
    vhost.net = &net;
    vhost.game = &game;
    vhost.nui = &nui;
    std::string cacheDir;
    {
        const char* la = getenv("LOCALAPPDATA");
        cacheDir = std::string(la ? la : ".") + "\\LeonidaVI\\cache\\servers";
    }
    art::F8Console con;
    game.con = &con;
    con.print("Leonida VI Online — console (F8)", col::pink);
    con.print("connect <ip:porta> para entrar num servidor · help para ver os comandos", col::muted);
    // print() dos client_scripts e erros de script vão para o F8, como no FiveM
    lvscript::ClientResources scripts(vhost, cacheDir, [&](const std::string& m) {
        con.print(m, m.find("erro") != std::string::npos ? col::bad : col::text);
    });
    con.print(nui.status(), nui.status().find("desligada") != std::string::npos ? col::orange : col::muted);
    nui.log = [&](const std::string& m) { con.print(m, col::orange); };
    nui.onCallback = [&](const std::string& res, const std::string& name, const std::string& body, NuiManager::Reply reply) {
        scripts.nuiCallback(res, name, body, reply);
    };
    nui.onForceUnfocus = [&] {
        scripts.setNuiFocus("", false, false);
        vhost.notify("F8: o controle voltou para o jogo");
    };

    // ---- chat de voz 3D (configurado pelo launcher em voice.json)
    lvvoice::Settings vset;
    std::string vpath = lvvoice::Settings::defaultPath();
    std::string vsig;            // última configuração aplicada (para saber se mudou)
    int64_t vcheck = 0, vretry = lvnet::nowMs();
    lvvoice::Audio audio;
    lvvoice::Transmitter tx;
    lvvoice::Mixer mixer;
    game.mixer = &mixer;
    audio.render = [&](float* o, int n) { mixer.render(o, n); };
    std::vector<float> vranges{3.f, 8.f, 20.f};
    const char* vrangeNames[] = {"Sussurrar", "Normal", "Gritar", "Alcance 4", "Alcance 5", "Alcance 6", "Alcance 7", "Alcance 8"};
    bool serverVoice = true, vprevRange = false, vprevMute = false;
    std::string audioErr, vdevices;
    std::vector<float> vframe(lvvoice::kFrame);
    vhost.talking = [&](int id) { return id == net.myId() ? tx.talking() : mixer.talking((uint16_t)id, lvnet::nowMs()); };
    auto applyVoice = [&](bool force) {
        lvvoice::Settings n;
        n.load(vpath); // se não existir, fica nos padrões
        std::string devs = n.enabled ? n.inputDevice + "|" + n.outputDevice : "";
        bool devChanged = force || devs != vdevices;
        vset = n;
        vsig = vset.toJson();
        if (devChanged) {
            vdevices = devs;
            audio.stop();
            audioErr.clear();
            if (vset.enabled && !audio.start(vset.inputDevice, vset.outputDevice, true, true, &audioErr))
                con.print("voz: " + audioErr, col::orange);
            else if (vset.enabled)
                con.print("voz: microfone \"" + audio.inputName() + "\" · saída \"" + audio.outputName() + "\"", col::muted);
        }
    };
    applyVoice(true);
    std::mt19937 rng(GetTickCount());
    game.me.x = (float)(rng() % 60) - 30;
    game.me.y = (float)(rng() % 60) - 30;
    game.me.z = 10;
    std::vector<std::unique_ptr<BotPlayer>> bots;
    float zoom = 2.2f; // pixels por metro
    char hostBuf[128], nameBuf[32], chatBuf[200] = "";
    snprintf(hostBuf, sizeof hostBuf, "%s:%d", host.c_str(), port);
    snprintf(nameBuf, sizeof nameBuf, "%s", name.empty() ? "Jogador" : name.c_str());
    std::string err;
    if (autoConnect) net.connect(host, (uint16_t)port, nameBuf, &err);
    bool focusChat = false;
    int64_t last = lvnet::nowMs();

    // Discord Rich Presence (só se o launcher passou o -discord)
    std::unique_ptr<lvdiscord::Presence> presence;
    if (!discordId.empty()) presence = std::make_unique<lvdiscord::Presence>(discordId);
    struct ServerLinks { std::mutex m; std::string website, discord; } links;
    std::thread linksThread;
    lvnet::Client::Status prevStatus = lvnet::Client::Status::Idle;
    int64_t playingSince = 0;

    con.onCommand = [&](const std::string& line) {
        std::string cmd = line.substr(0, line.find(' '));
        std::string arg = line.find(' ') == std::string::npos ? "" : line.substr(line.find(' ') + 1);
        for (auto& ch : cmd) ch = (char)tolower((unsigned char)ch);
        if (cmd == "connect") {
            std::string h;
            int p = 0;
            std::string addr = arg.substr(0, arg.find(' '));
            std::string pw = arg.find(' ') == std::string::npos ? "" : arg.substr(arg.find(' ') + 1);
            if (!parseHostPort(addr, h, p)) return con.print("uso: connect ip[:porta] [senha]   (ex.: connect 26.12.34.56:30120)", col::bad);
            net.password = pw;
            if (net.status() != lvnet::Client::Status::Idle) {
                net.disconnect();
                for (auto& b : bots) b->net.disconnect();
                bots.clear();
                game.others.clear();
                game.world.clear();
                scripts.stopAll();
            }
            host = h;
            port = p;
            snprintf(hostBuf, sizeof hostBuf, "%s:%d", host.c_str(), port);
            con.print("conectando em " + std::string(hostBuf) + " como " + nameBuf + "…", col::yellow);
            if (!net.connect(host, (uint16_t)port, nameBuf, &err)) con.print("erro: " + err, col::bad);
        } else if (cmd == "disconnect") {
            net.disconnect();
            for (auto& b : bots) b->net.disconnect();
            bots.clear();
            game.others.clear();
            game.world.clear();
            scripts.stopAll();
            con.print("desconectado", col::muted);
        } else if (cmd == "quit" || cmd == "exit") {
            PostQuitMessage(0);
        } else if (cmd == "name" || cmd == "nome") {
            if (arg.size() < 3) return con.print("uso: name <seu nome> (3 a 20 caracteres) — vale na próxima conexão", col::bad);
            snprintf(nameBuf, sizeof nameBuf, "%s", arg.c_str());
            con.print("nome: " + std::string(nameBuf), col::cyan);
        } else if (cmd == "say") {
            if (net.status() == lvnet::Client::Status::Connected && !arg.empty()) net.sendChat(arg);
        } else if (cmd == "status") {
            auto st = net.stats();
            con.print(net.statusText() + fmt(" · ping %d ms · %d online · %zu entidades no raio", st.rttMs, st.online, game.world.size() + game.others.size()));
        } else if (cmd == "voz" || cmd == "voice") {
            con.print(std::string("voz: ") + (vset.enabled ? "ligada" : "desligada") + (serverVoice ? "" : " (o servidor desativou)") +
                      " · " + (vset.pushToTalk ? "pressionar para falar (" + lvvoice::keyName(vset.pttKey) + ")" : fmt("automático (%.0f dB)", vset.vadDb)));
            con.print("microfone: " + (audio.capturing() ? audio.inputName() : std::string("fechado")) + fmt(" · nível %.0f dB · volume %d%%", audio.inputDb(), (int)std::lround(vset.micVolume * 100)) +
                      (vset.micMuted ? " · MUTADO" : ""));
            con.print("saída: " + (audio.playing() ? audio.outputName() : std::string("fechada")) + fmt(" · volume %d%%", (int)std::lround(vset.outputVolume * 100)) +
                      (vset.deafened ? " · SEM SOM" : ""));
            std::string rs;
            for (size_t i = 0; i < vranges.size(); i++) rs += fmt("%s%s %.0f m", i ? ", " : "", vrangeNames[i], vranges[i]);
            con.print("alcances do servidor: " + rs + " · falando agora perto de você: " + std::to_string(mixer.speakers(lvnet::nowMs()).size()));
            con.print("configure em: launcher > Configurações > Chat de voz", col::muted);
        } else if (cmd == "nui") {
            con.print(nui.status() + fmt(" · %zu página(s) aberta(s)", nui.frames()) + (nui.focused() ? " · com foco" : ""));
        } else if (cmd == "resources") {
            auto names = scripts.running();
            std::string l;
            for (auto& n : names) l += (l.empty() ? "" : ", ") + n;
            con.print(names.empty() ? "nenhum recurso carregado" : std::to_string(names.size()) + " recursos: " + l);
        } else if (cmd == "help" || cmd == "ajuda") {
            con.print("connect <ip:porta> [senha]   entra num servidor (porta padrão 30120; senha só se o servidor pedir)", col::text);
            con.print("disconnect           sai do servidor", col::text);
            con.print("name <nome>          muda seu nome (vale na próxima conexão)", col::text);
            con.print("say <texto>          manda mensagem no chat", col::text);
            con.print("status · resources · nui · voz · clear · quit", col::text);
            con.print("qualquer outro comando é dos scripts: primeiro os client_scripts (ex.: hud, ajuda), depois o servidor (ex.: car adder, dv, pos)", col::muted);
        } else if (net.status() == lvnet::Client::Status::Connected) {
            if (!scripts.runLocalCommand(line)) net.sendChat("/" + line); // comando do servidor; a resposta aparece aqui
        } else {
            con.print("comando desconhecido: " + cmd + " (conecte num servidor para usar comandos de script)", col::bad);
        }
    };

    bool running = true;
    while (running) {
        MSG msg;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if (msg.message == WM_QUIT) running = false;
        }
        if (!running) break;
        if (g_rw && g_rh) {
            g_rtv->Release();
            g_swap->ResizeBuffers(0, g_rw, g_rh, DXGI_FORMAT_UNKNOWN, 0);
            g_rw = g_rh = 0;
            createRT();
        }
        int64_t now = lvnet::nowMs();
        float dt = std::min((now - last) / 1000.f, 0.1f);
        last = now;

        ImGui_ImplDX11_NewFrame();
        ImGui_ImplWin32_NewFrame();
        ImGui::NewFrame();

        // movimento local (WASD / setas, Shift corre)
        if (!io.WantTextInput) {
            float ix = 0, iy = 0;
            if (ImGui::IsKeyDown(ImGuiKey_W) || ImGui::IsKeyDown(ImGuiKey_UpArrow)) iy -= 1;
            if (ImGui::IsKeyDown(ImGuiKey_S) || ImGui::IsKeyDown(ImGuiKey_DownArrow)) iy += 1;
            if (ImGui::IsKeyDown(ImGuiKey_A) || ImGui::IsKeyDown(ImGuiKey_LeftArrow)) ix -= 1;
            if (ImGui::IsKeyDown(ImGuiKey_D) || ImGui::IsKeyDown(ImGuiKey_RightArrow)) ix += 1;
            float len = std::sqrt(ix * ix + iy * iy);
            float spd = ImGui::IsKeyDown(ImGuiKey_LeftShift) ? 22.f : 7.f;
            if (len > 0) {
                ix /= len; iy /= len;
                game.me.vx = ix * spd;
                game.me.vy = -iy * spd; // y do mundo aponta para o norte
                game.me.x += game.me.vx * dt;
                game.me.y += game.me.vy * dt;
                game.me.heading = lvnet::wrapDeg(std::atan2(ix, -iy) * 57.29578f);
            } else {
                game.me.vx = game.me.vy = 0;
            }
            if (ImGui::IsKeyPressed(ImGuiKey_T) || ImGui::IsKeyPressed(ImGuiKey_Enter)) focusChat = true;
        }
        if (!io.WantCaptureMouse && io.MouseWheel != 0) zoom = std::clamp(zoom * (io.MouseWheel > 0 ? 1.15f : 1 / 1.15f), 0.3f, 12.f);

        vhost.draws.clear();
        net.update(&game);
        for (auto& b : bots) b->net.update(&b->bot);
        for (auto& [ename, eargs] : game.events) {
            nlohmann::json a = nlohmann::json::parse(eargs, nullptr, false);
            if (a.is_discarded() || !a.is_array()) a = nlohmann::json::array();
            if (ename == "__lv:teleport" && a.size() >= 3) {
                vhost.teleportLocal(a[0].get<float>(), a[1].get<float>(), a[2].get<float>(), a.size() > 3 ? a[3].get<float>() : game.me.heading);
            } else if (ename == "__lv:voice" && !a.empty() && a[0].is_object()) {
                serverVoice = a[0].value("enabled", true);
                std::vector<float> r;
                if (a[0].contains("ranges") && a[0]["ranges"].is_array())
                    for (auto& x : a[0]["ranges"]) if (x.is_number()) r.push_back(x.get<float>());
                if (!r.empty()) vranges = r;
                if (!serverVoice) con.print("voz: desativada neste servidor", col::muted);
            } else if (ename == "__lv:resources") {
                scripts.sync(net.serverAddress()); // recursos mudaram (ou acabamos de entrar): baixa e reinicia os scripts
            } else if (ename == "chat:addMessage") {
                scripts.triggerLocal(ename, a);
            } else {
                scripts.onServerEvent(ename, a);
            }
        }
        game.events.clear();
        if (net.status() == lvnet::Client::Status::Connected) scripts.poll(now);
        else if (!scripts.running().empty()) scripts.stopAll();

        // voz: relê a configuração do launcher, teclas, microfone -> Opus -> servidor, vozes -> 3D
        if (now - vcheck > 1000) {
            vcheck = now;
            lvvoice::Settings fresh;
            fresh.load(vpath);
            if (fresh.toJson() != vsig) applyVoice(false);
            else if (vset.enabled && (!audio.capturing() || !audio.playing()) && now - vretry > 15000) { // microfone/fone plugado depois
                vretry = now;
                std::string e;
                if (audio.start(vset.inputDevice, vset.outputDevice, true, true, &e)) {
                    audioErr.clear();
                    con.print("voz: microfone \"" + audio.inputName() + "\" · saída \"" + audio.outputName() + "\"", col::muted);
                }
            }
            mixer.prune(now);
        }
        {
            bool fg = GetForegroundWindow() == hwnd;
            bool typing = io.WantTextInput || nui.focused() || con.open;
            auto down = [&](int vk) { return vk > 0 && fg && !typing && (GetAsyncKeyState(vk) & 0x8000) != 0; };
            bool rk = down(vset.rangeKey), mk = down(vset.muteKey);
            if (rk && !vprevRange && vset.enabled) {
                vset.rangeIndex = (vset.rangeIndex + 1) % (int)vranges.size();
                vset.save(vpath);
                vsig = vset.toJson();
                vhost.notify(fmt("Alcance da voz: %s (%.0f m)", vrangeNames[vset.rangeIndex], vranges[vset.rangeIndex]));
            }
            if (mk && !vprevMute && vset.enabled) {
                vset.micMuted = !vset.micMuted;
                vset.save(vpath);
                vsig = vset.toJson();
                vhost.notify(vset.micMuted ? "Microfone desativado" : "Microfone ativado");
            }
            vprevRange = rk, vprevMute = mk;
            bool canTalk = vset.enabled && serverVoice && !vset.micMuted && !vset.deafened && net.status() == lvnet::Client::Status::Connected;
            bool ptt = down(vset.pttKey);
            if (vset.rangeIndex >= (int)vranges.size()) vset.rangeIndex = (int)vranges.size() - 1;
            uint8_t rangeM = (uint8_t)std::clamp(std::lround(vranges[std::max(vset.rangeIndex, 0)]), 1L, 250L);
            while (audio.available() >= (size_t)lvvoice::kFrame) {
                audio.read(vframe.data(), lvvoice::kFrame);
                for (auto& x : vframe) x = std::clamp(x * vset.micVolume, -1.f, 1.f);
                uint8_t pkt[600];
                int n = tx.process(vframe.data(), vset.pushToTalk, ptt && canTalk, canTalk ? vset.vadDb : 1000.f, pkt, sizeof pkt);
                if (n > 0 && canTalk) net.sendVoice((uint16_t)(tx.nextSeq() - 1), rangeM, pkt, n);
            }
            if (!canTalk && tx.talking()) { // soltou/mutou: fecha o microfone na hora
                uint8_t pkt[600];
                std::fill(vframe.begin(), vframe.end(), 0.f);
                for (int i = 0; i < 30 && tx.talking(); i++) tx.process(vframe.data(), true, false, 0, pkt, sizeof pkt);
            }
            mixer.setVolume(vset.outputVolume);
            mixer.setDeafened(vset.deafened || !vset.enabled);
            mixer.setListener(game.me.x, game.me.y, game.me.z, game.me.heading);
            for (auto& [id, ps] : game.others) mixer.setSpeakerPos(id, ps.x, ps.y, ps.z);
            if (net.status() != lvnet::Client::Status::Connected) mixer.clear();
        }

        if (net.status() != prevStatus) {
            if (net.status() == lvnet::Client::Status::Connected) {
                con.print("conectado em " + net.serverName() + " (" + net.serverAddress().str() + ") como " + net.myName(), col::cyan);
                playingSince = lvdiscord::unixNow();
                // busca os links do servidor (site / convite do Discord) no info.json, sem travar a tela
                if (linksThread.joinable()) linksThread.join();
                linksThread = std::thread([addr = net.serverAddress(), &links] {
                    std::string body = lvnet::httpGetPlain(addr, "/info.json", 3000);
                    auto field = [&](const char* k) {
                        std::string key = std::string("\"") + k + "\":\"";
                        size_t p = body.find(key);
                        if (p == std::string::npos) return std::string();
                        p += key.size();
                        size_t e = body.find('"', p);
                        std::string v = e == std::string::npos ? "" : body.substr(p, e - p);
                        return v.rfind("https://", 0) == 0 && v.find('\\') == std::string::npos ? v : std::string();
                    };
                    std::lock_guard lk(links.m);
                    links.website = field("website");
                    links.discord = field("discord");
                });
            }
            prevStatus = net.status();
        }
        if (presence) {
            lvdiscord::Activity act;
            act.largeImage = discordImage;
            act.largeText = "Leonida VI Online";
            if (net.status() == lvnet::Client::Status::Connected) {
                act.details = net.serverName();
                act.state = "Jogando";
                act.startTime = playingSince;
                act.partyId = "leonida-" + net.serverAddress().str();
                act.partySize = std::max(net.stats().online, 1);
                act.partyMax = std::max(net.maxPlayers(), act.partySize);
                std::lock_guard lk(links.m);
                if (!links.discord.empty()) act.buttons.push_back({"Discord do servidor", links.discord});
                if (!links.website.empty()) act.buttons.push_back({"Site do servidor", links.website});
            } else if (net.status() == lvnet::Client::Status::Connecting) {
                act.details = "Entrando em um servidor";
                act.state = "Conectando…";
            } else {
                act.details = "No menu";
                act.state = "Escolhendo servidor";
            }
            if (!discordDownload.empty() && act.buttons.size() < 2) act.buttons.push_back({"Baixar o Leonida VI Online", discordDownload});
            presence->set(act);
        }

        // ---- mapa
        ImVec2 W = io.DisplaySize;
        ImDrawList* dl = ImGui::GetBackgroundDrawList();
        dl->AddRectFilled(ImVec2(0, 0), W, col::bg);
        glowBlob(dl, ImVec2(W.x * 0.2f, 0), s(500), col::purple, 0.18f);
        ImVec2 c(W.x * 0.5f, W.y * 0.5f);
        auto toScreen = [&](float x, float y) { return ImVec2(c.x + (x - game.me.x) * zoom, c.y - (y - game.me.y) * zoom); };
        float step = zoom < 1 ? 100.f : zoom < 3 ? 50.f : 10.f;
        float x0 = std::floor((game.me.x - c.x / zoom) / step) * step, y0 = std::floor((game.me.y - c.y / zoom) / step) * step;
        for (float x = x0; x < game.me.x + c.x / zoom + step; x += step) {
            ImVec2 p = toScreen(x, 0);
            dl->AddLine(ImVec2(p.x, 0), ImVec2(p.x, W.y), std::fmod(std::fabs(x), step * 5) < 0.01f ? IM_COL32(0, 229, 255, 40) : IM_COL32(0, 229, 255, 16));
        }
        for (float y = y0; y < game.me.y + c.y / zoom + step; y += step) {
            ImVec2 p = toScreen(0, y);
            dl->AddLine(ImVec2(0, p.y), ImVec2(W.x, p.y), std::fmod(std::fabs(y), step * 5) < 0.01f ? IM_COL32(0, 229, 255, 40) : IM_COL32(0, 229, 255, 16));
        }
        if (net.status() == lvnet::Client::Status::Connected && net.cullRadius() > 0) {
            float r = net.cullRadius() * zoom;
            dl->AddCircleFilled(c, r, alpha(col::pink, 0.035f), 128);
            dl->AddCircle(c, r, alpha(col::pink, 0.55f), 128, s(1.5f));
            std::string t = fmt("raio de sincronização · %.0f m", net.cullRadius());
            text(dl, F.sm, ImVec2(c.x - textSize(F.sm, t.c_str()).x * 0.5f, c.y - r - s(20)), alpha(col::pink, 0.9f), t.c_str());
        }
        for (auto& [id, e] : game.world) {
            ImVec2 p = toScreen(e.st.x, e.st.y);
            if (p.x < -40 || p.y < -40 || p.x > W.x + 40 || p.y > W.y + 40) continue;
            float k = std::clamp(zoom, 0.6f, 8.f);
            if (e.kind == lvnet::EntityKind::Vehicle) {
                vehicleShape(dl, p, e.st.heading, 4.6f * k, 2.0f * k, alpha(col::orange, 0.35f), col::orange);
            } else if (e.kind == lvnet::EntityKind::Ped) {
                dl->AddCircleFilled(p, std::max(2.f, 0.6f * k), col::yellow);
            } else {
                float r = std::max(2.5f, 0.9f * k);
                ImVec2 d[4] = {ImVec2(p.x, p.y - r), ImVec2(p.x + r, p.y), ImVec2(p.x, p.y + r), ImVec2(p.x - r, p.y)};
                dl->AddConvexPolyFilled(d, 4, alpha(col::cyan, 0.75f));
            }
            if (zoom >= 4.f) text(dl, F.tiny, ImVec2(p.x + s(6), p.y + s(4)), alpha(col::text, 0.7f), e.model.c_str());
        }
        for (auto& [id, ps] : game.others) {
            auto it = net.players().find(id);
            std::string nm = it == net.players().end() ? "#" + std::to_string(id) : it->second.name;
            ImVec2 p = toScreen(ps.x, ps.y);
            ImU32 ac = accentFor(nm);
            if (mixer.talking(id, now)) { // falando: anel pulsando
                float pulse = 0.5f + 0.5f * sinf(now * 0.012f);
                dl->AddCircle(p, s(18 + 4 * pulse), alpha(col::cyan, 0.9f), 32, s(2.5f));
                dl->AddCircleFilled(p, s(18), alpha(col::cyan, 0.12f + 0.1f * pulse));
            }
            dl->AddCircleFilled(p, s(14), alpha(ac, 0.15f));
            arrow(dl, p, ps.heading, s(10), ac);
            float dx = ps.x - game.me.x, dy = ps.y - game.me.y;
            std::string lab = nm + fmt("  %.0f m", std::sqrt(dx * dx + dy * dy));
            ImVec2 ts = textSize(F.semiSmall, lab.c_str());
            dl->AddRectFilled(ImVec2(p.x - ts.x / 2 - s(6), p.y - s(34)), ImVec2(p.x + ts.x / 2 + s(6), p.y - s(14)), IM_COL32(8, 4, 20, 190), s(6));
            text(dl, F.semiSmall, ImVec2(p.x - ts.x / 2, p.y - s(32)), col::text, lab.c_str());
        }
        if (tx.talking()) {
            float pulse = 0.5f + 0.5f * sinf(now * 0.012f);
            dl->AddCircle(c, s(20 + 4 * pulse), alpha(col::cyan, 0.9f), 32, s(2.5f));
            if (net.status() == lvnet::Client::Status::Connected && vset.rangeIndex < (int)vranges.size()) // até onde sua voz chega
                dl->AddCircle(c, vranges[vset.rangeIndex] * zoom, alpha(col::cyan, 0.35f), 64, s(1.5f));
        }
        glowBlob(dl, c, s(26), col::pink, 0.5f);
        arrow(dl, c, game.me.heading, s(13), col::pink);
        {
            std::string me = net.myName().empty() ? std::string(nameBuf) : net.myName();
            me += " (você)";
            ImVec2 ts = textSize(F.semi, me.c_str());
            text(dl, F.semi, ImVec2(c.x - ts.x / 2, c.y + s(18)), col::text, me.c_str());
        }

        // ---- painel de status
        ImGui::SetNextWindowPos(ImVec2(s(16), s(16)));
        ImGui::SetNextWindowSize(ImVec2(s(330), 0));
        ImGui::Begin("##hud", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_AlwaysAutoResize);
        {
            ImDrawList* w = ImGui::GetWindowDrawList();
            ImVec2 p = ImGui::GetCursorScreenPos();
            textGlow(w, F.logo, p, IM_COL32_WHITE, col::pink, "LEONIDA");
            textGradient(w, F.logo, ImVec2(p.x + textSize(F.logo, "LEONIDA ").x, p.y), col::pink, col::orange, "VI");
            ImGui::Dummy(ImVec2(0, F.logo->FontSize));
            ImGui::PushFont(F.tiny);
            ImGui::TextColored(ImGui::ColorConvertU32ToFloat4(col::cyan), "CLIENTE DE TESTE · SEM O JOGO");
            ImGui::PopFont();
            ImGui::Separator();
            auto st = net.stats();
            ImU32 dot = net.status() == lvnet::Client::Status::Connected ? col::cyan : net.status() == lvnet::Client::Status::Connecting ? col::yellow : col::bad;
            ImVec2 d = ImGui::GetCursorScreenPos();
            w->AddCircleFilled(ImVec2(d.x + s(5), d.y + s(9)), s(4), dot);
            ImGui::SetCursorScreenPos(ImVec2(d.x + s(16), d.y));
            ImGui::PushFont(F.semi);
            ImGui::TextWrapped("%s", net.statusText().c_str());
            ImGui::PopFont();
            if (net.status() == lvnet::Client::Status::Connected) {
                ImGui::TextDisabled("%s", net.motd().c_str());
                if (ImGui::BeginTable("st", 2)) {
                    auto row = [](const char* k, const std::string& v, ImU32 vc = col::text) {
                        ImGui::TableNextRow();
                        ImGui::TableNextColumn();
                        ImGui::TextDisabled("%s", k);
                        ImGui::TableNextColumn();
                        ImGui::TextColored(ImGui::ColorConvertU32ToFloat4(vc), "%s", v.c_str());
                    };
                    row("Você", net.myName() + fmt("  (#%u)", net.myId()));
                    row("Ping", fmt("%d ms", st.rttMs), st.rttMs < 60 ? col::cyan : st.rttMs < 120 ? col::yellow : col::orange);
                    row("Snapshots", fmt("%d/s (servidor %d ticks/s)", st.snapshotsPerSec, net.tickRate()));
                    row("Perda", fmt("%.1f%%", st.lossPct), st.lossPct < 1 ? col::cyan : col::orange);
                    row("Download", fmt("%.0f kbps", st.inKbps));
                    row("Upload", fmt("%.0f kbps", st.outKbps));
                    row("No raio", fmt("%zu jogadores · %zu objetos", game.others.size(), game.world.size()));
                    row("Online", fmt("%d no servidor", st.online));
                    row("Posição", fmt("%.0f, %.0f", game.me.x, game.me.y));
                    {
                        int nv = 0, no = 0, np = 0;
                        for (auto& [id, e] : game.world) (e.kind == lvnet::EntityKind::Vehicle ? nv : e.kind == lvnet::EntityKind::Ped ? np : no)++;
                        row("Mundo", fmt("%d veículos · %d props · %d peds", nv, no, np));
                    }
                    {
                        auto pr = scripts.progress();
                        if (pr.busy)
                            row("Recursos", fmt("baixando %d/%d (%.0f KB)", pr.filesDone, pr.filesTotal, pr.bytesDone / 1024.0), col::yellow);
                        else if (!pr.error.empty())
                            row("Recursos", pr.error, col::bad);
                        else {
                            std::string names;
                            for (auto& n : scripts.running()) names += (names.empty() ? "" : ", ") + n;
                            row("Recursos", names.empty() ? "nenhum" : names, col::cyan);
                        }
                    }
                    if (presence)
                        row("Discord", presence->connected() ? "presença ativa" : "Discord fechado", presence->connected() ? col::cyan : col::muted);
                    ImGui::EndTable();
                }
                if (ImGui::Button("+10 bots perto de mim")) {
                    std::uniform_real_distribution<float> u(-1, 1);
                    for (int i = 0; i < 10; i++) {
                        auto b = std::make_unique<BotPlayer>();
                        b->bot.cx = game.me.x + u(rng) * 120;
                        b->bot.cy = game.me.y + u(rng) * 120;
                        b->bot.radius = 12 + (u(rng) + 1) * 25;
                        b->bot.speed = 5 + (u(rng) + 1) * 8;
                        b->bot.angle = u(rng) * 3.14f;
                        b->net.connect(host, (uint16_t)port, "Bot" + std::to_string(bots.size() + 1), &err);
                        bots.push_back(std::move(b));
                    }
                }
                ImGui::SameLine();
                if (ImGui::Button("Sair")) {
                    net.disconnect();
                    for (auto& b : bots) b->net.disconnect();
                    bots.clear();
                    game.others.clear();
                    game.world.clear();
                    scripts.stopAll();
                }
            }
        }
        ImGui::End();

        // ---- conectar
        if (net.status() != lvnet::Client::Status::Connected && net.status() != lvnet::Client::Status::Connecting) {
            ImGui::SetNextWindowPos(ImVec2(W.x * 0.5f, W.y * 0.5f), 0, ImVec2(0.5f, 0.5f));
            ImGui::SetNextWindowSize(ImVec2(s(420), 0));
            ImGui::Begin("##connect", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_AlwaysAutoResize);
            ImGui::PushFont(F.h2);
            ImGui::Text("Entrar em um servidor");
            ImGui::PopFont();
            ImGui::TextDisabled("Normalmente o launcher abre este cliente já conectado.");
            ImGui::Spacing();
            ImGui::Text("Endereço (IP:porta)");
            ImGui::SetNextItemWidth(-1);
            ImGui::InputText("##host", hostBuf, sizeof hostBuf);
            ImGui::Text("Nome de jogador");
            ImGui::SetNextItemWidth(-1);
            ImGui::InputText("##name", nameBuf, sizeof nameBuf);
            ImGui::Spacing();
            if (ImGui::Button("Conectar", ImVec2(-1, s(40)))) {
                if (parseHostPort(hostBuf, host, port)) net.connect(host, (uint16_t)port, nameBuf, &err);
            }
            if (net.status() == lvnet::Client::Status::Disconnected)
                ImGui::TextColored(ImGui::ColorConvertU32ToFloat4(col::bad), "%s", net.statusText().c_str());
            ImGui::End();
        }

        // ---- jogadores no raio
        if (net.status() == lvnet::Client::Status::Connected) {
            ImGui::SetNextWindowPos(ImVec2(W.x - s(16), s(16)), 0, ImVec2(1, 0));
            ImGui::SetNextWindowSize(ImVec2(s(270), std::min(W.y * 0.55f, s(420))));
            ImGui::Begin("##players", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove);
            ImGui::PushFont(F.semi);
            ImGui::Text("Jogadores no raio (%zu)", game.others.size());
            ImGui::PopFont();
            ImGui::Separator();
            std::vector<std::pair<float, uint16_t>> list;
            for (auto& [id, ps] : game.others) {
                float dx = ps.x - game.me.x, dy = ps.y - game.me.y;
                list.push_back({std::sqrt(dx * dx + dy * dy), id});
            }
            std::sort(list.begin(), list.end());
            for (auto& [dist, id] : list) {
                std::string nm = net.nameOf(id);
                ImVec2 p = ImGui::GetCursorScreenPos();
                ImGui::GetWindowDrawList()->AddCircleFilled(ImVec2(p.x + s(6), p.y + s(9)), s(5), accentFor(nm));
                ImGui::SetCursorScreenPos(ImVec2(p.x + s(18), p.y));
                ImGui::Text("%s", nm.c_str());
                ImGui::SameLine(s(190));
                ImGui::TextDisabled("%.0f m", dist);
            }
            ImGui::End();

            // ---- chat
            ImGui::SetNextWindowPos(ImVec2(s(16), W.y - s(16)), 0, ImVec2(0, 1));
            ImGui::SetNextWindowSize(ImVec2(s(440), s(230)));
            ImGui::Begin("##chat", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove);
            ImGui::BeginChild("log", ImVec2(0, -s(44)));
            for (auto& [cc, t] : game.chat) {
                ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(cc));
                ImGui::TextWrapped("%s", t.c_str());
                ImGui::PopStyleColor();
            }
            if (ImGui::GetScrollY() >= ImGui::GetScrollMaxY() - 4) ImGui::SetScrollHereY(1.f);
            ImGui::EndChild();
            ImGui::SetNextItemWidth(-1);
            if (focusChat) { ImGui::SetKeyboardFocusHere(); focusChat = false; }
            if (ImGui::InputTextWithHint("##say", "Aperte T ou Enter para conversar", chatBuf, sizeof chatBuf, ImGuiInputTextFlags_EnterReturnsTrue)) {
                if (chatBuf[0] == '/' && scripts.runLocalCommand(chatBuf)) {
                    // comando de client_script: roda só aqui
                } else {
                    net.sendChat(chatBuf); // mensagem ou comando do servidor
                }
                chatBuf[0] = 0;
            }
            ImGui::End();
        }

        if (net.status() == lvnet::Client::Status::Connected) { // indicador da voz (estilo pma-voice)
            ImDrawList* fg = ImGui::GetForegroundDrawList();
            std::string t;
            ImU32 c = col::muted;
            bool crossed = false;
            int ri = std::clamp(vset.rangeIndex, 0, (int)vranges.size() - 1);
            if (!vset.enabled) t = "Voz desligada (launcher > Configurações)", crossed = true;
            else if (!serverVoice) t = "Voz desativada neste servidor", crossed = true;
            else if (!audioErr.empty()) t = "Voz: " + audioErr, c = col::bad, crossed = true;
            else if (vset.deafened) t = "Som desativado", c = col::bad, crossed = true;
            else if (vset.micMuted) t = "Microfone desativado", c = col::bad, crossed = true;
            else {
                t = fmt("%s · %.0f m", vrangeNames[ri], vranges[ri]);
                t += vset.pushToTalk ? " · segure " + lvvoice::keyName(vset.pttKey) : " · automático";
                if (vset.rangeKey) t += " · " + lvvoice::keyName(vset.rangeKey) + " troca";
                c = tx.talking() ? col::cyan : col::text;
            }
            ImVec2 ts = textSize(F.semiSmall, t.c_str());
            ImVec2 a(W.x * 0.5f - ts.x * 0.5f - s(30), W.y - s(62)), b(W.x * 0.5f + ts.x * 0.5f + s(14), W.y - s(30));
            fg->AddRectFilled(a, b, IM_COL32(10, 5, 22, 210), s(16));
            fg->AddRect(a, b, tx.talking() ? col::cyan : alpha(col::border, 1.f), s(16), 0, s(tx.talking() ? 2 : 1));
            iconMic(fg, ImVec2(a.x + s(16), (a.y + b.y) * 0.5f), s(16), c, crossed);
            text(fg, F.semiSmall, ImVec2(a.x + s(30), (a.y + b.y - ts.y) * 0.5f), c, t.c_str());
        }
        {
            ImDrawList* fg = ImGui::GetForegroundDrawList();
            for (auto& d : vhost.draws) { // DrawText2D dos scripts (x > 0.5 alinha à direita)
                ImFont* f = d.scale >= 1.4f ? F.h2 : d.scale >= 1.0f ? F.semi : F.sm;
                ImVec2 ts = textSize(f, d.text.c_str());
                ImVec2 at(d.x * W.x - (d.x > 0.5f ? ts.x : 0), d.y * W.y);
                ImU32 c = IM_COL32((d.rgba >> 24) & 255, (d.rgba >> 16) & 255, (d.rgba >> 8) & 255, d.rgba & 255);
                text(fg, f, ImVec2(at.x + 1, at.y + 1), IM_COL32(0, 0, 0, 160), d.text.c_str());
                text(fg, f, at, c, d.text.c_str());
            }
            float ty = s(20);
            while (!vhost.toasts.empty() && vhost.toasts.front().until < now) vhost.toasts.pop_front();
            for (auto& t : vhost.toasts) { // ShowNotification
                ImVec2 ts = textSize(F.semi, t.text.c_str());
                ImVec2 a(W.x * 0.5f - ts.x / 2 - s(16), ty), b(W.x * 0.5f + ts.x / 2 + s(16), ty + ts.y + s(16));
                fg->AddRectFilled(a, b, IM_COL32(16, 8, 34, 235), s(10));
                fg->AddRect(a, b, alpha(col::pink, 0.8f), s(10), 0, s(1.5f));
                text(fg, F.semi, ImVec2(a.x + s(16), a.y + s(8)), col::text, t.text.c_str());
                ty = b.y + s(8);
            }
        }
        std::string hint = "WASD/setas: andar · Shift: correr · roda do mouse: zoom · T: chat · F8: console";
        text(ImGui::GetForegroundDrawList(), F.sm, ImVec2(W.x - textSize(F.sm, hint.c_str()).x - s(16), W.y - s(28)), col::muted, hint.c_str());

        con.draw(W);

        ImGui::Render();
        const float clear[4] = {10 / 255.f, 6 / 255.f, 20 / 255.f, 1};
        g_ctx->OMSetRenderTargets(1, &g_rtv, nullptr);
        g_ctx->ClearRenderTargetView(g_rtv, clear);
        ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
        g_swap->Present(1, 0); // vsync
    }
    scripts.stopAll();
    nui.destroyAll();
    g_nui = nullptr;
    audio.stop();
    game.mixer = nullptr;
    net.disconnect();
    for (auto& b : bots) b->net.disconnect();
    if (linksThread.joinable()) linksThread.join();
    presence.reset();
    ImGui_ImplDX11_Shutdown();
    ImGui_ImplWin32_Shutdown();
    ImGui::DestroyContext();
    return 0;
}
