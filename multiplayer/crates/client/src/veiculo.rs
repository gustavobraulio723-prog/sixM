//! v165: o carro para os scripts (o "bloco carro" que um RP precisa: chave, tranca, portas, motor, conserto,
//! carro mais perto). Refeito do zero para o multiSIX; o FasterMP (GPL) foi lido só para entender o que cada
//! sistema faz, nenhuma linha vem dele.
//!
//! Funções dos scripts (prelúdio em `scripts.rs`), alvo `"current"` = o carro em que o jogador está,
//! `"nearby"` = o carro mais perto (o último que `SixmGetNearbyVehicle` achou):
//! - `SixmGetVehicle()` -> tabela ou nil: `driver`, `keyLocked`, `lockStatus`, `engineOn`, `engineHealth`,
//!   `bodyHealth`, `model`, `modelName`. Lido a cada 0,5 s enquanto algum script pediu nos últimos 10 s.
//! - `SixmGetNearbyVehicle(raio)` -> a mesma tabela + `distance`, ou nil. Raio de 1 a 15 m.
//! - `SixmSetVehicleDoorsLocked(alvo, estado)`: tranca das portas (o jogo: 1 = aberto; outros valores não medidos).
//! - `SixmUnlockVehicleKeys(alvo)` / `SixmLockVehicleKeys(alvo)`: a trava de chave do jogo ("Clone Key").
//! - `SixmSetVehicleEngine(true|false|nil)`: motor do carro em que o jogador DIRIGE; false segura desligado até
//!   nil/true ou até sair do carro.
//! - `SixmSetVehicleDoor(alvo, porta, abrir)`; `SixmRepairVehicle(alvo)`.
//! As ações vão para uma fila e rodam no próximo tick de script do jogo; devolvem true (na fila) ou false, motivo.
//! Quem pode usar o quê (dono do carro, chave) é decidido pelo script do servidor, como no FiveM.
//!
//! Nativas: todas em `game::carro`, RVA/hash da VISE (MIT), células medidas nos handlers do exe e95020b2…; a
//! trava de chave (dois bits, limpar de novo 1 s e 4 s depois porque o jogo trava um carro novo nos primeiros
//! quadros) é do Kerosene (MIT) `src/nokey.cpp`, visto no jogo por eles. `GET_CLOSEST_VEHICLE` só 10 s depois da
//! tela de carregamento (Kerosene viu essa nativa derrubar o jogo logo depois do load); flags 70 com modelo 0
//! (qualquer carro) como o FasterMP chama (fato), com 0 de reserva se 70 não achar nada (logado: medir no jogo).
//! NADA disto rodou no jogo ainda (2026-12-19).

use crate::game::carro as g;

pub type Nat = g::Nat;
pub type Entidade = (u64, u64);

pub const A_CADA_MS: u64 = 500;
pub const INTERESSE_MS: u64 = 10_000;
/// Depois da tela de carregamento, espera tanto antes de usar GET_CLOSEST_VEHICLE.
pub const PERTO_DEPOIS_MS: u64 = 10_000;
pub const RAIO_MAX: f32 = 15.0;
/// Limpa a trava de chave de novo depois de destravar (Kerosene `nokey.cpp`: 1 s e 4 s).
pub const DE_NOVO_MS: [u64; 2] = [1_000, 4_000];
pub const FILA_MAX: usize = 32;

pub const TODAS: [(&str, Nat); 17] = [
    ("PLAYER_PED_ID", g::PLAYER_PED_ID),
    ("GET_VEHICLE_PED_IS_USING", g::GET_VEHICLE_PED_IS_USING),
    ("GET_SEAT_PED_IS_USING", g::GET_SEAT_PED_IS_USING),
    ("_GET_DRIVER_SEAT_INDEX", g::GET_DRIVER_SEAT_INDEX),
    ("DOES_ENTITY_EXIST", g::DOES_ENTITY_EXIST),
    ("GET_ENTITY_MODEL", g::GET_ENTITY_MODEL),
    ("GET_ENTITY_COORDS", g::GET_ENTITY_COORDS),
    ("GET_CLOSEST_VEHICLE", g::GET_CLOSEST_VEHICLE),
    ("SET_VEHICLE_DOORS_LOCKED", g::SET_VEHICLE_DOORS_LOCKED),
    ("GET_VEHICLE_DOOR_LOCK_STATUS", g::GET_VEHICLE_DOOR_LOCK_STATUS),
    ("_VEHICLE_IS_KEY_LOCKED", g::VEHICLE_IS_KEY_LOCKED),
    ("_SET_VEHICLE_NEEDS_KEYS", g::SET_VEHICLE_NEEDS_KEYS),
    ("_SET_VEHICLE_NEVER_UNLOCKS", g::SET_VEHICLE_NEVER_UNLOCKS),
    ("SET_VEHICLE_ENGINE_ON", g::SET_VEHICLE_ENGINE_ON),
    ("SET_VEHICLE_DOOR_OPEN", g::SET_VEHICLE_DOOR_OPEN),
    ("SET_VEHICLE_DOOR_SHUT", g::SET_VEHICLE_DOOR_SHUT),
    ("SET_VEHICLE_FIXED", g::SET_VEHICLE_FIXED),
];
/// Lidas para a tabela; conferidas também (painel.rs já usa a do motor).
pub const LEITURA: [(&str, Nat); 3] = [
    ("GET_VEHICLE_ENGINE_HEALTH", g::GET_VEHICLE_ENGINE_HEALTH),
    ("GET_VEHICLE_BODY_HEALTH", g::GET_VEHICLE_BODY_HEALTH),
    ("GET_IS_VEHICLE_ENGINE_RUNNING", crate::painel::GET_IS_VEHICLE_ENGINE_RUNNING),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alvo {
    Atual,
    Perto,
}

impl Alvo {
    pub fn de(s: &str) -> Option<Alvo> {
        match s.trim().to_ascii_lowercase().as_str() {
            "current" | "atual" | "" => Some(Alvo::Atual),
            "nearby" | "perto" => Some(Alvo::Perto),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Tranca { alvo: Alvo, estado: i32 },
    Chave { alvo: Alvo, travar: bool },
    /// Some(true) liga, Some(false) desliga e segura, None solta.
    Motor(Option<bool>),
    Porta { alvo: Alvo, porta: i32, abrir: bool },
    Consertar { alvo: Alvo },
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Info {
    pub motorista: bool,
    pub chave_travada: bool,
    pub tranca: i32,
    pub motor: bool,
    pub saude_motor: f32,
    pub saude_lataria: f32,
    pub modelo: u64,
    pub distancia: f32,
}

/// Valida o que o script mandou (antes de pôr na fila).
pub fn validar(a: &Acao) -> Result<(), &'static str> {
    match a {
        Acao::Tranca { estado, .. } if !(0..=10).contains(estado) => Err("lock state must be 0..10"),
        Acao::Porta { porta, .. } if !(0..=7).contains(porta) => Err("door must be 0..7"),
        _ => Ok(()),
    }
}

pub fn raio(r: f64) -> f32 {
    if r.is_finite() { (r as f32).clamp(1.0, RAIO_MAX) } else { 5.0 }
}

/// O jogo, do jeito que este módulo precisa (o teste usa um falso).
pub trait Jogo {
    fn c(&mut self, n: Nat, cel: &[u64]) -> [u64; 4];
}

fn f32b(v: f32) -> u64 {
    v.to_bits() as u64
}
fn vec_de(r: &[u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}
fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn nulo(e: Entidade) -> bool {
    e == (0, 0)
}

#[derive(Default)]
pub struct Estado {
    pub fila: Vec<Acao>,
    pub atual: Option<Info>,
    pub perto: Option<Info>,
    perto_ent: Option<Entidade>,
    pub raio: f32,
    pub quer_atual: u64,
    pub quer_perto: u64,
    ultimo: u64,
    de_novo: Vec<(Entidade, u64)>,
    motor_preso: Option<(Entidade, u64)>,
    pronto_desde: Option<u64>,
    flags_achou: Option<u32>,
    pub log: Vec<String>,
}

impl Estado {
    fn l(&mut self, s: String) {
        if self.log.len() < 64 {
            self.log.push(s);
        }
    }

    pub fn pedir(&mut self, a: Acao) -> Result<(), &'static str> {
        validar(&a)?;
        if self.fila.len() >= FILA_MAX {
            return Err("too many vehicle requests at once");
        }
        self.fila.push(a);
        Ok(())
    }

    fn existe(j: &mut dyn Jogo, e: Entidade) -> bool {
        !nulo(e) && j.c(g::DOES_ENTITY_EXIST, &[e.0, e.1])[0] & 1 != 0
    }

    fn ler(j: &mut dyn Jogo, me: Entidade, v: Entidade, pos_me: [f32; 3]) -> Info {
        let assento = j.c(g::GET_SEAT_PED_IS_USING, &[me.0, me.1])[0] as i32;
        let dentro = j.c(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
        let motorista = (dentro[0], dentro[1]) == v && assento == j.c(g::GET_DRIVER_SEAT_INDEX, &[v.0, v.1])[0] as i32;
        let pos = vec_de(&j.c(g::GET_ENTITY_COORDS, &[v.0, v.1, 1]));
        Info {
            motorista,
            chave_travada: j.c(g::VEHICLE_IS_KEY_LOCKED, &[v.0, v.1])[0] & 0xFF != 0,
            tranca: j.c(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[v.0, v.1])[0] as i32,
            motor: j.c(crate::painel::GET_IS_VEHICLE_ENGINE_RUNNING, &[v.0, v.1])[0] & 0xFF != 0,
            saude_motor: f32::from_bits(j.c(g::GET_VEHICLE_ENGINE_HEALTH, &[v.0, v.1])[0] as u32),
            saude_lataria: f32::from_bits(j.c(g::GET_VEHICLE_BODY_HEALTH, &[v.0, v.1])[0] as u32),
            modelo: j.c(g::GET_ENTITY_MODEL, &[v.0, v.1])[0],
            distancia: if pos.iter().chain(pos_me.iter()).all(|x| x.is_finite()) { dist(pos, pos_me) } else { 0.0 },
        }
    }

    /// GET_CLOSEST_VEHICLE em volta do jogador (qualquer modelo). None = nada perto ou ainda cedo.
    fn achar_perto(&mut self, j: &mut dyn Jogo, pos: [f32; 3], agora: u64) -> Option<Entidade> {
        if self.pronto_desde.is_none_or(|d| agora < d + PERTO_DEPOIS_MS) || !pos.iter().all(|x| x.is_finite()) {
            return None;
        }
        let (c0, c1) = (f32b(pos[0]) | (f32b(pos[1]) << 32), f32b(pos[2]));
        let ordem: [u32; 2] = match self.flags_achou {
            Some(0) => [0, 70],
            _ => [70, 0],
        };
        for fl in ordem {
            let r = j.c(g::GET_CLOSEST_VEHICLE, &[c0, c1, f32b(self.raio), 0, fl as u64]);
            let e = (r[0], r[1]);
            if !nulo(e) {
                if self.flags_achou != Some(fl) {
                    self.flags_achou = Some(fl);
                    self.l(format!("veiculo: GET_CLOSEST_VEHICLE achou carro com flags {fl} (modelo 0 = qualquer)"));
                }
                return Some(e);
            }
        }
        None
    }

    fn alvo(&mut self, j: &mut dyn Jogo, alvo: Alvo, v: Entidade, pos: [f32; 3], agora: u64) -> Result<Entidade, &'static str> {
        match alvo {
            Alvo::Atual if nulo(v) => Err("not in a vehicle"),
            Alvo::Atual => Ok(v),
            Alvo::Perto => {
                let e = match self.perto_ent {
                    Some(e) if Self::existe(j, e) => Some(e),
                    _ => self.achar_perto(j, pos, agora),
                };
                e.filter(|e| Self::existe(j, *e)).ok_or("no vehicle nearby")
            }
        }
    }

    fn agir(&mut self, j: &mut dyn Jogo, a: Acao, me: Entidade, v: Entidade, pos: [f32; 3], agora: u64) {
        let alvo = match &a {
            Acao::Tranca { alvo, .. } | Acao::Chave { alvo, .. } | Acao::Porta { alvo, .. } | Acao::Consertar { alvo } => *alvo,
            Acao::Motor(_) => Alvo::Atual,
        };
        let e = match self.alvo(j, alvo, v, pos, agora) {
            Ok(e) => e,
            Err(m) => return self.l(format!("veiculo: {a:?} ignorado: {m}")),
        };
        match a {
            Acao::Tranca { estado, .. } => {
                let antes = j.c(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[e.0, e.1])[0] as i32;
                j.c(g::SET_VEHICLE_DOORS_LOCKED, &[e.0, e.1, estado as u32 as u64]);
                let depois = j.c(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[e.0, e.1])[0] as i32;
                self.l(format!("veiculo: SET_VEHICLE_DOORS_LOCKED({estado}); tranca antes {antes}, depois {depois}"));
            }
            Acao::Chave { travar: false, .. } => {
                let antes = j.c(g::VEHICLE_IS_KEY_LOCKED, &[e.0, e.1])[0] & 0xFF != 0;
                if !matches!(j.c(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[e.0, e.1])[0] as i32, 0 | 1) {
                    j.c(g::SET_VEHICLE_DOORS_LOCKED, &[e.0, e.1, 1]);
                }
                j.c(g::SET_VEHICLE_NEEDS_KEYS, &[e.0, e.1, 0]);
                j.c(g::SET_VEHICLE_NEVER_UNLOCKS, &[e.0, e.1, 0]);
                self.de_novo.retain(|(d, _)| *d != e);
                self.de_novo.extend(DE_NOVO_MS.iter().map(|ms| (e, agora + ms)));
                let depois = j.c(g::VEHICLE_IS_KEY_LOCKED, &[e.0, e.1])[0] & 0xFF != 0;
                self.l(format!("veiculo: chave destravada; trava antes {antes}, depois {depois} (de novo em 1 s e 4 s)"));
            }
            Acao::Chave { travar: true, .. } => {
                self.de_novo.retain(|(d, _)| *d != e);
                j.c(g::SET_VEHICLE_NEEDS_KEYS, &[e.0, e.1, 1]);
                j.c(g::SET_VEHICLE_NEVER_UNLOCKS, &[e.0, e.1, 1]);
                let depois = j.c(g::VEHICLE_IS_KEY_LOCKED, &[e.0, e.1])[0] & 0xFF != 0;
                self.l(format!("veiculo: chave travada; trava agora {depois}"));
            }
            Acao::Motor(m) => {
                let assento = j.c(g::GET_SEAT_PED_IS_USING, &[me.0, me.1])[0] as i32;
                if assento != j.c(g::GET_DRIVER_SEAT_INDEX, &[e.0, e.1])[0] as i32 {
                    return self.l("veiculo: motor ignorado: o jogador nao esta no banco do motorista".into());
                }
                match m {
                    Some(true) => {
                        self.motor_preso = None;
                        j.c(g::SET_VEHICLE_ENGINE_ON, &[e.0, e.1, 1, 0, 0]);
                        self.l("veiculo: SET_VEHICLE_ENGINE_ON(ligar)".into());
                    }
                    Some(false) => {
                        j.c(g::SET_VEHICLE_ENGINE_ON, &[e.0, e.1, 0, 1, 1]);
                        self.motor_preso = Some((e, agora + A_CADA_MS));
                        self.l("veiculo: SET_VEHICLE_ENGINE_ON(desligar, segurando)".into());
                    }
                    None => {
                        self.motor_preso = None;
                        self.l("veiculo: motor solto".into());
                    }
                }
            }
            Acao::Porta { porta, abrir, .. } => {
                if abrir {
                    j.c(g::SET_VEHICLE_DOOR_OPEN, &[e.0, e.1, porta as u32 as u64, 0, 0]);
                } else {
                    j.c(g::SET_VEHICLE_DOOR_SHUT, &[e.0, e.1, porta as u32 as u64, 0]);
                }
                self.l(format!("veiculo: porta {porta} {}", if abrir { "aberta" } else { "fechada" }));
            }
            Acao::Consertar { .. } => {
                let m0 = f32::from_bits(j.c(g::GET_VEHICLE_ENGINE_HEALTH, &[e.0, e.1])[0] as u32);
                let b0 = f32::from_bits(j.c(g::GET_VEHICLE_BODY_HEALTH, &[e.0, e.1])[0] as u32);
                j.c(g::SET_VEHICLE_FIXED, &[e.0, e.1]);
                let m1 = f32::from_bits(j.c(g::GET_VEHICLE_ENGINE_HEALTH, &[e.0, e.1])[0] as u32);
                let b1 = f32::from_bits(j.c(g::GET_VEHICLE_BODY_HEALTH, &[e.0, e.1])[0] as u32);
                self.l(format!("veiculo: SET_VEHICLE_FIXED; motor {m0:.2} -> {m1:.2}, lataria {b0:.2} -> {b1:.2}"));
            }
        }
    }

    /// Um tick de script do jogo. `na_tela` = tela de carregamento na frente.
    pub fn tick(&mut self, j: &mut dyn Jogo, agora: u64, na_tela: bool) {
        if na_tela {
            self.pronto_desde = None;
            self.atual = None;
            self.perto = None;
            self.perto_ent = None;
            self.motor_preso = None;
            self.de_novo.clear();
            if !self.fila.is_empty() {
                self.fila.clear();
                self.l("veiculo: pedidos descartados: tela de carregamento".into());
            }
            return;
        }
        let p = j.c(g::PLAYER_PED_ID, &[]);
        let me = (p[0], p[1]);
        if nulo(me) {
            return;
        }
        self.pronto_desde.get_or_insert(agora);
        let u = j.c(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
        let v = (u[0], u[1]);
        let pos = vec_de(&j.c(g::GET_ENTITY_COORDS, &[me.0, me.1, 1]));
        for a in std::mem::take(&mut self.fila) {
            self.agir(j, a, me, v, pos, agora);
        }
        // a trava de chave de novo (o jogo trava um carro novo nos primeiros quadros)
        let (agora_sim, depois): (Vec<_>, Vec<_>) = std::mem::take(&mut self.de_novo).into_iter().partition(|(_, t)| *t <= agora);
        self.de_novo = depois;
        for (e, _) in agora_sim {
            if Self::existe(j, e) {
                j.c(g::SET_VEHICLE_NEEDS_KEYS, &[e.0, e.1, 0]);
                j.c(g::SET_VEHICLE_NEVER_UNLOCKS, &[e.0, e.1, 0]);
            }
        }
        // motor desligado segurado: só enquanto o jogador está naquele carro
        if let Some((e, prox)) = self.motor_preso {
            if e != v || !Self::existe(j, e) {
                self.motor_preso = None;
                self.l("veiculo: motor solto (saiu do carro)".into());
            } else if agora >= prox {
                j.c(g::SET_VEHICLE_ENGINE_ON, &[e.0, e.1, 0, 1, 1]);
                self.motor_preso = Some((e, agora + A_CADA_MS));
            }
        }
        if agora < self.ultimo + A_CADA_MS {
            return;
        }
        self.ultimo = agora;
        if agora < self.quer_atual + INTERESSE_MS {
            self.atual = (!nulo(v)).then(|| Self::ler(j, me, v, pos));
        }
        if agora < self.quer_perto + INTERESSE_MS {
            self.perto_ent = self.achar_perto(j, pos, agora).filter(|e| Self::existe(j, *e));
            self.perto = self.perto_ent.map(|e| Self::ler(j, me, e, pos)).filter(|i| i.distancia <= self.raio + 2.0);
            if self.perto.is_none() {
                self.perto_ent = None;
            }
        }
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static E: Mutex<Option<Estado>> = Mutex::new(None);
    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);

    fn agora() -> u64 {
        INICIO.lock().map(|mut i| i.get_or_insert_with(Instant::now).elapsed().as_millis() as u64 + INTERESSE_MS).unwrap_or(0)
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some((nome, n)) = TODAS.iter().chain(LEITURA.iter()).find(|(_, n)| !crate::cru::conferir_hash(mem, base, n.0, n.1)) {
            return vec![format!("veiculo: PARADO: o codigo em {:#010x} nao tem o hash de {nome}", n.0)];
        }
        if let Ok(mut e) = E.lock() {
            *e = Some(Estado { raio: 5.0, ..Default::default() });
        }
        PRONTO.store(true, Ordering::Release);
        vec!["veiculo: nativas conferidas; SixmGetVehicle/SixmGetNearbyVehicle/chave/tranca/portas/motor/conserto ligados".into()]
    }

    fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
        if !PRONTO.load(Ordering::Acquire) {
            return None;
        }
        E.lock().ok()?.as_mut().map(f)
    }

    pub fn atual() -> Option<Info> {
        let t = agora();
        com(|e| {
            e.quer_atual = t;
            e.atual.clone()
        })
        .flatten()
    }
    pub fn perto(r: f64) -> Option<Info> {
        let t = agora();
        com(|e| {
            e.quer_perto = t;
            e.raio = raio(r);
            e.perto.clone()
        })
        .flatten()
    }
    pub fn pedir(a: Acao) -> Result<(), &'static str> {
        com(|e| e.pedir(a)).unwrap_or(Err("vehicle functions are off (natives not confirmed)"))
    }
    pub fn drenar() -> Vec<String> {
        com(|e| std::mem::take(&mut e.log)).unwrap_or_default()
    }

    struct Vivo(u64);
    impl Jogo for Vivo {
        fn c(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            // SAFETY: hashes conferidos em `iniciar`; células medidas nos handlers (game::carro); tick de script.
            unsafe { hook::call_native(self.0, n.0, cel) }
        }
    }

    pub fn script_tick(base: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let t = agora();
        let na_tela = crate::carregando::NA_TELA.load(Ordering::Acquire);
        let Ok(mut g) = E.try_lock() else { return };
        let Some(e) = g.as_mut() else { return };
        // nada pedido e ninguém lendo: não chama o jogo
        if e.fila.is_empty() && t >= e.quer_atual + INTERESSE_MS && t >= e.quer_perto + INTERESSE_MS && !e.ocupado() && !na_tela {
            return;
        }
        e.tick(&mut Vivo(base), t, na_tela);
    }
}

impl Estado {
    /// Ainda tem trabalho de fundo (trava de chave de novo, motor segurado).
    pub fn ocupado(&self) -> bool {
        !self.de_novo.is_empty() || self.motor_preso.is_some()
    }
}

#[cfg(windows)]
pub fn atual() -> Option<Info> {
    vivo::atual()
}
#[cfg(not(windows))]
pub fn atual() -> Option<Info> {
    None
}
#[cfg(windows)]
pub fn perto(r: f64) -> Option<Info> {
    vivo::perto(r)
}
#[cfg(not(windows))]
pub fn perto(_: f64) -> Option<Info> {
    None
}
#[cfg(windows)]
pub fn pedir(a: Acao) -> Result<(), &'static str> {
    vivo::pedir(a)
}
#[cfg(not(windows))]
pub fn pedir(_: Acao) -> Result<(), &'static str> {
    Err("vehicle functions only run in the game")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const ME: Entidade = (0x11, 0x22);
    const CARRO: Entidade = (0xAA, 0xBB);
    const OUTRO: Entidade = (0xCC, 0xDD);

    #[derive(Default)]
    struct Falso {
        dentro: bool,
        motorista: bool,
        perto: Option<Entidade>,
        chave: HashMap<Entidade, (bool, bool)>,
        tranca: HashMap<Entidade, i32>,
        motor: Vec<(Entidade, u64, u64, u64)>,
        chamadas: Vec<u32>,
        fixo: bool,
    }
    impl Jogo for Falso {
        fn c(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            self.chamadas.push(n.0);
            let e = || (cel[0], cel[1]);
            match n {
                g::PLAYER_PED_ID => [ME.0, ME.1, 0, 0],
                g::GET_VEHICLE_PED_IS_USING => if self.dentro { [CARRO.0, CARRO.1, 0, 0] } else { [0; 4] },
                g::GET_SEAT_PED_IS_USING => [if self.motorista { (-1i64) as u64 } else { 0 }, 0, 0, 0],
                g::GET_DRIVER_SEAT_INDEX => [(-1i64) as u64, 0, 0, 0],
                g::DOES_ENTITY_EXIST => [1, 0, 0, 0],
                g::GET_ENTITY_COORDS => {
                    let z = if e() == ME { 0.0f32 } else { 3.0 };
                    [0, f32b(z), 0, 0]
                }
                g::GET_CLOSEST_VEHICLE => match self.perto {
                    Some(p) if cel[4] == 70 => [p.0, p.1, 0, 0],
                    _ => [0; 4],
                },
                g::VEHICLE_IS_KEY_LOCKED => {
                    let (a, b) = self.chave.get(&e()).copied().unwrap_or((true, true));
                    [(a || b) as u64, 0, 0, 0]
                }
                g::SET_VEHICLE_NEEDS_KEYS => {
                    self.chave.entry(e()).or_insert((true, true)).0 = cel[2] & 1 == 1;
                    [0; 4]
                }
                g::SET_VEHICLE_NEVER_UNLOCKS => {
                    self.chave.entry(e()).or_insert((true, true)).1 = cel[2] & 1 == 1;
                    [0; 4]
                }
                g::GET_VEHICLE_DOOR_LOCK_STATUS => [*self.tranca.get(&e()).unwrap_or(&2) as u64, 0, 0, 0],
                g::SET_VEHICLE_DOORS_LOCKED => {
                    self.tranca.insert(e(), cel[2] as i32);
                    [0; 4]
                }
                g::SET_VEHICLE_ENGINE_ON => {
                    self.motor.push((e(), cel[2], cel[3], cel[4]));
                    [0; 4]
                }
                g::SET_VEHICLE_FIXED => {
                    self.fixo = true;
                    [0; 4]
                }
                g::GET_VEHICLE_ENGINE_HEALTH | g::GET_VEHICLE_BODY_HEALTH => [f32b(if self.fixo { 1.0 } else { 0.3 }), 0, 0, 0],
                _ => [0; 4],
            }
        }
    }

    fn est() -> Estado {
        Estado { raio: 5.0, ..Default::default() }
    }

    #[test]
    fn destravar_chave_limpa_de_novo_em_1_e_4_segundos() {
        let mut j = Falso { dentro: true, motorista: true, ..Default::default() };
        let mut e = est();
        e.pedir(Acao::Chave { alvo: Alvo::Atual, travar: false }).unwrap();
        e.tick(&mut j, 0, false);
        assert_eq!(j.chave[&CARRO], (false, false));
        assert_eq!(j.tranca[&CARRO], 1, "portas destrancadas junto");
        // o jogo trava de novo; o módulo limpa em 1 s e 4 s
        j.chave.insert(CARRO, (true, true));
        e.tick(&mut j, 999, false);
        assert_eq!(j.chave[&CARRO], (true, true));
        e.tick(&mut j, 1000, false);
        assert_eq!(j.chave[&CARRO], (false, false));
        j.chave.insert(CARRO, (true, false));
        e.tick(&mut j, 4000, false);
        assert_eq!(j.chave[&CARRO], (false, false));
        assert!(!e.ocupado());
    }

    #[test]
    fn travar_cancela_os_destravar_pendentes() {
        let mut j = Falso { dentro: true, ..Default::default() };
        let mut e = est();
        e.pedir(Acao::Chave { alvo: Alvo::Atual, travar: false }).unwrap();
        e.tick(&mut j, 0, false);
        e.pedir(Acao::Chave { alvo: Alvo::Atual, travar: true }).unwrap();
        e.tick(&mut j, 100, false);
        e.tick(&mut j, 5000, false);
        assert_eq!(j.chave[&CARRO], (true, true));
    }

    #[test]
    fn motor_so_do_motorista_e_segura_desligado_ate_sair() {
        let mut j = Falso { dentro: true, motorista: false, ..Default::default() };
        let mut e = est();
        e.pedir(Acao::Motor(Some(false))).unwrap();
        e.tick(&mut j, 0, false);
        assert!(j.motor.is_empty(), "passageiro nao mexe no motor");
        j.motorista = true;
        e.pedir(Acao::Motor(Some(false))).unwrap();
        e.tick(&mut j, 100, false);
        assert_eq!(j.motor.last().unwrap(), &(CARRO, 0, 1, 1));
        e.tick(&mut j, 700, false);
        assert_eq!(j.motor.len(), 2, "segurado a cada 0,5 s");
        j.dentro = false;
        e.tick(&mut j, 1300, false);
        assert!(!e.ocupado(), "saiu do carro: soltou");
    }

    #[test]
    fn perto_espera_10_s_depois_do_load_e_usa_flags_70() {
        let mut j = Falso { perto: Some(OUTRO), ..Default::default() };
        let mut e = est();
        e.quer_perto = 0;
        e.tick(&mut j, 0, false);
        assert!(e.perto.is_none());
        assert!(!j.chamadas.contains(&g::GET_CLOSEST_VEHICLE.0), "cedo demais depois do load");
        e.quer_perto = 9_000;
        e.tick(&mut j, 10_000, false);
        let p = e.perto.clone().expect("achou");
        assert!((p.distancia - 3.0).abs() < 0.01);
        assert!(p.chave_travada && !p.motorista);
        e.pedir(Acao::Tranca { alvo: Alvo::Perto, estado: 2 }).unwrap();
        e.tick(&mut j, 10_100, false);
        assert_eq!(j.tranca[&OUTRO], 2);
    }

    #[test]
    fn tela_de_carregamento_limpa_tudo() {
        let mut j = Falso { dentro: true, ..Default::default() };
        let mut e = est();
        e.pedir(Acao::Consertar { alvo: Alvo::Atual }).unwrap();
        e.tick(&mut j, 0, true);
        assert!(e.fila.is_empty() && !j.fixo && j.chamadas.is_empty());
        e.pedir(Acao::Consertar { alvo: Alvo::Atual }).unwrap();
        e.tick(&mut j, 10, false);
        assert!(j.fixo);
    }

    #[test]
    fn validacao_e_alvo() {
        assert!(validar(&Acao::Porta { alvo: Alvo::Atual, porta: 9, abrir: true }).is_err());
        assert!(validar(&Acao::Tranca { alvo: Alvo::Atual, estado: -1 }).is_err());
        assert_eq!(Alvo::de("nearby"), Some(Alvo::Perto));
        assert_eq!(Alvo::de("xx"), None);
        assert_eq!(raio(99.0), RAIO_MAX);
        assert_eq!(raio(f64::NAN), 5.0);
        let mut j = Falso::default();
        let mut e = est();
        e.pedir(Acao::Consertar { alvo: Alvo::Atual }).unwrap();
        e.tick(&mut j, 0, false);
        assert!(!j.fixo && e.log.iter().any(|l| l.contains("not in a vehicle")));
    }
}
