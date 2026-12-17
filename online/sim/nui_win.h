#pragma once
// NUI do Leonida VI Online: a ui_page (HTML/CSS/JS) de cada recurso, desenhada por cima da janela com
// fundo transparente, como no FiveM. Usa o WebView2 (Chromium do Edge, já vem no Windows 10/11) em modo
// "visual hosting" (DirectComposition): a página não rouba o mouse nem o teclado até o script chamar
// SetNuiFocus(true, true).
//
// Na página:  window.addEventListener('message', e => e.data)             ← SendNUIMessage(...)
//             fetch(`https://${GetParentResourceName()}/nome`, { method: 'POST', body: JSON.stringify(dados) })
//                                                                          → RegisterNUICallback('nome', function(data, cb) ... end)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

class NuiManager {
public:
    using Reply = std::function<void(bool ok, const std::string& json)>;
    std::function<void(const std::string& resource, const std::string& name, const std::string& body, Reply reply)> onCallback;
    std::function<void(const std::string&)> log;
    std::function<void()> onForceUnfocus; // F8 com a página em foco: devolve o controle ao jogo

    NuiManager();
    ~NuiManager();

    // Carrega o WebView2Loader.dll e cria o ambiente (assíncrono). false = sem NUI neste PC (motivo em status()).
    bool init(HWND hwnd, const std::wstring& userDataDir);
    const std::string& status() const { return status_; }
    bool ready() const;

    void create(const std::string& resource, const std::string& folder, const std::string& page);
    void destroy(const std::string& resource);
    void destroyAll();
    void send(const std::string& resource, const std::string& json);
    void focus(const std::string& resource, bool focus, bool cursor);
    bool focused() const { return focused_; }
    size_t frames() const;
    bool loaded(const std::string& resource) const;
    int animating() const; // animações CSS/JS rodando agora em todas as páginas (v116c)

    // Para o multisix-nui.exe (páginas desenhadas fora da tela e copiadas para o jogo):
    // PNG da página (CapturePreview), JavaScript na página, e os recursos na ordem de desenho (de baixo para cima).
    void capture(const std::string& resource, std::function<void(bool ok, std::string png)> done);
    void script(const std::string& resource, const std::string& js);
    std::vector<std::string> drawOrder() const;
    // Captura pela placa (Windows.Graphics.Capture de um visual do Windows.UI.Composition com todas as páginas).
    // gpuStart só antes da primeira página; false = use capture() (motivo em gpuError()).
    // gpuPoll chama fn com o quadro mais novo (BGRA pré-multiplicado, já com as páginas juntadas), se chegou um.
    bool gpuStart();
    bool gpuPoll(const std::function<void(const uint8_t* px, UINT pitch, UINT w, UINT h)>& fn);
    void gpuStop();
    const std::string& gpuError() const { return gpuError_; }

    // Chamar no WndProc antes de tudo; true = a mensagem foi da NUI.
    bool handle(HWND hwnd, UINT msg, WPARAM w, LPARAM l, LRESULT& result);
    void resize();

private:
    struct Impl;
    std::unique_ptr<Impl> d_;
    std::string status_, gpuError_;
    bool focused_ = false, cursor_ = false;
    std::string focusRes_;
};
