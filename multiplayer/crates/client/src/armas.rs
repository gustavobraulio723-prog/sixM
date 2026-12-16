//! Armas pelo servidor (estilo FiveM GiveWeaponToPed / RemoveAllPedWeapons / SetPedAmmo).
//! DESLIGADO por padrão (`armas = 1` no `sixm.ini` liga). Estado 2026-12-15: NADA disto rodou no jogo.
//!
//! Console: `N arma <nome|0xHASH> [municao]`, `N tirararmas`, `N armas` (arma na mão + armas que o
//! jogador tem), `N armas todas` (tabela de armas do jogo no log), `N municao <nome|0xHASH> <n>`.
//! Servidor (scripts): `TriggerClientEvent('__lv:arma', alvo, 'weapon_pistol', 100)`,
//! `('__lv:arma', alvo, 'tirar')`, `('__lv:arma', alvo, 'municao', 'weapon_pistol', 50)`.
//!
//! Medido NO ARQUIVO (exe SHA-256 e95020b2...8993, objdump, 2026-12-15):
//! - `_GIVE_WEAPON_TO_PED_WITH_OPTIONS` 0x04A87F20 -> 0x0192CE10 (ped, opções 48 bytes = células 2..7,
//!   célula 8 = qword por ponteiro, célula 9 = token de tipo). Ele faz: 0x0192DA80(&ped, &opções, &pedido)
//!   monta o pedido de arma (`WeaponAcquireRequest`); 0x0192D2A0(&tx, &ped, &inv, &copia) entrega ao
//!   inventário (0x02EE4C60 = WeaponTxSubmit); DEPOIS 0x0192D3C0 cria a tarefa do script com o token.
//!   O token é o índice de um TIPO do programa de script; o tipo da tarefa de arma não está no exe e a VISE
//!   viu o jogo cair com token de outro tipo ("no type check"). Por isso NÃO chamamos a native: chamamos
//!   as duas funções de dentro dela (montar + entregar), com a mesma trava das natives (0x0AAD44E0), e
//!   pulamos só a tarefa (que serve para o script saber quando acabou). Bytes conferidos na imagem viva.
//! - Opções (offset na struct de 48 bytes): +0x00..+0x0F não lidos; +0x10 u32 hash da arma (JOAAT de
//!   `weapon_xxx` em minúsculas; procurado na tabela 0x0A922FC0 por 0x00081790; 0 = recusado);
//!   +0x14 u32 hash de ITEM (se != 0 usa o catálogo de itens 0x0AAE38B8 no lugar da arma; usamos 0);
//!   +0x18 modo da munição 0..4 (tabela de saltos 0x067708B4): 0 = pente * (+0x1C), 1 = (+0x1C) balas,
//!   2 = valor de 0x0149E490 (não medido), 3 = munição infinita da arma (0x04AA08E0), 4 = pente infinito
//!   (0x04AA0800); +0x1C u32 quantidade; +0x20 u32 -> pedido+0x5C (não lido na entrega, usamos 0);
//!   +0x24 u32 -> pedido+0x70 = motivo (hash) passado ao criar o item; o exe usa 0x066532DD (= joaat
//!   "loadout", 0x0296C8B4) e 0x3B8F078A; +0x28 modo 0|1|2: 0 -> pedido+0x28 = (1, 1), 1 -> (1, 2),
//!   2 -> byte pedido+0x81 = 1 (sentido NÃO medido); +0x2C u32 -> pedido+0x7C = o que fazer sem espaço
//!   (VISE: 0 = recusa; 0x05D192E0 OnNoWeaponSpace solta/troca; o caller 0x01C42C03 usa 1).
//! - Pedido antes de montar (igual à native): zeros, u64 0xA1212100 em +0x78 (SLOTID_NONE).
//!   Cópia para a entrega: byte +0 e +0x28..+0x83 do pedido (o resto zerado; a native deixa lixo de pilha
//!   em +0x10..+0x27, que só é lido quando o byte +0 = 1, e ele nunca é escrito pela montagem).
//!   Aceito = id da transação != valor "inválido" global (u32 em 0x0AB3CD80), igual à native.
//! - Natives normais (células lidas no handler): GET_CURRENT_PED_WEAPON 0x04A82950 (ped, u32* saída,
//!   ponto 0 = mão, BOOL 0) -> BOOL; HAS_PED_GOT_WEAPON 0x04A881D0 (ped, hash, 0, BOOL 0) -> BOOL;
//!   _REMOVE_ALL_PED_WEAPONS_OF_CATEGORY 0x04A8BE80 (ped, int classe 1|2|3; VISE: classe de porte);
//!   GET_PED_AMMO_TYPE_FROM_WEAPON 0x04A84FB0 (ped, hash) -> hash da munição; GET_PED_AMMO_BY_TYPE
//!   0x04A84F50 (ped, munição) -> int; SET_PED_AMMO_BY_TYPE 0x04A90910 (ped, munição, int, motivo).
//! - Busca de chamadas 4 níveis (pdata) a partir de 0x0192DA80, 0x0192D2A0 e de cada impl acima: nenhuma
//!   chega a 0x00A54D90 / 0x04F61E80 / 0x04F61F00. (0x0192D3C0, a parte do token, chega: por isso pulada.)
//! - Lista de armas do jogo: tabela em [0x0A922FC0]: u32 contagem em +0x14, u32 offsets em [+0x18],
//!   entrada = [0x0AB83EC0] + offset, hash u32 em entrada+0x20 (o que 0x00081790 percorre).
//! - Nomes: só 9 hashes de `weapon_*` aparecem no exe (unarmed, melee_knife, fireextinguisher, petrolcan,
//!   minigun, snowball, thrown_poisonbottle, golfclub, lasso). Os outros nomes em `NOMES` são do GTA V,
//!   NÃO conferidos: se o hash não estiver na tabela do jogo o pedido é recusado (sem efeito).
//! NÃO medido: se a arma aparece na mão (equipar), limites de porte (VISE: 2 longas, 2 curtas, 1 classe 1).

use crate::blip::Nat;
use std::collections::VecDeque;

pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
/// Só conferido (o hash diz que o build é o medido); não é chamado.
pub const GIVE_WEAPON_TO_PED_WITH_OPTIONS: Nat =
    Nat { nome: "_GIVE_WEAPON_TO_PED_WITH_OPTIONS", hash: 0xF6B9_0B9A_3B4F_8493, rva: 0x04A8_7F20 };
pub const GET_CURRENT_PED_WEAPON: Nat = Nat { nome: "GET_CURRENT_PED_WEAPON", hash: 0x465F_E2AB_C578_1BB4, rva: 0x04A8_2950 };
pub const HAS_PED_GOT_WEAPON: Nat = Nat { nome: "HAS_PED_GOT_WEAPON", hash: 0x770B_D743_7213_4FD0, rva: 0x04A8_81D0 };
pub const REMOVE_ALL_OF_CATEGORY: Nat =
    Nat { nome: "_REMOVE_ALL_PED_WEAPONS_OF_CATEGORY", hash: 0xB6BD_7F77_6A5B_4AEC, rva: 0x04A8_BE80 };
pub const GET_PED_AMMO_TYPE_FROM_WEAPON: Nat =
    Nat { nome: "GET_PED_AMMO_TYPE_FROM_WEAPON", hash: 0xCD94_608B_8015_2C74, rva: 0x04A8_4FB0 };
pub const GET_PED_AMMO_BY_TYPE: Nat = Nat { nome: "GET_PED_AMMO_BY_TYPE", hash: 0xAA86_B93E_C62D_DFCE, rva: 0x04A8_4F50 };
pub const SET_PED_AMMO_BY_TYPE: Nat = Nat { nome: "SET_PED_AMMO_BY_TYPE", hash: 0xEE18_9281_A02E_1E0F, rva: 0x04A9_0910 };

/// Mesma native do `zerado.rs` (células e hash medidos lá): serve para pôr na mão uma arma que o jogador já tem.
pub const SET_CURRENT_PED_WEAPON: Nat = crate::zerado::SET_CURRENT_PED_WEAPON;

pub const TODAS: [Nat; 9] = [
    SET_CURRENT_PED_WEAPON,
    PLAYER_PED_ID,
    GIVE_WEAPON_TO_PED_WITH_OPTIONS,
    GET_CURRENT_PED_WEAPON,
    HAS_PED_GOT_WEAPON,
    REMOVE_ALL_OF_CATEGORY,
    GET_PED_AMMO_TYPE_FROM_WEAPON,
    GET_PED_AMMO_BY_TYPE,
    SET_PED_AMMO_BY_TYPE,
];

/// Funções internas usadas no lugar da native (ver topo). RVAs e bytes [file].
pub mod interno {
    pub const MONTAR: u32 = 0x0192_DA80;
    pub const ENVIAR: u32 = 0x0192_D2A0;
    pub const TRAVAR: u32 = 0x0000_4B40;
    pub const SOLTAR: u32 = 0x04D9_DAB0;
    /// Trava das natives (`lea rdi,[rip+..]` em toda native de arma).
    pub const TRAVA: u32 = 0x0AAD_44E0;
    /// u32 "id de transação inválido".
    pub const TX_INVALIDO: u32 = 0x0AB3_CD80;
    /// Tabela de armas: ponteiro para o gerente; base das entradas.
    pub const TABELA: u32 = 0x0A92_2FC0;
    pub const TABELA_BASE: u32 = 0x0AB8_3EC0;
    /// (rva, bytes) conferidos na imagem viva antes de qualquer chamada.
    pub const BYTES: [(u32, &[u8]); 7] = [
        // a native inteira até o `call 0x0192CE10` (trava, cópia das células)
        (
            0x04A8_7F20,
            &[
                0x56, 0x57, 0x48, 0x83, 0xEC, 0x68, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x5C, 0x48, 0x8D, 0x3D, 0xAA, 0xC5,
                0x04, 0x06, 0x48, 0x89, 0xF9, 0xE8, 0x02, 0xCC, 0x57, 0xFB, 0x48, 0x8B, 0x06, 0x48, 0x8D, 0x54, 0x24, 0x30, 0x48, 0x8D,
                0x4C, 0x24, 0x20, 0xC5, 0xFC, 0x10, 0x40, 0x10, 0xC5, 0xFC, 0x10, 0x48, 0x20, 0x44, 0x8B, 0x48, 0x48, 0x4C, 0x8B, 0x40,
                0x40, 0xC5, 0xFC, 0x11, 0x4A, 0x10, 0xC5, 0xFC, 0x11, 0x02, 0xC5, 0xF8, 0x10, 0x00, 0xC5, 0xF8, 0x29, 0x01, 0xC5, 0xF8,
                0x77, 0xE8, 0x9A, 0x4E, 0xEA, 0xFC,
            ],
        ),
        // dentro de 0x0192CE10: `call MONTAR` e `call ENVIAR`
        (0x0192_CEED, &[0xE8, 0x8E, 0x0B, 0x00, 0x00]),
        (0x0192_CF86, &[0xE8, 0x15, 0x03, 0x00, 0x00]),
        (MONTAR, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x28]),
        (ENVIAR, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xA8, 0x01, 0x00, 0x00, 0x48, 0x89, 0xCB, 0x48]),
        (TRAVAR, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x69, 0x1C, 0x48]),
        (SOLTAR, &[0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A, 0x49, 0xB8, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF]),
    ];
}

/// Motivo usado pelo próprio exe ao dar armas de um "loadout" (0x0296C8B4) = joaat("loadout").
pub const MOTIVO_PADRAO: u32 = 0x0665_32DD;
pub const SLOT_NENHUM: u32 = 0xA121_2100;
pub const DESARMADO: u32 = 0xA271_9263;

/// Nomes conhecidos. `true` = o hash aparece no exe; `false` = nome do GTA V, não conferido.
pub const NOMES: [(&str, bool); 72] = [
    ("weapon_unarmed", true),
    ("weapon_melee_knife", true),
    ("weapon_fireextinguisher", true),
    ("weapon_petrolcan", true),
    ("weapon_minigun", true),
    ("weapon_snowball", true),
    ("weapon_thrown_poisonbottle", true),
    ("weapon_golfclub", true),
    ("weapon_lasso", true),
    ("weapon_pistol", false),
    ("weapon_combatpistol", false),
    ("weapon_appistol", false),
    ("weapon_pistol50", false),
    ("weapon_snspistol", false),
    ("weapon_heavypistol", false),
    ("weapon_vintagepistol", false),
    ("weapon_revolver", false),
    ("weapon_doubleaction", false),
    ("weapon_pistol_mk2", false),
    ("weapon_stungun", false),
    ("weapon_flaregun", false),
    ("weapon_microsmg", false),
    ("weapon_smg", false),
    ("weapon_assaultsmg", false),
    ("weapon_combatpdw", false),
    ("weapon_machinepistol", false),
    ("weapon_minismg", false),
    ("weapon_mg", false),
    ("weapon_combatmg", false),
    ("weapon_gusenberg", false),
    ("weapon_assaultrifle", false),
    ("weapon_carbinerifle", false),
    ("weapon_advancedrifle", false),
    ("weapon_specialcarbine", false),
    ("weapon_bullpuprifle", false),
    ("weapon_compactrifle", false),
    ("weapon_militaryrifle", false),
    ("weapon_tacticalrifle", false),
    ("weapon_pumpshotgun", false),
    ("weapon_sawnoffshotgun", false),
    ("weapon_assaultshotgun", false),
    ("weapon_bullpupshotgun", false),
    ("weapon_heavyshotgun", false),
    ("weapon_dbshotgun", false),
    ("weapon_autoshotgun", false),
    ("weapon_sniperrifle", false),
    ("weapon_heavysniper", false),
    ("weapon_marksmanrifle", false),
    ("weapon_rpg", false),
    ("weapon_grenadelauncher", false),
    ("weapon_hominglauncher", false),
    ("weapon_grenade", false),
    ("weapon_stickybomb", false),
    ("weapon_smokegrenade", false),
    ("weapon_molotov", false),
    ("weapon_flare", false),
    ("weapon_knife", false),
    ("weapon_nightstick", false),
    ("weapon_hammer", false),
    ("weapon_bat", false),
    ("weapon_crowbar", false),
    ("weapon_bottle", false),
    ("weapon_dagger", false),
    ("weapon_hatchet", false),
    ("weapon_knuckle", false),
    ("weapon_machete", false),
    ("weapon_flashlight", false),
    ("weapon_switchblade", false),
    ("weapon_poolcue", false),
    ("weapon_wrench", false),
    ("weapon_battleaxe", false),
    ("weapon_ball", false),
];

/// Nome ou `0x` + hex -> hash. Nome sem `weapon_` ganha o prefixo (`pistol` = `weapon_pistol`).
pub fn arma(v: &str) -> Option<u32> {
    let v = v.trim().trim_matches('"');
    if let Some(h) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok().filter(|h| *h != 0);
    }
    if v.is_empty() || v.len() > 64 || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let nome = v.to_ascii_lowercase();
    Some(if nome.starts_with("weapon_") { crate::cru::joaat(&nome) } else { crate::cru::joaat(&format!("weapon_{nome}")) })
}

pub fn nome_da_arma(h: u32) -> String {
    match NOMES.iter().find(|(n, _)| crate::cru::joaat(n) == h) {
        Some((n, _)) => n.to_string(),
        None => format!("{h:#010x}"),
    }
}

/// Struct de 48 bytes das opções (ver topo). `municao` None = um pente (modo 0, x1), como o caller 0x0296C8C9.
pub fn opcoes(hash: u32, municao: Option<u32>, cfg: &Config) -> [u8; 48] {
    let mut o = [0u8; 48];
    let mut put = |off: usize, v: u32| o[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put(0x10, hash);
    put(0x14, 0);
    match municao {
        None => {
            put(0x18, 0);
            put(0x1C, 1);
        }
        Some(n) => {
            put(0x18, 1);
            put(0x1C, n);
        }
    }
    put(0x20, 0);
    put(0x24, cfg.motivo);
    put(0x28, cfg.modo);
    put(0x2C, cfg.sem_espaco);
    o
}

/// Pedido antes da montagem, como a native o deixa (0x0192CE2E..0x0192CEE2).
pub fn pedido_vazio() -> [u8; 0x100] {
    let mut p = [0u8; 0x100];
    p[0x78..0x80].copy_from_slice(&(SLOT_NENHUM as u64).to_le_bytes());
    p
}

/// Cópia entregue a 0x0192D2A0 (0x0192CF02..0x0192CF6B): byte 0, +0x28..+0x83.
pub fn copia_para_entrega(p: &[u8; 0x100]) -> [u8; 0x100] {
    let mut c = [0u8; 0x100];
    c[0] = p[0];
    c[0x28..0x83].copy_from_slice(&p[0x28..0x83]);
    c
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `armas = 1`. Sem isso nada aqui roda.
    pub ligado: bool,
    /// `arma_modo = 0|1|2` (opções +0x28; sentido não medido).
    pub modo: u32,
    /// `arma_sem_espaco = 0|1` (opções +0x2C; 0 = recusa quando não cabe).
    pub sem_espaco: u32,
    /// `arma_motivo = 0xHASH` (opções +0x24).
    pub motivo: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, modo: 0, sem_espaco: 0, motivo: MOTIVO_PADRAO }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let hex = |v: &str| u32::from_str_radix(v.trim_start_matches("0x").trim_start_matches("0X"), 16).ok();
        match k {
            "armas" => self.ligado = v == "1",
            "arma_modo" => match v.parse() {
                Ok(n @ 0..=2) => self.modo = n,
                _ => return false,
            },
            "arma_sem_espaco" => match v.parse() {
                Ok(n @ 0..=1) => self.sem_espaco = n,
                _ => return false,
            },
            "arma_motivo" => match hex(v) {
                Some(h) => self.motivo = h,
                None => return false,
            },
            _ => return false,
        }
        true
    }

    pub fn descrever(&self) -> String {
        format!("armas: ligado (modo {}, sem_espaco {}, motivo {:#010x})", self.modo, self.sem_espaco, self.motivo)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Dar { hash: u32, municao: Option<u32> },
    Tirar,
    Listar { todas: bool },
    Municao { hash: u32, n: u32 },
    /// `N arma mao <hash>`: põe na mão uma arma que o jogador já TEM (`SET_CURRENT_PED_WEAPON`, como o `zerado.rs`).
    Equipar { hash: u32 },
}

const MAX_MUNICAO: u32 = 9999;

/// Console: `arma`, `tirararmas`, `armas [todas]`, `municao`.
pub fn parse_cmd(nome: &str, a: &[&str]) -> Option<Pedido> {
    let n = |v: &str| v.parse::<u32>().ok().filter(|n| *n <= MAX_MUNICAO);
    match (nome, a) {
        ("arma", [m, h]) if m.eq_ignore_ascii_case("mao") => Some(Pedido::Equipar { hash: arma(h)? }),
        ("arma", [h]) => Some(Pedido::Dar { hash: arma(h)?, municao: None }),
        ("arma", [h, m]) => Some(Pedido::Dar { hash: arma(h)?, municao: Some(n(m)?) }),
        ("tirararmas", []) => Some(Pedido::Tirar),
        ("armas", []) => Some(Pedido::Listar { todas: false }),
        ("armas", [t]) if t.eq_ignore_ascii_case("todas") => Some(Pedido::Listar { todas: true }),
        ("municao", [h, m]) => Some(Pedido::Municao { hash: arma(h)?, n: n(m)? }),
        _ => None,
    }
}

/// `__lv:arma` ["nome"|"0xHASH"|hash, municao?] | ["tirar"] | ["municao", "nome", n].
pub fn parse_evento(nome: &str, args: &str) -> Option<Pedido> {
    if nome != "__lv:arma" {
        return None;
    }
    let inner = args.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    let p: Vec<&str> = inner.split(',').map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
    let texto = |v: &str| v.trim_matches('"').to_string();
    let hash = |v: &str| -> Option<u32> {
        if v.starts_with('"') {
            arma(&texto(v))
        } else {
            let f: f64 = v.parse().ok()?;
            (f > 0.0 && f <= u32::MAX as f64 && f.fract() == 0.0).then_some(f as u32)
        }
    };
    let n = |v: &str| -> Option<u32> {
        let f: f64 = v.parse().ok()?;
        (f >= 0.0 && f.fract() == 0.0 && f <= MAX_MUNICAO as f64).then_some(f as u32)
    };
    match p.as_slice() {
        [t] if texto(t).eq_ignore_ascii_case("tirar") => Some(Pedido::Tirar),
        [t, h, m] if texto(t).eq_ignore_ascii_case("municao") => Some(Pedido::Municao { hash: hash(h)?, n: n(m)? }),
        [h] => Some(Pedido::Dar { hash: hash(h)?, municao: None }),
        [h, m] => Some(Pedido::Dar { hash: hash(h)?, municao: Some(n(m)?) }),
        _ => None,
    }
}

pub trait Jogo {
    fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4];
    /// Monta e entrega o pedido de arma (funções de dentro da native). Ok(id da transação).
    fn dar(&mut self, ped: [u64; 2], opcoes: &[u8; 48]) -> Result<u32, String>;
    /// Hashes da tabela de armas do jogo.
    fn tabela(&mut self) -> Vec<u32>;
}

pub struct Armas {
    pub cfg: Config,
    fila: VecDeque<Pedido>,
    pub log: Vec<String>,
}

/// Classes de porte que `tirararmas` limpa (VISE: 1 = classe 1, 2 = curtas, 3 = longas).
pub const CLASSES: [u64; 3] = [1, 2, 3];

impl Armas {
    pub fn novo(cfg: Config) -> Armas {
        Armas { cfg, fila: VecDeque::new(), log: Vec::new() }
    }

    pub fn pedir(&mut self, p: Pedido) -> String {
        if self.fila.len() >= 16 {
            return "fila cheia (16)".into();
        }
        self.fila.push_back(p);
        "pedido na fila (ver linhas armas:)".into()
    }

    fn atual(j: &mut dyn Jogo, ped: [u64; 2]) -> Option<u32> {
        let mut saida = [0u32; 4];
        let r = j.chamar(GET_CURRENT_PED_WEAPON, &[ped[0], ped[1], saida.as_mut_ptr() as u64, 0, 0]);
        (r[0] & 0xFF != 0).then_some(saida[0])
    }

    fn municao_de(j: &mut dyn Jogo, ped: [u64; 2], hash: u32) -> Option<(u32, i32)> {
        let tipo = j.chamar(GET_PED_AMMO_TYPE_FROM_WEAPON, &[ped[0], ped[1], hash as u64])[0] as u32;
        if tipo == 0 {
            return None;
        }
        let n = j.chamar(GET_PED_AMMO_BY_TYPE, &[ped[0], ped[1], tipo as u64])[0] as i32;
        Some((tipo, n))
    }

    /// Um pedido por chamada (do gancho de scripts).
    pub fn tick(&mut self, j: &mut dyn Jogo) {
        let Some(p) = self.fila.pop_front() else { return };
        let me = j.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            self.log.push(format!("armas: sem jogador; {p:?} descartado"));
            return;
        }
        let ped = [me[0], me[1]];
        match p {
            Pedido::Dar { hash, municao } => {
                let o = opcoes(hash, municao, &self.cfg);
                let qtd = municao.map_or("1 pente".to_string(), |m| format!("{m} balas"));
                match j.dar(ped, &o) {
                    Ok(tx) => {
                        let tem = j.chamar(HAS_PED_GOT_WEAPON, &[ped[0], ped[1], hash as u64, 0, 0])[0] & 0xFF != 0;
                        self.log.push(format!(
                            "armas: {} ({qtd}): o jogo aceitou (transacao {tx:#x}); HAS_PED_GOT_WEAPON logo depois = {} (pode chegar no proximo quadro)",
                            nome_da_arma(hash),
                            tem as u8
                        ));
                    }
                    Err(e) => self.log.push(format!("armas: {} ({qtd}): RECUSADO: {e}", nome_da_arma(hash))),
                }
            }
            Pedido::Equipar { hash } => {
                let antes = Self::atual(j, ped);
                let tem = j.chamar(HAS_PED_GOT_WEAPON, &[ped[0], ped[1], hash as u64, 0, 0])[0] & 0xFF != 0;
                if !tem {
                    self.log.push(format!("armas: mao {}: o jogador NAO tem essa arma (HAS_PED_GOT_WEAPON 0); nada feito", nome_da_arma(hash)));
                } else {
                    j.chamar(SET_CURRENT_PED_WEAPON, &[ped[0], ped[1], hash as u64, 1, 0, 0, 0, 4]);
                    let depois = Self::atual(j, ped);
                    self.log.push(format!(
                        "armas: mao {}: na mao antes {} depois {} (a troca pode levar um quadro)",
                        nome_da_arma(hash),
                        antes.map_or("?".into(), nome_da_arma),
                        depois.map_or("?".into(), nome_da_arma)
                    ));
                }
            }
            Pedido::Tirar => {
                let antes = Self::atual(j, ped);
                for c in CLASSES {
                    j.chamar(REMOVE_ALL_OF_CATEGORY, &[ped[0], ped[1], c]);
                }
                let depois = Self::atual(j, ped);
                self.log.push(format!(
                    "armas: tirar (classes 1,2,3): na mao antes {} depois {}",
                    antes.map_or("?".into(), nome_da_arma),
                    depois.map_or("?".into(), nome_da_arma)
                ));
            }
            Pedido::Municao { hash, n } => match Self::municao_de(j, ped, hash) {
                Some((tipo, antes)) => {
                    j.chamar(SET_PED_AMMO_BY_TYPE, &[ped[0], ped[1], tipo as u64, n as u64, self.cfg.motivo as u64]);
                    let depois = j.chamar(GET_PED_AMMO_BY_TYPE, &[ped[0], ped[1], tipo as u64])[0] as i32;
                    self.log.push(format!("armas: municao {} (tipo {tipo:#010x}): {antes} -> {depois} (pedido {n})", nome_da_arma(hash)));
                }
                None => self.log.push(format!("armas: municao {}: o jogo nao deu tipo de municao (arma desconhecida?)", nome_da_arma(hash))),
            },
            Pedido::Listar { todas } => {
                let mao = Self::atual(j, ped);
                let tabela = j.tabela();
                let mut tem = Vec::new();
                for h in &tabela {
                    if *h != 0 && j.chamar(HAS_PED_GOT_WEAPON, &[ped[0], ped[1], *h as u64, 0, 0])[0] & 0xFF != 0 {
                        let m = Self::municao_de(j, ped, *h).map_or(String::new(), |(_, n)| format!(" ({n} balas)"));
                        tem.push(format!("{}{m}", nome_da_arma(*h)));
                    }
                }
                self.log.push(format!(
                    "armas: na mao {}; tem {} de {} da tabela: {}",
                    mao.map_or("?".into(), nome_da_arma),
                    tem.len(),
                    tabela.len(),
                    tem.join(", ")
                ));
                if todas {
                    for bloco in tabela.chunks(24) {
                        let v: Vec<String> = bloco.iter().map(|h| nome_da_arma(*h)).collect();
                        self.log.push(format!("armas: tabela: {}", v.join(" ")));
                    }
                }
            }
        }
    }
}

/// Lê a tabela de armas (ver topo). Limites para não ler lixo.
pub fn ler_tabela(mem: &dyn crate::mem::Mem, base: u64) -> Vec<u32> {
    let mut v = Vec::new();
    let Some(mgr) = mem.u64(base + interno::TABELA as u64).filter(|p| *p >= 0x10000) else { return v };
    let Some(pool) = mem.u64(base + interno::TABELA_BASE as u64).filter(|p| *p >= 0x10000) else { return v };
    let (Some(n), Some(offs)) = (mem.u32(mgr + 0x14), mem.u64(mgr + 0x18)) else { return v };
    if n == 0 || n > 4096 || offs < 0x10000 {
        return v;
    }
    for i in 0..n as u64 {
        let Some(off) = mem.u32(offs + i * 4) else { break };
        if off == 0 {
            continue;
        }
        if let Some(h) = mem.u32(pool + off as u64 + 0x20) {
            v.push(h);
        }
    }
    v
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use crate::mem::Mem;
    use crate::win::SelfMem;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<Armas>> = Mutex::new(None);

    struct Real {
        base: u64,
    }

    #[repr(C, align(32))]
    struct Alinhado<const N: usize>([u8; N]);

    impl Jogo for Real {
        fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido em `iniciar`; células lidas do handler no arquivo; thread de script.
            unsafe { hook::call_native(self.base, n.rva, cel) }
        }
        fn dar(&mut self, ped: [u64; 2], opcoes: &[u8; 48]) -> Result<u32, String> {
            use interno::*;
            let b = self.base;
            let invalido = SelfMem.u32(b + TX_INVALIDO as u64).ok_or("id invalido ilegivel")?;
            let ped = Alinhado::<16>({
                let mut x = [0u8; 16];
                x[..8].copy_from_slice(&ped[0].to_le_bytes());
                x[8..].copy_from_slice(&ped[1].to_le_bytes());
                x
            });
            let o = Alinhado::<48>(*opcoes);
            let mut pedido = Alinhado::<0x100>(pedido_vazio());
            type Trava = unsafe extern "win64" fn(u64);
            type Montar = unsafe extern "win64" fn(*const u8, *const u8, *mut u8) -> u8;
            type Enviar = unsafe extern "win64" fn(*mut u32, *const u8, *mut u32, *mut u8) -> u64;
            // SAFETY: bytes das 4 funções e dos call sites conferidos em `iniciar`; argumentos como a
            // native os monta (ver topo); buffers alinhados e maiores que o que as funções tocam; thread de script.
            unsafe {
                let travar: Trava = std::mem::transmute((b + TRAVAR as u64) as usize);
                let soltar: Trava = std::mem::transmute((b + SOLTAR as u64) as usize);
                let montar: Montar = std::mem::transmute((b + MONTAR as u64) as usize);
                let enviar: Enviar = std::mem::transmute((b + ENVIAR as u64) as usize);
                travar(b + TRAVA as u64);
                let ok = montar(ped.0.as_ptr(), o.0.as_ptr(), pedido.0.as_mut_ptr());
                let r = if ok == 0 {
                    Err("o jogo recusou montar (arma fora da tabela, ped sem inventario ou item invalido)".to_string())
                } else if pedido.0[0] != 0 {
                    Err("pedido com byte 0 != 0 (caminho nao medido); nada entregue".to_string())
                } else {
                    let mut copia = Alinhado::<0x100>(copia_para_entrega(&pedido.0));
                    let mut tx = invalido;
                    let mut inv = u32::MAX;
                    enviar(&mut tx, ped.0.as_ptr(), &mut inv, copia.0.as_mut_ptr());
                    if tx == invalido { Err(format!("o inventario recusou (sem espaco? inventario {inv:#x})")) } else { Ok(tx) }
                };
                soltar(b + TRAVA as u64);
                r
            }
        }
        fn tabela(&mut self) -> Vec<u32> {
            ler_tabela(&SelfMem, self.base)
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        if let Ok(mut e) = ESTADO.lock() {
            *e = None;
        }
        let mut linhas = vec![format!("{} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some(n) = TODAS.iter().find(|n| !crate::blip::conferir(mem, base, n)) {
            linhas.push(format!("armas: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        if let Some((rva, _)) = interno::BYTES.iter().find(|(rva, b)| mem.bytes(base + *rva as u64, b.len()).is_none_or(|x| x != *b)) {
            linhas.push(format!("armas: PARADO: os bytes em {rva:#010x} nao sao os medidos"));
            return (false, linhas);
        }
        let t = ler_tabela(mem, base);
        linhas.push(format!("armas: {} natives e 7 trechos conferidos; tabela de armas do jogo: {} (pode encher depois)", TODAS.len(), t.len()));
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Armas::novo(cfg.clone())),
            Err(_) => return (false, linhas),
        }
        // o servidor manda nas armas: o `zerado` não tira mais as armas no nascimento
        crate::zerado::liberar_armas(true);
        linhas.push("armas: zerado nao tira mais armas (servidor manda)".into());
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn pronto() -> bool {
        ESTADO.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn pedir(p: Pedido) -> String {
        match ESTADO.lock() {
            Ok(mut e) => match e.as_mut() {
                Some(a) => a.pedir(p),
                None => "armas parado".into(),
            },
            Err(_) => "trava".into(),
        }
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|a| std::mem::take(&mut a.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(a) = g.as_mut() else { return };
        a.tick(&mut Real { base });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[test]
    fn hashes_iguais_aos_do_exe() {
        // constantes que o exe compara (VISE 3.2 e nossa busca no arquivo)
        assert_eq!(arma("weapon_unarmed"), Some(DESARMADO));
        assert_eq!(arma("WEAPON_MINIGUN"), Some(0x42BF_8A85));
        assert_eq!(arma("minigun"), Some(0x42BF_8A85));
        assert_eq!(arma("weapon_melee_knife"), Some(0xDB21_AC8C));
        assert_eq!(arma("0x1B06D571"), Some(0x1B06_D571));
        assert_eq!(arma("pistol"), Some(0x1B06_D571));
        assert_eq!(crate::cru::joaat("loadout"), MOTIVO_PADRAO);
        assert_eq!(arma("0x0"), None);
        assert_eq!(arma("a b"), None);
        assert_eq!(nome_da_arma(0x42BF_8A85), "weapon_minigun");
        assert_eq!(nome_da_arma(1), "0x00000001");
        let mut vistos = std::collections::HashSet::new();
        assert!(NOMES.iter().all(|(n, _)| vistos.insert(crate::cru::joaat(n))));
    }

    #[test]
    fn struct_de_opcoes() {
        let c = Config::default();
        let o = opcoes(0x1B06_D571, Some(120), &c);
        let u = |off: usize| u32::from_le_bytes(o[off..off + 4].try_into().unwrap());
        assert!(o[..0x10].iter().all(|b| *b == 0));
        assert_eq!((u(0x10), u(0x14), u(0x18), u(0x1C)), (0x1B06_D571, 0, 1, 120));
        assert_eq!((u(0x20), u(0x24), u(0x28), u(0x2C)), (0, 0x0665_32DD, 0, 0));
        let o = opcoes(5, None, &Config { modo: 2, sem_espaco: 1, ..c });
        let u = |off: usize| u32::from_le_bytes(o[off..off + 4].try_into().unwrap());
        assert_eq!((u(0x18), u(0x1C), u(0x28), u(0x2C)), (0, 1, 2, 1));
    }

    #[test]
    fn pedido_e_copia() {
        let mut p = pedido_vazio();
        assert_eq!(&p[0x78..0x80], &[0x00, 0x21, 0x21, 0xA1, 0, 0, 0, 0]);
        p[0x10] = 7;
        p[0x28] = 1;
        p[0x82] = 9;
        p[0x83] = 8;
        let c = copia_para_entrega(&p);
        assert_eq!(c[0x10], 0, "fora da faixa copiada");
        assert_eq!((c[0x28], c[0x82], c[0x83]), (1, 9, 0));
        assert_eq!(&c[0x78..0x7C], &SLOT_NENHUM.to_le_bytes());
    }

    #[test]
    fn console_e_evento() {
        assert_eq!(parse_cmd("arma", &["pistol"]), Some(Pedido::Dar { hash: 0x1B06_D571, municao: None }));
        assert_eq!(parse_cmd("arma", &["0x42BF8A85", "500"]), Some(Pedido::Dar { hash: 0x42BF_8A85, municao: Some(500) }));
        assert_eq!(parse_cmd("arma", &["pistol", "x"]), None);
        assert_eq!(parse_cmd("arma", &["pistol", "100000"]), None);
        assert_eq!(parse_cmd("arma", &["mao", "0xC24E18BF"]), Some(Pedido::Equipar { hash: 0xC24E_18BF }));
        assert_eq!(parse_cmd("arma", &["mao"]), Some(Pedido::Dar { hash: arma("mao").unwrap_or(0), municao: None }).filter(|_| arma("mao").is_some()));
        assert_eq!(parse_cmd("tirararmas", &[]), Some(Pedido::Tirar));
        assert_eq!(parse_cmd("armas", &[]), Some(Pedido::Listar { todas: false }));
        assert_eq!(parse_cmd("armas", &["todas"]), Some(Pedido::Listar { todas: true }));
        assert_eq!(parse_cmd("municao", &["pistol", "50"]), Some(Pedido::Municao { hash: 0x1B06_D571, n: 50 }));
        assert_eq!(parse_evento("__lv:arma", r#"["weapon_pistol",100]"#), Some(Pedido::Dar { hash: 0x1B06_D571, municao: Some(100) }));
        assert_eq!(parse_evento("__lv:arma", r#"["0x42BF8A85"]"#), Some(Pedido::Dar { hash: 0x42BF_8A85, municao: None }));
        assert_eq!(parse_evento("__lv:arma", "[453432689]"), Some(Pedido::Dar { hash: 0x1B06_D571, municao: None }));
        assert_eq!(parse_evento("__lv:arma", r#"["tirar"]"#), Some(Pedido::Tirar));
        assert_eq!(parse_evento("__lv:arma", r#"["municao","pistol",30]"#), Some(Pedido::Municao { hash: 0x1B06_D571, n: 30 }));
        assert_eq!(parse_evento("__lv:arma", "[]"), None);
        assert_eq!(parse_evento("__lv:outro", r#"["pistol"]"#), None);
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(c.set("armas", "1") && c.ligado);
        assert!(c.set("arma_modo", "2") && c.modo == 2);
        assert!(!c.set("arma_modo", "3"));
        assert!(c.set("arma_sem_espaco", "1") && c.sem_espaco == 1);
        assert!(c.set("arma_motivo", "0x3B8F078A") && c.motivo == 0x3B8F_078A);
        assert!(!c.set("outra", "1"));
    }

    #[test]
    fn tabela_da_memoria() {
        let base = 0x7ff6_0000_0000u64;
        let (mgr, offs, pool) = (0x2_0000_0000u64, 0x2_1000_0000u64, 0x3_0000_0000u64);
        let mut m = FakeMem::default();
        m.put_u64(base + interno::TABELA as u64, mgr);
        m.put_u64(base + interno::TABELA_BASE as u64, pool);
        let mut h = vec![0u8; 0x20];
        h[0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
        h[0x18..0x20].copy_from_slice(&offs.to_le_bytes());
        m.put(mgr, h);
        let mut o = Vec::new();
        for x in [0x100u32, 0, 0x200] {
            o.extend_from_slice(&x.to_le_bytes());
        }
        m.put(offs, o);
        m.put(pool + 0x120, 0xAAu32.to_le_bytes().to_vec());
        m.put(pool + 0x220, 0xBBu32.to_le_bytes().to_vec());
        assert_eq!(ler_tabela(&m, base), vec![0xAA, 0xBB]);
        assert!(ler_tabela(&FakeMem::default(), base).is_empty());
    }

    #[derive(Default)]
    struct Falso {
        chamadas: Vec<(&'static str, Vec<u64>)>,
        dados: Vec<[u8; 48]>,
        recusar: bool,
    }

    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            self.chamadas.push((n.nome, cel.to_vec()));
            match n.nome {
                "PLAYER_PED_ID" => [0x11, 0x22, 0, 0],
                "HAS_PED_GOT_WEAPON" => [(cel[2] == 0xBB) as u64, 0, 0, 0],
                "GET_PED_AMMO_TYPE_FROM_WEAPON" => [0x77, 0, 0, 0],
                "GET_PED_AMMO_BY_TYPE" => [30, 0, 0, 0],
                _ => [0; 4],
            }
        }
        fn dar(&mut self, ped: [u64; 2], o: &[u8; 48]) -> Result<u32, String> {
            assert_eq!(ped, [0x11, 0x22]);
            self.dados.push(*o);
            if self.recusar { Err("nao".into()) } else { Ok(5) }
        }
        fn tabela(&mut self) -> Vec<u32> {
            vec![0xAA, 0xBB]
        }
    }

    #[test]
    fn equipar_so_com_a_arma_no_inventario() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso::default();
        a.pedir(Pedido::Equipar { hash: 0xCC });
        a.tick(&mut j);
        assert!(a.log.last().unwrap().contains("NAO tem"), "{:?}", a.log);
        assert!(!j.chamadas.iter().any(|(n, _)| *n == "SET_CURRENT_PED_WEAPON"));
        a.pedir(Pedido::Equipar { hash: 0xBB });
        a.tick(&mut j);
        let c = j.chamadas.iter().find(|(n, _)| *n == "SET_CURRENT_PED_WEAPON").unwrap();
        assert_eq!(c.1, vec![0x11, 0x22, 0xBB, 1, 0, 0, 0, 4]);
    }

    #[test]
    fn fluxo() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso::default();
        a.tick(&mut j);
        assert!(j.chamadas.is_empty(), "fila vazia nao chama nada");
        a.pedir(Pedido::Dar { hash: 0x1B06_D571, municao: Some(10) });
        a.tick(&mut j);
        assert_eq!(j.dados.len(), 1);
        assert!(a.log[0].contains("aceitou"), "{:?}", a.log);
        a.pedir(Pedido::Tirar);
        a.tick(&mut j);
        let tiradas: Vec<u64> = j.chamadas.iter().filter(|(n, _)| *n == "_REMOVE_ALL_PED_WEAPONS_OF_CATEGORY").map(|(_, c)| c[2]).collect();
        assert_eq!(tiradas, vec![1, 2, 3]);
        a.pedir(Pedido::Listar { todas: true });
        a.tick(&mut j);
        assert!(a.log.iter().any(|l| l.contains("tem 1 de 2") && l.contains("0x000000bb (30 balas)")), "{:?}", a.log);
        a.pedir(Pedido::Municao { hash: 0xBB, n: 99 });
        a.tick(&mut j);
        let set = j.chamadas.iter().find(|(n, _)| *n == "SET_PED_AMMO_BY_TYPE").unwrap();
        assert_eq!(set.1, vec![0x11, 0x22, 0x77, 99, MOTIVO_PADRAO as u64]);
        j.recusar = true;
        a.pedir(Pedido::Dar { hash: 1, municao: None });
        a.tick(&mut j);
        assert!(a.log.last().unwrap().contains("RECUSADO"));
        for _ in 0..16 {
            a.pedir(Pedido::Tirar);
        }
        assert_eq!(a.pedir(Pedido::Tirar), "fila cheia (16)");
    }
}
