#pragma once
// Interface do launcher em HTML (WebView2, visual multiSIX plus-a). Se o WebView2 não abrir, o launcher
// continua com a interface Dear ImGui antiga (fallback).
#include <functional>
#include <string>

namespace webui {
// Cria o WebView2 na janela (assíncrono). Páginas: <pasta do 6M.exe>\ui\index.html em https://launcher.multisix/.
bool start(void* hwnd, std::function<void(const std::string&)> onMessage, const std::wstring& query = L"");
// Genérico (o 6M-Setup usa para mostrar o splash.html): pasta servida em https://launcher.multisix/, página, WebView2Loader.dll
// e subpasta de dados em %LOCALAPPDATA%\LeonidaVIOnline.
bool startAt(void* hwnd, const std::wstring& folder, const std::wstring& page, const std::wstring& loader, const std::wstring& dataSub,
             std::function<void(const std::string&)> onMessage);
bool painted();        // a página já pintou o primeiro quadro
void exec(const std::wstring& js);
bool ready();          // página carregada e pronta para receber o estado
bool failed();         // o WebView2 não abriu: usar o ImGui
void show(bool on);
bool visible();
void resize();         // ocupa a área cliente toda
void post(const std::string& json);
void focus();
void stop();
} // namespace webui
