//! v156: desenhos vetoriais da NUI nativa (`nui.rs`): ícones pequenos feitos por nós (formas simples num quadrado
//! 0..1: círculos, arcos, traços, retângulos, polígonos; cada forma soma ou recorta), o velocímetro (`tipo = 'arco'`)
//! e o logotipo do multiSIX (`res/logo.png`, o mesmo do launcher). Nada aqui depende do jogo: tudo tem teste.

use crate::tela::{Canvas, Face, Fonts, Rgba};

/// Uma forma no quadrado 0..1 (y para baixo). Espessuras em fração do lado.
#[derive(Clone, Copy, Debug)]
pub enum F {
    /// círculo cheio (cx, cy, r)
    C(f32, f32, f32),
    /// arco (cx, cy, r, espessura, a0, a1) em graus no sentido horário a partir do topo
    A(f32, f32, f32, f32, f32, f32),
    /// traço de ponta redonda (x0, y0, x1, y1, espessura)
    S(f32, f32, f32, f32, f32),
    /// retângulo de canto redondo (x, y, w, h, raio)
    R(f32, f32, f32, f32, f32),
    /// polígono cheio
    P(&'static [(f32, f32)]),
}

/// (soma = true / recorta = false, forma). A ordem importa: um recorte só tira o que veio antes.
pub type Op = (bool, F);

const fn s(x0: f32, y0: f32, x1: f32, y1: f32, t: f32) -> Op {
    (true, F::S(x0, y0, x1, y1, t))
}
const fn cut(f: F) -> Op {
    (false, f)
}

static CORACAO: &[Op] = &[
    (true, F::C(0.30, 0.36, 0.21)),
    (true, F::C(0.70, 0.36, 0.21)),
    (true, F::P(&[(0.105, 0.42), (0.895, 0.42), (0.5, 0.88)])),
    // batimento recortado no meio
    cut(F::S(0.20, 0.50, 0.37, 0.50, 0.075)),
    cut(F::S(0.37, 0.50, 0.44, 0.37, 0.075)),
    cut(F::S(0.44, 0.37, 0.55, 0.63, 0.075)),
    cut(F::S(0.55, 0.63, 0.62, 0.50, 0.075)),
    cut(F::S(0.62, 0.50, 0.80, 0.50, 0.075)),
];
static ESCUDO: &[Op] = &[
    (true, F::P(&[(0.5, 0.05), (0.87, 0.17), (0.86, 0.50), (0.76, 0.72), (0.5, 0.95), (0.24, 0.72), (0.14, 0.50), (0.13, 0.17)])),
    cut(F::C(0.5, 0.37, 0.105)),
    cut(F::S(0.38, 0.67, 0.62, 0.67, 0.17)),
];
static MIC: &[Op] = &[
    s(0.5, 0.21, 0.5, 0.45, 0.30),
    cut(F::S(0.5, 0.21, 0.5, 0.45, 0.15)),
    (true, F::A(0.5, 0.46, 0.27, 0.075, 90.0, 270.0)),
    s(0.5, 0.74, 0.5, 0.90, 0.075),
    s(0.36, 0.90, 0.64, 0.90, 0.075),
];
static SETA: &[Op] = &[
    s(0.88, 0.12, 0.12, 0.45, 0.08),
    s(0.12, 0.45, 0.47, 0.53, 0.08),
    s(0.47, 0.53, 0.55, 0.88, 0.08),
    s(0.55, 0.88, 0.88, 0.12, 0.08),
];
static COMIDA: &[Op] = &[
    (true, F::C(0.5, 0.5, 0.37)),
    cut(F::C(0.5, 0.5, 0.12)),
    cut(F::S(0.30, 0.36, 0.36, 0.30, 0.055)),
    cut(F::S(0.61, 0.25, 0.68, 0.30, 0.055)),
    cut(F::S(0.72, 0.52, 0.73, 0.60, 0.055)),
    cut(F::S(0.29, 0.62, 0.34, 0.69, 0.055)),
];
static BEBIDA: &[Op] = &[
    (true, F::R(0.16, 0.36, 0.50, 0.50, 0.10)),
    (true, F::A(0.67, 0.58, 0.12, 0.075, 0.0, 180.0)),
    s(0.29, 0.10, 0.29, 0.24, 0.055),
    s(0.41, 0.08, 0.41, 0.24, 0.055),
    s(0.53, 0.10, 0.53, 0.24, 0.055),
];
static ESTRESSE: &[Op] = &[
    (true, F::R(0.13, 0.15, 0.74, 0.72, 0.17)),
    cut(F::S(0.28, 0.38, 0.42, 0.45, 0.07)),
    cut(F::S(0.72, 0.38, 0.58, 0.45, 0.07)),
    cut(F::A(0.5, 0.80, 0.15, 0.07, -55.0, 55.0)),
    s(0.80, 0.05, 0.90, 0.16, 0.06),
    s(0.90, 0.05, 0.80, 0.16, 0.06),
];
static OXIGENIO: &[Op] = &[
    (true, F::R(0.08, 0.30, 0.74, 0.40, 0.17)),
    cut(F::R(0.15, 0.37, 0.27, 0.26, 0.09)),
    cut(F::R(0.48, 0.37, 0.27, 0.26, 0.09)),
    s(0.90, 0.12, 0.90, 0.62, 0.07),
    s(0.90, 0.62, 0.78, 0.70, 0.07),
    (true, F::A(0.62, 0.86, 0.06, 0.045, 0.0, 360.0)),
];
static FAROL: &[Op] = &[
    (true, F::A(0.44, 0.5, 0.25, 0.08, 180.0, 360.0)),
    s(0.44, 0.25, 0.44, 0.75, 0.08),
    s(0.58, 0.32, 0.88, 0.32, 0.07),
    s(0.58, 0.50, 0.88, 0.50, 0.07),
    s(0.58, 0.68, 0.88, 0.68, 0.07),
];
static MOTOR: &[Op] = &[
    (true, F::R(0.20, 0.34, 0.58, 0.42, 0.06)),
    cut(F::R(0.28, 0.42, 0.42, 0.26, 0.03)),
    s(0.36, 0.22, 0.62, 0.22, 0.08),
    s(0.49, 0.22, 0.49, 0.34, 0.08),
    s(0.08, 0.44, 0.08, 0.66, 0.08),
    s(0.08, 0.55, 0.20, 0.55, 0.08),
    s(0.78, 0.48, 0.92, 0.42, 0.08),
    s(0.92, 0.42, 0.92, 0.70, 0.08),
];
static PORTA: &[Op] = &[
    s(0.16, 0.86, 0.16, 0.46, 0.075),
    s(0.16, 0.46, 0.48, 0.15, 0.075),
    s(0.48, 0.15, 0.85, 0.15, 0.075),
    s(0.85, 0.15, 0.85, 0.86, 0.075),
    s(0.85, 0.86, 0.16, 0.86, 0.075),
    s(0.18, 0.48, 0.84, 0.48, 0.06),
    s(0.62, 0.62, 0.74, 0.62, 0.07),
];

/// Os nomes aceitos em `icone = '...'`.
pub const NOMES: [&str; 11] = ["coracao", "escudo", "mic", "seta", "comida", "bebida", "estresse", "oxigenio", "farol", "motor", "porta"];

pub fn icone(nome: &str) -> Option<&'static [Op]> {
    Some(match nome {
        "coracao" => CORACAO,
        "escudo" => ESCUDO,
        "mic" => MIC,
        "seta" => SETA,
        "comida" => COMIDA,
        "bebida" => BEBIDA,
        "estresse" => ESTRESSE,
        "oxigenio" => OXIGENIO,
        "farol" => FAROL,
        "motor" => MOTOR,
        "porta" => PORTA,
        _ => return None,
    })
}

fn dentro(f: &F, x: f32, y: f32) -> bool {
    match *f {
        F::C(cx, cy, r) => (x - cx).powi(2) + (y - cy).powi(2) <= r * r,
        F::A(cx, cy, r, t, a0, a1) => {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            if (d - r).abs() > t / 2.0 {
                return false;
            }
            let ang = (x - cx).atan2(-(y - cy)).to_degrees();
            (ang - a0).rem_euclid(360.0) <= a1 - a0
        }
        F::S(x0, y0, x1, y1, t) => {
            let (dx, dy) = (x1 - x0, y1 - y0);
            let s = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
            (x - x0 - s * dx).powi(2) + (y - y0 - s * dy).powi(2) <= t * t / 4.0
        }
        F::R(rx, ry, w, h, r) => crate::tela::sdf_rrect(x, y, rx, ry, w, h, r) <= 0.0,
        F::P(pts) => {
            let mut c = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let (xi, yi) = pts[i];
                let (xj, yj) = pts[j];
                if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                    c = !c;
                }
                j = i;
            }
            c
        }
    }
}

fn cheio(ops: &[Op], x: f32, y: f32) -> bool {
    let mut v = false;
    for (soma, f) in ops {
        if dentro(f, x, y) {
            v = *soma;
        }
    }
    v
}

/// Desenha o ícone no quadrado de lado `lado` em (x, y), 4x4 amostras por pixel. `brilho`: halo redondo atrás.
pub fn desenhar_icone(cv: &mut Canvas, ops: &[Op], x: f32, y: f32, lado: f32, c: Rgba, brilho: f32) {
    if lado < 1.0 {
        return;
    }
    if brilho > 0.0 {
        let (cx, cy, r) = (x + lado / 2.0, y + lado / 2.0, lado * 0.5 + brilho);
        cv.cobrir(cx - r, cy - r, cx + r, cy + r, Rgba(c.0, c.1, c.2, c.3 * 0.45), |px, py| {
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() / r;
            let f = (1.0 - d).max(0.0);
            f * f
        });
    }
    cv.cobrir(x, y, x + lado, y + lado, c, |px, py| {
        let mut n = 0;
        for j in 0..4 {
            for i in 0..4 {
                let ux = (px - 0.5 + (i as f32 + 0.5) / 4.0 - x) / lado;
                let uy = (py - 0.5 + (j as f32 + 0.5) / 4.0 - y) / lado;
                if cheio(ops, ux, uy) {
                    n += 1;
                }
            }
        }
        n as f32 / 16.0
    });
}

// ------------------------------------------------------------------------------------------ velocímetro

/// Medidas do velocímetro (`tipo = 'arco'`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arco {
    pub valor: f32,
    pub max: f32,
    /// de quanto em quanto vai um número (e um traço grande)
    pub marcas: f32,
    /// ângulos das pontas (graus, horário a partir do topo)
    pub inicio: f32,
    pub fim: f32,
    /// cor do arco de dentro (quanto já foi)
    pub cor: Rgba,
}

impl Arco {
    pub fn angulo(&self, v: f32) -> f32 {
        self.inicio + (self.fim - self.inicio) * (v / self.max.max(1.0)).clamp(0.0, 1.0)
    }
}

/// Desenha o velocímetro na caixa (x, y, w, h): o círculo tem diâmetro `w` e o centro a `w/2` do topo (a parte de baixo,
/// aberta, pode ficar fora de `h`). Aro fino com brilho, traços (os de até `valor` acesos), números e o arco de dentro. O número grande do meio fica para quem monta a tela (texto por cima, `tipo = 'camada'`).
pub fn desenhar_arco(cv: &mut Canvas, f: &mut Fonts, a: &Arco, x: f32, y: f32, w: f32, s: f32) {
    let r = w / 2.0 - 3.0 * s;
    let (cx, cy) = (x + w / 2.0, y + w / 2.0);
    let branco = Rgba(255, 255, 255, 0.92);
    // aro de fora PROGRESSIVO (v156b): trilho apagado na volta toda e o aro aceso, com brilho, de `inicio` até o valor
    // (a marcha/rotação do carro não têm nativa de leitura nesta versão: o aro anda com a velocidade)
    let ate = a.angulo(a.valor);
    cv.arco(cx, cy, r, 2.0 * s, a.inicio, a.fim, Rgba(255, 255, 255, 0.22));
    if ate > a.inicio {
        cv.arco(cx, cy, r, 9.0 * s, a.inicio, ate, Rgba(a.cor.0, a.cor.1, a.cor.2, 0.16));
        cv.arco(cx, cy, r, 3.0 * s, a.inicio, ate, a.cor);
    }
    // traços a cada max/40
    let passo = (a.marcas / 4.0).max(1.0);
    let n = (a.max / passo).round() as i32;
    for i in 0..=n {
        let v = i as f32 * passo;
        let grande = (v / a.marcas).fract().abs() < 1e-3 || ((v / a.marcas).fract() - 1.0).abs() < 1e-3;
        let ang = a.angulo(v).to_radians();
        let (sx, sy) = (ang.sin(), -ang.cos());
        let r0 = r - 7.0 * s;
        let r1 = r0 - if grande { 13.0 } else { 7.0 } * s;
        let aceso = v <= a.valor + 0.01;
        let c = if aceso { branco } else { Rgba(255, 255, 255, 0.20) };
        let t = if grande { 2.2 } else { 1.5 } * s;
        cv.traco(cx + sx * r0, cy + sy * r0, cx + sx * r1, cy + sy * r1, t, c);
    }
    // números (sem o 0 e sem o máximo, como no desenho)
    let tam = (r * 0.115).round().clamp(6.0, 200.0) as u16;
    let mut v = a.marcas;
    while v < a.max - 0.01 {
        let ang = a.angulo(v).to_radians();
        let rr = r - 37.0 * s;
        let (nx, ny) = (cx + ang.sin() * rr, cy - ang.cos() * rr);
        let t = format!("{}", v.round() as i32);
        let tw = f.width(Face::Medium, tam, &t);
        f.draw(cv, Face::Medium, tam, nx - tw / 2.0, ny - f32::from(tam) * 0.62, &t, Rgba(255, 255, 255, 0.9), false);
        v += a.marcas;
    }
    // arco de dentro (como no desenho: fino e apagado nas pontas, a parte de cima na cor, com brilho)
    let ri = r * 0.42;
    cv.arco(cx, cy, ri, 2.0 * s, -112.0, 112.0, Rgba(255, 255, 255, 0.16));
    cv.arco(cx, cy, ri, 8.0 * s, -78.0, 78.0, Rgba(a.cor.0, a.cor.1, a.cor.2, a.cor.3 * 0.16));
    cv.arco(cx, cy, ri, 2.6 * s, -78.0, 78.0, a.cor);
}

// ------------------------------------------------------------------------------------------ logotipo

/// O logotipo multiSIX (`res/logo.png`, recurso 111 do launcher), decodificado uma vez: (largura, altura, RGBA).
pub fn logo() -> Option<&'static (u32, u32, Vec<u8>)> {
    static LOGO: std::sync::OnceLock<Option<(u32, u32, Vec<u8>)>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| decodificar_png(include_bytes!("../../../../res/logo.png"))).as_ref()
}

/// PNG -> (w, h, RGBA 8 bits). Só RGBA/RGB de 8 bits (o que o logotipo usa).
pub fn decodificar_png(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut d = png::Decoder::new(b);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width, info.height);
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    (rgba.len() == (w * h * 4) as usize).then_some((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pintados(cv: &Canvas) -> usize {
        cv.px.chunks(4).filter(|p| p[3] > 0).count()
    }

    #[test]
    fn todos_os_icones_desenham_dentro_do_quadrado() {
        for nome in NOMES {
            let ops = icone(nome).unwrap();
            let mut cv = Canvas::new(40, 40);
            desenhar_icone(&mut cv, ops, 4.0, 4.0, 32.0, Rgba(255, 255, 255, 1.0), 0.0);
            let n = pintados(&cv);
            assert!(n > 60 && n < 32 * 32, "{nome}: {n} pixels");
            for y in 0..40 {
                for x in 0..40 {
                    if cv.px[(y * 40 + x) * 4 + 3] > 0 {
                        assert!((3..=36).contains(&x) && (3..=36).contains(&y), "{nome} fora em {x},{y}");
                    }
                }
            }
        }
        assert!(icone("dragao").is_none());
        // o batimento recorta o coração: o centro fica vazio
        assert!(!cheio(CORACAO, 0.5, 0.5) && cheio(CORACAO, 0.3, 0.3));
        assert!(!cheio(ESCUDO, 0.5, 0.37) && cheio(ESCUDO, 0.3, 0.3));
    }

    #[test]
    fn arco_acende_ate_o_valor() {
        let mut f = Fonts::load();
        let a = Arco { valor: 60.0, max: 200.0, marcas: 20.0, inicio: -140.0, fim: 140.0, cor: Rgba(226, 185, 95, 1.0) };
        assert_eq!(a.angulo(0.0), -140.0);
        assert_eq!(a.angulo(100.0), 0.0);
        assert_eq!(a.angulo(999.0), 140.0);
        let mut cv = Canvas::new(260, 260);
        desenhar_arco(&mut cv, &mut f, &a, 0.0, 0.0, 260.0, 1.0);
        let n = pintados(&cv);
        assert!(n > 3000, "{n}");
        // embaixo no meio (a abertura) fica vazio
        assert_eq!(cv.px[(250 * 260 + 130) * 4 + 3], 0);
        // velocidade 0: menos traços acesos (soma do alfa menor)
        let soma = |cv: &Canvas| cv.px.chunks(4).map(|p| u64::from(p[3])).sum::<u64>();
        let mut c0 = Canvas::new(260, 260);
        desenhar_arco(&mut c0, &mut f, &Arco { valor: 0.0, ..a }, 0.0, 0.0, 260.0, 1.0);
        assert!(soma(&c0) < soma(&cv));
    }

    #[test]
    fn logo_decodifica() {
        let (w, h, px) = logo().unwrap();
        assert!(*w > 100 && *h > 30 && px.len() == (*w * *h * 4) as usize);
        assert!(px.chunks(4).any(|p| p[3] == 0) && px.chunks(4).any(|p| p[3] == 255), "tem transparência");
    }
}
