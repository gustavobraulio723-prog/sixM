#pragma once
// Integração com o Windows usada pela interface: janela, diálogos e atalhos do sistema.
#include <atomic>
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

// Abertura sem cortes (configuração "smoothStart", desligada por padrão).
// Depois do Conectar o launcher NÃO some na hora: fica na tela ("Abrindo o GTA VI") até a janela do jogo
// (vodka.exe) aparecer. Aí uma cortina preta cobre o monitor do jogo (esconde a janela branca e o pulo
// janela -> tela cheia do VODKA) e o launcher fica por cima dela. Quando o VODKA já mostra quadros com a
// camada do 6M (memória Local\6M-overlay-<pid>, contador de presents no byte 40), o launcher é minimizado
// por trás da cortina, o jogo recebe o foco e a cortina se dissolve revelando o jogo.
// Roda numa thread de trabalho (não na da interface). onWindow: chamada uma vez quando a janela do jogo aparece.
enum class Handoff { Ready, NoWindow, GameClosed, Cancelled };
Handoff gameHandoff(const std::atomic<bool>* cancel, void (*onWindow)());
} // namespace plat
