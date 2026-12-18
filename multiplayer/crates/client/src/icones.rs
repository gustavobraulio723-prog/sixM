//! Tirar os ícones da história do mapa/minimapa. DESLIGADO por padrão (`icones = 0`).
//!
//! Estado 2026-12-15: NADA disto rodou no jogo. Medido no arquivo `game_scarlett_master.exe`
//! (SHA-256 e95020b2...8993) com objdump.
//!
//! [file] Pool de blips (de `0x00C1A900`, que acha um blip pelo handle; usado por SET_BLIP_SCALE,
//! DOES_BLIP_EXIST e _CLEAR_BLIP via `0x015446D0` -> `0x00C1A840` (gerente) -> `0x00C1A850`):
//! - ponteiro do pool em RVA `0x07BC6828`.
//! - pool +0x00 base dos itens, +0x08 u32 tamanho do item, +0x0C u32 número de vagas,
//!   +0x28 ponteiro para u32 por vaga (bandeiras), +0x30 u32 máscara.
//! - vaga ocupada: `andn(bandeira, máscara) == 0` (todos os bits da máscara ligados na bandeira).
//! - handle = `(vaga << 8) | geração`, geração = `(bandeira >> 24) & 0x7f`; handle <= 0 nunca acha.
//! - item +0x14A != 0 = sendo apagado (a busca devolve nada).
//! [file] Blip (de `0x00C1BA00` SetSprite e `0x02A57580` SetStyle):
//! - +0x88 u32 hash de estilo, +0x128 ponteiro p/ sprite (u32 hash em +0x08), +0x140 u32 handle,
//!   +0x14B u8 == 1 iniciado.
//! [file] SET_BLIP_SCALE 0x044BCE30 (int @0, f32 @8): trava global, acha o blip pelo pool (sem handler
//! do script, sem conferir dono) e chama o SetScale do objeto de posição (+0xB0, vtable +0x68).
//! Por isso dá para mexer em blip de outro script.
//! [file] Estilos da bússola (N/S/L/O), criados em 0x05845DB0: 0xA41C8E01 e 0xD9819535 — mantidos sempre.
//!
//! NÃO medido: se escala 0 some com o ícone (no mapa e no mundo); se o script da história devolve a
//! escala (por isso repetimos a cada `icones_intervalo`); qual estilo é o do jogador / do GPS (o log
//! do `N blips` mostra os estilos; use `icones_manter`). O marcador rosa no mundo ("AG" na porta):
//! não se sabe se é desenhado pelo blip. Se não sumir com `icones = 1`, não é.

use crate::blip::Nat;

pub const POOL_PTR: u32 = 0x07BC_6828;
pub const P_BASE: u64 = 0x00;
pub const P_TAMANHO: u64 = 0x08;
pub const P_VAGAS: u64 = 0x0C;
pub const P_BANDEIRAS: u64 = 0x28;
pub const P_MASCARA: u64 = 0x30;
pub const B_ESTILO: u64 = 0x88;
pub const B_SPRITE: u64 = 0x128;
pub const B_HANDLE: u64 = 0x140;
pub const B_APAGANDO: u64 = 0x14A;
pub const B_INICIADO: u64 = 0x14B;

pub const SET_BLIP_SCALE: Nat = crate::blip::SET_BLIP_SCALE;
pub const BUSSOLA: [u32; 2] = [0xA41C_8E01, 0xD981_9535];
/// v98c: estilos que NUNCA são escondidos: BLIP_STYLE_WAYPOINT 0x85C4987B (marca que o jogador põe no mapa; VISE e
/// `N estilos` v97c: estilo vivo 593 = 0x85c4987b). A seta do jogador vem por GET_BLIP_FROM_ENTITY (abaixo).
/// v100c: 0x3EA0A440 = seta do jogador (MEDIDO v99c: blip 0x801 com este estilo sempre voltava e estava na posição exata
/// do jogador, -59.3,-1874.0 aos 36.7 s; GET_BLIP_FROM_ENTITY não casou com ele).
pub const SEMPRE: [u32; 2] = [0x85C4_987B, 0x3EA0_A440];
/// [file] GET_BLIP_FROM_ENTITY 0x044CC350: entidade em 16 bytes @0 (células 0/1, como devolve PLAYER_PED_ID) + dword @0x10
/// (célula 2) -> 0x044D1690; int no resultado. Busca de 4 níveis NÃO chega no handler de script (0x00A54D90/0x04F61E80/0x04F61F00).
pub const BLIP_DA_ENTIDADE: Nat = Nat { nome: "GET_BLIP_FROM_ENTITY", hash: 0x4292_902F_92D3_BE57, rva: 0x044C_C350 };

/// Bytes de `0x00C1A900..` até `cmp byte [rdx+0x14a],0` (conferidos na imagem viva antes de ler).
pub const ACHAR_BYTES: [u8; 0x76] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x01, 0x4C, 0x89, 0xC6, 0x89, 0xD7, 0xFF, 0x50, 0x40, 0x48, 0xC7, 0x06,
    0x00, 0x00, 0x00, 0x00, 0x85, 0xFF, 0x7E, 0x5F, 0x48, 0x8B, 0x0D, 0x05, 0xBF, 0xFA, 0x06, 0x89, 0xF8, 0xC1, 0xE8, 0x08,
    0x3B, 0x41, 0x0C, 0x73, 0x4E, 0x48, 0x8B, 0x51, 0x28, 0x41, 0x89, 0xC0, 0x41, 0x89, 0xF9, 0x41, 0x83, 0xE1, 0x7F, 0x42,
    0x8B, 0x14, 0x82, 0x41, 0x89, 0xD0, 0x41, 0xC1, 0xE8, 0x18, 0x45, 0x39, 0xC8, 0x75, 0x30, 0xC4, 0x62, 0x68, 0xF2, 0x41,
    0x30, 0x75, 0x28, 0xC1, 0xE7, 0x18, 0x31, 0xFA, 0xF7, 0xC2, 0x00, 0x00, 0x00, 0x7F, 0x75, 0x1B, 0x48, 0x8B, 0x11, 0x48,
    0x85, 0xD2, 0x74, 0x13, 0x0F, 0xAF, 0x41, 0x08, 0x48, 0x01, 0xC2, 0x80, 0xBA, 0x4A, 0x01, 0x00, 0x00, 0x00,
];
pub const ACHAR_RVA: u32 = 0x00C1_A900;

const MAX_VAGAS: u32 = 8192;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// `icones = 0|1`: 1 = escala 0 em todo blip que não é nosso nem da bússola, a cada intervalo.
    pub ligado: bool,
    /// `icones_manter = 0xHASH, ...`: estilos que ficam (além da bússola e dos blips do 6M).
    pub manter: Vec<u32>,
    /// `icones_escala = 0.0`: escala aplicada.
    pub escala: f32,
    /// `icones_intervalo = 3000` (ms).
    pub intervalo_ms: u64,
    /// `icones_modo = escala|remover`. escala = SET_BLIP_SCALE (v48: sem efeito visível no jogo).
    /// remover = REMOVE_BLIP: [file] 0x05E53300 só apaga se o blip for recurso (tipo 0x10) do HANDLER do
    /// script atual (vtable +0xA8 do handler), então tenta em cada tick de script com handler != 0, em lotes.
    /// SET_BLIP_DISPLAY / SET_BLIP_ALPHA / SET_BLIP_HIDDEN_ON_LEGEND NÃO existem no catálogo deste exe.
    pub modo: Modo,
    /// `icones_sujo = 1`: depois da nativa, liga o bit 0 de +0x114 (lock or) para o jogo refazer o blip.
    pub sujo: bool,
    /// `icones_longe = x,y,z` (padrão 0,-60000,0).
    pub longe: [f32; 3],
    /// `icones_canais = 0..0x1f` (hex ou decimal): em TODOS os blips do jogo escolhidos (não bússola/manter/nossos; antes só os que voltam, mas a lista HISTÓRIA
    /// do mapa ainda mostrava os que ficam longe), troca os bits 0..4 de +0xA9 (canais radar/pausemap/canal2/compass/legend, ver `canais.rs`)
    /// por esta máscara; 0 = nenhum canal. Medido só no arquivo; NÃO rodou no jogo. Ausente = desligado.
    pub canais: Option<u8>,
    /// v140 `icones_ocultar = 0|1` (padrão 1, só vale com `icones = 1`): BLIP_ADD_MODIFIER(blip, blip_modifier_hidden) nos
    /// ícones da história (ver `BLIP_ADD_MODIFIER`), a cada `icones_intervalo`. Junto com o modo escolhido. NÃO visto no jogo.
    pub ocultar: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Modo {
    #[default]
    Escala,
    Remover,
    /// SET_BLIP_COORDS 0x044C28C0 (int @0, Vector3 @8 = 16 bytes x|y<<32, z): mesmo caminho do
    /// SET_BLIP_SCALE (pool, sem handler, objeto de posição +0xB0 vtable +0x60). Joga o blip para longe.
    Longe,
}

/// [file] GET_BLIP_COORDS 0x044BE560 (int @0) -> 16 bytes no resultado (x|y<<32, z): 0x05E53670 acha
/// pelo pool (sem handler) e chama a vtable +0x28 do objeto de posição (+0xB0).
pub const GET_BLIP_COORDS: Nat = Nat { nome: "GET_BLIP_COORDS", hash: 0x6842_59FC_DFE3_CE68, rva: 0x044B_E560 };
pub const SET_BLIP_COORDS: Nat = Nat { nome: "SET_BLIP_COORDS", hash: 0x1DC2_B631_B009_8B0A, rva: 0x044C_28C0 };
/// [file] u16 em +0x114: bit 0 liga a atualização por quadro do blip (0x02A57410, chamada no laço
/// 0x006C63F2 que anda o pool em lotes de 64); no fim ela liga o bit 1 (`lock or word [+0x114],2`).
pub const B_BANDEIRAS: u64 = 0x114;

/// v140 `icones_ocultar`: o modificador "hidden" do PRÓPRIO jogo nos ícones da história. Fatos (não código) do VI:MP
/// (GPL-3.0-or-later) `client/freeroam.h:226-310`, lá marcado "Not tried in a game yet" (`docs/releases/v0.3.1-beta.6.md:42-46`).
/// - BLIP_ADD_MODIFIER 0x40E921D099D2C9B5 -> handler 0x044BC2F0: catálogo VISE `profiles/natives.1.0.2.1.json:9458-9460`;
///   NativeDB do ViceHook (`tools/data/vicehook-nativedb-1794606036.json`, "corroborated"): 2 células (int, uint) -> bool.
///   [file, exe e95020b2...8993] o handler lê `ecx = dword [cel 0]`, `edx = dword [cel 1]` e chama 0x044F8BA0, que acha o
///   blip pelo pool (0x015446D0, SEM handler de script, sem conferir dono), pula se o blip já tem o modificador (0x044F8930)
///   e senão o põe (0x00C1BB10); devolve "blip achado". Busca de 5 níveis não chega em 0x00A54D90/0x04F61E80. Repetir é inofensivo.
/// - Hashes = joaat dos nomes (conferido nos testes): `blip_style_mission` 0x63B83205, `blip_modifier_mission` 0x847B687A,
///   `blip_modifier_hidden` 0xB946AEF0; 0x50A12A3A = ícone cinza com relógio da história (nome desconhecido; VI:MP
///   `freeroam.h:250`; o nosso `docs/blips.md` já o tinha entre os que "voltam sozinhos").
/// - Pilha de estilos do blip: u32 n em +0x44, ponteiro u32* em +0x48 (ver ESTILOS_PTR abaixo; VI:MP: +68/+72).
/// - Pool: VI:MP confere os bytes em 0x00C1C166 = `mov rcx,[rip+X]` com X = 0x07BC6828 (o nosso POOL_PTR). Medido igual no exe.
pub const BLIP_ADD_MODIFIER: Nat = Nat { nome: "BLIP_ADD_MODIFIER", hash: 0x40E9_21D0_99D2_C9B5, rva: 0x044B_C2F0 };
pub const ESTILO_MISSAO: u32 = 0x63B8_3205;
pub const ESTILO_RELOGIO: u32 = 0x50A1_2A3A;
pub const MOD_MISSAO: u32 = 0x847B_687A;
pub const MOD_OCULTO: u32 = 0xB946_AEF0;
pub const B_PILHA_N: u64 = 0x44;
pub const B_PILHA: u64 = 0x48;
/// O VI:MP lê no máximo 16 estilos da pilha.
pub const PILHA_MAX: u32 = 16;
pub const POOL_SITE: u32 = 0x00C1_C166;
pub const POOL_SITE_BYTES: [u8; 7] = [0x48, 0x8B, 0x0D, 0xBB, 0xA6, 0xFA, 0x06];

/// Estilos da pilha do blip (até `PILHA_MAX`). Vazio = sem pilha ou ilegível.
pub fn pilha(mem: &dyn crate::mem::Mem, it: &Item) -> Vec<u32> {
    let n = mem.u32(it.addr + B_PILHA_N).unwrap_or(0).min(PILHA_MAX);
    let p = mem.u64(it.addr + B_PILHA).unwrap_or(0);
    if n == 0 || p < 0x10000 {
        return Vec::new();
    }
    mem.bytes(p, n as usize * 4).map(|b| b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()).unwrap_or_default()
}

/// Ícone da história ainda visível: estilo de missão / relógio cinza, ou com o modificador de missão; e sem "hidden".
pub fn da_historia(estilo: u32, pilha: &[u32]) -> bool {
    (estilo == ESTILO_MISSAO || estilo == ESTILO_RELOGIO || pilha.contains(&MOD_MISSAO)) && !pilha.contains(&MOD_OCULTO)
}

/// Handles que recebem `blip_modifier_hidden`. Nunca: os do 6M e a seta do jogador (`nossos`), bússola, `SEMPRE`
/// (seta/marca do jogador), `icones_manter`.
pub fn escolher_ocultar(mem: &dyn crate::mem::Mem, itens: &[Item], cfg: &Config, nossos: &[i32]) -> Vec<i32> {
    itens
        .iter()
        .filter(|i| !BUSSOLA.contains(&i.estilo) && !SEMPRE.contains(&i.estilo) && !cfg.manter.contains(&i.estilo) && !nossos.contains(&i.handle))
        .filter(|i| da_historia(i.estilo, &pilha(mem, i)))
        .map(|i| i.handle)
        .collect()
}

/// Confere na imagem viva o handler de BLIP_ADD_MODIFIER (hash dentro dele) e o local do pool (como o VI:MP).
pub fn conferir_ocultar(mem: &dyn crate::mem::Mem, base: u64) -> Result<(), String> {
    if !crate::cru::conferir_hash(mem, base, BLIP_ADD_MODIFIER.rva, BLIP_ADD_MODIFIER.hash) {
        return Err(format!("o codigo em {:#010x} nao tem o hash de BLIP_ADD_MODIFIER", BLIP_ADD_MODIFIER.rva));
    }
    if mem.bytes(base + POOL_SITE as u64, POOL_SITE_BYTES.len()).is_none_or(|b| b != POOL_SITE_BYTES) {
        return Err(format!("os bytes em {POOL_SITE:#010x} (leitura do pool) nao sao os do arquivo"));
    }
    Ok(())
}

impl Config {
    pub fn padrao() -> Config {
        Config { ligado: false, manter: Vec::new(), escala: 0.0, intervalo_ms: 3000, modo: Modo::Escala, sujo: false, longe: [0.0, -60000.0, 0.0], canais: None, ocultar: true }
    }
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let v = v.trim();
        match k {
            "icones" => self.ligado = v == "1",
            "icones_manter" => {
                let l: Option<Vec<u32>> = v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| u32::from_str_radix(s.trim_start_matches("0x").trim_start_matches("0X"), 16).ok())
                    .collect();
                match l {
                    Some(l) => self.manter = l,
                    None => return false,
                }
            }
            "icones_escala" => match v.parse::<f32>() {
                Ok(e) if e.is_finite() && (0.0..=10.0).contains(&e) => self.escala = e,
                _ => return false,
            },
            "icones_modo" => {
                self.modo = match v {
                    "escala" => Modo::Escala,
                    "remover" => Modo::Remover,
                    "longe" => Modo::Longe,
                    _ => return false,
                }
            }
            "icones_sujo" => self.sujo = v == "1",
            "icones_ocultar" => match v {
                "0" | "1" => self.ocultar = v == "1",
                _ => return false,
            },
            "icones_canais" => {
                let n = match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
                    Some(h) => u8::from_str_radix(h, 16).ok(),
                    None => v.parse::<u8>().ok(),
                };
                match n {
                    Some(n) if n <= 0x1F => self.canais = Some(n),
                    _ => return false,
                }
            }
            "icones_longe" => {
                let p: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                if p.len() != 3 || p.iter().any(|x| !x.is_finite()) {
                    return false;
                }
                self.longe = [p[0], p[1], p[2]];
            }
            "icones_intervalo" => match v.parse::<u64>() {
                Ok(ms) if (250..=60_000).contains(&ms) => self.intervalo_ms = ms,
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    pub fn descrever(&self) -> String {
        let m: Vec<String> = self.manter.iter().map(|h| format!("{h:#010x}")).collect();
        format!("icones={} icones_modo={:?} icones_sujo={} icones_longe={:?} icones_manter=[{}] icones_escala={} icones_canais={:?} icones_ocultar={} icones_intervalo={}", self.ligado as u8, self.modo, self.sujo as u8, self.longe, m.join(","), self.escala, self.canais, self.ocultar as u8, self.intervalo_ms)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub vaga: u32,
    pub handle: i32,
    pub estilo: u32,
    /// 0 = sem sprite próprio.
    pub sprite: u32,
    /// [file] hash do texto: objeto em +0x130 (0x00C1B770), u32 em obj+0x10. 0 = sem nome.
    pub nome: u32,
    pub addr: u64,
}

/// Lê todos os blips vivos do pool. Err = layout não bate (não mexer em nada).
pub fn ler(mem: &dyn crate::mem::Mem, base: u64) -> Result<Vec<Item>, String> {
    let pool = mem.u64(base + POOL_PTR as u64).ok_or("ponteiro do pool ilegivel")?;
    if pool == 0 {
        return Ok(Vec::new());
    }
    let itens = mem.u64(pool + P_BASE).ok_or("pool ilegivel")?;
    let tam = mem.u32(pool + P_TAMANHO).ok_or("pool ilegivel")? as u64;
    let vagas = mem.u32(pool + P_VAGAS).ok_or("pool ilegivel")?;
    let band = mem.u64(pool + P_BANDEIRAS).ok_or("pool ilegivel")?;
    let mascara = mem.u32(pool + P_MASCARA).ok_or("pool ilegivel")?;
    if vagas > MAX_VAGAS || tam < B_INICIADO + 1 || tam > 0x1000 {
        return Err(format!("pool estranho: {vagas} vagas, item {tam:#x}"));
    }
    if itens == 0 || band == 0 || vagas == 0 {
        return Ok(Vec::new());
    }
    let b = mem.bytes(band, vagas as usize * 4).ok_or("bandeiras ilegiveis")?;
    let mut v = Vec::new();
    for i in 0..vagas {
        let f = u32::from_le_bytes(b[i as usize * 4..i as usize * 4 + 4].try_into().unwrap());
        if !f & mascara != 0 {
            continue;
        }
        let handle = ((i << 8) | ((f >> 24) & 0x7f)) as i32;
        if handle <= 0 {
            continue;
        }
        let a = itens + i as u64 * tam;
        let Some(cab) = mem.bytes(a + B_HANDLE, 0x0C) else { continue };
        // +0x14B (iniciado) NÃO é filtrado: a busca do jogo (0x00C1A900) só olha +0x14A.
        if cab[0x0A] != 0 {
            continue;
        }
        if u32::from_le_bytes(cab[0..4].try_into().unwrap()) as i32 != handle {
            continue;
        }
        let estilo = mem.u32(a + B_ESTILO).unwrap_or(0);
        let sprite = match mem.u64(a + B_SPRITE) {
            Some(p) if p != 0 => mem.u32(p + 8).unwrap_or(0),
            _ => 0,
        };
        let nome = match mem.u64(a + 0x130) {
            Some(p) if p != 0 => mem.u32(p + 0x10).unwrap_or(0),
            _ => 0,
        };
        v.push(Item { vaga: i, handle, estilo, sprite, nome, addr: a });
    }
    Ok(v)
}

/// [file] +0x10 = u32 usados (`lock inc` em 0x00C1C1B5 ao criar). Linha de diagnóstico do pool cru.
pub fn diagnostico(mem: &dyn crate::mem::Mem, base: u64) -> String {
    let Some(pool) = mem.u64(base + POOL_PTR as u64) else { return "pool: ponteiro ilegivel".into() };
    if pool == 0 {
        return "pool: ponteiro = 0".into();
    }
    let g = |o: u64| mem.u32(pool + o).map_or("?".to_string(), |v| format!("{v:#x}"));
    let mut s = format!(
        "pool {pool:#x}: itens {:#x} item {} vagas {} usados {} mascara {} bandeiras {:#x}",
        mem.u64(pool).unwrap_or(0), g(P_TAMANHO), g(P_VAGAS), g(0x10), g(P_MASCARA), mem.u64(pool + P_BANDEIRAS).unwrap_or(0)
    );
    if let (Some(band), Some(n), Some(m)) = (mem.u64(pool + P_BANDEIRAS), mem.u32(pool + P_VAGAS), mem.u32(pool + P_MASCARA)) {
        if n > 0 && n <= MAX_VAGAS {
            if let Some(b) = mem.bytes(band, n as usize * 4) {
                let fl: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
                let ocup = fl.iter().filter(|f| !**f & m == 0).count();
                let nz = fl.iter().filter(|f| **f & 0x00ff_ffff != 0 || **f & 0x8000_0000 != 0).count();
                s.push_str(&format!("; ocupadas {ocup}; bandeiras !=0 {nz}; primeiras {:x?}", &fl[..fl.len().min(8)]));
            }
        }
    }
    s
}

/// Quais handles esconder.
pub fn escolher(itens: &[Item], cfg: &Config, nossos: &[i32]) -> Vec<i32> {
    itens
        .iter()
        .filter(|i| !BUSSOLA.contains(&i.estilo) && !SEMPRE.contains(&i.estilo) && !cfg.manter.contains(&i.estilo) && !nossos.contains(&i.handle))
        .map(|i| i.handle)
        .collect()
}

/// Bytes crus de +0x80..+0x150 dos primeiros `n` blips (para achar o campo que o mapa lê).
pub fn despejo(mem: &dyn crate::mem::Mem, itens: &[Item], n: usize) -> String {
    let mut s = String::new();
    for i in itens.iter().take(n) {
        s.push_str(&format!("blip {:#x} estilo {:#010x}:", i.handle, i.estilo));
        match mem.bytes(i.addr + 0x80, 0xD0) {
            Some(b) => {
                for (k, c) in b.chunks(16).enumerate() {
                    s.push_str(&format!("\n  +{:03x}:", 0x80 + k * 16));
                    for x in c {
                        s.push_str(&format!(" {x:02x}"));
                    }
                }
            }
            None => s.push_str(" ilegivel"),
        }
        s.push('\n');
    }
    s
}

/// [file] Tabela de estilos de blip: ponteiro em RVA 0x0999AA00, contagem u16 em 0x0999AA08; entradas de
/// 0x28 bytes ordenadas pelo u32 hash em +0 (busca binária 0x013CAC80, que devolve entrada+8). Usada por
/// SetStyle 0x02A57580 e 0x02A574D0; o blip guarda uma pilha de estilos (+0x40 cap, +0x44 n, +0x48 u32*),
/// e o primeiro vai para +0x88. 0x02A56E30 compara o u32 em entrada+0xC (dado+4) entre estilos da pilha.
pub const ESTILOS_PTR: u32 = 0x0999_AA00;
pub const ESTILOS_N: u32 = 0x0999_AA08;

/// Texto do `N estilos`: cada estilo com os 0x28 bytes crus e quantos blips vivos o usam.
pub fn estilos(mem: &dyn crate::mem::Mem, base: u64, itens: &[Item]) -> String {
    let (Some(p), Some(n)) = (mem.u64(base + ESTILOS_PTR as u64), mem.u16(base + ESTILOS_N as u64)) else {
        return "estilos: tabela ilegivel\n".into();
    };
    let mut s = format!("estilos: tabela {p:#x} n {n}\n");
    let Some(b) = mem.bytes(p, n as usize * 0x28) else {
        s.push_str("estilos: entradas ilegiveis\n");
        return s;
    };
    for (i, e) in b.chunks(0x28).enumerate() {
        let h = u32::from_le_bytes(e[0..4].try_into().unwrap());
        let vivos = itens.iter().filter(|it| it.estilo == h).count();
        s.push_str(&format!("{i:4} {h:#010x} vivos {vivos:4}:"));
        for w in e[4..].chunks(4) {
            s.push_str(&format!(" {:08x}", u32::from_le_bytes(w.try_into().unwrap())));
        }
        s.push('\n');
    }
    s
}

/// Texto do `N estilo <hash>`: o estilo e os pais (entrada+8 = hash do pai, visto nos dados vivos: 0xc43f3a7c
/// -> 0xff09764c -> 0xe4df46d5), e para cada um a lista em entrada+0x18 (n = entrada+0x10). NÃO medido: se a
/// lista é de ponteiros; despeja 8 bytes por item e, se parecer ponteiro, 0x40 bytes dele + vtable RVA.
pub fn estilo(mem: &dyn crate::mem::Mem, base: u64, hash: u32) -> String {
    let (Some(p), Some(n)) = (mem.u64(base + ESTILOS_PTR as u64), mem.u16(base + ESTILOS_N as u64)) else {
        return "estilo: tabela ilegivel\n".into();
    };
    let Some(b) = mem.bytes(p, n as usize * 0x28) else { return "estilo: entradas ilegiveis\n".into() };
    let achar = |h: u32| b.chunks(0x28).find(|e| u32::from_le_bytes(e[0..4].try_into().unwrap()) == h).map(|e| e.to_vec());
    let mut s = String::new();
    let mut h = hash;
    for _ in 0..8 {
        let Some(e) = achar(h) else {
            s.push_str(&format!("estilo {h:#010x}: nao esta na tabela\n"));
            break;
        };
        let pai = u32::from_le_bytes(e[8..12].try_into().unwrap());
        let k = u32::from_le_bytes(e[0x10..0x14].try_into().unwrap()).min(64);
        let lista = u64::from_le_bytes(e[0x18..0x20].try_into().unwrap());
        s.push_str(&format!("estilo {h:#010x} pai {pai:#010x} itens {k} lista {lista:#x}\n"));
        for i in 0..k as u64 {
            let Some(q) = mem.u64(lista + i * 8) else { break };
            s.push_str(&format!("  [{i}] {q:#018x}"));
            if let (Some(vt), Some(d)) = (mem.u64(q), mem.bytes(q, 0x40)) {
                s.push_str(&format!(" vtable rva {:#x}:", vt.wrapping_sub(base)));
                for w in d.chunks(4) {
                    s.push_str(&format!(" {:08x}", u32::from_le_bytes(w.try_into().unwrap())));
                }
            }
            s.push('\n');
        }
        if pai == 0 || pai == h {
            break;
        }
        h = pai;
    }
    s
}

/// Texto do `N blipdump <handle> [handle2]`: 0x150 bytes do blip e, para cada ponteiro de 8 bytes alinhado
/// que caia em memória legível, vtable RVA + 0x60 bytes do alvo. Com dois handles, marca as diferenças.
pub fn blipdump(mem: &dyn crate::mem::Mem, base: u64, itens: &[Item], hs: &[i32]) -> String {
    let mut s = String::new();
    let mut crus: Vec<Vec<u8>> = Vec::new();
    for h in hs {
        let Some(it) = itens.iter().find(|i| i.handle == *h) else {
            s.push_str(&format!("blip {h:#x}: nao esta no pool\n"));
            continue;
        };
        let Some(b) = mem.bytes(it.addr, 0x150) else {
            s.push_str(&format!("blip {h:#x}: ilegivel\n"));
            continue;
        };
        s.push_str(&format!("blip {h:#x} addr {:#x} estilo {:#010x} sprite {:#010x}\n", it.addr, it.estilo, it.sprite));
        for (k, c) in b.chunks(16).enumerate() {
            s.push_str(&format!("  +{:03x}:", k * 16));
            for x in c {
                s.push_str(&format!(" {x:02x}"));
            }
            s.push('\n');
        }
        for o in (0..0x150).step_by(8) {
            let q = u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
            if q < 0x10000 || q >> 48 != 0 {
                continue;
            }
            if let Some(d) = mem.bytes(q, 0x60) {
                let vt = u64::from_le_bytes(d[0..8].try_into().unwrap());
                s.push_str(&format!("  ptr +{o:03x} -> {q:#x} [0] rva {:#x}:", vt.wrapping_sub(base)));
                for w in d.chunks(4) {
                    s.push_str(&format!(" {:08x}", u32::from_le_bytes(w.try_into().unwrap())));
                }
                s.push('\n');
            }
        }
        crus.push(b);
    }
    if crus.len() == 2 {
        s.push_str("diferencas (+off: a b):");
        for o in 0..0x150 {
            if crus[0][o] != crus[1][o] {
                s.push_str(&format!(" +{o:03x}:{:02x}/{:02x}", crus[0][o], crus[1][o]));
            }
        }
        s.push('\n');
    }
    s
}

/// Offsets que `N blipcampo` pode escrever (4 bytes, alinhado): 0x80..=0x14C menos os ponteiros
/// (+0xB0 posição, +0xE0, +0x128 sprite, +0x130 texto, +0x138) e o handle/estado (+0x140..+0x14B).
pub fn campo_permitido(o: u32) -> bool {
    (0x80..=0x14C).contains(&o) && o % 4 == 0 && !matches!(o, 0xB0 | 0xB4 | 0xE0 | 0xE4 | 0x128..=0x13C | 0x140..=0x148)
}

/// [jogo, v68i] +0xF0 = cor do desenho, +0xF4 = cor do fundo; bytes R G B A. `RRGGBBAA` -> u32 em memória.
pub fn rgba_para_u32(rrggbbaa: u32) -> u32 {
    u32::from_le_bytes(rrggbbaa.to_be_bytes())
}

/// Texto do `N blips`.
pub fn listar(itens: &[Item], nossos: &[i32]) -> String {
    let mut s = format!("{} blips\n", itens.len());
    let mut por_estilo: std::collections::BTreeMap<u32, usize> = Default::default();
    for i in itens {
        *por_estilo.entry(i.estilo).or_default() += 1;
        let marca = if nossos.contains(&i.handle) {
            " (6M)"
        } else if BUSSOLA.contains(&i.estilo) {
            " (bussola)"
        } else {
            ""
        };
        s.push_str(&format!("vaga {} handle {:#x} estilo {:#010x} sprite {:#010x} nome {:#010x} addr {:#x}{marca}\n", i.vaga, i.handle, i.estilo, i.sprite, i.nome, i.addr));
    }
    s.push_str("por estilo:");
    for (e, n) in por_estilo {
        s.push_str(&format!(" {e:#010x}={n}"));
    }
    s.push('\n');
    s
}

pub fn conferir(mem: &dyn crate::mem::Mem, base: u64) -> Result<(), String> {
    if !crate::blip::conferir(mem, base, &SET_BLIP_SCALE) {
        return Err(format!("o codigo em {:#010x} nao tem o hash de SET_BLIP_SCALE", SET_BLIP_SCALE.rva));
    }
    if !crate::blip::conferir(mem, base, &crate::blip::REMOVE_BLIP) || !crate::blip::conferir_handler_atual(mem, base) {
        return Err("REMOVE_BLIP ou handler do script atual nao batem com o arquivo".into());
    }
    if !crate::blip::conferir(mem, base, &BLIP_DA_ENTIDADE) || !crate::blip::conferir(mem, base, &crate::zerado::PLAYER_PED_ID) {
        return Err("GET_BLIP_FROM_ENTITY/PLAYER_PED_ID nao batem com o arquivo".into());
    }
    if !crate::blip::conferir(mem, base, &SET_BLIP_COORDS) || !crate::blip::conferir(mem, base, &GET_BLIP_COORDS) {
        return Err("SET_BLIP_COORDS nao bate com o arquivo".into());
    }
    if mem.bytes(base + ACHAR_RVA as u64, ACHAR_BYTES.len()).is_none_or(|b| b != ACHAR_BYTES) {
        return Err(format!("os bytes em {ACHAR_RVA:#010x} (busca no pool) nao sao os do arquivo"));
    }
    Ok(())
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    struct Vivo {
        cfg: Config,
        inicio: Instant,
        log: Vec<String>,
        passadas: u64,
        ultimo_n: usize,
        fila: Vec<i32>,
        movidos: std::collections::HashSet<i32>,
        rapidos: Vec<i32>,
        /// v98c: máscara +0xA9 original de cada blip que trocamos (para devolver a quem passa a ser mantido).
        originais: std::collections::HashMap<i32, u8>,
        voltas: std::collections::BTreeMap<u32, usize>,
        resumo: String,
        tentados: u64,
        removidos: u64,
        /// v106: (handle, estilo) já escritos no log como `blip novo` (só leitura, para saber quem cria cada ícone).
        vistos: std::collections::HashSet<(i32, u32)>,
        /// v140 `icones_ocultar`: chamadas de BLIP_ADD_MODIFIER(hidden) que acharam o blip (total).
        ocultados: u64,
        ocultar_linhas: u32,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static RAPIDO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        ULTIMO_MS.store(0, Ordering::Relaxed);
        let mut linhas = vec![format!("icones: {} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Err(e) = conferir(mem, base) {
            linhas.push(format!("icones: PARADO: {e}"));
            if let Ok(mut g) = ESTADO.lock() {
                *g = None;
            }
            return (false, linhas);
        }
        let mut cfg = cfg.clone();
        if cfg.canais.is_some() {
            if let Err(e) = crate::canais::conferir(mem, base) {
                linhas.push(format!("icones: icones_canais DESLIGADO: {e}"));
                cfg.canais = None;
            }
        }
        if cfg.ocultar {
            match conferir_ocultar(mem, base) {
                Ok(()) => linhas.push(format!("icones: ocultar: BLIP_ADD_MODIFIER {:#010x} conferido; icones da historia (estilos {ESTILO_MISSAO:#010x}/{ESTILO_RELOGIO:#010x} ou modificador {MOD_MISSAO:#010x}) recebem blip_modifier_hidden {MOD_OCULTO:#010x}", BLIP_ADD_MODIFIER.rva)),
                Err(e) => {
                    linhas.push(format!("icones: ocultar DESLIGADO: {e}"));
                    cfg.ocultar = false;
                }
            }
        }
        let cfg = &cfg;
        match ler(mem, base) {
            Ok(v) => {
                linhas.push(format!("icones: pool ok, {} blips agora", v.len()));
                linhas.push(format!("icones: {}", diagnostico(mem, base)));
            }
            Err(e) => {
                linhas.push(format!("icones: PARADO: {e}"));
                return (false, linhas);
            }
        }
        if let Ok(mut g) = ESTADO.lock() {
            *g = Some(Vivo { cfg: cfg.clone(), inicio: Instant::now(), log: Vec::new(), passadas: 0, ultimo_n: usize::MAX, fila: Vec::new(), tentados: 0, removidos: 0, movidos: Default::default(), rapidos: Vec::new(), originais: Default::default(), voltas: Default::default(), resumo: String::new(), vistos: Default::default(), ocultados: 0, ocultar_linhas: 0 });
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        if v.cfg.modo == Modo::Remover && !v.fila.is_empty() {
            // SAFETY: bytes de 0x00A54D90 conferidos em `iniciar`; sem argumentos.
            let h: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((base + crate::blip::HANDLER_ATUAL as u64) as usize) };
            if unsafe { h() } != 0 {
                let n = v.fila.len().min(64);
                for hb in v.fila.drain(..n) {
                    let mut var: u64 = hb as u32 as u64;
                    // SAFETY: REMOVE_BLIP conferido; célula 0 = ponteiro para a variável; handler != 0 neste tick.
                    unsafe { crate::hook::call_native(base, crate::blip::REMOVE_BLIP.rva, &[&mut var as *mut u64 as u64]) };
                    v.tentados += 1;
                    if var as u32 == 0 {
                        v.removidos += 1;
                    }
                }
            }
        }
        if v.cfg.modo == Modo::Longe && !v.rapidos.is_empty() {
            let ms = v.inicio.elapsed().as_millis() as u64 + 100;
            if ms >= RAPIDO_MS.load(Ordering::Relaxed) + 50 {
                RAPIDO_MS.store(ms, Ordering::Relaxed);
                let l = v.cfg.longe;
                for h in v.rapidos.iter().take(256) {
                    let c = [*h as u32 as u64, l[0].to_bits() as u64 | (l[1].to_bits() as u64) << 32, l[2].to_bits() as u64];
                    // SAFETY: como no laço principal (SET_BLIP_COORDS conferido; pool, sem handler).
                    unsafe { crate::hook::call_native(base, SET_BLIP_COORDS.rva, &c) };
                }
            }
        }
        let agora = v.inicio.elapsed().as_millis() as u64 + v.cfg.intervalo_ms;
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + v.cfg.intervalo_ms {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        let itens = match ler(&crate::win::SelfMem, base) {
            Ok(i) => i,
            Err(e) => {
                v.log.push(format!("icones: PARADO: {e}"));
                LIGADO.store(false, Ordering::Release);
                return;
            }
        };
        // v106: cada blip que aparece (handle + estilo novo) vai uma vez para o log, com o tempo. Só leitura.
        let t = v.inicio.elapsed().as_secs_f32();
        for it in &itens {
            if v.vistos.len() < 4096 && v.vistos.insert((it.handle, it.estilo)) && v.vistos.len() <= 400 {
                v.log.push(format!(
                    "icones: blip novo {:#x} estilo {:#010x} sprite {:#010x} nome {:#010x} (t {t:.1} s desde o inicio dos icones)",
                    it.handle, it.estilo, it.sprite, it.nome
                ));
            }
        }
        let mut nossos = crate::blip::vivo::handles();
        // v98c: a seta do jogador nunca sai (v97c: sumia do minimapa com icones_canais = 0).
        // SAFETY: PLAYER_PED_ID e GET_BLIP_FROM_ENTITY conferidos em `iniciar`; sem handler; thread de script.
        let ped = unsafe { crate::hook::call_native(base, crate::zerado::PLAYER_PED_ID.rva, &[]) };
        let seta = if ped[0] != 0 { let r = unsafe { crate::hook::call_native(base, BLIP_DA_ENTIDADE.rva, &[ped[0], ped[1], 0]) }; r[0] as u32 as i32 } else { 0 };
        if seta != 0 {
            nossos.push(seta);
        }
        let manter: Vec<i32> = itens.iter().filter(|i| nossos.contains(&i.handle) || SEMPRE.contains(&i.estilo)).map(|i| i.handle).collect();
        v.rapidos.retain(|h| !manter.contains(h));
        for h in &manter {
            v.movidos.remove(h);
            let orig = v.originais.remove(h);
            if let Some(it) = itens.iter().find(|i| i.handle == *h) {
                // SAFETY: blip vivo do pool (lido agora); 1 byte atômico em +0xA9.
                let w = unsafe { &*((it.addr + crate::canais::B_CANAIS) as *const std::sync::atomic::AtomicU8) };
                let atual = w.load(Ordering::SeqCst);
                // Sem original guardado (ex.: trocado numa abertura anterior): todos os canais 0..4 de volta (blip nasce 0xFF).
                let o = orig.unwrap_or(if atual & crate::canais::MASCARA_CANAIS == 0 { crate::canais::nova_mascara(atual, 0x1F) } else { atual });
                if o == atual {
                    continue;
                }
                w.store(o, Ordering::SeqCst);
                v.log.push(format!("icones: {h:#x} (seta/marca do jogador) mantido; canais devolvidos {o:#04x}"));
            }
        }
        if v.cfg.ocultar {
            let ocultar = escolher_ocultar(&crate::win::SelfMem, &itens, &v.cfg, &nossos);
            let mut achados = 0u64;
            for h in ocultar.iter().take(1024) {
                // SAFETY: handler conferido em `iniciar` (conferir_ocultar); (int @0, uint @8) como o handler lê; pool, sem handler
                // de script; thread de script.
                let r = unsafe { crate::hook::call_native(base, BLIP_ADD_MODIFIER.rva, &[*h as u32 as u64, MOD_OCULTO as u64]) };
                achados += (r[0] & 0xFF != 0) as u64;
            }
            v.ocultados += achados;
            // Um ícone que não aceita o modificador voltaria aqui a cada passada: 40 linhas, depois 1 a cada 100.
            if !ocultar.is_empty() && (v.ocultar_linhas < 40 || v.passadas % 100 == 0) {
                v.ocultar_linhas += 1;
                let ex: Vec<String> = ocultar.iter().take(4).map(|h| format!("{h:#x}")).collect();
                v.log.push(format!(
                    "icones: ocultar: {} icone(s) da historia sem blip_modifier_hidden -> BLIP_ADD_MODIFIER ({achados} achados; total {}; ex.: {})",
                    ocultar.len(),
                    v.ocultados,
                    ex.join(", ")
                ));
            }
        }
        let alvo = escolher(&itens, &v.cfg, &nossos);
        if v.passadas == 0 {
            v.log.push(format!("icones: despejo (10 blips):\n{}", despejo(&crate::win::SelfMem, &itens, 10).trim_end()));
        }
        if v.cfg.modo == Modo::Remover {
            v.passadas += 1;
            v.log.push(format!(
                "icones: remover passada {}: {} blips, alvo {}, tentados {} removidos {} (total)",
                v.passadas, itens.len(), alvo.len(), v.tentados, v.removidos
            ));
            v.fila = alvo;
            return;
        }
        let escala = v.cfg.escala.to_bits() as u64;
        let l = v.cfg.longe;
        let por_h: std::collections::HashMap<i32, u64> = itens.iter().map(|i| (i.handle, i.addr)).collect();
        let estilo_de: std::collections::HashMap<i32, u32> = itens.iter().map(|i| (i.handle, i.estilo)).collect();
        let (mut ficou, mut moveu, mut voltou) = (0usize, 0usize, 0usize);
        for h in alvo.iter().take(1024) {
            let hc = *h as u32 as u64;
            if v.cfg.modo == Modo::Longe {
                // SAFETY: GET_BLIP_COORDS conferido; (int @0) -> 16 bytes; pool, sem handler.
                let r = unsafe { crate::hook::call_native(base, GET_BLIP_COORDS.rva, &[hc]) };
                let (x, y) = (f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32));
                if (x - l[0]).abs() < 1.0 && (y - l[1]).abs() < 1.0 {
                    ficou += 1;
                    continue;
                }
                if v.movidos.contains(h) {
                    voltou += 1;
                    if !v.rapidos.contains(h) {
                        if v.rapidos.len() < 6 {
                            // Despejo de quem volta + vtable do objeto de posição (+0xB0) como RVA.
                            use crate::mem::Mem;
                            let m = crate::win::SelfMem;
                            if let Some(it) = itens.iter().find(|i| i.handle == *h) {
                                let loc = m.u64(it.addr + 0xB0).unwrap_or(0);
                                let vt = if loc != 0 { m.u64(loc).unwrap_or(0) } else { 0 };
                                v.log.push(format!(
                                    "icones: volta {:#x} estilo {:#010x} pos {x:.1},{y:.1} loc {loc:#x} vtable rva {:#x}\n{}",
                                    h, it.estilo, vt.wrapping_sub(base), despejo(&m, std::slice::from_ref(it), 1).trim_end()
                                ));
                            }
                        }
                        v.rapidos.push(*h);
                        *v.voltas.entry(estilo_de.get(h).copied().unwrap_or(0)).or_default() += 1;
                    }
                }
                v.movidos.insert(*h);
                moveu += 1;
                let c = [hc, l[0].to_bits() as u64 | (l[1].to_bits() as u64) << 32, l[2].to_bits() as u64];
                // SAFETY: handler conferido; (int @0, Vector3 16 bytes @8) lidos do handler; thread de script.
                unsafe { crate::hook::call_native(base, SET_BLIP_COORDS.rva, &c) };
            } else {
                // SAFETY: handler conferido em `iniciar`; (int @0, f32 @8) lidos do handler; thread de script.
                unsafe { crate::hook::call_native(base, SET_BLIP_SCALE.rva, &[hc, escala]) };
            }
            if v.cfg.sujo {
                if let Some(a) = por_h.get(h) {
                    // SAFETY: blip vivo do pool (lido agora, +0x14A == 0); o jogo usa `lock or word` no mesmo campo.
                    let w = unsafe { &*((a + B_BANDEIRAS) as *const std::sync::atomic::AtomicU16) };
                    w.fetch_or(1, Ordering::SeqCst);
                }
            }
        }
        if let (Some(m), Modo::Longe) = (v.cfg.canais, v.cfg.modo) {
            let mut n = 0usize;
            let mut mudou = Vec::new();
            for h in alvo.iter().take(1024) {
                let Some(a) = por_h.get(h) else { continue };
                // SAFETY: item do pool lido nesta passada (vivo, +0x14A == 0) + 0xA9, dentro dos 0x150 bytes; 1 byte é atômico
                // e o jogo só o lê por quadro (classificador) e grava ao aplicar estilo (bytes conferidos em `iniciar`).
                let w = unsafe { &*((a + crate::canais::B_CANAIS) as *const std::sync::atomic::AtomicU8) };
                let atual = w.load(Ordering::SeqCst);
                let novo = crate::canais::nova_mascara(atual, m);
                if novo != atual {
                    v.originais.entry(*h).or_insert(atual);
                    w.store(novo, Ordering::SeqCst);
                    n += 1;
                    if mudou.len() < 4 {
                        mudou.push(format!("{h:#x} {atual:#04x}->{novo:#04x}"));
                    }
                }
            }
            if n > 0 {
                v.log.push(format!("icones: canais {m:#04x}: {n} blip(s) do jogo (todos os alvos, nao so os que voltam) tiveram +0xA9 trocado (ex.: {})", mudou.join(", ")));
            }
        }
        v.passadas += 1;
        if v.cfg.modo == Modo::Longe {
            let vs: Vec<String> = v.voltas.iter().map(|(e, n)| format!("{e:#010x}={n}")).collect();
            let r = format!("ficaram longe {ficou}, movidos {moveu}, voltaram {voltou}, rapidos {}; estilos que voltam: {}", v.rapidos.len(), vs.join(" "));
            if r != v.resumo {
                v.log.push(format!("icones: passada {}: {r}", v.passadas));
                v.resumo = r;
            }
        }
        if alvo.len() != v.ultimo_n {
            v.ultimo_n = alvo.len();
            v.log.push(format!("icones: passada {}: {} blips, modo {:?} sujo {} em {}", v.passadas, itens.len(), v.cfg.modo, v.cfg.sujo as u8, alvo.len()));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn icones_canais_ini() {
        let mut c = Config::default();
        assert_eq!(c.canais, None);
        assert!(c.set("icones_canais", "0"));
        assert_eq!(c.canais, Some(0));
        assert!(c.set("icones_canais", "0x13"));
        assert_eq!(c.canais, Some(0x13));
        assert!(!c.set("icones_canais", "0x20"));
        assert!(!c.set("icones_canais", "abc"));
        assert_eq!(c.canais, Some(0x13));
    }

    use super::*;
    use crate::mem::FakeMem;

    const BASE: u64 = 0x1_4000_0000;

    fn pool(vagas: &[(u32, Option<(u32, u32, u8, u8)>)]) -> FakeMem {
        // (bandeira, Some((estilo, handle, apagando, iniciado)))
        let mut m = FakeMem::default();
        let p = 0x10_0000u64;
        let itens = 0x20_0000u64;
        let band = 0x30_0000u64;
        let tam = 0x150u64;
        m.put_u64(BASE + POOL_PTR as u64, p);
        let mut cab = vec![0u8; 0x40];
        cab[0..8].copy_from_slice(&itens.to_le_bytes());
        cab[8..12].copy_from_slice(&(tam as u32).to_le_bytes());
        cab[0xC..0x10].copy_from_slice(&(vagas.len() as u32).to_le_bytes());
        cab[0x28..0x30].copy_from_slice(&band.to_le_bytes());
        cab[0x30..0x34].copy_from_slice(&0x0000_0001u32.to_le_bytes());
        m.put(p, cab);
        let mut b = Vec::new();
        let mut area = vec![0u8; tam as usize * vagas.len()];
        for (i, (f, it)) in vagas.iter().enumerate() {
            b.extend_from_slice(&f.to_le_bytes());
            if let Some((e, h, ap, ini)) = it {
                let o = i * tam as usize;
                area[o + 0x88..o + 0x8C].copy_from_slice(&e.to_le_bytes());
                area[o + 0x140..o + 0x144].copy_from_slice(&h.to_le_bytes());
                area[o + 0x14A] = *ap;
                area[o + 0x14B] = *ini;
            }
        }
        m.put(band, b);
        m.put(itens, area);
        m
    }

    #[test]
    fn le_o_pool_e_escolhe() {
        let m = pool(&[
            (0x0500_0001, Some((0x1111, 0x05, 0, 1))),       // vaga 0 handle 5 -> ok
            (0x0300_0001, Some((BUSSOLA[0], 0x103, 0, 1))),  // vaga 1, bússola
            (0x0200_0000, Some((0x2222, 0x202, 0, 1))),      // livre (máscara)
            (0x0400_0001, Some((0x3333, 0x304, 1, 1))),      // apagando
            (0x0600_0001, Some((0x4444, 0x999, 0, 1))),      // handle não bate
            (0x0700_0001, Some((0x5555, 0x507, 0, 1))),      // nosso
            (0x0100_0001, Some((0x6666, 0x601, 0, 0))),      // não iniciado
        ]);
        let v = ler(&m, BASE).unwrap();
        let hs: Vec<i32> = v.iter().map(|i| i.handle).collect();
        assert_eq!(hs, vec![0x05, 0x103, 0x507, 0x601]);
        let cfg = Config::padrao();
        assert_eq!(escolher(&v, &cfg, &[0x507]), vec![0x05, 0x601]);
        let mut c2 = cfg.clone();
        assert!(c2.set("icones_manter", "0x1111"));
        assert_eq!(escolher(&v, &c2, &[0x507]), vec![0x601]);
        assert!(listar(&v, &[0x507]).starts_with("4 blips\n"));
        assert!(diagnostico(&m, BASE).contains("ocupadas 6"));
    }

    #[test]
    fn pool_estranho_nao_mexe() {
        let mut m = FakeMem::default();
        m.put_u64(BASE + POOL_PTR as u64, 0x10_0000);
        let mut cab = vec![0u8; 0x40];
        cab[8..12].copy_from_slice(&0x10u32.to_le_bytes());
        cab[0xC..0x10].copy_from_slice(&5u32.to_le_bytes());
        m.put(0x10_0000, cab);
        assert!(ler(&m, BASE).is_err());
    }

    #[test]
    fn tabela_de_estilos() {
        let mut m = FakeMem::default();
        m.put_u64(BASE + ESTILOS_PTR as u64, 0x50_0000);
        m.put(BASE + ESTILOS_N as u64, vec![2, 0]);
        let mut t = vec![0u8; 0x50];
        t[0..4].copy_from_slice(&0x10u32.to_le_bytes());
        t[0x28..0x2C].copy_from_slice(&0x20u32.to_le_bytes());
        m.put(0x50_0000, t);
        let it = vec![Item { vaga: 0, handle: 1, estilo: 0x20, sprite: 0, nome: 0, addr: 0 }];
        let s = estilos(&m, BASE, &it);
        assert!(s.contains("n 2") && s.contains("0x00000020 vivos    1"), "{s}");
    }

    #[test]
    fn cor_e_campos() {
        assert_eq!(rgba_para_u32(0xff0000ff).to_le_bytes(), [0xff, 0, 0, 0xff]);
        assert_eq!(rgba_para_u32(0x11223344).to_le_bytes(), [0x11, 0x22, 0x33, 0x44]);
        assert!(campo_permitido(0xF0) && campo_permitido(0x14C) && campo_permitido(0x88));
        assert!(!campo_permitido(0xB0) && !campo_permitido(0x130) && !campo_permitido(0x140) && !campo_permitido(0x7C));
    }

    #[test]
    fn ini() {
        let mut c = Config::padrao();
        assert!(c.set("icones", "1") && c.ligado);
        assert!(c.set("icones_manter", "0xA, b"));
        assert_eq!(c.manter, vec![0xA, 0xB]);
        assert!(!c.set("icones_escala", "-1"));
        assert!(!c.set("icones_intervalo", "10"));
        assert!(c.set("icones_modo", "remover") && c.modo == Modo::Remover);
        assert!(!c.set("icones_modo", "x"));
        assert!(c.set("icones_modo", "longe") && c.set("icones_longe", "1, 2,3") && c.longe == [1.0, 2.0, 3.0]);
        assert!(!c.set("icones_longe", "1,2"));
        assert!(!c.set("outra", "1"));
    }

    #[test]
    fn ocultar_hashes_sao_joaat_dos_nomes() {
        use crate::cru::joaat;
        assert_eq!(joaat("blip_style_mission"), ESTILO_MISSAO);
        assert_eq!(joaat("blip_modifier_mission"), MOD_MISSAO);
        assert_eq!(joaat("blip_modifier_hidden"), MOD_OCULTO);
        assert!(BLIP_ADD_MODIFIER.rva >= crate::game::BUILD.text_rva.0 && BLIP_ADD_MODIFIER.rva < crate::game::BUILD.text_rva.1);
        assert_ne!(BLIP_ADD_MODIFIER.rva, 0x022D_3120, "PLAYER_ID derruba o jogo");
        // o local do pool do VI:MP aponta para o nosso POOL_PTR: 0x00C1C166 + 7 + disp32
        let disp = i32::from_le_bytes(POOL_SITE_BYTES[3..7].try_into().unwrap()) as i64;
        assert_eq!(POOL_SITE as i64 + 7 + disp, POOL_PTR as i64);
    }

    #[test]
    fn ocultar_chave_padrao_ligada() {
        let mut c = Config::padrao();
        assert!(c.ocultar && c.descrever().contains("icones_ocultar=1"));
        assert!(c.set("icones_ocultar", "0") && !c.ocultar);
        assert!(!c.set("icones_ocultar", "2") && !c.ocultar);
        assert!(c.set("icones_ocultar", "1") && c.ocultar);
    }

    #[test]
    fn ocultar_escolhe_so_os_da_historia() {
        // vagas: 0 missão, 1 relógio, 2 loja com modificador de missão, 3 missão já oculta, 4 loja comum,
        // 5 missão do 6M (nosso), 6 seta do jogador (SEMPRE), 7 bússola
        let estilos = [ESTILO_MISSAO, ESTILO_RELOGIO, 0x1234, ESTILO_MISSAO, 0x1234, ESTILO_MISSAO, SEMPRE[1], BUSSOLA[0]];
        let vagas: Vec<(u32, Option<(u32, u32, u8, u8)>)> =
            estilos.iter().enumerate().map(|(i, e)| (0x0100_0001u32, Some((*e, ((i as u32) << 8) | 1, 0u8, 1u8)))).collect();
        let mut m = pool(&vagas);
        let itens = ler(&m, BASE).unwrap();
        assert_eq!(itens.len(), 8);
        // pilhas: vaga 2 = [loja, MOD_MISSAO]; vaga 3 = [missão, MOD_OCULTO]
        let pilha_em = |m: &mut FakeMem, it: &Item, p: u64, l: &[u32]| {
            let mut b = Vec::new();
            for x in l {
                b.extend_from_slice(&x.to_le_bytes());
            }
            m.put(p, b);
            m.put_front(it.addr + B_PILHA_N, (l.len() as u32).to_le_bytes().to_vec());
            m.put_front(it.addr + B_PILHA, p.to_le_bytes().to_vec());
        };
        pilha_em(&mut m, &itens[2], 0x60_0000, &[0x1234, MOD_MISSAO]);
        pilha_em(&mut m, &itens[3], 0x61_0000, &[ESTILO_MISSAO, MOD_OCULTO]);
        let itens = ler(&m, BASE).unwrap();
        assert_eq!(pilha(&m, &itens[2]), vec![0x1234, MOD_MISSAO]);
        let nossos = [itens[5].handle];
        let cfg = Config::padrao();
        let hs = escolher_ocultar(&m, &itens, &cfg, &nossos);
        assert_eq!(hs, vec![itens[0].handle, itens[1].handle, itens[2].handle]);
        let mut c2 = cfg.clone();
        assert!(c2.set("icones_manter", "0x50a12a3a"));
        assert_eq!(escolher_ocultar(&m, &itens, &c2, &nossos), vec![itens[0].handle, itens[2].handle]);
        assert!(da_historia(ESTILO_MISSAO, &[]) && !da_historia(ESTILO_MISSAO, &[MOD_OCULTO]) && !da_historia(0x1, &[0x2]));
    }

    #[test]
    fn ocultar_confere_handler_e_pool() {
        let mut m = FakeMem::default();
        assert!(conferir_ocultar(&m, BASE).is_err());
        let mut code = vec![0xCCu8; 0x100];
        code[0x46] = 0x48;
        code[0x47] = 0xB9;
        code[0x48..0x50].copy_from_slice(&BLIP_ADD_MODIFIER.hash.to_le_bytes());
        m.put(BASE + BLIP_ADD_MODIFIER.rva as u64, code);
        assert!(conferir_ocultar(&m, BASE).unwrap_err().contains("pool"));
        m.put(BASE + POOL_SITE as u64, POOL_SITE_BYTES.to_vec());
        assert_eq!(conferir_ocultar(&m, BASE), Ok(()));
    }
}
