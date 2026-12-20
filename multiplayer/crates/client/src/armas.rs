//! Armas pelo servidor (estilo FiveM GiveWeaponToPed / RemoveAllPedWeapons / SetPedAmmo).
//! DESLIGADO por padrão (`armas = 1` no `sixm.ini` liga). Estado 2026-12-17: NADA disto rodou no jogo.
//!
//! Console: `N arma <nome|0xHASH> [municao]`, `N tirararmas`, `N armas` (arma na mão + armas que o
//! jogador tem), `N armas todas` (catálogo conferido + tabela do jogo no log), `N municao <nome|0xHASH> <n>`.
//! Servidor (scripts): `TriggerClientEvent('__lv:arma', alvo, 'klose_k17', 100)`,
//! `('__lv:arma', alvo, 'tirar')`, `('__lv:arma', alvo, 'municao', 'klose_k17', 50)`, `('__lv:arma', alvo, 'listar')`.
//! Scripts de cliente (Lua, `scripts.rs`): SixmGiveWeapon / SixmRemoveAllWeapons / SixmSetWeaponAmmo / SixmGetWeapons /
//! SixmWeaponCatalog, e GiveWeaponToPed / RemoveAllPedWeapons / SetPedAmmo (só o próprio personagem).
//!
//! v140 (Kerosene, MIT, `/home/claude/acdevkit/kerosene`, `LICENSE-kerosene` nesta pasta):
//! - Nomes: catálogo real de 130 armas (`armas_catalogo.rs`, de `src/weapons_catalog.inc`). Nome aceito: o do
//!   catálogo ("Klose K17"), o mesmo em minúsculas com `_` ("klose_k17"), `0xHASH`, ou `weapon_xxx` (JOAAT; só os 9
//!   abaixo existem no exe). Antes de dar: IS_WEAPON_VALID (Kerosene `src/weapons.cpp:9-10`: "true for 0x5875B5DC").
//! - Última célula (opções +0x28 pouso, +0x2C sem espaço) — `research/weapons/NOTES.md:27-37`, `src/weapons.cpp:17-20`:
//!   pouso 0 = equipa se tem lugar; 1 = como pegar do chão: a arma velha daquele lugar CAI; 2 = guarda sem equipar
//!   (pula a checagem de lugar). Sem espaço: 0 recusa, 1 solta como pickup, 2 remove. Aqui: só pouso 0 ou 2 e sem
//!   espaço SEMPRE 0. Nunca 1 (nada cai no chão).
//! - Lugares no corpo: 2 longas, 2 curtas, 1 corpo a corpo, 1 de arremesso (`src/weapons.cpp:21-25`; aumentar os
//!   números do jogo não muda nada, visto no jogo 2026-12-05, `NOTES.md:42-49`). Pouso 0 num lugar cheio toca a
//!   animação "pega a nova, joga a velha" (`NOTES.md:44-49`). Por isso: lugar livre do tipo -> 0; cheio -> 2 (guarda).
//! - Tipo (Kerosene `NOTES.md:64-66`): grupo GROUP_MELEE -> corpo a corpo, GROUP_THROWN -> arremesso; senão classe de
//!   porte [[def+0x28]+0x10]+0x30 (3 longa, 2 curta, 1 corpo a corpo); sem classe, pelo grupo (PISTOL/REVOLVER curta,
//!   outros grupos de arma longa, o resto "outro" = sempre guardada). `def` = entrada da tabela 0x0A922FC0 cujo +0x20 é
//!   o hash: é o que 0x00081790 devolve (conferido no arquivo: rip -> 0x0A922FC0 e 0x0AB83EC0, `cmp [r9+0x20],esi`).
//! - No corpo = IS_PED_CARRYING_WEAPON (`NOTES.md:67`). Dar é assíncrono: um pouso 0 aceito conta como "a caminho"
//!   por 60 quadros (Kerosene espera 30), para dois pedidos seguidos não encherem o mesmo lugar.
//! - Natives novas (VISE `profiles/natives.1.0.2.1.json`; células `tools/data/vicehook-nativedb-1794606036.json`;
//!   `mov rcx, hash` conferido no exe 1794606036 e na imagem viva antes de usar): IS_WEAPON_VALID 0x04A8BA90 (hash) ->
//!   BOOL; GET_WEAPONTYPE_GROUP 0x04A87C60 (hash) -> hash do grupo; IS_PED_CARRYING_WEAPON 0x04A892B0 (ped 2 células,
//!   hash) -> BOOL.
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
//! NÃO medido por nós: se a arma aparece na mão (equipar); se SMG/pistola-metralhadora é classe 2 ou 3.

use crate::armas_catalogo::{CATALOGO, CATEGORIAS};
use crate::blip::Nat;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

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

pub const IS_WEAPON_VALID: Nat = Nat { nome: "IS_WEAPON_VALID", hash: 0xA30C_CB4C_6C83_8EE9, rva: 0x04A8_BA90 };
pub const GET_WEAPONTYPE_GROUP: Nat = Nat { nome: "GET_WEAPONTYPE_GROUP", hash: 0xAE66_00DA_1235_EB35, rva: 0x04A8_7C60 };
pub const IS_PED_CARRYING_WEAPON: Nat = Nat { nome: "IS_PED_CARRYING_WEAPON", hash: 0x2BD7_4AAD_0D65_E791, rva: 0x04A8_92B0 };

pub const TODAS: [Nat; 12] = [
    IS_WEAPON_VALID,
    GET_WEAPONTYPE_GROUP,
    IS_PED_CARRYING_WEAPON,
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

/// Os 9 nomes `weapon_*` cujo JOAAT aparece no exe (os outros nomes do GTA V foram tirados: não existem aqui).
pub const NOMES_EXE: [&str; 9] = [
    "weapon_unarmed",
    "weapon_melee_knife",
    "weapon_fireextinguisher",
    "weapon_petrolcan",
    "weapon_minigun",
    "weapon_snowball",
    "weapon_thrown_poisonbottle",
    "weapon_golfclub",
    "weapon_lasso",
];

/// Nome do catálogo -> id para scripts: minúsculas, o que não é letra/número vira um `_` ("Hawk & Little .38" ->
/// "hawk_little_38").
pub fn id_de(nome: &str) -> String {
    let mut s = String::new();
    for c in nome.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('_') {
            s.push('_');
        }
    }
    while s.ends_with('_') {
        s.pop();
    }
    s
}

/// Nome do catálogo, id (`klose_k17`) ou `0x` + hex -> hash. Fora do catálogo: `weapon_xxx` / `xxx` vira JOAAT de
/// `weapon_xxx` (o jogo decide com IS_WEAPON_VALID).
pub fn arma(v: &str) -> Option<u32> {
    // v190: memória das respostas (scripts perguntam a mesma arma milhares de vezes por tick: hud da ZTK)
    if let Some(r) = MEMO.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(v).copied()) {
        return r;
    }
    let r = arma_calc(v);
    if v.len() <= 96 {
        let mut m = MEMO.lock().unwrap_or_else(|e| e.into_inner());
        let t = m.get_or_insert_with(HashMap::new);
        if t.len() >= 8192 {
            t.clear();
        }
        t.insert(v.to_string(), r);
    }
    r
}

static MEMO: Mutex<Option<HashMap<String, Option<u32>>>> = Mutex::new(None);

fn arma_calc(v: &str) -> Option<u32> {
    let v = v.trim().trim_matches('"').trim();
    if let Some(h) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok().filter(|h| *h != 0);
    }
    if v.is_empty() || v.len() > 64 {
        return None;
    }
    let id = id_de(v);
    if let Some(c) = CATALOGO.iter().find(|c| c.nome.eq_ignore_ascii_case(v) || id_de(c.nome) == id) {
        return Some(c.hash);
    }
    if !v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let nome = v.to_ascii_lowercase();
    let j = if nome.starts_with("weapon_") { crate::cru::joaat(&nome) } else { crate::cru::joaat(&format!("weapon_{nome}")) };
    if CATALOGO.iter().any(|c| c.hash == j) || j == DESARMADO {
        return Some(j);
    }
    if let Some(h) = apelido(&nome) {
        return Some(h);
    }
    if let Some(h) = do_gta5(&nome) {
        return Some(h);
    }
    Some(j)
}

/// v182: nome de arma do GTA V (weapon_pistol, weapon_carbinerifle_mk2, skins de servidor como weapon_g36dragonwireflay)
/// -> a arma mais parecida do GTA VI (catálogo). As bases do FiveM só conhecem os nomes do GTA V.
/// v189: apelidos de arma vindos dos scripts (SixmWeaponAlias): "weapon_oni" -> arma base ("weapon_specialcarbine_mk2").
/// Bases do FiveM têm armas "addon" (skins) que no GTA V são outro modelo; aqui viram a arma do GTA VI da base.
/// Global (vale para todos os recursos). Limite de 4096 apelidos.
static APELIDOS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

fn chave_apelido(n: &str) -> String {
    let n = n.trim().to_ascii_lowercase();
    if n.starts_with("weapon_") { n } else { format!("weapon_{n}") }
}

fn apelido(nome: &str) -> Option<u32> {
    let m = APELIDOS.lock().unwrap_or_else(|e| e.into_inner());
    m.as_ref().and_then(|t| t.get(&chave_apelido(nome)).copied())
}

/// Grava "nome = base". false se a base não vira arma conhecida, ou se o nome é ruim.
pub fn apelidar(nome: &str, base: &str) -> bool {
    let n = nome.trim();
    if n.is_empty() || n.len() > 64 || !n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return false;
    }
    let k = chave_apelido(n);
    if chave_apelido(base) == k {
        return false;
    }
    let Some(h) = arma(base) else { return false };
    if !CATALOGO.iter().any(|c| c.hash == h) {
        return false;
    }
    let mut m = APELIDOS.lock().unwrap_or_else(|e| e.into_inner());
    let t = m.get_or_insert_with(HashMap::new);
    if t.len() >= 4096 && !t.contains_key(&k) {
        return false;
    }
    t.insert(k, h);
    drop(m);
    // um apelido novo muda respostas já guardadas
    if let Some(memo) = MEMO.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        memo.clear();
    }
    true
}

pub fn do_gta5(nome: &str) -> Option<u32> {
    let n = nome.strip_prefix("weapon_").unwrap_or(nome);
    // nomes que existem no exe do GTA VI (armas.rs testes): ficam como estão
    if n.is_empty() || n == "unarmed" || n.starts_with("slot_") || n.starts_with("melee_") || n == "minigun" {
        return None;
    }
    let tem = |k: &[&str]| k.iter().any(|x| n.contains(x));
    let pega = |vi: &str| CATALOGO.iter().find(|c| c.nome == vi).map(|c| c.hash);
    // ordem importa: os mais específicos primeiro
    let vi = if tem(&["knife", "machete", "machette", "dagger", "switchblade", "karambit", "faca"]) {
        "Combat Knife"
    } else if tem(&["taco"]) {
        "Baseball Bat"
    } else if tem(&["bat"]) && !tem(&["combat"]) {
        "Baseball Bat"
    } else if tem(&["revolver", "doubleaction", "navyrevolver"]) {
        "Duke Mustang .357"
    } else if tem(&["machinepistol", "minismg", "microsmg", "micro"]) {
        "Wortham W-10"
    } else if tem(&["appistol", "autopistol", "pi_ap"]) {
        "Klose K17 MCD"
    } else if tem(&["heavypistol", "pistol50", "deagle"]) {
        "Fairview Kalinga .50"
    } else if tem(&["combatpistol", "snspistol", "vintagepistol", "ceramicpistol"]) {
        "Girardi ES9"
    } else if tem(&["pistol", "glock", "five7", "fiveseven", "five"]) {
        "Klose K17"
    } else if tem(&["fuzil", "m16"]) {
        // v189: antes de "uzi"/"smg" ("fuzil" contém "uzi"); fuzil = rifle em português
        "Duke 556"
    } else if tem(&["shotgun", "sawnoff", "dbshotgun"]) {
        // v189: antes de "ump" ("pumpshotgun" contém "ump" e virava submetralhadora)
        "Fortune & Son Moreland 850"
    } else if tem(&["assaultsmg", "combatpdw", "pdw", "p90"]) {
        "AdB PD-90"
    } else if tem(&["tec9", "gusenberg"]) {
        "Wortham W-10"
    } else if tem(&["smg", "mp5", "ump", "vector", "uzi"]) {
        "Vom Feuer VF5"
    } else if tem(&["sniper", "marksman", "musket"]) {
        "Fairview FF-SR"
    } else if tem(&["mg", "minigun"]) && !tem(&["mtar"]) {
        "Goodwin LMG 6"
    } else if tem(&["bullpup"]) {
        "Hillinger Heathen"
    } else if tem(&["specialcarbine", "g36", "g3"]) {
        "Vom Feuer VF-G1"
    } else if tem(&["assaultrifle", "ak", "compactrifle"]) {
        "Kozlov KZ-59"
    } else if tem(&["tacticalrifle", "advancedrifle", "fnscar", "scar", "parafal", "fal", "battlerifle", "heavyrifle"]) {
        "AdB FRA"
    } else if tem(&["carbine", "rifle", "m4", "mtar", "ar15"]) {
        "Duke 556"
    } else {
        return None;
    };
    pega(vi)
}

pub fn nome_da_arma(h: u32) -> String {
    if let Some(c) = CATALOGO.iter().find(|c| c.hash == h) {
        return c.nome.to_string();
    }
    match NOMES_EXE.iter().find(|n| crate::cru::joaat(n) == h) {
        Some(n) => n.to_string(),
        None => format!("{h:#010x}"),
    }
}

/// Onde a arma fica no corpo (Kerosene `src/weapons.cpp:21-25`, `research/weapons/NOTES.md:64-66`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tipo {
    Longa,
    Curta,
    CorpoACorpo,
    Arremesso,
    /// ferramentas, aparelhos, desconhecidas: nunca equipadas por nós (pouso 2)
    Outro,
}

impl Tipo {
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Longa => "longa",
            Tipo::Curta => "curta",
            Tipo::CorpoACorpo => "corpo a corpo",
            Tipo::Arremesso => "arremesso",
            Tipo::Outro => "outro",
        }
    }
    /// Lugares no corpo. `None` = não ocupa lugar conhecido (guardada).
    pub fn limite(self) -> Option<usize> {
        match self {
            Tipo::Longa => Some(LIMITE_LONGAS),
            Tipo::Curta => Some(LIMITE_CURTAS),
            Tipo::CorpoACorpo => Some(LIMITE_CORPO_A_CORPO),
            Tipo::Arremesso => Some(LIMITE_ARREMESSO),
            Tipo::Outro => None,
        }
    }
}

pub const LIMITE_LONGAS: usize = 2;
pub const LIMITE_CURTAS: usize = 2;
pub const LIMITE_CORPO_A_CORPO: usize = 1;
pub const LIMITE_ARREMESSO: usize = 1;

/// Grupos de GET_WEAPONTYPE_GROUP = joaat("GROUP_<nome>") (Kerosene `src/weapons.cpp:53-57`, visto: Klose -> GROUP_PISTOL).
const GRUPOS_CURTA: [&str; 2] = ["GROUP_PISTOL", "GROUP_REVOLVER"];
const GRUPOS_LONGA: [&str; 7] = ["GROUP_SMG", "GROUP_RIFLE", "GROUP_REPEATER", "GROUP_MG", "GROUP_SHOTGUN", "GROUP_SNIPER", "GROUP_HEAVY"];

/// Grupo + classe de porte -> tipo, como o Kerosene (`NOTES.md:64-66`).
pub fn tipo_de(grupo: u32, classe: Option<u32>) -> Tipo {
    let j = crate::cru::joaat;
    if grupo == j("GROUP_MELEE") {
        return Tipo::CorpoACorpo;
    }
    if grupo == j("GROUP_THROWN") {
        return Tipo::Arremesso;
    }
    match classe {
        Some(3) => Tipo::Longa,
        Some(2) => Tipo::Curta,
        Some(1) => Tipo::CorpoACorpo,
        _ if GRUPOS_CURTA.iter().any(|g| j(g) == grupo) => Tipo::Curta,
        _ if GRUPOS_LONGA.iter().any(|g| j(g) == grupo) => Tipo::Longa,
        _ => Tipo::Outro,
    }
}

/// Pouso da última célula: 0 = equipar (só com lugar livre), 2 = guardar sem equipar. Nunca 1 (derruba a velha).
pub const POUSO_EQUIPAR: u32 = 0;
pub const POUSO_GUARDAR: u32 = 2;

/// `ocupados` = no corpo + a caminho, daquele tipo.
pub fn pouso(tipo: Tipo, ocupados: usize, cfg: &Config) -> u32 {
    if cfg.modo == POUSO_GUARDAR {
        return POUSO_GUARDAR;
    }
    match tipo.limite() {
        Some(l) if ocupados < l => POUSO_EQUIPAR,
        _ => POUSO_GUARDAR,
    }
}

/// Struct de 48 bytes das opções (ver topo). `municao` None = um pente (modo 0, x1), como o caller 0x0296C8C9.
/// +0x2C (sem espaço) é SEMPRE 0 = recusa: nunca solta a arma no chão.
pub fn opcoes(hash: u32, municao: Option<u32>, pouso: u32, cfg: &Config) -> [u8; 48] {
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
    put(0x28, if pouso == POUSO_GUARDAR { POUSO_GUARDAR } else { POUSO_EQUIPAR });
    put(0x2C, 0);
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
    /// `arma_modo = auto|0|2`: 0/auto = equipa se tem lugar daquele tipo, senão guarda; 2 = sempre guarda.
    /// 1 é recusado (derrubaria a arma velha no chão).
    pub modo: u32,
    /// `arma_motivo = 0xHASH` (opções +0x24).
    pub motivo: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, modo: POUSO_EQUIPAR, motivo: MOTIVO_PADRAO }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let hex = |v: &str| u32::from_str_radix(v.trim_start_matches("0x").trim_start_matches("0X"), 16).ok();
        match k {
            "armas" => self.ligado = v == "1",
            "arma_modo" => match v {
                "auto" | "0" => self.modo = POUSO_EQUIPAR,
                "2" => self.modo = POUSO_GUARDAR,
                _ => return false,
            },
            // compatível com o ini antigo: só 0 (recusa) é aceito; 1 soltaria a arma no chão
            "arma_sem_espaco" => return v == "0",
            "arma_motivo" => match hex(v) {
                Some(h) => self.motivo = h,
                None => return false,
            },
            _ => return false,
        }
        true
    }

    pub fn descrever(&self) -> String {
        let m = if self.modo == POUSO_GUARDAR { "sempre guarda (2)" } else { "equipa se tem lugar (0), senao guarda (2)" };
        format!("armas: ligado (pouso: {m}; nunca derruba; motivo {:#010x})", self.motivo)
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
    /// Só atualiza a foto que os scripts leem (`SixmGetWeapons`), sem linha no log.
    Atualizar,
    /// v190: arma na mão do BONECO de outro jogador (a arma que o servidor diz que ele tem na mão).
    BonecoArma { ped: (u64, u64), hash: u32 },
}

/// v190 (`boneco_arma` = 1): o boneco de cada jogador segura a mesma arma que o jogador tem na mão.
pub static BONECO_ARMA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// id do jogador -> arma na mão (do `Msg::Vitals` do servidor).
static ARMA_REMOTA: Mutex<Option<HashMap<u16, u32>>> = Mutex::new(None);

/// Thread principal: guarda a arma na mão de cada outro jogador (lista de vitals do servidor).
pub fn bonecos_vitals(me: u16, lista: &[(u16, crate::combat::Vitals)]) {
    if lista.is_empty() || !BONECO_ARMA.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let mut g = ARMA_REMOTA.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    for (id, v) in lista {
        if *id != me && v.weapon != crate::combat::WEAPON_UNKNOWN {
            m.insert(*id, v.weapon);
        }
    }
}

/// O que falta fazer nos bonecos: (boneco, arma) onde a arma pedida mudou desde a última vez.
/// `feitas`: boneco -> última arma posta nele (a lista é podada para os bonecos que ainda existem).
pub fn bonecos_pendentes(bonecos: &[(u16, (u64, u64))], feitas: &mut HashMap<(u64, u64), u32>) -> Vec<((u64, u64), u32)> {
    let quer: HashMap<u16, u32> = ARMA_REMOTA.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    feitas.retain(|e, _| bonecos.iter().any(|(_, b)| b == e));
    let mut out = Vec::new();
    for (id, ent) in bonecos {
        let Some(&h) = quer.get(id) else { continue };
        let h = if h == 0 { DESARMADO } else { h };
        if feitas.get(ent) != Some(&h) {
            feitas.insert(*ent, h);
            out.push((*ent, h));
        }
    }
    out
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

/// `__lv:arma` ["nome"|"0xHASH"|hash, municao?] | ["tirar"] | ["listar"] | ["municao", "nome", n].
pub fn parse_evento(nome: &str, args: &str) -> Option<Pedido> {
    if nome != "__lv:arma" {
        return None;
    }
    let inner = args.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    let p: Vec<&str> = inner.split(',').map(|t| t.trim()).filter(|t| !t.is_empty() && *t != "null").collect();
    let texto = |v: &str| v.trim_matches('"').to_string();
    let hash = |v: &str| -> Option<u32> {
        if v.starts_with('"') {
            arma(&texto(v))
        } else {
            let f: f64 = v.parse().ok()?;
            // FiveM manda hash com sinal (GetHashKey): -1 .. -2^31 vira o u32 de mesmo bit
            if f.fract() != 0.0 || f == 0.0 || f > u32::MAX as f64 || f < i32::MIN as f64 {
                return None;
            }
            Some(if f < 0.0 { f as i32 as u32 } else { f as u32 })
        }
    };
    let n = |v: &str| -> Option<u32> {
        let f: f64 = v.parse().ok()?;
        (f >= 0.0 && f.fract() == 0.0 && f <= MAX_MUNICAO as f64).then_some(f as u32)
    };
    match p.as_slice() {
        [t] if texto(t).eq_ignore_ascii_case("tirar") => Some(Pedido::Tirar),
        [t] if texto(t).eq_ignore_ascii_case("listar") => Some(Pedido::Listar { todas: false }),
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
    /// Classe de porte de cada hash achado na tabela (só leitura de memória).
    fn classes(&mut self, hashes: &[u32]) -> HashMap<u32, u32>;
}

/// Uma arma que o jogo aceitou (IS_WEAPON_VALID) e o tipo dela.
#[derive(Clone, Debug, PartialEq)]
pub struct Valida {
    pub hash: u32,
    pub tipo: Tipo,
}

/// O que os scripts leem (`SixmGetWeapons`): a última foto das armas do jogador.
#[derive(Clone, Debug, PartialEq)]
pub struct Foto {
    pub hash: u32,
    pub nome: String,
    pub id: String,
    pub tipo: Tipo,
    pub no_corpo: bool,
    pub na_mao: bool,
    pub balas: Option<i32>,
}

static FOTO: Mutex<Vec<Foto>> = Mutex::new(Vec::new());

pub fn foto() -> Vec<Foto> {
    FOTO.lock().map(|f| f.clone()).unwrap_or_default()
}

/// Quadros que um pouso 0 aceito conta como "a caminho" do corpo.
pub const A_CAMINHO_QUADROS: u32 = 60;

pub struct Armas {
    pub cfg: Config,
    fila: VecDeque<Pedido>,
    pub log: Vec<String>,
    validas: Option<Vec<Valida>>,
    recusadas: Vec<u32>,
    /// (hash, tipo, quadros restantes)
    a_caminho: Vec<(u32, Tipo, u32)>,
}

/// Classes de porte que `tirararmas` limpa (VISE: 1 = classe 1, 2 = curtas, 3 = longas).
pub const CLASSES: [u64; 3] = [1, 2, 3];

impl Armas {
    pub fn novo(cfg: Config) -> Armas {
        Armas { cfg, fila: VecDeque::new(), log: Vec::new(), validas: None, recusadas: Vec::new(), a_caminho: Vec::new() }
    }

    pub fn pedir(&mut self, p: Pedido) -> String {
        if self.fila.len() >= 16 {
            return "fila cheia (16)".into();
        }
        if p == Pedido::Atualizar && self.fila.contains(&p) {
            return "pedido na fila".into();
        }
        self.fila.push_back(p);
        "pedido na fila (ver linhas armas:)".into()
    }

    /// v190: põe `hash` na mão do boneco de outro jogador (dá a arma se ele não tem, depois SET_CURRENT_PED_WEAPON).
    fn boneco_arma(&mut self, j: &mut dyn Jogo, ped: [u64; 2], hash: u32) {
        let nome = nome_da_arma(hash);
        if hash != DESARMADO {
            if !Self::valida(j, hash) {
                self.log.push(format!("armas: boneco {:#x}: {nome}: IS_WEAPON_VALID = 0, nada feito", ped[0]));
                return;
            }
            if !Self::tem(j, ped, hash) {
                let o = opcoes(hash, Some(250), POUSO_EQUIPAR, &self.cfg);
                if let Err(e) = j.dar(ped, &o) {
                    self.log.push(format!("armas: boneco {:#x}: {nome}: o jogo RECUSOU dar ({e})", ped[0]));
                    return;
                }
            }
        }
        j.chamar(SET_CURRENT_PED_WEAPON, &[ped[0], ped[1], hash as u64, 1, 0, 0, 0, 4]);
        let agora = Self::atual(j, ped);
        self.log.push(format!(
            "armas: boneco {:#x}: {nome} na mao (o jogo diz: {})",
            ped[0],
            agora.map_or("?".into(), nome_da_arma)
        ));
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

    fn valida(j: &mut dyn Jogo, hash: u32) -> bool {
        j.chamar(IS_WEAPON_VALID, &[hash as u64])[0] & 0xFF != 0
    }

    fn no_corpo(j: &mut dyn Jogo, ped: [u64; 2], hash: u32) -> bool {
        j.chamar(IS_PED_CARRYING_WEAPON, &[ped[0], ped[1], hash as u64])[0] & 0xFF != 0
    }

    fn tem(j: &mut dyn Jogo, ped: [u64; 2], hash: u32) -> bool {
        j.chamar(HAS_PED_GOT_WEAPON, &[ped[0], ped[1], hash as u64, 0, 0])[0] & 0xFF != 0
    }

    fn tipo_no_jogo(j: &mut dyn Jogo, hash: u32, classes: &HashMap<u32, u32>) -> Tipo {
        let grupo = j.chamar(GET_WEAPONTYPE_GROUP, &[hash as u64])[0] as u32;
        tipo_de(grupo, classes.get(&hash).copied())
    }

    /// Uma vez: o catálogo passa por IS_WEAPON_VALID; tipo de cada aceita.
    fn conferir_catalogo(&mut self, j: &mut dyn Jogo) {
        if self.validas.is_some() {
            return;
        }
        let hashes: Vec<u32> = CATALOGO.iter().map(|c| c.hash).collect();
        let classes = j.classes(&hashes);
        let mut v = Vec::new();
        self.recusadas.clear();
        for h in hashes {
            if Self::valida(j, h) {
                let tipo = Self::tipo_no_jogo(j, h, &classes);
                v.push(Valida { hash: h, tipo });
            } else {
                self.recusadas.push(h);
            }
        }
        let conta = |t: Tipo| v.iter().filter(|x| x.tipo == t).count();
        self.log.push(format!(
            "armas: catalogo: {} de {} aceitas por IS_WEAPON_VALID ({} longas, {} curtas, {} corpo a corpo, {} arremesso, {} outras); classe de porte lida para {}{}",
            v.len(),
            CATALOGO.len(),
            conta(Tipo::Longa),
            conta(Tipo::Curta),
            conta(Tipo::CorpoACorpo),
            conta(Tipo::Arremesso),
            conta(Tipo::Outro),
            classes.len(),
            if self.recusadas.is_empty() { String::new() } else { format!("; recusadas: {}", self.recusadas.iter().map(|h| format!("{h:08X}")).collect::<Vec<_>>().join(" ")) }
        ));
        self.validas = Some(v);
    }

    fn tipo_da(&mut self, j: &mut dyn Jogo, hash: u32) -> Tipo {
        if let Some(v) = self.validas.as_ref().and_then(|v| v.iter().find(|v| v.hash == hash)) {
            return v.tipo;
        }
        let classes = j.classes(&[hash]);
        Self::tipo_no_jogo(j, hash, &classes)
    }

    /// Quantas daquele tipo estão no corpo + a caminho (sem contar `fora`).
    fn ocupados(&mut self, j: &mut dyn Jogo, ped: [u64; 2], tipo: Tipo, fora: u32) -> (usize, usize) {
        let lista: Vec<u32> = self.validas.iter().flatten().filter(|v| v.tipo == tipo && v.hash != fora).map(|v| v.hash).collect();
        let mut corpo = Vec::new();
        for h in lista {
            if Self::no_corpo(j, ped, h) {
                corpo.push(h);
            }
        }
        self.a_caminho.retain(|(h, _, _)| !corpo.contains(h));
        let caminho = self.a_caminho.iter().filter(|(h, t, _)| *t == tipo && *h != fora).count();
        (corpo.len(), caminho)
    }

    fn fotografar(&mut self, j: &mut dyn Jogo, ped: [u64; 2]) -> (Option<u32>, Vec<Foto>) {
        let mao = Self::atual(j, ped);
        let mut v = Vec::new();
        for a in self.validas.clone().unwrap_or_default() {
            let no_corpo = Self::no_corpo(j, ped, a.hash);
            if no_corpo || Self::tem(j, ped, a.hash) {
                let nome = nome_da_arma(a.hash);
                v.push(Foto {
                    hash: a.hash,
                    id: id_de(&nome),
                    nome,
                    tipo: a.tipo,
                    no_corpo,
                    na_mao: mao == Some(a.hash),
                    balas: Self::municao_de(j, ped, a.hash).map(|(_, n)| n),
                });
            }
        }
        if let Ok(mut f) = FOTO.lock() {
            *f = v.clone();
        }
        (mao, v)
    }

    /// Um pedido por chamada (do gancho de scripts).
    pub fn tick(&mut self, j: &mut dyn Jogo) {
        for c in &mut self.a_caminho {
            c.2 = c.2.saturating_sub(1);
        }
        self.a_caminho.retain(|c| c.2 > 0);
        let Some(p) = self.fila.pop_front() else { return };
        if let Pedido::BonecoArma { ped, hash } = p {
            self.boneco_arma(j, [ped.0, ped.1], hash);
            return;
        }
        let me = j.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            self.log.push(format!("armas: sem jogador; {p:?} descartado"));
            return;
        }
        let ped = [me[0], me[1]];
        self.conferir_catalogo(j);
        match p {
            Pedido::Dar { hash, municao } => {
                let nome = nome_da_arma(hash);
                let qtd = municao.map_or("1 pente".to_string(), |m| format!("{m} balas"));
                if !Self::valida(j, hash) {
                    self.log.push(format!("armas: {nome} ({qtd}): RECUSADO: IS_WEAPON_VALID = 0 (nome fora do catalogo deste jogo?)"));
                    return;
                }
                let tipo = self.tipo_da(j, hash);
                if Self::no_corpo(j, ped, hash) {
                    let extra = match municao.and_then(|n| Self::municao_de(j, ped, hash).map(|(t, _)| (t, n))) {
                        Some((t, n)) => {
                            j.chamar(SET_PED_AMMO_BY_TYPE, &[ped[0], ped[1], t as u64, n as u64, self.cfg.motivo as u64]);
                            format!("; municao -> {n}")
                        }
                        None => String::new(),
                    };
                    self.log.push(format!("armas: {nome} ({}): ja esta no corpo, nao dada de novo{extra}", tipo.nome()));
                    return;
                }
                let (corpo, caminho) = self.ocupados(j, ped, tipo, hash);
                let pouso = pouso(tipo, corpo + caminho, &self.cfg);
                let lugar = match tipo.limite() {
                    Some(l) => format!("{} no corpo {corpo}/{l} + {caminho} a caminho", tipo.nome()),
                    None => format!("{} (sem lugar fixo)", tipo.nome()),
                };
                let o = opcoes(hash, municao, pouso, &self.cfg);
                let como = if pouso == POUSO_EQUIPAR { "pouso 0 equipar" } else { "pouso 2 GUARDAR (lugar cheio ou sem lugar)" };
                match j.dar(ped, &o) {
                    Ok(tx) => {
                        if pouso == POUSO_EQUIPAR && tipo.limite().is_some() {
                            self.a_caminho.push((hash, tipo, A_CAMINHO_QUADROS));
                        }
                        let tem = Self::tem(j, ped, hash);
                        self.log.push(format!(
                            "armas: {nome} ({qtd}; {lugar}): {como}; o jogo aceitou (transacao {tx:#x}); HAS_PED_GOT_WEAPON logo depois = {} (pode chegar no proximo quadro)",
                            tem as u8
                        ));
                    }
                    Err(e) => self.log.push(format!("armas: {nome} ({qtd}; {lugar}): {como}: RECUSADO: {e}")),
                }
            }
            Pedido::Equipar { hash } => {
                let antes = Self::atual(j, ped);
                if !Self::tem(j, ped, hash) && !Self::no_corpo(j, ped, hash) {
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
                self.a_caminho.clear();
                if let Ok(mut f) = FOTO.lock() {
                    f.clear();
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
            Pedido::BonecoArma { .. } => {}
            Pedido::Atualizar => {
                self.fotografar(j, ped);
            }
            Pedido::Listar { todas } => {
                let (mao, v) = self.fotografar(j, ped);
                let itens: Vec<String> = v
                    .iter()
                    .map(|f| {
                        let b = f.balas.map_or(String::new(), |n| format!(", {n} balas"));
                        format!("{} [{}{}{b}]", f.nome, f.tipo.nome(), if f.no_corpo { ", no corpo" } else { ", guardada" })
                    })
                    .collect();
                self.log.push(format!(
                    "armas: na mao {}; tem {} de {} do catalogo: {}",
                    mao.map_or("?".into(), nome_da_arma),
                    v.len(),
                    self.validas.as_ref().map_or(0, Vec::len),
                    itens.join(", ")
                ));
                if todas {
                    for (k, cat) in CATEGORIAS.iter().enumerate() {
                        let nomes: Vec<String> = CATALOGO
                            .iter()
                            .filter(|c| c.cat as usize == k)
                            .map(|c| {
                                let t = self.validas.iter().flatten().find(|v| v.hash == c.hash).map_or("RECUSADA", |v| v.tipo.nome());
                                format!("{} ({:08X}, {t})", id_de(c.nome), c.hash)
                            })
                            .collect();
                        self.log.push(format!("armas: catalogo {cat}: {}", nomes.join(" ")));
                    }
                    let tabela = j.tabela();
                    self.log.push(format!("armas: tabela de armas do jogo: {} entradas", tabela.len()));
                }
            }
        }
    }
}

/// Tabela do jogo: (hash, endereço da entrada). Limites para não ler lixo.
fn entradas(mem: &dyn crate::mem::Mem, base: u64) -> Vec<(u32, u64)> {
    let mut v = Vec::new();
    let Some(mgr) = mem.u64(base + interno::TABELA as u64).filter(|p| *p >= 0x10000) else { return v };
    let Some(pool) = mem.u64(base + interno::TABELA_BASE as u64).filter(|p| *p >= 0x10000) else { return v };
    let (Some(n), Some(offs)) = (mem.u32(mgr + 0x14), mem.u64(mgr + 0x18)) else { return v };
    if n == 0 || n > 0x10000 || offs < 0x10000 {
        return v;
    }
    for i in 0..n as u64 {
        let Some(off) = mem.u32(offs + i * 4) else { break };
        if off == 0 {
            continue;
        }
        let e = pool + off as u64;
        if let Some(h) = mem.u32(e + 0x20) {
            v.push((h, e));
        }
    }
    v
}

/// Classe de porte = [[def+0x28]+0x10]+0x30 (Kerosene `research/weapons/NOTES.md:17-18, 64-65`). Só 1..=3 vale.
pub fn ler_classes(mem: &dyn crate::mem::Mem, base: u64, hashes: &[u32]) -> HashMap<u32, u32> {
    let mut r = HashMap::new();
    for (h, e) in entradas(mem, base) {
        if !hashes.contains(&h) || r.contains_key(&h) {
            continue;
        }
        let c = mem
            .u64(e + 0x28)
            .filter(|p| *p >= 0x10000)
            .and_then(|p| mem.u64(p + 0x10))
            .filter(|p| *p >= 0x10000)
            .and_then(|p| mem.u32(p + 0x30));
        if let Some(c @ 1..=3) = c {
            r.insert(h, c);
        }
    }
    r
}

/// Lê a tabela de armas (ver topo). Limites para não ler lixo.
pub fn ler_tabela(mem: &dyn crate::mem::Mem, base: u64) -> Vec<u32> {
    entradas(mem, base).into_iter().map(|(h, _)| h).collect()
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
        fn classes(&mut self, hashes: &[u32]) -> HashMap<u32, u32> {
            ler_classes(&SelfMem, self.base, hashes)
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
        linhas.push(format!(
            "armas: {} natives e 7 trechos conferidos; tabela de armas do jogo: {} (pode encher depois); catalogo {} armas (Kerosene, MIT)",
            TODAS.len(),
            t.len(),
            CATALOGO.len()
        ));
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

    /// Pedido vindo de um script Lua: true = entrou na fila.
    pub fn pedir_ok(p: Pedido) -> bool {
        match ESTADO.lock() {
            Ok(mut e) => e.as_mut().is_some_and(|a| a.pedir(p).starts_with("pedido na fila")),
            Err(_) => false,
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
        if super::BONECO_ARMA.load(Ordering::Relaxed) {
            let n = TICKS_BONECO.fetch_add(1, Ordering::Relaxed);
            if n % 15 == 0 {
                let bonecos = crate::puppet::entidades();
                let mut feitas = FEITAS_BONECO.lock().unwrap_or_else(|e| e.into_inner());
                for (ped, hash) in super::bonecos_pendentes(&bonecos, feitas.get_or_insert_with(HashMap::new)) {
                    a.pedir(Pedido::BonecoArma { ped, hash });
                }
            }
        }
        a.tick(&mut Real { base });
    }

    static TICKS_BONECO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static FEITAS_BONECO: Mutex<Option<HashMap<(u64, u64), u32>>> = Mutex::new(None);
}

/// Para os scripts Lua (`scripts.rs`): true = o pedido entrou na fila (armas = 1 e conferido).
#[cfg(windows)]
pub fn pedir_do_script(p: Pedido) -> bool {
    vivo::pedir_ok(p)
}
#[cfg(not(windows))]
pub fn pedir_do_script(_: Pedido) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v190_boneco_segura_a_arma_do_jogador() {
        use crate::combat::Vitals;
        BONECO_ARMA.store(true, std::sync::atomic::Ordering::Relaxed);
        let v = |w: u32| Vitals { health: 200, armor: 0, weapon: w, flags: 0 };
        bonecos_vitals(1, &[(1, v(111)), (2, v(0x42BF_8A85)), (3, v(crate::combat::WEAPON_UNKNOWN))]);
        let mut feitas = HashMap::new();
        let bonecos = [(2u16, (10u64, 0u64)), (3, (11, 0))];
        // eu (1) nunca; 3 com arma desconhecida: nada; 2 recebe a arma uma vez so
        assert_eq!(bonecos_pendentes(&bonecos, &mut feitas), vec![((10, 0), 0x42BF_8A85)]);
        assert!(bonecos_pendentes(&bonecos, &mut feitas).is_empty());
        // trocou para desarmado (0) -> mao vazia
        bonecos_vitals(1, &[(2, v(0))]);
        assert_eq!(bonecos_pendentes(&bonecos, &mut feitas), vec![((10, 0), DESARMADO)]);
        // boneco novo (renasceu/recriado) recebe de novo
        let novos = [(2u16, (12u64, 0u64))];
        assert_eq!(bonecos_pendentes(&novos, &mut feitas), vec![((12, 0), DESARMADO)]);
        assert_eq!(feitas.len(), 1);
    }

    #[test]
    fn gta5_v189_corrige_espingarda_fuzil_e_faltantes() {
        let h = |n: &str| CATALOGO.iter().find(|c| c.nome == n).unwrap().hash;
        assert_eq!(do_gta5("pumpshotgun"), Some(h("Fortune & Son Moreland 850")), "pumpshotgun nao e submetralhadora");
        assert_eq!(do_gta5("pumpshotgun_mk2"), Some(h("Fortune & Son Moreland 850")));
        assert_eq!(do_gta5("fuzil_ztk"), Some(h("Duke 556")), "fuzil nao e uzi");
        assert_eq!(do_gta5("pl_penhashop_m16_natal"), Some(h("Duke 556")));
        assert_eq!(do_gta5("karambit"), Some(h("Combat Knife")));
        assert_eq!(do_gta5("fivespiderflay"), Some(h("Klose K17")));
        assert_eq!(do_gta5("pi_appikachuflay"), Some(h("Klose K17 MCD")));
        assert_eq!(do_gta5("tec9"), Some(h("Wortham W-10")));
        assert_eq!(do_gta5("microsmg"), Some(h("Wortham W-10")));
        assert_eq!(do_gta5("assaultrifle"), Some(h("Kozlov KZ-59")));
        assert_eq!(do_gta5("carbinerifle"), Some(h("Duke 556")));
        assert_eq!(do_gta5("smg"), Some(h("Vom Feuer VF5")));
    }

    #[test]
    fn apelido_de_arma_addon() {
        let h = |n: &str| CATALOGO.iter().find(|c| c.nome == n).unwrap().hash;
        assert!(apelidar("WEAPON_ONI_TESTE", "WEAPON_SPECIALCARBINE_MK2"));
        assert_eq!(arma("WEAPON_ONI_TESTE"), Some(h("Vom Feuer VF-G1")));
        assert_eq!(arma("weapon_oni_teste"), Some(h("Vom Feuer VF-G1")));
        assert!(!apelidar("WEAPON_X_TESTE", "WEAPON_X_TESTE"), "nao aponta pra si mesma");
        assert!(!apelidar("ruim nome", "WEAPON_PISTOL"));
    }
    use crate::mem::FakeMem;

    const KLOSE: u32 = 0x5875_B5DC;
    const ES9: u32 = 0x362C_337E;
    const DUKE: u32 = 0x6370_1876;

    #[test]
    fn catalogo_e_nomes() {
        assert_eq!(CATALOGO.len(), 130);
        assert_eq!(CATEGORIAS.len(), 17);
        let mut hs = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for c in CATALOGO.iter() {
            assert!(hs.insert(c.hash), "hash repetido {:08X}", c.hash);
            assert!((c.cat as usize) < CATEGORIAS.len());
            let id = id_de(c.nome);
            assert!(!id.is_empty() && ids.insert(id.clone()), "id repetido {id}");
            assert_eq!(arma(&id), Some(c.hash), "{id}");
            assert_eq!(arma(c.nome), Some(c.hash), "{}", c.nome);
            assert_eq!(nome_da_arma(c.hash), c.nome);
        }
        // Kerosene `data/weapons.txt:8-15` / `src/weapons.cpp:9-10`
        assert_eq!(arma("Klose K17"), Some(KLOSE));
        assert_eq!(arma("klose_k17"), Some(KLOSE));
        assert_eq!(arma("\"KLOSE K17\""), Some(KLOSE));
        assert_eq!(arma("girardi_es9"), Some(ES9));
        assert_eq!(arma("duke_1922"), Some(DUKE));
        assert_eq!(id_de("Hawk & Little .38"), "hawk_little_38");
        // nomes do exe e hex continuam
        assert_eq!(arma("weapon_unarmed"), Some(DESARMADO));
        assert_eq!(arma("WEAPON_MINIGUN"), Some(0x42BF_8A85));
        assert_eq!(arma("minigun"), Some(0x42BF_8A85));
        assert_eq!(arma("weapon_melee_knife"), Some(0xDB21_AC8C));
        assert_eq!(arma("0x5875B5DC"), Some(KLOSE));
        assert_eq!(crate::cru::joaat("loadout"), MOTIVO_PADRAO);
        assert_eq!(arma("0x0"), None);
        assert_eq!(arma("a;b"), None);
        assert_eq!(nome_da_arma(0x42BF_8A85), "weapon_minigun");
        assert_eq!(nome_da_arma(1), "0x00000001");
        assert!(NOMES_EXE.iter().all(|n| !hs.contains(&crate::cru::joaat(n))));
    }

    #[test]
    fn tipos_e_pouso() {
        let j = crate::cru::joaat;
        assert_eq!(tipo_de(j("GROUP_MELEE"), Some(3)), Tipo::CorpoACorpo);
        assert_eq!(tipo_de(j("GROUP_THROWN"), None), Tipo::Arremesso);
        assert_eq!(tipo_de(j("GROUP_SMG"), Some(2)), Tipo::Curta, "a classe vence o grupo");
        assert_eq!(tipo_de(j("GROUP_SMG"), None), Tipo::Longa);
        assert_eq!(tipo_de(j("GROUP_PISTOL"), None), Tipo::Curta);
        assert_eq!(tipo_de(j("GROUP_REVOLVER"), None), Tipo::Curta);
        assert_eq!(tipo_de(0x1234, Some(1)), Tipo::CorpoACorpo);
        assert_eq!(tipo_de(0x1234, None), Tipo::Outro);
        let c = Config::default();
        assert_eq!(pouso(Tipo::Longa, 0, &c), POUSO_EQUIPAR);
        assert_eq!(pouso(Tipo::Longa, 1, &c), POUSO_EQUIPAR);
        assert_eq!(pouso(Tipo::Longa, 2, &c), POUSO_GUARDAR);
        assert_eq!(pouso(Tipo::Curta, 2, &c), POUSO_GUARDAR);
        assert_eq!(pouso(Tipo::CorpoACorpo, 0, &c), POUSO_EQUIPAR);
        assert_eq!(pouso(Tipo::CorpoACorpo, 1, &c), POUSO_GUARDAR);
        assert_eq!(pouso(Tipo::Arremesso, 1, &c), POUSO_GUARDAR);
        assert_eq!(pouso(Tipo::Outro, 0, &c), POUSO_GUARDAR);
        let g = Config { modo: POUSO_GUARDAR, ..c };
        assert_eq!(pouso(Tipo::Longa, 0, &g), POUSO_GUARDAR);
        // nunca 1 em lugar nenhum
        for t in [Tipo::Longa, Tipo::Curta, Tipo::CorpoACorpo, Tipo::Arremesso, Tipo::Outro] {
            for n in 0..5 {
                assert_ne!(pouso(t, n, &c), 1);
            }
        }
    }

    #[test]
    fn struct_de_opcoes() {
        let c = Config::default();
        let o = opcoes(KLOSE, Some(120), POUSO_EQUIPAR, &c);
        let u = |off: usize| u32::from_le_bytes(o[off..off + 4].try_into().unwrap());
        assert!(o[..0x10].iter().all(|b| *b == 0));
        assert_eq!((u(0x10), u(0x14), u(0x18), u(0x1C)), (KLOSE, 0, 1, 120));
        assert_eq!((u(0x20), u(0x24), u(0x28), u(0x2C)), (0, 0x0665_32DD, 0, 0));
        let o = opcoes(5, None, POUSO_GUARDAR, &c);
        let u = |off: usize| u32::from_le_bytes(o[off..off + 4].try_into().unwrap());
        assert_eq!((u(0x18), u(0x1C), u(0x28), u(0x2C)), (0, 1, 2, 0));
        let o = opcoes(5, None, 1, &c);
        assert_eq!(u32::from_le_bytes(o[0x28..0x2C].try_into().unwrap()), 0, "1 nunca vai para o jogo");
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
        assert_eq!(parse_cmd("arma", &["klose_k17"]), Some(Pedido::Dar { hash: KLOSE, municao: None }));
        assert_eq!(parse_cmd("arma", &["0x42BF8A85", "500"]), Some(Pedido::Dar { hash: 0x42BF_8A85, municao: Some(500) }));
        assert_eq!(parse_cmd("arma", &["klose_k17", "x"]), None);
        assert_eq!(parse_cmd("arma", &["klose_k17", "100000"]), None);
        assert_eq!(parse_cmd("arma", &["mao", "0xC24E18BF"]), Some(Pedido::Equipar { hash: 0xC24E_18BF }));
        assert_eq!(parse_cmd("tirararmas", &[]), Some(Pedido::Tirar));
        assert_eq!(parse_cmd("armas", &[]), Some(Pedido::Listar { todas: false }));
        assert_eq!(parse_cmd("armas", &["todas"]), Some(Pedido::Listar { todas: true }));
        assert_eq!(parse_cmd("municao", &["klose_k17", "50"]), Some(Pedido::Municao { hash: KLOSE, n: 50 }));
        assert_eq!(parse_evento("__lv:arma", r#"["klose_k17",100]"#), Some(Pedido::Dar { hash: KLOSE, municao: Some(100) }));
        assert_eq!(parse_evento("__lv:arma", r#"["Klose K17"]"#), Some(Pedido::Dar { hash: KLOSE, municao: None }));
        assert_eq!(parse_evento("__lv:arma", r#"["klose_k17",null]"#), Some(Pedido::Dar { hash: KLOSE, municao: None }));
        assert_eq!(parse_evento("__lv:arma", r#"["0x42BF8A85"]"#), Some(Pedido::Dar { hash: 0x42BF_8A85, municao: None }));
        assert_eq!(parse_evento("__lv:arma", "[1484109276]"), Some(Pedido::Dar { hash: KLOSE, municao: None }));
        assert_eq!(parse_evento("__lv:arma", "[-1]"), Some(Pedido::Dar { hash: u32::MAX, municao: None }));
        assert_eq!(parse_evento("__lv:arma", r#"["tirar"]"#), Some(Pedido::Tirar));
        assert_eq!(parse_evento("__lv:arma", r#"["listar"]"#), Some(Pedido::Listar { todas: false }));
        assert_eq!(parse_evento("__lv:arma", r#"["municao","klose_k17",30]"#), Some(Pedido::Municao { hash: KLOSE, n: 30 }));
        assert_eq!(parse_evento("__lv:arma", "[]"), None);
        assert_eq!(parse_evento("__lv:outro", r#"["klose_k17"]"#), None);
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(c.set("armas", "1") && c.ligado);
        assert!(c.set("arma_modo", "2") && c.modo == 2);
        assert!(c.set("arma_modo", "auto") && c.modo == 0);
        assert!(!c.set("arma_modo", "1"), "1 derruba a arma velha");
        assert!(!c.set("arma_modo", "3"));
        assert!(c.set("arma_sem_espaco", "0"));
        assert!(!c.set("arma_sem_espaco", "1"), "1 solta a arma no chao");
        assert!(c.set("arma_motivo", "0x3B8F078A") && c.motivo == 0x3B8F_078A);
        assert!(!c.set("outra", "1"));
    }

    fn mem_tabela(base: u64) -> FakeMem {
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
        // entrada 0x100: hash 0xAA, classe 3 por [[e+0x28]+0x10]+0x30; entrada 0x200: hash 0xBB, sem ponteiro
        let mut e = vec![0u8; 0x30];
        e[0x20..0x24].copy_from_slice(&0xAAu32.to_le_bytes());
        e[0x28..0x30].copy_from_slice(&0x4_0000_0000u64.to_le_bytes());
        m.put(pool + 0x100, e);
        m.put_u64(0x4_0000_0010, 0x5_0000_0000);
        m.put(0x5_0000_0030, 3u32.to_le_bytes().to_vec());
        m.put(pool + 0x220, 0xBBu32.to_le_bytes().to_vec());
        m
    }

    #[test]
    fn tabela_e_classe_da_memoria() {
        let base = 0x7ff6_0000_0000u64;
        let m = mem_tabela(base);
        assert_eq!(ler_tabela(&m, base), vec![0xAA, 0xBB]);
        assert!(ler_tabela(&FakeMem::default(), base).is_empty());
        let c = ler_classes(&m, base, &[0xAA, 0xBB, 0xCC]);
        assert_eq!(c.get(&0xAA), Some(&3));
        assert_eq!(c.get(&0xBB), None, "sem ponteiro = sem classe");
        assert!(ler_classes(&m, base, &[0xBB]).is_empty());
    }

    /// Jogo de mentira: aceita Klose/ES9/Duke (curtas) e uma longa e uma faca; `corpo` = o que está no corpo.
    struct Falso {
        chamadas: Vec<(&'static str, Vec<u64>)>,
        dados: Vec<[u8; 48]>,
        recusar: bool,
        corpo: Vec<u32>,
        guardadas: Vec<u32>,
        /// dar com pouso 0 já põe no corpo (como o jogo depois de alguns quadros)
        chega_na_hora: bool,
    }

    const LONGA: u32 = 0xD20C_3144; // AdB FRA (Assault Rifles)

    impl Default for Falso {
        fn default() -> Self {
            Falso { chamadas: Vec::new(), dados: Vec::new(), recusar: false, corpo: Vec::new(), guardadas: Vec::new(), chega_na_hora: false }
        }
    }

    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            self.chamadas.push((n.nome, cel.to_vec()));
            let j = crate::cru::joaat;
            match n.nome {
                "PLAYER_PED_ID" => [0x11, 0x22, 0, 0],
                "IS_WEAPON_VALID" => [[KLOSE, ES9, DUKE, LONGA].contains(&(cel[0] as u32)) as u64, 0, 0, 0],
                "GET_WEAPONTYPE_GROUP" => [if cel[0] as u32 == LONGA { j("GROUP_RIFLE") } else { j("GROUP_PISTOL") } as u64, 0, 0, 0],
                "IS_PED_CARRYING_WEAPON" => [self.corpo.contains(&(cel[2] as u32)) as u64, 0, 0, 0],
                "HAS_PED_GOT_WEAPON" => [(self.corpo.contains(&(cel[2] as u32)) || self.guardadas.contains(&(cel[2] as u32))) as u64, 0, 0, 0],
                "GET_PED_AMMO_TYPE_FROM_WEAPON" => [0x77, 0, 0, 0],
                "GET_PED_AMMO_BY_TYPE" => [30, 0, 0, 0],
                _ => [0; 4],
            }
        }
        fn dar(&mut self, ped: [u64; 2], o: &[u8; 48]) -> Result<u32, String> {
            assert_eq!(ped, [0x11, 0x22]);
            self.dados.push(*o);
            if self.recusar {
                return Err("nao".into());
            }
            let h = u32::from_le_bytes(o[0x10..0x14].try_into().unwrap());
            let pouso = u32::from_le_bytes(o[0x28..0x2C].try_into().unwrap());
            if pouso == 0 && self.chega_na_hora {
                self.corpo.push(h);
            } else if pouso == 2 {
                self.guardadas.push(h);
            }
            Ok(5)
        }
        fn tabela(&mut self) -> Vec<u32> {
            vec![KLOSE, LONGA]
        }
        fn classes(&mut self, _: &[u32]) -> HashMap<u32, u32> {
            HashMap::from([(KLOSE, 2), (ES9, 2), (DUKE, 2), (LONGA, 3)])
        }
    }

    fn pousos(j: &Falso) -> Vec<(u32, u32, u32)> {
        let u = |o: &[u8; 48], off: usize| u32::from_le_bytes(o[off..off + 4].try_into().unwrap());
        j.dados.iter().map(|o| (u(o, 0x10), u(o, 0x28), u(o, 0x2C))).collect()
    }

    #[test]
    fn respeita_os_lugares_do_corpo() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso::default();
        // 3 curtas seguidas, sem o jogo ter posto nenhuma no corpo ainda: a 3a vai guardada (2 a caminho)
        for h in [KLOSE, ES9, DUKE] {
            a.pedir(Pedido::Dar { hash: h, municao: None });
            a.tick(&mut j);
        }
        assert_eq!(pousos(&j), vec![(KLOSE, 0, 0), (ES9, 0, 0), (DUKE, 2, 0)], "{:?}", a.log);
        assert!(a.log.iter().any(|l| l.contains("catalogo: 4 de 130")), "{:?}", a.log);
        assert!(a.log.last().unwrap().contains("curta no corpo 0/2 + 2 a caminho"), "{:?}", a.log);
        // a longa tem lugar próprio
        a.pedir(Pedido::Dar { hash: LONGA, municao: Some(90) });
        a.tick(&mut j);
        assert_eq!(pousos(&j).last(), Some(&(LONGA, 0, 0)));
    }

    #[test]
    fn corpo_cheio_guarda_e_ja_no_corpo_nao_da_de_novo() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso { corpo: vec![KLOSE, ES9], ..Default::default() };
        a.pedir(Pedido::Dar { hash: DUKE, municao: None });
        a.tick(&mut j);
        assert_eq!(pousos(&j), vec![(DUKE, 2, 0)]);
        assert!(a.log.last().unwrap().contains("curta no corpo 2/2"), "{:?}", a.log);
        a.pedir(Pedido::Dar { hash: KLOSE, municao: Some(40) });
        a.tick(&mut j);
        assert_eq!(j.dados.len(), 1, "ja no corpo: nada dado");
        assert!(a.log.last().unwrap().contains("ja esta no corpo"));
        let set = j.chamadas.iter().find(|(n, _)| *n == "SET_PED_AMMO_BY_TYPE").unwrap();
        assert_eq!(set.1, vec![0x11, 0x22, 0x77, 40, MOTIVO_PADRAO as u64]);
    }

    #[test]
    fn a_caminho_expira_e_chegada_conta_uma_vez() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso { chega_na_hora: true, ..Default::default() };
        a.pedir(Pedido::Dar { hash: KLOSE, municao: None });
        a.tick(&mut j);
        // chegou no corpo: conta 1 (não 2)
        a.pedir(Pedido::Dar { hash: ES9, municao: None });
        a.tick(&mut j);
        assert_eq!(pousos(&j), vec![(KLOSE, 0, 0), (ES9, 0, 0)]);
        // sem chegar: depois de A_CAMINHO_QUADROS some da conta
        let mut a = Armas::novo(Config::default());
        let mut j = Falso::default();
        a.pedir(Pedido::Dar { hash: KLOSE, municao: None });
        a.tick(&mut j);
        a.pedir(Pedido::Dar { hash: ES9, municao: None });
        a.tick(&mut j);
        for _ in 0..A_CAMINHO_QUADROS {
            a.tick(&mut j);
        }
        a.pedir(Pedido::Dar { hash: DUKE, municao: None });
        a.tick(&mut j);
        assert_eq!(pousos(&j).last(), Some(&(DUKE, 0, 0)));
    }

    #[test]
    fn invalida_nao_vai_para_o_jogo() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso::default();
        a.pedir(Pedido::Dar { hash: arma("weapon_naoexiste").unwrap(), municao: None });
        a.tick(&mut j);
        assert!(j.dados.is_empty());
        assert!(a.log.last().unwrap().contains("IS_WEAPON_VALID = 0"), "{:?}", a.log);
    }

    #[test]
    fn modo_guardar_sempre_2() {
        let mut a = Armas::novo(Config { modo: POUSO_GUARDAR, ..Config::default() });
        let mut j = Falso::default();
        a.pedir(Pedido::Dar { hash: LONGA, municao: None });
        a.tick(&mut j);
        assert_eq!(pousos(&j), vec![(LONGA, 2, 0)]);
    }

    #[test]
    fn equipar_so_com_a_arma_no_inventario() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso { guardadas: vec![ES9], ..Default::default() };
        a.pedir(Pedido::Equipar { hash: KLOSE });
        a.tick(&mut j);
        assert!(a.log.last().unwrap().contains("NAO tem"), "{:?}", a.log);
        assert!(!j.chamadas.iter().any(|(n, _)| *n == "SET_CURRENT_PED_WEAPON"));
        a.pedir(Pedido::Equipar { hash: ES9 });
        a.tick(&mut j);
        let c = j.chamadas.iter().find(|(n, _)| *n == "SET_CURRENT_PED_WEAPON").unwrap();
        assert_eq!(c.1, vec![0x11, 0x22, ES9 as u64, 1, 0, 0, 0, 4]);
    }

    #[test]
    fn fluxo() {
        let mut a = Armas::novo(Config::default());
        let mut j = Falso::default();
        a.tick(&mut j);
        assert!(j.chamadas.is_empty(), "fila vazia nao chama nada");
        a.pedir(Pedido::Dar { hash: KLOSE, municao: Some(10) });
        a.tick(&mut j);
        assert_eq!(j.dados.len(), 1);
        assert!(a.log.last().unwrap().contains("aceitou"), "{:?}", a.log);
        a.pedir(Pedido::Tirar);
        a.tick(&mut j);
        let tiradas: Vec<u64> = j.chamadas.iter().filter(|(n, _)| *n == "_REMOVE_ALL_PED_WEAPONS_OF_CATEGORY").map(|(_, c)| c[2]).collect();
        assert_eq!(tiradas, vec![1, 2, 3]);
        j.corpo = vec![LONGA];
        j.guardadas = vec![DUKE];
        a.pedir(Pedido::Listar { todas: true });
        a.tick(&mut j);
        assert!(
            a.log.iter().any(|l| l.contains("tem 2 de 4") && l.contains("AdB FRA [longa, no corpo, 30 balas]") && l.contains("Duke 1922 [curta, guardada")),
            "{:?}",
            a.log
        );
        assert!(a.log.iter().any(|l| l.contains("catalogo Pistols:") && l.contains("klose_k17 (5875B5DC, curta)")), "{:?}", a.log);
        assert!(a.log.iter().any(|l| l.contains("tabela de armas do jogo: 2 entradas")));
        let f = foto();
        assert!(f.iter().any(|x| x.hash == LONGA && x.no_corpo && x.id == "adb_fra" && x.balas == Some(30)), "{f:?}");
        a.pedir(Pedido::Municao { hash: LONGA, n: 99 });
        a.tick(&mut j);
        let set = j.chamadas.iter().find(|(n, _)| *n == "SET_PED_AMMO_BY_TYPE").unwrap();
        assert_eq!(set.1, vec![0x11, 0x22, 0x77, 99, MOTIVO_PADRAO as u64]);
        j.recusar = true;
        a.pedir(Pedido::Dar { hash: ES9, municao: None });
        a.tick(&mut j);
        assert!(a.log.last().unwrap().contains("RECUSADO"));
        assert!(a.pedir(Pedido::Atualizar).starts_with("pedido na fila"));
        assert_eq!(a.pedir(Pedido::Atualizar), "pedido na fila", "atualizar nao repete na fila");
        for _ in 0..15 {
            a.pedir(Pedido::Tirar);
        }
        assert_eq!(a.pedir(Pedido::Tirar), "fila cheia (16)");
        // os nomes de IS_WEAPON_VALID/IS_PED_CARRYING_WEAPON são os da tabela de nativas conferidas
        assert_eq!(IS_WEAPON_VALID.hash, 0xA30C_CB4C_6C83_8EE9);
        assert!(TODAS.iter().all(|n| n.rva >= 0x0400_0000 && n.rva < 0x0500_0000));
    }
}

#[cfg(test)]
mod testes_gta5 {
    use super::*;
    #[test]
    fn nomes_do_gta5_viram_armas_do_gta6() {
        let h = |n: &str| CATALOGO.iter().find(|c| c.nome == n).unwrap().hash;
        assert_eq!(arma("WEAPON_PISTOL"), Some(h("Klose K17")));
        assert_eq!(arma("weapon_appistol"), Some(h("Klose K17 MCD")));
        assert_eq!(arma("weapon_carbinerifle_mk2"), Some(h("Duke 556")));
        assert_eq!(arma("weapon_specialcarbine_mk2_natal"), Some(h("Vom Feuer VF-G1")));
        assert_eq!(arma("weapon_assaultrifle"), Some(h("Kozlov KZ-59")));
        assert_eq!(arma("weapon_microsmg"), Some(h("Wortham W-10")));
        assert_eq!(arma("weapon_g36dragonwireflay"), Some(h("Vom Feuer VF-G1")));
        assert_eq!(arma("weapon_machette_starkiller"), Some(h("Combat Knife")));
        assert_eq!(arma("Klose K17"), Some(h("Klose K17")));
        assert_eq!(do_gta5("weapon_unarmed"), None);
    }
}
