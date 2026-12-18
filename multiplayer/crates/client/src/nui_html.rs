//! NUI em HTML dentro do jogo (como o FiveM): as páginas (`ui_page` e `loadscreen` .html) rodam no
//! `multisix-nui.exe` (WebView2 = Chromium do Edge, fora da tela), que copia a imagem para uma memória
//! compartilhada; aqui ela é misturada por cima da camada do multiSIX (`tela.rs`).
//!
//! Conversa por stdin/stdout em linhas JSON (formato em `online/nui/nui_host.cpp`).
//! v140 (proto 4): a imagem vem numa troca tripla (`tripla.rs`) com o retângulo que mudou: nunca pela metade, e só o
//! pedaço novo é copiado (antes: a imagem inteira, 20 MB, a cada quadro, e às vezes pela metade).
//! A mistura (`composite`) e a leitura do cabeçalho não dependem do Windows e têm teste.

use serde_json::Value;
use std::sync::mpsc::Receiver;

pub const MAGIC: u32 = 0x3149_554E; // "NUI1"
/// v140: cabeçalho de 4096 bytes (o proto continua em +44); depois as três imagens.
pub const HEADER: usize = 4096;
pub const OFF_MEIO: usize = 4;
pub const OFF_ENTREGAS: usize = 8;
pub const OFF_META: usize = 64;
/// v120c: versão do protocolo com o `multisix-nui.exe` (`kProto` em `online/nui/nui_host.cpp`): vem no cabeçalho[11] e
/// no `{"ev":"ready","proto":n}`. Diferente (ou ausente) = core e exe de versões diferentes. 3 = entrega do v112c.
/// 4 = v140: troca tripla com retângulo por imagem.
pub const PROTO: u32 = 4;

/// O protocolo que o `multisix-nui.exe` anunciou (evento `ready` ou cabeçalho[11]). None = exe antigo, sem anúncio.
pub fn proto_anunciado(ready: &Value, mem: Option<&[u8]>) -> Option<u32> {
    if let Some(p) = ready.get("proto").and_then(Value::as_u64) {
        return Some(p as u32);
    }
    let m = mem.filter(|m| m.len() >= 64)?;
    let p = u32::from_le_bytes([m[44], m[45], m[46], m[47]]);
    (p != 0).then_some(p)
}

/// O handshake bateu?
pub fn proto_ok(ready: &Value, mem: Option<&[u8]>) -> bool {
    proto_anunciado(ready, mem) == Some(PROTO)
}
pub const MAX_W: u32 = 3840;
pub const MAX_H: u32 = 2160;
pub const SLOT: usize = (MAX_W * MAX_H * 4) as usize;
pub const SIZE: usize = HEADER + crate::tripla::SLOTS * SLOT;

/// Desenha `src` (RGBA pré-multiplicado, `w`x`h`) por cima de `dst` (mesmo formato, `dw`x`dh`).
pub fn composite(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], w: u32, h: u32) {
    let (cw, ch) = (w.min(dw) as usize, h.min(dh) as usize);
    for y in 0..ch {
        let s = &src[y * w as usize * 4..][..cw * 4];
        let d = &mut dst[y * dw as usize * 4..][..cw * 4];
        for (sp, dp) in s.chunks_exact(4).zip(d.chunks_exact_mut(4)) {
            let a = sp[3] as u32;
            if a == 0 {
                continue;
            }
            let ia = 255 - a;
            for k in 0..4 {
                dp[k] = (sp[k] as u32 + (dp[k] as u32 * ia + 127) / 255).min(255) as u8;
            }
        }
    }
}

/// Uma imagem da troca tripla: (largura, altura, retângulo que mudou, vazia).
pub fn meta(mem: &[u8], slot: u32) -> Option<(u32, u32, crate::tripla::Rect, bool)> {
    let at = OFF_META + slot as usize * 32;
    let u = |i: usize| u32::from_le_bytes([mem[at + i * 4], mem[at + i * 4 + 1], mem[at + i * 4 + 2], mem[at + i * 4 + 3]]);
    if mem.len() < HEADER || slot > 2 {
        return None;
    }
    let (w, h) = (u(0), u(1));
    (w > 0 && h > 0 && w <= MAX_W && h <= MAX_H).then(|| {
        let (x, y) = (u(2).min(w), u(3).min(h));
        (w, h, (x, y, u(4).min(w - x), u(5).min(h - y)), u(6) != 0)
    })
}

/// Aplica a imagem `slot` (`mem` = a memória toda) em `img` (a cópia do cliente): só o retângulo, ou tudo quando o
/// tamanho mudou. Devolve o pedaço que mudou em `img` (None = nada).
pub fn aplicar(mem: &[u8], slot: u32, img: &mut Option<(u32, u32, Vec<u8>)>, vazia: &mut bool) -> Option<crate::tripla::Rect> {
    let (w, h, r, v) = meta(mem, slot)?;
    *vazia = v;
    let novo = !matches!(img, Some((iw, ih, _)) if *iw == w && *ih == h);
    let r = if novo {
        *img = Some((w, h, vec![0; (w * h * 4) as usize]));
        (0, 0, w, h)
    } else {
        r
    };
    if r.2 == 0 || r.3 == 0 {
        return None;
    }
    let (_, _, px) = img.as_mut()?;
    let base = HEADER + slot as usize * SLOT;
    let row = w as usize * 4;
    for j in r.1 as usize..(r.1 + r.3) as usize {
        let at = j * row + r.0 as usize * 4;
        let n = r.2 as usize * 4;
        px[at..at + n].copy_from_slice(&mem[base + at..base + at + n]);
    }
    Some(r)
}

/// Desenha só o retângulo `r` de `src` por cima de `dst` (mesmo formato; `src` com `w`x`h`, `dst` com `dw`x`dh`).
pub fn composite_rect(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], w: u32, h: u32, r: crate::tripla::Rect) {
    let (x0, y0) = (r.0.min(w.min(dw)) as usize, r.1.min(h.min(dh)) as usize);
    let (x1, y1) = (((r.0 + r.2).min(w).min(dw)) as usize, ((r.1 + r.3).min(h).min(dh)) as usize);
    for y in y0..y1 {
        let s = &src[(y * w as usize + x0) * 4..(y * w as usize + x1) * 4];
        let d = &mut dst[(y * dw as usize + x0) * 4..(y * dw as usize + x1) * 4];
        for (sp, dp) in s.chunks_exact(4).zip(d.chunks_exact_mut(4)) {
            let a = sp[3] as u32;
            if a == 0 {
                continue;
            }
            let ia = 255 - a;
            for k in 0..4 {
                dp[k] = (sp[k] as u32 + (dp[k] as u32 * ia + 127) / 255).min(255) as u8;
            }
        }
    }
}

/// v147: copia o retângulo `r` de `src` (`w`x`h`) para `dst` (`dw`x`dh`), linha a linha. É o que `composite_rect`
/// faz por cima de um pedaço já limpo (a tela de carregamento HTML pinta a imagem toda), sem a conta por pixel.
/// O que fica fora de `src` (página menor que a imagem) é zerado.
pub fn copy_rect(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], w: u32, h: u32, r: crate::tripla::Rect) {
    let (x0, y0) = (r.0.min(dw) as usize, r.1.min(dh) as usize);
    let (x1, y1) = (((r.0 + r.2).min(dw)) as usize, ((r.1 + r.3).min(dh)) as usize);
    let sx1 = x1.min(w as usize).max(x0);
    for y in y0..y1 {
        let d = &mut dst[(y * dw as usize + x0) * 4..(y * dw as usize + x1) * 4];
        if y < h as usize && sx1 > x0 {
            let n = (sx1 - x0) * 4;
            d[..n].copy_from_slice(&src[(y * w as usize + x0) * 4..(y * w as usize + sx1) * 4]);
            d[n..].fill(0);
        } else {
            d.fill(0);
        }
    }
}

/// O processo das páginas, rodando.
pub struct Host {
    #[cfg(windows)]
    child: std::process::Child,
    #[cfg(windows)]
    stdin: std::process::ChildStdin,
    #[cfg(windows)]
    view: *mut u8,
    events: Receiver<Value>,
    #[cfg_attr(not(windows), allow(dead_code))]
    leitor: crate::tripla::Leitor,
    /// A cópia da imagem das páginas (atualizada só no pedaço que muda).
    img: Option<(u32, u32, Vec<u8>)>,
    /// A imagem não tem nenhum pixel visível (nenhuma página mostrando nada).
    vazia: bool,
    pub ready: bool,
    /// v140: o exe anunciou o mesmo protocolo (só então a memória tem a troca tripla).
    #[cfg_attr(not(windows), allow(dead_code))]
    proto_bom: bool,
}

impl Host {
    #[cfg(not(windows))]
    pub fn start(_dir: &std::path::Path, _w: u32, _h: u32) -> Result<Host, String> {
        Err("NUI em HTML só existe no Windows".into())
    }

    #[cfg(windows)]
    pub fn start(dir: &std::path::Path, w: u32, h: u32) -> Result<Host, String> {
        use std::ffi::c_void;
        use std::io::BufRead;
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::process::CommandExt;
        unsafe extern "system" {
            fn CreateFileMappingW(file: isize, attrs: *const c_void, protect: u32, high: u32, low: u32, name: *const u16) -> isize;
            fn MapViewOfFile(map: isize, access: u32, high: u32, low: u32, bytes: usize) -> *mut c_void;
        }
        let exe = dir.join("multisix-nui.exe");
        if !exe.exists() {
            return Err(format!("{} não existe (a NUI em HTML fica desligada)", exe.display()));
        }
        let name = format!("Local\\multisix_nui_{}", std::process::id());
        let wname: Vec<u16> = std::ffi::OsStr::new(&name).encode_wide().chain(Some(0)).collect();
        let view = unsafe {
            let map = CreateFileMappingW(-1, std::ptr::null(), 0x04, (SIZE as u64 >> 32) as u32, SIZE as u32, wname.as_ptr());
            if map == 0 {
                return Err("CreateFileMappingW falhou".into());
            }
            MapViewOfFile(map, 0xF001F, 0, 0, SIZE) as *mut u8
        };
        if view.is_null() {
            return Err("MapViewOfFile falhou".into());
        }
        // v140: a memória pode ser a de um multisix-nui.exe anterior (reaberto): sem magic até o novo arrumar a troca
        // tripla (senão pegaríamos uma imagem do meio velho e as duas pontas discordariam de quem é dono de qual)
        // SAFETY: dentro da vista recém-mapeada.
        unsafe { std::ptr::write_volatile(view as *mut u32, 0) };
        let data = dir.join("sixm-cache").join("nui-dados");
        let mut child = std::process::Command::new(&exe)
            .arg(&name)
            .arg(w.to_string())
            .arg(h.to_string())
            .arg(&data)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn()
            .map_err(|e| format!("não abri {}: {e}", exe.display()))?;
        let stdin = child.stdin.take().ok_or("sem stdin")?;
        let stdout = child.stdout.take().ok_or("sem stdout")?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Host { child, stdin, view, events: rx, leitor: crate::tripla::Leitor::default(), img: None, vazia: true, ready: false, proto_bom: false })
    }

    /// Manda um comando (`{"op": ...}`).
    pub fn send(&mut self, cmd: &Value) {
        #[cfg(windows)]
        {
            use std::io::Write;
            let _ = writeln!(self.stdin, "{cmd}");
            let _ = self.stdin.flush();
        }
        #[cfg(not(windows))]
        let _ = cmd;
    }

    /// Eventos do processo (callbacks, logs). `ready` liga no primeiro "ready".
    pub fn events(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        while let Ok(v) = self.events.try_recv() {
            if v.get("ev").and_then(Value::as_str) == Some("ready") {
                self.ready = true;
                self.proto_bom = proto_ok(&v, None);
            }
            out.push(v);
        }
        out
    }

    /// A imagem das páginas (None = nenhuma página mostrando nada).
    pub fn frame(&self) -> Option<(u32, u32, &[u8])> {
        self.img.as_ref().filter(|_| !self.vazia).map(|(w, h, px)| (*w, *h, px.as_slice()))
    }

    /// Pega a imagem nova, se tem: o retângulo que mudou (None = nada novo).
    pub fn poll_frame(&mut self) -> Option<crate::tripla::Rect> {
        #[cfg(windows)]
        {
            if !self.proto_bom {
                return None;
            }
            let mem = unsafe { std::slice::from_raw_parts(self.view, SIZE) };
            if u32::from_le_bytes([mem[0], mem[1], mem[2], mem[3]]) != MAGIC {
                return None;
            }
            // SAFETY: u32 alinhado dentro da vista, mexido só com operações atômicas dos dois lados.
            let meio = unsafe { &*(self.view.add(OFF_MEIO) as *const std::sync::atomic::AtomicU32) };
            let slot = self.leitor.pegar(meio)?;
            let antes = self.vazia;
            let r = aplicar(mem, slot, &mut self.img, &mut self.vazia);
            // ficou vazia ou deixou de ser: a imagem toda conta como mudada
            return if antes != self.vazia { self.img.as_ref().map(|(w, h, _)| (0, 0, *w, *h)) } else { r };
        }
        #[cfg(not(windows))]
        None
    }

    pub fn alive(&mut self) -> bool {
        #[cfg(windows)]
        return self.child.try_wait().ok().flatten().is_none();
        #[cfg(not(windows))]
        false
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.send(&serde_json::json!({"op": "quit"}));
        #[cfg(windows)]
        {
            let _ = self.child.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_de_protocolo() {
        assert!(proto_ok(&serde_json::json!({"ev": "ready", "proto": PROTO}), None));
        assert!(!proto_ok(&serde_json::json!({"ev": "ready"}), None), "exe antigo, sem proto");
        assert!(!proto_ok(&serde_json::json!({"ev": "ready", "proto": 2}), None), "exe do v113c..v119c");
        let mut mem = vec![0u8; HEADER];
        assert_eq!(proto_anunciado(&serde_json::json!({"ev": "ready"}), Some(&mem)), None);
        mem[44..48].copy_from_slice(&PROTO.to_le_bytes());
        assert!(proto_ok(&serde_json::json!({"ev": "ready"}), Some(&mem)));
    }

    #[test]
    fn mistura_e_cabecalho() {
        let mut dst = vec![0u8, 0, 255, 255, 10, 10, 10, 255];
        // meio transparente vermelho (pré-multiplicado) por cima de azul; transparente não muda nada
        let src = vec![128u8, 0, 0, 128, 0, 0, 0, 0];
        composite(&mut dst, 2, 1, &src, 2, 1);
        assert_eq!(&dst[..4], &[128, 0, 127, 255]);
        assert_eq!(&dst[4..], &[10, 10, 10, 255]);
        // troca tripla: a imagem 1 mudou só no pixel (1, 0)
        let mut mem = vec![0u8; HEADER + 3 * SLOT];
        let at = OFF_META + 32;
        for (i, v) in [2u32, 1, 1, 0, 1, 1, 0].into_iter().enumerate() {
            mem[at + i * 4..at + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        mem[HEADER + SLOT..HEADER + SLOT + 8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let (mut img, mut vazia) = (Some((2u32, 1u32, vec![9u8; 8])), true);
        assert_eq!(aplicar(&mem, 1, &mut img, &mut vazia), Some((1, 0, 1, 1)));
        assert_eq!(img.as_ref().unwrap().2, vec![9, 9, 9, 9, 5, 6, 7, 8], "só o retângulo foi copiado");
        assert!(!vazia);
        // tamanho novo: tudo
        let mut img2 = None;
        assert_eq!(aplicar(&mem, 1, &mut img2, &mut vazia), Some((0, 0, 2, 1)));
        assert_eq!(img2.unwrap().2, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        // composite_rect só mexe no retângulo
        let mut dst = vec![0u8; 8];
        composite_rect(&mut dst, 2, 1, &[255, 0, 0, 255, 0, 255, 0, 255], 2, 1, (1, 0, 1, 1));
        assert_eq!(dst, vec![0, 0, 0, 0, 0, 255, 0, 255]);
    }

    #[test]
    fn copia_igual_a_mistura_sobre_limpo() {
        // v147: copy_rect = clear_rect + composite_rect (pré-multiplicado por cima de nada = a própria página)
        let (w, h) = (7u32, 5u32);
        let src: Vec<u8> = (0..w * h * 4).map(|i| if i % 4 == 3 { (i * 37 % 256) as u8 } else { (i * 13 % 97) as u8 }).collect();
        let src: Vec<u8> = src.chunks(4).flat_map(|p| [p[0].min(p[3]), p[1].min(p[3]), p[2].min(p[3]), p[3]]).collect();
        for (dw, dh) in [(7u32, 5u32), (9, 6)] {
            let r = (1, 1, 8, 4);
            let mut a = vec![200u8; (dw * dh * 4) as usize];
            let mut b = a.clone();
            copy_rect(&mut a, dw, dh, &src, w, h, r);
            let rr = (r.0, r.1, r.2.min(dw - r.0), r.3.min(dh - r.1));
            for y in rr.1..rr.1 + rr.3 {
                for x in rr.0..rr.0 + rr.2 {
                    b[((y * dw + x) * 4) as usize..][..4].fill(0);
                }
            }
            composite_rect(&mut b, dw, dh, &src, w, h, r);
            assert_eq!(a, b, "{dw}x{dh}");
        }
    }
}
