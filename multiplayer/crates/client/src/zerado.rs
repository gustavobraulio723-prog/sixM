//! `zerado = 1`: personagem "zerado" estilo FiveM a cada nascimento/renascimento do jogador local.
//! Desligado por padrão. Recarrega com `N reload` (como os outros módulos do gancho).
//!
//! Estado 2026-12-15: NADA disto rodou no jogo. Medido no arquivo `game_scarlett_master.exe`
//! (SHA-256 e95020b2...8993, capstone). Cada handler grava o próprio hash (`mov rcx, imm64`); o
//! cliente confere na imagem viva antes de ligar (`blip::conferir`). Busca de chamadas diretas
//! 4 níveis a partir de CADA handler abaixo: nenhuma chega em 0x00A54D90 / 0x04F61E80 / 0x04F61F00.
//!
//! [file] Células lidas no handler (cel = 8 bytes, Ped/Entity = 2 células):
//! - WEAPON::_REMOVE_PED_WEAPONS_OF_TYPE 0x04A8C060: (Ped c0 c1, int tipo c2). Núcleo 0x02EE6AD0 anda no
//!   inventário e tira (motivo fixo 0x8F86DE4F) cada item cujo `info+0x30 == tipo`, pulando itens com a
//!   marca +0x18 bit0. NÃO existe REMOVE_ALL_PED_WEAPONS neste jogo; _REMOVE_ALL_PED_WEAPONS_OF_CATEGORY
//!   (0x04A8BE80, núcleo 0x02EE6D30) é a mesma volta sem pular — não usada. Valores de `tipo` que os
//!   scripts passam: 1, 2, 3 (vi-natives); outros valores não medidos (comparação exata: valor que não
//!   existe não tira nada).
//! - WEAPON::SET_CURRENT_PED_WEAPON 0x04A8ECA0: 8 células (Ped c0 c1, Hash c2, BOOL c3, c4..c7).
//!   Mandamos (ped, 0x5595784F desarmado, 1, 0, 0, 0, 4) — desarmado e "4" vêm do vi-natives (medido no jogo por eles).
//! - WEAPON::GET_CURRENT_PED_WEAPON 0x04A82950: (Ped c0 c1, Hash* c2, int slot c3, BOOL c4) -> BOOL.
//! - PLAYER::IS_SPECIAL_ABILITY_ACTIVE 0x045038E0: (Ped, int slot) -> BOOL.
//! - PLAYER::_SPECIAL_ABILITY_DEACTIVATE 0x04509250: (Ped, int slot, BOOL).
//! - PLAYER::_SET_PLAYER_SPECIAL_ABILITY_METER 0x04508320: (Ped, int slot c2, float c3 via vmovss [+0x18]).
//! - STREAMING::IS_PLAYER_SWITCH_IN_PROGRESS 0x0445FE00: () -> BOOL. STOP_PLAYER_SWITCH 0x04464E70: ()
//!   (só age quando 0x051ED070() é verdadeiro — os scripts sempre chamam dentro do IS_..._IN_PROGRESS).
//! - PLAYER::_GET_PLAYER_CHARACTER_SWAP_ACTIVE 0x03E86CF0: () -> BOOL (byte global; só log).
//! - ENTITY::IS_ENTITY_DEAD 0x03C0DDB0, GET_ENTITY_MAX_HEALTH, SET_ENTITY_HEALTH: como `dev.rs`/`pvp.rs`.
//! - PED::CLEAR_PED_BLOOD_DAMAGE 0x04BC7CA0, CLEAR_PED_WETNESS 0x04BC8650: (Ped).
//! - PLAYER::CLEAR_PLAYER_WANTED_LEVEL 0x03E83400: (Ped) — já roda no jogo pelo `cru`.
//! - PAD::DISABLE_CONTROL_ACTION 0x04BC94F0: (0, Hash, BOOL), como o `cru_controles`.
//!   [file] pares (hash, valor) da tabela de enum do próprio exe (rage__InputType):
//!   INPUT_CHARACTER_WHEEL 0x799A5B50=40 (off 0x618D9D0), INPUT_SWITCH_CHARACTER 0xA081CCED=41 (0x618D9DC),
//!   INPUT_SPECIAL_ABILITY 0x6ED1217C=59 (0x618DAB4), INPUT_SPECIAL_ABILITY_ACTION 0x6481AF93=60 (0x618DAC0),
//!   INPUT_SPECIAL_ABILITY_PC 0xDDB90CF0=374 (0x618E978). NÃO medido: qual tecla do PC/VODKA é cada uma.
//!
//! Dinheiro da história (mapa: banco + carteira): NÃO feito. Carteira = item Cash 0x7C407083 do inventário
//! (vi-natives); mudar exige transações do inventário com structs não medidas por nós e GRAVA no save
//! (apagaria o dinheiro do save do dono). Não há nativa de esconder esse texto do mapa. Caminho seguro:
//! save base de jogo novo (`save_base`, docs/entrar-sem-save.md).
//! Teto da carteira do jogo: $20.000 por personagem; acima disso as lojas do jogo recusam compras (Kerosene, visto no
//! jogo: `research/cash/NOTES.md:92-98`, `src/kerosene.h:196` kWalletCap = 20000). Hoje NADA no multiSIX nem no
//! base-rp escreve na carteira do jogo: o dinheiro do RP fica no servidor (rp-base `server/core.lua`). Se um dia
//! espelharmos a carteira do servidor no jogo, o valor passa por `carteira_para_o_jogo` (nunca acima do teto).
//!
//! Gancho para o módulo de armas (`armas.rs`, outro agente): `liberar_armas(true)` faz o zerado parar de
//! tirar armas (o servidor passa a mandar nelas). Padrão: false.

use crate::blip::Nat;

/// Teto da carteira do jogo (ver topo).
pub const CARTEIRA_TETO_JOGO: u32 = 20_000;

/// Valor do servidor -> valor que pode ir para a carteira do jogo: 0..=20.000.
pub fn carteira_para_o_jogo(v: i64) -> u32 {
    v.clamp(0, CARTEIRA_TETO_JOGO as i64) as u32
}
use std::sync::atomic::{AtomicBool, Ordering};

pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const IS_ENTITY_DEAD: Nat = Nat { nome: "IS_ENTITY_DEAD", hash: 0x18AF_B445_82A4_E077, rva: 0x03C0_DDB0 };
pub const GET_ENTITY_MAX_HEALTH: Nat = Nat { nome: "GET_ENTITY_MAX_HEALTH", hash: 0x92E8_F3C3_EA28_A89F, rva: 0x03C0_A3E0 };
pub const SET_ENTITY_HEALTH: Nat = Nat { nome: "SET_ENTITY_HEALTH", hash: 0x7420_54EA_53D8_9812, rva: 0x03C1_3BE0 };
pub const REMOVE_PED_WEAPONS_OF_TYPE: Nat = Nat { nome: "_REMOVE_PED_WEAPONS_OF_TYPE", hash: 0xEA2B_B989_24C1_1E6C, rva: 0x04A8_C060 };
pub const SET_CURRENT_PED_WEAPON: Nat = Nat { nome: "SET_CURRENT_PED_WEAPON", hash: 0xAB68_83F3_5209_6D4D, rva: 0x04A8_ECA0 };
pub const GET_CURRENT_PED_WEAPON: Nat = Nat { nome: "GET_CURRENT_PED_WEAPON", hash: 0x465F_E2AB_C578_1BB4, rva: 0x04A8_2950 };
pub const IS_SPECIAL_ABILITY_ACTIVE: Nat = Nat { nome: "IS_SPECIAL_ABILITY_ACTIVE", hash: 0x8256_9A0F_4E9D_DC34, rva: 0x0450_38E0 };
pub const SPECIAL_ABILITY_DEACTIVATE: Nat = Nat { nome: "_SPECIAL_ABILITY_DEACTIVATE", hash: 0x10FE_878A_519C_8447, rva: 0x0450_9250 };
pub const SET_SPECIAL_ABILITY_METER: Nat = Nat { nome: "_SET_PLAYER_SPECIAL_ABILITY_METER", hash: 0x74C5_D2DA_F356_C98E, rva: 0x0450_8320 };
pub const IS_PLAYER_SWITCH_IN_PROGRESS: Nat = Nat { nome: "IS_PLAYER_SWITCH_IN_PROGRESS", hash: 0xAD68_86E2_12DF_34E0, rva: 0x0445_FE00 };
pub const STOP_PLAYER_SWITCH: Nat = Nat { nome: "STOP_PLAYER_SWITCH", hash: 0xF965_36DD_12A0_B022, rva: 0x0446_4E70 };
pub const CHARACTER_SWAP_ACTIVE: Nat = Nat { nome: "_GET_PLAYER_CHARACTER_SWAP_ACTIVE", hash: 0xDDDB_538E_4C47_4272, rva: 0x03E8_6CF0 };
pub const CLEAR_PED_BLOOD_DAMAGE: Nat = Nat { nome: "CLEAR_PED_BLOOD_DAMAGE", hash: 0x5A5B_A7E8_701D_D98A, rva: 0x04BC_7CA0 };
pub const CLEAR_PED_WETNESS: Nat = Nat { nome: "CLEAR_PED_WETNESS", hash: 0x255B_C181_638D_F889, rva: 0x04BC_8650 };
pub const CLEAR_PLAYER_WANTED_LEVEL: Nat = Nat { nome: "CLEAR_PLAYER_WANTED_LEVEL", hash: 0x6D73_8559_B1B4_6693, rva: 0x03E8_3400 };
pub const DISABLE_CONTROL_ACTION: Nat = Nat { nome: "DISABLE_CONTROL_ACTION", hash: 0xF863_0943_0166_4992, rva: 0x04BC_94F0 };
/// [file] handler 0x03C17330 sem argumentos; busca 4 níveis sem 0x00A54D90/0x04F61E80/0x04F61F00.
pub const ANIMPOSTFX_STOP_ALL: Nat = Nat { nome: "ANIMPOSTFX_STOP_ALL", hash: 0xB39B_02DE_99A9_F5F2, rva: 0x03C1_7330 };

pub const TODAS: [Nat; 18] = [
    PLAYER_PED_ID,
    IS_ENTITY_DEAD,
    GET_ENTITY_MAX_HEALTH,
    SET_ENTITY_HEALTH,
    REMOVE_PED_WEAPONS_OF_TYPE,
    SET_CURRENT_PED_WEAPON,
    GET_CURRENT_PED_WEAPON,
    IS_SPECIAL_ABILITY_ACTIVE,
    SPECIAL_ABILITY_DEACTIVATE,
    SET_SPECIAL_ABILITY_METER,
    IS_PLAYER_SWITCH_IN_PROGRESS,
    STOP_PLAYER_SWITCH,
    CHARACTER_SWAP_ACTIVE,
    CLEAR_PED_BLOOD_DAMAGE,
    CLEAR_PED_WETNESS,
    CLEAR_PLAYER_WANTED_LEVEL,
    DISABLE_CONTROL_ACTION,
    ANIMPOSTFX_STOP_ALL,
];

pub const DESARMADO: u32 = 0x5595_784F;

/// Teclas da história bloqueadas por padrão (hashes conferidos na tabela de enum do exe, ver topo).
pub const CONTROLES: &[(&str, u32)] = &[
    // v186: INPUT_CHARACTER_WHEEL saiu da lista: bloquear ele travava a roda do TAB (armas) no PC.
    ("INPUT_SWITCH_CHARACTER", 0xA081_CCED),
    ("INPUT_SPECIAL_ABILITY", 0x6ED1_217C),
    ("INPUT_SPECIAL_ABILITY_ACTION", 0x6481_AF93),
    ("INPUT_SPECIAL_ABILITY_PC", 0xDDB9_0CF0),
];

/// Depois de nascer: zera em +0.5 s e repete em +2 s e +5 s (scripts da história podem dar coisas de volta).
pub const ZERAR_EM_MS: [u64; 3] = [500, 2000, 5000];
const LENTO_MS: u64 = 250;
const ARMAS_CADA_MS: u64 = 1000;

static ARMAS_LIBERADAS: AtomicBool = AtomicBool::new(false);

/// Gancho para `armas.rs`: true = o servidor manda nas armas, o zerado não tira mais nenhuma.
pub fn liberar_armas(sim: bool) {
    ARMAS_LIBERADAS.store(sim, Ordering::Release);
}

pub fn armas_liberadas() -> bool {
    ARMAS_LIBERADAS.load(Ordering::Acquire)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `zerado = 0|1`.
    pub ligado: bool,
    /// `zerado_armas = 0|1|2`: 1 = tira ao nascer; 2 = também a cada 1 s se estiver com arma na mão.
    pub armas: u8,
    /// `zerado_armas_tipos = 1, 2, 3`.
    pub tipos: Vec<u32>,
    /// `zerado_controles = 0|1` (lista `CONTROLES`) ou lista própria `INPUT_X, 0xHASH`.
    pub controles: Vec<u32>,
    /// `zerado_habilidade = 0|1`: desliga a habilidade especial e zera a barra.
    pub habilidade: bool,
    /// `zerado_troca = 0|1|2`: 1 = só log da troca de personagem; 2 = também STOP_PLAYER_SWITCH.
    pub troca: u8,
    /// `zerado_vida = 0|1`: vida cheia, sem sangue/molhado, sem procurado ao nascer.
    pub vida: bool,
    /// `zerado_efeitos = 0|1`: efeitos de tela da história desligados (ANIMPOSTFX_STOP_ALL a cada 1 s).
    pub efeitos: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            ligado: false,
            armas: 1,
            tipos: vec![1, 2, 3],
            controles: CONTROLES.iter().map(|c| c.1).collect(),
            habilidade: true,
            troca: 1,
            vida: true,
            efeitos: false,
        }
    }
}

fn lista_u32(v: &str, nomes: &[(&str, u32)]) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    for it in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let h = if let Some(hex) = it.strip_prefix("0x").or_else(|| it.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()?
        } else if let Ok(n) = it.parse::<u32>() {
            n
        } else {
            nomes.iter().find(|(n, _)| n.eq_ignore_ascii_case(it))?.1
        };
        if !out.contains(&h) && out.len() < 32 {
            out.push(h);
        }
    }
    Some(out)
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let v = v.trim();
        let b = |v: &str| match v {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        match k {
            "zerado" => match b(v) {
                Some(x) => self.ligado = x,
                None => return false,
            },
            "zerado_armas" => match v.parse::<u8>().ok().filter(|x| *x <= 2) {
                Some(x) => self.armas = x,
                None => return false,
            },
            "zerado_armas_tipos" => match lista_u32(v, &[]) {
                Some(x) => self.tipos = x,
                None => return false,
            },
            "zerado_controles" => match v {
                "0" => self.controles.clear(),
                "1" => self.controles = CONTROLES.iter().map(|c| c.1).collect(),
                _ => match lista_u32(v, CONTROLES).filter(|l| l.iter().all(|h| *h > 1)) {
                    Some(x) => self.controles = x,
                    None => return false,
                },
            },
            "zerado_habilidade" => match b(v) {
                Some(x) => self.habilidade = x,
                None => return false,
            },
            "zerado_troca" => match v.parse::<u8>().ok().filter(|x| *x <= 2) {
                Some(x) => self.troca = x,
                None => return false,
            },
            "zerado_vida" => match b(v) {
                Some(x) => self.vida = x,
                None => return false,
            },
            "zerado_efeitos" => match b(v) {
                Some(x) => self.efeitos = x,
                None => return false,
            },
            _ => return false,
        }
        true
    }

    pub fn descrever(&self) -> String {
        format!(
            "zerado: armas {} tipos {:?} controles {} habilidade {} troca {} vida {} efeitos {}",
            self.armas,
            self.tipos,
            self.controles.len(),
            self.habilidade as u8,
            self.troca,
            self.vida as u8,
            self.efeitos as u8
        )
    }
}

pub trait Jogo {
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
    /// GET_CURRENT_PED_WEAPON com buffer de saída nosso; None = a nativa devolveu false.
    fn arma_atual(&mut self, ped: [u64; 2]) -> Option<u32>;
}

pub struct Zerado {
    cfg: Config,
    ped: Option<[u64; 2]>,
    morto: bool,
    /// Momento do último nascimento visto e quantos dos `ZERAR_EM_MS` já rodaram.
    nasceu: Option<(u64, usize)>,
    prox_lento: u64,
    prox_armas: u64,
    prox_efeitos: u64,
    troca_ult: Option<(bool, bool)>,
    pub nascimentos: u32,
    pub log: Vec<String>,
}

fn f(v: f32) -> u64 {
    v.to_bits() as u64
}

impl Zerado {
    pub fn novo(cfg: Config) -> Zerado {
        Zerado { cfg, ped: None, morto: false, nasceu: None, prox_lento: 0, prox_armas: 0, prox_efeitos: 0, troca_ult: None, nascimentos: 0, log: Vec::new() }
    }

    /// `N zerar`: zera agora (e repete como num nascimento).
    pub fn forcar(&mut self, agora: u64) {
        self.nasceu = Some((agora.saturating_sub(ZERAR_EM_MS[0]), 0));
        self.log.push("zerado: pedido pelo console".into());
    }

    fn tirar_armas(&mut self, j: &mut dyn Jogo, p: [u64; 2], por: &str) {
        if armas_liberadas() || self.cfg.armas == 0 {
            return;
        }
        let antes = j.arma_atual(p);
        for t in self.cfg.tipos.clone() {
            j.chamar(REMOVE_PED_WEAPONS_OF_TYPE, &[p[0], p[1], t as u64]);
        }
        j.chamar(SET_CURRENT_PED_WEAPON, &[p[0], p[1], DESARMADO as u64, 1, 0, 0, 0, 4]);
        self.log.push(format!("zerado: armas tiradas ({por}); na mao antes {:x?}, tipos {:?}", antes, self.cfg.tipos));
    }

    fn zerar(&mut self, j: &mut dyn Jogo, p: [u64; 2], passo: usize) {
        self.tirar_armas(j, p, "nascer");
        if self.cfg.habilidade {
            j.chamar(SPECIAL_ABILITY_DEACTIVATE, &[p[0], p[1], 0, 0]);
            j.chamar(SET_SPECIAL_ABILITY_METER, &[p[0], p[1], 0, f(0.0)]);
        }
        if self.cfg.vida {
            let max = j.chamar(GET_ENTITY_MAX_HEALTH, &[p[0], p[1], 0])[0] as u32 as i32;
            if max > 0 && max < 100_000 {
                j.chamar(SET_ENTITY_HEALTH, &[p[0], p[1], max as u32 as u64, 0, 0, 0, 0]);
            }
            j.chamar(CLEAR_PED_BLOOD_DAMAGE, &[p[0], p[1]]);
            j.chamar(CLEAR_PED_WETNESS, &[p[0], p[1]]);
            j.chamar(CLEAR_PLAYER_WANTED_LEVEL, &[p[0], p[1]]);
            self.log.push(format!("zerado: vida {max} (max), sangue/molhado/procurado limpos (passo {})", passo + 1));
        }
    }

    pub fn tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        if !self.cfg.ligado {
            return;
        }
        // Teclas da história: todo tick (o bloqueio vale por quadro).
        for h in self.cfg.controles.clone() {
            j.chamar(DISABLE_CONTROL_ACTION, &[0, h as u64, 1]);
        }
        let r = j.chamar(PLAYER_PED_ID, &[]);
        let p = [r[0], r[1]];
        if p == [0, 0] {
            return;
        }
        let morto = j.chamar(IS_ENTITY_DEAD, &[p[0], p[1]])[0] as u8 != 0;
        let novo_ped = self.ped != Some(p);
        // morte instantânea (morte.rs): voltar da morte NÃO é nascer de novo; as armas de cada vida vêm do script do modo
        // (zerar aqui tiraria a AK/M4 que ele acabou de dar)
        if novo_ped || (self.morto && !morto && !crate::morte::ligada()) {
            self.nascimentos += 1;
            self.nasceu = Some((agora, 0));
            self.log.push(format!(
                "zerado: nascimento #{} ({}); zerando em {:?} ms",
                self.nascimentos,
                if novo_ped { "ped novo" } else { "voltou da morte" },
                ZERAR_EM_MS
            ));
        }
        self.ped = Some(p);
        self.morto = morto;
        if morto {
            return;
        }
        if let Some((t0, k)) = self.nasceu {
            if k < ZERAR_EM_MS.len() && agora >= t0 + ZERAR_EM_MS[k] {
                self.zerar(j, p, k);
                self.nasceu = if k + 1 < ZERAR_EM_MS.len() { Some((t0, k + 1)) } else { None };
            }
        }
        if agora >= self.prox_lento {
            self.prox_lento = agora + LENTO_MS;
            if self.cfg.habilidade && j.chamar(IS_SPECIAL_ABILITY_ACTIVE, &[p[0], p[1], 0])[0] as u8 != 0 {
                j.chamar(SPECIAL_ABILITY_DEACTIVATE, &[p[0], p[1], 0, 0]);
                j.chamar(SET_SPECIAL_ABILITY_METER, &[p[0], p[1], 0, f(0.0)]);
                self.log.push("zerado: habilidade especial estava ativa -> desligada, barra 0".into());
            }
            if self.cfg.troca >= 1 {
                let troca = j.chamar(IS_PLAYER_SWITCH_IN_PROGRESS, &[])[0] as u8 != 0;
                let swap = j.chamar(CHARACTER_SWAP_ACTIVE, &[])[0] as u8 != 0;
                if self.troca_ult != Some((troca, swap)) {
                    self.log.push(format!("zerado: troca de personagem em andamento {} / swap {}", troca as u8, swap as u8));
                    self.troca_ult = Some((troca, swap));
                }
                if troca && self.cfg.troca >= 2 {
                    j.chamar(STOP_PLAYER_SWITCH, &[]);
                    self.log.push("zerado: STOP_PLAYER_SWITCH".into());
                }
            }
        }
        if self.cfg.efeitos && agora >= self.prox_efeitos {
            if self.prox_efeitos == 0 {
                self.log.push("zerado: efeitos de tela: ANIMPOSTFX_STOP_ALL a cada 1 s".into());
            }
            self.prox_efeitos = agora + 1000;
            j.chamar(ANIMPOSTFX_STOP_ALL, &[]);
        }
        if self.cfg.armas >= 2 && agora >= self.prox_armas {
            self.prox_armas = agora + ARMAS_CADA_MS;
            if let Some(a) = j.arma_atual(p) {
                if a != DESARMADO && a != 0 {
                    self.tirar_armas(j, p, "arma na mao");
                }
            }
        }
    }
}

/// Roda do gancho do interpretador (como `dev::vivo`).
#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::AtomicU64;
    use std::sync::Mutex;
    use std::time::Instant;

    const INTERVALO_MS: u64 = 15;

    struct Vivo {
        z: Zerado,
        inicio: Instant,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);
    static FORCAR: AtomicBool = AtomicBool::new(false);

    struct Real {
        base: u64,
    }

    impl Jogo for Real {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido por `iniciar`; células como lidas no arquivo; thread de script.
            unsafe { hook::call_native(self.base, n.rva, c) }
        }
        fn arma_atual(&mut self, p: [u64; 2]) -> Option<u32> {
            let mut buf = [0u64; 2];
            let ptr = buf.as_mut_ptr() as u64;
            // SAFETY: c2 = ponteiro de saída (lido como qword no handler); buffer nosso de 16 bytes.
            let r = unsafe { hook::call_native(self.base, GET_CURRENT_PED_WEAPON.rva, &[p[0], p[1], ptr, 0, 0]) };
            (r[0] as u8 != 0).then_some(buf[0] as u32)
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        if let Ok(mut e) = ESTADO.lock() {
            *e = None;
        }
        let mut linhas = vec![format!("{} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some(n) = TODAS.iter().find(|n| !crate::blip::conferir(mem, base, n)) {
            linhas.push(format!("zerado: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { z: Zerado::novo(cfg.clone()), inicio: Instant::now() }),
            Err(_) => return (false, linhas),
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn pronto() -> bool {
        ESTADO.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn forcar() {
        FORCAR.store(true, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.z.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        if FORCAR.swap(false, Ordering::AcqRel) {
            v.z.forcar(agora);
        }
        v.z.tick(&mut Real { base }, agora);
        if v.z.log.len() > 256 {
            v.z.log.drain(..128);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carteira_do_jogo_nunca_passa_do_teto() {
        assert_eq!(carteira_para_o_jogo(-5), 0);
        assert_eq!(carteira_para_o_jogo(1500), 1500);
        assert_eq!(carteira_para_o_jogo(20_000), 20_000);
        assert_eq!(carteira_para_o_jogo(20_001), 20_000);
        assert_eq!(carteira_para_o_jogo(i64::MAX), 20_000);
    }

    struct Falso {
        chamadas: Vec<(&'static str, Vec<u64>)>,
        ped: [u64; 2],
        morto: bool,
        arma: u32,
        habilidade: bool,
    }

    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.chamadas.push((n.nome, c.to_vec()));
            match n.nome {
                "PLAYER_PED_ID" => [self.ped[0], self.ped[1], 0, 0],
                "IS_ENTITY_DEAD" => [self.morto as u64, 0, 0, 0],
                "GET_ENTITY_MAX_HEALTH" => [200, 0, 0, 0],
                "IS_SPECIAL_ABILITY_ACTIVE" => [self.habilidade as u64, 0, 0, 0],
                "SET_CURRENT_PED_WEAPON" => {
                    self.arma = DESARMADO;
                    [0; 4]
                }
                _ => [0; 4],
            }
        }
        fn arma_atual(&mut self, _p: [u64; 2]) -> Option<u32> {
            Some(self.arma)
        }
    }

    fn falso() -> Falso {
        Falso { chamadas: vec![], ped: [7, 9], morto: false, arma: 0x1234, habilidade: false }
    }

    fn conta(j: &Falso, n: &str) -> usize {
        j.chamadas.iter().filter(|c| c.0 == n).count()
    }

    #[test]
    fn tabela_unica_e_no_codigo() {
        for n in TODAS.iter() {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_eq!(TODAS.iter().filter(|m| m.hash == n.hash).count(), 1, "{}", n.nome);
        }
        assert_eq!(IS_ENTITY_DEAD.rva, crate::game::native::IS_ENTITY_DEAD);
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(!c.ligado && c.armas == 1 && c.controles.len() == 4);
        assert!(c.set("zerado", "1") && c.ligado);
        assert!(c.set("zerado_armas", "2") && c.armas == 2);
        assert!(!c.set("zerado_armas", "3"));
        assert!(c.set("zerado_armas_tipos", "1, 2, 3, 4") && c.tipos == vec![1, 2, 3, 4]);
        assert!(c.set("zerado_controles", "INPUT_SWITCH_CHARACTER, 0x6ED1217C") && c.controles == vec![0xA081_CCED, 0x6ED1_217C]);
        assert!(!c.set("zerado_controles", "INPUT_NADA"));
        assert!(c.set("zerado_controles", "0") && c.controles.is_empty());
        assert!(c.set("zerado_troca", "2") && c.troca == 2);
        assert!(!c.efeitos && c.set("zerado_efeitos", "1") && c.efeitos);
        assert!(!c.set("outra", "1"));
    }

    #[test]
    fn desligado_nao_chama_nada() {
        let mut z = Zerado::novo(Config::default());
        let mut j = falso();
        z.tick(&mut j, 0);
        assert!(j.chamadas.is_empty());
    }

    #[test]
    fn zera_ao_nascer_tres_vezes_e_ao_renascer() {
        let mut cfg = Config::default();
        cfg.ligado = true;
        let mut z = Zerado::novo(cfg);
        let mut j = falso();
        let mut t = 0;
        while t <= 6000 {
            z.tick(&mut j, t);
            t += 15;
        }
        assert_eq!(z.nascimentos, 1);
        assert_eq!(conta(&j, "SET_ENTITY_HEALTH"), 3);
        assert_eq!(conta(&j, "_REMOVE_PED_WEAPONS_OF_TYPE"), 9, "3 tipos x 3 vezes");
        let sw: Vec<_> = j.chamadas.iter().filter(|c| c.0 == "SET_CURRENT_PED_WEAPON").collect();
        assert_eq!(sw[0].1, vec![7, 9, DESARMADO as u64, 1, 0, 0, 0, 4]);
        // controles todo tick
        assert!(conta(&j, "DISABLE_CONTROL_ACTION") >= 4 * 400);
        // morre e volta: zera de novo
        j.morto = true;
        z.tick(&mut j, t);
        j.morto = false;
        let antes = conta(&j, "SET_ENTITY_HEALTH");
        for k in 0..100 {
            z.tick(&mut j, t + 15 + k * 15);
        }
        assert_eq!(z.nascimentos, 2);
        assert_eq!(conta(&j, "SET_ENTITY_HEALTH"), antes + 1);
        habilidade_ativa_desliga_e_armas_liberadas_pelo_servidor();
    }

    // Chamado pelo teste acima (usa o estático `ARMAS_LIBERADAS`; não pode rodar em paralelo).
    fn habilidade_ativa_desliga_e_armas_liberadas_pelo_servidor() {
        let mut cfg = Config::default();
        cfg.ligado = true;
        cfg.armas = 2;
        let mut z = Zerado::novo(cfg);
        let mut j = falso();
        j.habilidade = true;
        liberar_armas(true);
        for k in 0..500 {
            z.tick(&mut j, k * 15);
        }
        liberar_armas(false);
        assert!(conta(&j, "_SPECIAL_ABILITY_DEACTIVATE") > 3);
        assert_eq!(conta(&j, "_REMOVE_PED_WEAPONS_OF_TYPE"), 0, "servidor manda nas armas");
        // sem liberar: arma na mão com zerado_armas = 2 é tirada
        j.arma = 0x1234;
        z.tick(&mut j, 100_000);
        assert!(conta(&j, "_REMOVE_PED_WEAPONS_OF_TYPE") > 0);
    }
}
