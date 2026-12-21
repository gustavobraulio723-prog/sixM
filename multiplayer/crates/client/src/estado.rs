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
//!
//! v140, depois do bloco do carro (só o motorista manda; leitores antigos ignoram):
//!   u8 marca 'E' (0x45) | u8 portas abertas | u8 portas quebradas | u8 pneus furados | u8 janelas faltando
//!   (bit = índice 0..5) | u8 lataria 0..250 | u8 motor 0..250 (a saúde 0..1 do jogo × 250) | u32 preset (0 = não lido)
//! Total com carro e estado: 48 bytes (37 + 11) (o servidor e o lv.rs só passam extensão até 64: `kMaxExt`, server.cpp:601).
//! O servidor não lê estes bytes (só guarda e repassa): nada muda nele.

pub const VERSAO: u8 = 1;
pub const MARCA_ESTADO: u8 = 0x45;
/// Tamanho máximo da extensão que o servidor aceita (`kMaxExt` em `online/net/protocol.h`).
pub const MAX_EXT: usize = 64;

/// Portas, pneus, janelas, saúde e preset de um carro (bit = índice 0..5). Formato e escala: VI:MP `vehstate.h:20-22,115-118`
/// (que portou do ReVIved-MP, GPL: só os fatos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstadoCarro {
    pub portas_abertas: u8,
    pub portas_quebradas: u8,
    pub pneus: u8,
    pub janelas: u8,
    /// 0..250 (saúde 0..1 do jogo × 250).
    pub lataria: u8,
    pub motor: u8,
    /// Preset do carro (componente de aparência +0x2E4); 0 = não lido.
    pub preset: u32,
}

impl Default for EstadoCarro {
    fn default() -> Self {
        EstadoCarro { portas_abertas: 0, portas_quebradas: 0, pneus: 0, janelas: 0, lataria: 250, motor: 250, preset: 0 }
    }
}

/// Saúde 0..1 do jogo -> 0..250 (não-número = inteiro, como o VI:MP).
pub fn saude(v: f32) -> u8 {
    if v.is_nan() {
        return 250;
    }
    if v <= 0.0 {
        0
    } else if v >= 1.0 {
        250
    } else {
        (v * 250.0 + 0.5) as u8
    }
}

impl EstadoCarro {
    /// Vale mandar/aplicar: mudou uma parte, ou a saúde mudou 8 ou mais (oscila um ou dois pontos).
    pub fn diferente(&self, o: &EstadoCarro) -> bool {
        self.portas_abertas != o.portas_abertas
            || self.portas_quebradas != o.portas_quebradas
            || self.pneus != o.pneus
            || self.janelas != o.janelas
            || self.lataria.abs_diff(o.lataria) >= 8
            || self.motor.abs_diff(o.motor) >= 8
    }
    /// O motorista consertou (está inteiro) e a nossa cópia está quebrada: SET_VEHICLE_FIXED antes do resto.
    pub fn precisa_consertar(tem: &EstadoCarro, quer: &EstadoCarro) -> bool {
        let quebrado = tem.portas_quebradas & !quer.portas_quebradas != 0 || tem.pneus & !quer.pneus != 0 || tem.janelas & !quer.janelas != 0;
        quebrado || (quer.lataria == 250 && quer.motor == 250 && (tem.lataria <= 242 || tem.motor <= 242))
    }
    fn encode(&self, o: &mut Vec<u8>) {
        o.extend_from_slice(&[MARCA_ESTADO, self.portas_abertas, self.portas_quebradas, self.pneus, self.janelas, self.lataria, self.motor]);
        o.extend_from_slice(&self.preset.to_le_bytes());
    }
    fn decode(b: &[u8]) -> Option<EstadoCarro> {
        if b.len() < 11 || b[0] != MARCA_ESTADO {
            return None;
        }
        Some(EstadoCarro {
            portas_abertas: b[1] & 0x3F,
            portas_quebradas: b[2] & 0x3F,
            pneus: b[3] & 0x3F,
            janelas: b[4] & 0x3F,
            lataria: b[5].min(250),
            motor: b[6].min(250),
            preset: u32::from_le_bytes([b[7], b[8], b[9], b[10]]),
        })
    }
}
pub const CORPO_PULO: u16 = 1;
pub const CORPO_QUEDA: u16 = 2;
pub const CORPO_RAGDOLL: u16 = 4;
pub const CORPO_MIRA: u16 = 8;
/// v195: mergulhou (esquiva do GTA VI, `SixmEsquiva(0)`), por ~1 s.
pub const CORPO_MERGULHO: u16 = 16;

/// v190 (`boneco_mira` = 1): o boneco de quem está mirando levanta a arma (puppet.rs). carro.rs marca quem mira.
pub static BONECO_MIRA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MIRANDO: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

pub fn set_mirando(id: u16, sim: bool) {
    let mut a = MIRANDO.lock().unwrap_or_else(|e| e.into_inner());
    a.retain(|x| *x != id);
    if sim {
        a.push(id);
    }
}

pub fn mirando(id: u16) -> bool {
    MIRANDO.lock().map(|a| a.contains(&id)).unwrap_or(false)
}

/// v192 (`boneco_morte` = 1): quem o servidor diz que está morto (Vitals) cai no chão do nosso lado (puppet.rs),
/// e só levanta (boneco novo) quando o servidor renasce ele. Vale para bots e jogadores.
pub static BONECO_MORTE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MORTOS: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

pub fn vitals_mortos(me: u16, lista: &[(u16, crate::combat::Vitals)]) {
    if lista.is_empty() {
        return;
    }
    let mut m = MORTOS.lock().unwrap_or_else(|e| e.into_inner());
    for (id, v) in lista {
        if *id == me {
            continue;
        }
        m.retain(|x| x != id);
        if v.dead() {
            m.push(*id);
        }
    }
}

/// v192: vida, colete e morto de todo jogador (inclusive eu), do último Vitals do servidor, para os scripts
/// (GetPedArmour, GetEntityHealth/IsEntityDead de outro jogador).
static VITAIS: std::sync::Mutex<Vec<(u16, i32, i32, bool)>> = std::sync::Mutex::new(Vec::new());

pub fn guardar_vitais(lista: &[(u16, crate::combat::Vitals)]) {
    let mut m = VITAIS.lock().unwrap_or_else(|e| e.into_inner());
    for (id, v) in lista {
        m.retain(|x| x.0 != *id);
        if m.len() < 1024 {
            m.push((*id, v.health as i32, v.armor as i32, v.dead()));
        }
    }
}

pub fn vitais(id: u16) -> Option<(i32, i32, bool)> {
    VITAIS.lock().ok()?.iter().find(|x| x.0 == id).map(|x| (x.1, x.2, x.3))
}

pub fn morto(id: u16) -> bool {
    MORTOS.lock().map(|m| m.contains(&id)).unwrap_or(false)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carro {
    pub modelo: u64,
    pub assento: i8,
    pub motorista: bool,
    pub pos: [f32; 3],
    /// Radianos, como o GET_ENTITY_ROTATION com ordem 2 devolve (x, y, z).
    pub rot: [f32; 3],
    pub vel: [f32; 3],
    /// v140: portas/pneus/janelas/saúde/preset (só o motorista manda).
    pub estado: Option<EstadoCarro>,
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
                if let Some(s) = &c.estado {
                    s.encode(&mut o);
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
                estado: EstadoCarro::decode(&r[33..]),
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
    Mergulhar,
}

/// Só a borda de subida do pulo vira tarefa (TASK_JUMP). Queda, ragdoll e mira ficam só no log:
/// não há native medida para tocar essas animações (ver `docs/carros.md`).
pub fn gesto(antes: u16, agora: u16) -> Option<Gesto> {
    if agora & CORPO_MERGULHO != 0 && antes & CORPO_MERGULHO == 0 {
        return Some(Gesto::Mergulhar);
    }
    (agora & CORPO_PULO != 0 && antes & CORPO_PULO == 0).then_some(Gesto::Pular)
}

/// v195: boneco mergulhando (puppet.rs não dá tarefa de andar até acabar, senão corta a animação).
static MERGULHOS: std::sync::Mutex<Vec<(u16, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

pub fn marcar_mergulho(id: u16) {
    let mut m = MERGULHOS.lock().unwrap_or_else(|e| e.into_inner());
    m.retain(|(i, t)| *i != id && t.elapsed() < std::time::Duration::from_secs(5));
    m.push((id, std::time::Instant::now()));
}

pub fn mergulhando(id: u16) -> bool {
    MERGULHOS.lock().map(|m| m.iter().any(|(i, t)| *i == id && t.elapsed() < std::time::Duration::from_millis(1400))).unwrap_or(false)
}

pub fn descrever_corpo(c: u16) -> String {
    let mut v = Vec::new();
    for (b, n) in [(CORPO_PULO, "pulo"), (CORPO_QUEDA, "queda"), (CORPO_RAGDOLL, "ragdoll"), (CORPO_MIRA, "mira"), (CORPO_MERGULHO, "mergulho")] {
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
            carro: Some(Carro { modelo: 0xFBF1_DAE4_1545_B75D, assento: -1, motorista: true, pos: [10.5, -20.25, 3.0], rot: [0.1, -0.2, 3.1], vel: [12.0, -3.5, 0.0], estado: None }),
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
    fn estado_do_carro_no_fim_e_leitor_antigo() {
        let st = EstadoCarro { portas_abertas: 0b10, portas_quebradas: 0b1, pneus: 0b1000, janelas: 0b100, lataria: 180, motor: 240, preset: 0x25A2_17E7 };
        let c = Ext {
            corpo: 0,
            carro: Some(Carro { modelo: 9, assento: -1, motorista: true, pos: [1.0, 2.0, 3.0], rot: [0.0; 3], vel: [0.0; 3], estado: Some(st) }),
        };
        let e = c.encode();
        assert_eq!(e.len(), 48);
        assert!(e.len() <= MAX_EXT, "o servidor (kMaxExt) e o lv.rs jogam fora extensao maior que 64");
        assert_eq!(Ext::decode(&e), Some(c));
        // leitor sem o bloco (v139): os 37 primeiros bytes são os mesmos e ele para aí
        let sem = Ext { carro: Some(Carro { estado: None, ..c.carro.unwrap() }), ..c };
        assert_eq!(&e[..37], &sem.encode()[..]);
        assert_eq!(Ext::decode(&e[..37]), Some(sem));
        // marca errada = sem estado
        let mut x = e.clone();
        x[37] = 0;
        assert_eq!(Ext::decode(&x).unwrap().carro.unwrap().estado, None);
    }

    #[test]
    fn saude_e_diferencas() {
        assert_eq!((saude(1.0), saude(0.0), saude(0.5), saude(-3.0), saude(f32::NAN), saude(9.0)), (250, 0, 125, 0, 250, 250));
        let a = EstadoCarro::default();
        assert!(!a.diferente(&EstadoCarro { lataria: 245, ..a }), "oscila pouco");
        assert!(a.diferente(&EstadoCarro { lataria: 240, ..a }));
        assert!(a.diferente(&EstadoCarro { pneus: 1, ..a }));
        let batido = EstadoCarro { lataria: 100, pneus: 3, ..a };
        assert!(EstadoCarro::precisa_consertar(&batido, &a), "o motorista consertou");
        assert!(!EstadoCarro::precisa_consertar(&a, &batido), "piorar nao precisa consertar");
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
