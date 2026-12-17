#pragma once
#include <string>
// Interface do launcher (Dear ImGui) e as tarefas em segundo plano.
namespace ui {
// depois de criar o contexto ImGui e as fontes. autoConnect "host:porta" (--connect) entra sozinho quando estiver pronto;
// updated = o 6M-Setup acabou de atualizar (--updated): se a versão ainda for outra, só avisa.
void init(const std::string& autoConnect = "", bool updated = false);
void frame();      // monta o frame
void afterFrame(); // executa ações que abrem diálogos (fora do frame)
bool animating();  // true enquanto há animação em andamento
float headerHeight();
const char* windowTitle();
void rescale();   // depois de mudar o DPI (fontes já reconstruídas)
void shutdown();
// Interface HTML (src/webui.cpp): estado em JSON para a página e comandos vindos dela.
void setWebActive(bool on);     // true = a página HTML é a interface (o ImGui só aparece nas telas que ela não cobre)
bool webWanted();               // a página HTML deve aparecer agora
std::string webState();         // estado atual (servidores, progresso, configurações...)
void webCommand(const std::string& json);
} // namespace ui
