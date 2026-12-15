//! Extensão do estado do jogador no protocolo lv: em que carro/assento ele está, a pose do carro
//! (posição, rotação, velocidade) e o estado do corpo (pulo, queda, ragdoll, mira).
//!
//! No fio: o cliente manda estes bytes no fim do `State` (str8); o servidor C++ guarda como estão e
//! repassa no snapshot com o bit `kExt` (0x80) da entidade — só para clientes que também mandam a
//! extensão (os antigos não conhecem o bit). Ver `online/net/protocol.h` `kExt`.
//!
//! Formato (versão 1, little-endian):
//!   u8 versão (1) | u16 bits do corpo (`CORPO_*`) | u8 bits do carro (1 = está num carro, 2 = motorista)
//!   se num carro: u64 modelo | i8 assento (o que GET_SEAT_PED_IS_USING devolveu) | 3×f32 posição do carro
//!                 | 3×i16 rotação (rad × 10000, ordem 2 do GET_ENTITY_ROTATION) | 3×i16 velocidade (m/s × 50)
//! Um leitor de versão 1 ignora bytes a mais (versões futuras acrescentam no fim).

pub const VERSAO: u8 = 1;
pub const CORPO_PULO: u16 = 1;
pub const CORPO_QUEDA: u16 = 2;
pub const CORPO_RAGDOLL: u16 = 4;
pub const CORPO_MIRA: u16 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carro {
    pub modelo: u64,
    pub assento: i8,
    pub motorista: bool,
    pub pos: [f32; 3],
    /// Radianos, como o GET_ENTITY_ROTATION com ordem 2 devolve (x, y, z).
    pub rot: [f32; 3],
    pub vel: [f32; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ext {
    pub corpo: u16,
    pub carro: Option<Carro>,
}

fn q(v: f32, escala: f32) -> i16 {
    if !v.is_finite() {
        return 0;
    }
    (v * escala).round().clamp(-32767.0, 32767.0) as i16
}

impl Ext {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(40);
        o.push(VERSAO);
        o.extend_from_slice(&self.corpo.to_le_bytes());
        match &self.carro {
            None => o.push(0),
            Some(c) => {
                o.push(1 | if c.motorista { 2 } else { 0 });
                o.extend_from_slice(&c.modelo.to_le_bytes());
                o.push(c.assento as u8);
                for v in c.pos {
                    o.extend_from_slice(&v.to_le_bytes());
                }
                for v in c.rot {
                    o.extend_from_slice(&q(v, 10000.0).to_le_bytes());
                }
                for v in c.vel {
                    o.extend_from_slice(&q(v, 50.0).to_le_bytes());
                }
            }
        }
        o
    }

    pub fn decode(b: &[u8]) -> Option<Ext> {
        if b.len() < 4 || b[0] == 0 {
            return None;
        }
        let corpo = u16::from_le_bytes([b[1], b[2]]);
        if b[3] & 1 == 0 {
            return Some(Ext { corpo, carro: None });
        }
        let r = &b[4..];
        if r.len() < 8 + 1 + 12 + 6 + 6 {
            return None;
        }
        let f = |i: usize| f32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
        let s = |i: usize| i16::from_le_bytes([r[i], r[i + 1]]) as f32;
        let mut m = [0u8; 8];
        m.copy_from_slice(&r[..8]);
        let pos = [f(9), f(13), f(17)];
        if !pos.iter().all(|v| v.is_finite()) {
            return None;
        }
        Some(Ext {
            corpo,
            carro: Some(Carro {
                modelo: u64::from_le_bytes(m),
                assento: r[8] as i8,
                motorista: b[3] & 2 != 0,
                pos,
                rot: [s(21) / 10000.0, s(23) / 10000.0, s(25) / 10000.0],
                vel: [s(27) / 50.0, s(29) / 50.0, s(31) / 50.0],
            }),
        })
    }
}

/// Uma amostra da pose de um carro remoto, com o instante (s) em que chegou.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Amostra {
    pub t: f64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub vel: [f32; 3],
}

fn ang(a: f32, b: f32, k: f32) -> f32 {
    let mut d = (b - a) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    } else if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    a + d * k
}

/// Pose suave de um carro remoto: desenha `atraso` segundos atrás da amostra mais nova, entre as duas
/// amostras em volta (Hermite com as velocidades, para curvas sem "quinas"); depois da última amostra
/// continua pela velocidade por até `max_extra` s e para. Puro: sem relógio.
#[derive(Clone, Debug, Default)]
pub struct Suave {
    amostras: Vec<Amostra>,
}

impl Suave {
    pub fn push(&mut self, a: Amostra) {
        if self.amostras.last().is_some_and(|u| a.t <= u.t) {
            return;
        }
        // Salto grande (teleporte, outro carro): recomeça sem misturar.
        if let Some(u) = self.amostras.last() {
            let d = ((a.pos[0] - u.pos[0]).powi(2) + (a.pos[1] - u.pos[1]).powi(2) + (a.pos[2] - u.pos[2]).powi(2)).sqrt();
            let dt = (a.t - u.t) as f32;
            if d > 30.0 + 120.0 * dt {
                self.amostras.clear();
            }
        }
        self.amostras.push(a);
        if self.amostras.len() > 16 {
            self.amostras.remove(0);
        }
    }

    pub fn limpar(&mut self) {
        self.amostras.clear();
    }

    pub fn pose(&self, agora: f64, atraso: f64, max_extra: f64) -> Option<Amostra> {
        let ultima = *self.amostras.last()?;
        let t = agora - atraso;
        if t >= ultima.t {
            let dt = (t - ultima.t).min(max_extra) as f32;
            let mut p = ultima;
            for i in 0..3 {
                p.pos[i] += ultima.vel[i] * dt;
            }
            p.t = t;
            return Some(p);
        }
        let i = self.amostras.iter().position(|a| a.t > t)?;
        if i == 0 {
            return Some(self.amostras[0]);
        }
        let (a, b) = (self.amostras[i - 1], self.amostras[i]);
        let h = (b.t - a.t) as f32;
        let s = ((t - a.t) as f32 / h).clamp(0.0, 1.0);
        let (s2, s3) = (s * s, s * s * s);
        let (h00, h10, h01, h11) = (2.0 * s3 - 3.0 * s2 + 1.0, s3 - 2.0 * s2 + s, -2.0 * s3 + 3.0 * s2, s3 - s2);
        let mut p = a;
        for k in 0..3 {
            p.pos[k] = h00 * a.pos[k] + h10 * h * a.vel[k] + h01 * b.pos[k] + h11 * h * b.vel[k];
            p.vel[k] = a.vel[k] + (b.vel[k] - a.vel[k]) * s;
            p.rot[k] = ang(a.rot[k], b.rot[k], s);
        }
        p.t = t;
        Some(p)
    }
}

/// O que fazer com o boneco de um jogador remoto quando o estado do corpo muda.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesto {
    Pular,
}

/// Só a borda de subida do pulo vira tarefa (TASK_JUMP). Queda, ragdoll e mira ficam só no log:
/// não há native medida para tocar essas animações (ver `docs/carros.md`).
pub fn gesto(antes: u16, agora: u16) -> Option<Gesto> {
    (agora & CORPO_PULO != 0 && antes & CORPO_PULO == 0).then_some(Gesto::Pular)
}

pub fn descrever_corpo(c: u16) -> String {
    let mut v = Vec::new();
    for (b, n) in [(CORPO_PULO, "pulo"), (CORPO_QUEDA, "queda"), (CORPO_RAGDOLL, "ragdoll"), (CORPO_MIRA, "mira")] {
        if c & b != 0 {
            v.push(n);
        }
    }
    if v.is_empty() {
        "normal".into()
    } else {
        v.join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let a = Ext { corpo: CORPO_MIRA, carro: None };
        let b = a.encode();
        assert_eq!(b, vec![1, 8, 0, 0]);
        assert_eq!(Ext::decode(&b), Some(a));
        let c = Ext {
            corpo: CORPO_PULO | CORPO_QUEDA,
            carro: Some(Carro { modelo: 0xFBF1_DAE4_1545_B75D, assento: -1, motorista: true, pos: [10.5, -20.25, 3.0], rot: [0.1, -0.2, 3.1], vel: [12.0, -3.5, 0.0] }),
        };
        let e = c.encode();
        assert_eq!(e.len(), 4 + 8 + 1 + 12 + 6 + 6);
        let d = Ext::decode(&e).unwrap();
        let cd = d.carro.unwrap();
        assert_eq!(d.corpo, 3);
        assert_eq!((cd.modelo, cd.assento, cd.motorista, cd.pos), (0xFBF1_DAE4_1545_B75D, -1, true, [10.5, -20.25, 3.0]));
        assert!((cd.rot[2] - 3.1).abs() < 1e-3 && (cd.vel[1] + 3.5).abs() < 0.02);
        // versão futura com bytes a mais: lida igual
        let mut f = e.clone();
        f.extend_from_slice(&[9, 9, 9]);
        assert_eq!(Ext::decode(&f), Some(d));
        assert_eq!(Ext::decode(&e[..10]), None);
        assert_eq!(Ext::decode(&[]), None);
    }

    #[test]
    fn suave_interpola_e_extrapola() {
        let mut s = Suave::default();
        assert!(s.pose(1.0, 0.1, 0.5).is_none());
        let a = |t: f64, x: f32| Amostra { t, pos: [x, 0.0, 0.0], rot: [0.0, 0.0, 3.1], vel: [10.0, 0.0, 0.0] };
        s.push(a(0.0, 0.0));
        s.push(a(0.1, 1.0));
        s.push(a(0.2, 2.0));
        // meio do caminho entre 0.1 e 0.2 (velocidade constante: Hermite = reta)
        let p = s.pose(0.25, 0.1, 0.5).unwrap();
        assert!((p.pos[0] - 1.5).abs() < 1e-4, "{p:?}");
        // depois da última: segue pela velocidade, no máximo 0.5 s
        let p = s.pose(0.5, 0.1, 0.5).unwrap();
        assert!((p.pos[0] - 4.0).abs() < 1e-4);
        let p = s.pose(5.0, 0.1, 0.5).unwrap();
        assert!((p.pos[0] - 7.0).abs() < 1e-4);
        // rumo que passa de +pi para -pi não dá a volta inteira
        let mut s = Suave::default();
        s.push(Amostra { t: 0.0, pos: [0.0; 3], rot: [0.0, 0.0, 3.1], vel: [0.0; 3] });
        s.push(Amostra { t: 1.0, pos: [0.0; 3], rot: [0.0, 0.0, -3.1], vel: [0.0; 3] });
        let p = s.pose(0.6, 0.1, 0.5).unwrap();
        assert!(p.rot[2].abs() > 3.1, "{p:?}");
        // salto grande recomeça
        s.push(Amostra { t: 1.1, pos: [500.0, 0.0, 0.0], rot: [0.0; 3], vel: [0.0; 3] });
        assert_eq!(s.pose(1.1, 0.0, 0.5).unwrap().pos[0], 500.0);
        assert_eq!(s.amostras.len(), 1);
    }

    #[test]
    fn so_a_subida_do_pulo() {
        assert_eq!(gesto(0, CORPO_PULO), Some(Gesto::Pular));
        assert_eq!(gesto(CORPO_PULO, CORPO_PULO), None);
        assert_eq!(gesto(0, CORPO_RAGDOLL), None);
        assert_eq!(descrever_corpo(CORPO_PULO | CORPO_MIRA), "pulo+mira");
    }
}
