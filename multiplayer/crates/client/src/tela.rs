//! Telas dentro do jogo (6M). O cliente desenha aqui, no processador, uma imagem
//! do tamanho da saída do jogo (RGBA pré-multiplicado) e a entrega ao VODKA do 6M
//! pela memória compartilhada `Local\6M-overlay-<pid>`; o VODKA a mistura por cima
//! do quadro a cada present (`port/patches/0002-6m-mod-overlay.patch`,
//! `larp-gpu/src/modlayer.rs`). Enquanto o chat está aberto o cabeçalho pede o
//! teclado e o VODKA não passa teclas ao jogo, como faz com o menu F10.
//!
//! Primeira tela: o chat (T abre, Enter manda, Esc fecha, setas repetem). As teclas
//! vêm de um gancho WH_GETMESSAGE na linha de execução da janela do jogo.
//! A parte de desenho e o chat não dependem do Windows e têm testes.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Cabeçalho da memória compartilhada (igual a `modlayer.rs` do VODKA).
pub const MAGIC: u32 = 0x4F4D_3653;
pub const VERSION: u32 = 1;
pub const HEADER: usize = 64;
/// Até 7680 x 2160 (igual a `modlayer.rs`).
pub const MAX_PIXELS: usize = 7680 * 2160;
pub const SIZE: usize = HEADER + MAX_PIXELS * 4;

// ---------------------------------------------------------------- desenho

/// Imagem RGBA8 com alfa pré-multiplicado.
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
    /// v120c: só pinta dentro de (x0, y0, x1, y1) (None = imagem toda). Para redesenhar só o pedaço que mudou.
    pub clip: Option<(i32, i32, i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub f32);

impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas { w, h, px: vec![0; w as usize * h as usize * 4], clip: None }
    }

    pub fn clear(&mut self) {
        self.px.fill(0);
    }

    /// v131: a imagem toda com uma cor só (flash). Rápido: escreve o pixel pré-multiplicado direto, sem misturar.
    pub fn fill(&mut self, c: Rgba) {
        let a = c.3.clamp(0.0, 1.0);
        let p = [(c.0 as f32 * a) as u8, (c.1 as f32 * a) as u8, (c.2 as f32 * a) as u8, (a * 255.0) as u8];
        for px in self.px.chunks_exact_mut(4) {
            px.copy_from_slice(&p);
        }
    }

    /// v136: o retângulo (x, y, w, h) onde `self` difere de `antes` (mesmo tamanho), ou None se nada mudou. Compara linhas
    /// inteiras (memcmp) e, nas que mudaram, acha a primeira e a última coluna diferente. Serve para entregar só o pedaço que
    /// mudou de uma tela redesenhada inteira (tela de carregamento a 60 quadros: o resto da imagem de 20 MB fica como está).
    pub fn diferenca(&self, antes: &[u8]) -> Option<(u32, u32, u32, u32)> {
        if antes.len() != self.px.len() || self.w == 0 {
            return Some((0, 0, self.w, self.h));
        }
        let row = self.w as usize * 4;
        let linhas: Vec<usize> = (0..self.h as usize).filter(|j| self.px[j * row..(j + 1) * row] != antes[j * row..(j + 1) * row]).collect();
        let (&y0, &y1) = (linhas.first()?, linhas.last()?);
        let (mut x0, mut x1) = (self.w as usize, 0usize);
        for j in linhas {
            let a = &self.px[j * row..(j + 1) * row];
            let b = &antes[j * row..(j + 1) * row];
            if let Some(i) = (0..self.w as usize).find(|i| a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4]) {
                x0 = x0.min(i);
            }
            if let Some(i) = (0..self.w as usize).rev().find(|i| a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4]) {
                x1 = x1.max(i);
            }
        }
        Some((x0 as u32, y0 as u32, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32))
    }

    /// Limpa só o retângulo (x, y, w, h) (v120c: a camada inteira em 3440x1440 são 20 MB por quadro).
    pub fn clear_rect(&mut self, r: (u32, u32, u32, u32)) {
        let (x, y) = (r.0.min(self.w), r.1.min(self.h));
        let (w, h) = (r.2.min(self.w - x), r.3.min(self.h - y));
        let row = self.w as usize * 4;
        for j in y as usize..(y + h) as usize {
            let at = j * row + x as usize * 4;
            self.px[at..at + w as usize * 4].fill(0);
        }
    }

    /// Os limites onde se pode pintar: (x0, y0, x1, y1), x1/y1 exclusivos.
    fn lim(&self) -> (i32, i32, i32, i32) {
        let (w, h) = (self.w as i32, self.h as i32);
        match self.clip {
            Some((x0, y0, x1, y1)) => (x0.max(0), y0.max(0), x1.min(w), y1.min(h)),
            None => (0, 0, w, h),
        }
    }

    /// Limita a pintura ao retângulo (x, y, w, h) (None = tudo).
    pub fn set_clip(&mut self, r: Option<(u32, u32, u32, u32)>) {
        self.clip = r.map(|(x, y, w, h)| (x as i32, y as i32, (x + w) as i32, (y + h) as i32));
    }

    /// v147: o retângulo (x, y, w, h), aumentado de `m` para cada lado, cai dentro do recorte? (sem recorte: sim)
    pub fn toca(&self, x: f32, y: f32, w: f32, h: f32, m: f32) -> bool {
        let (lx0, ly0, lx1, ly1) = self.lim();
        x - m < lx1 as f32 && y - m < ly1 as f32 && x + w + m > lx0 as f32 && y + h + m > ly0 as f32
    }

    /// Mistura `c` com cobertura `cov` (0..1) no pixel (x, y): "source over".
    fn blend(&mut self, x: i32, y: i32, c: Rgba, cov: f32) {
        let (lx0, ly0, lx1, ly1) = self.lim();
        if x < lx0 || y < ly0 || x >= lx1 || y >= ly1 {
            return;
        }
        let i = (y as usize * self.w as usize + x as usize) * 4;
        self.blend_at(i, c, cov);
    }

    /// `blend` sem conferir o recorte (quem chama já limitou o laço a ele). `i` = índice do pixel em `px`.
    #[inline]
    fn blend_at(&mut self, i: usize, c: Rgba, cov: f32) {
        let a = (c.3 * cov).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[i..i + 4];
        let keep = 1.0 - a;
        p[0] = (f32::from(c.0) * a + f32::from(p[0]) * keep).round() as u8;
        p[1] = (f32::from(c.1) * a + f32::from(p[1]) * keep).round() as u8;
        p[2] = (f32::from(c.2) * a + f32::from(p[2]) * keep).round() as u8;
        p[3] = (255.0 * a + f32::from(p[3]) * keep).round() as u8;
    }

    /// Seta do mouse (ponta em `x`,`y`) para as páginas HTML com o foco do mouse: o jogo esconde o cursor do Windows.
    /// `s` = escala (1.0 em 1080p). Branca com contorno escuro, sem sombra nem brilho.
    pub fn cursor(&mut self, x: f32, y: f32, s: f32) {
        // contorno da seta em unidades de 1080p (ponta em 0,0)
        const P: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 17.0), (4.2, 13.2), (7.2, 20.0), (9.8, 18.9), (6.9, 12.3), (12.2, 12.3)];
        let dentro = |px: f32, py: f32| -> bool {
            let mut c = false;
            let mut j = P.len() - 1;
            for i in 0..P.len() {
                let (xi, yi) = P[i];
                let (xj, yj) = P[j];
                if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                    c = !c;
                }
                j = i;
            }
            c
        };
        let (x0, y0) = ((x - 2.0 * s).floor() as i32, (y - 2.0 * s).floor() as i32);
        let (x1, y1) = ((x + 15.0 * s).ceil() as i32, (y + 23.0 * s).ceil() as i32);
        let (lx0, ly0, lx1, ly1) = self.lim();
        for py in y0.max(ly0)..y1.min(ly1) {
            for px in x0.max(lx0)..x1.min(lx1) {
                // 4 amostras por pixel: borda suave
                let (mut fora, mut miolo) = (0.0f32, 0.0f32);
                for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let (ux, uy) = ((px as f32 + ox - x) / s, (py as f32 + oy - y) / s);
                    if dentro(ux, uy) {
                        // miolo: dentro mesmo depois de encolher 1.4 unidades para todos os lados
                        let d = 1.4;
                        if dentro(ux - d * 0.35, uy - d * 0.9) && dentro(ux, uy + d) && dentro(ux - d, uy) && dentro(ux + d * 0.7, uy - d * 0.2) {
                            miolo += 0.25;
                        } else {
                            fora += 0.25;
                        }
                    }
                }
                if fora > 0.0 {
                    self.blend(px, py, Rgba(18, 16, 12, 1.0), fora + miolo);
                }
                if miolo > 0.0 {
                    self.blend(px, py, Rgba(250, 246, 238, 1.0), miolo / (fora + miolo).max(0.25));
                }
            }
        }
    }

    /// Retângulo com cantos arredondados (raio `r`), bordas suavizadas.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
        let (x0, y0) = (x.floor() as i32, y.floor() as i32);
        let (x1, y1) = ((x + w).ceil() as i32, (y + h).ceil() as i32);
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let (lx0, ly0, lx1, ly1) = self.lim();
        // v147: os pixels cobertos por inteiro (o miolo, quase todos) vão por uma tabela de 4 x 256 feita uma vez por
        // retângulo, com a mesma conta de `blend` (mesmo resultado, byte a byte); antes cada pixel conferia o recorte e
        // fazia as contas em ponto flutuante (um fundo de tela cheia em 3440x1440 = 5 milhões de vezes).
        let cheio = Cheio::new(c);
        let row = self.w as usize * 4;
        if r <= 0.0 {
            // v120c: canto reto (quase todas as telas): cobertura = quanto do pixel cai dentro, sem raiz quadrada
            for py in y0.max(ly0)..y1.min(ly1) {
                let cy = ((py as f32 + 1.0).min(y + h) - (py as f32).max(y)).clamp(0.0, 1.0);
                let linha = py as usize * row;
                for px in x0.max(lx0)..x1.min(lx1) {
                    let cx = ((px as f32 + 1.0).min(x + w) - (px as f32).max(x)).clamp(0.0, 1.0);
                    let i = linha + px as usize * 4;
                    let cov = cx * cy;
                    match &cheio {
                        Some(t) if cov >= 1.0 => t.aplicar(&mut self.px[i..i + 4]),
                        _ => self.blend_at(i, c, cov),
                    }
                }
            }
            return;
        }
        for py in y0.max(ly0)..y1.min(ly1) {
            let linha = py as usize * row;
            for px in x0.max(lx0)..x1.min(lx1) {
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                // distância ao retângulo de cantos arredondados (negativa dentro)
                let qx = (cx - (x + w / 2.0)).abs() - (w / 2.0 - r);
                let qy = (cy - (y + h / 2.0)).abs() - (h / 2.0 - r);
                // hypot só nos cantos (com um dos dois <= 0 o comprimento é o outro, exato)
                let len = if qx > 0.0 && qy > 0.0 { qx.hypot(qy) } else { qx.max(0.0) + qy.max(0.0) };
                let out = len + qx.max(qy).min(0.0) - r;
                let cov = (0.5 - out).clamp(0.0, 1.0);
                let i = linha + px as usize * 4;
                match &cheio {
                    Some(t) if cov >= 1.0 => t.aplicar(&mut self.px[i..i + 4]),
                    _ => self.blend_at(i, c, cov),
                }
            }
        }
    }

    /// v156: pinta `c` com a cobertura (0..1) que `cov(cx, cy)` dá para o centro de cada pixel dentro de (x0, y0)-(x1, y1).
    /// Base dos desenhos vetoriais da NUI (borda, brilho, traço, arco, ícones): o laço já fica dentro do recorte.
    pub fn cobrir(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgba, mut cov: impl FnMut(f32, f32) -> f32) {
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (ix0, iy0) = ((x0.floor() as i32).max(lx0), (y0.floor() as i32).max(ly0));
        let (ix1, iy1) = ((x1.ceil() as i32).min(lx1), (y1.ceil() as i32).min(ly1));
        let row = self.w as usize * 4;
        for py in iy0..iy1 {
            let linha = py as usize * row;
            for px in ix0..ix1 {
                let k = cov(px as f32 + 0.5, py as f32 + 0.5);
                if k > 0.0 {
                    self.blend_at(linha + px as usize * 4, c, k.min(1.0));
                }
            }
        }
    }

    /// v156: só a borda (espessura `t`, por dentro) de um retângulo de cantos arredondados.
    pub fn rect_borda(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Rgba) {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let t = t.max(0.5);
        self.cobrir(x, y, x + w, y + h, c, |cx, cy| {
            let d = sdf_rrect(cx, cy, x, y, w, h, r);
            (0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + t)).clamp(0.0, 1.0)
        });
    }

    /// v156: brilho suave em volta de um retângulo (só por fora, até `raio` px), mais forte encostado nele.
    pub fn brilho(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, raio: f32, c: Rgba) {
        if raio <= 0.0 {
            return;
        }
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        self.cobrir(x - raio, y - raio, x + w + raio, y + h + raio, c, |cx, cy| {
            let d = sdf_rrect(cx, cy, x, y, w, h, r);
            if d <= 0.0 {
                return 0.0;
            }
            let f = (1.0 - d / raio).max(0.0);
            f * f * 0.55
        });
    }

    /// v156: retângulo (canto reto) com degradê de `c0` para `c1`, na horizontal (esquerda -> direita) ou vertical.
    pub fn rect_degrade(&mut self, x: f32, y: f32, w: f32, h: f32, c0: Rgba, c1: Rgba, vertical: bool) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (ix0, iy0) = ((x.floor() as i32).max(lx0), (y.floor() as i32).max(ly0));
        let (ix1, iy1) = (((x + w).ceil() as i32).min(lx1), ((y + h).ceil() as i32).min(ly1));
        let row = self.w as usize * 4;
        let mix = |f: f32| {
            let f = f.clamp(0.0, 1.0);
            let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * f).round() as u8;
            Rgba(m(c0.0, c1.0), m(c0.1, c1.1), m(c0.2, c1.2), c0.3 + (c1.3 - c0.3) * f)
        };
        for py in iy0..iy1 {
            let cy = ((py as f32 + 1.0).min(y + h) - (py as f32).max(y)).clamp(0.0, 1.0);
            let linha = py as usize * row;
            let cor_linha = mix((py as f32 + 0.5 - y) / h);
            for px in ix0..ix1 {
                let cx = ((px as f32 + 1.0).min(x + w) - (px as f32).max(x)).clamp(0.0, 1.0);
                let c = if vertical { cor_linha } else { mix((px as f32 + 0.5 - x) / w) };
                self.blend_at(linha + px as usize * 4, c, cx * cy);
            }
        }
    }

    /// v156: traço de (x0, y0) a (x1, y1), espessura `t`, pontas redondas, borda suavizada. Só percorre a faixa perto do traço.
    pub fn traco(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, c: Rgba) {
        let m = t / 2.0 + 1.5;
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        let (lx0, ly0, lx1, ly1) = self.lim();
        let iy0 = ((y0.min(y1) - m).floor() as i32).max(ly0);
        let iy1 = ((y0.max(y1) + m).ceil() as i32).min(ly1);
        let row = self.w as usize * 4;
        for py in iy0..iy1 {
            let cy = py as f32 + 0.5;
            // faixa de x onde o traço passa nesta linha
            let (xa, xb) = if dy.abs() > 1e-3 {
                let s0 = ((cy - m - y0) / dy).clamp(0.0, 1.0);
                let s1 = ((cy + m - y0) / dy).clamp(0.0, 1.0);
                let (a, b) = (x0 + s0 * dx, x0 + s1 * dx);
                (a.min(b) - m, a.max(b) + m)
            } else {
                (x0.min(x1) - m, x0.max(x1) + m)
            };
            let linha = py as usize * row;
            for px in ((xa.floor() as i32).max(lx0))..((xb.ceil() as i32).min(lx1)) {
                let cx = px as f32 + 0.5;
                let s = (((cx - x0) * dx + (cy - y0) * dy) / l2).clamp(0.0, 1.0);
                let d = ((cx - x0 - s * dx).powi(2) + (cy - y0 - s * dy).powi(2)).sqrt();
                let k = (t / 2.0 + 0.5 - d).clamp(0.0, 1.0);
                if k > 0.0 {
                    self.blend_at(linha + px as usize * 4, c, k);
                }
            }
        }
    }

    /// v156: arco de círculo (centro, raio no meio do traço, espessura `t`) de `a0` a `a1` graus, contados no sentido horário a
    /// partir do topo (0 = 12 h, 90 = 3 h). Pontas retas com borda suavizada.
    pub fn arco(&mut self, cx: f32, cy: f32, r: f32, t: f32, a0: f32, a1: f32, c: Rgba) {
        if a1 <= a0 || r <= 0.0 {
            return;
        }
        let m = r + t / 2.0 + 1.0;
        let varre = a1 - a0;
        self.cobrir(cx - m, cy - m, cx + m, cy + m, c, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let dist = (dx * dx + dy * dy).sqrt();
            let k = (t / 2.0 + 0.5 - (dist - r).abs()).clamp(0.0, 1.0);
            if k <= 0.0 {
                return 0.0;
            }
            if varre >= 360.0 {
                return k;
            }
            let ang = dx.atan2(-dy).to_degrees();
            let d = (ang - a0).rem_euclid(360.0);
            if d <= varre {
                // dentro: suaviza a ponta (meio pixel)
                let px_ini = d.to_radians() * dist;
                let px_fim = (varre - d).to_radians() * dist;
                return k * (px_ini + 0.5).min(1.0) * (px_fim + 0.5).min(1.0);
            }
            0.0
        });
    }

    /// v156: imagem RGBA (alfa NÃO pré-multiplicado, `iw` x `ih`) escalada para (x, y, w, h), amostra bilinear, opacidade `a`.
    pub fn imagem(&mut self, x: f32, y: f32, w: f32, h: f32, iw: u32, ih: u32, rgba: &[u8], a: f32) {
        if w < 1.0 || h < 1.0 || iw == 0 || ih == 0 || rgba.len() < (iw * ih * 4) as usize {
            return;
        }
        let (sx, sy) = (iw as f32 / w, ih as f32 / h);
        let px = |i: i32, j: i32| -> [f32; 4] {
            let (i, j) = (i.clamp(0, iw as i32 - 1) as usize, j.clamp(0, ih as i32 - 1) as usize);
            let k = (j * iw as usize + i) * 4;
            let al = f32::from(rgba[k + 3]) / 255.0;
            [f32::from(rgba[k]) * al, f32::from(rgba[k + 1]) * al, f32::from(rgba[k + 2]) * al, al]
        };
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (ix0, iy0) = ((x.floor() as i32).max(lx0), (y.floor() as i32).max(ly0));
        let (ix1, iy1) = (((x + w).ceil() as i32).min(lx1), ((y + h).ceil() as i32).min(ly1));
        let row = self.w as usize * 4;
        for py in iy0..iy1 {
            let v = (py as f32 + 0.5 - y) * sy - 0.5;
            let (j, fy) = (v.floor() as i32, v - v.floor());
            for qx in ix0..ix1 {
                let u = (qx as f32 + 0.5 - x) * sx - 0.5;
                let (i, fx) = (u.floor() as i32, u - u.floor());
                let (p00, p10, p01, p11) = (px(i, j), px(i + 1, j), px(i, j + 1), px(i + 1, j + 1));
                let mut o = [0.0f32; 4];
                for k in 0..4 {
                    o[k] = (p00[k] * (1.0 - fx) + p10[k] * fx) * (1.0 - fy) + (p01[k] * (1.0 - fx) + p11[k] * fx) * fy;
                }
                if o[3] <= 0.001 {
                    continue;
                }
                let c = Rgba((o[0] / o[3]).round().min(255.0) as u8, (o[1] / o[3]).round().min(255.0) as u8, (o[2] / o[3]).round().min(255.0) as u8, a);
                self.blend_at(py as usize * row + qx as usize * 4, c, o[3]);
            }
        }
    }

    /// v158b: guarda os pixels da faixa (dentro do recorte), para `esmaecer_para` misturar depois.
    pub fn copiar_faixa(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> ((i32, i32, i32, i32), Vec<u8>) {
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (ix0, iy0) = ((x0.floor() as i32).max(lx0), (y0.floor() as i32).max(ly0));
        let (ix1, iy1) = ((x1.ceil() as i32).min(lx1).max(ix0), (y1.ceil() as i32).min(ly1).max(iy0));
        let row = self.w as usize * 4;
        let mut v = Vec::with_capacity(((ix1 - ix0) * (iy1 - iy0) * 4).max(0) as usize);
        for py in iy0..iy1 {
            let a = py as usize * row + ix0 as usize * 4;
            v.extend_from_slice(&self.px[a..a + (ix1 - ix0) as usize * 4]);
        }
        ((ix0, iy0, ix1, iy1), v)
    }

    /// v158b: mistura a faixa guardada (o que havia antes do conteúdo da rolagem) com o que está agora: na beirada fica o
    /// de antes, e o conteúdo vai aparecendo até o outro lado da faixa. `de_cima`: a beirada é o topo.
    pub fn esmaecer_para(&mut self, r: (i32, i32, i32, i32), antes: &[u8], y0: f32, y1: f32, de_cima: bool) {
        let (ix0, iy0, ix1, iy1) = r;
        let w = (ix1 - ix0).max(0) as usize;
        if antes.len() < w * (iy1 - iy0).max(0) as usize * 4 {
            return;
        }
        let alto = (y1 - y0).max(1.0);
        let row = self.w as usize * 4;
        for (j, py) in (iy0..iy1).enumerate() {
            let t = ((py as f32 + 0.5 - y0) / alto).clamp(0.0, 1.0);
            let f = if de_cima { t } else { 1.0 - t };
            let f = f * f * (3.0 - 2.0 * f);
            let a = py as usize * row + ix0 as usize * 4;
            for i in 0..w * 4 {
                let novo = f32::from(self.px[a + i]);
                let velho = f32::from(antes[j * w * 4 + i]);
                self.px[a + i] = (velho + (novo - velho) * f).round() as u8;
            }
        }
    }

    /// v158b: esmaece (multiplica a cor pré-multiplicada) a faixa (x0, y0)-(x1, y1): de 0 na beirada até 1 do outro lado.
    /// `de_cima`: a beirada é o topo (senão, a base). Para o conteúdo de uma rolagem sumir nas pontas.
    pub fn esmaecer(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, de_cima: bool) {
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (ix0, iy0) = ((x0.floor() as i32).max(lx0), (y0.floor() as i32).max(ly0));
        let (ix1, iy1) = ((x1.ceil() as i32).min(lx1), (y1.ceil() as i32).min(ly1));
        let alto = (y1 - y0).max(1.0);
        let row = self.w as usize * 4;
        for py in iy0..iy1 {
            let t = ((py as f32 + 0.5 - y0) / alto).clamp(0.0, 1.0);
            let f = if de_cima { t } else { 1.0 - t };
            let f = f * f * (3.0 - 2.0 * f);
            let linha = py as usize * row;
            for px in ix0..ix1 {
                let i = linha + px as usize * 4;
                for k in 0..4 {
                    self.px[i + k] = (f32::from(self.px[i + k]) * f).round() as u8;
                }
            }
        }
    }

    /// v156b: cola outra imagem (alfa pré-multiplicado, como esta) com o canto em (x, y) e opacidade `a` ("source over").
    pub fn colar(&mut self, src: &Canvas, x: i32, y: i32, a: f32) {
        let a = a.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (j0, j1) = ((ly0 - y).max(0), (ly1 - y).min(src.h as i32));
        let (i0, i1) = ((lx0 - x).max(0), (lx1 - x).min(src.w as i32));
        let row = self.w as usize * 4;
        let srow = src.w as usize * 4;
        for j in j0..j1 {
            let d0 = (y + j) as usize * row;
            let s0 = j as usize * srow;
            for i in i0..i1 {
                let si = s0 + i as usize * 4;
                let sa = f32::from(src.px[si + 3]) * a;
                if sa <= 0.0 {
                    continue;
                }
                let keep = 1.0 - sa / 255.0;
                let di = d0 + (x + i) as usize * 4;
                for k in 0..4 {
                    let v = f32::from(src.px[si + k]) * a + f32::from(self.px[di + k]) * keep;
                    self.px[di + k] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    /// Máscara de cobertura (0..255) de `w` x `h` posta em (x, y).
    fn mask(&mut self, x: i32, y: i32, w: usize, h: usize, m: &[u8], c: Rgba) {
        // v147: o laço já fica dentro do recorte (antes: cada pixel da letra conferia o recorte)
        let (lx0, ly0, lx1, ly1) = self.lim();
        let (j0, j1) = ((ly0 - y).max(0), (ly1 - y).min(h as i32));
        let (i0, i1) = ((lx0 - x).max(0), (lx1 - x).min(w as i32));
        let row = self.w as usize * 4;
        for j in j0..j1 {
            let linha = (y + j) as usize * row;
            for i in i0..i1 {
                let cov = m[j as usize * w + i as usize];
                if cov != 0 {
                    self.blend_at(linha + (x + i) as usize * 4, c, f32::from(cov) / 255.0);
                }
            }
        }
    }
}

/// v156: distância (negativa dentro) do ponto ao retângulo de cantos arredondados (mesma conta de `Canvas::rect`).
pub fn sdf_rrect(cx: f32, cy: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (cx - (x + w / 2.0)).abs() - (w / 2.0 - r);
    let qy = (cy - (y + h / 2.0)).abs() - (h / 2.0 - r);
    let len = if qx > 0.0 && qy > 0.0 { qx.hypot(qy) } else { qx.max(0.0) + qy.max(0.0) };
    len + qx.max(qy).min(0.0) - r
}

/// v147: `blend` com cobertura 1 para uma cor, em tabela (saída = tabela[canal][valor antes]).
struct Cheio([[u8; 256]; 4]);

impl Cheio {
    fn new(c: Rgba) -> Option<Box<Cheio>> {
        let a = c.3.clamp(0.0, 1.0);
        if a <= 0.0 {
            return None;
        }
        let keep = 1.0 - a;
        let mut t = Box::new(Cheio([[0; 256]; 4]));
        for (k, cor) in [f32::from(c.0), f32::from(c.1), f32::from(c.2), 255.0].into_iter().enumerate() {
            for v in 0..256 {
                t.0[k][v] = (cor * a + v as f32 * keep).round() as u8;
            }
        }
        Some(t)
    }

    #[inline]
    fn aplicar(&self, p: &mut [u8]) {
        for k in 0..4 {
            p[k] = self.0[k][p[k] as usize];
        }
    }
}

/// As fontes do 6M (Barlow), com cache dos glifos já desenhados.
pub struct Fonts {
    fonts: [fontdue::Font; 5],
    cache: HashMap<(u8, char, u16), (fontdue::Metrics, Vec<u8>)>,
    /// v156: contornos de letra já calculados (face, letra, px, raio) -> (largura, altura, máscara)
    contornos: HashMap<(u8, char, u16, u8), (usize, usize, std::sync::Arc<Vec<u8>>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Body = 0,
    Cond = 1,
    /// v122c (linguagem plus-a): Archivo Black Italic estreita (títulos grandes, números do HUD)
    Display = 2,
    /// Archivo 500 (texto das telas)
    Medium = 3,
    /// Archivo 700 (rótulos, botões)
    Bold = 4,
}

impl Fonts {
    pub fn load() -> Fonts {
        let opts = fontdue::FontSettings::default;
        let body = fontdue::Font::from_bytes(&include_bytes!("../../../../res/Barlow-SemiBold.ttf")[..], opts())
            .expect("Barlow-SemiBold.ttf");
        let cond = fontdue::Font::from_bytes(&include_bytes!("../../../../res/BarlowCondensed-Bold.ttf")[..], opts())
            .expect("BarlowCondensed-Bold.ttf");
        // Archivo (OFL, res/OFL-Archivo.txt): instâncias fixas da fonte variável do design/plus-a, só letras latinas
        let display = fontdue::Font::from_bytes(&include_bytes!("../../../../res/Archivo-Display.ttf")[..], opts()).expect("Archivo-Display.ttf");
        let medium = fontdue::Font::from_bytes(&include_bytes!("../../../../res/Archivo-Medium.ttf")[..], opts()).expect("Archivo-Medium.ttf");
        let bold = fontdue::Font::from_bytes(&include_bytes!("../../../../res/Archivo-Bold.ttf")[..], opts()).expect("Archivo-Bold.ttf");
        Fonts { fonts: [body, cond, display, medium, bold], cache: HashMap::new(), contornos: HashMap::new() }
    }

    fn glyph(&mut self, face: Face, ch: char, px: u16) -> &(fontdue::Metrics, Vec<u8>) {
        if self.cache.len() > 4000 {
            self.cache.clear();
        }
        let font = &self.fonts[face as usize];
        self.cache.entry((face as u8, ch, px)).or_insert_with(|| font.rasterize(ch, f32::from(px)))
    }

    pub fn width(&mut self, face: Face, px: u16, text: &str) -> f32 {
        text.chars().map(|ch| self.glyph(face, ch, px).0.advance_width).sum()
    }

    /// Altura acima da linha de base, para alinhar o texto pelo topo.
    pub fn ascent(&self, face: Face, px: u16) -> f32 {
        self.fonts[face as usize].horizontal_line_metrics(f32::from(px)).map_or(f32::from(px) * 0.8, |m| m.ascent)
    }

    /// Escreve `text` com o topo em `y`; devolve onde a próxima letra começaria.
    pub fn draw(&mut self, cv: &mut Canvas, face: Face, px: u16, x: f32, y: f32, text: &str, c: Rgba, shadow: bool) -> f32 {
        let base = y + self.ascent(face, px);
        let mut pen = x;
        for ch in text.chars() {
            // v147: sem cópia da letra (antes: um Vec novo por letra, a cada quadro)
            let (m, bitmap) = self.glyph(face, ch, px);
            let m = *m;
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (base - m.height as f32 - m.ymin as f32).round() as i32;
            if shadow {
                let off = (f32::from(px) / 18.0).max(1.0).round() as i32;
                cv.mask(gx + off, gy + off, m.width, m.height, bitmap, Rgba(0, 0, 0, 0.65 * c.3));
            }
            cv.mask(gx, gy, m.width, m.height, bitmap, c);
            pen += m.advance_width;
        }
        pen
    }

    /// v156: largura com `esp` px a mais entre as letras (espaçamento, como o letter-spacing do CSS; sem sobra depois da última).
    pub fn width_esp(&mut self, face: Face, px: u16, text: &str, esp: f32) -> f32 {
        let n = text.chars().count();
        self.width(face, px, text) + esp * n.saturating_sub(1) as f32
    }

    /// v156: `draw` com espaçamento entre as letras e, com `contorno` > 0, só o contorno das letras (espessura em px).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_esp(&mut self, cv: &mut Canvas, face: Face, px: u16, x: f32, y: f32, text: &str, c: Rgba, shadow: bool, esp: f32, contorno: f32) -> f32 {
        if esp == 0.0 && contorno <= 0.0 {
            return self.draw(cv, face, px, x, y, text, c, shadow);
        }
        let base = y + self.ascent(face, px);
        let mut pen = x;
        let raio = contorno.ceil().clamp(0.0, 12.0) as u8;
        for ch in text.chars() {
            let m = self.glyph(face, ch, px).0;
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (base - m.height as f32 - m.ymin as f32).round() as i32;
            if raio > 0 {
                let (w, h, bm) = self.contorno_de(face, ch, px, raio);
                let r = i32::from(raio);
                cv.mask(gx - r, gy - r, w, h, &bm, c);
            } else {
                let (m, bitmap) = self.glyph(face, ch, px);
                let (mw, mh) = (m.width, m.height);
                if shadow {
                    let off = (f32::from(px) / 18.0).max(1.0).round() as i32;
                    cv.mask(gx + off, gy + off, mw, mh, bitmap, Rgba(0, 0, 0, 0.65 * c.3));
                }
                cv.mask(gx, gy, mw, mh, bitmap, c);
            }
            pen += m.advance_width + esp;
        }
        pen - esp
    }

    /// v156: o contorno de uma letra (máscara crescida `raio` px menos a letra), guardado (a letra grande do fundo
    /// das telas de personagem só é calculada uma vez).
    fn contorno_de(&mut self, face: Face, ch: char, px: u16, raio: u8) -> (usize, usize, std::sync::Arc<Vec<u8>>) {
        let k = (face as u8, ch, px, raio);
        if let Some(v) = self.contornos.get(&k) {
            return v.clone();
        }
        let (m, src) = self.glyph(face, ch, px);
        let (sw, sh) = (m.width, m.height);
        let r = raio as usize;
        let (w, h) = (sw + 2 * r, sh + 2 * r);
        let at = |i: isize, j: isize| -> u8 { if i < 0 || j < 0 || i >= sw as isize || j >= sh as isize { 0 } else { src[j as usize * sw + i as usize] } };
        // máximo separável (horizontal e depois vertical): letra crescida
        let mut tmp = vec![0u8; w * sh];
        for j in 0..sh {
            for i in 0..w {
                let mut mx = 0u8;
                for d in 0..=2 * r {
                    mx = mx.max(at(i as isize + d as isize - 2 * r as isize, j as isize));
                }
                tmp[j * w + i] = mx;
            }
        }
        let mut out = vec![0u8; w * h];
        for j in 0..h {
            for i in 0..w {
                let mut mx = 0u8;
                for d in 0..=2 * r {
                    let jj = j as isize + d as isize - 2 * r as isize;
                    if jj >= 0 && (jj as usize) < sh {
                        mx = mx.max(tmp[jj as usize * w + i]);
                    }
                }
                let dentro = at(i as isize - r as isize, j as isize - r as isize);
                out[j * w + i] = (f32::from(mx) * (1.0 - f32::from(dentro) / 255.0)).round() as u8;
            }
        }
        if self.contornos.len() > 400 {
            self.contornos.clear();
        }
        let v = (w, h, std::sync::Arc::new(out));
        self.contornos.insert(k, v.clone());
        v
    }

    /// Quebra `text` em linhas de até `max` de largura (por palavra; palavra
    /// maior que a linha é cortada por letra). `first` é a largura já ocupada
    /// na primeira linha (o nome do autor).
    pub fn wrap(&mut self, face: Face, px: u16, text: &str, max: f32, first: f32) -> Vec<String> {
        let mut lines = vec![String::new()];
        let mut used = first;
        let space = self.width(face, px, " ");
        for word in text.split(' ') {
            let w = self.width(face, px, word);
            let line = lines.last_mut().unwrap();
            let need = if line.is_empty() { w } else { space + w };
            if used + need <= max || (line.is_empty() && used == 0.0 && w <= max) {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
                used += need;
                continue;
            }
            if w <= max {
                lines.push(word.to_string());
                used = w;
                continue;
            }
            // palavra maior que a linha: letra por letra
            for ch in word.chars() {
                let cw = self.width(face, px, &ch.to_string());
                if used + cw > max && !lines.last().unwrap().is_empty() {
                    lines.push(String::new());
                    used = 0.0;
                }
                lines.last_mut().unwrap().push(ch);
                used += cw;
            }
        }
        lines
    }
}

// ---------------------------------------------------------------- tempo por etapa do laço

/// v147: quanto cada etapa de uma volta do laço principal levou. Só vira linha no log quando a volta passou do limite
/// (ex.: 20 ms): diz qual etapa travou (página HTML, entrada, carregamento, desenho, entrega, resto).
pub struct Etapas {
    inicio: Instant,
    ultimo: Instant,
    partes: Vec<(&'static str, f64)>,
    notas: Vec<String>,
}

impl Etapas {
    pub fn new(agora: Instant) -> Etapas {
        Etapas { inicio: agora, ultimo: agora, partes: Vec::new(), notas: Vec::new() }
    }

    /// A etapa `nome` acabou agora.
    pub fn marca(&mut self, nome: &'static str) {
        self.marca_em(nome, Instant::now());
    }

    pub fn marca_em(&mut self, nome: &'static str, agora: Instant) {
        let ms = agora.saturating_duration_since(self.ultimo).as_secs_f64() * 1000.0;
        self.ultimo = agora;
        match self.partes.iter_mut().find(|p| p.0 == nome) {
            Some(p) => p.1 += ms,
            None => self.partes.push((nome, ms)),
        }
    }

    /// Um detalhe para a linha (ex.: o tamanho do pedaço entregue).
    pub fn nota(&mut self, n: String) {
        if self.notas.len() < 8 {
            self.notas.push(n);
        }
    }

    pub fn total_ms(&self) -> f64 {
        self.ultimo.saturating_duration_since(self.inicio).as_secs_f64() * 1000.0
    }

    /// A linha do log se a volta levou `limite_ms` ou mais (etapas de menos de 0,5 ms ficam de fora).
    pub fn resumo(&self, limite_ms: f64) -> Option<String> {
        let total = self.total_ms();
        if total < limite_ms {
            return None;
        }
        let partes: Vec<String> = self.partes.iter().filter(|p| p.1 >= 0.5).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
        let notas = if self.notas.is_empty() { String::new() } else { format!(" ({})", self.notas.join("; ")) };
        Some(format!("perf: volta lenta {total:.0} ms: {}{notas}", partes.join(", ")))
    }
}

// ---------------------------------------------------------------- chat

pub const ACCENT: Rgba = Rgba(226, 185, 95, 1.0); // ouro da linguagem "plus A" (design/plus-a/plus-a-jogo.css)
const PANEL: Rgba = Rgba(8, 7, 6, 0.78);
const PANEL_INPUT: Rgba = Rgba(8, 7, 6, 0.9);
const TEXT: Rgba = Rgba(255, 255, 255, 1.0);
const SOFT: Rgba = Rgba(201, 198, 191, 1.0);
const DIM: Rgba = Rgba(150, 147, 140, 0.9);

/// Quanto tempo uma mensagem nova fica na tela com o chat fechado.
pub const SHOW_FOR: Duration = Duration::from_secs(10);
const KEEP: usize = 100;
const MAX_INPUT: usize = 200;

/// Uma tecla que chegou da janela do jogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Open,
    Char(char),
    Backspace,
    Enter,
    Escape,
    Up,
    Down,
    /// Só com uma tela de script no foco (`nui.rs`).
    Tab,
    /// Tecla do jogo que um script mapeou (`RegisterKeyMapping`); o jogo também a recebe.
    Vk(u16),
    /// v189: a mesma tecla solta (dispara o `-comando` de um mapeamento `+comando`, como no FiveM).
    VkUp(u16),
    /// Botão esquerdo do mouse (só com o mouse no foco de uma tela de script).
    MouseLeft,
    /// v158b: botão esquerdo solto (fim do arrasto da barrinha de uma rolagem).
    MouseUp,
    /// Roda do mouse, em passos (+ para cima).
    Wheel(i32),
}

#[derive(Clone, Debug)]
struct Line {
    author: Option<String>,
    text: String,
    at: Instant,
}

/// O chat dentro do jogo: mensagens, a caixa de digitar e o que mudou.
pub struct Chat {
    lines: VecDeque<Line>,
    pub open: bool,
    pub input: String,
    sent: Vec<String>,
    recall: Option<usize>,
    last: Option<Instant>,
    /// Precisa desenhar de novo.
    pub dirty: bool,
    shown: bool,
    /// v158b: linhas de tela roladas para trás no histórico (roda do mouse com o chat aberto); 0 = as últimas
    pub rolar: usize,
}

impl Default for Chat {
    fn default() -> Self {
        Chat { lines: VecDeque::new(), open: false, input: String::new(), sent: Vec::new(), recall: None, last: None, dirty: true, shown: false, rolar: 0 }
    }
}

/// Autores que falam pelo servidor (cor de destaque).
fn is_system(author: &str) -> bool {
    matches!(author, "Servidor" | "Base" | "voz" | "Voz" | "6M")
}

impl Chat {
    /// Uma linha "autor: texto" (ou só texto) do histórico do cliente.
    pub fn push(&mut self, line: &str, now: Instant) {
        let (author, text) = match line.split_once(": ") {
            Some((a, t)) if !a.is_empty() && a.chars().count() <= 32 && !a.starts_with('>') => (Some(a.to_string()), t.to_string()),
            _ => (None, line.to_string()),
        };
        self.lines.push_back(Line { author, text, at: now });
        while self.lines.len() > KEEP {
            self.lines.pop_front();
        }
        self.last = Some(now);
        self.dirty = true;
    }

    /// Trata uma tecla; devolve o texto a mandar quando o jogador aperta Enter.
    pub fn key(&mut self, key: Key) -> Option<String> {
        self.dirty = true;
        match key {
            Key::Open => {
                self.open = true;
                self.recall = None;
                self.rolar = 0;
            }
            // v158b: roda com o chat aberto: rola o histórico (para cima = mais antigo)
            Key::Wheel(n) if self.open => {
                self.rolar = (self.rolar as i64 + i64::from(n) * 3).clamp(0, KEEP as i64 * 4) as usize;
            }
            Key::Char(c) if self.open && !c.is_control() && self.input.chars().count() < MAX_INPUT => self.input.push(c),
            Key::Backspace if self.open => {
                self.input.pop();
            }
            Key::Escape => {
                self.open = false;
                self.input.clear();
            }
            Key::Enter if self.open => {
                self.open = false;
                let text = std::mem::take(&mut self.input).trim().to_string();
                if !text.is_empty() {
                    if self.sent.last() != Some(&text) {
                        self.sent.push(text.clone());
                        if self.sent.len() > 50 {
                            self.sent.remove(0);
                        }
                    }
                    return Some(text);
                }
            }
            Key::Up if self.open && !self.sent.is_empty() => {
                let i = self.recall.map_or(self.sent.len() - 1, |i| i.saturating_sub(1));
                self.recall = Some(i);
                self.input = self.sent[i].clone();
            }
            Key::Down if self.open => match self.recall {
                Some(i) if i + 1 < self.sent.len() => {
                    self.recall = Some(i + 1);
                    self.input = self.sent[i + 1].clone();
                }
                _ => {
                    self.recall = None;
                    self.input.clear();
                }
            },
            _ => self.dirty = false,
        }
        None
    }

    /// Se há algo na tela agora.
    pub fn visible(&self, now: Instant) -> bool {
        self.open || self.last.is_some_and(|t| now.duration_since(t) < SHOW_FOR)
    }

    /// Precisa redesenhar: mudou algo, ou as mensagens acabaram de sumir.
    pub fn needs_draw(&self, now: Instant) -> bool {
        self.dirty || self.shown != self.visible(now)
    }

    /// A parte da imagem onde o chat pode desenhar (x, y, largura, altura),
    /// para mandar ao VODKA só ela. Cobre o painel, a caixa e as sombras.
    pub fn region(w: u32, h: u32) -> (u32, u32, u32, u32) {
        let s = h as f32 / 1080.0;
        let rw = ((32.0 + 560.0 + 12.0) * s).ceil() as u32;
        let top = ((150.0 - 8.0) * s).floor() as u32;
        let rh = ((12.0 * 2.0 + 10.0 * 26.0 + 8.0 + 40.0 + 16.0) * s).ceil() as u32;
        (0, top.min(h), rw.min(w), rh.min(h - top.min(h)))
    }

    /// Desenha o chat em `cv` (que já está limpo). Escala pela altura (1080 = 1).
    pub fn draw(&mut self, cv: &mut Canvas, fonts: &mut Fonts, now: Instant) {
        self.dirty = false;
        self.shown = self.visible(now);
        if !self.shown {
            return;
        }
        let s = cv.h as f32 / 1080.0;
        let px = (19.0 * s).round().max(10.0) as u16;
        let line_h = (26.0 * s).round();
        let pad = (12.0 * s).round();
        let x = (32.0 * s).round();
        let top = (150.0 * s).round();
        let width = (560.0 * s).round();
        let text_w = width - pad * 2.0;
        // linhas a mostrar: com o chat aberto, as últimas; fechado, só as recentes
        let rows_max = 10usize;
        let mut rows: Vec<(Option<(String, Rgba)>, String, Rgba)> = Vec::new();
        for line in self.lines.iter().rev() {
            if !self.open && now.duration_since(line.at) >= SHOW_FOR {
                break;
            }
            let (author, color) = match &line.author {
                Some(a) => (Some(a.clone()), if is_system(a) { ACCENT } else { SOFT }),
                None => (None, TEXT),
            };
            let prefix = author.as_ref().map_or(0.0, |a| fonts.width(Face::Body, px, &format!("{a}: ")));
            let text_color = if line.text.starts_with('/') || line.author.is_none() && line.text.starts_with("> ") { DIM } else { TEXT };
            let wrapped = fonts.wrap(Face::Body, px, &line.text, text_w, prefix);
            let mut block: Vec<(Option<(String, Rgba)>, String, Rgba)> = Vec::new();
            for (i, part) in wrapped.into_iter().enumerate() {
                let who = if i == 0 { author.clone().map(|a| (a, color)) } else { None };
                block.push((who, part, text_color));
            }
            for row in block.into_iter().rev() {
                rows.push(row);
            }
            if rows.len() >= rows_max + if self.open { self.rolar } else { 0 } {
                break;
            }
        }
        // v158b: chat aberto e rolado para trás: pula as `rolar` linhas mais novas
        let pular = if self.open { self.rolar.min(rows.len().saturating_sub(rows_max.min(rows.len()))) } else { 0 };
        if self.open && pular < self.rolar {
            self.rolar = pular; // chegou ao começo do histórico
        }
        let rows: Vec<_> = rows.into_iter().skip(pular).take(rows_max).collect();
        let mut rows = rows;
        rows.reverse();
        let area_h = rows.len() as f32 * line_h + if rows.is_empty() { 0.0 } else { pad * 2.0 };
        if self.open {
            cv.rect(x, top, width, area_h.max(line_h + pad * 2.0), 0.0, PANEL);
        }
        let mut y = top + pad;
        for (who, text, color) in &rows {
            let mut pen = x + pad;
            if let Some((a, c)) = who {
                pen = fonts.draw(cv, Face::Body, px, pen, y, &format!("{a}: "), *c, true);
            }
            fonts.draw(cv, Face::Body, px, pen, y, text, *color, true);
            y += line_h;
        }
        if self.open {
            let iy = top + area_h.max(line_h + pad * 2.0) + 8.0 * s;
            let ih = (40.0 * s).round();
            cv.rect(x, iy, width, ih, 0.0, PANEL_INPUT);
            cv.rect(x, iy, (4.0 * s).max(2.0), ih, 0.0, ACCENT);
            let ty = iy + (ih - f32::from(px) * 1.15) / 2.0;
            // o fim do texto sempre visível
            let mut shown: &str = &self.input;
            while fonts.width(Face::Body, px, shown) > text_w - 8.0 * s {
                let mut it = shown.chars();
                it.next();
                shown = it.as_str();
            }
            let end = if shown.is_empty() {
                fonts.draw(cv, Face::Body, px, x + pad, ty, "Escreva uma mensagem ou /comando", DIM, false);
                x + pad
            } else {
                fonts.draw(cv, Face::Body, px, x + pad, ty, shown, TEXT, false)
            };
            cv.rect(end + 1.0, ty, (2.0 * s).max(1.0), f32::from(px) * 1.1, 0.0, ACCENT);
        }
    }
}

// ---------------------------------------------------------------- nomes

/// Um nome em cima de um boneco: centro horizontal `x` e base `y` em pixels, tamanho da letra.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub px: u16,
}

/// Desenha os nomes (etiqueta translúcida no estilo do chat, letra condensada branca) e devolve o
/// retângulo que cobre todos (x, y, w, h), para mandar só essa parte. Nomes fora da tela são pulados.
pub fn draw_tags(cv: &mut Canvas, fonts: &mut Fonts, tags: &[Tag]) -> Option<(u32, u32, u32, u32)> {
    let mut area: Option<(f32, f32, f32, f32)> = None;
    for t in tags {
        let text: String = t.name.chars().take(32).collect();
        let tw = fonts.width(Face::Cond, t.px, &text);
        let (pad_x, pad_y) = (f32::from(t.px) * 0.45, f32::from(t.px) * 0.2);
        let (bw, bh) = (tw + pad_x * 2.0, f32::from(t.px) * 1.15 + pad_y * 2.0);
        let (bx, by) = (t.x - bw / 2.0, t.y - bh);
        if bx + bw < 0.0 || by + bh < 0.0 || bx > cv.w as f32 || by > cv.h as f32 {
            continue;
        }
        cv.rect(bx, by, bw, bh, 0.0, PANEL);
        fonts.draw(cv, Face::Cond, t.px, bx + pad_x, by + pad_y, &text, Rgba(255, 255, 255, 0.96), true);
        area = Some(match area {
            None => (bx, by, bx + bw, by + bh),
            Some((x0, y0, x1, y1)) => (x0.min(bx), y0.min(by), x1.max(bx + bw), y1.max(by + bh)),
        });
    }
    let (x0, y0, x1, y1) = area?;
    let x0 = (x0.floor() - 2.0).clamp(0.0, cv.w as f32) as u32;
    let y0 = (y0.floor() - 2.0).clamp(0.0, cv.h as f32) as u32;
    let x1 = (x1.ceil() + 2.0).clamp(0.0, cv.w as f32) as u32;
    let y1 = (y1.ceil() + 2.0).clamp(0.0, cv.h as f32) as u32;
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// União de dois retângulos (x, y, w, h).
pub fn union(a: Option<(u32, u32, u32, u32)>, b: Option<(u32, u32, u32, u32)>) -> Option<(u32, u32, u32, u32)> {
    match (a, b) {
        (None, r) | (r, None) => r,
        (Some(a), Some(b)) => {
            let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
            let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
            Some((x0, y0, x1 - x0, y1 - y0))
        }
    }
}

// ---------------------------------------------------------------- entrega ao VODKA (v140)

/// v140: troca tripla (`tripla.rs`) depois da parte do v1, na mesma memória compartilhada. O VODKA do 6M com o
/// patch novo (`port/patches/0002-6m-mod-overlay.patch`, modlayer v2) escreve `V2_LEITOR` a cada present e lê daqui;
/// um VODKA antigo nem vê esta parte e continua lendo a imagem única do v1 (com o ritmo de `RitmoV1`).
///   V2_OFF +0 magic u32 "6MS2"  +4 versão u32 = 1  +8 u64 presents vistos pelo leitor v2 (escrito pelo VODKA)
///          +16 meio u32 (tripla.rs)  +20 imagem de quem escreve u32 (só o cliente; sobrevive ao reload)
///          +24 entregas u32  +64 + i*32: imagem i: largura, altura, x, y, w, h (o que mudou desde a imagem do leitor)
///   V2_OFF + V2_HEADER + i * SLOT_BYTES: imagem i (RGBA pré-multiplicado, linhas de `largura` pixels)
pub const V2_OFF: usize = SIZE.next_multiple_of(4096);
pub const V2_MAGIC: u32 = 0x3253_4D36; // "6MS2"
pub const V2_VERSION: u32 = 1;
pub const V2_HEADER: usize = 4096;
pub const V2_LEITOR: usize = 8;
pub const V2_MEIO: usize = 16;
pub const V2_BACK: usize = 20;
pub const V2_ENTREGAS: usize = 24;
pub const V2_META: usize = 64;
pub const SLOT_BYTES: usize = MAX_PIXELS * 4;
pub const SIZE_V2: usize = V2_OFF + V2_HEADER + crate::tripla::SLOTS * SLOT_BYTES;

/// v140: espera depois de ver um present novo antes de escrever na imagem única do v1 (o VODKA antigo copia a imagem
/// logo no começo do present; escrever enquanto ele copia fazia ele pular o quadro inteiro: a camada piscava).
pub const ESPERA_V1: Duration = Duration::from_millis(4);

/// v140: ritmo de escrita na imagem única (VODKA sem a troca tripla). No máximo uma escrita por present, nunca no
/// começo de um present (quando o VODKA antigo copia), e uma imagem grande (cópia demorada) só depois de dois presents.
/// Assim o VODKA antigo nunca pega a escrita pela metade (pulava o quadro: piscava) e sempre pega cada escrita
/// (com duas escritas entre presents ele subia a imagem inteira de 20 MB: travava).
#[derive(Debug, Default, Clone)]
pub struct RitmoV1 {
    fim: Option<u64>,
    grande: bool,
    visto: Option<(u64, Instant)>,
}

impl RitmoV1 {
    /// Anota quando o contador de presents mudou.
    pub fn ver(&mut self, p: u64, now: Instant) {
        if self.visto.map(|v| v.0) != Some(p) {
            self.visto = Some((p, now));
        }
    }

    /// Pode escrever agora? `p` = presents que o VODKA já viu.
    pub fn pode(&mut self, p: u64, now: Instant) -> bool {
        self.ver(p, now);
        if p == 0 {
            return true; // ninguém lendo ainda
        }
        match self.fim {
            None => true,
            Some(f) => {
                p >= f + 2 || (p == f + 1 && !self.grande && self.visto.is_some_and(|(q, t)| q == p && now.duration_since(t) >= ESPERA_V1))
            }
        }
    }

    /// Acabou de escrever (`p` = presents no fim da escrita; `grande` = mais de 1/4 da imagem).
    pub fn escreveu(&mut self, p: u64, grande: bool) {
        self.fim = Some(p);
        self.grande = grande;
    }
}

// ---------------------------------------------------------------- Windows

/// v126: com o menu de pausa (mapa) aberto, Tab (0x09) e Q (0x51) trocam as abas do mapa (JASON & LUCIA / MAP / BRIEF / PROGRESS,
/// teclas mostradas na própria barra). Apagadas aqui (keydown e keyup), só com o menu aberto e fora do chat / de tela de script.
pub const TECLAS_ABAS: [usize; 2] = [0x09, 0x51];

pub fn engolir_aba(msg: u32, vk: usize, bloquear: bool, chat_aberto: bool, nui: bool) -> bool {
    // WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP
    bloquear && !chat_aberto && !nui && matches!(msg, 0x100 | 0x101 | 0x104 | 0x105) && TECLAS_ABAS.contains(&vk)
}

#[cfg(windows)]
pub mod win {
    //! A memória compartilhada com o VODKA e as teclas da janela do jogo.
    use super::*;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileMappingW(file: isize, attrs: *const c_void, protect: u32, high: u32, low: u32, name: *const u16) -> isize;
        fn MapViewOfFile(map: isize, access: u32, high: u32, low: u32, bytes: usize) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn SetWindowsHookExW(id: i32, proc_: unsafe extern "system" fn(i32, usize, isize) -> isize, module: isize, thread: u32) -> isize;
        fn UnhookWindowsHookEx(hook: isize) -> i32;
        fn CallNextHookEx(hook: isize, code: i32, w: usize, l: isize) -> isize;
        fn GetForegroundWindow() -> isize;
        fn GetCursorPos(p: *mut [i32; 2]) -> i32;
        fn ScreenToClient(hwnd: isize, p: *mut [i32; 2]) -> i32;
        fn GetClientRect(hwnd: isize, r: *mut [i32; 4]) -> i32;
        fn GetAsyncKeyState(vk: i32) -> i16;
        fn ClipCursor(r: *const [i32; 4]) -> i32;
    }

    const PAGE_READWRITE: u32 = 0x04;
    const FILE_MAP_ALL_ACCESS: u32 = 0xF001F;
    const WM_KEYDOWN: u32 = 0x100;
    const WM_KEYUP: u32 = 0x101;
    const WM_SYSKEYUP: u32 = 0x105;
    const WM_CHAR: u32 = 0x102;
    const WM_SYSKEYDOWN: u32 = 0x104;
    const WM_LBUTTONDOWN: u32 = 0x201;
    const WM_LBUTTONUP: u32 = 0x202;
    const WM_MOUSEWHEEL: u32 = 0x20A;

    /// A memória compartilhada (aberta uma vez por processo; sobrevive ao reload).
    pub struct Layer {
        base: usize,
        seq: u64,
        /// v137: o último retângulo entregue e quantos presents o VODKA tinha visto (só v1).
        ult: Option<((u32, u32, u32, u32), u64)>,
        /// v140: a troca tripla (None = memória antiga, só v1: o core de antes do v140 criou ela menor e o reload a reusa).
        v2: Option<crate::tripla::Escritor>,
        /// v140: já entregou pela troca tripla nesta abertura (o VODKA novo leu a parte v2).
        usando_v2: bool,
        /// v140: tamanho da última entrega v2 (outro tamanho = tudo de novo nas três imagens).
        v2_tam: (u32, u32),
        /// v140: ritmo da imagem única (VODKA antigo) e o pedaço que ficou para depois por causa dele.
        ritmo: RitmoV1,
        atraso: Option<((u32, u32, u32, u32), bool)>,
        /// v157: a camada tem imagem para mostrar (o cabeçalho `visible` fica 0 enquanto `rostos` tira uma foto)
        vis: bool,
    }

    impl Layer {
        pub fn open() -> Result<Layer, String> {
            let name: Vec<u16> = format!("Local\\6M-overlay-{}", unsafe { GetCurrentProcessId() })
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            // SAFETY: chamadas simples do Win32; a vista fica mapeada pela vida do processo.
            unsafe {
                let map = CreateFileMappingW(-1, std::ptr::null(), PAGE_READWRITE, (SIZE_V2 as u64 >> 32) as u32, SIZE_V2 as u32, name.as_ptr());
                if map == 0 {
                    return Err("CreateFileMappingW falhou".into());
                }
                // Já existia menor (criada por um core antigo antes do reload): só a parte v1.
                let (view, v2) = match MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, SIZE_V2) {
                    v if !v.is_null() => (v, true),
                    _ => (MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, SIZE), false),
                };
                if view.is_null() {
                    return Err("MapViewOfFile falhou".into());
                }
                let base = view as usize;
                std::ptr::write_volatile((base + 4) as *mut u32, VERSION);
                std::ptr::write_volatile(base as *mut u32, MAGIC);
                let seq = std::ptr::read_volatile((base + 8) as *const u64) & !1;
                let v2 = v2.then(|| {
                    let h = base + V2_OFF;
                    let back = if std::ptr::read_volatile(h as *const u32) == V2_MAGIC {
                        std::ptr::read_volatile((h + V2_BACK) as *const u32) % 3 // reload: a nossa imagem continua a mesma
                    } else {
                        std::ptr::write_volatile((h + V2_MEIO) as *mut u32, crate::tripla::MEIO_INICIAL);
                        std::ptr::write_volatile((h + V2_BACK) as *mut u32, 0);
                        std::ptr::write_volatile((h + 4) as *mut u32, V2_VERSION);
                        std::ptr::write_volatile(h as *mut u32, V2_MAGIC);
                        0
                    };
                    crate::tripla::Escritor::new(back)
                });
                // v159: fotos dos rostos pelo VODKA (rostos.rs, patch 0003): só com a parte v2 mapeada
                crate::rostos::anotar_camada(if v2.is_some() { base } else { 0 });
                Ok(Layer { base, seq, ult: None, v2, usando_v2: false, v2_tam: (0, 0), ritmo: RitmoV1::default(), atraso: None, vis: false })
            }
        }

        fn u32_at(&self, off: usize) -> u32 {
            // SAFETY: dentro da vista.
            unsafe { std::ptr::read_volatile((self.base + off) as *const u32) }
        }

        fn put_u32(&self, off: usize, v: u32) {
            // SAFETY: dentro da vista.
            unsafe { std::ptr::write_volatile((self.base + off) as *mut u32, v) }
        }

        /// O tamanho da saída do jogo que o VODKA escreveu (0 se ainda não).
        pub fn output(&self) -> (u32, u32) {
            (self.u32_at(32), self.u32_at(36))
        }

        /// v157: some com a camada enquanto `rostos` tira a foto de um rosto (e volta depois); chamado a cada volta do laço.
        pub fn sincronizar_esconder(&mut self) {
            let quer = (self.vis && !crate::rostos::escondendo()) as u32;
            if self.u32_at(24) != quer {
                self.put_u32(24, quer);
            }
        }

        /// Quantos presents o VODKA já viu (0 = VODKA sem a camada do 6M).
        pub fn presents(&self) -> u64 {
            // SAFETY: dentro da vista; alinhado.
            unsafe { std::ptr::read_volatile((self.base + 40) as *const u64) }
        }

        /// v140: o VODKA lê pela troca tripla (patch modlayer v2 escreve o contador dele).
        pub fn leitor_v2(&self) -> bool {
            // SAFETY: dentro da vista (só com a parte v2 mapeada); alinhado.
            self.v2.is_some() && unsafe { std::ptr::read_volatile((self.base + V2_OFF + V2_LEITOR) as *const u64) } > 0
        }

        /// v140: "v2" (troca tripla), "v1" (imagem única, VODKA antigo) ou "v1 (memoria antiga)".
        pub fn modo(&self) -> &'static str {
            if self.leitor_v2() {
                "v2"
            } else if self.v2.is_some() {
                "v1"
            } else {
                "v1 (memoria antiga)"
            }
        }

        /// v140: espera o próximo quadro do jogo (no máximo `max`): o laço das telas anda junto com os presents em vez
        /// de num relógio próprio (12 ms contra 16,7 ms do jogo: às vezes duas entregas num quadro, às vezes nenhuma).
        /// Na imagem única (VODKA antigo) espera mais `ESPERA_V1` depois do present, para não escrever enquanto ele copia.
        pub fn esperar_quadro(&mut self, max: Duration) {
            let t0 = Instant::now();
            let p0 = self.presents();
            if p0 == 0 {
                std::thread::sleep(max);
                return;
            }
            self.ritmo.ver(p0, t0);
            loop {
                std::thread::sleep(Duration::from_millis(1));
                let now = Instant::now();
                let p = self.presents();
                if p != p0 {
                    self.ritmo.ver(p, now);
                    if !self.leitor_v2() {
                        std::thread::sleep(ESPERA_V1);
                    }
                    return;
                }
                if now.duration_since(t0) >= max {
                    return;
                }
            }
        }

        /// v140: ficou um pedaço para entregar (o ritmo da imagem única segurou)?
        pub fn pendente(&self) -> bool {
            self.atraso.is_some()
        }

        /// v140: entrega o que ficou para depois (`cv` = a mesma imagem, talvez mudada e entregue de novo depois).
        pub fn reenviar(&mut self, cv: &Canvas) {
            if let Some((r, input)) = self.atraso.take() {
                self.publish(Some(cv), input, Some(r));
            }
        }

        /// Entrega a imagem (ou some com ela, `visible = false`).
        /// `part` = (x, y, w, h) que mudou desde a entrega anterior (None = tudo).
        pub fn publish(&mut self, cv: Option<&Canvas>, input: bool, part: Option<(u32, u32, u32, u32)>) {
            match cv {
                Some(cv) if (cv.w as usize) * (cv.h as usize) <= MAX_PIXELS && cv.w > 0 && cv.h > 0 => {
                    let tudo = (0, 0, cv.w, cv.h);
                    let r = part.map(|(x, y, w, h)| {
                        let (x, y) = (x.min(cv.w), y.min(cv.h));
                        (x, y, w.min(cv.w - x), h.min(cv.h - y))
                    });
                    if self.leitor_v2() {
                        self.publish_v2(cv, input, r.unwrap_or(tudo));
                    } else {
                        self.publish_v1(cv, input, r);
                    }
                }
                _ => {
                    self.ult = None;
                    self.atraso = None;
                    self.put_u32(28, 0);
                    self.vis = false;
                    self.put_u32(24, 0);
                }
            }
        }

        /// v140: troca tripla. Copia para a imagem nossa só o que falta nela, entrega e pronto: o VODKA pega a imagem
        /// inteira e certa no present seguinte, sem nunca esperar nem pular quadro.
        fn publish_v2(&mut self, cv: &Canvas, input: bool, r: (u32, u32, u32, u32)) {
            let Some(esc) = self.v2.as_mut() else { return };
            if !self.usando_v2 || self.v2_tam != (cv.w, cv.h) {
                self.usando_v2 = true;
                self.v2_tam = (cv.w, cv.h);
                self.ult = None;
                self.atraso = None;
                esc.reiniciar(cv.w, cv.h);
            }
            esc.marcar(r);
            let h = self.base + V2_OFF;
            let back = esc.back as usize;
            if let Some((x, y, w, hh)) = esc.a_copiar() {
                let row = cv.w as usize * 4;
                let slot = h + V2_HEADER + back * SLOT_BYTES;
                for j in y as usize..(y + hh) as usize {
                    let at = j * row + x as usize * 4;
                    // SAFETY: dentro da imagem `back` (o tamanho foi conferido); só nós mexemos nela agora.
                    unsafe { std::ptr::copy_nonoverlapping(cv.px.as_ptr().add(at), (slot + at) as *mut u8, w as usize * 4) };
                }
            }
            // SAFETY: o u32 do meio está alinhado dentro da vista e só é mexido com operações atômicas dos dois lados.
            let meio = unsafe { &*((h + V2_MEIO) as *const std::sync::atomic::AtomicU32) };
            let (cw, ch) = (cv.w, cv.h);
            let base = self.base;
            esc.entregar(meio, cw, ch, r, |s, rr| {
                let m = base + V2_OFF + V2_META + s as usize * 32;
                // SAFETY: dentro da vista; a imagem `s` ainda é nossa (vai para o meio logo depois).
                unsafe {
                    for (i, v) in [cw, ch, rr.0, rr.1, rr.2, rr.3].into_iter().enumerate() {
                        std::ptr::write_volatile((m + i * 4) as *mut u32, v);
                    }
                }
            });
            let back = esc.back;
            self.put_u32(V2_OFF + V2_BACK, back);
            self.put_u32(V2_OFF + V2_ENTREGAS, self.u32_at(V2_OFF + V2_ENTREGAS).wrapping_add(1));
            self.put_u32(28, u32::from(input));
            self.vis = true;
            self.put_u32(24, (!crate::rostos::escondendo()) as u32);
        }

        /// Imagem única (VODKA sem a troca tripla), no ritmo de `RitmoV1`.
        fn publish_v1(&mut self, cv: &Canvas, input: bool, part: Option<(u32, u32, u32, u32)>) {
            // tamanho novo: tudo
            let same = self.u32_at(16) == cv.w && self.u32_at(20) == cv.h;
            let (x, y, w, h) = part.filter(|_| same).unwrap_or((0, 0, cv.w, cv.h));
            let (x, y, w, h) = match self.atraso.take() {
                Some((r, _)) if same => crate::tela::union(Some((x, y, w, h)), Some(r)).unwrap_or((x, y, w, h)),
                Some(_) => (0, 0, cv.w, cv.h),
                None => (x, y, w, h),
            };
            let now = Instant::now();
            if !self.ritmo.pode(self.presents(), now) {
                // fica para o próximo quadro (o laço chama `reenviar`); o teclado muda já
                self.atraso = Some(((x, y, w, h), input));
                self.put_u32(28, u32::from(input && self.u32_at(24) != 0));
                return;
            }
            let vistos = self.presents();
            let (x, y, w, h) = match self.ult {
                Some((r, p)) if same && p == vistos => crate::tela::union(Some((x, y, w, h)), Some(r)).unwrap_or((x, y, w, h)),
                _ => (x, y, w, h),
            };
            self.ult = Some(((x, y, w, h), vistos));
            let (x, y) = (x.min(cv.w), y.min(cv.h));
            let (w, h) = (w.min(cv.w - x), h.min(cv.h - y));
            self.seq += 1; // ímpar: escrevendo
            // SAFETY: dentro da vista; o tamanho foi conferido acima.
            unsafe {
                std::ptr::write_volatile((self.base + 8) as *mut u64, self.seq);
                self.put_u32(16, cv.w);
                self.put_u32(20, cv.h);
                let row = cv.w as usize * 4;
                for j in y as usize..(y + h) as usize {
                    let at = j * row + x as usize * 4;
                    let n = w as usize * 4;
                    std::ptr::copy_nonoverlapping(cv.px.as_ptr().add(at), (self.base + HEADER + at) as *mut u8, n);
                }
                self.put_u32(48, x);
                self.put_u32(52, y);
                self.put_u32(56, w);
                self.put_u32(60, h);
                self.seq += 1;
                std::ptr::write_volatile((self.base + 8) as *mut u64, self.seq);
            }
            let grande = (w as u64) * (h as u64) * 4 > (cv.w as u64) * (cv.h as u64);
            self.ritmo.escreveu(self.presents(), grande);
            self.put_u32(28, u32::from(input));
            self.vis = true;
            self.put_u32(24, (!crate::rostos::escondendo()) as u32);
        }
    }

    static KEYS: Mutex<Vec<Key>> = Mutex::new(Vec::new());
    static OPEN: AtomicBool = AtomicBool::new(false);
    static HWND: AtomicIsize = AtomicIsize::new(0);
    /// Uma tela de script tem o teclado / o mouse (`SetNuiFocus`).
    static NUI_KEYS: AtomicBool = AtomicBool::new(false);
    static NUI_MOUSE: AtomicBool = AtomicBool::new(false);
    /// Teclas que algum script mapeou (bit por código virtual).
    static WATCH: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

    /// Uma tela de script pediu o teclado e/ou o mouse.
    pub fn set_nui(keys: bool, mouse: bool) {
        NUI_KEYS.store(keys, Ordering::Release);
        NUI_MOUSE.store(mouse, Ordering::Release);
    }

    /// As teclas que os scripts mapearam (as outras não são avisadas).
    pub fn set_watch(vks: &[u16]) {
        let mut bits = [0u64; 4];
        for &v in vks {
            if v < 256 {
                bits[v as usize / 64] |= 1 << (v % 64);
            }
        }
        for (a, b) in WATCH.iter().zip(bits) {
            a.store(b, Ordering::Relaxed);
        }
    }

    fn watched(vk: usize) -> bool {
        vk < 256 && WATCH[vk / 64].load(Ordering::Relaxed) & (1 << (vk % 64)) != 0
    }

    /// Botão esquerdo do mouse apertado agora (lido direto do Windows, não depende de qual janela recebe
    /// as mensagens: o VODKA tem mais de uma e pode ficar com o clique).
    pub fn mouse_esquerdo() -> bool {
        // SAFETY: chamada simples do Win32.
        unsafe { GetAsyncKeyState(0x01) as u16 & 0x8000 != 0 }
    }

    /// Solta o cursor preso pelo jogo (o jogo prende o mouse no meio da janela para a câmera).
    pub fn soltar_cursor() {
        // SAFETY: NULL = sem limite.
        unsafe { ClipCursor(std::ptr::null()) };
    }

    /// Onde está o cursor dentro da área da janela do jogo (0..1 em x e y), se estiver nela.
    pub fn cursor() -> Option<(f32, f32)> {
        let hwnd = HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            return None;
        }
        let mut p = [0i32; 2];
        let mut r = [0i32; 4];
        // SAFETY: chamadas simples do Win32 com ponteiros para variáveis locais.
        unsafe {
            if GetCursorPos(&mut p) == 0 || ScreenToClient(hwnd, &mut p) == 0 || GetClientRect(hwnd, &mut r) == 0 {
                return None;
            }
        }
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if w <= 0 || h <= 0 {
            return None;
        }
        Some(((p[0] as f32 / w as f32).clamp(0.0, 1.0), (p[1] as f32 / h as f32).clamp(0.0, 1.0)))
    }

    /// Tecla do noclip (`dev.rs`, `dev_tecla`); 0 = nenhuma. Quantas vezes foi apertada desde a última leitura.
    static DEV_VK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static DEV_PRESSES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    pub fn set_dev_key(vk: u16) {
        DEV_VK.store(vk as u32, Ordering::Release);
        DEV_PRESSES.store(0, Ordering::Release);
    }

    pub fn take_dev_presses() -> u32 {
        DEV_PRESSES.swap(0, Ordering::AcqRel)
    }

    /// O jogo está na frente e nem o chat nem uma tela de script pegou o teclado (teclas do noclip).
    pub fn teclas_livres() -> bool {
        focused() && !OPEN.load(Ordering::Acquire) && !NUI_KEYS.load(Ordering::Acquire)
    }

    fn push(k: Key) {
        KEYS.lock().unwrap_or_else(|e| e.into_inner()).push(k);
    }

    /// As teclas que chegaram desde a última chamada.
    pub fn take_keys() -> Vec<Key> {
        std::mem::take(&mut *KEYS.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Tira da fila só as teclas que `f` quer (v113c: as da página HTML com o foco, lidas pela linha de execução
    /// da NUI em `overlay.rs`); as outras ficam para `take_keys`.
    pub fn take_keys_if(f: impl Fn(&Key) -> bool) -> Vec<Key> {
        let mut q = KEYS.lock().unwrap_or_else(|e| e.into_inner());
        if q.is_empty() {
            return Vec::new();
        }
        let (sim, nao): (Vec<Key>, Vec<Key>) = std::mem::take(&mut *q).into_iter().partition(|k| f(k));
        *q = nao;
        sim
    }

    /// O chat abriu ou fechou (do laço): as teclas passam a ir para o chat ou para o jogo.
    pub fn set_open(open: bool) {
        OPEN.store(open, Ordering::Release);
    }

    /// `MSG` do Windows (x64).
    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w: usize,
        l: isize,
        time: u32,
        pt: [i32; 2],
        private: u32,
    }

    static HOOK: AtomicIsize = AtomicIsize::new(0);
    /// v126: Tab/Q apagadas enquanto o menu de pausa está aberto (win.rs liga/desliga).
    static BLOQ_ABAS: AtomicBool = AtomicBool::new(false);
    static ABAS_ENGOLIDAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    pub fn set_bloquear_abas(on: bool) {
        BLOQ_ABAS.store(on, Ordering::Release);
    }

    /// Quantas vezes Tab/Q foram apagadas desde a última chamada (só keydown).
    pub fn abas_engolidas() -> u32 {
        ABAS_ENGOLIDAS.swap(0, Ordering::AcqRel)
    }
    static ANY_INPUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// O jogador já apertou alguma tecla ou clicou na janela do jogo?
    pub fn any_input() -> bool {
        ANY_INPUT.load(Ordering::Acquire)
    }
    static TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// Gancho WH_GETMESSAGE na linha de execução da janela do jogo: vê cada
    /// mensagem de teclado que o jogo tira da fila, seja qual for a janela dele
    /// que tem o foco (o VODKA tem mais de uma), e pode apagá-la (WM_NULL).
    unsafe extern "system" fn get_message(code: i32, w: usize, l: isize) -> isize {
        // w = PM_REMOVE (1): a mensagem sai da fila agora
        if code >= 0 && w == 1 && l != 0 {
            // SAFETY: o Windows passa um MSG válido durante a chamada.
            let m = unsafe { &mut *(l as *mut Msg) };
            let open = OPEN.load(Ordering::Acquire);
            // qualquer tecla ou clique: a tela de carregamento espera o "aperte para continuar" do jogo
            if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN | 0x0201) {
                ANY_INPUT.store(true, Ordering::Release);
            }
            let nui = NUI_KEYS.load(Ordering::Acquire);
            let nui_mouse = NUI_MOUSE.load(Ordering::Acquire);
            if super::engolir_aba(m.message, m.w, BLOQ_ABAS.load(Ordering::Acquire), open, nui) {
                if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) && m.l & (1 << 30) == 0 {
                    ABAS_ENGOLIDAS.fetch_add(1, Ordering::AcqRel);
                }
                m.message = 0;
            }
            match m.message {
                WM_KEYDOWN if !open && !nui && m.w == 0x54 && m.l & (1 << 30) == 0 => {
                    // T abre o chat; apagada, a tecla não vira 't' (TranslateMessage)
                    OPEN.store(true, Ordering::Release);
                    push(Key::Open);
                    m.message = 0;
                }
                WM_KEYDOWN | WM_SYSKEYDOWN
                    if !open && !nui && m.l & (1 << 30) == 0 && m.w != 0 && m.w as u32 == DEV_VK.load(Ordering::Acquire) =>
                {
                    DEV_PRESSES.fetch_add(1, Ordering::AcqRel);
                    m.message = 0;
                }
                WM_KEYDOWN | WM_SYSKEYDOWN if open => match m.w {
                    0x0D => {
                        OPEN.store(false, Ordering::Release);
                        push(Key::Enter);
                        m.message = 0;
                    }
                    0x1B => {
                        OPEN.store(false, Ordering::Release);
                        push(Key::Escape);
                        m.message = 0;
                    }
                    0x08 => {
                        push(Key::Backspace);
                        m.message = 0;
                    }
                    0x26 => {
                        push(Key::Up);
                        m.message = 0;
                    }
                    0x28 => {
                        push(Key::Down);
                        m.message = 0;
                    }
                    // as letras passam para o TranslateMessage virar WM_CHAR;
                    // o VODKA não as dá ao jogo enquanto o chat pede o teclado
                    _ => {}
                },
                WM_CHAR if open => {
                    if let Some(c) = char::from_u32(m.w as u32).filter(|c| !c.is_control()) {
                        push(Key::Char(c));
                    }
                    m.message = 0;
                }
                // tela de script com o teclado (o VODKA não passa teclas ao jogo com `input` ligado)
                WM_KEYDOWN | WM_SYSKEYDOWN if nui => {
                    let k = match m.w {
                        0x0D => Some(Key::Enter),
                        0x1B => Some(Key::Escape),
                        0x08 => Some(Key::Backspace),
                        0x26 => Some(Key::Up),
                        0x28 => Some(Key::Down),
                        0x09 => Some(Key::Tab),
                        _ => None,
                    };
                    if let Some(k) = k {
                        push(k);
                        m.message = 0;
                    }
                }
                WM_CHAR if nui => {
                    if let Some(c) = char::from_u32(m.w as u32).filter(|c| !c.is_control()) {
                        push(Key::Char(c));
                    }
                    m.message = 0;
                }
                // tecla mapeada por um script: avisa e deixa o jogo receber também
                WM_KEYDOWN | WM_SYSKEYDOWN if !open && !nui && m.l & (1 << 30) == 0 && watched(m.w) => push(Key::Vk(m.w as u16)),
                // v189: soltar tecla mapeada: sempre avisa (mesmo com chat/tela abertos) para o `-comando` nunca ficar preso;
                // não engole a mensagem (o jogo também recebe)
                WM_KEYUP | WM_SYSKEYUP if watched(m.w) => push(Key::VkUp(m.w as u16)),
                WM_LBUTTONDOWN if nui_mouse => {
                    push(Key::MouseLeft);
                    m.message = 0;
                }
                WM_LBUTTONUP if nui_mouse => {
                    push(Key::MouseUp);
                    m.message = 0;
                }
                // v158b: com o chat aberto, a roda rola o histórico
                WM_MOUSEWHEEL if open && !nui_mouse => {
                    let delta = ((m.w >> 16) & 0xFFFF) as u16 as i16;
                    push(Key::Wheel(i32::from(delta) / 120));
                    m.message = 0;
                }
                WM_MOUSEWHEEL if nui_mouse => {
                    let delta = ((m.w >> 16) & 0xFFFF) as u16 as i16;
                    push(Key::Wheel(i32::from(delta) / 120));
                    m.message = 0;
                }
                _ => {}
            }
        }
        // SAFETY: passa adiante na cadeia de ganchos.
        unsafe { CallNextHookEx(0, code, w, l) }
    }

    /// Liga o gancho na linha de execução da janela do jogo quando ela está na
    /// frente. Devolve false enquanto não deu (tenta de novo depois).
    /// Também troca de linha de execução se a janela do jogo na frente agora é
    /// de outra (o VODKA tem mais de uma janela). Chamar de tempos em tempos.
    pub fn install() -> bool {
        // SAFETY: chamadas simples do Win32.
        unsafe {
            let fg = GetForegroundWindow();
            let mut pid = 0u32;
            let tid = GetWindowThreadProcessId(fg, &mut pid);
            if fg == 0 || pid != GetCurrentProcessId() || tid == 0 {
                return HOOK.load(Ordering::Acquire) != 0;
            }
            if HOOK.load(Ordering::Acquire) != 0 {
                if TID.load(Ordering::Relaxed) == tid {
                    return true;
                }
                uninstall();
            }
            let h = SetWindowsHookExW(3, get_message, 0, tid);
            if h == 0 {
                return false;
            }
            HWND.store(fg, Ordering::Relaxed);
            TID.store(tid, Ordering::Relaxed);
            HOOK.store(h, Ordering::Release);
        }
        true
    }

    /// A linha de execução com o gancho (0 = nenhuma).
    pub fn thread() -> u32 {
        if HOOK.load(Ordering::Acquire) == 0 { 0 } else { TID.load(Ordering::Relaxed) }
    }

    /// Tira o gancho (antes do reload, que descarrega este código).
    pub fn uninstall() {
        OPEN.store(false, Ordering::Release);
        set_nui(false, false);
        set_watch(&[]);
        set_dev_key(0);
        let h = HOOK.swap(0, Ordering::AcqRel);
        if h != 0 {
            // SAFETY: um gancho nosso.
            unsafe { UnhookWindowsHookEx(h) };
        }
    }

    /// A janela do jogo está na frente.
    pub fn focused() -> bool {
        let hwnd = HWND.load(Ordering::Relaxed);
        // SAFETY: chamada simples do Win32.
        hwnd != 0 && unsafe { GetForegroundWindow() } == hwnd
    }
}

#[cfg(test)]
mod tests_diferenca {
    use super::*;
    #[test]
    fn diferenca_acha_so_o_pedaco() {
        let mut a = Canvas::new(40, 30);
        let antes = a.px.clone();
        assert_eq!(a.diferenca(&antes), None);
        a.rect(10.0, 5.0, 3.0, 2.0, 0.0, Rgba(255, 0, 0, 1.0));
        assert_eq!(a.diferenca(&antes), Some((10, 5, 3, 2)));
        assert_eq!(a.diferenca(&[]), Some((0, 0, 40, 30)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tab_e_q_so_com_menu_aberto() {
        use super::engolir_aba;
        assert!(engolir_aba(0x100, 0x09, true, false, false));
        assert!(engolir_aba(0x101, 0x51, true, false, false));
        assert!(!engolir_aba(0x100, 0x09, false, false, false), "menu fechado: passa");
        assert!(!engolir_aba(0x100, 0x51, true, true, false), "chat aberto: o q e do chat");
        assert!(!engolir_aba(0x100, 0x51, true, false, true), "tela de script com teclado");
        assert!(!engolir_aba(0x100, 0x45, true, false, false), "E passa");
        assert!(!engolir_aba(0x102, 0x71, true, false, false), "WM_CHAR nao e mexido");
    }

    use super::*;

    #[test]
    fn rect_is_premultiplied_and_clipped() {
        let mut cv = Canvas::new(8, 8);
        cv.rect(-2.0, -2.0, 6.0, 6.0, 0.0, Rgba(255, 0, 0, 0.5));
        let p = &cv.px[(1 * 8 + 1) * 4..][..4];
        assert_eq!(p, &[128, 0, 0, 128]);
        assert_eq!(&cv.px[(7 * 8 + 7) * 4..][..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn etapas_so_logam_volta_lenta() {
        let t0 = Instant::now();
        let mut e = Etapas::new(t0);
        e.marca_em("html", t0 + Duration::from_millis(2));
        e.marca_em("desenho", t0 + Duration::from_millis(5));
        assert_eq!(e.resumo(20.0), None, "5 ms: rápida");
        e.marca_em("resto", t0 + Duration::from_micros(5200));
        e.marca_em("desenho", t0 + Duration::from_millis(30));
        e.nota("entrega 3440x1440".into());
        let l = e.resumo(20.0).unwrap();
        assert!(l.starts_with("perf: volta lenta 30 ms: html 2.0, desenho 27.8"), "{l}");
        assert!(!l.contains("resto"), "menos de 0,5 ms fica de fora: {l}");
        assert!(l.ends_with("(entrega 3440x1440)"), "{l}");
    }

    #[test]
    fn tabela_do_miolo_igual_a_mistura() {
        // v147: o atalho do miolo dos retângulos dá o mesmo byte que `blend`
        for c in [Rgba(6, 5, 5, 0.85), Rgba(255, 255, 255, 0.07), Rgba(217, 173, 85, 1.0), Rgba(1, 2, 3, 0.5)] {
            let t = Cheio::new(c).unwrap();
            for v in [0u8, 1, 17, 128, 200, 254, 255] {
                let mut a = Canvas::new(1, 1);
                a.px.copy_from_slice(&[v, 255 - v, v / 2, v]);
                let mut b = a.px.clone();
                a.blend(0, 0, c, 1.0);
                t.aplicar(&mut b);
                assert_eq!(a.px, b, "cor {c:?} sobre {v}");
            }
        }
        assert!(Cheio::new(Rgba(0, 0, 0, 0.0)).is_none());
        // recorte: nada fora dele
        let mut cv = Canvas::new(10, 10);
        cv.set_clip(Some((2, 2, 3, 3)));
        cv.rect(0.0, 0.0, 10.0, 10.0, 2.0, Rgba(255, 0, 0, 1.0));
        cv.rect(0.0, 0.0, 10.0, 10.0, 0.0, Rgba(255, 0, 0, 1.0));
        let pintados = cv.px.chunks(4).filter(|p| p[3] > 0).count();
        assert_eq!(pintados, 9);
        assert!(cv.toca(4.0, 4.0, 1.0, 1.0, 0.0) && !cv.toca(6.0, 6.0, 1.0, 1.0, 0.5) && cv.toca(6.0, 6.0, 1.0, 1.0, 2.0));
    }

    #[test]
    fn rounded_corner_leaves_the_corner_pixel_empty() {
        let mut cv = Canvas::new(20, 20);
        cv.rect(0.0, 0.0, 20.0, 20.0, 8.0, Rgba(0, 0, 0, 1.0));
        assert_eq!(cv.px[3], 0, "canto");
        assert_eq!(cv.px[(10 * 20 + 10) * 4 + 3], 255, "meio");
    }

    #[test]
    fn chat_typing_sending_and_recall() {
        let mut c = Chat::default();
        let t = Instant::now();
        c.push("Servidor: Oliveira entrou", t);
        assert!(c.visible(t));
        assert!(!c.visible(t + SHOW_FOR));
        c.key(Key::Open);
        for ch in "oi bro".chars() {
            c.key(Key::Char(ch));
        }
        c.key(Key::Backspace);
        assert_eq!(c.key(Key::Enter), Some("oi br".into()));
        assert!(!c.open);
        c.key(Key::Open);
        c.key(Key::Up);
        assert_eq!(c.input, "oi br");
        c.key(Key::Down);
        assert_eq!(c.input, "");
        assert_eq!(c.key(Key::Escape), None);
        c.key(Key::Char('x'));
        assert_eq!(c.input, "", "fechado não digita");
        c.key(Key::Open);
        assert_eq!(c.key(Key::Enter), None, "vazio não manda");
    }

    #[test]
    fn author_is_split_only_for_names() {
        let mut c = Chat::default();
        let t = Instant::now();
        c.push("Base: Bem-vindo", t);
        c.push("> /money 1 10", t);
        c.push("voz: microfone padrão", t);
        let l: Vec<_> = c.lines.iter().map(|l| (l.author.clone(), l.text.clone())).collect();
        assert_eq!(l[0], (Some("Base".into()), "Bem-vindo".into()));
        assert_eq!(l[1], (None, "> /money 1 10".into()));
        assert_eq!(l[2].0.as_deref(), Some("voz"));
    }

    #[test]
    fn chat_draws_text_and_input_box_at_1080p() {
        let mut fonts = Fonts::load();
        let mut cv = Canvas::new(1920, 1080);
        let mut c = Chat::default();
        let t = Instant::now();
        c.push("Oliveira: ola", t);
        c.key(Key::Open);
        c.key(Key::Char('a'));
        c.draw(&mut cv, &mut fonts, t);
        let painted = cv.px.chunks(4).filter(|p| p[3] > 0).count();
        assert!(painted > 20_000, "painel e caixa desenhados: {painted}");
        // nada fora da coluna do chat
        let right = (0..1080).all(|y| cv.px[(y * 1920 + 1900) * 4 + 3] == 0);
        assert!(right);
        // tudo o que foi desenhado cabe na região mandada ao VODKA
        let (rx, ry, rw, rh) = Chat::region(1920, 1080);
        for y in 0..1080u32 {
            for x in 0..1920u32 {
                if cv.px[((y * 1920 + x) * 4 + 3) as usize] > 0 {
                    assert!(x >= rx && x < rx + rw && y >= ry && y < ry + rh, "pixel fora da região em {x},{y}");
                }
            }
        }
    }

    #[test]
    fn wrap_breaks_long_text() {
        let mut fonts = Fonts::load();
        let lines = fonts.wrap(Face::Body, 19, &"palavra ".repeat(40), 300.0, 50.0);
        assert!(lines.len() > 3);
        for l in &lines {
            assert!(fonts.width(Face::Body, 19, l) <= 300.0 + 0.5);
        }
        let long = fonts.wrap(Face::Body, 19, &"x".repeat(200), 100.0, 0.0);
        assert!(long.len() > 3);
    }
}

#[cfg(test)]
mod preview {
    use super::*;
    #[test]
    #[ignore]
    fn dump_preview() {
        let mut fonts = Fonts::load();
        let mut cv = Canvas::new(1920, 1080);
        let mut c = Chat::default();
        let t = Instant::now();
        for l in ["voz: microfone \"padrão do Windows\" · aperte B para falar", "Servidor: Oliveira entrou no servidor", "Base: Bem-vindo de volta, Ian Oliveira (#1).", "Oliveira: ola", "> /money 1 1999", "Base: #1 agora tem carteira $2499 banco $5100", "Amigo: bora pra praia, chega aí que eu to perto do posto de gasolina na saída da cidade"] {
            c.push(l, t);
        }
        c.key(Key::Open);
        for ch in "/tp 2".chars() { c.key(Key::Char(ch)); }
        c.draw(&mut cv, &mut fonts, t);
        std::fs::write(std::env::var("PREVIEW_OUT").unwrap(), &cv.px).unwrap();
    }
}

#[cfg(test)]
mod tag_tests {
    use super::*;

    #[test]
    fn cursor_desenha_seta() {
        let mut c = Canvas::new(64, 64);
        c.cursor(10.0, 10.0, 1.0);
        let a = |x: usize, y: usize| c.px[(y * 64 + x) * 4 + 3];
        assert!(a(12, 20) > 200, "miolo da seta pintado");
        assert!(c.px[(20 * 64 + 12) * 4] > 200, "miolo claro");
        assert_eq!(a(30, 12), 0, "fora da seta nada");
        assert_eq!(a(5, 5), 0, "antes da ponta nada");
        c.cursor(62.0, 62.0, 2.0); // na borda: não passa do tamanho
    }

    #[test]
    fn tags_draw_and_report_their_area() {
        let mut cv = Canvas::new(1920, 1080);
        let mut fonts = Fonts::load();
        let tags = [Tag { name: "Lucia".into(), x: 960.0, y: 400.0, px: 22 }, Tag { name: "Fora".into(), x: -500.0, y: -500.0, px: 22 }];
        let (x, y, w, h) = draw_tags(&mut cv, &mut fonts, &tags).unwrap();
        assert!(x < 960 && x + w > 960 && y + h >= 398 && y < 400, "{x} {y} {w} {h}");
        assert!(w < 200 && h < 60, "only the visible tag");
        let lit = cv.px.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(lit > 500);
        assert_eq!(draw_tags(&mut Canvas::new(100, 100), &mut fonts, &[]), None);
        assert_eq!(union(Some((0, 0, 10, 10)), Some((20, 5, 10, 10))), Some((0, 0, 30, 15)));
        assert_eq!(union(None, Some((1, 2, 3, 4))), Some((1, 2, 3, 4)));
    }
}

#[cfg(test)]
mod tests_ritmo {
    use super::*;

    #[test]
    fn uma_escrita_por_quadro_e_nunca_no_comeco_dele() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut r = RitmoV1::default();
        assert!(r.pode(0, t), "VODKA ainda não leu nada");
        assert!(r.pode(10, t), "primeira escrita");
        r.escreveu(10, false);
        assert!(!r.pode(10, ms(1)), "mesmo present: ele pode estar copiando a escrita agora");
        assert!(!r.pode(11, ms(2)), "present novo acabou de começar: ele copia agora");
        assert!(!r.pode(11, ms(5)), "ainda 3 ms depois de ver o present");
        assert!(r.pode(11, ms(6)), "4 ms depois do present começar: a cópia (pequena) acabou");
        r.escreveu(11, true);
        assert!(!r.pode(12, ms(30)), "imagem grande: a cópia pode demorar, espera mais um present");
        assert!(r.pode(13, ms(31)));
    }

    #[test]
    fn camadas_v2_depois_da_v1() {
        assert!(V2_OFF >= SIZE && V2_OFF % 4096 == 0);
        assert_eq!(SIZE_V2, V2_OFF + V2_HEADER + 3 * MAX_PIXELS * 4);
        assert!(V2_META + 3 * 32 <= V2_HEADER);
    }
}
