//! v197: a janelinha de "preparando" do sixm-play (menor que o launcher): fase, arquivos feitos / total,
//! quanto falta, velocidade, tempo que falta e uma barra. Fecha sozinha quando o download acaba.
//! Win32 puro (user32/gdi32), sem dependência nova.

use crate::prefetch::{tamanho, tempo, Progresso};
use std::sync::atomic::Ordering;

#[allow(dead_code)]
pub enum Escolha {
    TentarDeNovo,
    EntrarAssim,
    Cancelar,
}

/// Os textos que a janela mostra (puro, testado).
pub fn linhas(p: &Progresso) -> (String, String, String, f32) {
    let fase = p.fase.lock().map(|f| f.clone()).unwrap_or_default();
    let total = p.arquivos_total.load(Ordering::Relaxed);
    let feitos = p.arquivos_feitos.load(Ordering::Relaxed).min(total);
    let arquivos = if total > 0 { format!("Arquivos: {feitos} de {total}") } else { String::new() };
    let baixar = p.bytes_baixar.load(Ordering::Relaxed) as f64;
    let baixados = p.bytes_baixados.load(Ordering::Relaxed) as f64;
    let (v, eta) = p.ritmo();
    let detalhe = if baixar > 0.0 {
        let mut s = format!("Faltam {} de {}", tamanho((baixar - baixados).max(0.0)), tamanho(baixar));
        if v > 0.0 {
            s.push_str(&format!("   |   {}/s", tamanho(v)));
        }
        if let Some(e) = eta {
            s.push_str(&format!("   |   ~{}", tempo(e)));
        }
        s
    } else if total > 0 {
        "Voce ja tem os arquivos: so conferindo".to_string()
    } else {
        String::new()
    };
    let frac = if baixar > 0.0 { (baixados / baixar) as f32 } else if total > 0 { feitos as f32 / total as f32 } else { 0.0 };
    (fase, arquivos, detalhe, frac.clamp(0.0, 1.0))
}

#[cfg(not(windows))]
pub fn mostrar(p: &Progresso, _servidor: &str) {
    while !p.acabou.load(Ordering::Acquire) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(not(windows))]
pub fn perguntar_erro(e: &str) -> Escolha {
    eprintln!("{e}");
    Escolha::Cancelar
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type Hwnd = *mut c_void;
    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
        icon_sm: *mut c_void,
    }
    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: [i32; 2],
        private: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }
    #[repr(C)]
    struct PaintStruct {
        hdc: *mut c_void,
        erase: i32,
        rc: Rect,
        restore: i32,
        inc: i32,
        reserved: [u8; 32],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(c: *const WndClassExW) -> u16;
        fn CreateWindowExW(ex: u32, cls: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Hwnd, menu: *mut c_void, inst: *mut c_void, param: *mut c_void) -> Hwnd;
        fn DefWindowProcW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(m: *mut Msg, h: Hwnd, a: u32, b: u32) -> i32;
        fn TranslateMessage(m: *const Msg) -> i32;
        fn DispatchMessageW(m: *const Msg) -> isize;
        fn PostQuitMessage(c: i32);
        fn DestroyWindow(h: Hwnd) -> i32;
        fn ShowWindow(h: Hwnd, c: i32) -> i32;
        fn SetTimer(h: Hwnd, id: usize, ms: u32, f: *mut c_void) -> usize;
        fn InvalidateRect(h: Hwnd, r: *const Rect, erase: i32) -> i32;
        fn BeginPaint(h: Hwnd, ps: *mut PaintStruct) -> *mut c_void;
        fn EndPaint(h: Hwnd, ps: *const PaintStruct) -> i32;
        fn FillRect(dc: *mut c_void, r: *const Rect, b: *mut c_void) -> i32;
        fn DrawTextW(dc: *mut c_void, t: *const u16, n: i32, r: *mut Rect, f: u32) -> i32;
        fn GetSystemMetrics(i: i32) -> i32;
        fn MessageBoxW(h: Hwnd, t: *const u16, c: *const u16, k: u32) -> i32;
        fn LoadCursorW(i: *mut c_void, n: usize) -> *mut c_void;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateSolidBrush(c: u32) -> *mut c_void;
        fn DeleteObject(o: *mut c_void) -> i32;
        fn SetTextColor(dc: *mut c_void, c: u32) -> u32;
        fn SetBkMode(dc: *mut c_void, m: i32) -> i32;
        fn CreateFontW(h: i32, w: i32, e: i32, o: i32, weight: i32, i: u32, u: u32, s: u32, cs: u32, op: u32, cp: u32, q: u32, pf: u32, face: *const u16) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
    }

    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_TIMER: u32 = 0x0113;
    const WM_ERASEBKGND: u32 = 0x0014;

    fn w(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }
    fn rgb(r: u8, g: u8, b: u8) -> u32 {
        r as u32 | (g as u32) << 8 | (b as u32) << 16
    }

    // A janela roda numa thread só (a do main), uma por vez: o ponteiro do progresso fica aqui.
    static mut PROGRESSO: *const Progresso = std::ptr::null();
    static SERVIDOR: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    static ABERTA_EM: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

    unsafe fn texto(dc: *mut c_void, s: &str, r: Rect, cor: u32, fonte: *mut c_void, flags: u32) {
        let mut rr = r;
        let t = w(s);
        unsafe {
            SelectObject(dc, fonte);
            SetTextColor(dc, cor);
            DrawTextW(dc, t.as_ptr(), -1, &mut rr, flags);
        }
    }

    unsafe extern "system" fn proc_(h: Hwnd, m: u32, wp: usize, lp: isize) -> isize {
        unsafe {
            match m {
                WM_TIMER => {
                    let p = &*PROGRESSO;
                    // fica pelo menos 1,5 s na tela (com tudo no PC a conferência leva menos que isso e a janela só piscava)
                    let cedo = ABERTA_EM.lock().ok().and_then(|g| *g).is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(1500));
                    if p.acabou.load(Ordering::Acquire) && !cedo {
                        DestroyWindow(h);
                    } else {
                        InvalidateRect(h, std::ptr::null(), 0);
                    }
                    0
                }
                WM_ERASEBKGND => 1,
                WM_PAINT => {
                    let mut ps: PaintStruct = std::mem::zeroed();
                    let dc = BeginPaint(h, &mut ps);
                    let p = &*PROGRESSO;
                    let (fase, arquivos, detalhe, frac) = linhas(p);
                    let fundo = CreateSolidBrush(rgb(16, 17, 20));
                    let trilho = CreateSolidBrush(rgb(44, 46, 52));
                    let barra = CreateSolidBrush(rgb(236, 72, 58));
                    let todo = Rect { l: 0, t: 0, r: 440, b: 170 };
                    FillRect(dc, &todo, fundo);
                    SetBkMode(dc, 1);
                    let face = w("Segoe UI");
                    let grande = CreateFontW(-20, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
                    let normal = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
                    let pequena = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
                    texto(dc, "6M", Rect { l: 20, t: 14, r: 80, b: 40 }, rgb(236, 72, 58), grande, 0x20);
                    texto(dc, &fase, Rect { l: 64, t: 18, r: 420, b: 40 }, rgb(240, 240, 240), normal, 0x20 | 0x8000);
                    let srv = SERVIDOR.lock().map(|g| g.clone()).unwrap_or_default();
                    texto(dc, &format!("Servidor {srv}"), Rect { l: 20, t: 46, r: 420, b: 64 }, rgb(140, 142, 150), pequena, 0x20 | 0x8000);
                    texto(dc, &arquivos, Rect { l: 20, t: 74, r: 420, b: 94 }, rgb(220, 220, 224), normal, 0x20);
                    texto(dc, &detalhe, Rect { l: 20, t: 96, r: 420, b: 116 }, rgb(170, 172, 180), pequena, 0x20 | 0x8000);
                    let tr = Rect { l: 20, t: 128, r: 420, b: 136 };
                    FillRect(dc, &tr, trilho);
                    let cheio = Rect { l: 20, t: 128, r: 20 + (400.0 * frac) as i32, b: 136 };
                    if cheio.r > cheio.l {
                        FillRect(dc, &cheio, barra);
                    }
                    for o in [fundo, trilho, barra, grande, normal, pequena] {
                        DeleteObject(o);
                    }
                    EndPaint(h, &ps);
                    0
                }
                WM_CLOSE => {
                    // fechar a janelinha = não entrar
                    std::process::exit(0);
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(h, m, wp, lp),
            }
        }
    }

    pub fn mostrar(p: &Progresso, servidor: &str) {
        // SAFETY: Win32 na thread que criou a janela; PROGRESSO aponta para `p`, que vive até o laço acabar.
        unsafe {
            PROGRESSO = p;
            if let Ok(mut g) = SERVIDOR.lock() {
                *g = servidor.to_string();
            }
            let cls = w("SixmPreparando");
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                wnd_proc: proc_,
                cls_extra: 0,
                wnd_extra: 0,
                instance: std::ptr::null_mut(),
                icon: std::ptr::null_mut(),
                cursor: LoadCursorW(std::ptr::null_mut(), 32512),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: cls.as_ptr(),
                icon_sm: std::ptr::null_mut(),
            };
            RegisterClassExW(&wc);
            let (cw, ch) = (440, 170);
            let x = (GetSystemMetrics(0) - cw) / 2;
            let y = (GetSystemMetrics(1) - ch) / 2;
            let titulo = w("6M - preparando para entrar");
            // WS_POPUP | WS_BORDER, sempre na frente (WS_EX_TOPMOST), com botão na barra de tarefas (WS_EX_APPWINDOW)
            let h = CreateWindowExW(0x0000_0008 | 0x0004_0000, cls.as_ptr(), titulo.as_ptr(), 0x8000_0000 | 0x0080_0000, x, y, cw, ch, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            if h.is_null() {
                // sem janela: só espera o download
                while !p.acabou.load(Ordering::Acquire) {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                return;
            }
            ShowWindow(h, 5);
            if let Ok(mut g) = ABERTA_EM.lock() {
                *g = Some(std::time::Instant::now());
            }
            SetTimer(h, 1, 100, std::ptr::null_mut());
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            PROGRESSO = std::ptr::null();
        }
    }

    pub fn perguntar_erro(e: &str) -> Escolha {
        let t = w(&format!(
            "Nao consegui baixar os scripts do servidor:\n\n{e}\n\nRepetir = tentar de novo\nIgnorar = entrar assim mesmo (o jogo baixa o que faltar)\nAnular = nao entrar"
        ));
        let c = w("6M");
        // MB_ABORTRETRYIGNORE | MB_ICONWARNING
        // SAFETY: textos terminados em zero, vivos durante a chamada.
        match unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x2 | 0x30) } {
            4 => Escolha::TentarDeNovo,
            5 => Escolha::EntrarAssim,
            _ => Escolha::Cancelar,
        }
    }
}

#[cfg(windows)]
pub use win::{mostrar, perguntar_erro};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textos_da_janela() {
        let p = Progresso::default();
        p.fase("Baixando");
        p.arquivos_total.store(10, Ordering::Relaxed);
        p.arquivos_feitos.store(4, Ordering::Relaxed);
        p.bytes_baixar.store(2 << 20, Ordering::Relaxed);
        p.bytes_baixados.store(1 << 20, Ordering::Relaxed);
        let (f, a, d, frac) = linhas(&p);
        assert_eq!((f.as_str(), a.as_str()), ("Baixando", "Arquivos: 4 de 10"));
        assert!(d.starts_with("Faltam 1.0 MB de 2.0 MB"), "{d}");
        assert!((frac - 0.5).abs() < 1e-6);
        let q = Progresso::default();
        q.arquivos_total.store(5, Ordering::Relaxed);
        q.arquivos_feitos.store(5, Ordering::Relaxed);
        assert_eq!(linhas(&q).2, "Voce ja tem os arquivos: so conferindo");
    }
}
