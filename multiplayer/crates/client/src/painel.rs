//! v156: o que o HUD do RP precisa ler no jogo e o servidor não sabe: carro (velocidade, motor, porta) e fôlego embaixo
//! d'água. Para os scripts: `SixmGetHudInfo()` -> { carro = bool, kmh, motor, porta, oxigenio, submerso } (nil antes da
//! primeira leitura ou com as nativas não conferidas). Lido a cada PASSO_MS só enquanto algum script pediu nos últimos 10 s.
//!
//! Nativas (RVA/hash: VISE `profiles/natives.1.0.2.1.json`; células/retorno: ViceHook NativeDB
//! `multiplayer/tools/data/vicehook-nativedb-1794606036.json`, mesmo RVA nos dois; conferidas na imagem viva em `iniciar`):
//! - PLAYER_PED_ID 0x04504480, GET_VEHICLE_PED_IS_USING 0x04BF5050 (ped 2 células, BOOL 0) -> Entity: as do combustivel.rs.
//! - ENTITY::GET_ENTITY_SPEED 0x5ACC207E04945AEF -> 0x03C0A900 (entity) -> float m/s. NativeDB "corroborated".
//! - VEHICLE::GET_IS_VEHICLE_ENGINE_RUNNING 0xD33613CFE552CF8A -> 0x04A839C0 (entity) -> BOOL. Nome só na VISE (NativeDB:
//!   sem nome, mesma assinatura). NÃO medido no jogo.
//! - VEHICLE::GET_VEHICLE_DOOR_ANGLE_RATIO 0x098A5D55219FEBD4 -> 0x04A86410 (entity, int porta) -> float 0..1. Nome só na VISE.
//!   Só portas 0 e 1 (as da frente, que todo carro tem). NÃO medido no jogo.
//! - PED::IS_PED_SWIMMING_UNDER_WATER 0xAC66D0CB3FDB7965 -> 0x04BD1A30 (entity) -> BOOL. NativeDB "corroborated".
//! - PED::_GET_PED_UNDERWATER_BREATH_REMAINING 0x25E96F6F9C85BA19 -> 0x04BCDB20 (entity) -> float. Nome só na VISE; a ESCALA
//!   não é conhecida: a fração é o lido dividido pelo maior valor já visto (fora d'água = cheio). NÃO medido no jogo.
//! Faróis: nenhuma nativa de LER o farol no catálogo (só SET_VEHICLE_LIGHTS) -> o HUD não mostra farol.
//! Nome da rua: GET_STREET_NAME_AT_COORD existe, mas o texto (GET_STREET_NAME_FROM_HASH_KEY) não está no catálogo -> sem rua.

pub type Nat = (u32, u64);

pub const PLAYER_PED_ID: Nat = crate::game::carro::PLAYER_PED_ID;
pub const GET_VEHICLE_PED_IS_USING: Nat = crate::game::carro::GET_VEHICLE_PED_IS_USING;
pub const GET_ENTITY_SPEED: Nat = (0x03C0_A900, 0x5ACC_207E_0494_5AEF);
pub const GET_IS_VEHICLE_ENGINE_RUNNING: Nat = (0x04A8_39C0, 0xD336_13CF_E552_CF8A);
pub const GET_VEHICLE_DOOR_ANGLE_RATIO: Nat = (0x04A8_6410, 0x098A_5D55_219F_EBD4);
pub const IS_PED_SWIMMING_UNDER_WATER: Nat = (0x04BD_1A30, 0xAC66_D0CB_3FDB_7965);
pub const GET_PED_UNDERWATER_BREATH_REMAINING: Nat = (0x04BC_DB20, 0x25E9_6F6F_9C85_BA19);

pub const TODAS: [(&str, Nat); 7] = [
    ("PLAYER_PED_ID", PLAYER_PED_ID),
    ("GET_VEHICLE_PED_IS_USING", GET_VEHICLE_PED_IS_USING),
    ("GET_ENTITY_SPEED", GET_ENTITY_SPEED),
    ("GET_IS_VEHICLE_ENGINE_RUNNING", GET_IS_VEHICLE_ENGINE_RUNNING),
    ("GET_VEHICLE_DOOR_ANGLE_RATIO", GET_VEHICLE_DOOR_ANGLE_RATIO),
    ("IS_PED_SWIMMING_UNDER_WATER", IS_PED_SWIMMING_UNDER_WATER),
    ("_GET_PED_UNDERWATER_BREATH_REMAINING", GET_PED_UNDERWATER_BREATH_REMAINING),
];

pub const PASSO_MS: u64 = 150;
pub const INTERESSE_MS: u64 = 10_000;

/// Uma leitura para o HUD.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Painel {
    pub carro: bool,
    pub kmh: f32,
    pub motor: bool,
    pub porta: bool,
    /// fração 0..1 do fôlego (None = leitura absurda)
    pub oxigenio: Option<f32>,
    pub submerso: bool,
}

/// m/s -> km/h (None se não for um número de velocidade).
pub fn kmh(ms: f32) -> Option<f32> {
    (ms.is_finite() && (0.0..300.0).contains(&ms)).then_some(ms * 3.6)
}

/// Fração do fôlego: lido / maior já visto. Devolve (fração, novo maior). None = leitura absurda.
pub fn folego(lido: f32, maior: f32) -> Option<(f32, f32)> {
    if !lido.is_finite() || !(0.0..100_000.0).contains(&lido) {
        return None;
    }
    let m = maior.max(lido);
    (m > 0.0).then(|| ((lido / m).clamp(0.0, 1.0), m))
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static INTERESSE: AtomicU64 = AtomicU64::new(0);
    static ULTIMO: AtomicU64 = AtomicU64::new(0);
    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);
    static LIDO: Mutex<Option<Painel>> = Mutex::new(None);
    static MAIOR: Mutex<f32> = Mutex::new(0.0);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn agora() -> Option<u64> {
        Some(INICIO.try_lock().ok()?.get_or_insert_with(Instant::now).elapsed().as_millis() as u64 + INTERESSE_MS)
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some((nome, n)) = TODAS.iter().find(|(_, n)| !crate::cru::conferir_hash(mem, base, n.0, n.1)) {
            return vec![format!("painel: PARADO: o codigo em {:#010x} nao tem o hash de {nome}; HUD sem velocimetro/oxigenio", n.0)];
        }
        PRONTO.store(true, Ordering::Release);
        vec!["painel: nativas conferidas; SixmGetHudInfo ligado (velocidade, motor, porta, folego)".into()]
    }

    pub fn ler() -> Option<Painel> {
        if !PRONTO.load(Ordering::Acquire) {
            return None;
        }
        if let Some(t) = agora() {
            INTERESSE.store(t, Ordering::Release);
        }
        // v156b: lock (não try_lock): com try_lock, quando o tick do script estava escrevendo, voltava nil e o HUD tirava o
        // velocímetro por um instante ("hud sumiu, hud apareceu"). O tick segura o lock só para copiar a leitura.
        *LIDO.lock().ok()?
    }

    pub fn drenar() -> Vec<String> {
        LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    fn log(s: String) {
        if let Ok(mut l) = LOG.try_lock() {
            if l.len() < 32 {
                l.push(s);
            }
        }
    }

    pub fn script_tick(base: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let Some(t) = agora() else { return };
        let ult = ULTIMO.load(Ordering::Relaxed);
        if t >= INTERESSE.load(Ordering::Acquire) + INTERESSE_MS || t < ult + PASSO_MS {
            return;
        }
        if ULTIMO.compare_exchange(ult, t, Ordering::AcqRel, Ordering::Relaxed).is_err() {
            return;
        }
        // SAFETY (todas): hashes conferidos em `iniciar`; células como o NativeDB; tick de script.
        let c = |n: Nat, cel: &[u64]| unsafe { hook::call_native(base, n.0, cel) };
        let p = c(PLAYER_PED_ID, &[]);
        if p[0] == 0 && p[1] == 0 {
            return;
        }
        let f = |r: [u64; 4]| f32::from_bits(r[0] as u32);
        let mut lido = Painel::default();
        let v = c(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]);
        if v[0] != 0 || v[1] != 0 {
            lido.carro = true;
            lido.kmh = kmh(f(c(GET_ENTITY_SPEED, &[v[0], v[1]]))).unwrap_or(0.0);
            lido.motor = c(GET_IS_VEHICLE_ENGINE_RUNNING, &[v[0], v[1]])[0] as u8 != 0;
            lido.porta = (0..2u64).any(|d| {
                let r = f(c(GET_VEHICLE_DOOR_ANGLE_RATIO, &[v[0], v[1], d]));
                r.is_finite() && r > 0.05
            });
        }
        lido.submerso = c(IS_PED_SWIMMING_UNDER_WATER, &[p[0], p[1]])[0] as u8 != 0;
        let bruto = f(c(GET_PED_UNDERWATER_BREATH_REMAINING, &[p[0], p[1]]));
        if let Ok(mut m) = MAIOR.try_lock() {
            let antes = *m;
            if let Some((fr, novo)) = folego(bruto, antes) {
                lido.oxigenio = Some(fr);
                *m = novo;
                if novo > antes {
                    log(format!("painel: folego maximo lido {novo:.2} (submerso {})", lido.submerso as u8));
                }
            }
        }
        if let Ok(mut g) = LIDO.try_lock() {
            let antes = *g;
            if antes.is_none_or(|a| a.carro != lido.carro) {
                log(format!("painel: {} (motor {}, porta {}, {:.0} km/h)", if lido.carro { "no carro" } else { "a pe" }, lido.motor as u8, lido.porta as u8, lido.kmh));
            }
            *g = Some(lido);
        }
    }
}

#[cfg(windows)]
pub fn ler() -> Option<Painel> {
    vivo::ler()
}
#[cfg(not(windows))]
pub fn ler() -> Option<Painel> {
    TESTE.with(|t| *t.borrow())
}

#[cfg(not(windows))]
thread_local! {
    /// Só fora do Windows (testes e prévia): o que `ler()` devolve.
    pub static TESTE: std::cell::RefCell<Option<Painel>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contas() {
        assert_eq!(kmh(10.0), Some(36.0));
        assert_eq!(kmh(f32::NAN), None);
        assert_eq!(kmh(-1.0), None);
        assert_eq!(folego(5.0, 10.0), Some((0.5, 10.0)));
        assert_eq!(folego(12.0, 10.0), Some((1.0, 12.0)));
        assert_eq!(folego(0.0, 0.0), None);
        assert_eq!(folego(f32::INFINITY, 10.0), None);
    }

    #[test]
    fn natives_dos_catalogos() {
        // as duas de carro são as mesmas do game::carro (já conferidas em uso)
        assert!(crate::game::carro::TODAS.iter().any(|(_, n)| *n == GET_VEHICLE_PED_IS_USING));
        assert!(crate::game::carro::TODAS.iter().any(|(_, n)| *n == PLAYER_PED_ID));
        // nunca PLAYER_ID
        assert!(TODAS.iter().all(|(_, n)| n.0 != 0x022D_3120));
    }
}
