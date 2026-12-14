#pragma once
// Visual "Vice City": paleta, fontes, ícones vetoriais e a arte de pôr do sol.
#include <imgui.h>
#include <string>

namespace art {

namespace col {
constexpr ImU32 bg = IM_COL32(10, 6, 20, 255);
constexpr ImU32 bar = IM_COL32(14, 9, 28, 255);
constexpr ImU32 panel = IM_COL32(20, 13, 38, 255);
constexpr ImU32 panel2 = IM_COL32(28, 19, 52, 255);
constexpr ImU32 hover = IM_COL32(38, 26, 68, 255);
constexpr ImU32 border = IM_COL32(50, 35, 86, 255);
constexpr ImU32 text = IM_COL32(246, 240, 255, 255);
constexpr ImU32 muted = IM_COL32(160, 144, 196, 255);
constexpr ImU32 dim = IM_COL32(104, 90, 140, 255);
constexpr ImU32 pink = IM_COL32(255, 46, 147, 255);
constexpr ImU32 cyan = IM_COL32(0, 229, 255, 255);
constexpr ImU32 orange = IM_COL32(255, 140, 66, 255);
constexpr ImU32 yellow = IM_COL32(255, 214, 10, 255);
constexpr ImU32 purple = IM_COL32(138, 75, 255, 255);
constexpr ImU32 bad = IM_COL32(255, 84, 112, 255);
} // namespace col

ImU32 alpha(ImU32 c, float a);
ImU32 mix(ImU32 a, ImU32 b, float t);
ImU32 accentFor(const std::string& seed); // cor estável por nome de servidor

struct Fonts {
    ImFont *body = nullptr, *sm = nullptr, *semi = nullptr, *semiSmall = nullptr, *tiny = nullptr;
    ImFont *h2 = nullptr, *h1 = nullptr, *logo = nullptr, *hero = nullptr, *tile = nullptr;
    // Barlow Condensed (títulos em caixa alta do visual 6M)
    ImFont *cond = nullptr, *condMd = nullptr, *condLg = nullptr, *condXl = nullptr, *condHuge = nullptr;
};
extern Fonts F;
extern float S; // escala de DPI
inline float s(float v) { return v * S; }

void buildFonts(float scale); // carrega as fontes embutidas (recursos do .exe)

// Imagem de fundo embutida (recurso 110, JPEG). Precisa do device D3D11; sem ela, drawBackground pinta a cor de fundo.
void loadBackground(void* d3d11Device);
void drawBackground(ImDrawList* dl, ImVec2 a, ImVec2 b, float focusY = 0.5f, float rounding = 0.f, ImDrawFlags flags = 0);
// Textura a partir de bytes PNG/JPEG (WIC), no device de loadBackground. nullptr se inválida ou maior que maxSide.
void* loadTexture(const void* data, size_t size, int* w, int* h, int maxSide = 4096);
void freeTexture(void* tex);
void drawImageCover(ImDrawList* dl, void* tex, int w, int h, ImVec2 a, ImVec2 b, float focusY = 0.5f);

// texto
ImVec2 textSize(ImFont* f, const char* t, float wrap = 0);
void text(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c, const char* t, float wrap = 0);
void textCentered(ImDrawList* dl, ImFont* f, ImVec2 a, ImVec2 b, ImU32 c, const char* t);
void textSpaced(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c, const char* t, float spacing);
float textSpacedWidth(ImFont* f, const char* t, float spacing);
std::string ellipsize(ImFont* f, const std::string& t, float maxW);
void textGradient(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c0, ImU32 c1, const char* t);
void textGlow(ImDrawList* dl, ImFont* f, ImVec2 p, ImU32 c, ImU32 glow, const char* t);

// formas
void gradRect(ImDrawList* dl, ImVec2 a, ImVec2 b, ImU32 c0, ImU32 c1, float rounding, bool horizontal = true,
              ImDrawFlags flags = 0);
void glowRect(ImDrawList* dl, ImVec2 a, ImVec2 b, ImU32 c, float rounding, float strength);
void glowBlob(ImDrawList* dl, ImVec2 c, float r, ImU32 col, float maxAlpha);
void roundMask(ImDrawList* dl, ImVec2 a, ImVec2 b, float r, ImU32 maskCol, ImU32 borderCol, bool top = true, bool bottom = true);

// cenas
void viceScene(ImDrawList* dl, ImVec2 a, ImVec2 b, unsigned seed, bool palms, bool grid);
void serverTile(ImDrawList* dl, ImVec2 a, ImVec2 b, const std::string& name, float rounding, ImFont* f);

// ícones (centro + tamanho)
void iconHome(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconServers(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconGear(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconSearch(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconStar(ImDrawList*, ImVec2 c, float sz, ImU32 col, bool filled);
void iconPlay(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconUsers(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconSignal(ImDrawList*, ImVec2 c, float sz, int level, ImU32 col);
void iconFolder(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconCopy(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconCheck(ImDrawList*, ImVec2 c, float sz, ImU32 col, float thick = 2.f);
void iconWarn(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconClose(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconMin(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconMax(ImDrawList*, ImVec2 c, float sz, ImU32 col, bool restore);
void iconRefresh(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconDownload(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconShield(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconArrowRight(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconChevronDown(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconLink(ImDrawList*, ImVec2 c, float sz, ImU32 col);
void iconMic(ImDrawList*, ImVec2 c, float sz, ImU32 col, bool crossed = false);
void iconSpeaker(ImDrawList*, ImVec2 c, float sz, ImU32 col, bool crossed = false);

} // namespace art
