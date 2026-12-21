//! v197: antes de abrir o jogo, baixa TODOS os arquivos publicados pelo servidor (scripts, páginas HTML, imagens)
//! para `mods\sixm-cache\<recurso>\<caminho>`, o mesmo lugar e o mesmo formato que o cliente usa
//! (`client/src/scripts.rs` `sync`/`sync_files`: arquivo local com o mesmo SHA-256 = não baixa de novo).
//! Assim, dentro do jogo, os scripts e as páginas já estão no disco e ligam na hora.
//!
//! O servidor fala HTTP/1.0 na porta do jogo, em TCP: `GET /resources.json` e `GET /files/<recurso>/<caminho>`.
//! Tudo que vem do servidor é conferido: nomes e caminhos seguros (nada fora da pasta), tamanhos com limite,
//! SHA-256 de cada arquivo.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Maior arquivo aceito (o cliente aceita até 32 MB numa página).
pub const MAX_ARQUIVO: u64 = 64 << 20;
/// Total aceito de um servidor.
pub const MAX_TOTAL: u64 = 2 << 30;
/// Downloads ao mesmo tempo (muitos arquivos pequenos: pela internet, a espera de cada um pesa mais que o tamanho).
pub const PARALELO: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Arquivo {
    pub recurso: String,
    pub caminho: String,
    pub tamanho: u64,
    pub sha256: String,
}

/// Mesma regra do cliente (`scripts::safe_path`).
pub fn caminho_seguro(p: &str) -> bool {
    !p.is_empty()
        && p.len() < 400
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && !p.contains('\0')
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// A lista de arquivos de `/resources.json`.
pub fn lista(texto: &str) -> Result<Vec<Arquivo>, String> {
    let v: Value = serde_json::from_str(texto).map_err(|e| format!("resources.json invalido: {e}"))?;
    let rs = v.get("resources").and_then(Value::as_array).ok_or("resources.json sem \"resources\"")?;
    let mut out = Vec::new();
    let mut total = 0u64;
    for r in rs {
        let nome = r.get("name").and_then(Value::as_str).unwrap_or("");
        if !caminho_seguro(nome) || nome.contains('/') {
            return Err(format!("nome de recurso invalido: {nome:?}"));
        }
        for f in r.get("files").and_then(Value::as_array).into_iter().flatten() {
            let caminho = f.get("path").and_then(Value::as_str).unwrap_or("");
            let sha = f.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
            let tamanho = f.get("size").and_then(Value::as_u64).unwrap_or(0);
            if !caminho_seguro(caminho) {
                return Err(format!("{nome}: caminho invalido {caminho:?}"));
            }
            if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("{nome}/{caminho}: SHA-256 invalido"));
            }
            if tamanho > MAX_ARQUIVO {
                return Err(format!("{nome}/{caminho}: arquivo grande demais ({tamanho} bytes)"));
            }
            total += tamanho;
            if total > MAX_TOTAL {
                return Err("os arquivos do servidor passam de 2 GB".into());
            }
            out.push(Arquivo { recurso: nome.to_string(), caminho: caminho.to_string(), tamanho, sha256: sha });
        }
    }
    Ok(out)
}

pub fn sha256_hex(d: &[u8]) -> String {
    Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect()
}

fn url(a: &Arquivo) -> String {
    let s = format!("{}/{}", a.recurso, a.caminho);
    let enc: String = s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("/files/{enc}")
}

/// Corpo de uma resposta HTTP/1.x; erro se não for 200.
pub fn corpo_http(resp: &[u8]) -> Result<Vec<u8>, String> {
    let fim = resp.windows(4).position(|w| w == b"\r\n\r\n").ok_or("resposta HTTP sem cabecalho")?;
    let cab = String::from_utf8_lossy(&resp[..fim]);
    let status = cab.lines().next().unwrap_or("");
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(format!("HTTP {status}"));
    }
    Ok(resp[fim + 4..].to_vec())
}

pub fn http_get(addr: SocketAddr, caminho: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(8)).map_err(|e| format!("{addr}: {e}"))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    s.write_all(format!("GET {caminho} HTTP/1.0\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.take(max + 4096).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    corpo_http(&buf)
}

pub fn resolver(servidor: &str) -> Result<SocketAddr, String> {
    servidor.to_socket_addrs().map_err(|e| format!("{servidor}: {e}"))?.next().ok_or(format!("{servidor}: endereco nao encontrado"))
}

/// O que a janela mostra (a thread do download escreve).
#[derive(Default)]
pub struct Progresso {
    pub fase: Mutex<String>,
    pub arquivos_total: AtomicUsize,
    pub arquivos_feitos: AtomicUsize,
    /// Bytes que faltavam baixar quando a conferência acabou, e os já baixados.
    pub bytes_baixar: AtomicU64,
    pub bytes_baixados: AtomicU64,
    pub acabou: AtomicBool,
    pub erro: Mutex<Option<String>>,
    pub inicio_download: Mutex<Option<Instant>>,
}

impl Progresso {
    pub fn fase(&self, s: &str) {
        if let Ok(mut f) = self.fase.lock() {
            *f = s.to_string();
        }
    }

    /// Velocidade média (bytes/s) e segundos que faltam, quando dá para saber.
    pub fn ritmo(&self) -> (f64, Option<u64>) {
        let feitos = self.bytes_baixados.load(Ordering::Relaxed) as f64;
        let falta = (self.bytes_baixar.load(Ordering::Relaxed) as f64 - feitos).max(0.0);
        let Some(t) = self.inicio_download.lock().ok().and_then(|g| *g) else { return (0.0, None) };
        let s = t.elapsed().as_secs_f64();
        if s < 1.0 || feitos <= 0.0 {
            return (0.0, None);
        }
        let v = feitos / s;
        (v, Some((falta / v).ceil() as u64))
    }
}

/// Texto curto de tamanho (KB/MB).
pub fn tamanho(b: f64) -> String {
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}

pub fn tempo(s: u64) -> String {
    if s >= 60 { format!("{}min {:02}s", s / 60, s % 60) } else { format!("{s}s") }
}

/// O arquivo está no cache com o tamanho e o SHA-256 da lista do servidor?
fn arquivo_certo(cache: &Path, a: &Arquivo) -> bool {
    let local = cache.join(&a.recurso).join(&a.caminho);
    std::fs::metadata(&local).is_ok_and(|m| m.len() == a.tamanho) && std::fs::read(&local).is_ok_and(|d| sha256_hex(&d) == a.sha256)
}

/// Confere o que já está no disco e baixa o resto. `get` faz o GET (trocado nos testes).
pub fn baixar_tudo<G>(get: G, cache: &Path, p: &Progresso) -> Result<usize, String>
where
    G: Fn(&str, u64) -> Result<Vec<u8>, String> + Sync,
{
    p.fase("Conectando ao servidor...");
    let idx = get("/resources.json", 8 << 20)?;
    let todos = lista(&String::from_utf8_lossy(&idx))?;
    p.arquivos_total.store(todos.len(), Ordering::Relaxed);
    p.fase("Conferindo arquivos que voce ja tem...");
    let mut faltam = Vec::new();
    for a in &todos {
        if arquivo_certo(cache, a) {
            p.arquivos_feitos.fetch_add(1, Ordering::Relaxed);
        } else {
            faltam.push(a.clone());
        }
    }
    let n = faltam.len();
    if n == 0 {
        p.fase("Tudo pronto");
        return Ok(0);
    }
    p.bytes_baixar.store(faltam.iter().map(|a| a.tamanho).sum(), Ordering::Relaxed);
    if let Ok(mut t) = p.inicio_download.lock() {
        *t = Some(Instant::now());
    }
    p.fase("Baixando os scripts do servidor...");
    let fila = Mutex::new(faltam);
    let erro: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..PARALELO.min(n) {
            s.spawn(|| loop {
                if erro.lock().map(|e| e.is_some()).unwrap_or(true) {
                    return;
                }
                let Some(a) = fila.lock().ok().and_then(|mut f| f.pop()) else { return };
                let mut ultimo = String::new();
                let mut feito = false;
                for _tentativa in 0..3 {
                    match get(&url(&a), a.tamanho) {
                        Ok(d) if sha256_hex(&d) == a.sha256 => {
                            let local = cache.join(&a.recurso).join(&a.caminho);
                            if let Some(dir) = local.parent() {
                                let _ = std::fs::create_dir_all(dir);
                            }
                            // grava num temporário e troca: um arquivo cortado nunca fica com o nome certo
                            let tmp = local.with_extension("sixm-parcial");
                            match std::fs::write(&tmp, &d).and_then(|_| std::fs::rename(&tmp, &local)) {
                                Ok(()) => {
                                    feito = true;
                                    p.bytes_baixados.fetch_add(a.tamanho, Ordering::Relaxed);
                                    p.arquivos_feitos.fetch_add(1, Ordering::Relaxed);
                                }
                                Err(e) => ultimo = format!("{}: {e}", local.display()),
                            }
                            break;
                        }
                        Ok(_) => ultimo = format!("{}/{}: SHA-256 nao confere", a.recurso, a.caminho),
                        Err(e) => ultimo = format!("{}/{}: {e}", a.recurso, a.caminho),
                    }
                    std::thread::sleep(Duration::from_millis(400));
                }
                if !feito {
                    if let Ok(mut e) = erro.lock() {
                        e.get_or_insert(ultimo);
                    }
                    return;
                }
            });
        }
    });
    if let Some(e) = erro.into_inner().unwrap_or(None) {
        return Err(e);
    }
    // Conferência final: o jogo só abre se TODOS os arquivos estão no disco com o tamanho e o SHA-256 certos.
    p.fase("Conferindo tudo de novo...");
    if let Some(a) = todos.iter().find(|a| !arquivo_certo(cache, a)) {
        return Err(format!("{}/{}: ficou faltando ou diferente depois do download", a.recurso, a.caminho));
    }
    p.fase("Tudo pronto");
    Ok(n)
}

/// Pasta do cache do cliente.
pub fn pasta_cache(mods: &Path) -> PathBuf {
    mods.join("sixm-cache")
}

/// Chamada pelo `run`: baixa com a janela de progresso. Ok(texto para o log). Sem servidor: nada.
pub fn preparar(servidor: &str, mods: &Path) -> Result<String, String> {
    let addr = resolver(servidor)?;
    let cache = pasta_cache(mods);
    let p = Arc::new(Progresso::default());
    loop {
        let p2 = p.clone();
        let c2 = cache.clone();
        let h = std::thread::spawn(move || {
            let r = baixar_tudo(|c, m| http_get(addr, c, m), &c2, &p2);
            if let Err(e) = &r {
                if let Ok(mut g) = p2.erro.lock() {
                    *g = Some(e.clone());
                }
            }
            p2.acabou.store(true, Ordering::Release);
            r
        });
        crate::janela::mostrar(&p, servidor);
        let r = h.join().unwrap_or_else(|_| Err("o download parou (erro interno)".into()));
        match r {
            Ok(n) => {
                return Ok(format!(
                    "scripts: {} arquivos conferidos, {n} baixados ({})",
                    p.arquivos_total.load(Ordering::Relaxed),
                    tamanho(p.bytes_baixados.load(Ordering::Relaxed) as f64)
                ))
            }
            Err(e) => match crate::janela::perguntar_erro(&e) {
                crate::janela::Escolha::TentarDeNovo => {
                    // zera o progresso e tenta de novo (o que já baixou fica no disco e é só conferido)
                    p.arquivos_total.store(0, Ordering::Relaxed);
                    p.arquivos_feitos.store(0, Ordering::Relaxed);
                    p.bytes_baixar.store(0, Ordering::Relaxed);
                    p.bytes_baixados.store(0, Ordering::Relaxed);
                    p.acabou.store(false, Ordering::Release);
                    if let Ok(mut g) = p.erro.lock() {
                        *g = None;
                    }
                    if let Ok(mut g) = p.inicio_download.lock() {
                        *g = None;
                    }
                }
                crate::janela::Escolha::Cancelar => return Err(format!("Nao entrei: os scripts do servidor nao baixaram ({e})")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indice(arqs: &[(&str, &str, &[u8])]) -> String {
        let mut rs: Vec<(String, Vec<Value>)> = Vec::new();
        for (r, c, d) in arqs {
            let e = serde_json::json!({"path": c, "size": d.len(), "sha256": sha256_hex(d)});
            match rs.iter_mut().find(|(n, _)| n == r) {
                Some((_, v)) => v.push(e),
                None => rs.push((r.to_string(), vec![e])),
            }
        }
        serde_json::json!({"resources": rs.into_iter().map(|(n, f)| serde_json::json!({"name": n, "files": f})).collect::<Vec<_>>()}).to_string()
    }

    #[test]
    fn caminhos_perigosos_recusados() {
        assert!(caminho_seguro("html/index.html"));
        for p in ["../x", "a/../../b", "/etc/x", "c:/x", "a\\b", "", "a//b"] {
            assert!(!caminho_seguro(p), "{p}");
        }
        assert!(lista(r#"{"resources":[{"name":"..","files":[]}]}"#).is_err());
        assert!(lista(r#"{"resources":[{"name":"r","files":[{"path":"../x","size":1,"sha256":"00"}]}]}"#).is_err());
        assert_eq!(corpo_http(b"HTTP/1.0 200 OK\r\nX: y\r\n\r\nabc").unwrap(), b"abc");
        assert!(corpo_http(b"HTTP/1.0 404 Not Found\r\n\r\n").is_err());
    }

    #[test]
    fn baixa_so_o_que_falta_e_confere() {
        let dir = std::env::temp_dir().join(format!("sixm-prefetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let arqs: Vec<(&str, &str, &[u8])> = vec![("hud", "client.lua", b"print(1)"), ("hud", "html/index.html", b"<b>oi</b>"), ("chat", "c.lua", b"x")];
        let idx = indice(&arqs);
        let pedidos = Mutex::new(Vec::<String>::new());
        let get = |c: &str, _m: u64| -> Result<Vec<u8>, String> {
            pedidos.lock().unwrap().push(c.to_string());
            if c == "/resources.json" {
                return Ok(idx.clone().into_bytes());
            }
            for (r, p, d) in &arqs {
                if c == format!("/files/{r}/{p}") {
                    return Ok(d.to_vec());
                }
            }
            Err("404".into())
        };
        let p = Progresso::default();
        assert_eq!(baixar_tudo(&get, &dir, &p).unwrap(), 3);
        assert_eq!(std::fs::read(dir.join("hud/html/index.html")).unwrap(), b"<b>oi</b>");
        assert_eq!(p.arquivos_feitos.load(Ordering::Relaxed), 3);
        // de novo: nada baixa, só confere
        pedidos.lock().unwrap().clear();
        let p = Progresso::default();
        assert_eq!(baixar_tudo(&get, &dir, &p).unwrap(), 0);
        assert_eq!(*pedidos.lock().unwrap(), vec!["/resources.json".to_string()]);
        // um arquivo estragado no disco é baixado de novo
        std::fs::write(dir.join("chat/c.lua"), b"y").unwrap();
        assert_eq!(baixar_tudo(&get, &dir, &Progresso::default()).unwrap(), 1);
        // servidor mandando conteúdo errado: erro, e nada com o nome certo fica gravado
        let ruim = |c: &str, _m: u64| -> Result<Vec<u8>, String> { if c == "/resources.json" { Ok(idx.clone().into_bytes()) } else { Ok(b"lixo".to_vec()) } };
        let d2 = dir.join("ruim");
        assert!(baixar_tudo(ruim, &d2, &Progresso::default()).unwrap_err().contains("SHA-256"));
        assert!(!d2.join("hud/client.lua").exists());
        // servidor sem um dos arquivos: erro (o jogo não abre), mesmo com os outros baixados
        let falta_um = |c: &str, _m: u64| -> Result<Vec<u8>, String> {
            if c == "/files/chat/c.lua" {
                return Err("404".into());
            }
            get(c, 0)
        };
        let d3 = dir.join("falta");
        assert!(baixar_tudo(falta_um, &d3, &Progresso::default()).unwrap_err().contains("c.lua"));
        assert!(d3.join("hud/client.lua").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn textos() {
        assert_eq!(tempo(75), "1min 15s");
        assert_eq!(tempo(9), "9s");
        assert_eq!(tamanho(1536.0 * 1024.0), "1.5 MB");
    }
}

#[cfg(test)]
mod real {
    /// `SIXM_SERVIDOR=127.0.0.1:30199 cargo test -p sixm-play servidor_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn servidor_real() {
        let s = std::env::var("SIXM_SERVIDOR").unwrap_or("127.0.0.1:30120".into());
        let addr = super::resolver(&s).unwrap();
        let dir = std::env::temp_dir().join("sixm-prefetch-real");
        for vez in 0..2 {
            let p = super::Progresso::default();
            let t = std::time::Instant::now();
            let n = super::baixar_tudo(|c, m| super::http_get(addr, c, m), &dir, &p).unwrap();
            println!(
                "vez {vez}: {} arquivos, {n} baixados, {} em {:.1} s",
                p.arquivos_total.load(std::sync::atomic::Ordering::Relaxed),
                super::tamanho(p.bytes_baixados.load(std::sync::atomic::Ordering::Relaxed) as f64),
                t.elapsed().as_secs_f32()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
