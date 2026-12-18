//! v140: combustível do carro em que o jogador está, para os scripts (posto de gasolina no RP):
//! `SixmGetVehicleFuel()` -> fração 0..1, capacidade; `SixmSetVehicleFuel(f)`; `SixmSetVehicleMinFuel(f)` (1.0 = infinito).
//!
//! Natives (RVA/hash: VISE `profiles/natives.1.0.2.1.json`, mesmo RVA no NativeDB do ViceHook; células medidas no
//! handler, ver `game::carro`), uso e teste no jogo: Kerosene (MIT) `research/vehicles/NOTES.md:180-193`, `src/fuel.cpp`:
//! - `_SET_PETROL_LEVEL_FRACTION` 0x04A90D90 (veículo, f32 0..1): todo tanque = fração × capacidade.
//! - `_SET_MIN_PETROL_LEVEL_FRACTION` 0x04A905B0 (veículo, f32 0..1): piso; 1.0 = infinito, 0.0 = normal.
//! - `_GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL` 0x04A86FC0 (veículo, f32* capacidade, f32* nível).
//!
//! Lemos só enquanto algum script pediu a leitura nos últimos 10 s (a cada 0,5 s); fora de carro = nil.
//! Independe de `carros = 1` (só precisa das natives conferidas na imagem).

use crate::game::carro as g;

pub const A_CADA_MS: u64 = 500;
/// Depois do último `SixmGetVehicleFuel`, continua lendo por tanto tempo.
pub const INTERESSE_MS: u64 = 10_000;

pub const TODAS: [(&str, g::Nat); 5] = [
    ("PLAYER_PED_ID", g::PLAYER_PED_ID),
    ("GET_VEHICLE_PED_IS_USING", g::GET_VEHICLE_PED_IS_USING),
    ("_SET_PETROL_LEVEL_FRACTION", g::SET_PETROL_LEVEL_FRACTION),
    ("_SET_MIN_PETROL_LEVEL_FRACTION", g::SET_MIN_PETROL_LEVEL_FRACTION),
    ("_GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL", g::GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL),
];

/// Fração que um script pediu: 0..1; qualquer outra coisa (NaN, fora) = recusada (o jogo rejeita < 0 e > 1).
pub fn fracao_pedida(f: f64) -> Option<f32> {
    (f.is_finite() && (0.0..=1.0).contains(&f)).then_some(f as f32)
}

/// (fração 0..1, capacidade) do que o jogo devolveu; None se não parece um tanque (Kerosene: cap > 0, nível >= 0).
pub fn leitura(cap: f32, nivel: f32) -> Option<(f32, f32)> {
    (cap.is_finite() && nivel.is_finite() && cap > 0.0 && nivel >= 0.0).then(|| ((nivel / cap).clamp(0.0, 1.0), cap))
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PRONTO: AtomicBool = AtomicBool::new(false);
    /// f32 bits da fração/capacidade lidas; LIDA = há leitura válida (num carro).
    static LIDA: AtomicBool = AtomicBool::new(false);
    static FRACAO: AtomicU32 = AtomicU32::new(0);
    static CAPACIDADE: AtomicU32 = AtomicU32::new(0);
    /// Pedido pendente: f32 bits + 1 (0 = nenhum).
    static POR: AtomicU64 = AtomicU64::new(0);
    static MINIMO: AtomicU64 = AtomicU64::new(0);
    static INTERESSE: AtomicU64 = AtomicU64::new(0);
    static ULTIMO: AtomicU64 = AtomicU64::new(0);
    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn agora() -> Option<u64> {
        Some(INICIO.try_lock().ok()?.get_or_insert_with(Instant::now).elapsed().as_millis() as u64 + INTERESSE_MS)
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some((nome, n)) = TODAS.iter().find(|(_, n)| !crate::cru::conferir_hash(mem, base, n.0, n.1)) {
            return vec![format!("combustivel: PARADO: o codigo em {:#010x} nao tem o hash de {nome}", n.0)];
        }
        PRONTO.store(true, Ordering::Release);
        vec!["combustivel: nativas conferidas; SixmGetVehicleFuel/SixmSetVehicleFuel/SixmSetVehicleMinFuel ligados".into()]
    }

    pub fn ler() -> Option<(f32, f32)> {
        if !PRONTO.load(Ordering::Acquire) {
            return None;
        }
        if let Some(t) = agora() {
            INTERESSE.store(t, Ordering::Release);
        }
        LIDA.load(Ordering::Acquire).then(|| (f32::from_bits(FRACAO.load(Ordering::Acquire)), f32::from_bits(CAPACIDADE.load(Ordering::Acquire))))
    }

    pub fn por(f: f64) -> bool {
        match (PRONTO.load(Ordering::Acquire), fracao_pedida(f)) {
            (true, Some(x)) => {
                POR.store(x.to_bits() as u64 + 1, Ordering::Release);
                true
            }
            _ => false,
        }
    }

    pub fn minimo(f: f64) -> bool {
        match (PRONTO.load(Ordering::Acquire), fracao_pedida(f)) {
            (true, Some(x)) => {
                MINIMO.store(x.to_bits() as u64 + 1, Ordering::Release);
                true
            }
            _ => false,
        }
    }

    pub fn drenar() -> Vec<String> {
        LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    fn log(s: String) {
        if let Ok(mut l) = LOG.try_lock() {
            if l.len() < 64 {
                l.push(s);
            }
        }
    }

    pub fn script_tick(base: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let Some(t) = agora() else { return };
        let pedido = POR.load(Ordering::Acquire) != 0 || MINIMO.load(Ordering::Acquire) != 0;
        let interesse = t < INTERESSE.load(Ordering::Acquire) + INTERESSE_MS;
        let ult = ULTIMO.load(Ordering::Relaxed);
        if !pedido && (!interesse || t < ult + A_CADA_MS) {
            return;
        }
        if ULTIMO.compare_exchange(ult, t, Ordering::AcqRel, Ordering::Relaxed).is_err() {
            return;
        }
        // SAFETY (todas): hashes conferidos em `iniciar`; células medidas nos handlers (game::carro); tick de script.
        let c = |n: g::Nat, cel: &[u64]| unsafe { hook::call_native(base, n.0, cel) };
        let p = c(g::PLAYER_PED_ID, &[]);
        if p[0] == 0 && p[1] == 0 {
            return;
        }
        let v = c(g::GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]);
        if v[0] == 0 && v[1] == 0 {
            LIDA.store(false, Ordering::Release);
            if pedido {
                POR.store(0, Ordering::Release);
                MINIMO.store(0, Ordering::Release);
                log("combustivel: pedido ignorado: o jogador nao esta num carro".into());
            }
            return;
        }
        let ler = || {
            #[repr(C, align(16))]
            struct B([f32; 4]);
            let (mut cap, mut nivel) = (B([0.0; 4]), B([0.0; 4]));
            c(g::GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL, &[v[0], v[1], cap.0.as_mut_ptr() as u64, nivel.0.as_mut_ptr() as u64]);
            (cap.0[0], nivel.0[0])
        };
        for (fila, nat, nome) in [(&POR, g::SET_PETROL_LEVEL_FRACTION, "_SET_PETROL_LEVEL_FRACTION"), (&MINIMO, g::SET_MIN_PETROL_LEVEL_FRACTION, "_SET_MIN_PETROL_LEVEL_FRACTION")] {
            let x = fila.swap(0, Ordering::AcqRel);
            if x != 0 {
                let f = f32::from_bits((x - 1) as u32);
                let antes = ler();
                c(nat, &[v[0], v[1], f.to_bits() as u64]);
                let depois = ler();
                log(format!("combustivel: {nome}({f:.2}); tanque antes {:.1}/{:.1}, depois {:.1}/{:.1}", antes.1, antes.0, depois.1, depois.0));
            }
        }
        let (cap, nivel) = ler();
        match leitura(cap, nivel) {
            Some((f, cap)) => {
                FRACAO.store(f.to_bits(), Ordering::Release);
                CAPACIDADE.store(cap.to_bits(), Ordering::Release);
                if !LIDA.swap(true, Ordering::AcqRel) {
                    log(format!("combustivel: carro com {nivel:.1} de {cap:.1} ({:.0}%)", f * 100.0));
                }
            }
            None => LIDA.store(false, Ordering::Release),
        }
    }
}

#[cfg(windows)]
pub fn ler() -> Option<(f32, f32)> {
    vivo::ler()
}
#[cfg(not(windows))]
pub fn ler() -> Option<(f32, f32)> {
    None
}
#[cfg(windows)]
pub fn por(f: f64) -> bool {
    vivo::por(f)
}
#[cfg(not(windows))]
pub fn por(_: f64) -> bool {
    false
}
#[cfg(windows)]
pub fn minimo(f: f64) -> bool {
    vivo::minimo(f)
}
#[cfg(not(windows))]
pub fn minimo(_: f64) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fracoes_e_leituras() {
        assert_eq!(fracao_pedida(0.5), Some(0.5));
        assert_eq!(fracao_pedida(1.0), Some(1.0));
        assert_eq!(fracao_pedida(-0.1), None);
        assert_eq!(fracao_pedida(1.01), None);
        assert_eq!(fracao_pedida(f64::NAN), None);
        // Kerosene no jogo: 25,44 de 50 (o ponteiro mostrava ~50%)
        let (f, cap) = leitura(50.0, 25.44).unwrap();
        assert!((f - 0.5088).abs() < 1e-4 && cap == 50.0);
        assert_eq!(leitura(0.0, 0.0), None, "buffer nao preenchido = sem tanque");
        assert_eq!(leitura(50.0, f32::NAN), None);
        assert_eq!(leitura(50.0, 60.0), Some((1.0, 50.0)));
    }

    #[test]
    fn natives_iguais_as_do_carro() {
        // mesmo RVA/hash de game::carro (conferidos em TODAS de lá também)
        for (nome, n) in TODAS {
            assert!(g::TODAS.iter().any(|(m, k)| *k == n && m.trim_start_matches('_') == nome.trim_start_matches('_')), "{nome}");
        }
    }
}
