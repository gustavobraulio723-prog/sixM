//! Matemática PURA do tiro PvP do lado de quem atira (sem jogo, sem Windows, testada em qualquer máquina).
//!
//! Por que existe: o jogo NÃO deixa o jogador mirar no boneco (o ped que representa o jogador remoto), então não há
//! dano nativo. Quem atira calcula sozinho se o tiro acertaria o boneco: raio da câmera (origem + direção) contra a
//! cápsula do boneco, com alcance, campo de visão e filtros (morto, protegido, taxa). O resultado vai ao servidor
//! como `Msg::Shot` (o servidor continua sendo a autoridade: confere arma, cadência, origem, alcance e mira).
//!
//! Estado honesto (nada disto rodou no jogo):
//! - MEDIDO NO ARQUIVO: as nativas de câmera que alimentam isto (`GET_GAMEPLAY_CAM_COORD/ROT/FOV`, ver `pvp.rs`).
//! - ASSUMIDO: as medidas da cápsula (`Geometria::default`: ped de ~1,8 m com a origem do ped ~1 m acima do chão),
//!   que a rotação da câmera é (x = pitch, y = roll, z = yaw) em radianos (`Convencao::default`; o comando
//!   `pvpteste mira` mede isto no jogo e `melhor_convencao` escolhe a combinação que casa), e que o primeiro
//!   ponto do raio na cápsula é o que o servidor também enxerga (o servidor só olha o centro do alvo: 2,5 m de tolerância).
//! - NÃO FEITO: parede/obstáculo entre atirador e alvo (nenhuma sonda de colisão foi medida: `START_SHAPE_TEST_*`).

use std::collections::VecDeque;

pub type V3 = [f32; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn finito(a: V3) -> bool {
    a.iter().all(|c| c.is_finite())
}
/// Vetor unitário; `None` para zero, NaN ou infinito.
pub fn norm(a: V3) -> Option<V3> {
    if !finito(a) {
        return None;
    }
    let l = len(a);
    (l > 1e-6).then(|| mul(a, 1.0 / l))
}

/// Ângulo (graus) entre dois vetores não nulos.
pub fn angulo_graus(a: V3, b: V3) -> Option<f32> {
    let (a, b) = (norm(a)?, norm(b)?);
    Some(dot(a, b).clamp(-1.0, 1.0).acos().to_degrees())
}

/// Medidas do boneco. `pos` é o que `GET_ENTITY_COORDS` devolve para o ped (origem do ped).
/// ASSUMIDO: no GTA V a origem fica a ~1 m do chão; aqui NÃO medido.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometria {
    pub raio: f32,
    /// Do ponto `pos` até o pé (m).
    pub abaixo: f32,
    /// Do ponto `pos` até o topo da cabeça (m).
    pub acima: f32,
}

impl Default for Geometria {
    fn default() -> Self {
        Geometria { raio: 0.35, abaixo: 1.0, acima: 0.8 }
    }
}

impl Geometria {
    /// `combate_capsula = raio, abaixo, acima` (metros).
    pub fn parse(v: &str) -> Option<Geometria> {
        let n: Vec<f32> = v.split(',').map(|t| t.trim().parse::<f32>().ok().filter(|x| x.is_finite())).collect::<Option<_>>()?;
        let [raio, abaixo, acima] = n[..] else { return None };
        let ok = (0.1..=1.5).contains(&raio) && (0.3..=2.5).contains(&abaixo) && (0.3..=2.5).contains(&acima) && abaixo + acima >= 2.0 * raio;
        ok.then_some(Geometria { raio, abaixo, acima })
    }

    pub fn capsula(&self, pos: V3, extra: f32) -> Capsula {
        let r = self.raio + extra;
        Capsula { a: [pos[0], pos[1], pos[2] - self.abaixo + self.raio], b: [pos[0], pos[1], pos[2] + self.acima - self.raio], r }
    }
}

/// Segmento a-b com raio r.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsula {
    pub a: V3,
    pub b: V3,
    pub r: f32,
}

/// Menor distância t >= 0 em que o raio (origem `o`, direção UNITÁRIA `d`) toca a esfera. Origem dentro = 0.
pub fn raio_esfera(o: V3, d: V3, c: V3, r: f32) -> Option<f32> {
    let m = sub(o, c);
    let b = dot(m, d);
    let cc = dot(m, m) - r * r;
    if cc <= 0.0 {
        return Some(0.0);
    }
    if b > 0.0 {
        return None;
    }
    let disc = b * b - cc;
    (disc >= 0.0).then(|| -b - disc.sqrt())
}

/// Menor t >= 0 em que o raio toca a cápsula (lateral + as duas pontas esféricas). Origem dentro = 0.
pub fn raio_capsula(o: V3, d: V3, cap: &Capsula) -> Option<f32> {
    let mut melhor: Option<f32> = None;
    let mut ver = |t: Option<f32>| {
        if let Some(t) = t {
            melhor = Some(melhor.map_or(t, |m| m.min(t)));
        }
    };
    ver(raio_esfera(o, d, cap.a, cap.r));
    ver(raio_esfera(o, d, cap.b, cap.r));
    let ab = sub(cap.b, cap.a);
    let l2 = dot(ab, ab);
    if l2 > 1e-9 {
        let l = l2.sqrt();
        let u = mul(ab, 1.0 / l);
        let m = sub(o, cap.a);
        let (du, mu) = (dot(d, u), dot(m, u));
        let dp = sub(d, mul(u, du));
        let mp = sub(m, mul(u, mu));
        let a = dot(dp, dp);
        let b = dot(dp, mp);
        let c = dot(mp, mp) - cap.r * cap.r;
        if a > 1e-9 {
            let disc = b * b - a * c;
            if disc >= 0.0 {
                let sq = disc.sqrt();
                for t in [(-b - sq) / a, (-b + sq) / a] {
                    let s = mu + t * du;
                    if t >= 0.0 && (0.0..=l).contains(&s) {
                        ver(Some(t));
                        break;
                    }
                }
            }
        }
        if c <= 0.0 && (0.0..=l).contains(&mu) {
            ver(Some(0.0));
        }
    }
    melhor
}

/// Menor distância entre o raio (t >= 0) e o eixo da cápsula, menos o raio (negativo = acertou). Só para o log
/// ("errou por X m"): amostra o eixo em 9 pontos.
pub fn folga_ao_eixo(o: V3, d: V3, cap: &Capsula) -> f32 {
    let mut menor = f32::MAX;
    for i in 0..=8 {
        let p = add(cap.a, mul(sub(cap.b, cap.a), i as f32 / 8.0));
        let v = sub(p, o);
        let t = dot(v, d).max(0.0);
        let q = add(o, mul(d, t));
        menor = menor.min(len(sub(p, q)));
    }
    menor - cap.r
}

/// Um boneco candidato. `bloqueado` = morto ou com proteção de renascimento (o servidor recusaria).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alvo {
    pub id: u16,
    pub pos: V3,
    pub bloqueado: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mira {
    /// Alcance máximo em metros (centro do boneco e ponto de impacto).
    pub alcance: f32,
    /// Folga somada ao raio da cápsula (atraso de rede, tremida do boneco interpolado).
    pub margem: f32,
    /// Meio campo de visão em graus: alvo mais fora do eixo que isto nem é testado.
    pub fov_graus: f32,
    pub geo: Geometria,
    /// `Some(h)`: impacto a `h` m acima de `pos` ou mais vira zona "cabeça" (1). ASSUMIDO: não há id de osso medido.
    pub cabeca: Option<f32>,
}

impl Default for Mira {
    fn default() -> Self {
        Mira { alcance: 100.0, margem: 0.15, fov_graus: 45.0, geo: Geometria::default(), cabeca: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acerto3d {
    pub id: u16,
    /// Distância ao longo do raio.
    pub t: f32,
    pub ponto: V3,
    /// 0 corpo, 1 cabeça (membros: osso desconhecido, nunca devolvido).
    pub zona: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motivo {
    Invalido,
    Bloqueado,
    Longe(f32),
    ForaDoCampo(f32),
    /// Errou por tantos metros (distância do raio à cápsula já com a margem).
    Errou(f32),
}

/// Um raio contra um boneco. `d` precisa ser unitário (`norm`).
pub fn avaliar(o: V3, d: V3, alvo: &Alvo, m: &Mira) -> Result<Acerto3d, Motivo> {
    if !finito(alvo.pos) || !finito(o) || !finito(d) {
        return Err(Motivo::Invalido);
    }
    if alvo.bloqueado {
        return Err(Motivo::Bloqueado);
    }
    let para = sub(alvo.pos, o);
    let dist = len(para);
    if dist > m.alcance {
        return Err(Motivo::Longe(dist));
    }
    // Muito perto o boneco ocupa o campo todo: o filtro de ângulo só vale além de ~1 raio + 0,5 m.
    if dist > m.geo.raio + 0.5 {
        if let Some(ang) = angulo_graus(d, para) {
            if ang > m.fov_graus {
                return Err(Motivo::ForaDoCampo(ang));
            }
        }
    }
    let cap = m.geo.capsula(alvo.pos, m.margem);
    let Some(t) = raio_capsula(o, d, &cap) else { return Err(Motivo::Errou(folga_ao_eixo(o, d, &cap))) };
    if t > m.alcance {
        return Err(Motivo::Longe(t));
    }
    let ponto = add(o, mul(d, t));
    let zona = match m.cabeca {
        Some(h) if ponto[2] >= alvo.pos[2] + h => 1,
        _ => 0,
    };
    Ok(Acerto3d { id: alvo.id, t, ponto, zona })
}

/// O boneco mais perto no raio, e por que cada um dos outros ficou de fora.
pub fn escolher(o: V3, d: V3, alvos: &[Alvo], m: &Mira) -> (Option<Acerto3d>, Vec<(u16, Motivo)>) {
    let mut melhor: Option<Acerto3d> = None;
    let mut motivos = Vec::new();
    for a in alvos {
        match avaliar(o, d, a, m) {
            Ok(h) => {
                if melhor.map_or(true, |b| h.t < b.t) {
                    melhor = Some(h);
                }
            }
            Err(e) => motivos.push((a.id, e)),
        }
    }
    (melhor, motivos)
}

/// O que vai no `Msg::Shot`: origem = posição do atirador (o servidor exige no máximo 4 m de diferença da posição
/// que ele conhece; a câmera em terceira pessoa pode estar mais longe que isso), direção = do atirador ao ponto
/// de impacto. `None` se o ponto coincide com a origem (usa-se então a direção da câmera).
pub fn tiro_para_servidor(atirador: V3, ponto: V3, dir_camera: V3) -> (V3, V3) {
    let dir = norm(sub(ponto, atirador)).unwrap_or(dir_camera);
    (atirador, dir)
}

/// Limite de envio: no mínimo `taxa_ms` entre dois envios e no máximo `max_por_s` em qualquer janela de 1 s.
#[derive(Clone, Debug)]
pub struct Limitador {
    pub taxa_ms: u64,
    pub max_por_s: usize,
    ultimo: Option<u64>,
    janela: VecDeque<u64>,
}

impl Limitador {
    pub fn novo(taxa_ms: u64, max_por_s: usize) -> Limitador {
        Limitador { taxa_ms, max_por_s, ultimo: None, janela: VecDeque::new() }
    }

    pub fn permite(&self, agora: u64) -> bool {
        if self.ultimo.is_some_and(|u| agora < u + self.taxa_ms) {
            return false;
        }
        self.janela.iter().filter(|t| agora < **t + 1000).count() < self.max_por_s
    }

    pub fn registrar(&mut self, agora: u64) {
        self.ultimo = Some(agora);
        self.janela.push_back(agora);
        while self.janela.front().is_some_and(|t| agora >= *t + 1000) {
            self.janela.pop_front();
        }
    }
}

/// Como ler a rotação da câmera (3 floats em radianos) como direção: qual componente é o giro (yaw), qual é a
/// inclinação (pitch) e os sinais. O padrão é o do RAGE (x = pitch, z = yaw), NÃO medido neste jogo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Convencao {
    pub yaw: u8,
    pub pitch: u8,
    pub sinal_yaw: f32,
    pub sinal_pitch: f32,
}

impl Default for Convencao {
    fn default() -> Self {
        Convencao { yaw: 2, pitch: 0, sinal_yaw: 1.0, sinal_pitch: 1.0 }
    }
}

impl Convencao {
    /// `combate_cam = yaw, pitch, sinal_yaw, sinal_pitch` (índices 0..2, sinais 1 ou -1).
    pub fn parse(v: &str) -> Option<Convencao> {
        let p: Vec<&str> = v.split(',').map(str::trim).collect();
        let [y, p, sy, sp] = p[..] else { return None };
        let (yaw, pitch) = (y.parse::<u8>().ok()?, p.parse::<u8>().ok()?);
        let sinal = |s: &str| match s.parse::<i32>().ok()? {
            1 => Some(1.0),
            -1 => Some(-1.0),
            _ => None,
        };
        (yaw < 3 && pitch < 3 && yaw != pitch).then_some(Convencao { yaw, pitch, sinal_yaw: sinal(sy)?, sinal_pitch: sinal(sp)? })
    }

    pub fn texto(&self) -> String {
        format!("{},{},{},{}", self.yaw, self.pitch, self.sinal_yaw as i32, self.sinal_pitch as i32)
    }
}

/// Direção unitária para a frente (0 de yaw = +Y, yaw positivo gira para -X, pitch positivo olha para cima).
pub fn direcao(rot: V3, c: &Convencao) -> Option<V3> {
    if !finito(rot) {
        return None;
    }
    let yaw = rot[c.yaw as usize] * c.sinal_yaw;
    let pitch = rot[c.pitch as usize] * c.sinal_pitch;
    norm([-yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin()])
}

/// A direção verdadeira de uma amostra de medição.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdade {
    /// 3D (câmera -> uma entidade que o jogo diz que estamos mirando).
    Completa(V3),
    /// Só o plano horizontal (vetor "para a frente" do ped que atira).
    Horizontal([f32; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Amostra {
    pub rot: V3,
    pub verdade: Verdade,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Escolha {
    pub conv: Convencao,
    pub erro_graus: f32,
    /// Erro da melhor combinação com OUTRO componente de yaw (mostra se a escolha é folgada ou duvidosa).
    pub erro_outro_yaw: f32,
    pub amostras: usize,
}

fn erro_amostra(a: &Amostra, c: &Convencao) -> Option<f32> {
    let d = direcao(a.rot, c)?;
    match a.verdade {
        Verdade::Completa(v) => angulo_graus(d, v),
        Verdade::Horizontal(h) => angulo_graus([d[0], d[1], 0.0], [h[0], h[1], 0.0]),
    }
}

/// Entre as 24 combinações (yaw 0..2 × pitch 0..2 diferentes × sinais) a de menor erro médio. Pitch só é
/// distinguível com amostras `Completa`; sem elas o pitch fica no padrão. Precisa de pelo menos 3 amostras.
pub fn melhor_convencao(amostras: &[Amostra]) -> Option<Escolha> {
    if amostras.len() < 3 {
        return None;
    }
    let tem_completa = amostras.iter().any(|a| matches!(a.verdade, Verdade::Completa(_)));
    let mut todas: Vec<(Convencao, f32)> = Vec::new();
    for yaw in 0..3u8 {
        for pitch in 0..3u8 {
            if yaw == pitch {
                continue;
            }
            // sem amostras 3D o pitch não pesa: só avalia um (o padrão, ou o próximo livre se o yaw o ocupa)
            if !tem_completa && pitch != if yaw == Convencao::default().pitch { 1 } else { Convencao::default().pitch } {
                continue;
            }
            for sy in [1.0f32, -1.0] {
                for sp in [1.0f32, -1.0] {
                    let c = Convencao { yaw, pitch, sinal_yaw: sy, sinal_pitch: sp };
                    let erros: Option<Vec<f32>> = amostras.iter().map(|a| erro_amostra(a, &c)).collect();
                    if let Some(e) = erros {
                        todas.push((c, e.iter().sum::<f32>() / e.len() as f32));
                    }
                }
            }
        }
    }
    let (conv, erro) = *todas.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    let outro = todas.iter().filter(|(c, _)| c.yaw != conv.yaw).map(|(_, e)| *e).fold(f32::MAX, f32::min);
    Some(Escolha { conv, erro_graus: erro, erro_outro_yaw: outro, amostras: amostras.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap() -> Capsula {
        Geometria::default().capsula([0.0, 10.0, 1.0], 0.0)
    }

    #[test]
    fn esfera_acerta_erra_dentro_e_atras() {
        let d = [0.0, 1.0, 0.0];
        assert!((raio_esfera([0.0, 0.0, 0.0], d, [0.0, 10.0, 0.0], 1.0).unwrap() - 9.0).abs() < 1e-4);
        assert_eq!(raio_esfera([0.0, 0.0, 0.0], d, [3.0, 10.0, 0.0], 1.0), None, "passa ao lado");
        assert_eq!(raio_esfera([0.0, 0.0, 0.0], d, [0.0, -10.0, 0.0], 1.0), None, "esfera atrás");
        assert_eq!(raio_esfera([0.0, 10.0, 0.0], d, [0.0, 10.0, 0.0], 1.0), Some(0.0), "origem dentro");
        let rasante = raio_esfera([1.0, 0.0, 0.0], d, [0.0, 10.0, 0.0], 1.0).unwrap();
        assert!((rasante - 10.0).abs() < 1e-3, "tangente");
    }

    #[test]
    fn capsula_lateral_pontas_e_erros() {
        let c = cap();
        // a cápsula de Geometria::default em pos (0,10,1): pé em z=0, topo em z=1.8, raio 0,35
        let d = [0.0, 1.0, 0.0];
        let t = raio_capsula([0.0, 0.0, 1.0], d, &c).unwrap();
        assert!((t - 9.65).abs() < 1e-3, "lateral: {t}");
        // por cima da cabeça
        assert_eq!(raio_capsula([0.0, 0.0, 2.5], d, &c), None);
        // raspando a ponta de cima (z 2.0 está a 0,2 do topo da esfera de cima: centro em 1.45 e raio 0,35 -> 1.8)
        assert!(raio_capsula([0.0, 0.0, 1.75], d, &c).is_some());
        assert!(raio_capsula([0.0, 0.0, 1.85], d, &c).is_none());
        // descendo de cima para baixo na vertical: acerta o topo
        let t = raio_capsula([0.0, 10.0, 5.0], [0.0, 0.0, -1.0], &c).unwrap();
        assert!((t - 3.2).abs() < 1e-3, "topo: {t}");
        // subindo por baixo: acerta o pé
        let t = raio_capsula([0.0, 10.0, -5.0], [0.0, 0.0, 1.0], &c).unwrap();
        assert!((t - 5.0).abs() < 1e-3, "pé: {t}");
        // para longe
        assert_eq!(raio_capsula([0.0, 0.0, 1.0], [0.0, -1.0, 0.0], &c), None);
        // ao lado
        assert_eq!(raio_capsula([2.0, 0.0, 1.0], d, &c), None);
        // origem dentro
        assert_eq!(raio_capsula([0.0, 10.0, 1.0], d, &c), Some(0.0));
        // raio paralelo ao eixo e fora do raio
        assert_eq!(raio_capsula([1.0, 10.0, -5.0], [0.0, 0.0, 1.0], &c), None);
    }

    #[test]
    fn folga_mede_o_quanto_errou() {
        let c = cap();
        let f = folga_ao_eixo([2.0, 0.0, 1.0], [0.0, 1.0, 0.0], &c);
        assert!((f - (2.0 - 0.35)).abs() < 0.01, "{f}");
        assert!(folga_ao_eixo([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], &c) < 0.0, "acerto = folga negativa");
    }

    #[test]
    fn geometria_do_ini() {
        assert_eq!(Geometria::parse("0.4, 1.1, 0.9"), Some(Geometria { raio: 0.4, abaixo: 1.1, acima: 0.9 }));
        assert_eq!(Geometria::parse("0.4,1.1"), None);
        assert_eq!(Geometria::parse("5,1,1"), None, "raio absurdo");
        assert_eq!(Geometria::parse("1.0,0.4,0.4"), None, "mais baixo que largo");
        assert_eq!(Geometria::parse("a,b,c"), None);
        assert_eq!(Geometria::parse("0.4,1,nan"), None);
    }

    fn mira() -> Mira {
        Mira::default()
    }

    #[test]
    fn avaliar_filtros_e_acerto() {
        let o = [0.0, 0.0, 1.0];
        let d = [0.0, 1.0, 0.0];
        let m = mira();
        let a = Alvo { id: 7, pos: [0.0, 10.0, 1.0], bloqueado: false };
        let h = avaliar(o, d, &a, &m).unwrap();
        assert_eq!((h.id, h.zona), (7, 0));
        assert!((h.t - 9.5).abs() < 0.01, "{h:?} (raio 0,35 + margem 0,15)");
        assert!((h.ponto[1] - 9.5).abs() < 0.01);
        assert_eq!(avaliar(o, d, &Alvo { bloqueado: true, ..a }, &m), Err(Motivo::Bloqueado));
        assert!(matches!(avaliar(o, d, &Alvo { pos: [0.0, 300.0, 1.0], ..a }, &m), Err(Motivo::Longe(_))), "além do alcance");
        assert!(matches!(avaliar(o, d, &Alvo { pos: [8.0, 6.0, 1.0], ..a }, &m), Err(Motivo::ForaDoCampo(_))), "53 graus fora do eixo");
        assert!(matches!(avaliar(o, d, &Alvo { pos: [3.0, 10.0, 1.0], ..a }, &m), Err(Motivo::Errou(f)) if f > 2.0), "passa 3 m ao lado");
        assert_eq!(avaliar(o, d, &Alvo { pos: [f32::NAN, 0.0, 0.0], ..a }, &m), Err(Motivo::Invalido));
        assert_eq!(avaliar([f32::NAN, 0.0, 0.0], d, &a, &m), Err(Motivo::Invalido));
    }

    #[test]
    fn avaliar_perto_ignora_o_filtro_de_angulo() {
        // a 1 m, o boneco abre bem mais de 45 graus visto de um raio que passa raspando
        let m = Mira { fov_graus: 5.0, ..mira() };
        let a = Alvo { id: 1, pos: [0.3, 0.5, 1.0], bloqueado: false };
        let r = avaliar([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], &a, &m);
        assert!(r.is_ok(), "{r:?}");
    }

    #[test]
    fn zona_cabeca_so_com_a_chave() {
        let o = [0.0, 0.0, 1.55];
        let d = [0.0, 1.0, 0.0];
        let a = Alvo { id: 2, pos: [0.0, 10.0, 1.0], bloqueado: false };
        assert_eq!(avaliar(o, d, &a, &mira()).unwrap().zona, 0);
        assert_eq!(avaliar(o, d, &a, &Mira { cabeca: Some(0.5), ..mira() }).unwrap().zona, 1);
        assert_eq!(avaliar([0.0, 0.0, 0.6], d, &a, &Mira { cabeca: Some(0.5), ..mira() }).unwrap().zona, 0);
    }

    #[test]
    fn escolhe_o_mais_perto_e_explica_o_resto() {
        let o = [0.0, 0.0, 1.0];
        let d = [0.0, 1.0, 0.0];
        let alvos = [
            Alvo { id: 1, pos: [0.0, 30.0, 1.0], bloqueado: false },
            Alvo { id: 2, pos: [0.0, 12.0, 1.0], bloqueado: false },
            Alvo { id: 3, pos: [0.0, 6.0, 1.0], bloqueado: true },
            Alvo { id: 4, pos: [9.0, 12.0, 1.0], bloqueado: false },
        ];
        let (h, why) = escolher(o, d, &alvos, &mira());
        assert_eq!(h.unwrap().id, 2);
        assert_eq!(why.len(), 2);
        assert!(why.contains(&(3, Motivo::Bloqueado)));
        let (nada, why) = escolher(o, d, &[], &mira());
        assert!(nada.is_none() && why.is_empty());
    }

    #[test]
    fn tiro_sai_da_posicao_do_atirador() {
        let (o, d) = tiro_para_servidor([0.0, 0.0, 1.0], [0.0, 10.0, 1.0], [1.0, 0.0, 0.0]);
        assert_eq!(o, [0.0, 0.0, 1.0]);
        assert!((d[1] - 1.0).abs() < 1e-6);
        let (_, d) = tiro_para_servidor([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 0.0, 0.0]);
        assert_eq!(d, [1.0, 0.0, 0.0], "ponto igual à origem: usa a câmera");
    }

    #[test]
    fn limitador_taxa_e_janela() {
        let mut l = Limitador::novo(100, 3);
        assert!(l.permite(0));
        l.registrar(0);
        assert!(!l.permite(50), "cedo demais");
        assert!(l.permite(100));
        l.registrar(100);
        l.registrar(200);
        assert!(!l.permite(300), "3 na janela de 1 s");
        assert!(!l.permite(999));
        assert!(l.permite(1000), "o de t=0 saiu da janela");
        l.registrar(1000);
        assert!(!l.permite(1050));
    }

    #[test]
    fn direcao_padrao() {
        let c = Convencao::default();
        let ap = |a: V3, b: V3| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        assert!(ap(direcao([0.0, 0.0, 0.0], &c).unwrap(), [0.0, 1.0, 0.0]));
        assert!(ap(direcao([0.0, 0.0, std::f32::consts::FRAC_PI_2], &c).unwrap(), [-1.0, 0.0, 0.0]));
        let d = direcao([std::f32::consts::FRAC_PI_4, 0.0, 0.0], &c).unwrap();
        assert!(d[2] > 0.7 && d[1] > 0.7, "pitch positivo olha para cima: {d:?}");
        assert!(direcao([f32::NAN, 0.0, 0.0], &c).is_none());
    }

    #[test]
    fn convencao_do_ini() {
        assert_eq!(Convencao::parse("2,0,1,1"), Some(Convencao::default()));
        assert_eq!(Convencao::parse(" 1 , 2 , -1 , 1 "), Some(Convencao { yaw: 1, pitch: 2, sinal_yaw: -1.0, sinal_pitch: 1.0 }));
        assert_eq!(Convencao::parse("2,2,1,1"), None);
        assert_eq!(Convencao::parse("3,0,1,1"), None);
        assert_eq!(Convencao::parse("2,0,2,1"), None);
        assert_eq!(Convencao::parse("2,0,1"), None);
        assert_eq!(Convencao::default().texto(), "2,0,1,1");
    }

    fn amostras_de(c: &Convencao, rots: &[V3], completa: bool) -> Vec<Amostra> {
        rots.iter()
            .map(|r| {
                let d = direcao(*r, c).unwrap();
                Amostra { rot: *r, verdade: if completa { Verdade::Completa(mul(d, 7.0)) } else { Verdade::Horizontal([d[0], d[1]]) } }
            })
            .collect()
    }

    #[test]
    fn acha_a_convencao_certa() {
        let rots = [[0.1, 0.05, 0.4], [-0.3, 0.1, 2.0], [0.2, -0.05, -1.2], [0.0, 0.02, 3.0], [0.35, 0.0, -2.5]];
        let padrao = Convencao::default();
        let e = melhor_convencao(&amostras_de(&padrao, &rots, true)).unwrap();
        assert_eq!(e.conv, padrao);
        assert!(e.erro_graus < 0.1 && e.erro_outro_yaw > 5.0, "{e:?}");
        let outra = Convencao { yaw: 1, pitch: 0, sinal_yaw: -1.0, sinal_pitch: -1.0 };
        let e = melhor_convencao(&amostras_de(&outra, &rots, true)).unwrap();
        assert_eq!(e.conv, outra, "{e:?}");
        // só horizontal: o yaw se acha, o pitch não pesa
        let e = melhor_convencao(&amostras_de(&Convencao { yaw: 2, pitch: 0, sinal_yaw: -1.0, sinal_pitch: 1.0 }, &rots, false)).unwrap();
        assert_eq!((e.conv.yaw, e.conv.sinal_yaw), (2, -1.0), "{e:?}");
        assert!(melhor_convencao(&amostras_de(&padrao, &rots[..2], true)).is_none(), "poucas amostras");
    }
}
