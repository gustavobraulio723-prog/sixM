#pragma once
// Captura das páginas pela placa de vídeo (multisix-nui.exe, v113c).
//
// Antes: CapturePreview (o Chromium codifica um PNG da página inteira, a gente decodifica de volta) ~15 vezes por
// segundo. Em 3440x1440 isso custava dezenas de ms por quadro e o jogo via a NUI a ~8 quadros por segundo.
// Agora: as páginas ficam num visual do Windows.UI.Composition (a placa junta as páginas por ordem), e o
// Windows.Graphics.Capture entrega o quadro pronto (BGRA pré-multiplicado) só quando alguma coisa muda.
// Sem PNG, sem mistura no processador. Qualquer falha aqui: volta para o CapturePreview (nui_host.cpp).
//
// As interfaces WinRT são declaradas à mão (os cabeçalhos do MinGW para elas faltam ou não compilam);
// a ordem dos métodos segue os .idl do Windows SDK.
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <inspectable.h>
#include <d3d11.h>
#include <dxgi.h>

#include <cstdint>
#include <functional>
#include <string>

namespace nuigpu {

struct SizeInt32 {
    int32_t Width, Height;
};
struct Vector2 {
    float X, Y;
};
struct QueueOptions {
    DWORD size, type, apartment;
};

#define NUIGPU_SLOT(n) virtual HRESULT STDMETHODCALLTYPE slot##n() = 0

// Windows.UI.Composition
MIDL_INTERFACE("b403ca50-7f8c-4e83-985f-cc45060036d8") ICompositor : IInspectable {
    NUIGPU_SLOT(0); // CreateColorKeyFrameAnimation
    NUIGPU_SLOT(1); // CreateColorBrush
    NUIGPU_SLOT(2); // CreateColorBrushWithColor
    virtual HRESULT STDMETHODCALLTYPE CreateContainerVisual(IInspectable** result) = 0;
};
MIDL_INTERFACE("02f6bc74-ed20-4773-afe6-d49b4a93db32") IContainerVisual : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE get_Children(IInspectable** value) = 0;
};
MIDL_INTERFACE("8b745505-fd3e-4a98-84a8-e949468c6bcb") IVisualCollection : IInspectable {
    NUIGPU_SLOT(0); // get_Count
    NUIGPU_SLOT(1); // InsertAbove
    NUIGPU_SLOT(2); // InsertAtBottom
    virtual HRESULT STDMETHODCALLTYPE InsertAtTop(IInspectable* child) = 0;
    NUIGPU_SLOT(4); // InsertBelow
    virtual HRESULT STDMETHODCALLTYPE Remove(IInspectable* child) = 0;
};
MIDL_INTERFACE("117e202d-a859-4c89-873b-c2aa566788e3") IVisual : IInspectable {
    NUIGPU_SLOT(0);  NUIGPU_SLOT(1);  NUIGPU_SLOT(2);  NUIGPU_SLOT(3);  NUIGPU_SLOT(4);  NUIGPU_SLOT(5);
    NUIGPU_SLOT(6);  NUIGPU_SLOT(7);  NUIGPU_SLOT(8);  NUIGPU_SLOT(9);  NUIGPU_SLOT(10); NUIGPU_SLOT(11);
    NUIGPU_SLOT(12); NUIGPU_SLOT(13); NUIGPU_SLOT(14); NUIGPU_SLOT(15); NUIGPU_SLOT(16); NUIGPU_SLOT(17);
    NUIGPU_SLOT(18); NUIGPU_SLOT(19); NUIGPU_SLOT(20); NUIGPU_SLOT(21); NUIGPU_SLOT(22); NUIGPU_SLOT(23);
    NUIGPU_SLOT(24); NUIGPU_SLOT(25); NUIGPU_SLOT(26); NUIGPU_SLOT(27); NUIGPU_SLOT(28);
    NUIGPU_SLOT(29); // get_Size
    virtual HRESULT STDMETHODCALLTYPE put_Size(Vector2 value) = 0;
};

// Windows.Graphics.Capture
MIDL_INTERFACE("79c3f95b-31f7-4ec2-a464-632ef5d30760") IGraphicsCaptureItem : IInspectable {
    NUIGPU_SLOT(0); // get_DisplayName
    virtual HRESULT STDMETHODCALLTYPE get_Size(SizeInt32* value) = 0;
};
MIDL_INTERFACE("a87ebea5-457c-5788-ab47-0cf1d3637e74") IGraphicsCaptureItemStatics : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE CreateFromVisual(IInspectable* visual, IGraphicsCaptureItem** result) = 0;
};
MIDL_INTERFACE("814e42a9-f70f-4ad7-939b-fddcc6eb880d") IGraphicsCaptureSession : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE StartCapture() = 0;
};
MIDL_INTERFACE("fa50c623-38da-4b32-acf3-fa9734ad800e") IDirect3D11CaptureFrame : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE get_Surface(IInspectable** value) = 0;
    virtual HRESULT STDMETHODCALLTYPE get_SystemRelativeTime(int64_t* value) = 0;
    virtual HRESULT STDMETHODCALLTYPE get_ContentSize(SizeInt32* value) = 0;
};
MIDL_INTERFACE("24eb6d22-1975-422e-82e7-780dbd8ddf24") IDirect3D11CaptureFramePool : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE Recreate(IInspectable* device, int32_t format, int32_t buffers, SizeInt32 size) = 0;
    virtual HRESULT STDMETHODCALLTYPE TryGetNextFrame(IDirect3D11CaptureFrame** result) = 0;
    NUIGPU_SLOT(2); // add_FrameArrived
    NUIGPU_SLOT(3); // remove_FrameArrived
    virtual HRESULT STDMETHODCALLTYPE CreateCaptureSession(IGraphicsCaptureItem* item, IGraphicsCaptureSession** result) = 0;
};
MIDL_INTERFACE("589b103f-6bbc-5df5-a991-02e28b3b66d5") IDirect3D11CaptureFramePoolStatics2 : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE CreateFreeThreaded(IInspectable* device, int32_t format, int32_t buffers, SizeInt32 size,
                                                         IDirect3D11CaptureFramePool** result) = 0;
};
MIDL_INTERFACE("30d5a829-7fa4-4026-83bb-d75bae4ea99e") IClosable : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE Close() = 0;
};
MIDL_INTERFACE("a9b3d012-3df2-4ee3-b8d1-8695f457d3c1") IDirect3DDxgiInterfaceAccess : IUnknown {
    virtual HRESULT STDMETHODCALLTYPE GetInterface(REFIID iid, void** p) = 0;
};
#undef NUIGPU_SLOT

} // namespace nuigpu

#ifdef __CRT_UUID_DECL
__CRT_UUID_DECL(nuigpu::ICompositor, 0xb403ca50, 0x7f8c, 0x4e83, 0x98, 0x5f, 0xcc, 0x45, 0x06, 0x00, 0x36, 0xd8)
__CRT_UUID_DECL(nuigpu::IContainerVisual, 0x02f6bc74, 0xed20, 0x4773, 0xaf, 0xe6, 0xd4, 0x9b, 0x4a, 0x93, 0xdb, 0x32)
__CRT_UUID_DECL(nuigpu::IVisualCollection, 0x8b745505, 0xfd3e, 0x4a98, 0x84, 0xa8, 0xe9, 0x49, 0x46, 0x8c, 0x6b, 0xcb)
__CRT_UUID_DECL(nuigpu::IVisual, 0x117e202d, 0xa859, 0x4c89, 0x87, 0x3b, 0xc2, 0xaa, 0x56, 0x67, 0x88, 0xe3)
__CRT_UUID_DECL(nuigpu::IGraphicsCaptureItem, 0x79c3f95b, 0x31f7, 0x4ec2, 0xa4, 0x64, 0x63, 0x2e, 0xf5, 0xd3, 0x07, 0x60)
__CRT_UUID_DECL(nuigpu::IGraphicsCaptureItemStatics, 0xa87ebea5, 0x457c, 0x5788, 0xab, 0x47, 0x0c, 0xf1, 0xd3, 0x63, 0x7e, 0x74)
__CRT_UUID_DECL(nuigpu::IGraphicsCaptureSession, 0x814e42a9, 0xf70f, 0x4ad7, 0x93, 0x9b, 0xfd, 0xdc, 0xc6, 0xeb, 0x88, 0x0d)
__CRT_UUID_DECL(nuigpu::IDirect3D11CaptureFrame, 0xfa50c623, 0x38da, 0x4b32, 0xac, 0xf3, 0xfa, 0x97, 0x34, 0xad, 0x80, 0x0e)
__CRT_UUID_DECL(nuigpu::IDirect3D11CaptureFramePool, 0x24eb6d22, 0x1975, 0x422e, 0x82, 0xe7, 0x78, 0x0d, 0xbd, 0x8d, 0xdf, 0x24)
__CRT_UUID_DECL(nuigpu::IDirect3D11CaptureFramePoolStatics2, 0x589b103f, 0x6bbc, 0x5df5, 0xa9, 0x91, 0x02, 0xe2, 0x8b, 0x3b, 0x66, 0xd5)
__CRT_UUID_DECL(nuigpu::IClosable, 0x30d5a829, 0x7fa4, 0x4026, 0x83, 0xbb, 0xd7, 0x5b, 0xae, 0x4e, 0xa9, 0x9e)
__CRT_UUID_DECL(nuigpu::IDirect3DDxgiInterfaceAccess, 0xa9b3d012, 0x3df2, 0x4ee3, 0xb8, 0xd1, 0x86, 0x95, 0xf4, 0x57, 0xd3, 0xc1)
#endif

namespace nuigpu {

// Tudo que a captura pela placa precisa, num lugar só. Usar sempre na mesma linha de execução (a da janela).
class Capture {
public:
    std::string error; // por que não ligou / parou (vai para o log)

    ~Capture() { stop(), release(); }

    // Compositor + visual raiz. false = sem GPU (Windows antigo, sem placa...): use o caminho antigo.
    bool init() {
        HMODULE combase = LoadLibraryW(L"combase.dll");
        HMODULE coremsg = LoadLibraryW(L"CoreMessaging.dll");
        d3d = LoadLibraryW(L"d3d11.dll");
        if (!combase || !coremsg || !d3d) return fail("combase/CoreMessaging/d3d11 ausente");
        createStr = (CreateStr)(void*)GetProcAddress(combase, "WindowsCreateString");
        deleteStr = (DeleteStr)(void*)GetProcAddress(combase, "WindowsDeleteString");
        activate = (Activate)(void*)GetProcAddress(combase, "RoActivateInstance");
        factory = (Factory)(void*)GetProcAddress(combase, "RoGetActivationFactory");
        auto mkQueue = (MkQueue)(void*)GetProcAddress(coremsg, "CreateDispatcherQueueController");
        auto mkDev = (MkDev)(void*)GetProcAddress(d3d, "CreateDirect3D11DeviceFromDXGIDevice");
        if (!createStr || !deleteStr || !activate || !factory || !mkQueue || !mkDev) return fail("funções WinRT ausentes");
        QueueOptions o{sizeof(QueueOptions), 2 /*DQTYPE_THREAD_CURRENT*/, 2 /*DQTAT_COM_STA*/};
        if (FAILED(mkQueue(o, (IInspectable**)&queue))) return fail("CreateDispatcherQueueController falhou");
        IInspectable* comp = nullptr;
        if (FAILED(activateNamed(L"Windows.UI.Composition.Compositor", &comp))) return fail("Compositor indisponível");
        HRESULT hr = comp->QueryInterface(__uuidof(ICompositor), (void**)&compositor);
        comp->Release();
        if (FAILED(hr)) return fail("ICompositor");
        if (!(root = container())) return fail("visual raiz");
        // placa de vídeo
        UINT flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        auto mk = (decltype(&D3D11CreateDevice))(void*)GetProcAddress(d3d, "D3D11CreateDevice");
        if (!mk || FAILED(mk(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, flags, nullptr, 0, D3D11_SDK_VERSION, &dev, nullptr, &ctx)))
            return fail("D3D11CreateDevice falhou");
        IDXGIDevice* dxgi = nullptr;
        if (FAILED(dev->QueryInterface(__uuidof(IDXGIDevice), (void**)&dxgi))) return fail("IDXGIDevice");
        hr = mkDev(dxgi, &winrtDev);
        dxgi->Release();
        if (FAILED(hr)) return fail("CreateDirect3D11DeviceFromDXGIDevice falhou");
        // fábricas da captura
        if (FAILED(factoryNamed(L"Windows.Graphics.Capture.GraphicsCaptureItem", __uuidof(IGraphicsCaptureItemStatics), (void**)&itemStatics)))
            return fail("GraphicsCaptureItem indisponível (Windows 10 1903 ou mais novo)");
        if (FAILED(factoryNamed(L"Windows.Graphics.Capture.Direct3D11CaptureFramePool", __uuidof(IDirect3D11CaptureFramePoolStatics2), (void**)&poolStatics)))
            return fail("Direct3D11CaptureFramePool indisponível");
        return ok = true;
    }

    bool ready() const { return ok; }

    // Um visual novo para uma página (por cima das outras). Devolve o IInspectable para o RootVisualTarget.
    IInspectable* addPage(int w, int h) {
        if (!ok) return nullptr;
        IInspectable* v = container();
        if (!v) return nullptr;
        size(v, w, h);
        if (!children(root, [&](IVisualCollection* c) { return withVisual(v, [&](IVisual* x) { return c->InsertAtTop(x); }); })) {
            v->Release();
            return nullptr;
        }
        return v; // o chamador fica com esta referência
    }
    void removePage(IInspectable* v) {
        if (ok && v) children(root, [&](IVisualCollection* c) { return withVisual(v, [&](IVisual* x) { return c->Remove(x); }); });
    }
    void resizePage(IInspectable* v, int w, int h) { size(v, w, h); }

    // (Re)começa a capturar o visual raiz no tamanho w x h.
    bool start(int w, int h) {
        if (!ok) return false;
        stop();
        size(root, w, h);
        cw = w, ch = h;
        if (FAILED(withVisual(root, [&](IVisual* x) { return itemStatics->CreateFromVisual(x, &item); }))) return fail("CreateFromVisual falhou"), ok = false;
        SizeInt32 s{w, h};
        if (FAILED(poolStatics->CreateFreeThreaded(winrtDev, 87 /*B8G8R8A8UIntNormalized*/, 2, s, &pool))) return fail("CreateFreeThreaded falhou"), ok = false;
        if (FAILED(pool->CreateCaptureSession(item, &session)) || FAILED(session->StartCapture())) return fail("StartCapture falhou"), ok = false;
        return true;
    }

    void stop() {
        closeAndRelease(session);
        closeAndRelease(pool);
        if (item) item->Release(), item = nullptr;
        if (staging) staging->Release(), staging = nullptr;
    }

    // Pega o quadro mais novo (se chegou algum) e chama fn com os pixels BGRA pré-multiplicados.
    bool poll(const std::function<void(const uint8_t* px, UINT pitch, UINT w, UINT h)>& fn) {
        if (!ok || !pool) return false;
        IDirect3D11CaptureFrame* frame = nullptr;
        // só o último: os mais velhos são descartados
        for (IDirect3D11CaptureFrame* f = nullptr; SUCCEEDED(pool->TryGetNextFrame(&f)) && f;) {
            if (frame) closeAndRelease(frame);
            frame = f, f = nullptr;
        }
        if (!frame) return false;
        bool done = false;
        IInspectable* surf = nullptr;
        IDirect3DDxgiInterfaceAccess* acc = nullptr;
        ID3D11Texture2D* tex = nullptr;
        if (SUCCEEDED(frame->get_Surface(&surf)) && surf && SUCCEEDED(surf->QueryInterface(__uuidof(IDirect3DDxgiInterfaceAccess), (void**)&acc)) &&
            SUCCEEDED(acc->GetInterface(__uuidof(ID3D11Texture2D), (void**)&tex))) {
            D3D11_TEXTURE2D_DESC d{};
            tex->GetDesc(&d);
            UINT w = std::min<UINT>(d.Width, (UINT)cw), h = std::min<UINT>(d.Height, (UINT)ch);
            if (!staging || sw != d.Width || sh != d.Height) {
                if (staging) staging->Release(), staging = nullptr;
                D3D11_TEXTURE2D_DESC s = d;
                s.Usage = D3D11_USAGE_STAGING, s.BindFlags = 0, s.CPUAccessFlags = D3D11_CPU_ACCESS_READ, s.MiscFlags = 0, s.MipLevels = 1, s.ArraySize = 1;
                s.SampleDesc = {1, 0};
                if (SUCCEEDED(dev->CreateTexture2D(&s, nullptr, &staging))) sw = d.Width, sh = d.Height;
            }
            if (staging) {
                ctx->CopyResource(staging, tex);
                D3D11_MAPPED_SUBRESOURCE m{};
                if (SUCCEEDED(ctx->Map(staging, 0, D3D11_MAP_READ, 0, &m))) {
                    fn((const uint8_t*)m.pData, m.RowPitch, w, h);
                    ctx->Unmap(staging, 0);
                    done = true;
                }
            }
        }
        if (tex) tex->Release();
        if (acc) acc->Release();
        if (surf) surf->Release();
        closeAndRelease(frame);
        return done;
    }

private:
    using CreateStr = HRESULT(WINAPI*)(PCWSTR, UINT32, void**);
    using DeleteStr = HRESULT(WINAPI*)(void*);
    using Activate = HRESULT(WINAPI*)(void*, IInspectable**);
    using Factory = HRESULT(WINAPI*)(void*, REFIID, void**);
    using MkQueue = HRESULT(WINAPI*)(QueueOptions, IInspectable**);
    using MkDev = HRESULT(WINAPI*)(IDXGIDevice*, IInspectable**);

    bool ok = false;
    HMODULE d3d = nullptr;
    CreateStr createStr = nullptr;
    DeleteStr deleteStr = nullptr;
    Activate activate = nullptr;
    Factory factory = nullptr;
    IUnknown* queue = nullptr;
    ICompositor* compositor = nullptr;
    IInspectable* root = nullptr;
    ID3D11Device* dev = nullptr;
    ID3D11DeviceContext* ctx = nullptr;
    IInspectable* winrtDev = nullptr;
    IGraphicsCaptureItemStatics* itemStatics = nullptr;
    IDirect3D11CaptureFramePoolStatics2* poolStatics = nullptr;
    IGraphicsCaptureItem* item = nullptr;
    IDirect3D11CaptureFramePool* pool = nullptr;
    IGraphicsCaptureSession* session = nullptr;
    ID3D11Texture2D* staging = nullptr;
    UINT sw = 0, sh = 0;
    int cw = 0, ch = 0;

    bool fail(const char* why) {
        error = why;
        return false;
    }
    template <class T>
    static void closeAndRelease(T*& p) {
        if (!p) return;
        IClosable* c = nullptr;
        if (SUCCEEDED(p->QueryInterface(__uuidof(IClosable), (void**)&c)) && c) c->Close(), c->Release();
        p->Release();
        p = nullptr;
    }
    void release() {
        for (IUnknown** p : {(IUnknown**)&poolStatics, (IUnknown**)&itemStatics, (IUnknown**)&winrtDev, (IUnknown**)&ctx, (IUnknown**)&dev,
                             (IUnknown**)&root, (IUnknown**)&compositor, (IUnknown**)&queue})
            if (*p) (*p)->Release(), *p = nullptr;
    }
    HRESULT activateNamed(const wchar_t* name, IInspectable** out) {
        void* s = nullptr;
        HRESULT hr = createStr(name, (UINT32)wcslen(name), &s);
        if (SUCCEEDED(hr)) hr = activate(s, out), deleteStr(s);
        return hr;
    }
    HRESULT factoryNamed(const wchar_t* name, REFIID iid, void** out) {
        void* s = nullptr;
        HRESULT hr = createStr(name, (UINT32)wcslen(name), &s);
        if (SUCCEEDED(hr)) hr = factory(s, iid, out), deleteStr(s);
        return hr;
    }
    IInspectable* container() {
        IInspectable* v = nullptr;
        if (!compositor || FAILED(compositor->CreateContainerVisual(&v))) return nullptr;
        return v;
    }
    template <class F>
    static HRESULT withVisual(IInspectable* v, F&& f) {
        IVisual* vi = nullptr;
        HRESULT hr = v ? v->QueryInterface(__uuidof(IVisual), (void**)&vi) : E_POINTER;
        if (SUCCEEDED(hr)) hr = f(vi), vi->Release();
        return hr;
    }
    static void size(IInspectable* v, int w, int h) {
        IVisual* vi = nullptr;
        if (v && SUCCEEDED(v->QueryInterface(__uuidof(IVisual), (void**)&vi))) vi->put_Size(Vector2{(float)w, (float)h}), vi->Release();
    }
    template <class F>
    static bool children(IInspectable* parent, F&& f) {
        IContainerVisual* cv = nullptr;
        IInspectable* col = nullptr;
        IVisualCollection* vc = nullptr;
        bool r = SUCCEEDED(parent->QueryInterface(__uuidof(IContainerVisual), (void**)&cv)) && SUCCEEDED(cv->get_Children(&col)) && col &&
                 SUCCEEDED(col->QueryInterface(__uuidof(IVisualCollection), (void**)&vc)) && SUCCEEDED(f(vc));
        if (vc) vc->Release();
        if (col) col->Release();
        if (cv) cv->Release();
        return r;
    }
};

} // namespace nuigpu
