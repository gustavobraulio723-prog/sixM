#include "art.h"

#include <cfloat>
#include <cctype>
#include <imgui_internal.h>

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <algorithm>
#include <cmath>
#include <vector>

#include <d3d11.h>
#include <wincodec.h>

namespace art {

Fonts F;
float S = 1.f;

static constexpr float PI = 3.14159265f;

ImU32 alpha(ImU32 c, float a) {
    int al = (int)(((c >> IM_COL32_A_SHIFT) & 0xFF) * std::clamp(a, 0.f, 1.f));
    return (c & ~IM_COL32_A_MASK) | ((ImU32)al << IM_COL32_A_SHIFT);
}

ImU32 mix(ImU32 a, ImU32 b, float t) {
    t = std::clamp(t, 0.f, 1.f);
    auto ch = [&](int sh) { return (ImU32)(((a >> sh) & 0xFF) + (((int)((b >> sh) & 0xFF) - (int)((a >> sh) & 0xFF)) * t)); };
    return (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0);
}

ImU32 accentFor(const std::string& seed) {
    static const ImU32 pal[] = {col::pink, col::cyan, col::orange, col::purple, col::yellow, IM_COL32(200, 160, 110, 255)};
    unsigned h = 2166136261u;
    for (unsigned char c : seed) h = (h ^ c) * 16777619u;
    h ^= h >> 15;
    h *= 0x2c1b3c6du;
    h ^= h >> 12;
    return pal[h % (sizeof pal / sizeof pal[0])];
}

// ------------------------------------------------------------------ imagem de fundo

static ID3D11ShaderResourceView* g_bg = nullptr;
static int g_bgW = 0, g_bgH = 0;

static ID3D11Device* g_dev = nullptr;

void* loadTexture(const void* data, size_t size, int* outW, int* outH, int maxSide) {
    if (!g_dev || !data || !size || size > 0xFFFFFFFFu) return nullptr;
    IWICImagingFactory* wic = nullptr;
    if (FAILED(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&wic)))) return nullptr;
    IWICStream* stream = nullptr;
    IWICBitmapDecoder* dec = nullptr;
    IWICBitmapFrameDecode* fr = nullptr;
    IWICFormatConverter* conv = nullptr;
    UINT w = 0, h = 0;
    std::vector<unsigned char> px;
    if (SUCCEEDED(wic->CreateStream(&stream)) && SUCCEEDED(stream->InitializeFromMemory((BYTE*)data, (DWORD)size)) &&
        SUCCEEDED(wic->CreateDecoderFromStream(stream, nullptr, WICDecodeMetadataCacheOnDemand, &dec)) &&
        SUCCEEDED(dec->GetFrame(0, &fr)) && SUCCEEDED(wic->CreateFormatConverter(&conv)) &&
        SUCCEEDED(conv->Initialize(fr, GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom)) &&
        SUCCEEDED(conv->GetSize(&w, &h)) && w > 0 && h > 0 && w <= (UINT)maxSide && h <= (UINT)maxSide) {
        px.resize((size_t)w * h * 4);
        if (FAILED(conv->CopyPixels(nullptr, w * 4, (UINT)px.size(), px.data()))) px.clear();
    }
    if (conv) conv->Release();
    if (fr) fr->Release();
    if (dec) dec->Release();
    if (stream) stream->Release();
    wic->Release();
    if (px.empty()) return nullptr;
    D3D11_TEXTURE2D_DESC td{};
    td.Width = w;
    td.Height = h;
    td.MipLevels = 1;
    td.ArraySize = 1;
    td.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    td.SampleDesc.Count = 1;
    td.Usage = D3D11_USAGE_IMMUTABLE;
    td.BindFlags = D3D11_BIND_SHADER_RESOURCE;
    D3D11_SUBRESOURCE_DATA sd{px.data(), w * 4, 0};
    ID3D11Texture2D* tex = nullptr;
    if (FAILED(g_dev->CreateTexture2D(&td, &sd, &tex))) return nullptr;
    ID3D11ShaderResourceView* srv = nullptr;
    if (FAILED(g_dev->CreateShaderResourceView(tex, nullptr, &srv))) srv = nullptr;
    tex->Release();
    if (srv) { *outW = (int)w; *outH = (int)h; }
    return srv;
}

void freeTexture(void* t) {
    if (t) ((ID3D11ShaderResourceView*)t)->Release();
}

static ID3D11ShaderResourceView* g_logo = nullptr;
static int g_logoW = 0, g_logoH = 0;

static void loadLogo() { // recurso 111: logotipo multiSIX (PNG com transparência, design/ouro/logo)
    HRSRC r = FindResourceW(nullptr, MAKEINTRESOURCEW(111), (LPCWSTR)RT_RCDATA);
    if (!g_dev || !r || g_logo) return;
    HGLOBAL g = LoadResource(nullptr, r);
    DWORD size = SizeofResource(nullptr, r);
    void* data = g ? LockResource(g) : nullptr;
    if (data && size) g_logo = (ID3D11ShaderResourceView*)loadTexture(data, size, &g_logoW, &g_logoH, 2048);
}

float logoImageWidth(float h) { return g_logo ? h * g_logoW / std::max(g_logoH, 1) : 0.f; }

bool drawLogoImage(ImDrawList* dl, ImVec2 p, float h, float a) {
    if (!g_logo) return false;
    dl->AddImage((ImTextureID)(intptr_t)g_logo, p, ImVec2(p.x + logoImageWidth(h), p.y + h), ImVec2(0, 0), ImVec2(1, 1),
                 IM_COL32(255, 255, 255, (int)(255 * a)));
    return true;
}

void loadBackground(void* devPtr) {
    g_dev = (ID3D11Device*)devPtr;
    loadLogo();
    HRSRC r = FindResourceW(nullptr, MAKEINTRESOURCEW(110), (LPCWSTR)RT_RCDATA);
    if (!g_dev || !r) return;
    HGLOBAL g = LoadResource(nullptr, r);
    DWORD size = SizeofResource(nullptr, r);
    void* data = g ? LockResource(g) : nullptr;
    if (!data || !size) return;
    int w = 0, h = 0;
    void* t = loadTexture(data, size, &w, &h, 8192);
    if (!t) return;
    if (g_bg) g_bg->Release();
    g_bg = (ID3D11ShaderResourceView*)t;
    g_bgW = w;
    g_bgH = h;
}

static void coverUv(float aw, float ah, int iw, int ih, float focusY, ImVec2& uv0, ImVec2& uv1) {
    float ia = (float)iw / std::max(ih, 1), ra = aw / std::max(ah, 1.f);
    uv0 = ImVec2(0, 0);
    uv1 = ImVec2(1, 1);
    if (ra > ia) { float vh = ia / ra; uv0.y = (1 - vh) * focusY; uv1.y = uv0.y + vh; }
    else { float uw = ra / ia; uv0.x = (1 - uw) * 0.5f; uv1.x = uv0.x + uw; }
}

void drawImageCover(ImDrawList* dl, void* tex, int w, int h, ImVec2 a, ImVec2 b, float focusY) {
    if (!tex) { drawBackground(dl, a, b, focusY); return; }
    ImVec2 uv0, uv1;
    coverUv(b.x - a.x, b.y - a.y, w, h, focusY, uv0, uv1);
    dl->AddImage((ImTextureID)(intptr_t)tex, a, b, uv0, uv1);
}

void drawBackground(ImDrawList* dl, ImVec2 a, ImVec2 b, float focusY, float rounding, ImDrawFlags flags) {
    if (!g_bg) { dl->AddRectFilled(a, b, col::bg, rounding, flags); return; }
    // "cover": preenche a área inteira cortando o que sobra da imagem
    float aw = b.x - a.x, ah = b.y - a.y, ia = (float)g_bgW / g_bgH, ra = aw / std::max(ah, 1.f);
    ImVec2 uv0(0, 0), uv1(1, 1);
    if (ra > ia) { float vh = ia / ra; uv0.y = (1 - vh) * focusY; uv1.y = uv0.y + vh; }
    else { float uw = ra / ia; uv0.x = (1 - uw) * 0.5f; uv1.x = uv0.x + uw; }
    dl->AddImageRounded((ImTextureID)(intptr_t)g_bg, a, b, uv0, uv1, IM_COL32_WHITE, rounding, flags);
}

// ------------------------------------------------------------------ fontes

static void* resource(int id, int* size) {
    HRSRC r = FindResourceW(nullptr, MAKEINTRESOURCEW(id), (LPCWSTR)RT_RCDATA);
    if (!r) return nullptr;
    HGLOBAL g = LoadResource(nullptr, r);
    *size = (int)SizeofResource(nullptr, r);
    return g ? LockResource(g) : nullptr;
}

void buildFonts(float scale) {
    S = scale;
    ImGuiIO& io = ImGui::GetIO();
    io.Fonts->Clear();
    static const ImWchar ranges[] = {0x0020, 0x00FF, 0x2013, 0x2014, 0x2018, 0x201D, 0x2022, 0x2022,
                                     0x2026, 0x2026, 0x2190, 0x2193, 0};
    auto add = [&](int id, float px) -> ImFont* {
        int size = 0;
        void* data = resource(id, &size);
        if (!data) {
            ImFontConfig c;
            c.SizePixels = px * scale;
            return io.Fonts->AddFontDefault(&c);
        }
        ImFontConfig c;
        c.FontDataOwnedByAtlas = false;
        c.OversampleH = 2;
        c.OversampleV = 1;
        c.PixelSnapH = false;
        return io.Fonts->AddFontFromMemoryTTF(data, size, px * scale, &c, ranges);
    };
    // 101-103: Barlow; 104: Barlow Condensed Bold; 105: Barlow Condensed SemiBold (res/app.rc)
    enum { REGULAR = 101, SEMIBOLD = 102, BOLD = 103, BLACKITALIC = 104, CONDSEMI = 105 };
    F.body = add(REGULAR, 15);
    F.sm = add(REGULAR, 13);
    F.semi = add(SEMIBOLD, 15);
    F.semiSmall = add(SEMIBOLD, 13);
    F.tiny = add(SEMIBOLD, 11);
    F.h2 = add(BOLD, 18);
    F.h1 = add(BOLD, 26);
    F.tile = add(BOLD, 22);
    F.logo = add(BLACKITALIC, 24);
    F.hero = add(BLACKITALIC, 54);
    F.cond = add(CONDSEMI, 17);
    F.condMd = add(BLACKITALIC, 19);
    F.condLg = add(BLACKITALIC, 27);
    F.condXl = add(BLACKITALIC, 42);
    F.condHuge = add(BLACKITALIC, 92);
    io.FontDefault = F.body;
}

// Degradê linear nos vértices já desenhados (cor e transparência), respeitando a suavização das bordas.
static void shade(ImDrawList* dl, int v0, ImVec2 p0, ImVec2 p1, ImU32 c0, ImU32 c1) {
    ImVec2 d(p1.x - p0.x, p1.y - p0.y);
    float len2 = d.x * d.x + d.y * d.y;
    for (int i = v0; i < dl->VtxBuffer.Size; i++) {
        ImDrawVert& v = dl->VtxBuffer[i];
        float t = len2 > 0 ? std::clamp(((v.pos.x - p0.x) * d.x + (v.pos.y - p0.y) * d.y) / len2, 0.f, 1.f) : 0.f;
        ImU32 c = mix(c0, c1, t);
        unsigned a = ((c >> IM_COL32_A_SHIFT) & 0xFF) * ((v.col >> IM_COL32_A_SHIFT) & 0xFF) / 255;
        v.col = (c & ~IM_COL32_A_MASK) | (a << IM_COL32_A_SHIFT);
    }
}

// ------------------------------------------------------------------ texto

ImVec2 textSize(ImFont* f, const char* t, float wrap) { return f->CalcTextSizeA(f->FontSize, FLT_MAX, wrap, t); }

void text(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c, const char* t, float wrap) {
    dl->AddText(f, f->FontSize, ImVec2(IM_ROUND(p.x), IM_ROUND(p.y)), c, t, nullptr, wrap);
}

void textCentered(ImDrawList* dl, ImFont* f, ImVec2 a, ImVec2 b, ImU32 c, const char* t) {
    ImVec2 sz = textSize(f, t);
    text(dl, f, ImVec2((a.x + b.x - sz.x) * 0.5f, (a.y + b.y - sz.y) * 0.5f), c, t);
}

float textSpacedWidth(ImFont* f, const char* t, float spacing) {
    float w = 0;
    for (const char* p = t; *p;) {
        unsigned int ch;
        p += ImTextCharFromUtf8(&ch, p, nullptr);
        w += f->GetCharAdvance((ImWchar)ch) + spacing;
    }
    return w > 0 ? w - spacing : 0;
}

void textSpaced(ImDrawList* dl, ImFont* f, ImVec2 pos, ImU32 c, const char* t, float spacing) {
    float x = IM_ROUND(pos.x);
    for (const char* p = t; *p;) {
        unsigned int ch;
        const char* start = p;
        p += ImTextCharFromUtf8(&ch, p, nullptr);
        dl->AddText(f, f->FontSize, ImVec2(x, IM_ROUND(pos.y)), c, start, p);
        x += f->GetCharAdvance((ImWchar)ch) + spacing;
    }
}

std::string ellipsize(ImFont* f, const std::string& t, float maxW) {
    if (textSize(f, t.c_str()).x <= maxW) return t;
    std::string s = t;
    while (!s.empty()) {
        // remove o último caractere UTF-8
        size_t i = s.size() - 1;
        while (i > 0 && ((unsigned char)s[i] & 0xC0) == 0x80) i--;
        s.resize(i);
        std::string cand = s + "…";
        if (textSize(f, cand.c_str()).x <= maxW) return cand;
    }
    return "…";
}

void textGradient(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c0, ImU32 c1, const char* t) {
    int v0 = dl->VtxBuffer.Size;
    text(dl, f, p, IM_COL32_WHITE, t);
    ImVec2 sz = textSize(f, t);
    shade(dl, v0, p, ImVec2(p.x + sz.x, p.y + sz.y * 0.4f), c0, c1);
}

void textGlow(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c, ImU32 glow, const char* t) {
    const float o = s(1.5f);
    for (int i = 0; i < 8; i++) {
        float a = i * PI / 4;
        text(dl, f, ImVec2(p.x + cosf(a) * o * 1.6f, p.y + sinf(a) * o * 1.6f), alpha(glow, 0.12f), t);
    }
    text(dl, f, ImVec2(p.x + o, p.y + o), alpha(glow, 0.55f), t);
    text(dl, f, p, c, t);
}

// ------------------------------------------------------------------ formas

void gradRect(ImDrawList* dl, ImVec2 a, ImVec2 b, ImU32 c0, ImU32 c1, float r, bool horizontal, ImDrawFlags flags) {
    int v0 = dl->VtxBuffer.Size;
    dl->AddRectFilled(a, b, IM_COL32_WHITE, r, flags);
    shade(dl, v0, a, horizontal ? ImVec2(b.x, a.y) : ImVec2(a.x, b.y), c0, c1);
}

void glowRect(ImDrawList* dl, ImVec2 a, ImVec2 b, ImU32 c, float r, float strength) {
    if (strength <= 0.01f) return;
    for (int i = 6; i >= 1; i--) {
        float e = s(2.5f) * i;
        dl->AddRectFilled(ImVec2(a.x - e, a.y - e + s(3)), ImVec2(b.x + e, b.y + e + s(3)), alpha(c, 0.045f * strength), r + e);
    }
}

void glowBlob(ImDrawList* dl, ImVec2 c, float r, ImU32 col, float maxAlpha) {
    const int n = 18;
    for (int i = 0; i < n; i++) {
        float t = (float)i / n;
        dl->AddCircleFilled(c, r * (1.f - t), alpha(col, maxAlpha / n), 64);
    }
}

void roundMask(ImDrawList* dl, ImVec2 a, ImVec2 b, float r, ImU32 maskCol, ImU32 borderCol, bool top, bool bottom) {
    ImDrawListFlags saved = dl->Flags;
    dl->Flags &= ~ImDrawListFlags_AntiAliasedFill;
    struct C { ImVec2 corner, center; float a0, a1; } cs[4] = {
        {a, ImVec2(a.x + r, a.y + r), PI * 1.5f, PI},
        {ImVec2(b.x, a.y), ImVec2(b.x - r, a.y + r), PI * 1.5f, PI * 2.f},
        {b, ImVec2(b.x - r, b.y - r), 0.f, PI * 0.5f},
        {ImVec2(a.x, b.y), ImVec2(a.x + r, b.y - r), PI, PI * 0.5f},
    };
    for (int i = 0; i < 4; i++) {
        auto& c = cs[i];
        if ((i < 2 && !top) || (i >= 2 && !bottom)) continue;
        dl->PathLineTo(c.corner);
        dl->PathArcTo(c.center, r, c.a0, c.a1, 12);
        dl->PathFillConvex(maskCol);
    }
    dl->Flags = saved;
    ImDrawFlags fl = (top ? ImDrawFlags_RoundCornersTop : 0) | (bottom ? ImDrawFlags_RoundCornersBottom : 0);
    if (borderCol) dl->AddRect(a, b, borderCol, r, fl ? fl : ImDrawFlags_RoundCornersNone, s(1.f));
}

// ------------------------------------------------------------------ cenas

namespace {
struct Rng {
    unsigned s;
    float next() {
        s = s * 1664525u + 1013904223u;
        return (s >> 8) / 16777216.f;
    }
};

void palm(ImDrawList* dl, ImVec2 base, float hgt, float lean, ImU32 c) {
    ImVec2 top(base.x + lean * hgt, base.y - hgt);
    dl->AddBezierCubic(base, ImVec2(base.x + lean * hgt * 0.05f, base.y - hgt * 0.4f),
                       ImVec2(base.x + lean * hgt * 0.7f, base.y - hgt * 0.75f), top, c, hgt * 0.04f, 20);
    const float angs[] = {-172, -150, -128, -100, -78, -52, -28, -8};
    for (float deg : angs) {
        float a = deg * PI / 180.f;
        float len = hgt * (deg < -90 && deg > -110 ? 0.30f : 0.44f);
        ImVec2 d(cosf(a), sinf(a));
        float droop = len * 0.55f * fabsf(cosf(a));
        ImVec2 end(top.x + d.x * len, top.y + d.y * len * 0.55f + droop);
        ImVec2 ctl(top.x + d.x * len * 0.55f, top.y + d.y * len * 0.55f - len * 0.18f);
        dl->AddBezierQuadratic(top, ctl, end, c, hgt * 0.032f, 16);
        dl->AddBezierQuadratic(top, ImVec2(ctl.x, ctl.y + hgt * 0.02f), ImVec2(end.x, end.y + hgt * 0.015f), c, hgt * 0.02f, 16);
    }
    dl->AddCircleFilled(top, hgt * 0.035f, c);
}
} // namespace

void viceScene(ImDrawList* dl, ImVec2 a, ImVec2 b, unsigned seed, bool palms, bool grid) {
    float w = b.x - a.x, h = b.y - a.y;
    if (w < 4 || h < 4) return;
    Rng rng{seed * 2654435761u + 7};
    dl->PushClipRect(a, b, true);
    float horizon = IM_ROUND(a.y + h * 0.72f);

    // céu
    const ImU32 c0 = IM_COL32(10, 8, 6, 255), c1 = IM_COL32(40, 28, 16, 255), c2 = IM_COL32(124, 86, 38, 255),
                c3 = IM_COL32(233, 190, 110, 255);
    float y1 = a.y + h * 0.34f, y2 = horizon - h * 0.12f;
    dl->AddRectFilledMultiColor(a, ImVec2(b.x, y1), c0, c0, c1, c1);
    dl->AddRectFilledMultiColor(ImVec2(a.x, y1), ImVec2(b.x, y2), c1, c1, c2, c2);
    dl->AddRectFilledMultiColor(ImVec2(a.x, y2), ImVec2(b.x, horizon + 1), c2, c2, c3, c3);

    // estrelas
    for (int i = 0; i < 70; i++) {
        ImVec2 p(a.x + rng.next() * w, a.y + rng.next() * h * 0.45f);
        dl->AddCircleFilled(p, s(0.5f + rng.next() * 0.9f), IM_COL32(250, 240, 220, (int)(60 + rng.next() * 170)), 6);
    }

    // sol listrado
    float R = std::min(h * 0.40f, w * 0.20f);
    float cx = a.x + w * (0.62f + rng.next() * 0.12f), cy = horizon - R * 0.28f;
    glowBlob(dl, ImVec2(cx, cy), R * 2.3f, col::pink, 0.55f);
    glowBlob(dl, ImVec2(cx, cy), R * 1.45f, col::orange, 0.35f);
    float stripeStart = cy - R * 0.05f, period = std::max(R * 0.17f, 4.f);
    for (float y = IM_FLOOR(cy - R); y < horizon; y += 1.f) {
        float dy = y + 0.5f - cy;
        if (fabsf(dy) >= R) continue;
        if (y > stripeStart) {
            float k = (y - stripeStart) / (horizon - stripeStart + 1);
            float ph = fmodf(y - stripeStart, period) / period;
            if (ph < 0.10f + 0.55f * k) continue;
        }
        float half = sqrtf(R * R - dy * dy);
        float t = (y - (cy - R)) / (2 * R);
        ImU32 c = t < 0.5f ? mix(col::yellow, col::orange, t * 2) : mix(col::orange, col::pink, (t - 0.5f) * 2);
        dl->AddRectFilled(ImVec2(cx - half, y), ImVec2(cx + half, y + 1.f), c);
    }

    // skyline
    float x = a.x - s(10);
    while (x < b.x) {
        float bw = s(12 + rng.next() * 34);
        float tall = rng.next();
        float bh = h * (0.04f + tall * tall * 0.26f);
        if (fabsf(x - cx) < R * 0.9f) bh *= 0.6f;
        ImU32 bc = IM_COL32(20, 16, 12, 255);
        dl->AddRectFilled(ImVec2(x, horizon - bh), ImVec2(x + bw, horizon + 1), bc);
        if (tall > 0.75f) dl->AddRectFilled(ImVec2(x + bw * 0.4f, horizon - bh - s(10)), ImVec2(x + bw * 0.5f, horizon - bh), bc);
        for (float wy = horizon - bh + s(5); wy < horizon - s(4); wy += s(6))
            for (float wx = x + s(3); wx < x + bw - s(3); wx += s(5))
                if (rng.next() < 0.16f) {
                    ImU32 wc = rng.next() < 0.7f ? IM_COL32(255, 210, 130, 150) : IM_COL32(243, 223, 174, 120);
                    dl->AddRectFilled(ImVec2(wx, wy), ImVec2(wx + s(1.6f), wy + s(2.2f)), wc);
                }
        x += bw + s(1 + rng.next() * 4);
    }

    // chão + grade neon
    dl->AddRectFilledMultiColor(ImVec2(a.x, horizon), b, IM_COL32(24, 19, 13, 255), IM_COL32(24, 19, 13, 255),
                                IM_COL32(8, 6, 5, 255), IM_COL32(8, 6, 5, 255));
    if (grid) {
        for (int i = -40; i <= 40; i++) {
            float xb = cx + i * w * 0.07f;
            dl->AddLine(ImVec2(cx + i * w * 0.006f, horizon), ImVec2(xb, b.y), alpha(col::cyan, 0.28f), s(1.f));
        }
        float d = s(2.5f);
        for (float y = horizon + d; y < b.y; d *= 1.35f, y += d) {
            float k = std::min(1.f, (y - horizon) / (h * 0.15f));
            dl->AddLine(ImVec2(a.x, y), ImVec2(b.x, y), alpha(col::cyan, 0.08f + 0.25f * k), s(1.f));
        }
    }
    dl->AddRectFilled(ImVec2(a.x, horizon - s(1)), ImVec2(b.x, horizon + s(1)), alpha(col::pink, 0.85f));
    dl->AddRectFilledMultiColor(ImVec2(a.x, horizon - s(8)), ImVec2(b.x, horizon), alpha(col::pink, 0.f),
                                alpha(col::pink, 0.f), alpha(col::pink, 0.25f), alpha(col::pink, 0.25f));

    if (palms) {
        ImU32 pc = IM_COL32(6, 5, 4, 255);
        palm(dl, ImVec2(a.x + w * 0.05f, b.y + h * 0.05f), h * 0.95f, 0.20f, pc);
        palm(dl, ImVec2(a.x + w * 0.15f, b.y + h * 0.03f), h * 0.66f, -0.12f, pc);
        palm(dl, ImVec2(b.x - w * 0.04f, b.y + h * 0.05f), h * 0.85f, -0.22f, pc);
    }
    dl->PopClipRect();
}

void serverTile(ImDrawList* dl, ImVec2 a, ImVec2 b, const std::string& name, float r, ImFont* f) {
    ImU32 acc = accentFor(name);
    int v0 = dl->VtxBuffer.Size;
    dl->AddRectFilled(a, b, IM_COL32_WHITE, r);
    shade(dl, v0, a, b, mix(acc, IM_COL32_WHITE, 0.12f), mix(acc, col::bg, 0.42f));
    dl->PushClipRect(a, b, true);
    float w = b.x - a.x;
    for (float k = -w; k < w * 2; k += w * 0.22f)
        dl->AddLine(ImVec2(a.x + k, b.y), ImVec2(a.x + k + w, a.y), IM_COL32(255, 255, 255, 18), w * 0.06f);
    dl->PopClipRect();
    char init[8] = "?";
    for (unsigned char c : name)
        if (isalnum(c)) { init[0] = (char)toupper(c); break; }
    ImVec2 ts = textSize(f, init);
    text(dl, f, ImVec2((a.x + b.x - ts.x) * 0.5f + s(1), (a.y + b.y - ts.y) * 0.5f + s(1)), IM_COL32(0, 0, 0, 90), init);
    text(dl, f, ImVec2((a.x + b.x - ts.x) * 0.5f, (a.y + b.y - ts.y) * 0.5f), IM_COL32_WHITE, init);
}

// ------------------------------------------------------------------ ícones

void iconHome(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float t = z * 0.11f;
    ImVec2 p[] = {{c.x - z * 0.38f, c.y - z * 0.02f}, {c.x, c.y - z * 0.4f}, {c.x + z * 0.38f, c.y - z * 0.02f}};
    dl->AddPolyline(p, 3, col, 0, t);
    dl->AddRect(ImVec2(c.x - z * 0.27f, c.y - z * 0.08f), ImVec2(c.x + z * 0.27f, c.y + z * 0.38f), col, z * 0.04f, 0, t);
    dl->AddRectFilled(ImVec2(c.x - z * 0.07f, c.y + z * 0.12f), ImVec2(c.x + z * 0.07f, c.y + z * 0.38f), col);
}

void iconServers(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    for (int i = 0; i < 3; i++) {
        float y = c.y - z * 0.32f + i * z * 0.24f;
        dl->AddRect(ImVec2(c.x - z * 0.38f, y), ImVec2(c.x + z * 0.38f, y + z * 0.18f), col, z * 0.05f, 0, z * 0.09f);
        dl->AddCircleFilled(ImVec2(c.x + z * 0.24f, y + z * 0.09f), z * 0.035f, col);
    }
}

void iconGear(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    for (int i = 0; i < 8; i++) {
        float a = i * PI / 4;
        dl->AddLine(ImVec2(c.x + cosf(a) * z * 0.22f, c.y + sinf(a) * z * 0.22f),
                    ImVec2(c.x + cosf(a) * z * 0.42f, c.y + sinf(a) * z * 0.42f), col, z * 0.15f);
    }
    dl->AddCircle(c, z * 0.27f, col, 24, z * 0.13f);
}

void iconSearch(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    ImVec2 o(c.x - z * 0.08f, c.y - z * 0.08f);
    dl->AddCircle(o, z * 0.26f, col, 24, z * 0.1f);
    dl->AddLine(ImVec2(o.x + z * 0.19f, o.y + z * 0.19f), ImVec2(c.x + z * 0.38f, c.y + z * 0.38f), col, z * 0.12f);
}

void iconStar(ImDrawList* dl, ImVec2 c, float z, ImU32 col, bool filled) {
    ImVec2 pts[10];
    for (int i = 0; i < 10; i++) {
        float a = -PI / 2 + i * PI / 5;
        float r = (i % 2 == 0) ? z * 0.48f : z * 0.2f;
        pts[i] = ImVec2(c.x + cosf(a) * r, c.y + sinf(a) * r + z * 0.04f);
    }
    if (filled) dl->AddConcavePolyFilled(pts, 10, col);
    else dl->AddPolyline(pts, 10, col, ImDrawFlags_Closed, z * 0.08f);
}

void iconPlay(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    dl->AddTriangleFilled(ImVec2(c.x - z * 0.28f, c.y - z * 0.38f), ImVec2(c.x + z * 0.38f, c.y),
                          ImVec2(c.x - z * 0.28f, c.y + z * 0.38f), col);
}

void iconUsers(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    dl->AddCircleFilled(ImVec2(c.x, c.y - z * 0.18f), z * 0.18f, col, 16);
    dl->PathArcTo(ImVec2(c.x, c.y + z * 0.42f), z * 0.33f, PI, PI * 2, 16);
    dl->PathFillConvex(col);
}

void iconMic(ImDrawList* dl, ImVec2 c, float z, ImU32 col, bool crossed) {
    float w = z * 0.17f, top = c.y - z * 0.45f, bot = c.y + z * 0.08f;
    dl->AddRectFilled(ImVec2(c.x - w, top), ImVec2(c.x + w, bot), col, w);
    dl->PathArcTo(ImVec2(c.x, c.y - z * 0.02f), z * 0.3f, 0, PI, 16);
    dl->PathStroke(col, 0, z * 0.08f);
    dl->AddLine(ImVec2(c.x, c.y + z * 0.28f), ImVec2(c.x, c.y + z * 0.44f), col, z * 0.08f);
    dl->AddLine(ImVec2(c.x - z * 0.18f, c.y + z * 0.45f), ImVec2(c.x + z * 0.18f, c.y + z * 0.45f), col, z * 0.08f);
    if (crossed) dl->AddLine(ImVec2(c.x - z * 0.42f, c.y - z * 0.42f), ImVec2(c.x + z * 0.42f, c.y + z * 0.42f), col, z * 0.1f);
}

void iconSpeaker(ImDrawList* dl, ImVec2 c, float z, ImU32 col, bool crossed) {
    ImVec2 p[6] = {ImVec2(c.x - z * 0.45f, c.y - z * 0.14f), ImVec2(c.x - z * 0.22f, c.y - z * 0.14f), ImVec2(c.x + z * 0.05f, c.y - z * 0.4f),
                   ImVec2(c.x + z * 0.05f, c.y + z * 0.4f), ImVec2(c.x - z * 0.22f, c.y + z * 0.14f), ImVec2(c.x - z * 0.45f, c.y + z * 0.14f)};
    dl->AddConcavePolyFilled(p, 6, col);
    if (crossed) {
        dl->AddLine(ImVec2(c.x + z * 0.18f, c.y - z * 0.16f), ImVec2(c.x + z * 0.46f, c.y + z * 0.16f), col, z * 0.09f);
        dl->AddLine(ImVec2(c.x + z * 0.46f, c.y - z * 0.16f), ImVec2(c.x + z * 0.18f, c.y + z * 0.16f), col, z * 0.09f);
    } else {
        dl->PathArcTo(c, z * 0.3f, -PI * 0.28f, PI * 0.28f, 10);
        dl->PathStroke(col, 0, z * 0.07f);
        dl->PathArcTo(c, z * 0.46f, -PI * 0.3f, PI * 0.3f, 12);
        dl->PathStroke(col, 0, z * 0.07f);
    }
}

void iconSignal(ImDrawList* dl, ImVec2 c, float z, int level, ImU32 col) {
    float bw = z * 0.17f, gap = z * 0.08f, x = c.x - (bw * 4 + gap * 3) / 2, base = c.y + z * 0.4f;
    for (int i = 0; i < 4; i++) {
        float hh = z * (0.25f + 0.18f * i);
        dl->AddRectFilled(ImVec2(x, base - hh), ImVec2(x + bw, base), i < level ? col : alpha(col::dim, 0.6f), z * 0.03f);
        x += bw + gap;
    }
}

void iconFolder(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float t = z * 0.09f;
    dl->AddRect(ImVec2(c.x - z * 0.4f, c.y - z * 0.22f), ImVec2(c.x + z * 0.4f, c.y + z * 0.32f), col, z * 0.06f, 0, t);
    dl->AddRectFilled(ImVec2(c.x - z * 0.4f, c.y - z * 0.34f), ImVec2(c.x - z * 0.05f, c.y - z * 0.2f), col, z * 0.04f);
}

void iconCopy(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float t = z * 0.09f;
    dl->AddRect(ImVec2(c.x - z * 0.32f, c.y - z * 0.32f), ImVec2(c.x + z * 0.12f, c.y + z * 0.12f), col, z * 0.06f, 0, t);
    dl->AddRect(ImVec2(c.x - z * 0.1f, c.y - z * 0.1f), ImVec2(c.x + z * 0.34f, c.y + z * 0.34f), col, z * 0.06f, 0, t);
}

void iconCheck(ImDrawList* dl, ImVec2 c, float z, ImU32 col, float thick) {
    ImVec2 p[] = {{c.x - z * 0.32f, c.y + z * 0.02f}, {c.x - z * 0.08f, c.y + z * 0.26f}, {c.x + z * 0.34f, c.y - z * 0.24f}};
    dl->AddPolyline(p, 3, col, 0, thick * S);
}

void iconWarn(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    ImVec2 p[] = {{c.x, c.y - z * 0.4f}, {c.x + z * 0.44f, c.y + z * 0.36f}, {c.x - z * 0.44f, c.y + z * 0.36f}};
    dl->AddPolyline(p, 3, col, ImDrawFlags_Closed, z * 0.09f);
    dl->AddLine(ImVec2(c.x, c.y - z * 0.12f), ImVec2(c.x, c.y + z * 0.1f), col, z * 0.1f);
    dl->AddCircleFilled(ImVec2(c.x, c.y + z * 0.23f), z * 0.055f, col);
}

void iconClose(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float r = z * 0.32f, t = std::max(1.f, z * 0.09f);
    dl->AddLine(ImVec2(c.x - r, c.y - r), ImVec2(c.x + r, c.y + r), col, t);
    dl->AddLine(ImVec2(c.x + r, c.y - r), ImVec2(c.x - r, c.y + r), col, t);
}

void iconMin(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    dl->AddLine(ImVec2(c.x - z * 0.32f, c.y), ImVec2(c.x + z * 0.32f, c.y), col, std::max(1.f, z * 0.08f));
}

void iconMax(ImDrawList* dl, ImVec2 c, float z, ImU32 col, bool restore) {
    float r = z * 0.3f, t = std::max(1.f, z * 0.08f);
    if (!restore) {
        dl->AddRect(ImVec2(c.x - r, c.y - r), ImVec2(c.x + r, c.y + r), col, z * 0.04f, 0, t);
    } else {
        dl->AddRect(ImVec2(c.x - r, c.y - r * 0.6f), ImVec2(c.x + r * 0.6f, c.y + r), col, z * 0.04f, 0, t);
        dl->AddLine(ImVec2(c.x - r * 0.6f, c.y - r), ImVec2(c.x + r, c.y - r), col, t);
        dl->AddLine(ImVec2(c.x + r, c.y - r), ImVec2(c.x + r, c.y + r * 0.6f), col, t);
    }
}

void iconRefresh(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    dl->PathArcTo(c, z * 0.3f, -PI * 0.35f, PI * 1.35f, 24);
    dl->PathStroke(col, 0, z * 0.1f);
    ImVec2 tip(c.x + cosf(-PI * 0.35f) * z * 0.3f, c.y + sinf(-PI * 0.35f) * z * 0.3f);
    dl->AddTriangleFilled(ImVec2(tip.x - z * 0.18f, tip.y - z * 0.1f), ImVec2(tip.x + z * 0.12f, tip.y - z * 0.16f),
                          ImVec2(tip.x + z * 0.02f, tip.y + z * 0.16f), col);
}

void iconDownload(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float t = z * 0.1f;
    dl->AddLine(ImVec2(c.x, c.y - z * 0.38f), ImVec2(c.x, c.y + z * 0.12f), col, t);
    ImVec2 p[] = {{c.x - z * 0.22f, c.y - z * 0.06f}, {c.x, c.y + z * 0.16f}, {c.x + z * 0.22f, c.y - z * 0.06f}};
    dl->AddPolyline(p, 3, col, 0, t);
    dl->AddLine(ImVec2(c.x - z * 0.36f, c.y + z * 0.38f), ImVec2(c.x + z * 0.36f, c.y + z * 0.38f), col, t);
}

void iconShield(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    ImVec2 p[] = {{c.x, c.y - z * 0.42f}, {c.x + z * 0.36f, c.y - z * 0.28f}, {c.x + z * 0.32f, c.y + z * 0.08f},
                  {c.x, c.y + z * 0.42f}, {c.x - z * 0.32f, c.y + z * 0.08f}, {c.x - z * 0.36f, c.y - z * 0.28f}};
    dl->AddPolyline(p, 6, col, ImDrawFlags_Closed, z * 0.09f);
    iconCheck(dl, ImVec2(c.x, c.y), z * 0.55f, col, 2.f);
}

void iconArrowRight(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float t = z * 0.1f;
    dl->AddLine(ImVec2(c.x - z * 0.32f, c.y), ImVec2(c.x + z * 0.3f, c.y), col, t);
    ImVec2 p[] = {{c.x + z * 0.06f, c.y - z * 0.24f}, {c.x + z * 0.32f, c.y}, {c.x + z * 0.06f, c.y + z * 0.24f}};
    dl->AddPolyline(p, 3, col, 0, t);
}

void iconChevronDown(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    ImVec2 p[] = {{c.x - z * 0.25f, c.y - z * 0.1f}, {c.x, c.y + z * 0.15f}, {c.x + z * 0.25f, c.y - z * 0.1f}};
    dl->AddPolyline(p, 3, col, 0, z * 0.1f);
}

void iconLink(ImDrawList* dl, ImVec2 c, float z, ImU32 col) {
    float t = z * 0.09f;
    dl->AddRect(ImVec2(c.x - z * 0.42f, c.y - z * 0.14f), ImVec2(c.x + z * 0.04f, c.y + z * 0.14f), col, z * 0.14f, 0, t);
    dl->AddRect(ImVec2(c.x - z * 0.04f, c.y - z * 0.14f), ImVec2(c.x + z * 0.42f, c.y + z * 0.14f), col, z * 0.14f, 0, t);
}

} // namespace art
