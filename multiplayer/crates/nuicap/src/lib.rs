//! multisix_nuicap.dll (v140): captura a janela das páginas HTML do `multisix-nui.exe` com Windows.Graphics.Capture
//! (WGC) e entrega cada imagem nova, crua (BGRA pré-multiplicado, como a GPU tem), a quem chamou.
//!
//! Antes o multisix-nui.exe pedia a cada página um PNG (`CapturePreview`) e decodificava: dezenas de ms por imagem,
//! as páginas andavam a ~15 quadros por segundo. Com WGC o Windows entrega a imagem da janela só quando ela muda,
//! já como textura D3D11; daqui ela vai para uma textura "staging" e a memória dela vai direto para o callback.
//! A técnica (janela fora da tela + WGC + staging) é a do VI:MP (`cli/src/nui_surface.rs`, GPL-3.0); o código é
//! nosso.
//!
//! Em Rust porque os cabeçalhos do mingw não têm as interfaces de WGC; o crate `windows` (gerado dos metadados
//! oficiais do Windows) tem. A DLL é carregada com LoadLibrary: sem ela (ou sem WGC no Windows) o multisix-nui.exe
//! volta para o `CapturePreview`.
//!
//! API C:
//!   void* nuicap_start(intptr_t hwnd, nuicap_cb cb, void* user, char* err, uint32_t errlen)  (NULL = falhou, motivo em err)
//!   void  nuicap_stop(void* h)
//!   typedef void (*nuicap_cb)(void* user, const uint8_t* bgra, uint32_t pitch, uint32_t w, uint32_t h);
//! O callback roda numa linha de execução do Windows (não na de quem chamou); `bgra` só vale durante a chamada.

use std::ffi::c_void;

pub type Callback = extern "C" fn(user: *mut c_void, bgra: *const u8, pitch: u32, w: u32, h: u32);

/// Escreve `msg` em `err` (terminado em zero, cortado em `len`).
fn erro(err: *mut u8, len: u32, msg: &str) {
    if err.is_null() || len == 0 {
        return;
    }
    let n = msg.len().min(len as usize - 1);
    // SAFETY: quem chamou deu `len` bytes em `err`.
    unsafe {
        std::ptr::copy_nonoverlapping(msg.as_ptr(), err, n);
        *err.add(n) = 0;
    }
}

#[cfg(windows)]
mod wgc {
    use super::*;
    use std::sync::{Arc, Mutex};
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Graphics::SizeInt32;
    use windows::Win32::Foundation::{HMODULE, HWND};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
        D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    use windows::core::Interface;

    struct Estado {
        context: ID3D11DeviceContext,
        device: ID3D11Device,
        rt: IDirect3DDevice,
        staging: Option<(ID3D11Texture2D, u32, u32)>,
        tam: SizeInt32,
        cb: Callback,
        user: usize,
    }
    // O device D3D11 é livre entre linhas; o contexto imediato só é usado dentro do Mutex.
    unsafe impl Send for Estado {}

    pub struct Captura {
        sessao: GraphicsCaptureSession,
        pool: Direct3D11CaptureFramePool,
        _item: GraphicsCaptureItem,
        _estado: Arc<Mutex<Estado>>,
    }

    impl Drop for Captura {
        fn drop(&mut self) {
            let _ = self.sessao.Close();
            let _ = self.pool.Close();
        }
    }

    pub fn iniciar(hwnd: isize, cb: Callback, user: *mut c_void) -> Result<Captura, String> {
        let e = |e: windows::core::Error| e.to_string();
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err("Windows.Graphics.Capture nao existe neste Windows (precisa do Windows 10 1903 ou mais novo)".into());
        }
        let mut device = None;
        let mut context = None;
        // SAFETY: criação simples de um device D3D11.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|x| format!("sem device D3D11: {x}"))?;
        let device: ID3D11Device = device.ok_or("sem device D3D11")?;
        let context: ID3D11DeviceContext = context.ok_or("sem contexto D3D11")?;
        let dxgi: IDXGIDevice = device.cast().map_err(e)?;
        // SAFETY: o device DXGI é válido.
        let rt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.and_then(|i| i.cast()).map_err(e)?;
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(e)?;
        // SAFETY: `hwnd` é a janela do multisix-nui.exe, viva enquanto a captura existe.
        let item: GraphicsCaptureItem =
            unsafe { interop.CreateForWindow(HWND(hwnd as *mut c_void)) }.map_err(|x| format!("nao consegui capturar a janela: {x}"))?;
        let tam = item.Size().map_err(e)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, tam).map_err(e)?;
        let sessao = pool.CreateCaptureSession(&item).map_err(e)?;
        let _ = sessao.SetIsCursorCaptureEnabled(false);
        let _ = sessao.SetIsBorderRequired(false); // Windows 11: sem a borda amarela (a janela está fora da tela de qualquer jeito)
        let estado = Arc::new(Mutex::new(Estado { context, device, rt, staging: None, tam, cb, user: user as usize }));
        let st = estado.clone();
        let handler = windows::Foundation::TypedEventHandler::<Direct3D11CaptureFramePool, windows::core::IInspectable>::new(move |pool, _| {
            if let Some(pool) = pool.as_ref() {
                if let Ok(mut s) = st.lock() {
                    let _ = quadro(&mut s, pool);
                }
            }
            Ok(())
        });
        pool.FrameArrived(&handler).map_err(e)?;
        sessao.StartCapture().map_err(|x| format!("nao consegui comecar a captura: {x}"))?;
        Ok(Captura { sessao, pool, _item: item, _estado: estado })
    }

    fn quadro(s: &mut Estado, pool: &Direct3D11CaptureFramePool) -> windows::core::Result<()> {
        let frame = pool.TryGetNextFrame()?;
        let tam = frame.ContentSize()?;
        if tam.Width <= 0 || tam.Height <= 0 {
            return Ok(());
        }
        if tam != s.tam {
            // a janela mudou de tamanho: o pool acompanha e esta imagem (tamanho velho) fica de fora
            s.tam = tam;
            pool.Recreate(&s.rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, tam)?;
            return Ok(());
        }
        let acesso: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: a superfície da imagem é uma textura D3D11.
        let tex: ID3D11Texture2D = unsafe { acesso.GetInterface() }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: textura válida.
        unsafe { tex.GetDesc(&mut desc) };
        // a textura pode ser maior que o conteúdo (os buffers do pool guardam o tamanho): só o conteúdo
        let (w, h) = ((tam.Width as u32).min(desc.Width), (tam.Height as u32).min(desc.Height));
        if s.staging.as_ref().map(|x| (x.1, x.2)) != Some((desc.Width, desc.Height)) {
            let sd = D3D11_TEXTURE2D_DESC {
                Width: desc.Width,
                Height: desc.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut t = None;
            // SAFETY: criação simples.
            unsafe { s.device.CreateTexture2D(&sd, None, Some(&mut t)) }?;
            s.staging = t.map(|t| (t, desc.Width, desc.Height));
        }
        let Some((staging, _, _)) = s.staging.clone() else { return Ok(()) };
        // SAFETY: as duas texturas são do mesmo device, mesmo tamanho e formato; Map/Unmap em par.
        unsafe {
            s.context.CopyResource(&staging, &tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            s.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            (s.cb)(s.user as *mut c_void, m.pData as *const u8, m.RowPitch, w, h);
            s.context.Unmap(&staging, 0);
        }
        Ok(())
    }
}

/// Começa a capturar `hwnd`. NULL = falhou (motivo em `err`).
///
/// # Safety
/// `err` tem `errlen` bytes; `cb` vale enquanto a captura existir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuicap_start(hwnd: isize, cb: Callback, user: *mut c_void, err: *mut u8, errlen: u32) -> *mut c_void {
    #[cfg(windows)]
    {
        match std::panic::catch_unwind(|| wgc::iniciar(hwnd, cb, user)) {
            Ok(Ok(c)) => Box::into_raw(Box::new(c)) as *mut c_void,
            Ok(Err(e)) => {
                erro(err, errlen, &e);
                std::ptr::null_mut()
            }
            Err(_) => {
                erro(err, errlen, "panico ao iniciar a captura");
                std::ptr::null_mut()
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, cb, user);
        erro(err, errlen, "so no Windows");
        std::ptr::null_mut()
    }
}

/// Para a captura (depois desta chamada o callback não roda mais).
///
/// # Safety
/// `h` veio de `nuicap_start` e não foi parado antes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nuicap_stop(h: *mut c_void) {
    #[cfg(windows)]
    if !h.is_null() {
        // SAFETY: veio de Box::into_raw em nuicap_start.
        drop(unsafe { Box::from_raw(h as *mut wgc::Captura) });
    }
    #[cfg(not(windows))]
    let _ = h;
}

#[cfg(test)]
mod tests {
    #[test]
    fn erro_corta_e_termina_em_zero() {
        let mut b = [0xFFu8; 5];
        super::erro(b.as_mut_ptr(), 5, "abcdefgh");
        assert_eq!(&b, b"abcd\0");
    }
}
