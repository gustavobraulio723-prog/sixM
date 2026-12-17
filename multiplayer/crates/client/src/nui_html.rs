//! NUI em HTML dentro do jogo (como o FiveM): as páginas (`ui_page` e `loadscreen` .html) rodam no
//! `multisix-nui.exe` (WebView2 = Chromium do Edge, fora da tela), que copia a imagem para uma memória
//! compartilhada; aqui ela é misturada por cima da camada do multiSIX (`tela.rs`).
//!
//! Conversa por stdin/stdout em linhas JSON (formato em `online/nui/nui_host.cpp`).
//! A mistura (`composite`) e a leitura do cabeçalho não dependem do Windows e têm teste.

use serde_json::Value;
use std::sync::mpsc::Receiver;

pub const MAGIC: u32 = 0x3149_554E; // "NUI1"
pub const HEADER: usize = 64;
/// v114c: versão do protocolo com o `multisix-nui.exe` (`kProto` em `online/nui/nui_host.cpp`): vem no cabeçalho[11] e
/// no `{"ev":"ready","proto":n}`. Diferente (ou ausente: exe de antes do v114c) = core e exe de versões diferentes.
pub const PROTO: u32 = 2;

/// O protocolo que o `multisix-nui.exe` anunciou (evento `ready` ou cabeçalho[11]). None = exe antigo, sem anúncio.
pub fn proto_anunciado(ready: &Value, mem: Option<&[u8]>) -> Option<u32> {
    if let Some(p) = ready.get("proto").and_then(Value::as_u64) {
        return Some(p as u32);
    }
    let m = mem.filter(|m| m.len() >= HEADER)?;
    let p = u32::from_le_bytes([m[44], m[45], m[46], m[47]]);
    (p != 0).then_some(p)
}

/// O handshake bateu?
pub fn proto_ok(ready: &Value, mem: Option<&[u8]>) -> bool {
    proto_anunciado(ready, mem) == Some(PROTO)
}
pub const MAX_W: u32 = 3840;
pub const MAX_H: u32 = 2160;
pub const SIZE: usize = HEADER + (MAX_W * MAX_H * 4) as usize;

/// Um retângulo (x, y, w, h) em pixels.
pub type Rect = (u32, u32, u32, u32);

/// Desenha `src` (RGBA pré-multiplicado, `w`x`h`) por cima de `dst` (mesmo formato, `dw`x`dh`).
pub fn composite(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], w: u32, h: u32) {
    composite_rect(dst, dw, dh, src, w, h, (0, 0, w, h));
}

/// Como `composite`, só dentro de `r` (v113c: só a parte que mudou). Inteiros, sem divisão, com atalhos para
/// pixel transparente (pula) e opaco (copia) — a maior parte de uma página.
pub fn composite_rect(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], w: u32, h: u32, r: Rect) {
    let x0 = r.0.min(w).min(dw) as usize;
    let y0 = r.1.min(h).min(dh) as usize;
    let x1 = (r.0.saturating_add(r.2)).min(w).min(dw) as usize;
    let y1 = (r.1.saturating_add(r.3)).min(h).min(dh) as usize;
    if x0 >= x1 {
        return;
    }
    for y in y0..y1 {
        let s = &src[(y * w as usize + x0) * 4..(y * w as usize + x1) * 4];
        let d = &mut dst[(y * dw as usize + x0) * 4..(y * dw as usize + x1) * 4];
        for (sp, dp) in s.chunks_exact(4).zip(d.chunks_exact_mut(4)) {
            let a = sp[3] as u32;
            if a == 0 {
                continue;
            }
            if a == 255 {
                dp.copy_from_slice(sp);
                continue;
            }
            let ia = 255 - a;
            for k in 0..4 {
                // (d * ia) / 255 arredondado, sem divisão
                let t = dp[k] as u32 * ia + 128;
                dp[k] = (sp[k] as u32 + ((t + (t >> 8)) >> 8)).min(255) as u8;
            }
        }
    }
}

/// O cabeçalho da memória compartilhada (`online/nui/nui_host.cpp`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Header {
    pub seq: u32,
    pub w: u32,
    pub h: u32,
    /// o que mudou desde o quadro `seq - 2` (w = 0: tudo)
    pub dirty: Rect,
    /// linhas com algum pixel visível (0 = página vazia/transparente)
    pub rows: u32,
    /// último número de entrada (mouse/teclado) que a página já tinha recebido quando este quadro saiu
    pub input: u32,
    /// 1 = placa de vídeo, 2 = CapturePreview
    pub mode: u32,
}

/// Cabeçalho da memória compartilhada: Some((seq, w, h)) quando há um quadro pronto (seq par).
pub fn header(mem: &[u8]) -> Option<(u32, u32, u32)> {
    header_full(mem).map(|h| (h.seq, h.w, h.h))
}

pub fn header_full(mem: &[u8]) -> Option<Header> {
    if mem.len() < HEADER {
        return None;
    }
    let u = |i: usize| u32::from_le_bytes([mem[i * 4], mem[i * 4 + 1], mem[i * 4 + 2], mem[i * 4 + 3]]);
    if u(0) != MAGIC {
        return None;
    }
    let h = Header { seq: u(1), w: u(2), h: u(3), dirty: (u(4), u(5), u(6), u(7)), rows: u(8), input: u(9), mode: u(10) };
    (h.seq % 2 == 0 && h.w > 0 && h.h > 0 && h.w <= MAX_W && h.h <= MAX_H).then_some(h)
}

/// Quanto tempo um quadro vazio tem que continuar vazio para a página sumir de verdade (v118c).
pub const BLANK_HOLD: std::time::Duration = std::time::Duration::from_millis(250);

/// A imagem das páginas, copiada da memória compartilhada só onde mudou.
///
/// v118c: `px` só guarda quadros COMPLETOS e bons. A cópia vai primeiro para `tmp`; se o multisix-nui.exe
/// mexeu no quadro durante a cópia, nada muda em `px` (antes ficava pela metade, e qualquer entrega ao
/// jogo mostrava a página rasgada/vazia: a tela piscava). Um quadro vazio de repente com a página na tela
/// só apaga a página se continuar vazio por `BLANK_HOLD`.
#[derive(Default)]
pub struct Reader {
    last_seq: u32,
    pub w: u32,
    pub h: u32,
    /// RGBA pré-multiplicado, w x h (o último quadro bom)
    pub px: Vec<u8>,
    /// alguma coisa visível
    pub content: bool,
    pub input: u32,
    pub mode: u32,
    tmp: Vec<u8>,
    blank_since: Option<std::time::Instant>,
}

impl Reader {
    /// Quadro novo? Devolve o retângulo que mudou (já copiado para `px`).
    pub fn poll(&mut self, mem: &[u8]) -> Option<Rect> {
        self.poll_at(mem, std::time::Instant::now())
    }

    pub fn poll_at(&mut self, mem: &[u8], now: std::time::Instant) -> Option<Rect> {
        let hd = header_full(mem)?;
        if hd.seq == self.last_seq {
            return None;
        }
        let n = (hd.w * hd.h * 4) as usize;
        if mem.len() < HEADER + n {
            return None;
        }
        // vazio de repente com a página na tela: segura o último quadro bom por BLANK_HOLD
        if hd.rows == 0 && self.content {
            let t0 = *self.blank_since.get_or_insert(now);
            if now.duration_since(t0) < BLANK_HOLD {
                return None; // last_seq fica: volta a olhar na próxima volta
            }
        }
        // só a parte que mudou, quando o quadro anterior é o que temos e o tamanho é o mesmo
        let seguido = hd.seq == self.last_seq.wrapping_add(2) && hd.w == self.w && hd.h == self.h && self.px.len() == n;
        let (x, y, w, h) = if seguido && hd.dirty.2 > 0 && hd.dirty.0 + hd.dirty.2 <= hd.w && hd.dirty.1 + hd.dirty.3 <= hd.h {
            hd.dirty
        } else {
            (0, 0, hd.w, hd.h)
        };
        let stride = hd.w as usize * 4;
        let row = w as usize * 4;
        self.tmp.clear();
        for j in y as usize..(y + h) as usize {
            let a = HEADER + j * stride + x as usize * 4;
            self.tmp.extend_from_slice(&mem[a..a + row]);
        }
        if header_full(mem).map(|x| x.seq) != Some(hd.seq) {
            return None; // mudou enquanto copiava: px fica como estava; no próximo vem tudo (seq pulou)
        }
        if self.px.len() != n {
            self.px = vec![0; n];
        }
        for (k, j) in (y as usize..(y + h) as usize).enumerate() {
            let a = j * stride + x as usize * 4;
            self.px[a..a + row].copy_from_slice(&self.tmp[k * row..(k + 1) * row]);
        }
        self.last_seq = hd.seq;
        (self.w, self.h) = (hd.w, hd.h);
        self.content = hd.rows > 0;
        self.blank_since = None;
        self.input = hd.input;
        self.mode = hd.mode;
        Some((x, y, w, h))
    }
}

/// `nui_placa = 1` no sixm.ini (v118c: desligado por padrão; a placa piscava as páginas).
pub fn nui_placa_ini(ini: &str) -> bool {
    ini.lines().any(|l| {
        let l = l.split(['#', ';']).next().unwrap_or("");
        l.split_once('=').is_some_and(|(k, v)| k.trim() == "nui_placa" && v.trim() == "1")
    })
}

/// A memória compartilhada com o multisix-nui.exe (fica mapeada pela vida do processo).
pub struct View {
    ptr: *const u8,
}
// SAFETY: a vista é só lida, de uma linha de execução por vez (dentro do Mutex do overlay.rs).
unsafe impl Send for View {}

impl View {
    pub fn mem(&self) -> &[u8] {
        // SAFETY: a vista tem SIZE bytes e nunca é desmapeada.
        unsafe { std::slice::from_raw_parts(self.ptr, SIZE) }
    }
}

/// Manda comandos ao multisix-nui.exe de qualquer linha de execução.
#[derive(Clone)]
pub struct Sender {
    #[cfg(windows)]
    stdin: std::sync::Arc<std::sync::Mutex<std::process::ChildStdin>>,
}

impl Sender {
    pub fn send(&self, cmd: &Value) {
        #[cfg(windows)]
        {
            use std::io::Write;
            let mut s = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
            let _ = writeln!(s, "{cmd}");
            let _ = s.flush();
        }
        #[cfg(not(windows))]
        let _ = cmd;
    }
}

/// O processo das páginas, rodando.
pub struct Host {
    #[cfg(windows)]
    child: std::process::Child,
    sender: Sender,
    view: Option<View>,
    events: Receiver<Value>,
    pub ready: bool,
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
        let data = dir.join("sixm-cache").join("nui-dados");
        // v118c: captura pela placa (Windows.Graphics.Capture) só se pedida; o padrão é o CapturePreview
        let placa = std::env::var("SIXM_NUI_PLACA").is_ok_and(|v| v == "1")
            || nui_placa_ini(&std::fs::read_to_string(dir.join("sixm.ini")).unwrap_or_default());
        let mut child = std::process::Command::new(&exe)
            .arg(&name)
            .arg(w.to_string())
            .arg(h.to_string())
            .arg(&data)
            .env("SIXM_NUI_PLACA", if placa { "1" } else { "0" })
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
        let sender = Sender { stdin: std::sync::Arc::new(std::sync::Mutex::new(stdin)) };
        Ok(Host { child, sender, view: Some(View { ptr: view }), events: rx, ready: false })
    }

    /// Manda um comando (`{"op": ...}`).
    pub fn send(&mut self, cmd: &Value) {
        self.sender.send(cmd);
    }

    pub fn sender(&self) -> Sender {
        self.sender.clone()
    }

    /// A memória compartilhada (uma vez): quem lê os quadros é o overlay.rs, na linha de execução dele.
    pub fn take_view(&mut self) -> Option<View> {
        self.view.take()
    }

    /// Eventos do processo (callbacks, logs). `ready` liga no primeiro "ready".
    pub fn events(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        while let Ok(v) = self.events.try_recv() {
            if v.get("ev").and_then(Value::as_str) == Some("ready") {
                self.ready = true;
            }
            out.push(v);
        }
        out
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
        assert!(!proto_ok(&serde_json::json!({"ev": "ready", "proto": PROTO + 1}), None));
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
        let mut mem = vec![0u8; HEADER];
        assert_eq!(header(&mem), None);
        mem[..4].copy_from_slice(&MAGIC.to_le_bytes());
        mem[4..8].copy_from_slice(&3u32.to_le_bytes());
        mem[8..12].copy_from_slice(&1920u32.to_le_bytes());
        mem[12..16].copy_from_slice(&1080u32.to_le_bytes());
        assert_eq!(header(&mem), None); // seq ímpar = escrevendo
        mem[4..8].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(header(&mem), Some((4, 1920, 1080)));
    }

    fn mem_frame(seq: u32, w: u32, h: u32, dirty: Rect, rows: u32, px: &[u8]) -> Vec<u8> {
        let mut mem = vec![0u8; HEADER + px.len()];
        for (i, v) in [MAGIC, seq, w, h, dirty.0, dirty.1, dirty.2, dirty.3, rows, 7, 1].iter().enumerate() {
            mem[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        mem[HEADER..].copy_from_slice(px);
        mem
    }

    #[test]
    fn leitor_copia_so_o_que_mudou() {
        let (w, h) = (4u32, 3u32);
        let mut px = vec![1u8; 48];
        let mut r = Reader::default();
        // primeiro quadro: tudo
        assert_eq!(r.poll(&mem_frame(2, w, h, (0, 0, 0, 0), 3, &px)), Some((0, 0, 4, 3)));
        assert!(r.content);
        assert_eq!(r.input, 7);
        // seguinte (seq + 2): só o retângulo; fora dele o leitor mantém o que tinha
        px.iter_mut().for_each(|p| *p = 9);
        assert_eq!(r.poll(&mem_frame(4, w, h, (1, 1, 2, 1), 3, &px)), Some((1, 1, 2, 1)));
        assert_eq!(r.px[0], 1);
        assert_eq!(r.px[(1 * 4 + 1) * 4], 9);
        assert_eq!(r.px[(1 * 4 + 3) * 4], 1);
        // mesmo seq: nada
        assert_eq!(r.poll(&mem_frame(4, w, h, (1, 1, 2, 1), 3, &px)), None);
        // pulou um quadro: tudo de novo
        // (v118c: vazio de repente fica segurado por BLANK_HOLD; depois disso entra)
        let t = std::time::Instant::now();
        assert_eq!(r.poll_at(&mem_frame(8, w, h, (0, 0, 1, 1), 0, &px), t), None);
        assert!(r.content);
        assert_eq!(r.poll_at(&mem_frame(8, w, h, (0, 0, 1, 1), 0, &px), t + BLANK_HOLD), Some((0, 0, 4, 3)));
        assert_eq!(r.px[0], 9);
        assert!(!r.content);
    }

    #[test]
    fn mistura_rapida_igual_a_antiga() {
        // a conta sem divisão dá o mesmo que (d * ia + 127) / 255 para todos os valores
        for a in 1u32..255 {
            for d in 0u32..256 {
                let ia = 255 - a;
                let t = d * ia + 128;
                let novo = (t + (t >> 8)) >> 8;
                let velho = (d * ia + 127) / 255;
                assert!(novo.abs_diff(velho) <= 1, "a {a} d {d}: {novo} x {velho}");
            }
        }
    }

    /// Medida do caminho do quadro (cargo test --release -p sixm-client --lib bench_nui -- --ignored --nocapture).
    /// Antes: cada quadro da página copiava a tela inteira, procurava pixel visível, limpava, misturava e entregava
    /// tudo. Agora: só o retângulo que mudou.
    #[test]
    #[ignore]
    fn bench_nui_quadro() {
        use std::time::Instant;
        let (w, h) = (3440u32, 1440u32);
        let n = (w * h * 4) as usize;
        // página: painel meio transparente de 900x700 no meio + fundo transparente
        let mut page = vec![0u8; n];
        for y in 370..1070usize {
            for x in 1270..2170usize {
                let i = (y * w as usize + x) * 4;
                page[i..i + 4].copy_from_slice(&[20, 18, 12, if x % 7 == 0 { 255 } else { 200 }]);
            }
        }
        let mem = mem_frame(2, w, h, (0, 0, 0, 0), 700, &page);
        let base = crate::tela::Canvas::new(w, h);
        let mut layer = vec![0u8; n]; // a memória do VODKA
        let reps = 20;
        // ---- antigo
        let t = Instant::now();
        for _ in 0..reps {
            let px = mem[HEADER..HEADER + n].to_vec();
            let vazio = px.chunks_exact(4).all(|p| p[3] == 0);
            assert!(!vazio);
            let mut cv = crate::tela::Canvas::new(w, h);
            cv.clear();
            old_composite(&mut cv.px, w, h, &px, w, h);
            layer.copy_from_slice(&cv.px);
        }
        let velho = t.elapsed().as_secs_f64() * 1000.0 / reps as f64;
        // ---- novo, animação pequena (botão com hover, 240x60) e animação grande (o painel inteiro)
        let mut medir = |rect: Rect| {
            let mut r = Reader::default();
            r.poll(&mem).unwrap();
            let mut c = crate::overlay::Compose::new(w, h);
            c.set_base(&base, (0, 0, w, h));
            let t = Instant::now();
            for k in 0..reps {
                let m = mem_frame(4 + 2 * k as u32, w, h, rect, 700, &page);
                let got = r.poll(&m).unwrap();
                c.render(Some((&r.px, r.w, r.h)), Some((1500, 800, 1.33)), got);
                for j in got.1..got.1 + got.3 {
                    let a = (j * w + got.0) as usize * 4;
                    let b = a + got.2 as usize * 4;
                    layer[a..b].copy_from_slice(&c.out.px[a..b]);
                }
            }
            // mem_frame (montar a memória de teste) não conta: medido à parte
            let total = t.elapsed().as_secs_f64() * 1000.0 / reps as f64;
            let t = Instant::now();
            for k in 0..reps {
                std::hint::black_box(mem_frame(4 + 2 * k as u32, w, h, rect, 700, &page));
            }
            total - t.elapsed().as_secs_f64() * 1000.0 / reps as f64
        };
        let pequeno = medir((1400, 900, 240, 60));
        let grande = medir((1270, 370, 900, 700));
        println!("bench nui 3440x1440: antigo {velho:.1} ms/quadro (no laco principal); novo: botao 240x60 {pequeno:.2} ms, painel 900x700 {grande:.1} ms (na linha da nui)");
    }

    fn old_composite(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], w: u32, h: u32) {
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
}
