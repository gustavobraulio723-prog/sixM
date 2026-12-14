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
#include "../net/client.h"
#include "../net/discord.h"
#include "bot.h"

#include <algorithm>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <deque>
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

struct LocalGame : lvnet::IGameAdapter {
    lvnet::PlayerState me;
    std::map<uint16_t, lvnet::PlayerState> others;
    std::deque<std::pair<ImU32, std::string>> chat;
    bool teleport = false;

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
    void onPlayerLeft(uint16_t id) override { others.erase(id); }
    void onChat(uint16_t from, const std::string& name, const std::string& text) override {
        chat.push_back({from == 0xFFFF ? col::yellow : accentFor(name), (from == 0xFFFF ? "" : name + ": ") + text});
        while (chat.size() > 80) chat.pop_front();
    }
    void onDisconnected(const std::string& reason) override { chat.push_back({col::bad, reason}); }
};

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

static LRESULT WINAPI WndProc(HWND h, UINT m, WPARAM w, LPARAM l) {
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
    // argumentos do launcher
    std::string host = "127.0.0.1", name;
    std::string discordId, discordImage = "logo", discordDownload;
    int port = 30120;
    bool autoConnect = false;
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

    lvnet::Client net;
    LocalGame game;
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

        net.update(&game);
        for (auto& b : bots) b->net.update(&b->bot);

        if (net.status() != prevStatus) {
            if (net.status() == lvnet::Client::Status::Connected) {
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
        for (auto& [id, ps] : game.others) {
            auto it = net.players().find(id);
            std::string nm = it == net.players().end() ? "#" + std::to_string(id) : it->second.name;
            ImVec2 p = toScreen(ps.x, ps.y);
            ImU32 ac = accentFor(nm);
            dl->AddCircleFilled(p, s(14), alpha(ac, 0.15f));
            arrow(dl, p, ps.heading, s(10), ac);
            float dx = ps.x - game.me.x, dy = ps.y - game.me.y;
            std::string lab = nm + fmt("  %.0f m", std::sqrt(dx * dx + dy * dy));
            ImVec2 ts = textSize(F.semiSmall, lab.c_str());
            dl->AddRectFilled(ImVec2(p.x - ts.x / 2 - s(6), p.y - s(34)), ImVec2(p.x + ts.x / 2 + s(6), p.y - s(14)), IM_COL32(8, 4, 20, 190), s(6));
            text(dl, F.semiSmall, ImVec2(p.x - ts.x / 2, p.y - s(32)), col::text, lab.c_str());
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
                    row("No raio", fmt("%d jogadores", st.entities));
                    row("Online", fmt("%d no servidor", st.online));
                    row("Posição", fmt("%.0f, %.0f", game.me.x, game.me.y));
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
                net.sendChat(chatBuf);
                chatBuf[0] = 0;
            }
            ImGui::End();
        }

        std::string hint = "WASD/setas: andar · Shift: correr · roda do mouse: zoom · T: chat";
        text(ImGui::GetForegroundDrawList(), F.sm, ImVec2(W.x - textSize(F.sm, hint.c_str()).x - s(16), W.y - s(28)), col::muted, hint.c_str());

        ImGui::Render();
        const float clear[4] = {10 / 255.f, 6 / 255.f, 20 / 255.f, 1};
        g_ctx->OMSetRenderTargets(1, &g_rtv, nullptr);
        g_ctx->ClearRenderTargetView(g_rtv, clear);
        ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
        g_swap->Present(1, 0); // vsync
    }
    net.disconnect();
    for (auto& b : bots) b->net.disconnect();
    if (linksThread.joinable()) linksThread.join();
    presence.reset();
    ImGui_ImplDX11_Shutdown();
    ImGui_ImplWin32_Shutdown();
    ImGui::DestroyContext();
    return 0;
}
