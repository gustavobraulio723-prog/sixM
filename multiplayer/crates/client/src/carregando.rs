//! Tela de carregamento do servidor, desenhada DENTRO do jogo (camada do 6M, ver
//! `tela.rs`). Aparece assim que o VODKA começa a mostrar quadros e some quando o
//! jogador já está no servidor e no lugar certo.
//!
//! O conteúdo vem do próprio servidor: `http://host:porta/info.json` (o mesmo que
//! o launcher lê), campo `loadingScreen` { title, text, rules[], color "#rrggbb",
//! image }. A imagem precisa ser servida pelo servidor em HTTP simples: um caminho
//! `/files/<recurso>/<arquivo>` (arquivo publicado pelo recurso) ou um endereço
//! `http://`. Endereços `https://` não são baixados aqui (o cliente não tem TLS);
//! nesse caso a tela usa o fundo padrão. Música ainda não toca dentro do jogo.
//!
//! A parte de desenho e de leitura não depende do Windows e tem testes.

/// v158b: a tela de carregamento está na tela (win.rs atualiza a cada volta). Os scripts leem com
/// `SixmLoadingScreenActive()`: a tela de personagem se prepara por baixo e só revela quando ela sai.
pub static NA_TELA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

use crate::net::idioma::t;
use crate::tela::{Canvas, Face, Fonts, Rgba, ACCENT};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const MAX_JSON: usize = 64 << 10;
const MAX_IMAGE_BYTES: usize = 8 << 20;
const MAX_IMAGE_SIDE: u32 = 4096;

/// Imagem RGBA8 (sem pré-multiplicar; é opaca na tela).
#[derive(Clone)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// O que a tela mostra, lido do `info.json` do servidor.
#[derive(Clone, Default)]
pub struct Info {
    pub name: String,
    pub description: String,
    pub players: u32,
    pub max_players: u32,
    pub title: String,
    pub text: String,
    pub rules: Vec<String>,
    pub color: Option<(u8, u8, u8)>,
    /// Caminho ou endereço da imagem, como veio do servidor.
    pub image_ref: String,
}

fn clip(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn parse_color(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Lê o corpo do `info.json`. Textos longos são cortados; o que faltar fica vazio.
pub fn parse_info(body: &str) -> Option<Info> {
    if body.len() > MAX_JSON {
        return None;
    }
    let j: serde_json::Value = serde_json::from_str(body).ok()?;
    let o = j.as_object()?;
    let s = |v: Option<&serde_json::Value>| v.and_then(|v| v.as_str()).unwrap_or("").to_string();
    let n = |v: Option<&serde_json::Value>| v.and_then(|v| v.as_u64()).unwrap_or(0).min(100_000) as u32;
    let mut info = Info {
        name: clip(&s(o.get("name")), 80),
        description: clip(&s(o.get("description")), 600),
        players: n(o.get("players")),
        max_players: n(o.get("maxPlayers")),
        ..Info::default()
    };
    if let Some(ls) = o.get("loadingScreen").and_then(|v| v.as_object()) {
        info.title = clip(&s(ls.get("title")), 80);
        info.text = clip(&s(ls.get("text")), 1200);
        info.color = ls.get("color").and_then(|v| v.as_str()).and_then(parse_color);
        info.image_ref = s(ls.get("image"));
        if info.image_ref.len() > 2048 {
            info.image_ref.clear();
        }
        if let Some(r) = ls.get("rules").and_then(|v| v.as_array()) {
            info.rules = r.iter().filter_map(|v| v.as_str()).take(20).map(|t| clip(t, 200)).collect();
        }
    }
    Some(info)
}

/// Onde buscar a imagem: (endereço, caminho) para HTTP simples, ou None.
pub fn image_location(image_ref: &str, server: SocketAddr) -> Option<(String, String)> {
    let r = image_ref.trim();
    if r.starts_with('/') {
        return Some((server.to_string(), r.to_string()));
    }
    let rest = r.strip_prefix("http://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        return None;
    }
    let host = if host.contains(':') { host.to_string() } else { format!("{host}:80") };
    Some((host, path.to_string()))
}

/// Separa cabeçalho e corpo de uma resposta HTTP; só aceita "200".
pub fn http_body(resp: &[u8]) -> Option<&[u8]> {
    let end = resp.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&resp[..end]).ok()?;
    let status = head.lines().next()?;
    if status.split_whitespace().nth(1) != Some("200") {
        return None;
    }
    Some(&resp[end + 4..])
}

fn http_get(host: &str, path: &str, max: usize) -> Option<Vec<u8>> {
    use std::net::ToSocketAddrs;
    let addr = host.to_socket_addrs().ok()?.next()?;
    let mut c = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok()?;
    c.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    c.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    let host_name = host.rsplit_once(':').map_or(host, |(h, _)| h);
    write!(c, "GET {path} HTTP/1.0\r\nHost: {host_name}\r\nUser-Agent: 6M\r\nConnection: close\r\n\r\n").ok()?;
    let mut out = Vec::new();
    c.take(max as u64 + 16 * 1024).read_to_end(&mut out).ok()?;
    let body = http_body(&out)?;
    (body.len() <= max).then(|| body.to_vec())
}

/// Decodifica PNG ou JPEG para RGBA8. Recusa imagens grandes demais.
pub fn decode_image(bytes: &[u8]) -> Result<Image, String> {
    if bytes.starts_with(b"\x89PNG") {
        let mut dec = png::Decoder::new(bytes);
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| e.to_string())?;
        let (w, h) = (reader.info().width, reader.info().height);
        if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
            return Err(format!("imagem {w}x{h} fora do limite"));
        }
        let mut buf = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let data = &buf[..frame.buffer_size()];
        let px = match frame.color_type {
            png::ColorType::Rgba => data.to_vec(),
            png::ColorType::Rgb => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            png::ColorType::GrayscaleAlpha => data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            other => return Err(format!("PNG {other:?} não suportado")),
        };
        return Ok(Image { w, h, px });
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut dec = jpeg_decoder::Decoder::new(bytes);
        dec.read_info().map_err(|e| e.to_string())?;
        let info = dec.info().ok_or("JPEG sem cabeçalho")?;
        let (w, h) = (u32::from(info.width), u32::from(info.height));
        if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
            return Err(format!("imagem {w}x{h} fora do limite"));
        }
        let data = dec.decode().map_err(|e| e.to_string())?;
        let px = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            jpeg_decoder::PixelFormat::L8 => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            other => return Err(format!("JPEG {other:?} não suportado")),
        };
        return Ok(Image { w, h, px });
    }
    Err("não é PNG nem JPEG".into())
}

/// Tela de carregamento declarada por um recurso do servidor (`loadscreen 'arquivo'` no fxmanifest),
/// lida do campo `loadscreen` do `/resources.json`. Sem isso o cliente não desenha camada nenhuma
/// durante a entrada (as telas do próprio jogo, como a calibração da primeira vez, ficam visíveis).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loadscreen {
    pub resource: String,
    pub file: String,
    /// `loadscreen_manual_shutdown 'yes'`: só sai quando um script chama `ShutdownLoadingScreenNui()`.
    pub manual: bool,
}

/// Campo `loadscreen` do `/resources.json` (null = nenhum recurso tem tela de carregamento).
pub fn parse_loadscreen_index(body: &str) -> Option<Loadscreen> {
    let j: serde_json::Value = serde_json::from_str(body).ok()?;
    let l = j.get("loadscreen")?.as_object()?;
    let resource = l.get("resource")?.as_str()?.to_string();
    let file = l.get("file")?.as_str()?.to_string();
    if !crate::scripts::safe_path(&resource) || resource.contains('/') || !crate::scripts::safe_path(&file) {
        return None;
    }
    Some(Loadscreen { resource, file, manual: l.get("manualShutdown").and_then(|v| v.as_bool()).unwrap_or(false) })
}

/// Conteúdo de uma tela `.json` (title, text, rules[], color, image) por cima do que veio do info.json.
/// `image` relativa ("fundo.png") vira `/files/<recurso>/fundo.png` (o arquivo precisa estar em `files`).
pub fn apply_loadscreen_json(info: &mut Info, ls: &Loadscreen, body: &str) -> bool {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let Some(o) = j.as_object() else { return false };
    let s = |k: &str| o.get(k).and_then(|v| v.as_str()).map(str::to_string);
    if let Some(t) = s("title") {
        info.title = clip(&t, 80);
    }
    if let Some(t) = s("text") {
        info.text = clip(&t, 1200);
    }
    if let Some(c) = s("color").as_deref().and_then(parse_color) {
        info.color = Some(c);
    }
    if let Some(r) = o.get("rules").and_then(|v| v.as_array()) {
        info.rules = r.iter().filter_map(|v| v.as_str()).take(20).map(|t| clip(t, 200)).collect();
    }
    if let Some(img) = s("image") {
        info.image_ref = if img.starts_with('/') || img.starts_with("http://") || img.starts_with("https://") {
            img
        } else if crate::scripts::safe_path(&img) {
            format!("/files/{}/{}", ls.resource, img)
        } else {
            String::new()
        };
    }
    true
}

/// Busca tudo do servidor (rode numa linha de execução separada).
/// Devolve as informações (se o servidor respondeu), a imagem, linhas para o registro e a
/// tela de carregamento do servidor (None = o servidor não tem: nada é desenhado).
/// Só o `info.json` (nome, jogadores): a presença do Discord (discord.rs) relê a cada minuto.
pub fn fetch_info(server: SocketAddr) -> Option<Info> {
    parse_info(&String::from_utf8_lossy(&http_get(&server.to_string(), "/info.json", MAX_JSON)?))
}

pub fn fetch(server: SocketAddr) -> (Option<Info>, Option<Image>, Vec<String>, Option<Loadscreen>) {
    let mut log = Vec::new();
    let Some(body) = http_get(&server.to_string(), "/info.json", MAX_JSON) else {
        log.push(format!("carregando: {server} nao respondeu o info.json; sem tela de carregamento"));
        return (None, None, log, None);
    };
    let Some(mut info) = parse_info(&String::from_utf8_lossy(&body)) else {
        log.push("carregando: info.json invalido; sem tela de carregamento".into());
        return (None, None, log, None);
    };
    let ls = http_get(&server.to_string(), "/resources.json", 4 << 20).and_then(|b| parse_loadscreen_index(&String::from_utf8_lossy(&b)));
    match &ls {
        None => log.push("carregando: o servidor nao tem recurso com loadscreen; nenhuma camada sera desenhada".into()),
        Some(l) => {
            log.push(format!("carregando: loadscreen {}/{}{}", l.resource, l.file, if l.manual { " (manual_shutdown)" } else { "" }));
            if l.file.ends_with(".json") {
                match http_get(&server.to_string(), &format!("/files/{}/{}", l.resource, l.file), MAX_JSON) {
                    Some(b) if apply_loadscreen_json(&mut info, l, &String::from_utf8_lossy(&b)) => {}
                    _ => log.push("carregando: o arquivo do loadscreen nao baixou ou nao e JSON valido; uso o texto do info.json".into()),
                }
            } else {
                log.push("carregando: loadscreen HTML nao e desenhado dentro do jogo (sem navegador); uso o desenho nativo com o texto do info.json".into());
            }
        }
    }
    let mut image = None;
    if ls.is_some() && !info.image_ref.is_empty() {
        match image_location(&info.image_ref, server) {
            None => log.push(format!(
                "carregando: imagem \"{}\" nao baixada (dentro do jogo so http:// ou /files/<recurso>/<arquivo>)",
                info.image_ref
            )),
            Some((host, path)) => match http_get(&host, &path, MAX_IMAGE_BYTES).map(|b| decode_image(&b)) {
                Some(Ok(img)) => {
                    log.push(format!("carregando: imagem {}x{} baixada", img.w, img.h));
                    image = Some(img);
                }
                Some(Err(e)) => log.push(format!("carregando: imagem nao abriu ({e})")),
                None => log.push(format!("carregando: imagem nao baixou de {host}{path}")),
            },
        }
    }
    (Some(info), image, log, ls)
}

// ---------------------------------------------------------------- tela

/// Em que parte da entrada o jogador está.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Mapa = 0,
    Conectando = 1,
    Personagem = 2,
    Pronto = 3,
}

impl Stage {
    fn label(self) -> &'static str {
        match self {
            Stage::Mapa => t("Carregando o mapa", "Loading the map", "Chargement de la carte"),
            Stage::Conectando => t("Conectando ao servidor", "Connecting to the server", "Connexion au serveur"),
            Stage::Personagem => t("Carregando seu personagem", "Loading your character", "Chargement de votre personnage"),
            Stage::Pronto => t("Pronto", "Ready", "Prêt"),
        }
    }
}

const FADE: Duration = Duration::from_millis(700);
const FULL_HOLD: Duration = Duration::from_millis(900);

/// A tela de carregamento: estado, animação da barra e o fundo já pronto.
pub struct Loading {
    pub info: Option<Info>,
    image: Option<Image>,
    started: Instant,
    stage: Stage,
    stage_at: Instant,
    shown: f32,
    last_tick: Instant,
    done_at: Option<Instant>,
    finished: bool,
    background: Option<(u32, u32, bool, Vec<u8>)>,
    /// v137: a imagem parada (tudo menos barra, % e relógio) e a chave do que ela mostra.
    base: Option<(String, Vec<u8>)>,
    /// Texto do servidor enquanto a entrada espera (deferrals.update), mostrado no quadro da direita.
    pub servidor_diz: String,
}

impl Loading {
    pub fn new(now: Instant) -> Loading {
        Loading {
            info: None,
            image: None,
            started: now,
            stage: Stage::Mapa,
            stage_at: now,
            shown: 0.0,
            last_tick: now,
            done_at: None,
            finished: false,
            background: None,
            base: None,
            servidor_diz: String::new(),
        }
    }

    pub fn set_server(&mut self, info: Option<Info>, image: Option<Image>) {
        self.info = info;
        self.image = image;
        self.background = None;
    }

    /// Avança a etapa (nunca volta).
    pub fn advance(&mut self, stage: Stage, now: Instant) {
        if stage > self.stage {
            self.stage = stage;
            self.stage_at = now;
            if stage == Stage::Pronto {
                self.done_at = Some(now);
            }
        }
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Ainda deve aparecer na tela?
    /// Progresso mostrado (0..1), para o `loadProgress` de um loadscreen HTML.
    pub fn progresso(&self) -> f32 {
        self.shown
    }

    pub fn active(&self) -> bool {
        !self.finished
    }

    /// Termina na hora (sem loadscreen no servidor, ou `ShutdownLoadingScreenNui()` de um script).
    pub fn finish(&mut self) {
        self.finished = true;
    }

    /// Quanto da tela aparece (1 = toda; cai a 0 no fim).
    fn opacity(&self, now: Instant) -> f32 {
        match self.done_at {
            None => 1.0,
            Some(t) => {
                let since = now.saturating_duration_since(t);
                if since <= FULL_HOLD {
                    1.0
                } else {
                    1.0 - (since - FULL_HOLD).as_secs_f32() / FADE.as_secs_f32()
                }
            }
        }
    }

    /// Barra: anda devagar dentro de cada etapa e pula quando a etapa muda.
    fn goal(&self, now: Instant) -> f32 {
        if self.stage == Stage::Pronto {
            return 1.0;
        }
        let base = self.stage as u8 as f32 / 3.0;
        let next = (self.stage as u8 as f32 + 1.0) / 3.0;
        let within = 1.0 - (-now.saturating_duration_since(self.stage_at).as_secs_f32() / 25.0).exp();
        base + (next - base) * 0.85 * within
    }

    /// Atualiza a animação; devolve se a tela acabou de terminar.
    pub fn tick(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32().min(0.5);
        self.last_tick = now;
        let goal = self.goal(now);
        self.shown += (goal - self.shown) * (dt * 3.0).min(1.0);
        if !self.finished && self.opacity(now) <= 0.0 {
            self.finished = true;
            return true;
        }
        false
    }

    fn accent(&self) -> Rgba {
        match self.info.as_ref().and_then(|i| i.color) {
            Some((r, g, b)) => Rgba(r, g, b, 1.0),
            None => ACCENT,
        }
    }

    /// Fundo (imagem cobrindo a tela ou o fundo padrão, escurecido, com o degradê
    /// de baixo), guardado pronto para não refazer a cada quadro.
    fn background(&mut self, w: u32, h: u32) -> &[u8] {
        let has_img = self.image.is_some();
        let stale = !matches!(&self.background, Some((bw, bh, bi, _)) if *bw == w && *bh == h && *bi == has_img);
        if stale {
            let mut px = vec![0u8; w as usize * h as usize * 4];
            for y in 0..h {
                // degradê de baixo: até 95% de roxo escuro na parte de baixo
                let fy = y as f32 / h as f32;
                let g = ((fy - 0.45) / 0.55).clamp(0.0, 1.0);
                let g = g * g * (3.0 - 2.0 * g) * 0.95;
                for x in 0..w {
                    let (mut r, mut gg, mut b) = match &self.image {
                        Some(img) => sample_cover(img, x, y, w, h),
                        None => default_bg(x, y, w, h),
                    };
                    // escurece a imagem (0.55) para o texto aparecer
                    let dim = if self.image.is_some() { 0.55 } else { 1.0 };
                    r *= dim;
                    gg *= dim;
                    b *= dim;
                    r = r * (1.0 - g) + 12.0 * g;
                    gg = gg * (1.0 - g) + 10.0 * g;
                    b = b * (1.0 - g) + 8.0 * g;
                    let i = (y as usize * w as usize + x as usize) * 4;
                    px[i] = r.round().clamp(0.0, 255.0) as u8;
                    px[i + 1] = gg.round().clamp(0.0, 255.0) as u8;
                    px[i + 2] = b.round().clamp(0.0, 255.0) as u8;
                    px[i + 3] = 255;
                }
            }
            self.background = Some((w, h, has_img, px));
        }
        &self.background.as_ref().unwrap().3
    }

    /// Desenha a tela inteira em `cv` (do tamanho da saída do jogo).
    /// Desenha a tela inteira (usado nos testes e no fim, quando some).
    pub fn draw(&mut self, cv: &mut Canvas, fonts: &mut Fonts, now: Instant) {
        self.pintar(cv, fonts, now, true, true);
        let o = self.opacity(now).clamp(0.0, 1.0);
        if o < 1.0 {
            for p in cv.px.iter_mut() {
                *p = (f32::from(*p) * o).round() as u8;
            }
        }
    }

    /// O que a parte parada da tela mostra: mudou, refaz a imagem parada inteira.
    fn chave(&self, w: u32, h: u32, now: Instant) -> String {
        let info = self.info.clone().unwrap_or_default();
        let dica = self.stage == Stage::Mapa && now.saturating_duration_since(self.started) > Duration::from_secs(25);
        format!(
            "{w}x{h}|{:?}|{}|{}|{}|{}|{}|{}|{:?}|{}/{}|{}|{}",
            self.stage, self.servidor_diz, info.title, info.name, info.text, info.description, self.image.is_some(),
            info.rules, info.players, info.max_players, dica, self.stage >= Stage::Personagem
        )
    }

    /// v137: tela a 60 quadros. A parte parada fica pronta numa imagem guardada; a cada quadro só a barra, a % e o
    /// relógio são apagados (copiando da imagem guardada) e pintados de novo. Devolve o retângulo que mudou (None =
    /// nada). Sumindo no fim: a tela inteira, como antes.
    pub fn draw_rapido(&mut self, cv: &mut Canvas, fonts: &mut Fonts, now: Instant) -> Option<(u32, u32, u32, u32)> {
        let (w, h) = (cv.w, cv.h);
        if self.opacity(now) < 1.0 {
            self.base = None;
            self.draw(cv, fonts, now);
            return Some((0, 0, w, h));
        }
        let k = self.chave(w, h, now);
        let pronta = matches!(&self.base, Some((bk, px)) if *bk == k && px.len() == cv.px.len());
        if !pronta {
            self.pintar(cv, fonts, now, true, false);
            self.base = Some((k, cv.px.clone()));
            self.pintar(cv, fonts, now, false, true);
            return Some((0, 0, w, h));
        }
        let rs = self.areas_moveis(w, h, fonts);
        if let Some((_, base)) = &self.base {
            let row = w as usize * 4;
            for &(x, y, rw, rh) in &rs {
                for j in y as usize..(y + rh) as usize {
                    let a = j * row + x as usize * 4;
                    let b = a + rw as usize * 4;
                    cv.px[a..b].copy_from_slice(&base[a..b]);
                }
            }
        }
        self.pintar(cv, fonts, now, false, true);
        rs.into_iter().reduce(|a, b| crate::tela::union(Some(a), Some(b)).unwrap_or(a))
    }

    /// Retângulos da barra, da % e do relógio (com folga), dentro da tela.
    fn areas_moveis(&self, w: u32, h: u32, fonts: &mut Fonts) -> Vec<(u32, u32, u32, u32)> {
        let s = h as f32 / 1080.0;
        let px = |v: f32| (v * s).round().max(8.0) as u16;
        let right = (320.0 * s).round();
        let x = (48.0 * s).round();
        let bottom = h as f32 - (44.0 * s).round();
        let col_w = w as f32 - x * 2.0 - right - (40.0 * s).round();
        let bar_h = (4.0 * s).round().max(2.0);
        let bar_y = bottom - bar_h;
        let step_px = px(22.0);
        let y = bar_y - 12.0 * s - f32::from(step_px) * 1.2;
        let pw = fonts.width(Face::Body, px(18.0), "100%") + 8.0 * s;
        let qx = w as f32 - (48.0 * s).round() - right;
        let qy = bottom - (150.0 * s).round();
        let tw = fonts.width(Face::Body, px(17.0), "999:59") + 8.0 * s;
        let f = |x: f32, y: f32, rw: f32, rh: f32| {
            let (x0, y0) = ((x - 2.0).max(0.0) as u32, (y - 2.0).max(0.0) as u32);
            let x1 = ((x + rw + 2.0).ceil() as u32).min(w);
            let y1 = ((y + rh + 2.0).ceil() as u32).min(h);
            (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
        };
        vec![
            f(x, bar_y, col_w, bar_h),
            f(x + col_w - pw, y, pw, f32::from(px(18.0)) * 1.6 + 3.0 * s),
            f(qx + 22.0 * s, qy + 104.0 * s, tw, f32::from(px(17.0)) * 1.6),
        ]
    }

    /// `parado`: fundo, textos, quadros e o trilho da barra. `movel`: o enchimento da barra, a % e o relógio.
    fn pintar(&mut self, cv: &mut Canvas, fonts: &mut Fonts, now: Instant, parado: bool, movel: bool) {
        let (w, h) = (cv.w, cv.h);
        if parado {
            cv.px.copy_from_slice(self.background(w, h));
        }
        let s = h as f32 / 1080.0;
        let px = |v: f32| (v * s).round().max(8.0) as u16;
        let acc = self.accent();
        let white = Rgba(243, 236, 224, 1.0); // cores do sistema Ouro (docs/design/SISTEMA.md)
        let soft = Rgba(185, 174, 155, 1.0);
        let softer = Rgba(124, 115, 101, 0.9);
        let panel = Rgba(12, 10, 8, 0.72);
        let info = self.info.clone().unwrap_or_default();

        // logo 6M no canto
        let lx = (48.0 * s).round();
        let ly = (36.0 * s).round();
        if parado {
            let after = fonts.draw(cv, Face::Cond, px(40.0), lx, ly, "multi", white, false);
            fonts.draw(cv, Face::Cond, px(40.0), after + 4.0 * s, ly, "SIX", acc, false);
        }

        let right = (320.0 * s).round();
        let x = (48.0 * s).round();
        let bottom = h as f32 - (44.0 * s).round();
        let col_w = w as f32 - x * 2.0 - right - (40.0 * s).round();

        // quadro da direita: jogadores e endereço
        let (qx, qy) = (w as f32 - (48.0 * s).round() - right, bottom - (150.0 * s).round());
        if parado {
        cv.rect(qx, qy, right, (150.0 * s).round(), 4.0 * s, panel);
        fonts.draw(cv, Face::Cond, px(22.0), qx + 22.0 * s, qy + 20.0 * s, t("JOGADORES", "PLAYERS", "JOUEURS"), white, false);
        let pl = if info.max_players > 0 { format!("{}/{}", info.players, info.max_players) } else { info.players.to_string() };
        let pw = fonts.width(Face::Cond, px(34.0), &pl);
        fonts.draw(cv, Face::Cond, px(34.0), qx + right - 22.0 * s - pw, qy + 14.0 * s, &pl, white, false);
        cv.rect(qx + 22.0 * s, qy + 58.0 * s, right - 44.0 * s, (1.0 * s).max(1.0), 0.0, Rgba(255, 255, 255, 0.14));
        let estado = if self.stage >= Stage::Personagem {
            t("Conectado", "Connected", "Connecté").to_string()
        } else if !self.servidor_diz.is_empty() {
            clip(&self.servidor_diz, 34)
        } else {
            t("Aguardando o jogo", "Waiting for the game", "En attente du jeu").to_string()
        };
        fonts.draw(cv, Face::Body, px(17.0), qx + 22.0 * s, qy + 76.0 * s, &estado, soft, false);
        }
        if movel {
        let tempo = now.saturating_duration_since(self.started).as_secs();
        let t = format!("{}:{:02}", tempo / 60, tempo % 60);
        fonts.draw(cv, Face::Body, px(17.0), qx + 22.0 * s, qy + 104.0 * s, &t, softer, false);
        }

        // regras, acima do quadro de jogadores
        if parado && !info.rules.is_empty() {
            let rw = right - 44.0 * s;
            let top_limit = 120.0 * s;
            let rpx = px(16.0);
            let lh = (22.0 * s).round();
            let mut lines: Vec<String> = Vec::new();
            let mut hgt = 58.0 * s;
            'regras: for (i, r) in info.rules.iter().enumerate() {
                let wrapped = fonts.wrap(Face::Body, rpx, &format!("{}.  {r}", i + 1), rw, 0.0);
                let need = wrapped.len() as f32 * lh + 8.0 * s;
                if qy - 16.0 * s - (hgt + need) < top_limit {
                    break 'regras;
                }
                hgt += need;
                lines.extend(wrapped);
                lines.push(String::new());
            }
            if !lines.is_empty() {
                let ry = qy - 16.0 * s - hgt;
                cv.rect(qx, ry, right, hgt, 4.0 * s, panel);
                fonts.draw(cv, Face::Cond, px(22.0), qx + 22.0 * s, ry + 18.0 * s, t("REGRAS", "RULES", "RÈGLES"), acc, false);
                let mut yy = ry + 52.0 * s;
                for l in &lines {
                    if l.is_empty() {
                        yy += 8.0 * s;
                        continue;
                    }
                    fonts.draw(cv, Face::Body, rpx, qx + 22.0 * s, yy, l, soft, false);
                    yy += lh;
                }
            }
        }

        // coluna da esquerda, de baixo para cima: barra, etapa, mensagem, nome
        let bar_h = (4.0 * s).round().max(2.0);
        let bar_y = bottom - bar_h;
        if parado {
            cv.rect(x, bar_y, col_w, bar_h, bar_h / 2.0, Rgba(255, 255, 255, 0.22));
        }
        let fill = col_w * self.shown.clamp(0.0, 1.0);
        if movel && fill > 0.5 {
            cv.rect(x, bar_y, fill, bar_h, bar_h / 2.0, acc);
        }
        let step_px = px(22.0);
        let mut y = bar_y - 12.0 * s - f32::from(step_px) * 1.2;
        if movel {
            let pct = format!("{}%", (self.shown.clamp(0.0, 1.0) * 100.0) as u32);
            let pw = fonts.width(Face::Body, px(18.0), &pct);
            fonts.draw(cv, Face::Body, px(18.0), x + col_w - pw, y + 3.0 * s, &pct, soft, false);
        }
        if !parado {
            return;
        }
        fonts.draw(cv, Face::Body, step_px, x, y, self.stage.label(), white, true);
        if self.stage == Stage::Mapa && now.saturating_duration_since(self.started) > Duration::from_secs(25) {
            // o jogo pede uma tecla no fim do carregamento e a tela cobre o aviso; as teclas passam para o jogo
            y -= 30.0 * s;
            fonts.draw(cv, Face::Body, px(19.0), x, y, t(
                "Se demorar, aperte ENTER (ou a tecla de continuar do jogo) - o jogo pode estar esperando.",
                "If it takes too long, press ENTER (or the game's continue key) - the game may be waiting.",
                "Si c'est trop long, appuyez sur ENTRÉE (ou la touche pour continuer du jeu) - le jeu attend peut-être.",
            ), acc, true);
        }
        y -= 40.0 * s;
        let desc = if !info.text.is_empty() {
            info.text.clone()
        } else if !info.description.is_empty() {
            info.description.clone()
        } else {
            t(
                "Boas-vindas! A mensagem do dono do servidor aparece aqui.",
                "Welcome! The server owner's message shows up here.",
                "Bienvenue ! Le message du propriétaire du serveur s'affiche ici.",
            )
            .to_string()
        };
        let dpx = px(19.0);
        let dlh = (27.0 * s).round();
        let mut dl: Vec<String> = desc.split('\n').flat_map(|p| fonts.wrap(Face::Body, dpx, p, col_w.min(620.0 * s), 0.0)).collect();
        dl.truncate(6);
        y -= dl.len() as f32 * dlh;
        for (i, l) in dl.iter().enumerate() {
            fonts.draw(cv, Face::Body, dpx, x, y + i as f32 * dlh, l, soft, true);
        }
        let name = {
            let n = if !info.title.is_empty() { &info.title } else if !info.name.is_empty() { &info.name } else { "6M" };
            n.to_uppercase()
        };
        let mut npx = px(96.0);
        while npx > px(40.0) && fonts.width(Face::Cond, npx, &name) > col_w {
            npx -= 4;
        }
        y -= 14.0 * s + f32::from(npx) * 1.05;
        fonts.draw(cv, Face::Cond, npx, x, y, &name, white, true);
        y -= 6.0 * s + f32::from(px(22.0)) * 1.2;
        spaced(fonts, cv, px(22.0), x, y, t("ENTRANDO NO SERVIDOR", "JOINING THE SERVER", "CONNEXION AU SERVEUR"), 2.0 * s, acc);
    }
}

/// Texto com espaço extra entre as letras.
fn spaced(fonts: &mut Fonts, cv: &mut Canvas, px: u16, x: f32, y: f32, text: &str, gap: f32, c: Rgba) {
    let mut pen = x;
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        pen = fonts.draw(cv, Face::Cond, px, pen, y, ch.encode_utf8(&mut buf), c, false) + gap;
    }
}

/// Pixel da imagem que cobre a tela inteira (corta as sobras, centralizada).
fn sample_cover(img: &Image, x: u32, y: u32, w: u32, h: u32) -> (f32, f32, f32) {
    let scale = (w as f32 / img.w as f32).max(h as f32 / img.h as f32);
    let ox = (img.w as f32 * scale - w as f32) / 2.0;
    let oy = (img.h as f32 * scale - h as f32) / 2.0;
    let sx = (((x as f32 + 0.5 + ox) / scale) as u32).min(img.w - 1);
    let sy = (((y as f32 + 0.5 + oy) / scale) as u32).min(img.h - 1);
    let i = (sy as usize * img.w as usize + sx as usize) * 4;
    let a = f32::from(img.px[i + 3]) / 255.0;
    (f32::from(img.px[i]) * a, f32::from(img.px[i + 1]) * a, f32::from(img.px[i + 2]) * a)
}

/// Fundo padrão: roxo escuro com uma luz rosa suave no canto de cima.
fn default_bg(x: u32, y: u32, w: u32, h: u32) -> (f32, f32, f32) {
    let fx = x as f32 / w as f32;
    let fy = y as f32 / h as f32;
    let d = ((fx - 0.78).powi(2) * 1.6 + (fy - 0.12).powi(2)).sqrt();
    let glow = (1.0 - d / 0.75).clamp(0.0, 1.0).powi(2);
    let base = (22.0 - 10.0 * fy, 14.0 - 6.0 * fy, 38.0 - 12.0 * fy);
    (base.0 + 120.0 * glow * 0.35, base.1 + 40.0 * glow * 0.35, base.2 + 90.0 * glow * 0.35)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_info_com_tela() {
        let j = r##"{"name":"Base 6M","description":"desc","players":3,"maxPlayers":64,
            "loadingScreen":{"title":"Cidade","text":"Oi","color":"#ff5fa2","image":"/files/base-6m/fundo.png","rules":["Sem RDM","Respeite"]}}"##;
        let i = parse_info(j).unwrap();
        assert_eq!(i.name, "Base 6M");
        assert_eq!((i.players, i.max_players), (3, 64));
        assert_eq!(i.title, "Cidade");
        assert_eq!(i.color, Some((255, 95, 162)));
        assert_eq!(i.rules.len(), 2);
        assert_eq!(i.image_ref, "/files/base-6m/fundo.png");
    }

    #[test]
    fn info_sem_tela_e_lixo() {
        let i = parse_info(r#"{"name":"X","players":-1}"#).unwrap();
        assert_eq!(i.players, 0);
        assert!(i.title.is_empty() && i.color.is_none());
        assert!(parse_info("nao e json").is_none());
        assert!(parse_info("[1,2]").is_none());
        assert_eq!(parse_color("#12ab"), None);
        assert_eq!(parse_color("123456"), None);
    }

    #[test]
    fn onde_buscar_imagem() {
        let srv: SocketAddr = "127.0.0.1:30120".parse().unwrap();
        assert_eq!(image_location("/files/a/b.png", srv), Some(("127.0.0.1:30120".into(), "/files/a/b.png".into())));
        assert_eq!(image_location("http://ex.com/x.jpg", srv), Some(("ex.com:80".into(), "/x.jpg".into())));
        assert_eq!(image_location("http://ex.com:8080", srv), Some(("ex.com:8080".into(), "/".into())));
        assert_eq!(image_location("https://ex.com/x.jpg", srv), None);
        assert_eq!(image_location("", srv), None);
    }

    #[test]
    fn corpo_http() {
        assert_eq!(http_body(b"HTTP/1.0 200 OK\r\nA: b\r\n\r\nabc"), Some(&b"abc"[..]));
        assert_eq!(http_body(b"HTTP/1.0 404 Not Found\r\n\r\nx"), None);
        assert_eq!(http_body(b"lixo"), None);
    }

    #[test]
    fn decodifica_png() {
        // PNG 2x1 RGB feito aqui mesmo
        let mut bytes = Vec::new();
        {
            let mut e = png::Encoder::new(&mut bytes, 2, 1);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            let mut wr = e.write_header().unwrap();
            wr.write_image_data(&[255, 0, 0, 0, 0, 255]).unwrap();
        }
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.w, img.h), (2, 1));
        assert_eq!(img.px, vec![255, 0, 0, 255, 0, 0, 255, 255]);
        assert!(decode_image(b"GIF89a").is_err());
    }

    #[test]
    fn etapas_e_fim() {
        let t0 = Instant::now();
        let mut l = Loading::new(t0);
        l.advance(Stage::Conectando, t0);
        l.advance(Stage::Mapa, t0); // nunca volta
        assert_eq!(l.stage(), Stage::Conectando);
        assert!(!l.tick(t0 + Duration::from_secs(1)));
        let fim = t0 + Duration::from_secs(2);
        l.advance(Stage::Pronto, fim);
        assert!(l.active());
        assert!(!l.tick(fim + Duration::from_millis(500)));
        assert!(l.tick(fim + FULL_HOLD + FADE + Duration::from_millis(10)));
        assert!(!l.active());
    }

    #[test]
    fn desenha_sem_e_com_imagem() {
        let t0 = Instant::now();
        let mut fonts = Fonts::load();
        let mut cv = Canvas::new(640, 360);
        let mut l = Loading::new(t0);
        l.draw(&mut cv, &mut fonts, t0);
        assert!(cv.px.chunks_exact(4).all(|p| p[3] == 255), "fundo opaco");
        let info = parse_info(r##"{"name":"Base","loadingScreen":{"rules":["a","b"],"color":"#00ff00"}}"##);
        let img = Image { w: 2, h: 2, px: vec![200; 16] };
        l.set_server(info, Some(img));
        l.advance(Stage::Pronto, t0);
        l.draw(&mut cv, &mut fonts, t0 + FULL_HOLD + FADE / 2);
        let a = cv.px[3];
        assert!(a > 60 && a < 200, "sumindo pela metade: {a}");
    }

    /// `cargo test -p sixm-client carregando_preview -- --ignored` grava uma prévia.
    #[test]
    #[ignore]
    fn carregando_preview() {
        let t0 = Instant::now();
        let mut fonts = Fonts::load();
        let mut cv = Canvas::new(1920, 1080);
        let mut l = Loading::new(t0);
        l.set_server(
            parse_info(r#"{"name":"Base 6M (exemplo estilo vRP)","description":"Servidor de exemplo: identidade, dinheiro, empregos, inventario, garagem, chat RP.","players":1,"maxPlayers":64,"loadingScreen":{"rules":["Respeite todos os jogadores","Nada de RDM ou VDM","Fale em portugues no chat"]}}"#),
            None,
        );
        l.advance(Stage::Conectando, t0);
        l.shown = 0.46;
        l.draw(&mut cv, &mut fonts, t0 + Duration::from_secs(14));
        let mut f = std::fs::File::create(std::env::temp_dir().join("carregando.png")).unwrap();
        let mut e = png::Encoder::new(&mut f, 1920, 1080);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&cv.px).unwrap();
    }
}

#[cfg(test)]
mod loadscreen_tests {
    use super::*;

    #[test]
    fn loadscreen_index_and_json() {
        assert_eq!(parse_loadscreen_index(r#"{"revision":1,"resources":[],"loadscreen":null}"#), None);
        let l = parse_loadscreen_index(r#"{"resources":[],"loadscreen":{"resource":"tela","file":"tela.json","manualShutdown":true}}"#).unwrap();
        assert_eq!(l, Loadscreen { resource: "tela".into(), file: "tela.json".into(), manual: true });
        assert_eq!(parse_loadscreen_index(r#"{"loadscreen":{"resource":"..","file":"a.json"}}"#), None);
        let mut info = Info::default();
        assert!(apply_loadscreen_json(&mut info, &l, r##"{"title":"Cidade","text":"oi","rules":["a"],"color":"#ff8800","image":"fundo.png"}"##));
        assert_eq!(info.title, "Cidade");
        assert_eq!(info.rules, vec!["a".to_string()]);
        assert_eq!(info.color, Some((255, 136, 0)));
        assert_eq!(info.image_ref, "/files/tela/fundo.png");
    }
}
