//! v139: a vida do JOGO é a verdade (como o VI:MP: o jogador local é dono da própria vida; os outros só seguem).
//! A cada 250 ms lemos a vida do personagem; os scripts mostram ESSA vida (`SixmGetHealth`) e o dano/cura dos scripts
//! (fome, sede, comida) entra no jogo (`SixmDamage`), então o HUD e o jogo nunca ficam diferentes.
//!
//! Nativas (RVA/hash do VISE, conferidas na imagem antes de usar; células do NativeDB do ViceHook, CC BY 4.0):
//! - GET_ENTITY_HEALTH 0x03C09F50 (entity: 2 células) -> int ("verified-high" no NativeDB). NOVA para nós.
//! - GET_ENTITY_MAX_HEALTH 0x03C0A3E0 (entity, 0) -> int. MEDIDO: 130 no Jason/Lucia (zerado.rs, v13x).
//! - SET_ENTITY_HEALTH 0x03C13BE0 (entity, vida, 0, 0, 0, 0, 0). MEDIDO: zerado.rs põe a vida cheia sem cair.
//! - IS_ENTITY_DEAD 0x03C0DDB0 (entity) -> BOOL.
//! NÃO MEDIDO: se vida 0 mata o personagem (o log mostra a vida e o "morto" lidos depois de cada dano).

use crate::hud::Nat;

pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const GET_ENTITY_HEALTH: Nat = Nat { nome: "GET_ENTITY_HEALTH", hash: 0x158C_3F08_7DC9_7878, rva: 0x03C0_9F50 };
pub const GET_ENTITY_MAX_HEALTH: Nat = Nat { nome: "GET_ENTITY_MAX_HEALTH", hash: 0x92E8_F3C3_EA28_A89F, rva: 0x03C0_A3E0 };
pub const SET_ENTITY_HEALTH: Nat = Nat { nome: "SET_ENTITY_HEALTH", hash: 0x7420_54EA_53D8_9812, rva: 0x03C1_3BE0 };
pub const IS_ENTITY_DEAD: Nat = Nat { nome: "IS_ENTITY_DEAD", hash: 0x18AF_B445_82A4_E077, rva: 0x03C0_DDB0 };
pub const TODAS: [Nat; 5] = [PLAYER_PED_ID, GET_ENTITY_HEALTH, GET_ENTITY_MAX_HEALTH, SET_ENTITY_HEALTH, IS_ENTITY_DEAD];

/// Escala dos scripts (como o FiveM): 0..200.
pub const ESCALA: i32 = 200;
pub const A_CADA_MS: u64 = 250;

/// Vida nova no jogo depois de `dano` na escala dos scripts (negativo = cura). Sempre entre 0 e `max`.
pub fn aplicar(vida: i32, max: i32, dano: i32) -> i32 {
    if max <= 0 {
        return vida;
    }
    let bruto = (dano as f64 * max as f64 / ESCALA as f64).round() as i32;
    let bruto = if dano > 0 { bruto.max(1) } else { bruto };
    (vida - bruto).clamp(0, max)
}

/// Vida do jogo na escala dos scripts (0..200).
pub fn em_escala(vida: i32, max: i32) -> i32 {
    if max <= 0 {
        return 0;
    }
    ((vida.clamp(0, max) as f64 * ESCALA as f64 / max as f64).round() as i32).clamp(0, ESCALA)
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static LIDA: AtomicBool = AtomicBool::new(false);
    static VIDA: AtomicI32 = AtomicI32::new(0);
    static MAX: AtomicI32 = AtomicI32::new(0);
    static MORTO: AtomicBool = AtomicBool::new(false);
    static DANO: AtomicI32 = AtomicI32::new(0);
    static ULTIMO: AtomicU64 = AtomicU64::new(0);
    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("vida: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        PRONTO.store(true, Ordering::Release);
        vec!["vida: nativas conferidas; SixmGetHealth/SixmDamage ligados (a vida do jogo e a verdade)".into()]
    }

    /// (vida 0..200, morto) se já lida.
    pub fn ler() -> Option<(i32, bool)> {
        LIDA.load(Ordering::Acquire).then(|| (em_escala(VIDA.load(Ordering::Acquire), MAX.load(Ordering::Acquire)), MORTO.load(Ordering::Acquire)))
    }

    /// Dano (positivo) ou cura (negativo) na escala 0..200; entra no próximo tick do script.
    pub fn danificar(n: i32) -> bool {
        if !PRONTO.load(Ordering::Acquire) {
            return false;
        }
        DANO.fetch_add(n.clamp(-ESCALA, ESCALA), Ordering::AcqRel);
        true
    }

    pub fn drenar() -> Vec<String> {
        LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let agora = {
            let Ok(mut g) = INICIO.try_lock() else { return };
            g.get_or_insert_with(Instant::now).elapsed().as_millis() as u64 + A_CADA_MS
        };
        let ult = ULTIMO.load(Ordering::Relaxed);
        let pendente = DANO.load(Ordering::Acquire) != 0;
        if (!pendente && agora < ult + A_CADA_MS) || ULTIMO.compare_exchange(ult, agora, Ordering::AcqRel, Ordering::Relaxed).is_err() {
            return;
        }
        // SAFETY (todas): hashes conferidos em `iniciar`; células como o NativeDB; tick de script.
        let c = |rva: u32, cel: &[u64]| unsafe { hook::call_native(base, rva, cel) };
        let p = c(PLAYER_PED_ID.rva, &[]);
        if p[0] == 0 && p[1] == 0 {
            return;
        }
        let max = c(GET_ENTITY_MAX_HEALTH.rva, &[p[0], p[1], 0])[0] as u32 as i32;
        let mut vida = c(GET_ENTITY_HEALTH.rva, &[p[0], p[1]])[0] as u32 as i32;
        let mut morto = c(IS_ENTITY_DEAD.rva, &[p[0], p[1]])[0] as u8 != 0;
        if !(1..100_000).contains(&max) || !(-1000..100_000).contains(&vida) {
            return;
        }
        let dano = DANO.swap(0, Ordering::AcqRel);
        if dano != 0 && !morto && aplicar(vida, max, dano) <= 0 && crate::morte::ligada() {
            // morte instantânea: dano mortal de script não mata no jogo; vira morte falsa (morte.rs avisa o servidor)
            crate::morte::vivo::morte_de_script();
            if let Ok(mut l) = LOG.try_lock() {
                l.push(format!("vida: dano {dano} (escala 200) mataria: morte falsa (morte_instantanea)"));
            }
        } else if dano != 0 && !morto {
            let nova = aplicar(vida, max, dano);
            c(SET_ENTITY_HEALTH.rva, &[p[0], p[1], nova as u32 as u64, 0, 0, 0, 0]);
            let antes = vida;
            vida = c(GET_ENTITY_HEALTH.rva, &[p[0], p[1]])[0] as u32 as i32;
            morto = c(IS_ENTITY_DEAD.rva, &[p[0], p[1]])[0] as u8 != 0;
            if let Ok(mut l) = LOG.try_lock() {
                l.push(format!("vida: {} {} (escala 200) -> jogo {antes} -> {nova}; lido depois {vida}/{max}, morto {}", if dano > 0 { "dano" } else { "cura" }, dano.abs(), morto as u8));
            }
        }
        let mudou = !LIDA.load(Ordering::Acquire) || MORTO.load(Ordering::Acquire) != morto;
        VIDA.store(vida, Ordering::Release);
        MAX.store(max, Ordering::Release);
        MORTO.store(morto, Ordering::Release);
        LIDA.store(true, Ordering::Release);
        if mudou {
            if let Ok(mut l) = LOG.try_lock() {
                l.push(format!("vida: jogo {vida}/{max} (escala 200: {}), morto {}", em_escala(vida, max), morto as u8));
            }
        }
    }
}

#[cfg(windows)]
pub fn ler() -> Option<(i32, bool)> {
    vivo::ler()
}
#[cfg(not(windows))]
pub fn ler() -> Option<(i32, bool)> {
    None
}
#[cfg(windows)]
pub fn danificar(n: i32) -> bool {
    vivo::danificar(n)
}
#[cfg(not(windows))]
pub fn danificar(_: i32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escala_e_dano() {
        assert_eq!(em_escala(130, 130), 200);
        assert_eq!(em_escala(65, 130), 100);
        assert_eq!(aplicar(130, 130, 5), 127); // 5 de 200 = 3,25 de 130
        assert_eq!(aplicar(1, 130, 5), 0);
        assert_eq!(aplicar(120, 130, -50), 130);
        assert_eq!(aplicar(130, 130, 0), 130);
    }
}
