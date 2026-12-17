#pragma once
// Integração com o Windows usada pela interface: janela, diálogos e atalhos do sistema.
#include <filesystem>
#include <optional>
#include <string>

namespace plat {
void setWindow(void* hwnd);
void wake(); // acorda o loop de renderização (pode ser chamado de qualquer thread)
std::optional<std::filesystem::path> pickFolder(const std::wstring& title, const std::filesystem::path& initial);
void openPath(const std::filesystem::path& p);
void minimize();
void toggleMaximize();
bool isMaximized();
void close();
void setTopmost(bool on); // tela de carregamento: fica por cima da janela do jogo até conectar
void restore();
// HTML (WebView2): arrasta ou redimensiona a janela a partir de um clique na página. ht = HTCAPTION, HTLEFT...
void nonClientDrag(int ht);
// Regiões do cabeçalho que NÃO arrastam a janela (botões, abas). Pixels do cliente, refeitas a cada frame.
void beginNoDrag();
void addNoDrag(float x0, float y0, float x1, float y1);
bool isNoDrag(float x, float y);
} // namespace plat
