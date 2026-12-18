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

// Entrada no servidor (pedido do dono, v140): depois do Conectar o launcher fica na tela com a caixinha
// "Conectando" até a janela do jogo (vodka.exe) aparecer E o cliente do 6M dizer que está de pé: a camada do 6M
// (memória Local\6M-overlay-<pid>, tela.rs) com imagem publicada (byte 24 = 1) e o VODKA já mostrando quadros
// dela (contador de presents no byte 40 subiu depois disso). Enquanto espera, uma cortina preta cobre o monitor do
// jogo (esconde a janela branca e o pulo janela -> tela cheia do VODKA) e o launcher fica por cima dela.
// Pronto: o launcher some por trás da cortina, o jogo recebe o foco, a cortina se dissolve e quem chamou fecha
// o launcher. Falha: a cortina sai e o launcher fica, sem ficar por cima, para mostrar o erro na caixinha.
// Roda numa thread de trabalho (não na da interface). onStage(n): 4 = janela do jogo apareceu, 5 = cliente de pé.
enum class Handoff { Ready, NoWindow, GameClosed, Cancelled, NoClient };
Handoff gameHandoff(const std::atomic<bool>* cancel, void (*onStage)(int));
void hideNow(); // some com a janela do launcher na hora (antes de fechar)
// O GTA VI (janela do vodka.exe) está aberto? Usado pela presença do Discord: com o jogo aberto, quem mostra é o cliente.
bool gameRunning();
} // namespace plat
