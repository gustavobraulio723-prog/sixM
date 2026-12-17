//! A camada do 6M com as páginas HTML (v113c): a parte que junta o desenho do laço principal (chat, nomes,
//! telas de script — `tela.rs`) com as páginas do multisix-nui.exe (`nui_html.rs`) e a seta do mouse, e entrega
//! ao VODKA (`tela::win::Layer`).
//!
//! Antes isso tudo rodava no laço principal do cliente, que dorme 50 ms por volta e gastava ~10 ms por volta
//! (~16 voltas por segundo): as páginas apareciam no máximo a ~16 quadros por segundo, a seta e os cliques
//! andavam no mesmo passo, e cada quadro copiava e misturava a tela inteira (3440x1440 = 20 MB) várias vezes.
//! Agora uma linha de execução própria acorda a cada ~1 ms, lê só o retângulo que mudou, mistura só ele,
//! manda a seta/clique/teclas direto para a página e entrega no máximo um quadro por present do jogo.
//!
//! `Compose` (a mistura) não depende do Windows e tem teste.

use crate::nui_html::{composite_rect, Rect};
use crate::tela::Canvas;

/// União de dois retângulos (None = nada).
pub fn union(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    crate::tela::union(a, b)
}

/// Onde a seta do mouse desenha (ponta em x, y; escala s): igual a `Canvas::cursor`.
pub fn cursor_rect(x: i32, y: i32, s: f32, w: u32, h: u32) -> Option<Rect> {
    let x0 = (x as f32 - 3.0 * s).floor().max(0.0) as u32;
    let y0 = (y as f32 - 3.0 * s).floor().max(0.0) as u32;
    let x1 = ((x as f32 + 16.0 * s).ceil().max(0.0) as u32).min(w);
    let y1 = ((y as f32 + 24.0 * s).ceil().max(0.0) as u32).min(h);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// A imagem final: base (laço principal) + páginas + seta.
pub struct Compose {
    pub base: Canvas,
    pub out: Canvas,
}

impl Compose {
    pub fn new(w: u32, h: u32) -> Compose {
        Compose { base: Canvas::new(w, h), out: Canvas::new(w, h) }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.base.w, self.base.h)
    }

    /// Copia `r` de `cv` para a base (mesmo tamanho).
    pub fn set_base(&mut self, cv: &Canvas, r: Rect) {
        copy_rect(&mut self.base.px, &cv.px, cv.w, r);
    }

    /// Refaz `r` da imagem final.
    pub fn render(&mut self, nui: Option<(&[u8], u32, u32)>, cursor: Option<(i32, i32, f32)>, r: Rect) {
        self.render_com(None, nui, cursor, r)
    }

    /// Como `render`, com um fundo opaco por baixo de tudo (`fundo`, v116c: tela de personagem).
    pub fn render_com(&mut self, fundo: Option<[u8; 4]>, nui: Option<(&[u8], u32, u32)>, cursor: Option<(i32, i32, f32)>, r: Rect) {
        let (w, h) = (self.out.w, self.out.h);
        let r = clip(r, w, h);
        if r.2 == 0 || r.3 == 0 {
            return;
        }
        match fundo {
            Some(c) => {
                fill_rect(&mut self.out.px, w, r, c);
                composite_rect(&mut self.out.px, w, h, &self.base.px, w, h, r);
            }
            None => copy_rect(&mut self.out.px, &self.base.px, w, r),
        }
        if let Some((px, nw, nh)) = nui {
            composite_rect(&mut self.out.px, w, h, px, nw, nh, r);
        }
        if let Some((x, y, s)) = cursor {
            if cursor_rect(x, y, s, w, h).is_some_and(|c| intersects(c, r)) {
                self.out.cursor(x as f32, y as f32, s);
            }
        }
    }
}

fn clip(r: Rect, w: u32, h: u32) -> Rect {
    let x = r.0.min(w);
    let y = r.1.min(h);
    (x, y, r.2.min(w - x), r.3.min(h - y))
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Cor do fundo da tela de personagem (RGBA, opaco): quase preto quente, igual ao das páginas.
pub const FUNDO_SELECAO: [u8; 4] = [13, 12, 10, 255];

fn fill_rect(dst: &mut [u8], w: u32, r: Rect, c: [u8; 4]) {
    let stride = w as usize * 4;
    for j in r.1 as usize..(r.1 + r.3) as usize {
        let a = j * stride + r.0 as usize * 4;
        let b = a + r.2 as usize * 4;
        if b <= dst.len() {
            for p in dst[a..b].chunks_exact_mut(4) {
                p.copy_from_slice(&c);
            }
        }
    }
}

fn copy_rect(dst: &mut [u8], src: &[u8], w: u32, r: Rect) {
    let stride = w as usize * 4;
    for j in r.1 as usize..(r.1 + r.3) as usize {
        let a = j * stride + r.0 as usize * 4;
        let b = a + r.2 as usize * 4;
        if b <= dst.len() && b <= src.len() {
            dst[a..b].copy_from_slice(&src[a..b]);
        }
    }
}

/// Média e pior caso de uma medida em ms.
#[derive(Default, Clone, Copy)]
pub struct Stat {
    pub n: u64,
    pub total: f64,
    pub worst: f64,
}

impl Stat {
    pub fn add(&mut self, ms: f64) {
        self.n += 1;
        self.total += ms;
        self.worst = self.worst.max(ms);
    }
    pub fn avg(&self) -> f64 {
        if self.n == 0 { 0.0 } else { self.total / self.n as f64 }
    }
}

#[cfg(windows)]
pub use imp::Overlay;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::nui_html::{Reader, Sender, View};
    use crate::tela::win::Layer;
    use crate::tela::Key;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn timeBeginPeriod(ms: u32) -> u32;
    }

    struct Html {
        view: View,
        reader: Reader,
        tx: Sender,
        cursor: Option<(i32, i32)>,
        button: bool,
        next_t: u32,
        sent: VecDeque<(u32, Instant)>,
        last_frame: Option<Instant>,
    }

    struct State {
        layer: Layer,
        comp: Option<Compose>,
        base_visible: bool,
        input: bool,
        nui_on: bool,
        fundo: bool, // v116c: tela de personagem (fundo opaco por baixo)
        focus: Option<bool>, // página HTML com o foco: Some(mouse)
        html: Option<Html>,
        dirty: Option<Rect>,
        shown: bool,
        presents: u64,
        // v118c: tudo o que foi entregue desde o último present do jogo (o VODKA pode só subir o retângulo da
        // última entrega; entregas seguidas antes de um present perdiam o retângulo anterior)
        pend: Option<Rect>,
        pend_presents: u64,
        last_publish: Instant,
        // estatísticas (10 s)
        frames: u64,
        publishes: u64,
        compose: Stat,
        gap: Stat,
        latency: Stat,
        loop_late: Stat,
    }

    /// Compartilhado entre o laço principal e a linha de execução da NUI.
    pub struct Overlay {
        m: Mutex<State>,
    }

    impl Overlay {
        /// Abre a camada e liga a linha de execução (uma por processo).
        pub fn start(layer: Layer) -> Arc<Overlay> {
            let o = Arc::new(Overlay {
                m: Mutex::new(State {
                    layer,
                    comp: None,
                    base_visible: false,
                    input: false,
                    nui_on: true,
                    fundo: false,
                    focus: None,
                    html: None,
                    dirty: None,
                    shown: false,
                    presents: 0,
                    pend: None,
                    pend_presents: 0,
                    last_publish: Instant::now(),
                    frames: 0,
                    publishes: 0,
                    compose: Stat::default(),
                    gap: Stat::default(),
                    latency: Stat::default(),
                    loop_late: Stat::default(),
                }),
            });
            let weak = Arc::downgrade(&o);
            let _ = std::thread::Builder::new().name("sixm-nui".into()).spawn(move || {
                // SAFETY: chamada simples do Win32; Sleep(1) passa a durar ~1 ms (o padrão é 15,6 ms).
                unsafe { timeBeginPeriod(1) };
                loop {
                    let Some(o) = weak.upgrade() else { break };
                    let ativo = o.lock().html.is_some();
                    let t = Instant::now();
                    let pedido = if ativo { Duration::from_millis(1) } else { Duration::from_millis(20) };
                    std::thread::sleep(pedido);
                    let mut s = o.lock();
                    if ativo {
                        let atraso = t.elapsed().saturating_sub(pedido).as_secs_f64() * 1000.0;
                        s.loop_late.add(atraso);
                    }
                    s.step();
                }
            });
            o
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, State> {
            self.m.lock().unwrap_or_else(|e| e.into_inner())
        }

        pub fn output(&self) -> (u32, u32) {
            self.lock().layer.output()
        }

        pub fn presents(&self) -> u64 {
            self.lock().layer.presents()
        }

        /// A base ainda não existe neste tamanho: o laço principal tem que desenhar (mesmo sem nada dele).
        pub fn needs_base(&self, w: u32, h: u32) -> bool {
            self.lock().comp.as_ref().is_none_or(|c| c.size() != (w, h))
        }

        /// O laço principal desenhou `cv` (chat, nomes, telas de script; sem as páginas HTML).
        /// `part` = só isso mudou (None = tudo). `visible` = tem alguma coisa do laço na tela.
        pub fn set_base(&self, cv: &Canvas, input: bool, part: Option<Rect>, visible: bool) {
            let mut s = self.lock();
            let novo = s.comp.as_ref().is_none_or(|c| c.size() != (cv.w, cv.h));
            if novo {
                s.comp = Some(Compose::new(cv.w, cv.h));
            }
            let r = part.filter(|_| !novo && visible && s.base_visible).unwrap_or((0, 0, cv.w, cv.h));
            if let Some(c) = s.comp.as_mut() {
                c.set_base(cv, r);
            }
            s.base_visible = visible;
            s.input = input;
            s.dirty = union(s.dirty, Some(r));
            s.flush(true);
        }

        /// Nada do laço principal na tela, e as páginas também não (tela de carregamento sem página).
        pub fn hide(&self) {
            let mut s = self.lock();
            s.base_visible = false;
            s.nui_on = false;
            s.flush(true);
        }

        /// As páginas HTML aparecem (fora da tela de carregamento, ou com a loadscreen HTML).
        pub fn set_nui_on(&self, on: bool) {
            let mut s = self.lock();
            if s.nui_on != on {
                s.nui_on = on;
                s.dirty = Some((0, 0, u32::MAX / 2, u32::MAX / 2));
            }
        }

        /// Tela de personagem aberta (`SetCharacterSelect`): fundo opaco por baixo das páginas, para a câmera
        /// do jogo (atrás de um personagem que ainda não existe) não aparecer.
        pub fn set_fundo(&self, on: bool) {
            let mut s = self.lock();
            if s.fundo != on {
                s.fundo = on;
                s.dirty = Some((0, 0, u32::MAX / 2, u32::MAX / 2));
                s.flush(true);
            }
        }

        /// A página com o foco (`SetNuiFocus`): Some(mouse) ou None.
        pub fn set_focus(&self, focus: Option<bool>) {
            let mut s = self.lock();
            if s.focus != focus {
                s.focus = focus;
                if let Some(h) = s.html.as_mut() {
                    h.cursor = None; // a seta sai (tudo é redesenhado abaixo)
                    h.button = false;
                }
                s.dirty = Some((0, 0, u32::MAX / 2, u32::MAX / 2));
            }
        }

        /// O multisix-nui.exe abriu: daqui em diante os quadros e a entrada passam por aqui.
        pub fn attach_html(&self, view: View, tx: Sender) {
            let mut s = self.lock();
            s.html = Some(Html {
                view,
                reader: Reader::default(),
                tx,
                cursor: None,
                button: false,
                next_t: 1,
                sent: VecDeque::new(),
                last_frame: None,
            });
        }

        pub fn detach_html(&self) {
            let mut s = self.lock();
            s.html = None;
            s.dirty = Some((0, 0, u32::MAX / 2, u32::MAX / 2));
            s.flush(true);
        }

        /// Alguma página com coisa visível.
        pub fn nui_content(&self) -> bool {
            self.lock().html.as_ref().is_some_and(|h| h.reader.content)
        }

        /// Linha do log de desempenho (10 s) e zera as contas. None sem páginas.
        pub fn perf_line(&self, secs: f64) -> Option<String> {
            let mut s = self.lock();
            let h = s.html.as_ref()?;
            let modo = match h.reader.mode {
                1 => "placa",
                2 => "CapturePreview",
                _ => "?",
            };
            let line = format!(
                "perf nui: {:.0} quadros/s da pagina (modo {}), {:.0} entregas/s ao jogo, mistura {:.2} ms/quadro (pior {:.1}), intervalo entre quadros pior {:.0} ms, entrada->tela {:.0} ms media / {:.0} pior ({} medidas), atraso do laco da nui {:.2} ms",
                s.frames as f64 / secs,
                modo,
                s.publishes as f64 / secs,
                s.compose.avg(),
                s.compose.worst,
                s.gap.worst,
                s.latency.avg(),
                s.latency.worst,
                s.latency.n,
                s.loop_late.avg(),
            );
            s.frames = 0;
            s.publishes = 0;
            s.compose = Stat::default();
            s.gap = Stat::default();
            s.latency = Stat::default();
            s.loop_late = Stat::default();
            Some(line)
        }
    }

    impl State {
        /// Uma volta da linha de execução: entrada -> página, quadro novo da página, entrega ao jogo.
        fn step(&mut self) {
            let Some((w, h)) = self.comp.as_ref().map(|c| c.size()) else {
                return;
            };
            let focus = self.focus;
            let mut sujo: Option<Rect> = None;
            let s_cursor = (h as f32 / 1080.0).max(0.75);
            if let Some(hh) = self.html.as_mut() {
                let send = |hh: &mut Html, mut v: serde_json::Value| {
                    let t = hh.next_t;
                    hh.next_t += 1;
                    v["t"] = t.into();
                    hh.tx.send(&v);
                    hh.sent.push_back((t, Instant::now()));
                    if hh.sent.len() > 64 {
                        hh.sent.pop_front();
                    }
                };
                if let Some(mouse) = focus {
                    if mouse {
                        // o jogo prende e esconde o cursor do Windows: solta e desenha a nossa seta
                        crate::tela::win::soltar_cursor();
                        if let Some((fx, fy)) = crate::tela::win::cursor() {
                            let c = ((fx * w as f32) as i32, (fy * h as f32) as i32);
                            if hh.cursor != Some(c) {
                                if let Some(o) = hh.cursor {
                                    sujo = union(sujo, cursor_rect(o.0, o.1, s_cursor, w, h));
                                }
                                sujo = union(sujo, cursor_rect(c.0, c.1, s_cursor, w, h));
                                hh.cursor = Some(c);
                                send(hh, serde_json::json!({"op": "mouse", "kind": "move", "x": c.0, "y": c.1}));
                            }
                        }
                        // clique lido direto do Windows (a mensagem pode ir para outra janela do VODKA)
                        let apertado = crate::tela::win::mouse_esquerdo();
                        if apertado != hh.button {
                            hh.button = apertado;
                            let (cx, cy) = hh.cursor.unwrap_or((0, 0));
                            let kind = if apertado { "down" } else { "up" };
                            send(hh, serde_json::json!({"op": "mouse", "kind": kind, "x": cx, "y": cy, "button": 0}));
                        }
                    } else if let Some(o) = hh.cursor.take() {
                        sujo = union(sujo, cursor_rect(o.0, o.1, s_cursor, w, h));
                    }
                    // teclas para a página (as outras ficam para o laço principal)
                    let keys = crate::tela::win::take_keys_if(|k| {
                        matches!(k, Key::Char(_) | Key::Backspace | Key::Enter | Key::Escape | Key::Up | Key::Down | Key::Tab)
                            || (mouse && matches!(k, Key::MouseLeft | Key::Wheel(_)))
                    });
                    for key in keys {
                        let (cx, cy) = hh.cursor.unwrap_or((0, 0));
                        let vk = |v: u16| [serde_json::json!({"op": "key", "kind": "down", "vk": v}), serde_json::json!({"op": "key", "kind": "up", "vk": v})];
                        let cmds: Vec<serde_json::Value> = match key {
                            Key::Char(c) => vec![serde_json::json!({"op": "key", "kind": "char", "ch": c.to_string()})],
                            Key::Backspace => vk(8).to_vec(),
                            Key::Enter => vk(13).to_vec(),
                            Key::Escape => vk(27).to_vec(),
                            Key::Up => vk(38).to_vec(),
                            Key::Down => vk(40).to_vec(),
                            Key::Tab => vk(9).to_vec(),
                            Key::Wheel(n) => vec![serde_json::json!({"op": "mouse", "kind": "wheel", "x": cx, "y": cy, "delta": n * 120})],
                            _ => Vec::new(), // MouseLeft: o clique já foi pelo GetAsyncKeyState
                        };
                        for c in cmds {
                            send(hh, c);
                        }
                    }
                } else if let Some(o) = hh.cursor.take() {
                    sujo = union(sujo, cursor_rect(o.0, o.1, s_cursor, w, h));
                    hh.button = false;
                }
                // quadro novo da página
                if let Some(r) = hh.reader.poll(hh.view.mem()) {
                    let agora = Instant::now();
                    if let Some(t) = hh.last_frame.replace(agora) {
                        self.gap.add(agora.duration_since(t).as_secs_f64() * 1000.0);
                    }
                    self.frames += 1;
                    sujo = union(sujo, Some(r));
                    while hh.sent.front().is_some_and(|(t, _)| *t <= hh.reader.input) {
                        if let Some((_, at)) = hh.sent.pop_front() {
                            self.latency.add(agora.duration_since(at).as_secs_f64() * 1000.0);
                        }
                    }
                }
            }
            self.dirty = union(self.dirty, sujo);
            self.flush(false);
        }

        /// Entrega o que está sujo. `now` = já (laço principal); senão no máximo um por present do jogo.
        fn flush(&mut self, now: bool) {
            let presents = self.layer.presents();
            let visivel_nui = self.nui_on && self.html.as_ref().is_some_and(|h| h.reader.content);
            let seta = self.focus == Some(true) && self.html.as_ref().is_some_and(|h| h.cursor.is_some());
            let visible = self.base_visible || visivel_nui || seta || (self.fundo && self.nui_on);
            if !visible {
                if self.shown {
                    self.layer.publish(None, false, None);
                    self.shown = false;
                }
                self.dirty = None;
                return;
            }
            let Some(mut r) = self.dirty else { return };
            // o VODKA sobe a imagem uma vez por present: entregar mais que isso só gasta
            if !now && presents == self.presents && self.last_publish.elapsed() < Duration::from_millis(25) {
                return;
            }
            let Some(comp) = self.comp.as_mut() else { return };
            let (w, h) = comp.size();
            if !self.shown {
                r = (0, 0, w, h); // estava escondida: a memória do VODKA tem pixels velhos
            }
            let r = clip(r, w, h);
            let t = Instant::now();
            let nui = self.html.as_ref().filter(|_| self.nui_on).filter(|h| h.reader.content).map(|h| (&h.reader.px[..], h.reader.w, h.reader.h));
            let cursor = self.html.as_ref().filter(|_| self.focus == Some(true)).and_then(|h| h.cursor).map(|(x, y)| (x, y, (h as f32 / 1080.0).max(0.75)));
            let fundo = (self.fundo && self.nui_on).then_some(FUNDO_SELECAO);
            comp.render_com(fundo, nui, cursor, r);
            // comp.out está inteiro e atual: entregar a união do que mudou desde o último present
            if presents != self.pend_presents || !self.shown {
                self.pend = None;
                self.pend_presents = presents;
            }
            let r_pub = clip(union(self.pend, Some(r)).unwrap_or(r), w, h);
            self.pend = Some(r_pub);
            self.layer.publish(Some(&comp.out), self.input, Some(r_pub));
            if self.html.is_some() {
                self.compose.add(t.elapsed().as_secs_f64() * 1000.0);
                self.publishes += 1;
            }
            self.shown = true;
            self.dirty = None;
            self.presents = presents;
            self.last_publish = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistura_so_o_retangulo() {
        let mut c = Compose::new(4, 2);
        let mut base = Canvas::new(4, 2);
        base.px.iter_mut().for_each(|p| *p = 10);
        c.set_base(&base, (0, 0, 4, 2));
        let mut nui = vec![0u8; 4 * 2 * 4];
        nui[(1 * 4 + 2) * 4..(1 * 4 + 2) * 4 + 4].copy_from_slice(&[200, 100, 50, 255]); // (2,1) opaco
        nui[0..4].copy_from_slice(&[200, 100, 50, 255]); // (0,0) opaco, mas fora do retângulo
        c.render(Some((&nui, 4, 2)), None, (1, 1, 3, 1));
        assert_eq!(&c.out.px[(1 * 4 + 2) * 4..(1 * 4 + 2) * 4 + 4], &[200, 100, 50, 255]);
        assert_eq!(&c.out.px[(1 * 4 + 1) * 4..(1 * 4 + 1) * 4 + 4], &[10, 10, 10, 10]);
        assert_eq!(&c.out.px[0..4], &[0, 0, 0, 0]); // fora: não mexeu
    }

    #[test]
    fn fundo_opaco_por_baixo() {
        let mut c = Compose::new(2, 1);
        let mut base = Canvas::new(2, 1);
        base.px[4..8].copy_from_slice(&[100, 100, 100, 255]); // (1,0) chat opaco
        c.set_base(&base, (0, 0, 2, 1));
        c.render_com(Some(FUNDO_SELECAO), None, None, (0, 0, 2, 1));
        assert_eq!(&c.out.px[0..4], &FUNDO_SELECAO);
        assert_eq!(&c.out.px[4..8], &[100, 100, 100, 255]);
    }

    #[test]
    fn seta_cabe_no_retangulo() {
        let mut cv = Canvas::new(200, 200);
        cv.cursor(50.0, 60.0, 1.5);
        let (x, y, w, h) = cursor_rect(50, 60, 1.5, 200, 200).unwrap();
        for py in 0..200u32 {
            for px in 0..200u32 {
                let a = cv.px[((py * 200 + px) * 4 + 3) as usize];
                if a != 0 {
                    assert!(px >= x && px < x + w && py >= y && py < y + h, "pixel {px},{py} fora de {x},{y},{w},{h}");
                }
            }
        }
    }

    /// v118c: quadros da página chegando fora de ritmo (às vezes vazios por um instante, às vezes no meio da
    /// escrita, às vezes nenhum por muito tempo) misturados com a base do laço principal mudando: TODA imagem
    /// entregue tem que ter a página.
    #[test]
    fn toda_entrega_tem_a_pagina() {
        use crate::nui_html::{Reader, HEADER, MAGIC};
        use std::time::{Duration, Instant};
        let (w, h) = (8u32, 4u32);
        let n = (w * h * 4) as usize;
        let mem = |seq: u32, rows: u32, px: &[u8]| {
            let mut m = vec![0u8; HEADER + n];
            for (i, v) in [MAGIC, seq, w, h, 0, 0, 0, 0, rows, 0, 2].iter().enumerate() {
                m[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            m[HEADER..].copy_from_slice(px);
            m
        };
        // página: pixel (3,1) opaco vermelho
        let mut page = vec![0u8; n];
        let at = ((w + 3) * 4) as usize;
        page[at..at + 4].copy_from_slice(&[200, 0, 0, 255]);
        let empty = vec![0u8; n];
        let mut half = page.clone();
        half[at..at + 4].copy_from_slice(&[0, 0, 0, 0]); // quadro pela metade (sem o pixel)
        let mut reader = Reader::default();
        let mut comp = Compose::new(w, h);
        let mut base = Canvas::new(w, h);
        let t0 = Instant::now();
        let mut seq = 0u32;
        let mut shown_page = false;
        let mut entregas = 0;
        // passo a passo (~1 ms cada), 3 s
        for step in 0u32..3000 {
            let now = t0 + Duration::from_millis(step as u64);
            // escritor irregular
            let m = match step % 97 {
                5 => Some(mem(seq + 1, 0, &half)),          // seq ímpar: escrevendo (não pode ser lido)
                17 if step % 3 == 0 => Some(mem(seq + 2, 0, &empty)), // vazio de um instante (placa)
                40 if step < 2000 && step % 5 == 0 => Some(mem(seq + 2, 1, &page)),
                60 => Some(mem(seq + 2, 1, &page)),
                _ => None,
            };
            let mut sujo = None;
            if let Some(m) = m {
                let s = u32::from_le_bytes([m[4], m[5], m[6], m[7]]);
                if s % 2 == 0 {
                    seq = s;
                }
                if let Some(r) = reader.poll_at(&m, now) {
                    sujo = Some(r);
                }
                // depois disto volta o quadro bom (o vazio dura < BLANK_HOLD)
                if step % 97 == 17 && step % 3 == 0 {
                    let m2 = mem(seq + 2, 1, &page);
                    seq += 2;
                    if let Some(r) = reader.poll_at(&m2, now + Duration::from_millis(30)) {
                        sujo = union(sujo, Some(r));
                    }
                }
            }
            // a base (chat) muda a cada 7 ms, inteira ou só um pedaço
            if step % 7 == 0 {
                let v = (step % 200) as u8;
                base.px.iter_mut().for_each(|p| *p = v);
                let r = if step % 14 == 0 { (0, 0, w, h) } else { (0, 2, w, 2) };
                comp.set_base(&base, r);
                sujo = union(sujo, Some(r));
            }
            let Some(r) = sujo else { continue };
            let nui = reader.content.then_some((&reader.px[..], reader.w, reader.h));
            comp.render(nui, None, r);
            if reader.content {
                shown_page = true;
            }
            if shown_page {
                entregas += 1;
                assert_eq!(&comp.out.px[at..at + 4], &[200, 0, 0, 255], "passo {step}: entrega sem a pagina");
            }
        }
        assert!(shown_page && entregas > 300);
    }
}
