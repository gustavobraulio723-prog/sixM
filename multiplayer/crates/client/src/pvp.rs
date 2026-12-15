//! PvP between players: read the local health/armour/weapon, see when the local player hits a
//! puppet (the ped that stands for a remote player), and apply the server's damage to the local ped.
//! The server (`online/server/combat.cpp`) decides every hit; this file only reports and applies.
//!
//! EVERYTHING here is OFF by default (`combate_* = 0` in `sixm.ini`) and NOTHING has run in the game.
//! Keys (re-read on `N reload`):
//! - `combate_ler = 1`     read health, max health, armour, weapon of the local ped every 100 ms; log changes.
//! - `combate_morto_em = N` raw health at which the game shows the ped dead (measure it, see the recipe in
//!                          `docs/combate-pvp.md`). Without it health is NOT sent to the server and NOT applied.
//! - `combate_pvp = 1`     puppets: SET_ENTITY_CAN_BE_DAMAGED(ped, 1) once; a drop of the puppet's health is a hit
//!                          (sent to the server as `Msg::Shot`). `= 2` also puts the puppet's health back to
//!                          its maximum after each hit (the server decides who dies, not the local game).
//! - `combate_mira = 1`    also a hit when IS_PED_SHOOTING(local) while GET_ENTITY_PLAYER_IS_FREE_AIMING_AT
//!                          returns a puppet (works even if the game refuses to damage the puppet).
//! - `combate_alvo = N`    _SET_ENTITY_TARGETTABLE(puppet, 1, N) once per puppet (3rd cell: meaning UNKNOWN).
//! - `combate_relacao = N` SET_RELATIONSHIP_BETWEEN_GROUPS(N, group of puppet, group of player) both ways, once.
//!                          The groups are read with GET_PED_RELATIONSHIP_GROUP_HASH and logged. N: UNKNOWN.
//! - `combate_aplicar = 1` server damage/death -> SET_ENTITY_HEALTH(local ped) (needs `combate_morto_em`).
//!
//! Every native below: hash + RVA from the VISE catalogue; argument and result cells READ FROM THE HANDLER
//! in the user's executable (SHA-256 e95020b2...8993) on 2026-12-15 with capstone; call tree searched 4
//! levels deep for 0x00A54D90 (calling-script handler, crash), 0x04F61E80/0x04F61F00 (current thread):
//! none reached by the natives listed here. Before the first call the live handler must contain
//! `48 B9 <hash>` (same check as `cru`), otherwise the module stops.

use std::collections::HashMap;

pub type Entity = (u64, u64);

#[derive(Debug)]
pub struct Nat {
    pub nome: &'static str,
    pub hash: u64,
    pub rva: u32,
    /// Cells as read from the handler.
    pub celulas: &'static str,
}

pub const PLAYER_PED_ID: usize = 0;
pub const GET_ENTITY_HEALTH: usize = 1;
pub const GET_ENTITY_MAX_HEALTH: usize = 2;
pub const GET_PED_TOTAL_ARMOUR: usize = 3;
pub const GET_SELECTED_PED_WEAPON: usize = 4;
pub const IS_PED_SHOOTING: usize = 5;
pub const FREE_AIMING_AT: usize = 6;
pub const SET_ENTITY_CAN_BE_DAMAGED: usize = 7;
pub const SET_ENTITY_HEALTH: usize = 8;
pub const CLEAR_ENTITY_LAST_DAMAGE_ENTITY: usize = 9;
pub const HAS_BEEN_DAMAGED_BY_ENTITY: usize = 10;
pub const SET_ENTITY_TARGETTABLE: usize = 11;
pub const GET_PED_RELATIONSHIP_GROUP_HASH: usize = 12;
pub const SET_RELATIONSHIP_BETWEEN_GROUPS: usize = 13;
pub const GET_ENTITY_COORDS: usize = 14;

pub const NATIVAS: &[Nat] = &[
    Nat { nome: "PLAYER::PLAYER_PED_ID", hash: 0x6471F11FF69D8A77, rva: 0x04504480, celulas: "() -> Ped (2 células); chamada no jogo" },
    Nat { nome: "ENTITY::GET_ENTITY_HEALTH", hash: 0x158C3F087DC97878, rva: 0x03C09F50, celulas: "(Entity c0 c1) -> int (cdqe)" },
    Nat { nome: "ENTITY::GET_ENTITY_MAX_HEALTH", hash: 0x92E8F3C3EA28A89F, rva: 0x03C0A3E0, celulas: "(Entity c0 c1) -> int (cdqe)" },
    Nat { nome: "PED::_GET_PED_TOTAL_ARMOUR", hash: 0x6FC6758E4241EB7C, rva: 0x04BCDA20, celulas: "(Ped c0 c1) -> f32 (vmovss na célula zerada)" },
    Nat { nome: "WEAPON::GET_SELECTED_PED_WEAPON", hash: 0xA8FED2547BDA3A0F, rva: 0x04A85C40, celulas: "(Ped c0 c1) -> int 32 bits (cdqe)" },
    Nat { nome: "PED::IS_PED_SHOOTING", hash: 0x32F80E5ECB9E97D7, rva: 0x04BD1930, celulas: "(Ped c0 c1) -> BOOL (movzx al)" },
    Nat { nome: "PLAYER::GET_ENTITY_PLAYER_IS_FREE_AIMING_AT", hash: 0xF47CF152597E83EE, rva: 0x044FF1E0, celulas: "(u8 jogador c0: 0 = global do jogador local RVA 0x0AB56E38, outro valor = nada; ponteiro c1 recebe Entity 16 bytes) -> BOOL; só ped/veículo/objeto" },
    Nat { nome: "ENTITY::SET_ENTITY_CAN_BE_DAMAGED", hash: 0x46F179E0F2F92ADD, rva: 0x03C13310, celulas: "(Entity c0 c1, BOOL c2)" },
    Nat { nome: "ENTITY::SET_ENTITY_HEALTH", hash: 0x742054EA53D89812, rva: 0x03C13BE0, celulas: "(Entity c0 c1, int c2, Entity c3 c4 (quem matou), BOOL c5, BOOL c6); significado dos BOOL não medido, mandamos 0" },
    Nat { nome: "ENTITY::CLEAR_ENTITY_LAST_DAMAGE_ENTITY", hash: 0xB23102F044E65382, rva: 0x03C063A0, celulas: "(Entity c0 c1)" },
    Nat { nome: "ENTITY::HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY", hash: 0xEEBC537984918413, rva: 0x03C0D1A0, celulas: "(Entity c0 c1, Entity c2 c3, BOOL c4, BOOL c5) -> BOOL; BOOLs não medidos, mandamos 1, 1; só vai para o log" },
    Nat { nome: "ENTITY::_SET_ENTITY_TARGETTABLE", hash: 0x618BFCE29642D86F, rva: 0x03C14EB0, celulas: "(Entity c0 c1, BOOL c2, int c3); c3 não medido" },
    Nat { nome: "PED::GET_PED_RELATIONSHIP_GROUP_HASH", hash: 0x9D26A0FB82422FB7, rva: 0x04BCD6A0, celulas: "(Ped c0 c1) -> Hash 32 bits (cdqe)" },
    Nat { nome: "PED::SET_RELATIONSHIP_BETWEEN_GROUPS", hash: 0xC8A5C85240DA1476, rva: 0x04BDB410, celulas: "(int c0, Hash c1, Hash c2) (3 dwords)" },
    Nat { nome: "ENTITY::GET_ENTITY_COORDS", hash: 0, rva: 0, celulas: "game::native::GET_ENTITY_COORDS (chamada no jogo); hash não conferido aqui" },
];

/// Measured in the file, NOT used by code (gated): giving/removing weapons from the server.
/// `_GIVE_WEAPON_TO_PED_WITH_OPTIONS` (0xF6B90B9A3B4F8493, RVA 0x04A87F20): (Ped c0 c1, 48-byte struct c2..c7,
/// qword c8, int c9) -> qword. The struct layout is UNKNOWN (there is no plain GIVE_WEAPON_TO_PED in this
/// game's catalogue). `_REMOVE_PED_WEAPONS_OF_TYPE` (0xEA2BB98924C11E6C, RVA 0x04A8C060): (Ped c0 c1, int c2);
/// meaning of c2 UNKNOWN. Recipe in `docs/combate-pvp.md`.
pub const ARMAS_DESLIGADAS: &[(&str, u64, u32)] = &[
    ("WEAPON::_GIVE_WEAPON_TO_PED_WITH_OPTIONS", 0xF6B90B9A3B4F8493, 0x04A87F20),
    ("WEAPON::_REMOVE_PED_WEAPONS_OF_TYPE", 0xEA2BB98924C11E6C, 0x04A8C060),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub ler: bool,
    pub morto_em: Option<i32>,
    pub pvp: u8,
    pub mira: bool,
    pub alvo: Option<i32>,
    pub relacao: Option<i32>,
    pub aplicar: bool,
}

impl Config {
    /// One `sixm.ini` key. Returns false when the key is not ours.
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let int = || v.trim().parse::<i32>().ok();
        match k {
            "combate_ler" => self.ler = v == "1",
            "combate_morto_em" => self.morto_em = int(),
            "combate_pvp" => self.pvp = int().unwrap_or(0).clamp(0, 2) as u8,
            "combate_mira" => self.mira = v == "1",
            "combate_alvo" => self.alvo = int(),
            "combate_relacao" => self.relacao = int(),
            "combate_aplicar" => self.aplicar = v == "1",
            _ => return false,
        }
        true
    }

    pub fn ligado(&self) -> bool {
        self.ler || self.pvp > 0 || self.mira || self.aplicar
    }

    /// Natives this configuration may call (indices into `NATIVAS`).
    pub fn usadas(&self) -> Vec<usize> {
        let mut v = vec![PLAYER_PED_ID];
        if self.ler || self.aplicar {
            v.extend([GET_ENTITY_HEALTH, GET_ENTITY_MAX_HEALTH, GET_PED_TOTAL_ARMOUR, GET_SELECTED_PED_WEAPON]);
        }
        if self.pvp > 0 {
            v.extend([GET_ENTITY_HEALTH, SET_ENTITY_CAN_BE_DAMAGED, CLEAR_ENTITY_LAST_DAMAGE_ENTITY, HAS_BEEN_DAMAGED_BY_ENTITY, GET_ENTITY_COORDS]);
        }
        if self.pvp > 1 || self.aplicar {
            v.extend([GET_ENTITY_MAX_HEALTH, SET_ENTITY_HEALTH]);
        }
        if self.mira {
            v.extend([IS_PED_SHOOTING, FREE_AIMING_AT, GET_ENTITY_COORDS]);
        }
        if self.alvo.is_some() {
            v.push(SET_ENTITY_TARGETTABLE);
        }
        if self.relacao.is_some() {
            v.extend([GET_PED_RELATIONSHIP_GROUP_HASH, SET_RELATIONSHIP_BETWEEN_GROUPS]);
        }
        v.sort();
        v.dedup();
        v
    }
}

/// What the game showed for the local ped on the last read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leitura {
    pub vida: i32,
    pub vida_max: i32,
    pub colete: f32,
    pub arma: u32,
}

/// A hit on a puppet, for the worker to send as `Msg::Shot`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acerto {
    pub alvo: u16,
    pub arma: Option<u32>,
    pub origem: [f32; 3],
    pub destino: [f32; 3],
    /// "vida" (the puppet lost health) or "mira" (shooting while aiming at it).
    pub como: &'static str,
}

impl Acerto {
    pub fn shot(&self) -> crate::combat::Shot {
        let d = [self.destino[0] - self.origem[0], self.destino[1] - self.origem[1], self.destino[2] - self.origem[2]];
        crate::combat::Shot {
            weapon: self.arma.unwrap_or(crate::combat::WEAPON_UNKNOWN),
            origin: self.origem,
            dir: d,
            target: self.alvo,
            zone: 0, // bone ids of this game UNKNOWN: always "body"
        }
    }
}

/// Server health (0..=`server_max`) to the game's raw scale. None without `morto_em` or with a nonsense range.
pub fn para_bruto(vida: i32, server_max: i32, morto_em: i32, bruto_max: i32) -> Option<i32> {
    if server_max <= 0 || bruto_max <= morto_em {
        return None;
    }
    if vida <= 0 {
        return Some(morto_em);
    }
    let parte = (vida.min(server_max) as f64) / server_max as f64;
    Some(morto_em + ((bruto_max - morto_em) as f64 * parte).ceil() as i32)
}

/// The game, as seen by `Plano` (tests use a fake).
pub trait Jogo {
    fn chamar(&mut self, n: usize, celulas: &[u64]) -> [u64; 4];
    /// GET_ENTITY_PLAYER_IS_FREE_AIMING_AT(0, &saída): the entity, if any.
    fn mirando(&mut self) -> Option<Entity>;
}

struct Boneco {
    ent: Entity,
    vida: Option<i32>,
    preparado: bool,
}

#[derive(Default)]
pub struct Plano {
    pub cfg: Config,
    bonecos: HashMap<u16, Boneco>,
    pub ultima: Option<Leitura>,
    atirando: bool,
    relacao_feita: bool,
    /// Raw health the worker wants on the local ped (from the server). Applied once.
    pub aplicar_bruto: Option<i32>,
    pub acertos: Vec<Acerto>,
    pub log: Vec<String>,
}

fn int(r: [u64; 4]) -> i32 {
    r[0] as u32 as i32
}

fn xyz(r: [u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        Plano { cfg, ..Plano::default() }
    }

    /// One step on a script thread. `bonecos` = (player id, puppet ped) from `puppet.rs`.
    pub fn tick(&mut self, jogo: &mut dyn Jogo, bonecos: &[(u16, Entity)]) {
        let me = jogo.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let eu = [me[0], me[1]];
        let precisa_ler = self.cfg.ler || self.cfg.aplicar;
        if precisa_ler {
            let l = Leitura {
                vida: int(jogo.chamar(GET_ENTITY_HEALTH, &eu)),
                vida_max: int(jogo.chamar(GET_ENTITY_MAX_HEALTH, &eu)),
                colete: f32::from_bits(jogo.chamar(GET_PED_TOTAL_ARMOUR, &eu)[0] as u32),
                arma: jogo.chamar(GET_SELECTED_PED_WEAPON, &eu)[0] as u32,
            };
            if self.ultima != Some(l) {
                self.log.push(format!(
                    "combate: local vida {} / max {}, colete {:.1}, arma {:#010x}",
                    l.vida, l.vida_max, l.colete, l.arma
                ));
            }
            self.ultima = Some(l);
        }
        if let Some(bruto) = self.aplicar_bruto.take() {
            if self.cfg.aplicar {
                jogo.chamar(SET_ENTITY_HEALTH, &[eu[0], eu[1], bruto as u32 as u64, 0, 0, 0, 0]);
                let lido = int(jogo.chamar(GET_ENTITY_HEALTH, &eu));
                self.log.push(format!("combate: servidor -> vida local {bruto}; lida depois {lido}"));
            }
        }
        let arma = self.ultima.filter(|_| self.cfg.ler).map(|l| l.arma);
        let pos = |jogo: &mut dyn Jogo, e: Entity| xyz(jogo.chamar(GET_ENTITY_COORDS, &[e.0, e.1, 1]));

        // puppets that left
        self.bonecos.retain(|id, b| bonecos.iter().any(|(i, e)| i == id && *e == b.ent));
        if self.cfg.pvp > 0 || self.cfg.alvo.is_some() || self.cfg.relacao.is_some() {
            for &(id, e) in bonecos {
                let b = self.bonecos.entry(id).or_insert(Boneco { ent: e, vida: None, preparado: false });
                if !b.preparado {
                    b.preparado = true;
                    if self.cfg.pvp > 0 {
                        jogo.chamar(SET_ENTITY_CAN_BE_DAMAGED, &[e.0, e.1, 1]);
                    }
                    if let Some(v) = self.cfg.alvo {
                        jogo.chamar(SET_ENTITY_TARGETTABLE, &[e.0, e.1, 1, v as u32 as u64]);
                    }
                    if let (Some(r), false) = (self.cfg.relacao, self.relacao_feita) {
                        self.relacao_feita = true;
                        let gb = jogo.chamar(GET_PED_RELATIONSHIP_GROUP_HASH, &[e.0, e.1])[0] as u32;
                        let gm = jogo.chamar(GET_PED_RELATIONSHIP_GROUP_HASH, &eu)[0] as u32;
                        jogo.chamar(SET_RELATIONSHIP_BETWEEN_GROUPS, &[r as u32 as u64, gb as u64, gm as u64]);
                        jogo.chamar(SET_RELATIONSHIP_BETWEEN_GROUPS, &[r as u32 as u64, gm as u64, gb as u64]);
                        self.log.push(format!("combate: grupos boneco {gb:#010x} jogador {gm:#010x}; relacao {r} nos dois sentidos"));
                    }
                    self.log.push(format!("combate: boneco do jogador {id} preparado ({:#x}:{:#x})", e.0, e.1));
                }
            }
        }
        if self.cfg.pvp > 0 {
            for &(id, e) in bonecos {
                let vida = int(jogo.chamar(GET_ENTITY_HEALTH, &[e.0, e.1]));
                let Some(b) = self.bonecos.get_mut(&id) else { continue };
                let antes = b.vida.replace(vida);
                if let Some(antes) = antes.filter(|a| vida < *a) {
                    let por_mim = jogo.chamar(HAS_BEEN_DAMAGED_BY_ENTITY, &[e.0, e.1, eu[0], eu[1], 1, 1])[0] & 1 != 0;
                    let origem = pos(jogo, (eu[0], eu[1]));
                    let destino = pos(jogo, e);
                    self.acertos.push(Acerto { alvo: id, arma, origem, destino, como: "vida" });
                    self.log.push(format!("combate: boneco {id} perdeu vida {antes} -> {vida} (dano por nos segundo o jogo: {por_mim})"));
                    jogo.chamar(CLEAR_ENTITY_LAST_DAMAGE_ENTITY, &[e.0, e.1]);
                    if self.cfg.pvp > 1 {
                        let max = int(jogo.chamar(GET_ENTITY_MAX_HEALTH, &[e.0, e.1]));
                        if max > 0 {
                            jogo.chamar(SET_ENTITY_HEALTH, &[e.0, e.1, max as u32 as u64, 0, 0, 0, 0]);
                            b.vida = Some(int(jogo.chamar(GET_ENTITY_HEALTH, &[e.0, e.1])));
                        }
                    }
                }
            }
        }
        if self.cfg.mira {
            let atira = jogo.chamar(IS_PED_SHOOTING, &eu)[0] & 1 != 0;
            if atira && !self.atirando {
                if let Some(alvo) = jogo.mirando() {
                    if let Some(&(id, e)) = bonecos.iter().find(|(_, e)| *e == alvo) {
                        // one hit per shot: a health drop seen in the same tick already reported it
                        if !self.acertos.iter().any(|a| a.alvo == id) {
                            let origem = pos(jogo, (eu[0], eu[1]));
                            let destino = pos(jogo, e);
                            self.acertos.push(Acerto { alvo: id, arma, origem, destino, como: "mira" });
                            self.log.push(format!("combate: tiro mirando no boneco {id}"));
                        }
                    }
                }
            }
            self.atirando = atira;
        }
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use crate::mem::Mem;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<(Plano, Instant)>> = Mutex::new(None);
    const A_CADA_MS: u64 = 100;

    fn rva(n: usize) -> u32 {
        if n == GET_ENTITY_COORDS { crate::game::native::GET_ENTITY_COORDS } else { NATIVAS[n].rva }
    }

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn chamar(&mut self, n: usize, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: catalogue handler, hash checked in `iniciar`, cells as read from the handler.
            unsafe { hook::call_native(self.base, rva(n), celulas) }
        }
        fn mirando(&mut self) -> Option<Entity> {
            let mut saida = [0u64; 4];
            let r = unsafe { hook::call_native(self.base, rva(FREE_AIMING_AT), &[0, saida.as_mut_ptr() as u64]) };
            (r[0] & 1 != 0 && (saida[0], saida[1]) != (0, 0)).then_some((saida[0], saida[1]))
        }
    }

    /// Checks the hashes in the live image. Returns (ready, log lines).
    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        if !cfg.ligado() {
            return (false, vec![]);
        }
        let mut linhas = vec![format!("combate: {cfg:?} (experimental, nunca rodou no jogo)")];
        for n in cfg.usadas() {
            let nat = &NATIVAS[n];
            if nat.hash != 0 && !crate::cru::conferir_hash(mem, base, nat.rva, nat.hash) {
                linhas.push(format!("combate: PARADO: o codigo em {:#010x} nao tem o hash de {}", nat.rva, nat.nome));
                return (false, linhas);
            }
        }
        let nomes: Vec<&str> = cfg.usadas().iter().map(|n| NATIVAS[*n].nome).collect();
        linhas.push(format!("combate: vai chamar: {}", nomes.join(", ")));
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some((Plano::novo(cfg.clone()), Instant::now()));
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    /// Worker: log lines, hits to send, and the last local reading.
    pub fn drenar() -> (Vec<String>, Vec<Acerto>, Option<Leitura>) {
        let Ok(mut g) = ESTADO.try_lock() else { return (vec![], vec![], None) };
        match g.as_mut() {
            Some((p, _)) => (std::mem::take(&mut p.log), std::mem::take(&mut p.acertos), p.ultima),
            None => (vec![], vec![], None),
        }
    }

    /// Worker: raw health the server wants on the local ped.
    pub fn aplicar(bruto: i32) {
        if let Ok(mut g) = ESTADO.lock() {
            if let Some((p, _)) = g.as_mut() {
                p.aplicar_bruto = Some(bruto);
            }
        }
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((p, inicio)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64 + A_CADA_MS;
        if agora < ULTIMO.load(Ordering::Relaxed) + A_CADA_MS {
            return;
        }
        ULTIMO.store(agora, Ordering::Relaxed);
        let bonecos = crate::puppet::entidades();
        p.tick(&mut Real { base }, &bonecos);
        p.log.truncate(200);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        chamadas: Vec<(usize, Vec<u64>)>,
        vida: HashMap<u64, i32>,
        atirando: bool,
        mira: Option<Entity>,
    }
    impl Jogo for Falso {
        fn chamar(&mut self, n: usize, c: &[u64]) -> [u64; 4] {
            self.chamadas.push((n, c.to_vec()));
            match n {
                PLAYER_PED_ID => [1, 2, 0, 0],
                GET_ENTITY_HEALTH => [*self.vida.get(&c[0]).unwrap_or(&200) as u64, 0, 0, 0],
                GET_ENTITY_MAX_HEALTH => [200, 0, 0, 0],
                GET_PED_TOTAL_ARMOUR => [25.0f32.to_bits() as u64, 0, 0, 0],
                GET_SELECTED_PED_WEAPON => [0xDEAD_BEEF, 0, 0, 0],
                IS_PED_SHOOTING => [self.atirando as u64, 0, 0, 0],
                SET_ENTITY_HEALTH => {
                    self.vida.insert(c[0], c[2] as i32);
                    [0; 4]
                }
                GET_ENTITY_COORDS => [(1.0f32.to_bits() as u64) | ((2.0f32.to_bits() as u64) << 32), 3.0f32.to_bits() as u64, 0, 0],
                _ => [0; 4],
            }
        }
        fn mirando(&mut self) -> Option<Entity> {
            self.mira
        }
    }

    fn so(f: &Falso, n: usize) -> usize {
        f.chamadas.iter().filter(|c| c.0 == n).count()
    }

    #[test]
    fn padrao_desligado_e_chaves() {
        let mut c = Config::default();
        assert!(!c.ligado());
        assert_eq!(c.usadas(), vec![PLAYER_PED_ID]);
        assert!(c.set("combate_pvp", "2") && c.set("combate_morto_em", "100") && c.set("combate_alvo", "7"));
        assert!(!c.set("cru", "1"));
        assert_eq!((c.pvp, c.morto_em, c.alvo), (2, Some(100), Some(7)));
        c.set("combate_pvp", "9");
        assert_eq!(c.pvp, 2);
        assert!(c.usadas().contains(&SET_ENTITY_TARGETTABLE) && !c.usadas().contains(&SET_RELATIONSHIP_BETWEEN_GROUPS));
    }

    #[test]
    fn tabela_coerente() {
        for (i, n) in NATIVAS.iter().enumerate() {
            assert!(i == GET_ENTITY_COORDS || (n.hash != 0 && n.rva != 0), "{}", n.nome);
        }
        assert_eq!(NATIVAS[GET_ENTITY_HEALTH].rva, crate::game::combat::catalogue::GET_ENTITY_HEALTH.0);
        assert_eq!(NATIVAS[SET_ENTITY_HEALTH].hash, crate::game::combat::catalogue::SET_ENTITY_HEALTH.1);
        let path = "/home/claude/ref/VISE/profiles/natives.1.0.2.1.json";
        if let Ok(txt) = std::fs::read_to_string(path) {
            for n in NATIVAS.iter().filter(|n| n.hash != 0) {
                let h = format!("0x{:016X}", n.hash);
                let r = format!("0x{:08X}", n.rva);
                let pos = txt.find(&h).unwrap_or_else(|| panic!("{} fora do catálogo", n.nome));
                let janela = txt.get(pos.saturating_sub(150)..(pos + 150).min(txt.len())).unwrap_or("");
                assert!(janela.contains(&r) && janela.contains(n.nome), "{}", n.nome);
            }
        }
    }

    #[test]
    fn desligado_so_le_o_jogador() {
        let mut p = Plano::novo(Config::default());
        let mut f = Falso::default();
        p.tick(&mut f, &[(5, (9, 9))]);
        assert_eq!(f.chamadas.len(), 1);
        assert!(p.acertos.is_empty());
    }

    #[test]
    fn leitura_local_loga_so_mudancas() {
        let mut p = Plano::novo(Config { ler: true, ..Config::default() });
        let mut f = Falso::default();
        p.tick(&mut f, &[]);
        p.tick(&mut f, &[]);
        assert_eq!(p.ultima, Some(Leitura { vida: 200, vida_max: 200, colete: 25.0, arma: 0xDEAD_BEEF }));
        assert_eq!(p.log.len(), 1);
    }

    #[test]
    fn queda_de_vida_do_boneco_vira_acerto_e_nivel_2_cura() {
        let mut p = Plano::novo(Config { ler: true, pvp: 2, ..Config::default() });
        let mut f = Falso::default();
        let b = (9u64, 9u64);
        p.tick(&mut f, &[(5, b)]);
        assert_eq!(so(&f, SET_ENTITY_CAN_BE_DAMAGED), 1);
        assert!(p.acertos.is_empty());
        f.vida.insert(9, 150);
        p.tick(&mut f, &[(5, b)]);
        assert_eq!(p.acertos.len(), 1);
        let a = p.acertos[0];
        assert_eq!((a.alvo, a.arma, a.como), (5, Some(0xDEAD_BEEF), "vida"));
        assert_eq!(f.vida[&9], 200, "nível 2 devolve a vida do boneco");
        p.tick(&mut f, &[(5, b)]);
        assert_eq!(p.acertos.len(), 1, "sem nova queda, sem novo acerto");
        assert_eq!(so(&f, SET_ENTITY_CAN_BE_DAMAGED), 1, "preparado uma vez só");
        let s = a.shot();
        assert_eq!((s.target, s.weapon, s.dir), (5, 0xDEAD_BEEF, [0.0, 0.0, 0.0]));
    }

    #[test]
    fn nivel_1_nao_mexe_na_vida_do_boneco() {
        let mut p = Plano::novo(Config { pvp: 1, ..Config::default() });
        let mut f = Falso::default();
        p.tick(&mut f, &[(5, (9, 9))]);
        f.vida.insert(9, 120);
        p.tick(&mut f, &[(5, (9, 9))]);
        assert_eq!(p.acertos[0].arma, None);
        assert_eq!(so(&f, SET_ENTITY_HEALTH), 0);
    }

    #[test]
    fn mira_conta_so_na_borda_do_tiro_e_so_em_boneco() {
        let mut p = Plano::novo(Config { mira: true, ..Config::default() });
        let mut f = Falso { atirando: true, mira: Some((7, 7)), ..Falso::default() };
        p.tick(&mut f, &[(5, (9, 9))]);
        assert!(p.acertos.is_empty(), "mirando num ped que não é boneco");
        f.atirando = false;
        p.tick(&mut f, &[(5, (9, 9))]);
        f.atirando = true;
        f.mira = Some((9, 9));
        p.tick(&mut f, &[(5, (9, 9))]);
        p.tick(&mut f, &[(5, (9, 9))]);
        assert_eq!(p.acertos.len(), 1);
        assert_eq!(p.acertos[0].como, "mira");
    }

    #[test]
    fn aplicar_e_escala() {
        assert_eq!(para_bruto(200, 200, 100, 200), Some(200));
        assert_eq!(para_bruto(100, 200, 100, 200), Some(150));
        assert_eq!(para_bruto(0, 200, 100, 200), Some(100));
        assert_eq!(para_bruto(1, 200, 0, 1000), Some(5));
        assert_eq!(para_bruto(50, 200, 300, 200), None);
        let mut p = Plano::novo(Config { aplicar: true, ..Config::default() });
        let mut f = Falso::default();
        p.aplicar_bruto = Some(130);
        p.tick(&mut f, &[]);
        assert_eq!(f.vida[&1], 130);
        let mut p = Plano::novo(Config::default());
        p.aplicar_bruto = Some(130);
        p.tick(&mut f, &[]);
        assert_eq!(so(&f, SET_ENTITY_HEALTH), 1, "sem combate_aplicar nada é aplicado");
    }

    #[test]
    fn relacao_e_alvo_uma_vez() {
        let mut p = Plano::novo(Config { alvo: Some(0), relacao: Some(5), ..Config::default() });
        let mut f = Falso::default();
        p.tick(&mut f, &[(5, (9, 9)), (6, (8, 8))]);
        p.tick(&mut f, &[(5, (9, 9)), (6, (8, 8))]);
        assert_eq!(so(&f, SET_ENTITY_TARGETTABLE), 2);
        assert_eq!(so(&f, SET_RELATIONSHIP_BETWEEN_GROUPS), 2);
        assert_eq!(so(&f, SET_ENTITY_CAN_BE_DAMAGED), 0);
    }
}
