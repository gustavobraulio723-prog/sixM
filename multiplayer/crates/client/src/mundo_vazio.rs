//! v140 `mundo_vazio = 0|1` (padrão 1; só age com `cru_transito >= 1`, ou o nível que o servidor mandar ao vivo):
//! esvaziar o mundo de verdade, com as alavancas que alguém MEDIU. NADA disto rodou no NOSSO jogo ainda.
//!
//! Fontes (fatos, não código): ReVIved-MP (GPL-3.0) `docs/findings/a92-grey-areas.md:98-110, 226-243`; VI:MP (GPL-3.0)
//! `client/population.h:1-28, 110-200`. Hashes/RVAs: catálogo VISE `profiles/natives.1.0.2.1.json` + NativeDB do ViceHook
//! `tools/data/vicehook-nativedb-1794606036.json`; bytes medidos no exe e95020b2...8993 (capstone, 2026-12-17).
//!
//! - DISABLE_AMBIENT_ROAD_POPULATION 0x577DA37A39233D5C -> 0x044FE260 (VISE :23756; NativeDB 2 células bool, bool).
//!   ReVIved a2-ambient-road-03 (no jogo): `(true, true)` leva o pool de carros de 459 a ~165; ENABLE_ desfaz.
//!   [file] o handler lê `cel0 != 0` e `cel1 != 0` e chama 0x0451A520, que pega o ID DO SCRIPT ATUAL (0x04F61E80: devolve 0,
//!   sem crash, quando não há thread de script) e registra (id, cel0, cel1) numa tabela pequena (0x031088C0; id repetido
//!   ou tabela cheia = nada). Por isso o pedido fica PRESO AO SCRIPT que chama: chamamos só no tick do story000 (nunca
//!   termina). É por isso que `cru.rs` marca esta nativa como `Risco::ThreadAtual` e não a usa.
//! - ENABLE_AMBIENT_ROAD_POPULATION 0x1ADD715E436F420B -> 0x044FE670 (VISE :23761; 0 células): para devolver quando o
//!   servidor liga o trânsito de novo.
//! - SET_ALL_VEHICLE_GENERATORS_ACTIVE_IN_AREA 0x62AF3F33444ECB04 -> 0x04A8DE20 (VISE :30251; NativeDB 6 células: vector3,
//!   vector3, bool, bool). [file] lê 16 bytes em cel0 (mín), 16 em cel2 (máx), `cel4 != 0` (ligado); chama 0x04AA45B0, que
//!   chama 0x00A54D90 (HANDLER do script atual) e lê `[rax+0x18]` SEM testar nulo: com handler nulo = crash. Por isso só
//!   no tick do story000 E com `handler_atual() != 0` no mesmo tick (a trava do blip.rs/camera.rs). VI:MP: caixa
//!   (-30000,-30000,-2000)..(30000,30000,5000), desligado, repetido a cada limpeza (60 s). Efeito no jogo: VI:MP não diz.
//! - NÃO usada: `_INSERT_POP_MULTIPLIER_SPHERE` 0x2E89A454BD6A8373 -> 0x03E828D0. [file] nesta build o handler é um
//!   STUB: grava -1 no resultado e não faz mais nada. Bate com o log do VI:MP (`population.h`, 2026-12-15: "id -1 every
//!   minute, and people still everywhere"). Chamar não adianta.
//! - Os multiplicadores de densidade "_THIS_FRAME" do `cru.rs` CONTINUAM: o ReVIved mediu que o jogo os volta a 1.0 antes
//!   do tick DELE (um gancho fora do interpretador de scripts); os nossos rodam DENTRO do tick de script, o lugar onde os
//!   scripts do próprio jogo os chamam. Não medido para nós; custo baixo (7 chamadas de nativa por tick).

use crate::camera::{Jogo, Nat};

pub const DISABLE_AMBIENT_ROAD_POPULATION: Nat = Nat { nome: "DISABLE_AMBIENT_ROAD_POPULATION", hash: 0x577D_A37A_3923_3D5C, rva: 0x044F_E260 };
pub const ENABLE_AMBIENT_ROAD_POPULATION: Nat = Nat { nome: "ENABLE_AMBIENT_ROAD_POPULATION", hash: 0x1ADD_715E_436F_420B, rva: 0x044F_E670 };
pub const GERADORES: Nat = Nat { nome: "SET_ALL_VEHICLE_GENERATORS_ACTIVE_IN_AREA", hash: 0x62AF_3F33_444E_CB04, rva: 0x04A8_DE20 };
pub const TODAS: [Nat; 3] = [DISABLE_AMBIENT_ROAD_POPULATION, ENABLE_AMBIENT_ROAD_POPULATION, GERADORES];
/// Só documentado (stub nesta build); nunca chamado.
pub const ESFERA_STUB: Nat = Nat { nome: "_INSERT_POP_MULTIPLIER_SPHERE", hash: 0x2E89_A454_BD6A_8373, rva: 0x03E8_28D0 };

/// VI:MP `population.h`: caixa do mapa inteiro.
pub const MIN: [f32; 3] = [-30000.0, -30000.0, -2000.0];
pub const MAX: [f32; 3] = [30000.0, 30000.0, 5000.0];
/// VI:MP: os geradores de novo a cada limpeza (60 s).
pub const GERADORES_CADA_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub ligado: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: true }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match (k, v.trim()) {
            ("mundo_vazio", "0") => self.ligado = false,
            ("mundo_vazio", "1") => self.ligado = true,
            _ => return false,
        }
        true
    }
}

fn v3(p: [f32; 3]) -> [u64; 2] {
    [p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32, p[2].to_bits() as u64]
}

#[derive(Default)]
pub struct Plano {
    estradas_off: bool,
    geradores_off: bool,
    prox_geradores: u64,
    pub vezes_geradores: u32,
}

impl Plano {
    /// `story000`: o tick é do story000. `nivel`: nível de trânsito agora (0 = deixa o jogo; >= 1 = vazio).
    pub fn tick(&mut self, agora: u64, story000: bool, nivel: u8, j: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        if !story000 {
            return log;
        }
        let vazio = nivel >= 1;
        if vazio && !self.estradas_off {
            self.estradas_off = true;
            j.chamar(DISABLE_AMBIENT_ROAD_POPULATION, &[1, 1]);
            log.push("mundo_vazio: DISABLE_AMBIENT_ROAD_POPULATION(1, 1) no tick do story000 (ReVIved: carros 459 -> ~165)".into());
        } else if !vazio && self.estradas_off {
            self.estradas_off = false;
            j.chamar(ENABLE_AMBIENT_ROAD_POPULATION, &[]);
            log.push("mundo_vazio: transito do jogo de volta (ENABLE_AMBIENT_ROAD_POPULATION)".into());
        }
        // Desligar: a cada 60 s. Devolver (o servidor ligou o trânsito): na hora.
        let devolver = !vazio && self.geradores_off;
        if (vazio && agora >= self.prox_geradores) || devolver {
            // Crash com handler nulo (ver topo): só com o handler do script atual neste tick.
            if j.handler_atual() == 0 {
                return log;
            }
            self.prox_geradores = agora + GERADORES_CADA_MS;
            let (a, b) = (v3(MIN), v3(MAX));
            j.chamar(GERADORES, &[a[0], a[1], b[0], b[1], (!vazio) as u64, 0]);
            if vazio {
                self.vezes_geradores += 1;
                if !self.geradores_off {
                    log.push("mundo_vazio: geradores de carros estacionados DESLIGADOS no mapa todo (de novo a cada 60 s)".into());
                }
                self.geradores_off = true;
            } else {
                self.geradores_off = false;
                log.push("mundo_vazio: geradores de carros estacionados LIGADOS de novo".into());
            }
        }
        log
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use crate::mem::Mem;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    struct Vivo {
        plano: Plano,
        inicio: Instant,
        log: Vec<String>,
    }
    static PRONTO: AtomicBool = AtomicBool::new(false);
    /// Nível de `cru_transito` do sixm.ini (o servidor ao vivo ganha: `cru::TRANSITO_SERVIDOR`).
    static NIVEL: AtomicU8 = AtomicU8::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            // SAFETY: bytes de 0x00A54D90 conferidos em `iniciar` (blip::conferir_handler_atual); sem argumentos.
            let h: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((self.base + crate::blip::HANDLER_ATUAL as u64) as usize) };
            unsafe { h() }
        }
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handlers conferidos em `iniciar`; células como o handler lê; GERADORES só com handler != 0 (Plano).
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
    }

    pub fn iniciar(cfg: &Config, cru: &crate::cru::Config, mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if !cfg.ligado || !cru.cru {
            return vec![format!("mundo_vazio: desligado (mundo_vazio={} cru={})", cfg.ligado as u8, cru.cru as u8)];
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("mundo_vazio: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        if !crate::blip::conferir_handler_atual(mem, base) {
            return vec!["mundo_vazio: PARADO: 0x00A54D90 (handler do script atual) nao bate com o arquivo".into()];
        }
        NIVEL.store(cru.nivel(crate::cru::Recurso::Transito), Ordering::Release);
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some(Vivo { plano: Plano::default(), inicio: Instant::now(), log: Vec::new() });
        }
        PRONTO.store(true, Ordering::Release);
        vec![format!(
            "mundo_vazio: ligado (transito nivel {}); no tick do story000: DISABLE_AMBIENT_ROAD_POPULATION + geradores off; {} e stub nesta build (nao usada)",
            NIVEL.load(Ordering::Relaxed),
            ESFERA_STUB.nome
        )]
    }

    pub fn parar() {
        PRONTO.store(false, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64, a: u64) {
        if !PRONTO.load(Ordering::Acquire) || a == 0 {
            return;
        }
        let m = crate::win::SelfMem;
        // [arg+8] = o objeto do thread (cru: "<- ESTE (nosso tick)" casa com ele); nome em +0x2B8.
        let story = m
            .u64(a + crate::game::scripts::ARG_THREAD)
            .filter(|p| *p > 0x10000 && *p % 8 == 0)
            .and_then(|p| m.u32(p + crate::game::scripts::T_NAME))
            == Some(0x5B5E_EFFE);
        if !story {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let s = crate::cru::TRANSITO_SERVIDOR.load(Ordering::Relaxed);
        let nivel = if s != u8::MAX { s } else { NIVEL.load(Ordering::Relaxed) };
        let agora = v.inicio.elapsed().as_millis() as u64;
        let l = v.plano.tick(agora, true, nivel, &mut Real { base });
        if v.log.len() < 64 {
            v.log.extend(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        handler: u64,
        feitas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            self.handler
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.feitas.push((n.nome, c.to_vec()));
            [0; 4]
        }
    }

    #[test]
    fn chave() {
        let mut c = Config::default();
        assert!(c.ligado);
        assert!(c.set("mundo_vazio", "0") && !c.ligado);
        assert!(!c.set("mundo_vazio", "2") && !c.ligado);
    }

    #[test]
    fn so_no_story000() {
        let mut p = Plano::default();
        let mut j = Falso { handler: 1, ..Default::default() };
        assert!(p.tick(0, false, 1, &mut j).is_empty() && j.feitas.is_empty());
    }

    #[test]
    fn estradas_uma_vez_e_geradores_com_handler() {
        let mut p = Plano::default();
        let mut j = Falso::default();
        p.tick(0, true, 1, &mut j);
        assert_eq!(j.feitas, vec![("DISABLE_AMBIENT_ROAD_POPULATION", vec![1, 1])], "handler nulo: geradores nunca");
        j.handler = 0x1234;
        p.tick(10, true, 1, &mut j);
        assert_eq!(j.feitas.len(), 2);
        let (a, b) = (v3(MIN), v3(MAX));
        assert_eq!(j.feitas[1], ("SET_ALL_VEHICLE_GENERATORS_ACTIVE_IN_AREA", vec![a[0], a[1], b[0], b[1], 0, 0]));
        p.tick(1000, true, 1, &mut j);
        assert_eq!(j.feitas.len(), 2, "estradas uma vez; geradores so a cada 60 s");
        p.tick(10 + GERADORES_CADA_MS, true, 1, &mut j);
        assert_eq!(j.feitas.len(), 3);
        // servidor liga o transito: devolve os dois
        p.tick(10 + GERADORES_CADA_MS + 1, true, 0, &mut j);
        let n: Vec<&str> = j.feitas[3..].iter().map(|f| f.0).collect();
        assert_eq!(n, vec!["ENABLE_AMBIENT_ROAD_POPULATION", "SET_ALL_VEHICLE_GENERATORS_ACTIVE_IN_AREA"]);
        assert_eq!(j.feitas.last().unwrap().1[4], 1);
    }

    #[test]
    fn nivel_zero_nao_mexe() {
        let mut p = Plano::default();
        let mut j = Falso { handler: 1, ..Default::default() };
        p.tick(0, true, 0, &mut j);
        assert!(j.feitas.is_empty());
    }

    #[test]
    fn nativas_e_stub() {
        for n in TODAS.iter().chain([ESFERA_STUB].iter()) {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_ne!(n.rva, 0x022D_3120);
        }
        let cru = crate::cru::TABELA.iter().find(|n| n.nome == "POPULATION::DISABLE_AMBIENT_ROAD_POPULATION").unwrap();
        assert_eq!((cru.hash, cru.rva), (DISABLE_AMBIENT_ROAD_POPULATION.hash, DISABLE_AMBIENT_ROAD_POPULATION.rva));
        assert!(!TODAS.contains(&ESFERA_STUB), "a esfera e stub nesta build: nunca chamada");
    }
}
