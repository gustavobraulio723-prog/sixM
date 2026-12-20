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
//! v75 (tiro por raio, dano pela nativa de dano, `pvpteste`) — ver `pvpraio.rs` e `docs/combate-pvp.md`:
//! - `combate_tiro = 1`    IS_PED_SHOOTING(local) -> raio da câmera contra a cápsula de cada boneco (matemática em
//!                          `pvpraio.rs`) -> `Msg::Shot` ao servidor. Não depende do jogo deixar mirar no boneco.
//!                          Afinação: `combate_alcance` (m, 100), `combate_taxa_ms` (150), `combate_max_s` (8),
//!                          `combate_capsula = raio,abaixo,acima`, `combate_margem` (0.15), `combate_fov` (45),
//!                          `combate_cam = yaw,pitch,sinal_yaw,sinal_pitch` (2,0,1,1), `combate_cabeca = h` (0 = off),
//!                          `combate_tiro_log = 1` (loga também os tiros que erram).
//! - `combate_dano = 1`    vítima: dano do servidor -> APPLY_DAMAGE_TO_PED(jogador local) (o jogo faz a morte);
//!                          `combate_colete = 1` também SET_PED_ARMOUR com o colete do servidor (escala ASSUMIDA 1:1).
//! - `combate_teste = 1`   liga o módulo para o console: `N pvpteste [vida|morte|mira|raio]`.
//!
//! v190 (mata-mata): com `combate_dano = 1` a vida do JOGO segue a do SERVIDOR: depois do APPLY_DAMAGE_TO_PED, se o
//! jogo ficou com mais vida que o servidor, SET_ENTITY_HEALTH(valor do servidor); morte do servidor com o jogo ainda
//! vivo -> SET_ENTITY_HEALTH(0); vida do servidor que SOBE (cura de script, prêmio de kill, respawn) sobe a do jogo
//! (nunca desce: queda/fogo ficam como o jogo fez). Bonecos sem ragdoll (`puppet.rs`, SET_PED_CAN_RAGDOLL 0).
//!
//! Every native below: hash + RVA from the VISE catalogue; argument and result cells READ FROM THE HANDLER
//! in the user's executable (SHA-256 e95020b2...8993) on 2026-12-15 with capstone; call tree searched 4
//! levels deep for 0x00A54D90 (calling-script handler, crash), 0x04F61E80/0x04F61F00 (current thread):
//! none reached by the natives listed here. Before the first call the live handler must contain
//! `48 B9 <hash>` (same check as `cru`), otherwise the module stops.

use crate::pvpraio::{self, Alvo, Amostra, Convencao, Geometria, Limitador, Mira, Verdade};
use std::collections::{HashMap, HashSet, VecDeque};

pub type Entity = (u64, u64);

/// `puppet::entidades()`: lista lida agora, ou (trava ocupado = `None`) a última lida. Lista vazia de verdade (`Some`) limpa.
pub fn lista_ou_ultima(fresca: Option<Vec<(u16, Entity)>>, ultimas: &mut Vec<(u16, Entity)>) -> Vec<(u16, Entity)> {
    match fresca {
        Some(v) => {
            ultimas.clone_from(&v);
            v
        }
        None => ultimas.clone(),
    }
}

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
pub const IS_PED_DEAD_OR_DYING: usize = 15;
pub const IS_ENTITY_DEAD: usize = 16;
pub const APPLY_DAMAGE_TO_PED: usize = 17;
pub const SET_PED_ARMOUR: usize = 18;
pub const GET_GAMEPLAY_CAM_COORD: usize = 19;
pub const GET_GAMEPLAY_CAM_ROT: usize = 20;
pub const GET_GAMEPLAY_CAM_FOV: usize = 21;
pub const GET_ENTITY_FORWARD_VECTOR: usize = 22;
pub const GET_ENTITY_HEADING: usize = 23;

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
    Nat { nome: "PED::IS_PED_DEAD_OR_DYING", hash: 0x7736AFC7CCE82124, rva: 0x04BD0030, celulas: "(Ped c0 c1) -> BOOL (movzx al); o handler lê só a entidade (o 2o BOOL do GTA V não existe); 0x02144F30: estado de vida (byte por entidade, 0x04E23920) em {5,6}" },
    Nat { nome: "ENTITY::IS_ENTITY_DEAD", hash: 0x18AFB44582A4E077, rva: 0x03C0DDB0, celulas: "(Entity c0 c1) -> BOOL; ped no caminho comum (bit 0x10 de [ent+0xB0] desligado): morto se a vida (float) < 0.001 (0x00437550)" },
    Nat { nome: "PED::APPLY_DAMAGE_TO_PED", hash: 0x29C0E72B968EA831, rva: 0x04BD88B0, celulas: "(Ped c0 c1, int dano c2, int c3 (-1 = nenhum), Entity atacante c4 c5 (0 0 = ninguém), BOOL c6, int arma c7 (<0 = padrão 0x4C9EF866)); significado de c3/c6 NÃO medido, mandamos -1/0" },
    Nat { nome: "PED::SET_PED_ARMOUR", hash: 0x344739AAF8F29535, rva: 0x04BD7A70, celulas: "(Ped c0 c1, int c2) -> 0x04BE2430; unidade do colete NÃO medida" },
    Nat { nome: "CAMERA::GET_GAMEPLAY_CAM_COORD", hash: 0xF467A691A6ACDFDF, rva: 0x03CD1E40, celulas: "() -> Vector3 (16 bytes nas células de resultado: x | y<<32, z)" },
    Nat { nome: "CAMERA::GET_GAMEPLAY_CAM_ROT", hash: 0xA7D6A859FDAD2D4A, rva: 0x03CD1FC0, celulas: "(int ordem c0) -> Vector3 em RADIANOS com ordem 2 (ver dev.rs); qual componente é o giro NÃO medido" },
    Nat { nome: "CAMERA::GET_GAMEPLAY_CAM_FOV", hash: 0x311391AF095691A5, rva: 0x03CD1EA0, celulas: "() -> f32 (resultado c0, 32 bits baixos); lê 0x1D0 do bloco da câmera (0x05073C10)" },
    Nat { nome: "ENTITY::GET_ENTITY_FORWARD_VECTOR", hash: 0xA44F6468DBED263F, rva: 0x03C09E60, celulas: "(Entity c0 c1) -> Vector3 (16 bytes)" },
    Nat { nome: "ENTITY::GET_ENTITY_HEADING", hash: 0x91D0AAF83DCF226A, rva: 0x03C09ED0, celulas: "(Entity c0 c1) -> f32 (resultado c0 zerado + vmovss); unidade NÃO medida" },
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

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub ler: bool,
    pub morto_em: Option<i32>,
    pub pvp: u8,
    pub mira: bool,
    pub alvo: Option<i32>,
    pub relacao: Option<i32>,
    pub aplicar: bool,
    /// `combate_tiro`: raio da câmera contra a cápsula dos bonecos quando o jogador atira.
    pub tiro: bool,
    pub alcance: f32,
    pub taxa_ms: u32,
    pub max_s: u32,
    pub capsula: Geometria,
    pub margem: f32,
    pub fov: f32,
    pub cam: Convencao,
    /// `combate_cabeca = h`: impacto a h m ou mais acima da origem do ped vira tiro na cabeça.
    pub cabeca: Option<f32>,
    pub tiro_log: bool,
    /// `combate_dano`: vítima aplica o dano do servidor com APPLY_DAMAGE_TO_PED.
    pub dano: bool,
    pub colete: bool,
    /// `combate_teste`: liga o módulo para o console (`pvpteste`).
    pub teste: bool,
    /// `combate_todos_inimigos`: o teste "é amigo?" do jogo passa a dizer não para todo mundo (`inimigos.rs`).
    pub todos_inimigos: bool,
    /// v190 `combate_vida_servidor` (precisa `combate_dano`): a vida do jogo segue a do servidor (correção depois do
    /// dano, morte forçada, cura/respawn sobem a vida) e o APPLY_DAMAGE_TO_PED leva o boneco do atacante e a arma.
    pub vida_servidor: bool,
    /// v190 `combate_boneco_sem_ragdoll` (precisa `boneco_invencivel = 1`): SET_PED_CAN_RAGDOLL(boneco, 0) todo tick.
    pub sem_ragdoll: bool,
    /// v190 `combate_evento_fivem`: `__lv:damage` vira `gameEventTriggered('CEventNetworkEntityDamage', ...)` no Lua do
    /// cliente (hitmarker/kill feed dos scripts do FiveM).
    pub evento_fivem: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            ler: false,
            morto_em: None,
            pvp: 0,
            mira: false,
            alvo: None,
            relacao: None,
            aplicar: false,
            tiro: false,
            alcance: 100.0,
            taxa_ms: 150,
            max_s: 8,
            capsula: Geometria::default(),
            margem: 0.15,
            fov: 45.0,
            cam: Convencao::default(),
            cabeca: None,
            tiro_log: false,
            dano: false,
            colete: false,
            teste: false,
            todos_inimigos: false,
            vida_servidor: false,
            sem_ragdoll: false,
            evento_fivem: false,
        }
    }
}

impl Config {
    /// One `sixm.ini` key. Returns false when the key is not ours.
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let int = || v.trim().parse::<i32>().ok();
        let num = |lo: f32, hi: f32| v.trim().parse::<f32>().ok().filter(|x| x.is_finite() && (lo..=hi).contains(x));
        match k {
            "combate_ler" => self.ler = v == "1",
            "combate_morto_em" => self.morto_em = int(),
            "combate_pvp" => self.pvp = int().unwrap_or(0).clamp(0, 2) as u8,
            "combate_mira" => self.mira = v == "1",
            "combate_alvo" => self.alvo = int(),
            "combate_relacao" => self.relacao = int(),
            "combate_aplicar" => self.aplicar = v == "1",
            "combate_tiro" => self.tiro = v.trim() == "1",
            "combate_alcance" => self.alcance = num(5.0, 300.0).unwrap_or(self.alcance),
            "combate_taxa_ms" => self.taxa_ms = int().map_or(self.taxa_ms, |x| x.clamp(50, 5000) as u32),
            "combate_max_s" => self.max_s = int().map_or(self.max_s, |x| x.clamp(1, 30) as u32),
            "combate_capsula" => self.capsula = Geometria::parse(v).unwrap_or(self.capsula),
            "combate_margem" => self.margem = num(0.0, 2.0).unwrap_or(self.margem),
            "combate_fov" => self.fov = num(1.0, 180.0).unwrap_or(self.fov),
            "combate_cam" => self.cam = Convencao::parse(v).unwrap_or(self.cam),
            "combate_cabeca" => self.cabeca = num(0.0, 3.0).filter(|h| *h > 0.0),
            "combate_tiro_log" => self.tiro_log = v.trim() == "1",
            "combate_dano" => self.dano = v.trim() == "1",
            "combate_colete" => self.colete = v.trim() == "1",
            "combate_teste" => self.teste = v.trim() == "1",
            "combate_todos_inimigos" => self.todos_inimigos = v.trim() == "1",
            "combate_vida_servidor" => self.vida_servidor = v.trim() == "1",
            "combate_boneco_sem_ragdoll" => self.sem_ragdoll = v.trim() == "1",
            "combate_evento_fivem" => self.evento_fivem = v.trim() == "1",
            _ => return false,
        }
        true
    }

    pub fn ligado(&self) -> bool {
        self.ler || self.pvp > 0 || self.mira || self.aplicar || self.tiro || self.dano || self.teste
    }

    /// Natives this configuration may call (indices into `NATIVAS`).
    pub fn usadas(&self) -> Vec<usize> {
        let mut v = vec![PLAYER_PED_ID];
        if self.ler || self.aplicar || self.dano {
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
        if self.tiro {
            v.extend([IS_PED_SHOOTING, GET_ENTITY_COORDS, GET_GAMEPLAY_CAM_COORD, GET_GAMEPLAY_CAM_ROT]);
        }
        if self.dano {
            v.extend([IS_ENTITY_DEAD, APPLY_DAMAGE_TO_PED]);
            if self.vida_servidor {
                // v190: SET_ENTITY_HEALTH keeps the game health on the server's (correction after a hit, heal, forced death)
                v.push(SET_ENTITY_HEALTH);
            }
            if self.colete {
                v.push(SET_PED_ARMOUR);
            }
        }
        if self.teste {
            v.extend([
                GET_ENTITY_HEALTH,
                GET_ENTITY_MAX_HEALTH,
                GET_PED_TOTAL_ARMOUR,
                GET_SELECTED_PED_WEAPON,
                IS_PED_SHOOTING,
                FREE_AIMING_AT,
                SET_ENTITY_HEALTH,
                GET_ENTITY_COORDS,
                IS_PED_DEAD_OR_DYING,
                IS_ENTITY_DEAD,
                APPLY_DAMAGE_TO_PED,
                SET_PED_ARMOUR,
                GET_GAMEPLAY_CAM_COORD,
                GET_GAMEPLAY_CAM_ROT,
                GET_GAMEPLAY_CAM_FOV,
                GET_ENTITY_FORWARD_VECTOR,
                GET_ENTITY_HEADING,
                GET_PED_RELATIONSHIP_GROUP_HASH,
                SET_RELATIONSHIP_BETWEEN_GROUPS,
            ]);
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

    fn mira_do_tiro(&self) -> Mira {
        Mira { alcance: self.alcance, margem: self.margem, fov_graus: self.fov, geo: self.capsula, cabeca: self.cabeca }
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
    /// "vida" (the puppet lost health), "mira" (shooting while aiming at it) or "raio" (camera ray vs capsule).
    pub como: &'static str,
    /// 0 corpo, 1 cabeça (só `combate_cabeca`).
    pub zona: u8,
}

impl Acerto {
    pub fn shot(&self) -> crate::combat::Shot {
        let d = [self.destino[0] - self.origem[0], self.destino[1] - self.origem[1], self.destino[2] - self.origem[2]];
        crate::combat::Shot {
            weapon: self.arma.unwrap_or(crate::combat::WEAPON_UNKNOWN),
            origin: self.origem,
            dir: d,
            target: self.alvo,
            zone: self.zona, // other bone ids of this game UNKNOWN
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

/// Server damage (server scale) to the game's raw scale: proportional to the raw maximum, at least 1.
pub fn dano_bruto(dano: i32, server_max: i32, bruto_max: i32) -> Option<i32> {
    if dano <= 0 || server_max <= 0 || bruto_max <= 0 {
        return None;
    }
    Some((((dano.min(server_max) as f64) * bruto_max as f64 / server_max as f64).ceil() as i32).max(1))
}

/// What to do to the local ped for an event of the server.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Efeito {
    /// `combate_dano`: APPLY_DAMAGE_TO_PED with this raw damage; `colete` = server armour to set (`combate_colete`).
    /// v190: `alvo` = the server's health after the hit in the game's raw scale. If the game kept more than that (armour
    /// of the game, a damage multiplier, rounding), the health is put down to `alvo` with SET_ENTITY_HEALTH: the server
    /// decides, the game follows. `None` = no correction (health 0 waits for the death event).
    /// v190: `de` = (attacker id, weapon) of the server event: the attacker's puppet goes as the source entity of
    /// APPLY_DAMAGE_TO_PED and the weapon as its weapon (layout seen in FasterMP's in-game caller, a GPL fact:
    /// `(ped, damage, bone -1, source entity, false, weapon)`; weapon < 0 = the game's default, 0 is NOT "none").
    Dano { bruto: i32, colete: Option<i32>, alvo: Option<i32>, de: Option<(u16, u32)> },
    /// `combate_dano`: the server says we died: damage that is surely lethal (then SET_ENTITY_HEALTH 0 if the game
    /// still shows us alive). `de` as in `Dano` (killer, weapon).
    Morte { de: Option<(u16, u32)> },
    /// v190: the server's health for us went UP (a script healed, kill reward, respawn): raise the game health to `alvo`
    /// (raw). Never lowers it (falls and fire stay as the game did them). Kept until the ped is alive (respawn).
    Curar { alvo: i32 },
}

/// v190: raw points the game health may stay above the server's before it is corrected (rounding of the two scales).
pub const TOLERANCIA_BRUTA: i32 = 1;

/// `combate_aplicar` (old path): raw health to write with SET_ENTITY_HEALTH.
pub fn bruto_do_evento(ev: &crate::combat::ServerEvent, me: u16, server_max: i32, morto_em: i32, vida_max: i32) -> Option<i32> {
    use crate::combat::ServerEvent as E;
    match *ev {
        E::Damage { victim, health, .. } if victim == me => para_bruto(health, server_max, morto_em, vida_max),
        E::Death { victim, .. } if victim == me => Some(morto_em),
        _ => None,
    }
}

/// v190: the attacker of a server event, when it is another player (not us, not the world).
fn origem(atacante: u16, arma: u32, me: u16) -> Option<(u16, u32)> {
    (atacante != me && atacante != crate::combat::NO_TARGET).then_some((atacante, arma))
}

/// v190: weapon cell of APPLY_DAMAGE_TO_PED: the hash the game gave (GET_SELECTED_PED_WEAPON of the shooter), or -1 (the
/// game's default weapon) when unknown or unarmed (0 is a real weapon id for the game, not "none").
/// Only hashes of the GTA VI weapon catalogue (`armas_catalogo.rs`, Kerosene MIT) or unarmed go to the game.
pub fn celula_arma(arma: Option<u32>) -> u64 {
    match arma {
        Some(w) if w != 0 && w != crate::combat::WEAPON_UNKNOWN && arma_conhecida(w) => w as u64,
        _ => cel(-1),
    }
}

fn arma_conhecida(w: u32) -> bool {
    w == crate::armas::DESARMADO || crate::armas_catalogo::CATALOGO.iter().any(|c| c.hash == w)
}

/// v190 `combate_evento_fivem`: a `__lv:damage` about us as FiveM's `gameEventTriggered` arguments (JSON list for
/// `Scripts::local_event`). Entities in the scripts' world are player server ids (`PlayerPedId()` = our id), so victim and
/// attacker go as ids. The scripts of the bases read two layouts, both filled: [victim, attacker, fatal, damage, weapon]
/// (ZTK hit) and fatal at 6 / weapon at 7 (FiveM's CEventNetworkEntityDamage); 11 = melee (0).
pub fn evento_fivem(ev: &crate::combat::ServerEvent, me: u16) -> Option<String> {
    use crate::combat::ServerEvent as E;
    match *ev {
        E::Damage { victim, attacker, weapon, damage, health, .. } if victim == me || attacker == me => {
            let atacante = if attacker == crate::combat::NO_TARGET { 0 } else { attacker as i64 };
            let fatal = (health <= 0) as i32;
            Some(format!(
                "[\"CEventNetworkEntityDamage\",[{victim},{atacante},{fatal},{damage},{weapon},{fatal},{weapon},0,0,0,0,0,0]]"
            ))
        }
        _ => None,
    }
}

/// `combate_dano` (new path).
pub fn efeito_do_evento(ev: &crate::combat::ServerEvent, me: u16, server_max: i32, vida_max: i32, colete: bool) -> Option<Efeito> {
    use crate::combat::ServerEvent as E;
    match *ev {
        E::Damage { victim, attacker, weapon, damage, armor, health, .. } if victim == me => {
            let bruto = dano_bruto(damage, server_max, vida_max)?;
            let alvo = if health > 0 { para_bruto(health, server_max, 0, vida_max) } else { None };
            Some(Efeito::Dano { bruto, colete: colete.then_some(armor.clamp(0, 100)), alvo, de: origem(attacker, weapon, me) })
        }
        E::Death { victim, killer, weapon, .. } if victim == me => Some(Efeito::Morte { de: origem(killer, weapon, me) }),
        _ => None,
    }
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

/// `N pvpteste [vida|morte|mira|raio]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoTeste {
    /// Lê o jogador e o boneco de teste, escreve vida/dano/colete NO BONECO e mede o que volta (parado).
    Vida,
    /// Igual, mas também põe a vida do boneco em 0 (o boneco FICA morto: `N reload` depois).
    Morte,
    /// 25 s: mede qual componente da rotação da câmera é o giro, e quanto tempo IS_PED_SHOOTING fica ligado.
    Mira,
    /// 25 s: só loga o raio de cada tiro contra os bonecos (nada vai ao servidor).
    Raio,
    /// ~60 s: segure a mira no boneco. Janela de controle (nada muda) e depois a relação 0, 1, 2, 3, 4 entre o grupo do
    /// boneco e o do jogador (nos dois sentidos), 10 s cada. Passa para a próxima se `GET_ENTITY_PLAYER_IS_FREE_AIMING_AT`
    /// não devolver o boneco; PARA na primeira que devolver. O valor de cada relação NÃO é medido (0..5 aceitos pelo jogo).
    Relacao,
}

impl ModoTeste {
    pub fn parse(s: &str) -> Option<ModoTeste> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "vida" => Some(ModoTeste::Vida),
            "morte" => Some(ModoTeste::Morte),
            "mira" => Some(ModoTeste::Mira),
            "raio" => Some(ModoTeste::Raio),
            "relacao" => Some(ModoTeste::Relacao),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Valor {
    Abs(i32),
    Fracao(i32, i32),
    Max,
}

impl Valor {
    fn resolver(self, max: i32) -> i32 {
        match self {
            Valor::Abs(v) => v,
            Valor::Fracao(a, b) => (max as i64 * a as i64 / b.max(1) as i64).max(1) as i32,
            Valor::Max => max,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Passo {
    LerLocal,
    LerBoneco(&'static str),
    SetVida(Valor),
    Dano(i32),
    Colete(i32),
    Resumo,
}

/// A measured pair: asked for `pedido`, the health was `antes` and then `depois` (raw, as GET_ENTITY_HEALTH).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medida {
    pub rotulo: &'static str,
    pub dano: bool,
    pub pedido: i32,
    pub antes: i32,
    pub depois: i32,
    pub max: i32,
}

fn roteiro(modo: ModoTeste) -> VecDeque<Passo> {
    use Passo::*;
    use Valor::*;
    let v: Vec<Passo> = match modo {
        ModoTeste::Vida => vec![
            LerLocal,
            LerBoneco("inicial"),
            SetVida(Fracao(3, 4)),
            LerBoneco("set 3/4 do max"),
            SetVida(Fracao(1, 2)),
            LerBoneco("set 1/2 do max"),
            SetVida(Fracao(1, 4)),
            LerBoneco("set 1/4 do max"),
            SetVida(Abs(1)),
            LerBoneco("set 1"),
            SetVida(Max),
            LerBoneco("set max"),
            Dano(10),
            LerBoneco("dano 10"),
            Dano(25),
            LerBoneco("dano 25"),
            SetVida(Max),
            LerBoneco("restaura"),
            Colete(50),
            LerBoneco("colete 50"),
            Dano(30),
            LerBoneco("dano 30 com colete"),
            Colete(0),
            LerBoneco("colete 0"),
            SetVida(Max),
            LerBoneco("fim"),
            Resumo,
        ],
        ModoTeste::Morte => vec![
            LerLocal,
            LerBoneco("inicial"),
            SetVida(Abs(1)),
            LerBoneco("set 1"),
            SetVida(Abs(0)),
            LerBoneco("set 0"),
            LerBoneco("1 s depois do set 0"),
            LerBoneco("2 s depois do set 0"),
            Resumo,
        ],
        ModoTeste::Mira | ModoTeste::Raio | ModoTeste::Relacao => vec![],
    };
    v.into()
}

/// What the measurements say, in plain words (for the log). Pure: tested.
pub fn resumir(medidas: &[Medida]) -> Vec<String> {
    let mut out = Vec::new();
    let sets: Vec<&Medida> = medidas.iter().filter(|m| !m.dano && m.pedido >= 1 && m.pedido <= m.max.max(1)).collect();
    if !sets.is_empty() {
        let abs = sets.iter().filter(|m| m.depois == m.pedido).count();
        let soma = sets.iter().filter(|m| m.pedido > 0 && m.depois == m.antes + m.pedido && m.depois != m.pedido).count();
        let veredito = if abs == sets.len() {
            "ABSOLUTO (a vida lida fica igual ao pedido)"
        } else if soma == sets.len() {
            "SOMA (a vida lida = antes + pedido)"
        } else {
            "INDEFINIDO (veja as linhas `set`)"
        };
        out.push(format!("SET_ENTITY_HEALTH no boneco: {veredito}; {abs} de {} iguais ao pedido", sets.len()));
    }
    for m in medidas.iter().filter(|m| m.dano) {
        let tirou = m.antes - m.depois;
        let razao = if m.pedido > 0 { tirou as f64 / m.pedido as f64 } else { 0.0 };
        out.push(format!("APPLY_DAMAGE_TO_PED dano {}: vida {} -> {} (tirou {tirou}, {razao:.2}x o pedido; max do boneco {})", m.pedido, m.antes, m.depois, m.max));
    }
    if let Some(m) = medidas.iter().find(|m| m.rotulo == "set 0") {
        out.push(format!("set 0: a vida lida depois foi {} (use isso como combate_morto_em se IS_ENTITY_DEAD ficou 1)", m.depois));
    }
    out
}

/// Measurement run state (`pvpteste`).
struct Teste {
    modo: ModoTeste,
    passos: VecDeque<Passo>,
    proximo: u64,
    /// Waiting for a puppet until this time / the measurement window ends at this time.
    prazo: u64,
    boneco: Option<(u16, Entity)>,
    max: i32,
    /// (is damage, asked, health before) of the last write, waiting for the next read.
    pendente: Option<(bool, i32, i32)>,
    medidas: Vec<Medida>,
    amostras: Vec<Amostra>,
    ult_amostra: u64,
    pulso_ini: Option<u64>,
    pulsos: Vec<u64>,
    polls: u32,
    sumido: Option<u64>,
    /// `Relacao`: janela atual (0 = controle sem mudar nada, 1..=5 = relação 0..=4) e quando ela começou.
    rel_janela: u8,
    rel_ini: u64,
}

/// Pure geometry of the shot is in `pvpraio.rs`.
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
    /// Milliseconds since the module started (set by `vivo::script_tick`; tests set it by hand).
    pub agora_ms: u64,
    /// Players the server says are dead or protected: never shot at.
    pub mortos: HashSet<u16>,
    limite: Option<Limitador>,
    tiro_atirando: bool,
    ult_aval: u64,
    ult_cam_erro: Option<u64>,
    /// Effects of server events on the local ped, applied on the next tick.
    pub pendentes: Vec<Efeito>,
    pub pedido_teste: Option<ModoTeste>,
    teste: Option<Teste>,
    /// v190: last health the server sent for us (`Msg::Vitals`), its maximum seen, and whether it said dead.
    pub vida_servidor: Option<(i32, bool)>,
    pub max_servidor: i32,
    /// v190: the server's health went up: (server health, give up at this `agora_ms`). Applied once the ped is alive.
    pub curar: Option<(i32, u64)>,
}

fn int(r: [u64; 4]) -> i32 {
    r[0] as u32 as i32
}

fn xyz(r: [u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

fn f32_de(r: [u64; 4]) -> f32 {
    f32::from_bits(r[0] as u32)
}

fn coords(jogo: &mut dyn Jogo, e: Entity) -> [f32; 3] {
    xyz(jogo.chamar(GET_ENTITY_COORDS, &[e.0, e.1, 1]))
}

fn cel(v: i32) -> u64 {
    v as u32 as u64
}

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        let limite = Limitador::novo(cfg.taxa_ms as u64, cfg.max_s as usize);
        Plano { cfg, limite: Some(limite), ..Plano::default() }
    }

    /// Takes the next `pvpteste` request (console), if the module was switched on for it.
    fn aceitar_pedido(&mut self) {
        let Some(modo) = self.pedido_teste.take() else { return };
        if !self.cfg.teste {
            self.log.push("pvpteste: combate_teste = 0 no sixm.ini: nada feito".into());
            return;
        }
        if self.teste.is_some() {
            self.log.push("pvpteste: ja ha um teste rodando".into());
            return;
        }
        let agora = self.agora_ms;
        let janela = match modo {
            ModoTeste::Mira | ModoTeste::Raio => 25_000,
            _ => 20_000, // Vida, Morte e Relacao: tempo de espera pelo boneco
        };
        self.log.push(format!("pvpteste: === inicio ({modo:?}) === {}", match modo {
            ModoTeste::Vida | ModoTeste::Morte => "fique PARADO; o boneco de teste (N spawn) e usado, o seu personagem nao e alterado",
            ModoTeste::Mira => "25 s: segure a mira (botao direito), gire a camera devagar, mire em carro/pedestre/objeto e atire algumas vezes",
            ModoTeste::Raio => "25 s: mire a camera no boneco de teste e atire; erre de proposito 2 vezes; nada vai ao servidor",
            ModoTeste::Relacao => "~60 s: SEGURE a mira no boneco (botao direito) o tempo todo; a cada 10 s troco a relacao (controle, 0, 1, 2, 3, 4) e paro na que deixar mirar",
        }));
        self.teste = Some(Teste {
            modo,
            passos: roteiro(modo),
            proximo: agora,
            prazo: agora + janela,
            boneco: None,
            max: 0,
            pendente: None,
            medidas: Vec::new(),
            amostras: Vec::new(),
            ult_amostra: 0,
            pulso_ini: None,
            pulsos: Vec::new(),
            polls: 0,
            sumido: None,
            rel_janela: 0,
            rel_ini: 0,
        });
    }

    /// One step on a script thread. `bonecos` = (player id, puppet ped) from `puppet.rs`.
    pub fn tick(&mut self, jogo: &mut dyn Jogo, bonecos: &[(u16, Entity)]) {
        let me = jogo.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let eu = [me[0], me[1]];
        self.aceitar_pedido();
        let precisa_ler = self.cfg.ler || self.cfg.aplicar || self.cfg.dano;
        if precisa_ler {
            let l = Leitura {
                vida: int(jogo.chamar(GET_ENTITY_HEALTH, &eu)),
                vida_max: int(jogo.chamar(GET_ENTITY_MAX_HEALTH, &eu)),
                colete: f32::from_bits(jogo.chamar(GET_PED_TOTAL_ARMOUR, &eu)[0] as u32),
                arma: jogo.chamar(GET_SELECTED_PED_WEAPON, &eu)[0] as u32,
            };
            if self.ultima != Some(l) && self.cfg.ler {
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
        self.aplicar_efeitos(jogo, eu, bonecos);
        let arma = self.ultima.filter(|_| self.cfg.ler).map(|l| l.arma);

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
                        // MEDIDO (0x05E8EC60): (relação, grupo 1, grupo 2); relação > 5 é recusada pelo jogo.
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
                    let origem = coords(jogo, (eu[0], eu[1]));
                    let destino = coords(jogo, e);
                    self.acertos.push(Acerto { alvo: id, arma, origem, destino, como: "vida", zona: 0 });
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
                            let origem = coords(jogo, (eu[0], eu[1]));
                            let destino = coords(jogo, e);
                            self.acertos.push(Acerto { alvo: id, arma, origem, destino, como: "mira", zona: 0 });
                            self.log.push(format!("combate: tiro mirando no boneco {id}"));
                        }
                    }
                }
            }
            self.atirando = atira;
        }
        self.passo_teste(jogo, eu, bonecos);
    }

    /// `combate_dano`: events of the server -> the local ped. Never touches a ped the game already shows dead.
    fn aplicar_efeitos(&mut self, jogo: &mut dyn Jogo, eu: [u64; 2], bonecos: &[(u16, Entity)]) {
        if !self.cfg.dano {
            self.pendentes.clear();
            self.curar = None;
            return;
        }
        let efeitos = std::mem::take(&mut self.pendentes);
        let vida = |jogo: &mut dyn Jogo| int(jogo.chamar(GET_ENTITY_HEALTH, &eu));
        let morto = |jogo: &mut dyn Jogo| jogo.chamar(IS_ENTITY_DEAD, &eu)[0] & 1 != 0;
        for ef in efeitos {
            if morto(jogo) {
                self.log.push(format!("combate: {ef:?} ignorado: o jogo ja mostra o jogador morto"));
                continue;
            }
            let antes = vida(jogo);
            let max = self.ultima.map_or(0, |l| l.vida_max);
            if let Efeito::Curar { alvo } = ef {
                self.subir_vida(jogo, eu, antes, alvo);
                continue;
            }
            let (bruto, de) = match ef {
                // v190: with the server's health known, take what brings the game to it (no rounding drift over many
                // hits), at least 1 (the game still reacts) and never more than the scaled damage (a fall the server
                // does not know about is not taken twice).
                Efeito::Dano { bruto, de, alvo: Some(a), .. } if a > 0 && self.cfg.vida_servidor => ((antes - a).clamp(1, bruto.max(1)), de),
                Efeito::Dano { bruto, de, .. } => (bruto, de),
                Efeito::Morte { de } => (max.max(antes).saturating_add(1), de),
                Efeito::Curar { .. } => continue,
            };
            // morte instantânea (morte.rs, agente da morte): o dano do servidor nunca mata no jogo; a morte é falsa
            // (vida cheia + ponto do servidor, sem tela de morte). Desligada: `limitar_dano` devolve o mesmo valor.
            if crate::morte::ligada() && matches!(ef, Efeito::Morte { .. }) {
                continue;
            }
            let bruto = crate::morte::limitar_dano(bruto, antes);
            if bruto <= 0 {
                continue;
            }
            // MEDIDO (0x04BD88B0): c0c1 ped, c2 dano, c3 -1 = nenhum (osso), c4c5 atacante (0 0 = ninguém), c6 BOOL, c7 arma
            // (<0 = padrão). v190: atacante = o boneco de quem atirou (se está aqui), arma = a do servidor (FasterMP, fato GPL).
            let de = de.filter(|_| self.cfg.vida_servidor); // sem a chave: as células de antes (-1, 0 0, 0, -1)
            let fonte = de.and_then(|(id, _)| bonecos.iter().find(|(i, _)| *i == id)).map_or((0, 0), |(_, e)| *e);
            let arma = celula_arma(de.map(|(_, w)| w));
            jogo.chamar(APPLY_DAMAGE_TO_PED, &[eu[0], eu[1], cel(bruto), cel(-1), fonte.0, fonte.1, 0, arma]);
            let depois = vida(jogo);
            self.log.push(format!("combate: servidor -> dano {bruto} ({ef:?}); vida local {antes} -> {depois} (lida na hora)"));
            match ef {
                _ if !self.cfg.vida_servidor => {}
                // v190: the server decides. More health left in the game than the server's (armour of the game, a damage
                // multiplier, rounding): put it down to the server's value. SET_ENTITY_HEALTH on a ped = (Entity, int) (exe).
                Efeito::Dano { alvo: Some(a), .. } if a > 0 && depois > a + TOLERANCIA_BRUTA => {
                    jogo.chamar(SET_ENTITY_HEALTH, &[eu[0], eu[1], cel(a), 0, 0, 0, 0]);
                    let lido = vida(jogo);
                    self.log.push(format!("combate: vida local {depois} acima da do servidor ({a}): corrigida, lida depois {lido}"));
                }
                // v190: the server says dead and the game still shows us alive: health 0 (IS_ENTITY_DEAD = health < 0.001, exe).
                Efeito::Morte { .. } if !morto(jogo) => {
                    jogo.chamar(SET_ENTITY_HEALTH, &[eu[0], eu[1], 0, 0, 0, 0, 0]);
                    let ok = morto(jogo);
                    self.log.push(format!("combate: o servidor diz morto e o jogo nao: vida 0 forcada; IS_ENTITY_DEAD depois {}", ok as u8));
                }
                _ => {}
            }
            if let Efeito::Dano { colete: Some(c), .. } = ef {
                jogo.chamar(SET_PED_ARMOUR, &[eu[0], eu[1], cel(c)]);
                let lido = f32_de(jogo.chamar(GET_PED_TOTAL_ARMOUR, &eu));
                self.log.push(format!("combate: servidor -> colete {c}; lido depois {lido:.1}"));
            }
        }
        // v190: heal / respawn from the server, once the ped is alive and its maximum is known.
        if !self.cfg.vida_servidor {
            self.curar = None;
        }
        if let Some((h, ate)) = self.curar {
            let max = self.ultima.map_or(0, |l| l.vida_max);
            if self.agora_ms > ate {
                self.curar = None;
            } else if max > 0 && self.max_servidor > 0 && !morto(jogo) {
                self.curar = None;
                if let Some(alvo) = para_bruto(h, self.max_servidor, 0, max) {
                    let antes = vida(jogo);
                    self.subir_vida(jogo, eu, antes, alvo);
                }
            }
        }
    }

    /// v190: raises the local health to `alvo` (raw); never lowers it.
    fn subir_vida(&mut self, jogo: &mut dyn Jogo, eu: [u64; 2], antes: i32, alvo: i32) {
        if alvo <= antes + TOLERANCIA_BRUTA {
            return;
        }
        jogo.chamar(SET_ENTITY_HEALTH, &[eu[0], eu[1], cel(alvo), 0, 0, 0, 0]);
        let lido = int(jogo.chamar(GET_ENTITY_HEALTH, &eu));
        self.log.push(format!("combate: servidor curou -> vida local {antes} -> {alvo}; lida depois {lido}"));
    }

    /// v190: `Msg::Vitals` about us. Health that went UP on the server (script heal, kill reward, respawn) becomes a
    /// pending raise of the game health; health that went down already came with its `__lv:damage` event.
    pub fn vitals_meus(&mut self, v: &crate::combat::Vitals) {
        let (h, morto) = (v.health as i32, v.dead());
        self.max_servidor = self.max_servidor.max(h);
        let subiu = match self.vida_servidor {
            Some((antes, antes_morto)) => !morto && (antes_morto || h > antes),
            None => false,
        };
        self.vida_servidor = Some((h, morto));
        if morto {
            self.curar = None;
        } else if subiu && self.cfg.dano && self.cfg.vida_servidor {
            self.curar = Some((h, self.agora_ms + 8000));
        }
    }

    /// v190: a server event about us also updates a pending raise (a hit after a heal wins).
    pub fn evento_meu(&mut self, ev: &crate::combat::ServerEvent, me: u16) {
        use crate::combat::ServerEvent as E;
        match *ev {
            E::Damage { victim, health, .. } if victim == me => {
                self.max_servidor = self.max_servidor.max(health);
                if let Some((h, _)) = self.curar.as_mut() {
                    *h = health;
                }
                self.vida_servidor = Some((health, health <= 0));
            }
            E::Death { victim, .. } if victim == me => {
                self.curar = None;
                self.vida_servidor = Some((0, true));
            }
            _ => {}
        }
    }

    /// Fast poll (about every 10 ms): the shot of the local player -> ray -> `Acerto`, and the `mira` measurement.
    pub fn tick_rapido(&mut self, jogo: &mut dyn Jogo, bonecos: &[(u16, Entity)]) {
        let verboso = self.teste.as_ref().is_some_and(|t| t.modo == ModoTeste::Raio);
        let medindo = self.teste.as_ref().is_some_and(|t| t.modo == ModoTeste::Mira);
        if !(self.cfg.tiro || verboso || medindo) {
            return;
        }
        let me = jogo.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let eu = [me[0], me[1]];
        let atira = jogo.chamar(IS_PED_SHOOTING, &eu)[0] & 1 != 0;
        let agora = self.agora_ms;
        if medindo {
            self.medir_mira(jogo, eu, atira);
        }
        let comecou = atira && !self.tiro_atirando;
        self.tiro_atirando = atira;
        if !atira || !(self.cfg.tiro || verboso) {
            return;
        }
        // at most one evaluation per 50 ms while the flag stays on (the camera natives are not free)
        if !comecou && agora < self.ult_aval + 50 {
            return;
        }
        self.ult_aval = agora;
        if self.limite.is_none() {
            self.limite = Some(Limitador::novo(self.cfg.taxa_ms as u64, self.cfg.max_s as usize));
        }
        if !verboso && !self.limite.as_ref().is_some_and(|l| l.permite(agora)) {
            return;
        }
        let cam = xyz(jogo.chamar(GET_GAMEPLAY_CAM_COORD, &[]));
        let rot = xyz(jogo.chamar(GET_GAMEPLAY_CAM_ROT, &[2]));
        let Some(dir) = pvpraio::direcao(rot, &self.cfg.cam).filter(|_| pvpraio::finito(cam) && cam != [0.0; 3]) else {
            if self.ult_cam_erro.map_or(true, |u| agora >= u + 5000) {
                self.ult_cam_erro = Some(agora);
                self.log.push(format!("combate: tiro sem camera valida (coord {cam:?}, rot {rot:?}); ignorado"));
            }
            return;
        };
        let meu = coords(jogo, (eu[0], eu[1]));
        let mut alvos = Vec::new();
        for &(id, e) in bonecos {
            let p = coords(jogo, e);
            if pvpraio::finito(p) && p != [0.0; 3] {
                alvos.push(Alvo { id, pos: p, bloqueado: self.mortos.contains(&id) });
            }
        }
        let mira = self.cfg.mira_do_tiro();
        let (hit, motivos) = pvpraio::escolher(cam, dir, &alvos, &mira);
        let arma = self.ultima.filter(|_| self.cfg.ler).map(|l| l.arma);
        match hit {
            Some(h) => {
                let (origem, d) = pvpraio::tiro_para_servidor(meu, h.ponto, dir);
                let destino = pvpraio::add(origem, d);
                self.log.push(format!(
                    "combate: tiro por raio acertou o jogador {} a {:.1} m da camera (zona {}){}",
                    h.id,
                    h.t,
                    h.zona,
                    if verboso { "; teste: nao vai ao servidor" } else { "" }
                ));
                if !verboso {
                    if let Some(l) = self.limite.as_mut() {
                        l.registrar(agora);
                    }
                    self.acertos.push(Acerto { alvo: h.id, arma, origem, destino, como: "raio", zona: h.zona });
                }
            }
            None if self.cfg.tiro_log || verboso => {
                let txt: Vec<String> = motivos.iter().map(|(id, m)| format!("{id}: {m:?}")).collect();
                self.log.push(format!(
                    "combate: tiro por raio sem acerto; camera {cam:.2?} direcao {dir:.3?}; eu {meu:.2?}; bonecos {}: [{}]",
                    alvos.len(),
                    txt.join("; ")
                ));
            }
            None => {}
        }
    }

    /// `pvpteste mira`: samples the camera against what the game says we aim at, and times the shooting flag.
    fn medir_mira(&mut self, jogo: &mut dyn Jogo, eu: [u64; 2], atira: bool) {
        let agora = self.agora_ms;
        let Some(t) = self.teste.as_mut() else { return };
        t.polls += 1;
        match (atira, t.pulso_ini) {
            (true, None) => t.pulso_ini = Some(agora),
            (false, Some(ini)) => {
                t.pulsos.push(agora.saturating_sub(ini));
                t.pulso_ini = None;
            }
            _ => {}
        }
        if agora < t.ult_amostra + 100 || t.amostras.len() >= 300 {
            return;
        }
        let aiming = jogo.mirando();
        if !atira && aiming.is_none() {
            return;
        }
        t.ult_amostra = agora;
        let cam = xyz(jogo.chamar(GET_GAMEPLAY_CAM_COORD, &[]));
        let rot = xyz(jogo.chamar(GET_GAMEPLAY_CAM_ROT, &[2]));
        if !pvpraio::finito(cam) || !pvpraio::finito(rot) || cam == [0.0; 3] {
            return;
        }
        let verdade = match aiming {
            Some(e) => {
                let p = xyz(jogo.chamar(GET_ENTITY_COORDS, &[e.0, e.1, 1]));
                (pvpraio::finito(p) && p != [0.0; 3] && pvpraio::len(pvpraio::sub(p, cam)) > 3.0).then(|| Verdade::Completa(pvpraio::sub(p, cam)))
            }
            None => None,
        };
        let verdade = verdade.or_else(|| {
            let f = xyz(jogo.chamar(GET_ENTITY_FORWARD_VECTOR, &[eu[0], eu[1]]));
            (atira && pvpraio::finito(f) && f[0].abs() + f[1].abs() > 0.1).then_some(Verdade::Horizontal([f[0], f[1]]))
        });
        if let Some(v) = verdade {
            t.amostras.push(Amostra { rot, verdade: v });
        }
    }

    /// The measurement script of `pvpteste`, one action each ~350 ms.
    fn passo_teste(&mut self, jogo: &mut dyn Jogo, eu: [u64; 2], bonecos: &[(u16, Entity)]) {
        let agora = self.agora_ms;
        let Some(mut t) = self.teste.take() else { return };
        let mut fim = false;
        match t.modo {
            ModoTeste::Mira | ModoTeste::Raio => {
                if agora >= t.prazo {
                    fim = true;
                    if t.modo == ModoTeste::Mira {
                        self.resumo_mira(&mut t);
                    }
                }
            }
            ModoTeste::Relacao => {
                if t.boneco.is_none() {
                    t.boneco = bonecos.iter().find(|(i, _)| *i != u16::MAX).or_else(|| bonecos.first()).copied();
                    if t.boneco.is_none() {
                        if agora >= t.prazo {
                            self.log.push("pvpteste: nenhum boneco apareceu em 20 s; teste cancelado".into());
                            return;
                        }
                        self.teste = Some(t);
                        return;
                    }
                }
                let Some((_, b)) = t.boneco else { return };
                if !bonecos.iter().any(|(_, e)| *e == b) {
                    // trava ocupado devolve a ultima lista; so cancela se o boneco sumir de verdade por 2 s
                    if *t.sumido.get_or_insert(agora) + 2000 <= agora {
                        self.log.push("pvpteste: o boneco sumiu no meio do teste; cancelado".into());
                        return;
                    }
                } else {
                    t.sumido = None;
                }
                if t.rel_janela > 0 && jogo.mirando() == Some(b) {
                    let onde = if t.rel_janela == 1 {
                        "SEM mudar nada (controle: o sinal nao distingue)".to_string()
                    } else {
                        format!("com a relacao {}", t.rel_janela - 2)
                    };
                    self.log.push(format!("pvpteste: GET_ENTITY_PLAYER_IS_FREE_AIMING_AT devolveu o boneco {onde}; PARO aqui"));
                    fim = true;
                } else if t.rel_janela == 0 || agora >= t.rel_ini + 10_000 {
                    if t.rel_janela >= 6 {
                        self.log.push("pvpteste: nenhuma relacao 0..4 deixou o jogo devolver o boneco como alvo (ou voce nao segurou a mira nele)".into());
                        fim = true;
                    } else {
                        t.rel_janela += 1;
                        t.rel_ini = agora;
                        if t.rel_janela == 1 {
                            self.log.push("pvpteste: janela 1 de 6: controle, nada e mudado (segure a mira no boneco)".into());
                        } else {
                            let r = t.rel_janela - 2;
                            let gb = jogo.chamar(GET_PED_RELATIONSHIP_GROUP_HASH, &[b.0, b.1])[0] as u32;
                            let gm = jogo.chamar(GET_PED_RELATIONSHIP_GROUP_HASH, &eu)[0] as u32;
                            jogo.chamar(SET_RELATIONSHIP_BETWEEN_GROUPS, &[r as u64, gb as u64, gm as u64]);
                            jogo.chamar(SET_RELATIONSHIP_BETWEEN_GROUPS, &[r as u64, gm as u64, gb as u64]);
                            self.log.push(format!(
                                "pvpteste: janela {} de 6: relacao {r} nos dois sentidos (grupo boneco {gb:#010x}, jogador {gm:#010x})",
                                t.rel_janela
                            ));
                        }
                    }
                }
            }
            ModoTeste::Vida | ModoTeste::Morte => {
                if t.boneco.is_none() {
                    t.boneco = bonecos.iter().find(|(i, _)| *i == u16::MAX).or_else(|| bonecos.first()).copied();
                    if t.boneco.is_none() && agora >= t.prazo {
                        self.log.push("pvpteste: nenhum boneco apareceu em 20 s (puppets = 1 e spawn = 1? rode `N spawn`); teste cancelado".into());
                        return;
                    }
                }
                if let Some(b) = t.boneco {
                    // `puppet::entidades()` devolve vazio quando o trava esta ocupado: so cancela se ficar sumido 2 s
                    if bonecos.iter().any(|(i, e)| (*i, *e) == b) {
                        t.sumido = None;
                    } else if *t.sumido.get_or_insert(agora) + 2000 <= agora {
                        self.log.push("pvpteste: o boneco sumiu no meio do teste; cancelado".into());
                        return;
                    } else {
                        self.teste = Some(t);
                        return;
                    }
                }
                if t.boneco.is_some() && agora >= t.proximo {
                    t.proximo = agora + 350;
                    match t.passos.pop_front() {
                        Some(p) => self.executar(&mut t, p, jogo, eu),
                        None => fim = true,
                    }
                    if t.passos.is_empty() {
                        fim = true;
                    }
                }
            }
        }
        if fim {
            self.log.push(format!("pvpteste: === fim ({:?}) ===", t.modo));
        } else {
            self.teste = Some(t);
        }
    }

    fn executar(&mut self, t: &mut Teste, passo: Passo, jogo: &mut dyn Jogo, eu: [u64; 2]) {
        let Some((id, b)) = t.boneco else { return };
        let vida = |jogo: &mut dyn Jogo| int(jogo.chamar(GET_ENTITY_HEALTH, &[b.0, b.1]));
        match passo {
            Passo::LerLocal => {
                let e = eu;
                let vida_l = int(jogo.chamar(GET_ENTITY_HEALTH, &e));
                let max = int(jogo.chamar(GET_ENTITY_MAX_HEALTH, &e));
                let colete = f32_de(jogo.chamar(GET_PED_TOTAL_ARMOUR, &e));
                let arma = jogo.chamar(GET_SELECTED_PED_WEAPON, &e)[0] as u32;
                let morto = jogo.chamar(IS_ENTITY_DEAD, &e)[0] & 1;
                let morrendo = jogo.chamar(IS_PED_DEAD_OR_DYING, &e)[0] & 1;
                let atira = jogo.chamar(IS_PED_SHOOTING, &e)[0] & 1;
                let pos = coords(jogo, (e[0], e[1]));
                let rumo = f32_de(jogo.chamar(GET_ENTITY_HEADING, &e));
                let frente = xyz(jogo.chamar(GET_ENTITY_FORWARD_VECTOR, &e));
                let cam = xyz(jogo.chamar(GET_GAMEPLAY_CAM_COORD, &[]));
                let fov = f32_de(jogo.chamar(GET_GAMEPLAY_CAM_FOV, &[]));
                let rots: Vec<[f32; 3]> = (0..3u64).map(|o| xyz(jogo.chamar(GET_GAMEPLAY_CAM_ROT, &[o]))).collect();
                self.log.push(format!(
                    "pvpteste: jogador local: vida {vida_l} / max {max}, colete {colete:.1}, arma {arma:#010x}, IS_ENTITY_DEAD {morto}, IS_PED_DEAD_OR_DYING {morrendo}, IS_PED_SHOOTING {atira}"
                ));
                self.log.push(format!(
                    "pvpteste: jogador local: pos {pos:.2?}, heading {rumo:.2}, frente {frente:.3?}; camera {cam:.2?} (a {:.2} m do ped), fov {fov:.1}",
                    pvpraio::len(pvpraio::sub(cam, pos))
                ));
                self.log.push(format!("pvpteste: camera rot ordem 0 {:.4?} | ordem 1 {:.4?} | ordem 2 {:.4?} (radianos? o yaw deve bater com heading {rumo:.1})", rots[0], rots[1], rots[2]));
            }
            Passo::LerBoneco(rotulo) => {
                let v = vida(jogo);
                let max = int(jogo.chamar(GET_ENTITY_MAX_HEALTH, &[b.0, b.1]));
                let colete = f32_de(jogo.chamar(GET_PED_TOTAL_ARMOUR, &[b.0, b.1]));
                let morto = jogo.chamar(IS_ENTITY_DEAD, &[b.0, b.1])[0] & 1;
                let morrendo = jogo.chamar(IS_PED_DEAD_OR_DYING, &[b.0, b.1])[0] & 1;
                if t.max <= 0 && max > 0 {
                    t.max = max;
                }
                let extra = match t.pendente.take() {
                    Some((dano, pedido, antes)) => {
                        t.medidas.push(Medida { rotulo, dano, pedido, antes, depois: v, max });
                        format!(" | pedido {pedido}, antes {antes}, depois {v}, delta {}", v - antes)
                    }
                    None => String::new(),
                };
                self.log.push(format!(
                    "pvpteste: [{rotulo}] boneco {id}: vida {v} / max {max}, colete {colete:.1}, IS_ENTITY_DEAD {morto}, IS_PED_DEAD_OR_DYING {morrendo}{extra}"
                ));
            }
            Passo::SetVida(val) => {
                let alvo = val.resolver(t.max.max(0));
                if alvo < 0 || (t.max <= 0 && !matches!(val, Valor::Abs(_))) {
                    self.log.push("pvpteste: vida maxima do boneco ilegivel; passo ignorado".into());
                    return;
                }
                let antes = vida(jogo);
                jogo.chamar(SET_ENTITY_HEALTH, &[b.0, b.1, cel(alvo), 0, 0, 0, 0]);
                self.log.push(format!("pvpteste: SET_ENTITY_HEALTH(boneco, {alvo}) (vida antes {antes})"));
                t.pendente = Some((false, alvo, antes));
            }
            Passo::Dano(n) => {
                let antes = vida(jogo);
                jogo.chamar(APPLY_DAMAGE_TO_PED, &[b.0, b.1, cel(n), cel(-1), 0, 0, 0, cel(-1)]);
                self.log.push(format!("pvpteste: APPLY_DAMAGE_TO_PED(boneco, {n}) (vida antes {antes})"));
                t.pendente = Some((true, n, antes));
            }
            Passo::Colete(n) => {
                jogo.chamar(SET_PED_ARMOUR, &[b.0, b.1, cel(n)]);
                self.log.push(format!("pvpteste: SET_PED_ARMOUR(boneco, {n})"));
            }
            Passo::Resumo => {
                for l in resumir(&t.medidas) {
                    self.log.push(format!("pvpteste: RESUMO {l}"));
                }
            }
        }
    }

    fn resumo_mira(&mut self, t: &mut Teste) {
        let n = t.pulsos.len();
        if n == 0 {
            self.log.push(format!("pvpteste: IS_PED_SHOOTING nao ligou nenhuma vez em {} leituras (atirou?)", t.polls));
        } else {
            let soma: u64 = t.pulsos.iter().sum();
            let (mn, mx) = (t.pulsos.iter().min().copied().unwrap_or(0), t.pulsos.iter().max().copied().unwrap_or(0));
            self.log.push(format!(
                "pvpteste: IS_PED_SHOOTING: {n} subidas, duracao ligado min {mn} / media {} / max {mx} ms; {} leituras em 25 s (~{} ms entre leituras)",
                soma / n as u64,
                t.polls,
                25_000 / t.polls.max(1)
            ));
        }
        let completas = t.amostras.iter().filter(|a| matches!(a.verdade, Verdade::Completa(_))).count();
        match pvpraio::melhor_convencao(&t.amostras) {
            Some(e) => self.log.push(format!(
                "pvpteste: CAMERA melhor leitura da rotacao (ordem 2): combate_cam = {} (erro medio {:.1} graus; melhor com outro yaw {:.1}; {} amostras, {completas} em 3D)",
                e.conv.texto(),
                e.erro_graus,
                e.erro_outro_yaw,
                e.amostras
            )),
            None => self.log.push(format!("pvpteste: CAMERA so {} amostras (precisa de 3); mire em algo e atire mais vezes", t.amostras.len())),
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
    static ULTIMO_RAPIDO: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<(Plano, Instant)>> = Mutex::new(None);
    const A_CADA_MS: u64 = 100;
    const RAPIDO_MS: u64 = 10;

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
        crate::puppet::permitir_sem_ragdoll(false);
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
        // v190: bonecos sem ragdoll (o tiro local nao derruba o boneco, que o servidor continua andando: ele nao
        // "some e reaparece" mais). Conferido o hash na imagem viva antes; so com `boneco_invencivel = 1` (puppet.rs).
        let (rva, hash) = crate::puppet::SET_PED_CAN_RAGDOLL;
        let ok = cfg.sem_ragdoll && crate::cru::conferir_hash(mem, base, rva, hash);
        crate::puppet::permitir_sem_ragdoll(ok);
        if cfg.sem_ragdoll {
            linhas.push(format!("combate: bonecos sem ragdoll (SET_PED_CAN_RAGDOLL {rva:#010x}): {}", if ok { "pronto" } else { "hash nao confere, desligado" }));
        }
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some((Plano::novo(cfg.clone()), Instant::now()));
        }
        ULTIMO.store(0, Ordering::Relaxed);
        ULTIMO_RAPIDO.store(0, Ordering::Relaxed);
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

    /// Worker: a combat event of the server about us (`me` = our id). Old path (`combate_aplicar`) and new path (`combate_dano`).
    pub fn evento(ev: &crate::combat::ServerEvent, me: u16, server_max: i32) {
        let Ok(mut g) = ESTADO.lock() else { return };
        let Some((p, _)) = g.as_mut() else { return };
        let vida_max = p.ultima.map_or(0, |l| l.vida_max);
        p.max_servidor = p.max_servidor.max(server_max);
        let server_max = p.max_servidor;
        p.evento_meu(ev, me);
        if let (true, Some(morto), true) = (p.cfg.aplicar, p.cfg.morto_em, p.ultima.is_some()) {
            if let Some(b) = bruto_do_evento(ev, me, server_max, morto, vida_max) {
                p.aplicar_bruto = Some(b);
            }
        }
        if p.cfg.dano {
            if let Some(ef) = efeito_do_evento(ev, me, server_max, vida_max, p.cfg.colete) {
                if p.pendentes.len() < 16 {
                    p.pendentes.push(ef);
                }
            }
        }
    }

    /// Worker: what the server holds for the players near us. Dead or protected players are never shot at.
    pub fn vitals(me: u16, lista: &[(u16, crate::combat::Vitals)]) {
        let Ok(mut g) = ESTADO.lock() else { return };
        let Some((p, _)) = g.as_mut() else { return };
        for (id, v) in lista {
            if *id == me {
                p.vitals_meus(v);
                continue;
            }
            if v.dead() || v.flags & crate::combat::VITALS_PROTECTED != 0 {
                p.mortos.insert(*id);
            } else {
                p.mortos.remove(id);
            }
        }
    }

    /// Console `pvpteste`: queues the request for the next script tick. Needs `combate_teste = 1`.
    pub fn teste(modo: ModoTeste) -> String {
        let Ok(mut g) = ESTADO.lock() else { return "estado do combate ocupado".into() };
        match g.as_mut() {
            Some((p, _)) if p.cfg.teste => {
                p.pedido_teste = Some(modo);
                format!("pvpteste {modo:?} pedido (ver linhas pvpteste: no sixm-client.log)")
            }
            _ => "combate_teste = 0 no sixm.ini (ou parado): nada feito".into(),
        }
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((p, inicio)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64;
        p.agora_ms = agora;
        let rapido = ULTIMO_RAPIDO.load(Ordering::Relaxed);
        if agora >= rapido + RAPIDO_MS {
            ULTIMO_RAPIDO.store(agora, Ordering::Relaxed);
            if p.cfg.tiro || p.teste.is_some() {
                let bonecos = crate::puppet::entidades();
                p.tick_rapido(&mut Real { base }, &bonecos);
            }
        }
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
    #[test]
    fn trava_ocupado_devolve_a_ultima_lista() {
        let mut ultimas = Vec::new();
        let a = vec![(1u16, (0x10u64, 0x20u64))];
        assert_eq!(lista_ou_ultima(Some(a.clone()), &mut ultimas), a);
        assert_eq!(lista_ou_ultima(None, &mut ultimas), a, "ocupado: repete a ultima");
        assert!(lista_ou_ultima(Some(Vec::new()), &mut ultimas).is_empty(), "vazia de verdade");
        assert!(lista_ou_ultima(None, &mut ultimas).is_empty(), "e limpa a ultima");
    }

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

    // ---------------------------------------------------------------- v75: tiro por raio, dano, pvpteste

    fn v3c(p: [f32; 3]) -> [u64; 4] {
        [(p[0].to_bits() as u64) | ((p[1].to_bits() as u64) << 32), p[2].to_bits() as u64, 0, 0]
    }

    /// A fake that models what is MEASURED about the natives (health as float, SET absolute, damage 1:1) and a camera.
    #[derive(Default)]
    struct Mundo {
        vida: HashMap<u64, i32>,
        max: i32,
        colete: HashMap<u64, f32>,
        coords: HashMap<u64, [f32; 3]>,
        cam: [f32; 3],
        rot: [f32; 3],
        frente: [f32; 3],
        atirando: bool,
        mira: Option<Entity>,
        chamadas: Vec<(usize, Vec<u64>)>,
        /// APPLY_DAMAGE_TO_PED takes this fraction more (to test the summary).
        escala_dano: f32,
    }
    impl Jogo for Mundo {
        fn chamar(&mut self, n: usize, c: &[u64]) -> [u64; 4] {
            self.chamadas.push((n, c.to_vec()));
            let vida = |m: &Mundo, k: u64| *m.vida.get(&k).unwrap_or(&m.max);
            match n {
                PLAYER_PED_ID => [1, 2, 0, 0],
                GET_ENTITY_HEALTH => [vida(self, c[0]) as u64, 0, 0, 0],
                GET_ENTITY_MAX_HEALTH => [self.max as u64, 0, 0, 0],
                GET_PED_TOTAL_ARMOUR => [self.colete.get(&c[0]).copied().unwrap_or(0.0).to_bits() as u64, 0, 0, 0],
                GET_SELECTED_PED_WEAPON => [0x1234, 0, 0, 0],
                IS_PED_SHOOTING => [self.atirando as u64, 0, 0, 0],
                IS_ENTITY_DEAD | IS_PED_DEAD_OR_DYING => [(vida(self, c[0]) <= 0) as u64, 0, 0, 0],
                SET_ENTITY_HEALTH => {
                    self.vida.insert(c[0], c[2] as u32 as i32);
                    [0; 4]
                }
                APPLY_DAMAGE_TO_PED => {
                    let v = vida(self, c[0]) - ((c[2] as u32 as i32) as f32 * (1.0 + self.escala_dano)).round() as i32;
                    self.vida.insert(c[0], v.max(0));
                    [0; 4]
                }
                SET_PED_ARMOUR => {
                    self.colete.insert(c[0], c[2] as f32);
                    [0; 4]
                }
                GET_ENTITY_COORDS => v3c(self.coords.get(&c[0]).copied().unwrap_or([1.0, 2.0, 3.0])),
                GET_GAMEPLAY_CAM_COORD => v3c(self.cam),
                GET_GAMEPLAY_CAM_ROT => v3c(self.rot),
                GET_GAMEPLAY_CAM_FOV => [50.0f32.to_bits() as u64, 0, 0, 0],
                GET_ENTITY_FORWARD_VECTOR => v3c(self.frente),
                GET_ENTITY_HEADING => [90.0f32.to_bits() as u64, 0, 0, 0],
                _ => [0; 4],
            }
        }
        fn mirando(&mut self) -> Option<Entity> {
            self.mira
        }
    }

    fn mundo_tiro() -> Mundo {
        // eu (ent 1) em (0,0,1); boneco (ent 9) em (0,10,1); câmera atrás de mim olhando para +Y
        let mut m = Mundo { max: 200, cam: [0.0, -3.0, 1.5], rot: [0.0, 0.0, 0.0], atirando: true, ..Mundo::default() };
        m.coords.insert(1, [0.0, 0.0, 1.0]);
        m.coords.insert(9, [0.0, 10.0, 1.0]);
        m.coords.insert(8, [30.0, 10.0, 1.0]);
        m
    }

    fn plano_tiro() -> Plano {
        Plano::novo(Config { tiro: true, ..Config::default() })
    }

    #[test]
    fn config_nova_desligada_e_validada() {
        let c = Config::default();
        assert!(!c.tiro && !c.dano && !c.teste && !c.colete && !c.tiro_log && c.cabeca.is_none() && !c.ligado());
        let mut c = Config::default();
        assert!(c.set("combate_tiro", "1") && c.set("combate_alcance", "80") && c.set("combate_taxa_ms", "1") && c.set("combate_max_s", "99"));
        assert_eq!((c.tiro, c.alcance, c.taxa_ms, c.max_s), (true, 80.0, 50, 30), "taxa e janela limitadas");
        c.set("combate_alcance", "999999");
        c.set("combate_fov", "abc");
        assert_eq!((c.alcance, c.fov), (80.0, 45.0), "valor ruim mantem o anterior");
        assert!(c.set("combate_capsula", "0.4,1.1,0.9") && c.set("combate_cam", "1,2,-1,1") && c.set("combate_cabeca", "0.55"));
        assert_eq!(c.capsula, Geometria { raio: 0.4, abaixo: 1.1, acima: 0.9 });
        assert_eq!(c.cam, Convencao { yaw: 1, pitch: 2, sinal_yaw: -1.0, sinal_pitch: 1.0 });
        assert_eq!(c.cabeca, Some(0.55));
        c.set("combate_cabeca", "0");
        assert_eq!(c.cabeca, None);
        assert!(c.set("combate_dano", "1") && c.set("combate_colete", "1") && c.set("combate_teste", "1") && c.set("combate_tiro_log", "1"));
        let u = c.usadas();
        for n in [IS_PED_SHOOTING, GET_GAMEPLAY_CAM_COORD, GET_GAMEPLAY_CAM_ROT, APPLY_DAMAGE_TO_PED, SET_PED_ARMOUR, GET_ENTITY_FORWARD_VECTOR] {
            assert!(u.contains(&n), "{}", NATIVAS[n].nome);
        }
        // `combate_teste = 1` precisa das de relacao (`pvpteste relacao`); `alvo` continua so com `combate_alvo`
        assert!(u.contains(&SET_RELATIONSHIP_BETWEEN_GROUPS) && u.contains(&GET_PED_RELATIONSHIP_GROUP_HASH) && !u.contains(&SET_ENTITY_TARGETTABLE));
        let sem_teste = Config { dano: true, ..Config::default() }.usadas();
        assert!(!sem_teste.contains(&SET_RELATIONSHIP_BETWEEN_GROUPS), "sem combate_teste nem combate_relacao nao chama relacao");
        let so_tiro = Config { tiro: true, ..Config::default() }.usadas();
        assert!(!so_tiro.contains(&APPLY_DAMAGE_TO_PED) && !so_tiro.contains(&SET_ENTITY_HEALTH), "tiro nao escreve na vida de ninguem");
    }

    #[test]
    fn natives_novas_no_catalogo() {
        assert_eq!(NATIVAS.len(), GET_ENTITY_HEADING + 1);
        for p in ["/home/claude/ref/vise/profiles/natives.1.0.2.1.json", "/home/claude/ref/VISE/profiles/natives.1.0.2.1.json"] {
            let Ok(txt) = std::fs::read_to_string(p) else { continue };
            for n in NATIVAS.iter().skip(GET_ENTITY_COORDS + 1) {
                let h = format!("0x{:016X}", n.hash);
                let r = format!("0x{:08X}", n.rva);
                let pos = txt.find(&h).unwrap_or_else(|| panic!("{} fora do catalogo", n.nome));
                let janela = txt.get(pos.saturating_sub(150)..(pos + 150).min(txt.len())).unwrap_or("");
                assert!(janela.contains(&r) && janela.contains(n.nome), "{}", n.nome);
            }
            return;
        }
    }

    #[test]
    fn tiro_por_raio_acerta_o_boneco_e_manda_da_posicao_do_atirador() {
        let mut p = plano_tiro();
        let mut m = mundo_tiro();
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &[(5, (9, 9))]);
        assert_eq!(p.acertos.len(), 1, "{:?}", p.log);
        let a = p.acertos[0];
        assert_eq!((a.alvo, a.como, a.zona, a.arma), (5, "raio", 0, None));
        assert_eq!(a.origem, [0.0, 0.0, 1.0], "origem = atirador, nao a camera (o servidor aceita 4 m)");
        let s = a.shot();
        assert!(s.dir[1] > 0.99 && s.dir[0].abs() < 1e-3, "{:?}", s.dir);
        assert_eq!(s.target, 5);
        assert_eq!(s.weapon, crate::combat::WEAPON_UNKNOWN);
        assert!(p.log.iter().any(|l| l.contains("acertou o jogador 5")));
    }

    #[test]
    fn tiro_respeita_taxa_janela_e_borda() {
        let mut p = Plano::novo(Config { tiro: true, taxa_ms: 150, max_s: 3, ..Config::default() });
        let mut m = mundo_tiro();
        let b = [(5, (9, 9))];
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &b);
        p.agora_ms = 1060;
        p.tick_rapido(&mut m, &b);
        assert_eq!(p.acertos.len(), 1, "60 ms depois: dentro da taxa");
        p.agora_ms = 1200;
        p.tick_rapido(&mut m, &b);
        p.agora_ms = 1400;
        p.tick_rapido(&mut m, &b);
        assert_eq!(p.acertos.len(), 3);
        p.agora_ms = 1600;
        p.tick_rapido(&mut m, &b);
        assert_eq!(p.acertos.len(), 3, "3 por segundo no maximo");
        p.agora_ms = 2050;
        p.tick_rapido(&mut m, &b);
        assert_eq!(p.acertos.len(), 4, "a janela andou");
        m.atirando = false;
        let n = p.acertos.len();
        for t in [2300, 2500] {
            p.agora_ms = t;
            p.tick_rapido(&mut m, &b);
        }
        assert_eq!(p.acertos.len(), n, "sem tiro nao ha acerto");
    }

    #[test]
    fn tiro_nao_acerta_longe_morto_ou_fora_da_mira() {
        let mut m = mundo_tiro();
        // boneco longe da linha (30 m para o lado) e outro certo mas morto
        let mut p = plano_tiro();
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &[(7, (8, 8))]);
        assert!(p.acertos.is_empty());
        let mut p = plano_tiro();
        p.mortos.insert(5);
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &[(5, (9, 9))]);
        assert!(p.acertos.is_empty(), "sem dano a morto/protegido");
        // alcance
        let mut p = Plano::novo(Config { tiro: true, alcance: 8.0, ..Config::default() });
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &[(5, (9, 9))]);
        assert!(p.acertos.is_empty(), "alem do alcance: {:?}", p.log);
        // camera sem coordenada: nada e um unico aviso
        let mut m2 = mundo_tiro();
        m2.cam = [0.0; 3];
        let mut p = plano_tiro();
        p.agora_ms = 1000;
        p.tick_rapido(&mut m2, &[(5, (9, 9))]);
        p.agora_ms = 1100;
        p.tick_rapido(&mut m2, &[(5, (9, 9))]);
        assert!(p.acertos.is_empty());
        assert_eq!(p.log.iter().filter(|l| l.contains("sem camera valida")).count(), 1);
        // tiro desligado: nenhuma nativa
        let mut p = Plano::novo(Config::default());
        let mut m3 = mundo_tiro();
        p.tick_rapido(&mut m3, &[(5, (9, 9))]);
        assert!(m3.chamadas.is_empty(), "padrao desligado nao chama nada");
    }

    #[test]
    fn tiro_na_cabeca_so_com_a_chave_e_log_dos_erros() {
        let mut m = mundo_tiro();
        m.cam = [0.0, -3.0, 1.75];
        let mut p = Plano::novo(Config { tiro: true, cabeca: Some(0.6), tiro_log: true, ..Config::default() });
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &[(5, (9, 9))]);
        assert_eq!(p.acertos[0].zona, 1);
        assert_eq!(p.acertos[0].shot().zone, 1);
        m.coords.insert(9, [6.0, 10.0, 1.0]);
        p.agora_ms = 2000;
        p.tick_rapido(&mut m, &[(5, (9, 9))]);
        assert_eq!(p.acertos.len(), 1);
        assert!(p.log.iter().any(|l| l.contains("sem acerto") && l.contains("5: ")), "{:?}", p.log);
    }

    #[test]
    fn dano_do_servidor_vira_efeito_e_so_em_vivo() {
        use crate::combat::ServerEvent as E;
        let dano = E::Damage { victim: 4, attacker: 9, weapon: 0, damage: 25, health: 175, armor: 40, zone: 0 };
        assert_eq!(dano_bruto(25, 200, 200), Some(25));
        assert_eq!(dano_bruto(25, 200, 1000), Some(125));
        assert_eq!(dano_bruto(1, 200, 100), Some(1), "pelo menos 1");
        assert_eq!(dano_bruto(0, 200, 200), None);
        assert_eq!(dano_bruto(5, 0, 200), None);
        assert_eq!(efeito_do_evento(&dano, 4, 200, 1000, true), Some(Efeito::Dano { bruto: 125, colete: Some(40), alvo: Some(875), de: Some((9, 0)) }));
        assert_eq!(efeito_do_evento(&dano, 4, 200, 1000, false), Some(Efeito::Dano { bruto: 125, colete: None, alvo: Some(875), de: Some((9, 0)) }));
        assert_eq!(efeito_do_evento(&dano, 5, 200, 1000, true), None, "dano de outro");
        assert_eq!(efeito_do_evento(&dano, 4, 200, 0, true), None, "sem leitura do maximo");
        let morte = E::Death { victim: 4, killer: 9, weapon: 0, respawn_ms: 5000 };
        assert_eq!(efeito_do_evento(&morte, 4, 200, 1000, false), Some(Efeito::Morte { de: Some((9, 0)) }));
        assert_eq!(efeito_do_evento(&morte, 5, 200, 1000, false), None);
        assert_eq!(bruto_do_evento(&dano, 4, 200, 0, 1000), Some(875));
        assert_eq!(bruto_do_evento(&morte, 4, 200, 7, 1000), Some(7));
    }

    #[test]
    fn efeitos_chamam_a_nativa_de_dano_com_as_celulas_medidas() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config { dano: true, colete: true, ..Config::default() });
        p.tick(&mut m, &[]);
        assert_eq!(p.ultima.unwrap().vida_max, 200);
        p.pendentes.push(Efeito::Dano { bruto: 30, colete: Some(60), alvo: None, de: None });
        p.tick(&mut m, &[]);
        let c = m.chamadas.iter().find(|c| c.0 == APPLY_DAMAGE_TO_PED).expect("chamou");
        assert_eq!(c.1, vec![1, 2, 30, 0xFFFF_FFFF, 0, 0, 0, 0xFFFF_FFFF], "ped, dano, -1, atacante 0 0, BOOL 0, arma -1");
        assert_eq!(m.vida[&1], 170);
        assert_eq!(m.colete[&1], 60.0);
        // a morte do servidor mata de verdade
        p.pendentes.push(Efeito::Morte { de: None });
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 0);
        // ja morto: nada mais e aplicado
        let n = m.chamadas.iter().filter(|c| c.0 == APPLY_DAMAGE_TO_PED).count();
        p.pendentes.push(Efeito::Dano { bruto: 5, colete: None, alvo: None, de: None });
        p.tick(&mut m, &[]);
        assert_eq!(m.chamadas.iter().filter(|c| c.0 == APPLY_DAMAGE_TO_PED).count(), n);
        // sem a chave nada acontece
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config::default());
        p.pendentes.push(Efeito::Dano { bruto: 30, colete: None, alvo: None, de: None });
        p.tick(&mut m, &[]);
        assert!(!m.chamadas.iter().any(|c| c.0 == APPLY_DAMAGE_TO_PED));
    }

    // ---------------------------------------------------------------- v190: mata-mata (vida do jogo = vida do servidor)

    fn vitima(max: i32, escala: f32) -> (Plano, Mundo) {
        let mut m = Mundo { max, escala_dano: escala, ..Mundo::default() };
        let mut p = Plano::novo(Config { ler: true, tiro: true, dano: true, vida_servidor: true, ..Config::default() });
        p.tick(&mut m, &[]);
        assert_eq!(p.ultima.unwrap().vida_max, max);
        p.vitals_meus(&crate::combat::Vitals { health: 200, ..Default::default() });
        (p, m)
    }

    /// Server event -> effect -> game, as `vivo::evento` does.
    fn evento(p: &mut Plano, ev: crate::combat::ServerEvent) {
        p.evento_meu(&ev, 4);
        let vida_max = p.ultima.map_or(0, |l| l.vida_max);
        if let Some(ef) = efeito_do_evento(&ev, 4, p.max_servidor, vida_max, p.cfg.colete) {
            p.pendentes.push(ef);
        }
    }

    fn hit(vida: i32) -> crate::combat::ServerEvent {
        crate::combat::ServerEvent::Damage { victim: 4, attacker: 9, weapon: 0x5875_B5DC, damage: 25, health: vida, armor: 0, zone: 0 }
    }

    #[test]
    fn oito_tiros_de_25_matam_e_a_vida_do_jogo_segue_a_do_servidor() {
        let (mut p, mut m) = vitima(130, 0.0);
        let boneco = [(9u16, (77u64, 78u64))];
        for k in 1..=7 {
            evento(&mut p, hit(200 - 25 * k));
            p.tick(&mut m, &boneco);
            let esperado = para_bruto(200 - 25 * k, 200, 0, 130).unwrap();
            assert!((m.vida[&1] - esperado).abs() <= TOLERANCIA_BRUTA, "tiro {k}: jogo {} servidor {esperado}", m.vida[&1]);
        }
        let c = m.chamadas.iter().find(|c| c.0 == APPLY_DAMAGE_TO_PED).unwrap();
        assert_eq!(c.1, vec![1, 2, 16, 0xFFFF_FFFF, 77, 78, 0, 0x5875_B5DC], "fonte = boneco do atacante, arma do servidor");
        evento(&mut p, hit(0));
        evento(&mut p, crate::combat::ServerEvent::Death { victim: 4, killer: 9, weapon: 0x5875_B5DC, respawn_ms: 0 });
        p.tick(&mut m, &boneco);
        assert_eq!(m.vida[&1], 0, "o jogo mostra a morte");
        assert!(p.log.iter().any(|l| l.contains("ignorado: o jogo ja mostra o jogador morto")), "a morte nao e aplicada duas vezes");
    }

    #[test]
    fn jogo_que_tira_menos_e_corrigido_e_morte_forcada() {
        // o jogo tira só metade (colete do jogo, multiplicador): a vida volta para a do servidor
        let (mut p, mut m) = vitima(200, -0.5);
        evento(&mut p, hit(150));
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 150, "{:?}", p.log);
        assert!(p.log.iter().any(|l| l.contains("acima da do servidor")));
        assert_eq!(so_m(&m, APPLY_DAMAGE_TO_PED), 1);
        // atacante sem boneco aqui: fonte 0 0; arma desconhecida: -1
        let c = m.chamadas.iter().find(|c| c.0 == APPLY_DAMAGE_TO_PED).unwrap();
        assert_eq!((c.1[4], c.1[5]), (0, 0));
        // o jogo nao mata com o dano letal: vida 0 forcada
        let (mut p, mut m) = vitima(200, -1.0);
        evento(&mut p, crate::combat::ServerEvent::Death { victim: 4, killer: 65535, weapon: 0, respawn_ms: 0 });
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 0);
        let c = m.chamadas.iter().find(|c| c.0 == APPLY_DAMAGE_TO_PED).unwrap();
        assert_eq!((c.1[4], c.1[5], c.1[7]), (0, 0, 0xFFFF_FFFF), "morte pelo mundo: sem fonte, arma padrao");
        assert!(p.log.iter().any(|l| l.contains("vida 0 forcada")));
    }

    fn so_m(m: &Mundo, n: usize) -> usize {
        m.chamadas.iter().filter(|c| c.0 == n).count()
    }

    #[test]
    fn cura_e_respawn_do_servidor_sobem_a_vida_e_nunca_descem() {
        use crate::combat::Vitals;
        let (mut p, mut m) = vitima(130, 0.0);
        evento(&mut p, hit(100));
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 65);
        // o mesmo valor de novo (Vitals repetido): nada
        let n = so_m(&m, SET_ENTITY_HEALTH);
        p.vitals_meus(&Vitals { health: 100, ..Default::default() });
        p.tick(&mut m, &[]);
        assert_eq!(so_m(&m, SET_ENTITY_HEALTH), n);
        // premio de kill: o servidor sobe para 150
        p.vitals_meus(&Vitals { health: 150, ..Default::default() });
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 98, "150/200 de 130");
        // queda no jogo (o servidor nao sabe): a vida do jogo NAO volta sozinha
        m.vida.insert(1, 40);
        p.vitals_meus(&Vitals { health: 150, ..Default::default() });
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 40);
        // cura e tiro logo depois: o tiro ganha
        p.vitals_meus(&Vitals { health: 200, ..Default::default() });
        evento(&mut p, hit(175));
        p.tick(&mut m, &[]);
        assert!(m.vida[&1] <= 114, "nao cura acima do servidor: {}", m.vida[&1]);
        // morte e respawn: espera o ped viver de novo
        evento(&mut p, crate::combat::ServerEvent::Death { victim: 4, killer: 9, weapon: 0, respawn_ms: 0 });
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 0);
        p.vitals_meus(&Vitals { health: 0, flags: crate::combat::VITALS_DEAD, ..Default::default() });
        p.vitals_meus(&Vitals { health: 200, ..Default::default() });
        p.agora_ms = 1000;
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 0, "morto no jogo: a cura espera");
        m.vida.insert(1, 30); // o respawn do jogo reviveu com pouca vida
        p.agora_ms = 2000;
        p.tick(&mut m, &[]);
        assert_eq!(m.vida[&1], 130, "{:?}", p.log);
        // sem combate_dano nada disso acontece
        let mut p = Plano::novo(Config { ler: true, ..Config::default() });
        let mut m = Mundo { max: 130, ..Mundo::default() };
        p.vitals_meus(&Vitals { health: 100, ..Default::default() });
        p.vitals_meus(&Vitals { health: 200, ..Default::default() });
        p.tick(&mut m, &[]);
        assert_eq!(so_m(&m, SET_ENTITY_HEALTH), 0);
    }

    #[test]
    fn celula_da_arma() {
        assert_eq!(celula_arma(Some(0x5DD5_E66D)), 0x5DD5_E66D);
        assert_eq!(celula_arma(Some(0)), 0xFFFF_FFFF, "0 e uma arma de verdade para o jogo: usa o padrao");
        assert_eq!(celula_arma(Some(crate::combat::WEAPON_UNKNOWN)), 0xFFFF_FFFF);
        assert_eq!(celula_arma(None), 0xFFFF_FFFF);
        assert_eq!(celula_arma(Some(0x1234_5678)), 0xFFFF_FFFF, "fora do catalogo do GTA VI: padrao");
        assert_eq!(celula_arma(Some(crate::armas::DESARMADO)), crate::armas::DESARMADO as u64);
        assert!(Config { dano: true, vida_servidor: true, ..Config::default() }.usadas().contains(&SET_ENTITY_HEALTH));
        assert!(!Config { dano: true, ..Config::default() }.usadas().contains(&SET_ENTITY_HEALTH), "sem a chave nova: como antes");
        let mut c = Config::default();
        assert!(!c.vida_servidor && !c.sem_ragdoll && !c.evento_fivem, "chaves novas desligadas por padrao");
        assert!(c.set("combate_vida_servidor", "1") && c.set("combate_boneco_sem_ragdoll", "1") && c.set("combate_evento_fivem", "1"));
        assert!(c.vida_servidor && c.sem_ragdoll && c.evento_fivem);
    }

    #[test]
    fn sem_combate_vida_servidor_o_dano_e_o_de_antes() {
        let mut m = Mundo { max: 200, escala_dano: -0.5, ..Mundo::default() };
        let mut p = Plano::novo(Config { ler: true, dano: true, ..Config::default() });
        p.tick(&mut m, &[]);
        p.vitals_meus(&crate::combat::Vitals { health: 200, ..Default::default() });
        evento(&mut p, hit(150));
        p.tick(&mut m, &[(9, (77, 78))]);
        let c = m.chamadas.iter().find(|c| c.0 == APPLY_DAMAGE_TO_PED).unwrap();
        assert_eq!(c.1, vec![1, 2, 25, 0xFFFF_FFFF, 0, 0, 0, 0xFFFF_FFFF], "celulas de antes: sem fonte, arma padrao");
        assert_eq!(m.vida[&1], 187, "sem correcao para a vida do servidor");
        assert_eq!(so_m(&m, SET_ENTITY_HEALTH), 0);
        p.vitals_meus(&crate::combat::Vitals { health: 200, ..Default::default() });
        p.tick(&mut m, &[]);
        assert_eq!(so_m(&m, SET_ENTITY_HEALTH), 0, "sem cura");
    }

    #[test]
    fn evento_do_fivem_para_hitmarker() {
        use crate::combat::ServerEvent as E;
        let a = evento_fivem(&E::Damage { victim: 7, attacker: 4, weapon: 0x5DD5_E66D, damage: 25, health: 0, armor: 0, zone: 1 }, 4).unwrap();
        let v: serde_json::Value = serde_json::from_str(&a).unwrap();
        assert_eq!(v[0], "CEventNetworkEntityDamage");
        let x = &v[1];
        assert_eq!((x[0].as_i64(), x[1].as_i64(), x[2].as_i64(), x[3].as_i64(), x[4].as_u64()), (Some(7), Some(4), Some(1), Some(25), Some(0x5DD5_E66D)));
        assert_eq!((x[5].as_i64(), x[6].as_u64()), (Some(1), Some(0x5DD5_E66D)), "layout do FiveM: fatal 6, arma 7");
        let b = evento_fivem(&E::Damage { victim: 4, attacker: 65535, weapon: 0, damage: 5, health: 90, armor: 0, zone: 0 }, 4).unwrap();
        assert!(b.contains("[4,0,0,5,0,"), "{b}");
        assert!(evento_fivem(&E::Damage { victim: 8, attacker: 9, weapon: 0, damage: 5, health: 1, armor: 0, zone: 0 }, 4).is_none());
        assert!(evento_fivem(&E::Death { victim: 4, killer: 9, weapon: 0, respawn_ms: 0 }, 4).is_none());
    }

    fn rodar_teste(p: &mut Plano, m: &mut Mundo, bonecos: &[(u16, Entity)], ate_ms: u64) {
        let mut t = 0;
        while t <= ate_ms {
            p.agora_ms = t;
            p.tick(m, bonecos);
            t += 100;
        }
    }

    #[test]
    fn pvpteste_vida_mede_o_boneco_e_nao_mexe_no_jogador() {
        let mut m = Mundo { max: 1000, ..Mundo::default() };
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Vida);
        rodar_teste(&mut p, &mut m, &[(u16::MAX, (9, 9))], 30_000);
        let l = p.log.join("\n");
        assert!(l.contains("=== inicio (Vida)") && l.contains("=== fim (Vida)"), "{l}");
        assert!(l.contains("jogador local: vida 1000 / max 1000"), "{l}");
        assert!(l.contains("[set 1/2 do max]") && l.contains("pedido 500, antes 750, depois 500"), "{l}");
        assert!(l.contains("RESUMO SET_ENTITY_HEALTH no boneco: ABSOLUTO"), "{l}");
        assert!(l.contains("RESUMO APPLY_DAMAGE_TO_PED dano 10: vida 1000 -> 990 (tirou 10, 1.00x"), "{l}");
        assert!(l.contains("camera rot ordem 0") && l.contains("ordem 2"), "{l}");
        assert!(l.contains("colete 50.0"), "{l}");
        // so o boneco recebe escrita
        for (n, c) in &m.chamadas {
            if matches!(*n, SET_ENTITY_HEALTH | APPLY_DAMAGE_TO_PED | SET_PED_ARMOUR) {
                assert_eq!(c[0], 9, "escreveu no ped errado: {n}");
            }
        }
        assert_eq!(m.vida[&9], 1000, "o boneco termina com a vida cheia");
        assert!(p.teste.is_none());
    }

    #[test]
    fn pvpteste_sem_chave_ou_sem_boneco() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config::default());
        p.pedido_teste = Some(ModoTeste::Vida);
        p.tick(&mut m, &[]);
        assert!(p.log.iter().any(|l| l.contains("combate_teste = 0")));
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Vida);
        rodar_teste(&mut p, &mut m, &[], 25_000);
        assert!(p.log.iter().any(|l| l.contains("nenhum boneco apareceu")), "{:?}", p.log);
        assert!(!m.chamadas.iter().any(|c| matches!(c.0, SET_ENTITY_HEALTH | APPLY_DAMAGE_TO_PED)));
    }

    #[test]
    fn pvpteste_aguenta_uma_leitura_vazia_mas_cancela_se_o_boneco_some() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Vida);
        let b = [(5u16, (9u64, 9u64))];
        p.agora_ms = 0;
        p.tick(&mut m, &b);
        p.agora_ms = 500;
        p.tick(&mut m, &[]);
        p.agora_ms = 600;
        p.tick(&mut m, &b);
        assert!(p.teste.is_some(), "uma leitura vazia nao cancela");
        p.agora_ms = 700;
        p.tick(&mut m, &[]);
        p.agora_ms = 3000;
        p.tick(&mut m, &[]);
        assert!(p.teste.is_none() && p.log.iter().any(|l| l.contains("o boneco sumiu")), "{:?}", p.log);
    }

    #[test]
    fn pvpteste_morte_deixa_a_vida_zero_e_pede_reload() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Morte);
        rodar_teste(&mut p, &mut m, &[(5, (9, 9))], 10_000);
        let l = p.log.join("\n");
        assert!(l.contains("[set 0]") && l.contains("IS_ENTITY_DEAD 1"), "{l}");
        assert_eq!(m.vida[&9], 0);
    }

    #[test]
    fn resumo_distingue_absoluto_de_soma() {
        let med = |rotulo, pedido, antes, depois| Medida { rotulo, dano: false, pedido, antes, depois, max: 1000 };
        let abs = [med("a", 500, 750, 500), med("b", 250, 500, 250)];
        assert!(resumir(&abs)[0].contains("ABSOLUTO"));
        let soma = [med("a", 100, 400, 500), med("b", 50, 500, 550)];
        assert!(resumir(&soma)[0].contains("SOMA"));
        let mix = [med("a", 100, 400, 500), med("b", 50, 500, 50)];
        assert!(resumir(&mix)[0].contains("INDEFINIDO"));
        let d = [Medida { rotulo: "dano 10", dano: true, pedido: 10, antes: 200, depois: 190, max: 200 }];
        assert!(resumir(&d)[0].contains("tirou 10, 1.00x"));
        assert!(resumir(&[]).is_empty());
        let z = [med("set 0", 0, 1, 0)];
        assert!(resumir(&z).iter().any(|l| l.contains("a vida lida depois foi 0")));
    }

    #[test]
    fn pvpteste_mira_acha_o_giro_da_camera_e_mede_o_pulso() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        m.coords.insert(1, [0.0, 0.0, 1.0]);
        m.coords.insert(30, [50.0, 40.0, 5.0]);
        m.cam = [0.0, -3.0, 2.0];
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Mira);
        p.agora_ms = 0;
        p.tick(&mut m, &[]);
        let padrao = Convencao::default();
        // a cada 120 ms a camera gira; o jogo "mira" numa entidade na direcao certa; a flag de tiro pulsa 40 ms a cada 480 ms
        let mut t = 0u64;
        let rots = [[0.1, 0.0, 0.3], [-0.2, 0.0, 1.5], [0.3, 0.0, -1.0], [0.0, 0.0, 2.5], [0.15, 0.0, -2.2], [0.05, 0.0, 0.9]];
        while t < 25_000 {
            t += 10;
            p.agora_ms = t;
            let k = (t / 480) as usize % rots.len();
            m.rot = rots[k];
            let d = crate::pvpraio::direcao(m.rot, &padrao).unwrap();
            m.coords.insert(30, [m.cam[0] + d[0] * 20.0, m.cam[1] + d[1] * 20.0, m.cam[2] + d[2] * 20.0]);
            m.mira = Some((30, 30));
            m.atirando = t % 480 < 40;
            p.tick_rapido(&mut m, &[]);
            if t % 100 == 0 {
                p.tick(&mut m, &[]);
            }
        }
        p.agora_ms = 25_100;
        p.tick(&mut m, &[]);
        let l = p.log.join("\n");
        assert!(l.contains("combate_cam = 2,0,1,1"), "{l}");
        assert!(l.contains("IS_PED_SHOOTING:") && l.contains("subidas"), "{l}");
        assert!(l.contains("=== fim (Mira)"), "{l}");
        assert!(p.acertos.is_empty(), "medir nao envia nada");
    }

    #[test]
    fn pvpteste_raio_loga_e_nao_envia() {
        let mut m = mundo_tiro();
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Raio);
        p.agora_ms = 0;
        p.tick(&mut m, &[(5, (9, 9))]);
        p.agora_ms = 1000;
        p.tick_rapido(&mut m, &[(5, (9, 9))]);
        assert!(p.acertos.is_empty());
        assert!(p.log.iter().any(|l| l.contains("acertou o jogador 5") && l.contains("nao vai ao servidor")), "{:?}", p.log);
    }

    #[test]
    fn pvpteste_relacao_avanca_e_para_na_que_deixa_mirar() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Relacao);
        let b = [(7u16, (9u64, 9u64))];
        // o "jogo" so devolve o boneco depois que a relacao 2 foi aplicada (janela 4 de 6)
        let mut t = 0u64;
        while t <= 60_000 {
            p.agora_ms = t;
            let aplicou2 = m.chamadas.iter().any(|(n, c)| *n == SET_RELATIONSHIP_BETWEEN_GROUPS && c[0] == 2);
            m.mira = aplicou2.then_some((9, 9));
            p.tick(&mut m, &b);
            t += 100;
        }
        let l = p.log.join("\n");
        let rels: Vec<u64> = m.chamadas.iter().filter(|(n, _)| *n == SET_RELATIONSHIP_BETWEEN_GROUPS).map(|(_, c)| c[0]).collect();
        assert_eq!(rels, vec![0, 0, 1, 1, 2, 2], "duas chamadas (dois sentidos) por relacao, parando na 2: {l}");
        assert!(l.contains("janela 1 de 6: controle") && l.contains("com a relacao 2; PARO aqui"), "{l}");
        assert!(l.contains("=== fim (Relacao)"), "{l}");
    }

    #[test]
    fn pvpteste_relacao_sem_sucesso_testa_0_a_4_e_encerra() {
        let mut m = Mundo { max: 200, ..Mundo::default() };
        let mut p = Plano::novo(Config { teste: true, ..Config::default() });
        p.pedido_teste = Some(ModoTeste::Relacao);
        rodar_teste(&mut p, &mut m, &[(7, (9, 9))], 70_000);
        let l = p.log.join("\n");
        let rels: Vec<u64> = m.chamadas.iter().filter(|(n, _)| *n == SET_RELATIONSHIP_BETWEEN_GROUPS).map(|(_, c)| c[0]).collect();
        assert_eq!(rels, vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4], "{l}");
        assert!(l.contains("nenhuma relacao 0..4") && l.contains("=== fim (Relacao)"), "{l}");
    }

    #[test]
    fn modo_do_teste_no_console() {
        assert_eq!(ModoTeste::parse("relacao"), Some(ModoTeste::Relacao));
        assert_eq!(ModoTeste::parse(""), Some(ModoTeste::Vida));
        assert_eq!(ModoTeste::parse("Morte"), Some(ModoTeste::Morte));
        assert_eq!(ModoTeste::parse("mira"), Some(ModoTeste::Mira));
        assert_eq!(ModoTeste::parse("raio"), Some(ModoTeste::Raio));
        assert_eq!(ModoTeste::parse("tudo"), None);
    }
}
