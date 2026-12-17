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
/// v120c: versão do protocolo com o `multisix-nui.exe` (`kProto` em `online/nui/nui_host.cpp`): vem no cabeçalho[11] e
/// no `{"ev":"ready","proto":n}`. Diferente (ou ausente) = core e exe de versões diferentes. 3 = entrega do v112c.
pub const PROTO: u32 = 3;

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

/// Cabeçalho da memória compartilhada: Some((seq, w, h)) quando há um quadro pronto (seq par).
pub fn header(mem: &[u8]) -> Option<(u32, u32, u32)> {
    let u = |i: usize| u32::from_le_bytes([mem[i * 4], mem[i * 4 + 1], mem[i * 4 + 2], mem[i * 4 + 3]]);
    if mem.len() < HEADER || u(0) != MAGIC {
        return None;
    }
    let (seq, w, h) = (u(1), u(2), u(3));
    (seq % 2 == 0 && w > 0 && h > 0 && w <= MAX_W && h <= MAX_H).then_some((seq, w, h))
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
    last_seq: u32,
    pub frame: Option<(u32, u32, Vec<u8>)>,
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
        Ok(Host { child, stdin, view, events: rx, last_seq: 0, frame: None, ready: false })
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
            }
            out.push(v);
        }
        out
    }

    /// true se chegou um quadro novo (fica em `self.frame`).
    pub fn poll_frame(&mut self) -> bool {
        #[cfg(windows)]
        {
            let mem = unsafe { std::slice::from_raw_parts(self.view, SIZE) };
            let Some((seq, w, h)) = header(mem) else { return false };
            if seq == self.last_seq {
                return false;
            }
            let n = (w * h * 4) as usize;
            let px = mem[HEADER..HEADER + n].to_vec();
            if header(mem).map(|x| x.0) != Some(seq) {
                return false; // mudou enquanto copiava: pega no próximo
            }
            self.last_seq = seq;
            let vazio = px.chunks_exact(4).all(|p| p[3] == 0);
            self.frame = (!vazio).then_some((w, h, px));
            return true;
        }
        #[cfg(not(windows))]
        false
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
}
