//! Animações dos scripts por CENÁRIO (v134). No GTA VI não há o TASK_PLAY_ANIM do GTA V: o jogo toca animações de
//! pessoa por cenários (como no RDR2). Caminho usado pelo ViceHook (github.com/0x000NULL/vicehook, MIT,
//! `menu/pages/animations.cpp`, Xbox 1.0.2.1): CLEAR_PED_TASKS e depois TASK_START_SCENARIO_IN_PLACE_HASH no lugar,
//! virado para onde o jogador olha; o próprio jogo diz se pegou por IS_PED_USING_ANY_SCENARIO.
//!
//! Nativas (hash -> RVA) do catálogo VISE (profiles/natives.1.0.2.1.json), as mesmas do NativeDB que o ViceHook
//! carrega (data/natives-1794606036.json, CC BY 4.0). Todas conferidas na imagem viva ao ligar (`iniciar`):
//! - CLEAR_PED_TASKS 0xE9500D321E10C3ED -> 0x044BD630 (ped 2 células, bool, bool)
//! - TASK_START_SCENARIO_IN_PLACE_HASH 0xEDD6EAB0ADB4ABC9 -> 0x044C85F0 (ped, hash, duração, entrada, 0, heading, bool)
//! - IS_PED_USING_ANY_SCENARIO 0x7F07AEBCA854B5CF -> 0x0445FC30 (ped, bool) -> bool
//! - IS_PED_IN_ANY_VEHICLE, GET_ENTITY_HEADING, PLAYER_PED_ID: já medidas (game.rs)
//!
//! Um pedido traz uma lista de cenários: o primeiro que o jogo aceitar fica (ex.: a versão masculina e a feminina).

use crate::camera::{Jogo, Nat};

pub const CLEAR_PED_TASKS: Nat = Nat { nome: "CLEAR_PED_TASKS", hash: 0xE950_0D32_1E10_C3ED, rva: 0x044B_D630 };
pub const TASK_START_SCENARIO_IN_PLACE_HASH: Nat = Nat { nome: "TASK_START_SCENARIO_IN_PLACE_HASH", hash: 0xEDD6_EAB0_ADB4_ABC9, rva: 0x044C_85F0 };
pub const IS_PED_USING_ANY_SCENARIO: Nat = Nat { nome: "IS_PED_USING_ANY_SCENARIO", hash: 0x7F07_AEBC_A854_B5CF, rva: 0x0445_FC30 };
pub const IS_PED_IN_ANY_VEHICLE: Nat = Nat { nome: "IS_PED_IN_ANY_VEHICLE", hash: 0xE2DA_35F4_6685_4298, rva: 0x04BF_5E90 };
pub const GET_ENTITY_HEADING: Nat = Nat { nome: "GET_ENTITY_HEADING", hash: 0x91D0_AAF8_3DCF_226A, rva: 0x03C0_9ED0 };
pub const PLAYER_PED_ID: Nat = crate::camera::PLAYER_PED_ID;

pub const TODAS: [Nat; 6] = [CLEAR_PED_TASKS, TASK_START_SCENARIO_IN_PLACE_HASH, IS_PED_USING_ANY_SCENARIO, IS_PED_IN_ANY_VEHICLE, GET_ENTITY_HEADING, PLAYER_PED_ID];

/// Quanto espera o jogo começar o cenário antes de conferir (e tentar o próximo da lista).
pub const CONFERE_MS: u64 = 1_500;
/// Cenários por pedido (o resto é ignorado).
pub const MAX_ALTERNATIVAS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Tocar(Vec<u32>),
    Parar,
}

#[derive(Clone, Debug, PartialEq)]
enum Estado {
    Livre,
    Comecar { lista: Vec<u32>, i: usize },
    Conferir { lista: Vec<u32>, i: usize, desde: u64 },
}

pub struct Plano {
    estado: Estado,
    fila: Vec<Pedido>,
    /// O jogo confirmou o último cenário pedido (e ninguém mandou parar ainda).
    pub tocando: bool,
}

impl Default for Plano {
    fn default() -> Self {
        Plano { estado: Estado::Livre, fila: Vec::new(), tocando: false }
    }
}

fn ped(j: &mut dyn Jogo) -> Option<(u64, u64)> {
    let r = j.chamar(PLAYER_PED_ID, &[]);
    ((r[0], r[1]) != (0, 0)).then_some((r[0], r[1]))
}

impl Plano {
    pub fn pedir(&mut self, p: Pedido) {
        self.fila.push(p);
    }

    pub fn ocupado(&self) -> bool {
        self.estado != Estado::Livre || !self.fila.is_empty()
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        while !self.fila.is_empty() {
            match self.fila.remove(0) {
                Pedido::Parar => {
                    self.estado = Estado::Livre;
                    if let Some(p) = ped(j) {
                        j.chamar(CLEAR_PED_TASKS, &[p.0, p.1, 1, 0]);
                        log.push("cena: parada (CLEAR_PED_TASKS)".into());
                    }
                    self.tocando = false;
                }
                Pedido::Tocar(mut l) => {
                    l.truncate(MAX_ALTERNATIVAS);
                    if l.is_empty() {
                        log.push("cena: pedido sem cenario; nada feito".into());
                    } else {
                        self.estado = Estado::Comecar { lista: l, i: 0 };
                    }
                }
            }
        }
        let estado = std::mem::replace(&mut self.estado, Estado::Livre);
        self.estado = match estado {
            Estado::Livre => Estado::Livre,
            Estado::Comecar { lista, i } => {
                let Some(p) = ped(j) else {
                    log.push("cena: sem jogador agora; nada feito".into());
                    return log;
                };
                if j.chamar(IS_PED_IN_ANY_VEHICLE, &[p.0, p.1, 0, 0, 0])[0] & 1 != 0 {
                    log.push("cena: o jogador esta num veiculo; animacao recusada (saia do veiculo)".into());
                    self.tocando = false;
                    return log;
                }
                let heading = f32::from_bits(j.chamar(GET_ENTITY_HEADING, &[p.0, p.1])[0] as u32);
                let heading = if heading.is_finite() { heading } else { 0.0 };
                j.chamar(CLEAR_PED_TASKS, &[p.0, p.1, 1, 0]);
                // (ped, cenário, duração -1 = até parar, com animação de entrada, 0, virado para onde olha, false). O rumo vai
                // como o GET_ENTITY_HEADING devolve (nesta build em radianos, puppet.rs): o ViceHook passa o mesmo valor direto.
                j.chamar(TASK_START_SCENARIO_IN_PLACE_HASH, &[p.0, p.1, lista[i] as u64, u64::MAX, 1, 0, heading.to_bits() as u64, 0]);
                log.push(format!("cena: pedido o cenario {:#010x} ({}/{}), rumo {:.2}", lista[i], i + 1, lista.len(), heading));
                Estado::Conferir { lista, i, desde: agora }
            }
            Estado::Conferir { lista, i, desde } => {
                if agora.saturating_sub(desde) < CONFERE_MS {
                    Estado::Conferir { lista, i, desde }
                } else {
                    let usando = ped(j).is_some_and(|p| j.chamar(IS_PED_USING_ANY_SCENARIO, &[p.0, p.1, 0])[0] & 0xFF != 0);
                    if usando {
                        log.push(format!("cena: conferido: o jogo diz que o cenario {:#010x} esta tocando", lista[i]));
                        self.tocando = true;
                        Estado::Livre
                    } else if i + 1 < lista.len() {
                        log.push(format!("cena: o jogo NAO comecou {:#010x} em {} ms; tento o proximo", lista[i], CONFERE_MS));
                        Estado::Comecar { lista, i: i + 1 }
                    } else {
                        log.push(format!("cena: o jogo NAO comecou nenhum dos {} cenario(s) pedidos", lista.len()));
                        self.tocando = false;
                        Estado::Livre
                    }
                }
            }
        };
        log
    }
}

/// Lua: número, "0x1A2B3C4D" ou "1234" -> hash do cenário.
pub fn hash_de(v: &str) -> Option<u32> {
    let v = v.trim();
    match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => v.parse::<u64>().ok().filter(|n| *n <= u32::MAX as u64).map(|n| n as u32),
    }
}

#[cfg(windows)]
pub use vivo::{pedir, pronto, tocando};
#[cfg(not(windows))]
pub fn pedir(_: Pedido) -> bool {
    false
}
#[cfg(not(windows))]
pub fn pronto() -> bool {
    false
}
#[cfg(not(windows))]
pub fn tocando() -> bool {
    false
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    struct Vivo {
        plano: Plano,
        inicio: Instant,
        log: Vec<String>,
    }
    static PRONTO: AtomicBool = AtomicBool::new(false);
    static OCUPADO: AtomicBool = AtomicBool::new(false);
    static TOCANDO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            0
        }
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handlers conferidos por `iniciar`; células como o NativeDB/VISE dão; thread de script.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("cena: PARADO: o codigo em {:#010x} nao tem o hash de {}; scripts sem animacao", n.rva, n.nome)];
        }
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some(Vivo { plano: Plano::default(), inicio: Instant::now(), log: Vec::new() });
        }
        PRONTO.store(true, Ordering::Release);
        vec!["cena: nativas conferidas (CLEAR_PED_TASKS 0x044bd630, TASK_START_SCENARIO_IN_PLACE_HASH 0x044c85f0, IS_PED_USING_ANY_SCENARIO 0x0445fc30); SixmPlayScenario ligado".into()]
    }

    pub fn pronto() -> bool {
        PRONTO.load(Ordering::Acquire)
    }

    pub fn tocando() -> bool {
        TOCANDO.load(Ordering::Acquire)
    }

    pub fn pedir(p: Pedido) -> bool {
        if !pronto() {
            return false;
        }
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                if p == Pedido::Parar {
                    TOCANDO.store(false, Ordering::Release);
                }
                v.plano.pedir(p);
                OCUPADO.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    /// Do gancho de scripts. Sem pedido sai com um atômico.
    pub fn script_tick(base: u64) {
        if !OCUPADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64;
        let l = v.plano.tick(agora, &mut Real { base });
        if v.log.len() < 256 {
            v.log.extend(l);
        }
        TOCANDO.store(v.plano.tocando, Ordering::Release);
        OCUPADO.store(v.plano.ocupado(), Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        aceita: Vec<u32>,
        no_carro: bool,
        cenario: Option<u32>,
        feitas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            0
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.feitas.push((n.nome, c.to_vec()));
            match n.nome {
                "PLAYER_PED_ID" => [7, 0, 0, 0],
                "IS_PED_IN_ANY_VEHICLE" => [self.no_carro as u64, 0, 0, 0],
                "GET_ENTITY_HEADING" => [(90.0f32).to_bits() as u64, 0, 0, 0],
                "CLEAR_PED_TASKS" => {
                    self.cenario = None;
                    [0; 4]
                }
                "TASK_START_SCENARIO_IN_PLACE_HASH" => {
                    let h = c[2] as u32;
                    if self.aceita.contains(&h) {
                        self.cenario = Some(h);
                    }
                    [0; 4]
                }
                "IS_PED_USING_ANY_SCENARIO" => [self.cenario.is_some() as u64, 0, 0, 0],
                _ => [0; 4],
            }
        }
    }

    fn rodar(p: &mut Plano, j: &mut Falso, ate: u64) -> Vec<String> {
        let mut l = Vec::new();
        let mut t = 0;
        while t <= ate {
            l.extend(p.tick(t, j));
            t += 50;
        }
        l
    }

    #[test]
    fn toca_e_confere() {
        let mut p = Plano::default();
        let mut j = Falso { aceita: vec![0x0381_0001], ..Default::default() };
        p.pedir(Pedido::Tocar(vec![0x0381_0001]));
        let l = rodar(&mut p, &mut j, 2000);
        assert!(p.tocando && l.iter().any(|x| x.contains("conferido")), "{l:?}");
        // limpa antes, cenário com duração -1 e virado para onde olha
        let i = j.feitas.iter().position(|f| f.0 == "TASK_START_SCENARIO_IN_PLACE_HASH").unwrap();
        assert_eq!(j.feitas[i - 1].0, "CLEAR_PED_TASKS");
        assert_eq!(j.feitas[i].1, vec![7, 0, 0x0381_0001, u64::MAX, 1, 0, (90.0f32).to_bits() as u64, 0]);
        p.pedir(Pedido::Parar);
        rodar(&mut p, &mut j, 100);
        assert!(!p.tocando && j.cenario.is_none() && !p.ocupado());
    }

    #[test]
    fn tenta_a_alternativa_e_desiste() {
        let mut p = Plano::default();
        let mut j = Falso { aceita: vec![0x22], ..Default::default() };
        p.pedir(Pedido::Tocar(vec![0x11, 0x22]));
        let l = rodar(&mut p, &mut j, 4000);
        assert!(l.iter().any(|x| x.contains("tento o proximo")) && p.tocando, "{l:?}");
        let mut p = Plano::default();
        let mut j = Falso::default();
        p.pedir(Pedido::Tocar(vec![0x11, 0x22]));
        let l = rodar(&mut p, &mut j, 4000);
        assert!(l.iter().any(|x| x.contains("NAO comecou nenhum")) && !p.tocando && !p.ocupado(), "{l:?}");
    }

    #[test]
    fn no_veiculo_recusa() {
        let mut p = Plano::default();
        let mut j = Falso { aceita: vec![1], no_carro: true, ..Default::default() };
        p.pedir(Pedido::Tocar(vec![1]));
        let l = rodar(&mut p, &mut j, 2000);
        assert!(l.iter().any(|x| x.contains("veiculo")) && !j.feitas.iter().any(|f| f.0 == "TASK_START_SCENARIO_IN_PLACE_HASH"));
    }

    #[test]
    fn hashes_do_lua() {
        assert_eq!(hash_de("0x1E0970E9"), Some(0x1E09_70E9));
        assert_eq!(hash_de("505966825"), Some(505_966_825));
        assert_eq!(hash_de("sentar"), None);
        assert_eq!(hash_de("0x1FFFFFFFF"), None);
    }

    #[test]
    fn nativas_batem_com_o_catalogo() {
        for n in TODAS {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_ne!(n.rva, 0x022D_3120, "PLAYER_ID derruba o jogo");
        }
        assert_eq!(IS_PED_IN_ANY_VEHICLE.rva, crate::game::native::IS_PED_IN_ANY_VEHICLE);
        assert_eq!(GET_ENTITY_HEADING.rva, crate::game::native::GET_ENTITY_HEADING);
    }
}
