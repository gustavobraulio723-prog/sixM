//! v157/v159: fotos do rosto dos corpos OTHER (tela de personagem), feitas no próprio jogo, uma vez por modelo, guardadas
//! em `mods\sixm-cache\rostos\<id>.png` (160x160).
//!
//! Por que assim: o GTA VI 1.0.2.1 não tem REGISTER_PEDHEADSHOT e o cliente não vê a imagem do jogo (só ESCREVE a camada
//! dele numa memória que o VODKA mistura no present: `tela.rs`).
//!
//! v159 (caminho principal): o VODKA do 6M (patch `port/patches/0003-6m-face-photo.patch`) lê UM quadro quando o cliente
//! pede, no bloco `V2_OFF + FOTO_OFF` da memória da camada: recorte (frações do quadro) e tamanho de saída; o VODKA lê o
//! back buffer ANTES de desenhar a nossa camada (a tela não sai na foto, nada some), converte (8/10 bits, meia-precisão
//! HDR) e escreve RGBA8 na área da imagem v1 (sem uso com a troca tripla). Nunca nos primeiros 600 presents (carregando).
//! Sem o patch (VODKA antigo: `+52` nunca vira 1) não há foto: a grade fica "NO PHOTO YET" e o ped aparece ao vivo.
//!
//! v157 (só com opt-in): a captura do próprio VODKA (`LARP_CAPTURE` + arquivo `now`). MEDIDO no v158c: com
//! `LARP_CAPTURE` posto no boot o VODKA salvou frame-1..512 durante o carregamento e o jogo fechou ~1,4 s depois do
//! frame-512 (suspeito principal). Agora o loader só põe `LARP_CAPTURE` com `mods\sixm-captura-vodka.txt`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Lado da foto guardada (px).
pub const LADO: u32 = 160;
/// Recorte: quadrado de `RECORTE * altura` no meio da imagem (a câmera olha para o rosto).
pub const RECORTE: f32 = 0.56;
pub const PASTA_NOSSA: &str = "quadros";

static ESCONDER: AtomicBool = AtomicBool::new(false);
/// v159: base da memória da camada (0 = sem a parte v2) e o VODKA lendo pela troca tripla.
static CAMADA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static V2: AtomicBool = AtomicBool::new(false);

/// v159: o bloco do pedido de foto, relativo ao começo da parte v2 (`tela::V2_OFF`); igual ao patch 0003.
pub const FOTO_OFF: usize = 1024;
pub const FOTO_MAGIC: u32 = 0x4F54_4F46; // "FOTO"
/// O VODKA só atende depois disto (o pedido também só sai com a tela de personagem aberta).
pub const FOTO_PRESENTS_MIN: u64 = 700;

pub fn anotar_camada(base: usize) {
    CAMADA.store(base, Ordering::Release);
}
pub fn anotar_v2(sim: bool) {
    V2.store(sim, Ordering::Release);
}

/// Recorte quadrado no meio do quadro (`frac` da altura), em frações: [x0, y0, x1, y1].
pub fn recorte_centro(w: u32, h: u32, frac: f32) -> Option<[f32; 4]> {
    if w == 0 || h == 0 || !(0.05..=1.0).contains(&frac) {
        return None;
    }
    let lado = (h as f32 * frac).min(w as f32);
    let (fx, fy) = (lado / w as f32 / 2.0, lado / h as f32 / 2.0);
    Some([0.5 - fx, 0.5 - fy, 0.5 + fx, 0.5 + fy])
}

/// Escreve o pedido no bloco (`bloco` = começo do bloco de foto). Devolve o número do pedido.
///
/// # Safety
/// `bloco` aponta para 64 bytes graváveis, alinhados a 4.
pub unsafe fn foto_pedir(bloco: *mut u8, recorte: [f32; 4], w: u32, h: u32) -> u32 {
    let rd = |o: usize| unsafe { std::ptr::read_volatile(bloco.add(o) as *const u32) };
    let wr = |o: usize, v: u32| unsafe { std::ptr::write_volatile(bloco.add(o) as *mut u32, v) };
    let pedido = rd(4).max(rd(8)).wrapping_add(1).max(1);
    for (i, c) in recorte.iter().enumerate() {
        wr(16 + i * 4, c.to_bits());
    }
    wr(32, w);
    wr(36, h);
    wr(0, FOTO_MAGIC);
    // o número por último: o VODKA só lê o resto depois de ver um número novo
    unsafe { (*(bloco.add(4) as *const std::sync::atomic::AtomicU32)).store(pedido, Ordering::Release) };
    pedido
}

/// A resposta do VODKA ao `pedido`: None = ainda não; Some(status) (0 = a imagem está na área v1).
///
/// # Safety
/// Como `foto_pedir`.
pub unsafe fn foto_resposta(bloco: *const u8, pedido: u32) -> Option<u32> {
    let feito = unsafe { (*(bloco.add(8) as *const std::sync::atomic::AtomicU32)).load(Ordering::Acquire) };
    (feito == pedido).then(|| unsafe { std::ptr::read_volatile(bloco.add(12) as *const u32) })
}

/// O VODKA tem o patch 0003 (escreve 1 em `+52` ao abrir a memória)?
fn vodka_tira_foto() -> Option<usize> {
    let base = CAMADA.load(Ordering::Acquire);
    if base == 0 || !V2.load(Ordering::Acquire) {
        return None;
    }
    let bloco = base + crate::tela::V2_OFF + FOTO_OFF;
    // SAFETY: dentro da vista (a parte v2 está mapeada quando CAMADA != 0).
    (unsafe { std::ptr::read_volatile((bloco + 52) as *const u32) } == 1).then_some(base)
}

fn status_txt(s: u32) -> &'static str {
    match s {
        1 => "the game image format is not handled",
        2 => "VODKA could not read the frame back",
        3 => "bad photo request",
        _ => "unknown VODKA answer",
    }
}
static PRESENTS: AtomicU64 = AtomicU64::new(0);
static PASTA: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Andando,
    Pronto,
    Falhou(String),
}
static TRABALHOS: Mutex<Option<HashMap<String, Status>>> = Mutex::new(None);
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A camada do 6M está escondida para uma foto (tela.rs escreve `visible = 0`).
pub fn escondendo() -> bool {
    ESCONDER.load(Ordering::Acquire)
}

/// Presents que o VODKA já viu (o laço das telas anota a cada volta).
pub fn anotar_presents(n: u64) {
    PRESENTS.store(n, Ordering::Release);
}

/// Id do catálogo seguro para nome de arquivo.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub fn pasta_rostos() -> Option<PathBuf> {
    PASTA.lock().ok().and_then(|p| p.clone())
}

pub fn caminho(id: &str) -> Option<PathBuf> {
    id_ok(id).then(|| pasta_rostos().map(|p| p.join(format!("{id}.png")))).flatten()
}

/// Os ids que já têm foto.
pub fn com_foto() -> Vec<String> {
    let Some(p) = pasta_rostos() else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(p) else { return Vec::new() };
    rd.filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".png").map(str::to_string)).filter(|i| id_ok(i)).collect()
}

/// A pasta de quadros do VODKA (`LARP_CAPTURE`), se ligada.
pub fn pasta_quadros() -> Option<PathBuf> {
    std::env::var_os("LARP_CAPTURE").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `frame-<n>.png` -> n
pub fn numero_quadro(nome: &str) -> Option<u64> {
    nome.strip_prefix("frame-")?.strip_suffix(".png")?.parse().ok()
}

fn quadros(p: &Path) -> Vec<(u64, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(p) else { return Vec::new() };
    rd.filter_map(|e| {
        let e = e.ok()?;
        let n = numero_quadro(e.file_name().to_str()?)?;
        Some((n, e.path()))
    })
    .collect()
}

fn nossa(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()) == Some(PASTA_NOSSA) && p.parent().and_then(|x| x.file_name()).and_then(|n| n.to_str()) == Some("sixm-cache")
}

/// Liga a pasta das fotos (`<mods>\sixm-cache\rostos`) e limpa os quadros velhos da nossa pasta de captura.
pub fn iniciar(dir: &Path) -> Vec<String> {
    let r = dir.join("sixm-cache").join("rostos");
    let _ = std::fs::create_dir_all(&r);
    if let Ok(mut p) = PASTA.lock() {
        *p = Some(r);
    }
    // v159: quadros que o v158c deixou na nossa pasta (LARP_CAPTURE no boot) saem sempre
    let nossa_pasta = dir.join("sixm-cache").join(PASTA_NOSSA);
    if pasta_quadros().as_deref() != Some(nossa_pasta.as_path()) && nossa_pasta.is_dir() {
        for (_, f) in quadros(&nossa_pasta) {
            let _ = std::fs::remove_file(f);
        }
        let _ = std::fs::remove_file(nossa_pasta.join("now"));
    }
    match pasta_quadros() {
        Some(q) => {
            let mut apagados = 0;
            if nossa(&q) {
                let _ = std::fs::create_dir_all(&q);
                for (_, f) in quadros(&q) {
                    apagados += std::fs::remove_file(f).is_ok() as u32;
                }
                let _ = std::fs::remove_file(q.join("now"));
            }
            vec![format!("rostos: fotos dos corpos OTHER pela captura do VODKA em {} ({} foto(s) guardada(s); {apagados} quadro(s) velho(s) apagado(s))", q.display(), com_foto().len())]
        }
        None => vec![format!("rostos: fotos pelo VODKA quando a tela de personagem abrir (patch 0003; VODKA sem o patch = sem foto nova); {} foto(s) guardada(s)", com_foto().len())],
    }
}

/// Dá para tirar foto agora? v159: o VODKA com o patch 0003 (passado o carregamento); ou a captura antiga com opt-in.
pub fn disponivel() -> bool {
    if pasta_rostos().is_none() {
        return false;
    }
    let p = PRESENTS.load(Ordering::Acquire);
    (vodka_tira_foto().is_some() && p >= FOTO_PRESENTS_MIN) || (pasta_quadros().is_some() && p > 0)
}

pub fn status(id: &str) -> Option<Status> {
    TRABALHOS.lock().ok()?.as_ref()?.get(id).cloned()
}

fn marcar(id: &str, s: Status) {
    if let Ok(mut t) = TRABALHOS.lock() {
        t.get_or_insert_with(HashMap::new).insert(id.to_string(), s);
    }
}

fn log(l: String) {
    if let Ok(mut v) = LOG.lock() {
        if v.len() < 64 {
            v.push(l);
        }
    }
}

pub fn drenar() -> Vec<String> {
    LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
}

/// Pede a foto de `id` (o Lua já mostra o ped com a câmera no rosto). false = outra foto andando ou sem captura.
pub fn pedir(id: &str) -> bool {
    if !id_ok(id) || !disponivel() {
        return false;
    }
    {
        let Ok(mut t) = TRABALHOS.lock() else { return false };
        let t = t.get_or_insert_with(HashMap::new);
        if t.values().any(|s| *s == Status::Andando) {
            return false;
        }
        t.insert(id.to_string(), Status::Andando);
    }
    let id = id.to_string();
    let id2 = id.clone();
    let ok = std::thread::Builder::new().name("sixm-rosto".into()).spawn(move || {
        let r = tirar(&id);
        ESCONDER.store(false, Ordering::Release);
        match r {
            Ok(l) => {
                log(format!("rostos: {id}: {l}"));
                marcar(&id, Status::Pronto);
            }
            Err(e) => {
                log(format!("rostos: {id}: FALHOU: {e}"));
                marcar(&id, Status::Falhou(e));
            }
        }
    });
    if ok.is_err() {
        marcar(&id2, Status::Falhou("thread".into()));
        return false;
    }
    true
}

/// Espera o contador de presents passar de `alvo` (no máximo `ms`).
fn esperar_presents(alvo: u64, ms: u64) -> bool {
    let t0 = std::time::Instant::now();
    while PRESENTS.load(Ordering::Acquire) < alvo {
        if t0.elapsed().as_millis() as u64 > ms {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    true
}

fn tirar(id: &str) -> Result<String, String> {
    if let Some(base) = vodka_tira_foto() {
        return tirar_vodka(id, base);
    }
    tirar_captura(id)
}

/// v159: um quadro pelo VODKA (patch 0003): recorte no meio, 160x160, sem esconder a nossa tela.
fn tirar_vodka(id: &str, base: usize) -> Result<String, String> {
    let destino = caminho(id).ok_or("no photo folder")?;
    // SAFETY: dentro da vista: o tamanho da saída do jogo (cabeçalho v1, escrito pelo VODKA).
    let (w, h) = unsafe { (std::ptr::read_volatile((base + 32) as *const u32), std::ptr::read_volatile((base + 36) as *const u32)) };
    let recorte = recorte_centro(w, h, RECORTE).ok_or("game output size unknown")?;
    let bloco = (base + crate::tela::V2_OFF + FOTO_OFF) as *mut u8;
    let t0 = std::time::Instant::now();
    // SAFETY: bloco dentro da parte v2 (4096 bytes de cabeçalho; FOTO_OFF + 64 < 4096).
    let pedido = unsafe { foto_pedir(bloco, recorte, LADO, LADO) };
    let status = loop {
        if let Some(s) = unsafe { foto_resposta(bloco, pedido) } {
            break s;
        }
        if t0.elapsed().as_millis() > 3_000 {
            return Err("VODKA did not answer the photo request in 3 s".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    if status != 0 {
        return Err(format!("{} (status {status})", status_txt(status)));
    }
    let n = (LADO * LADO * 4) as usize;
    let mut px = vec![0u8; n];
    // SAFETY: a área da imagem v1 (sem uso com a troca tripla) tem bem mais que 160x160x4; o VODKA já escreveu.
    unsafe { std::ptr::copy_nonoverlapping((base + crate::tela::HEADER) as *const u8, px.as_mut_ptr(), n) };
    let png = codificar_png(LADO, LADO, &px).ok_or("png encode")?;
    let tmp = destino.with_extension("tmp");
    std::fs::write(&tmp, png).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &destino).map_err(|e| e.to_string())?;
    esquecer(id);
    Ok(format!("foto pronta pelo VODKA (pedido {pedido}, saida {w}x{h}) em {} ms", t0.elapsed().as_millis()))
}

/// v157: pela captura do VODKA em arquivo (LARP_CAPTURE + `now`); só com opt-in (`sixm-captura-vodka.txt`).
fn tirar_captura(id: &str) -> Result<String, String> {
    let q = pasta_quadros().ok_or("frame capture is off (LARP_CAPTURE)")?;
    let destino = caminho(id).ok_or("no photo folder")?;
    let _ = std::fs::create_dir_all(&q);
    let antes: Vec<u64> = quadros(&q).into_iter().map(|x| x.0).collect();
    ESCONDER.store(true, Ordering::Release);
    let p0 = PRESENTS.load(Ordering::Acquire);
    if !esperar_presents(p0 + 3, 2_000) {
        return Err("the VODKA layer is not presenting".into());
    }
    std::fs::write(q.join("now"), b"").map_err(|e| format!("cannot write the capture request: {e}"))?;
    let p1 = PRESENTS.load(Ordering::Acquire);
    esperar_presents(p1 + 6, 2_000);
    ESCONDER.store(false, Ordering::Release);
    // o VODKA apaga o `now` quando vê; se ficou, a captura não está ligada nesta execução do VODKA
    if q.join("now").exists() {
        let _ = std::fs::remove_file(q.join("now"));
        return Err("VODKA did not take the frame (capture not active in this run: LARP_CAPTURE was set too late; restart the game)".into());
    }
    let t0 = std::time::Instant::now();
    loop {
        let mut novos: Vec<(u64, PathBuf)> = quadros(&q).into_iter().filter(|x| !antes.contains(&x.0)).collect();
        novos.sort_by_key(|x| std::cmp::Reverse(x.0));
        if let Some((n, f)) = novos.first() {
            if let Some((w, h, px)) = std::fs::read(f).ok().and_then(|b| crate::nui_vetor::decodificar_png(&b)) {
                let (lado, rec) = recortar(w, h, &px, RECORTE).ok_or("frame too small")?;
                let foto = reduzir(lado, &rec, LADO);
                let png = codificar_png(LADO, LADO, &foto).ok_or("png encode")?;
                let tmp = destino.with_extension("tmp");
                std::fs::write(&tmp, png).map_err(|e| e.to_string())?;
                std::fs::rename(&tmp, &destino).map_err(|e| e.to_string())?;
                esquecer(id);
                if nossa(&q) {
                    for (_, f) in quadros(&q) {
                        let _ = std::fs::remove_file(f);
                    }
                } else {
                    let _ = std::fs::remove_file(f);
                }
                return Ok(format!("foto pronta do quadro {n} ({w}x{h}) em {} ms", t0.elapsed().as_millis()));
            }
        }
        if t0.elapsed().as_secs() >= 6 {
            return Err("no frame file from VODKA in 6 s (HDR output cannot be captured)".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Quadrado do meio (lado = `frac` da altura), RGBA.
pub fn recortar(w: u32, h: u32, px: &[u8], frac: f32) -> Option<(u32, Vec<u8>)> {
    let lado = ((h as f32 * frac).round() as u32).min(w).min(h);
    if lado < 8 || px.len() < (w * h * 4) as usize {
        return None;
    }
    let (x0, y0) = ((w - lado) / 2, (h - lado) / 2);
    let mut out = Vec::with_capacity((lado * lado * 4) as usize);
    for y in y0..y0 + lado {
        let i = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&px[i..i + (lado * 4) as usize]);
    }
    Some((lado, out))
}

/// Reduz um quadrado RGBA `lado` x `lado` para `para` x `para` (média das caixas), opaco.
pub fn reduzir(lado: u32, px: &[u8], para: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((para * para * 4) as usize);
    let s = lado as f32 / para as f32;
    for y in 0..para {
        for x in 0..para {
            let (x0, y0) = ((x as f32 * s) as u32, (y as f32 * s) as u32);
            let (x1, y1) = ((((x + 1) as f32 * s) as u32).clamp(x0 + 1, lado), (((y + 1) as f32 * s) as u32).clamp(y0 + 1, lado));
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for yy in y0..y1.min(lado) {
                for xx in x0..x1.min(lado) {
                    let i = ((yy * lado + xx) * 4) as usize;
                    for c in 0..3 {
                        acc[c] += px[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            out.extend_from_slice(&[(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8, 255]);
        }
    }
    out
}

pub fn codificar_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    {
        let mut e = png::Encoder::new(&mut v, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().ok()?;
        wr.write_image_data(rgba).ok()?;
    }
    Some(v)
}

type Img = Arc<(u32, u32, Vec<u8>)>;
static CACHE: Mutex<Option<HashMap<String, Option<Img>>>> = Mutex::new(None);

/// A foto de `id` decodificada (cache de até 96 fotos; a tela de personagem mostra no máximo uma página).
pub fn imagem(id: &str) -> Option<Img> {
    let mut g = CACHE.lock().ok()?;
    let c = g.get_or_insert_with(HashMap::new);
    if let Some(v) = c.get(id) {
        return v.clone();
    }
    let v = caminho(id).and_then(|p| std::fs::read(p).ok()).and_then(|b| crate::nui_vetor::decodificar_png(&b)).map(Arc::new);
    if c.len() >= 96 {
        c.clear();
    }
    c.insert(id.to_string(), v.clone());
    v
}

/// A foto mudou (nova): a próxima leitura vai ao arquivo.
pub fn esquecer(id: &str) {
    if let Ok(mut g) = CACHE.lock() {
        if let Some(c) = g.as_mut() {
            c.remove(id);
        }
    }
}

#[cfg(test)]
pub fn usar_pasta_para_teste(p: &Path) {
    if let Ok(mut g) = PASTA.lock() {
        *g = Some(p.to_path_buf());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorte_reducao_e_png() {
        // 40x20, metade esquerda vermelha, direita azul
        let (w, h) = (40u32, 20u32);
        let mut px = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                px.extend_from_slice(if x < 20 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
            }
        }
        let (lado, r) = recortar(w, h, &px, 0.5).unwrap();
        assert_eq!(lado, 10);
        assert_eq!(&r[0..4], &[255, 0, 0, 255], "começa na x=15");
        assert_eq!(&r[(9 * 4) as usize..(10 * 4) as usize], &[0, 0, 255, 255]);
        let p = reduzir(lado, &r, 2);
        assert_eq!(p.len(), 16);
        assert_eq!(&p[0..4], &[255, 0, 0, 255]);
        assert_eq!(&p[4..8], &[0, 0, 255, 255]);
        let png = codificar_png(2, 2, &p).unwrap();
        assert_eq!(crate::nui_vetor::decodificar_png(&png).unwrap(), (2, 2, p));
        assert!(recortar(4, 4, &[0; 64], 0.5).is_none(), "pequeno demais");
        // ampliar também funciona (quadro pequeno)
        assert_eq!(reduzir(lado, &r, 30).len(), 30 * 30 * 4);
    }

    #[test]
    fn pedido_e_resposta_da_foto_pelo_vodka() {
        let r = recorte_centro(1920, 1080, 0.5).unwrap();
        assert!((r[1] - 0.25).abs() < 1e-6 && (r[3] - 0.75).abs() < 1e-6);
        assert!(((r[2] - r[0]) * 1920.0 - 540.0).abs() < 1e-3, "quadrado em pixels");
        assert!(recorte_centro(0, 10, 0.5).is_none() && recorte_centro(10, 10, 2.0).is_none());
        let mut b = vec![0u32; 16];
        let p = b.as_mut_ptr() as *mut u8;
        let n = unsafe { foto_pedir(p, r, 160, 160) };
        assert_eq!((n, b[0], b[1], b[8], b[9]), (1, FOTO_MAGIC, 1, 160, 160));
        assert_eq!(f32::from_bits(b[4]), r[0]);
        assert_eq!(unsafe { foto_resposta(p, n) }, None, "VODKA ainda não respondeu");
        b[3] = 0;
        b[2] = n; // o VODKA responde
        assert_eq!(unsafe { foto_resposta(p, n) }, Some(0));
        assert_eq!(unsafe { foto_pedir(p, r, 160, 160) }, 2, "o próximo pedido é outro número");
        assert_eq!(FOTO_OFF + 64 <= crate::tela::V2_HEADER, true);
        assert!((LADO * LADO * 4) as usize <= crate::tela::MAX_PIXELS * 4);
    }

    #[test]
    fn nomes_e_pastas() {
        assert_eq!(numero_quadro("frame-1024.png"), Some(1024));
        assert_eq!(numero_quadro("frame-1024-ops.txt"), None);
        assert_eq!(numero_quadro("now"), None);
        assert!(id_ok("a_m_x_aa_swampfolk_casual_mixed_low_00"));
        assert!(!id_ok("../x") && !id_ok("A") && !id_ok(""));
        assert!(nossa(Path::new("C:/x/mods/sixm-cache/quadros")));
        assert!(!nossa(Path::new("C:/captures")));
        let d = std::env::temp_dir().join(format!("sixm-rostos-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        usar_pasta_para_teste(&d);
        let id = "a_f_x_teste_00";
        std::fs::write(d.join(format!("{id}.png")), codificar_png(2, 2, &[9; 16]).unwrap()).unwrap();
        assert!(com_foto().contains(&id.to_string()));
        assert_eq!(imagem(id).map(|i| (i.0, i.1)), Some((2, 2)));
        assert!(imagem("a_f_x_nao_existe_00").is_none());
        assert!(caminho("../../x").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
