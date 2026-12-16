//! Canais de exibição do blip (byte +0xA9) — o que decide ONDE um blip aparece. Medição + opção
//! `blip_so_mapa` (DESLIGADA por padrão). Estado 2026-12-16: NADA disto rodou no jogo.
//!
//! ## MEDIDO NO ARQUIVO (`game_scarlett_master.exe`, SHA-256 e95020b2...8993; capstone)
//! - Cada blip do pool (item de 0x150 bytes, ponteiro RVA 0x07BC6828) tem em **+0xA9** uma máscara de
//!   "canais" (vistas) onde ele entra. Quem GRAVA: `0x01558FC0` (RVA; chamado pela propriedade de estilo
//!   "canais", vtable -> `0x01558FB0`), uma vez ao aplicar o estilo; cada bit vem de um teste no dado do estilo
//!   (`0x001D6340(dado, hash do canal)` = padrão do estilo XOR "o hash está no conjunto"):
//!     bit 0 = hash 0xB8F9BAF0 = joaat("radar")      -> lista de bits em `gerente+0x998`
//!     bit 1 = hash 0x0D90A8D1 = joaat("pausemap")   -> lista em `gerente+0xB38`
//!     bit 2 = hash 0xC06E0B70 (nome DESCONHECIDO)   -> lista em `gerente+0xCD8`
//!     bit 3 = hash 0xDECFFE48 = joaat("compass")    -> lista em `gerente+0xE78`
//!     bit 4 = hash 0xA69555D4 = joaat("legend")     (sem lista; `0x02A72CC0` testa o bit 4 com um teste de distância)
//!   Blip novo nasce com +0xA9 = 0xFF (`0x02A584E0`); sem dado de estilo o escritor deixa 0xFF (`0x0155907A`).
//!   Tabela dos 5 hashes no arquivo: pares (chave, hash) em `.rdata 0x0630E4C0..0x0630E4F8`; `0x00427C60` converte
//!   hash -> índice (radar 0, pausemap 1, c06e0b70 2, compass 3, legend 4); `0x00A1B0D0` converte hash -> lista.
//! - Quem LÊ por quadro: o classificador `0x006C6350` (laço do pool em lotes de 64, `0x006C63F2`). Para cada blip
//!   com `(u16 [+0x114] & 0x2023) == 3` (bit 0 = registrado, bit 1 = já atualizado; 0x20 e 0x2000 = fora), liga o
//!   bit do blip em até 4 listas por canal conforme os bits 0..3 de +0xA9. Cada vista (minimapa, mapa de pausa,
//!   ...) só percorre a lista do SEU canal (`0x00A1B0D0` -> `0x0556AD60`), o hash do canal vem do dado da vista
//!   (RPF, NÃO está no exe). Prioridades por canal (i32, padrão -100) gravadas em +0x8C radar, +0x90 pausemap,
//!   +0x94 canal2, +0x98 compass por `0x0116ED60`.
//!
//! ## ASSUMIDO (NÃO medido; é o que o teste do jogo tem de dizer)
//! - Que o ícone 3D flutuante do mundo é o mesmo blip lido por UM destes canais (candidato mais provável:
//!   bit 2, o canal sem nome; segundo: bit 3). Pode também NÃO depender de +0xA9 (outro sistema), e nesse caso o
//!   teste `blipcanalteste` mostra o ícone ainda lá com a máscara 0x00.
//! - Que o jogo não regrava +0xA9 depois de criado (só o escritor acima o grava; a opção refaz a cada 1 s mesmo assim).
//!
//! ## DESCONHECIDO
//! - Nome do canal 0xC06E0B70; que vista usa cada canal; se o bit 4 é "legenda" mesmo (o hash bate com joaat("legend")).
//!
//! Comandos (`sixm-cmd.txt`, só com `blips = 1`): `N blipmundo [raio_m]`, `N blipcanal <handle hex|todos> <máscara hex>`,
//! `N blipcanalteste [segundos]`. Ini: `blip_so_mapa = 0|1`, `blip_mascara = 0x13` (ver `blip.rs`).

use crate::icones::Item;
use crate::mem::Mem;

pub const B_REGISTRO_PRIO: u64 = 0x8C;
pub const B_CATEGORIA: u64 = 0x110;
pub const B_FLAGS: u64 = 0x114;
pub const B_CANAIS: u64 = 0xA9;
pub const B_COR_DESENHO: u64 = 0xF0;
pub const B_COR_FUNDO: u64 = 0xF4;
/// Bits 0..4 de +0xA9 são os canais; 5..7 ficam como estão (o escritor não mexe neles).
pub const MASCARA_CANAIS: u8 = 0x1F;
/// Padrão de `blip_so_mapa = 1`: radar + pausemap + legend (bits 0, 1, 4); tira canal2 (bit 2) e compass (bit 3).
/// ASSUMIDO: bit 2 ou 3 é o do ícone 3D (ver acima). Se o teste mostrar outro bit, mudar com `blip_mascara`.
pub const MASCARA_SO_MAPA: u8 = 0x13;

/// (nome, hash do canal). Nomes com `joaat(nome) == hash` conferidos no teste; o 3º não tem nome conhecido.
pub const CANAIS: [(&str, u32); 5] = [
    ("radar", 0xB8F9_BAF0),
    ("pausemap", 0x0D90_A8D1),
    ("canal2?", 0xC06E_0B70),
    ("compass", 0xDECF_FE48),
    ("legend", 0xA695_55D4),
];

/// `0x006C64B4..0x006C6560` (classificador por quadro; lê [+0x114] e +0xA9). Bytes do arquivo.
pub const CLASSIFICADOR_RVA: u32 = 0x006C_64B4;
pub const CLASSIFICADOR_BYTES: [u8; 172] = [
    0x41, 0x0F, 0xB7, 0x84, 0x24, 0x14, 0x01, 0x00, 0x00, 0x25, 0x23, 0x20, 0x00, 0x00, 0x66, 0x83, 0xF8, 0x03, 0x75, 0xD1, 0x41, 0x8A,
    0x84, 0x24, 0xA9, 0x00, 0x00, 0x00, 0xA8, 0x01, 0x74, 0x19, 0x89, 0xF2, 0xB9, 0x01, 0x00, 0x00, 0x00, 0xFF, 0x43, 0x34, 0xC4, 0xE2,
    0x49, 0xF7, 0xC9, 0xC1, 0xEA, 0x05, 0x09, 0x8C, 0x97, 0x98, 0x09, 0x00, 0x00, 0xA8, 0x02, 0x74, 0x19, 0x89, 0xF2, 0xB9, 0x01, 0x00,
    0x00, 0x00, 0xFF, 0x43, 0x38, 0xC4, 0xE2, 0x49, 0xF7, 0xC9, 0xC1, 0xEA, 0x05, 0x09, 0x8C, 0x97, 0x38, 0x0B, 0x00, 0x00, 0xA8, 0x04,
    0x74, 0x19, 0x89, 0xF2, 0xB9, 0x01, 0x00, 0x00, 0x00, 0xFF, 0x43, 0x3C, 0xC4, 0xE2, 0x49, 0xF7, 0xC9, 0xC1, 0xEA, 0x05, 0x09, 0x8C,
    0x97, 0xD8, 0x0C, 0x00, 0x00, 0xA8, 0x08, 0x0F, 0x84, 0x6A, 0xFF, 0xFF, 0xFF, 0x4C, 0x89, 0xE1, 0xB2, 0x03, 0xE8, 0xB7, 0x09, 0xBA,
    0x04, 0x83, 0xF8, 0xA8, 0x0F, 0x84, 0x57, 0xFF, 0xFF, 0xFF, 0x89, 0xF1, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xFF, 0x43, 0x40, 0xC4, 0xE2,
    0x49, 0xF7, 0xC0, 0xC1, 0xE9, 0x05, 0x09, 0x84, 0x8F, 0x78, 0x0E, 0x00, 0x00, 0xE9, 0x39, 0xFF, 0xFF, 0xFF,
];

/// `0x01558FC0..0x01559071` (escritor de +0xA9 a partir do dado do estilo). Bytes do arquivo.
pub const ESCRITOR_RVA: u32 = 0x0155_8FC0;
pub const ESCRITOR_BYTES: [u8; 177] = [
    0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0x48, 0x85, 0xD2, 0x0F, 0x84, 0xA6, 0x00, 0x00, 0x00, 0x48, 0x89,
    0xD7, 0x48, 0x89, 0xD1, 0xBA, 0xF0, 0xBA, 0xF9, 0xB8, 0xE8, 0x5C, 0xD3, 0xC7, 0xFE, 0x40, 0x8A, 0xAE, 0xA9, 0x00, 0x00, 0x00, 0x48,
    0x89, 0xF9, 0xBA, 0xD1, 0xA8, 0x90, 0x0D, 0x40, 0x80, 0xE5, 0xFE, 0x40, 0x08, 0xC5, 0x40, 0x88, 0xAE, 0xA9, 0x00, 0x00, 0x00, 0xE8,
    0x3A, 0xD3, 0xC7, 0xFE, 0x89, 0xC3, 0x40, 0x80, 0xE5, 0xFD, 0x48, 0x89, 0xF9, 0xBA, 0x70, 0x0B, 0x6E, 0xC0, 0x00, 0xC3, 0x40, 0x08,
    0xEB, 0x88, 0x9E, 0xA9, 0x00, 0x00, 0x00, 0xE8, 0x1C, 0xD3, 0xC7, 0xFE, 0x89, 0xC5, 0x80, 0xE3, 0xFB, 0x48, 0x89, 0xF9, 0xBA, 0x48,
    0xFE, 0xCF, 0xDE, 0x40, 0xC0, 0xE5, 0x02, 0x40, 0x08, 0xDD, 0x40, 0x88, 0xAE, 0xA9, 0x00, 0x00, 0x00, 0xE8, 0xFC, 0xD2, 0xC7, 0xFE,
    0x89, 0xC3, 0x40, 0x80, 0xE5, 0xF7, 0x48, 0x89, 0xF9, 0xBA, 0xD4, 0x55, 0x95, 0xA6, 0xC0, 0xE3, 0x03, 0x40, 0x08, 0xEB, 0x88, 0x9E,
    0xA9, 0x00, 0x00, 0x00, 0xE8, 0xDD, 0xD2, 0xC7, 0xFE, 0x80, 0xE3, 0xEF, 0xC0, 0xE0, 0x04, 0x08, 0xD8, 0x88, 0x86, 0xA9, 0x00, 0x00,
    0x00,
];

/// Confere na imagem viva os dois trechos do arquivo em que o modelo acima se apoia.
pub fn conferir(mem: &dyn Mem, base: u64) -> Result<(), String> {
    if mem.bytes(base + CLASSIFICADOR_RVA as u64, CLASSIFICADOR_BYTES.len()).is_none_or(|b| b != CLASSIFICADOR_BYTES) {
        return Err(format!("os bytes em {CLASSIFICADOR_RVA:#010x} (classificador de canais) nao sao os do arquivo"));
    }
    if mem.bytes(base + ESCRITOR_RVA as u64, ESCRITOR_BYTES.len()).is_none_or(|b| b != ESCRITOR_BYTES) {
        return Err(format!("os bytes em {ESCRITOR_RVA:#010x} (escritor de canais) nao sao os do arquivo"));
    }
    Ok(())
}

/// "radar+pausemap+..." dos bits 0..4; "(nenhum)" se vazio.
pub fn nomes(mascara: u8) -> String {
    let v: Vec<&str> = CANAIS.iter().enumerate().filter(|(i, _)| mascara & (1 << i) != 0).map(|(_, (n, _))| *n).collect();
    if v.is_empty() { "(nenhum)".into() } else { v.join("+") }
}

/// Novo valor de +0xA9: troca só os bits 0..4 e deixa 5..7 como estão.
pub fn nova_mascara(atual: u8, canais: u8) -> u8 {
    (atual & !MASCARA_CANAIS) | (canais & MASCARA_CANAIS)
}

/// [file] o classificador só põe o blip nas listas se `(flags & 0x2023) == 3`.
pub fn classificado(flags: u16) -> bool {
    flags & 0x2023 == 3
}

/// Um blip do pool lido de uma vez (0x150 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct Leitura {
    pub item: Item,
    pub canais: u8,
    pub flags: u16,
    pub categoria: u32,
    /// radar, pausemap, canal2, compass (i32; -100 = padrão).
    pub prio: [i32; 4],
    pub cores: (u32, u32),
    pub nosso: bool,
}

pub fn ler_um(mem: &dyn Mem, it: &Item, nossos: &[i32]) -> Option<Leitura> {
    let b = mem.bytes(it.addr, 0x150)?;
    let u32_em = |o: u64| u32::from_le_bytes(b[o as usize..o as usize + 4].try_into().unwrap());
    let mut prio = [0i32; 4];
    for (k, p) in prio.iter_mut().enumerate() {
        *p = u32_em(B_REGISTRO_PRIO + 4 * k as u64) as i32;
    }
    Some(Leitura {
        item: it.clone(),
        canais: b[B_CANAIS as usize],
        flags: u16::from_le_bytes([b[B_FLAGS as usize], b[B_FLAGS as usize + 1]]),
        categoria: u32_em(B_CATEGORIA),
        prio,
        cores: (u32_em(B_COR_DESENHO), u32_em(B_COR_FUNDO)),
        nosso: nossos.contains(&it.handle),
    })
}

pub fn ler_todos(mem: &dyn Mem, itens: &[Item], nossos: &[i32]) -> Vec<Leitura> {
    itens.iter().filter_map(|i| ler_um(mem, i, nossos)).collect()
}

/// Uma linha por blip (para a lista dos mais próximos).
pub fn linha(l: &Leitura, dist: Option<f32>) -> String {
    let d = dist.map_or("?".to_string(), |d| format!("{d:.0} m"));
    format!(
        "  {:#x} {d} estilo {:#010x} sprite {:#010x} canais {:#04x} [{}] flags {:#06x}{} cat {:#010x} prio {},{},{},{} cores {:#010x}/{:#010x}{}",
        l.item.handle,
        l.item.estilo,
        l.item.sprite,
        l.canais,
        nomes(l.canais),
        l.flags,
        if classificado(l.flags) { "" } else { " (FORA das listas)" },
        l.categoria,
        l.prio[0],
        l.prio[1],
        l.prio[2],
        l.prio[3],
        l.cores.0,
        l.cores.1,
        if l.nosso { " (6M)" } else { "" }
    )
}

/// Resumo do pool inteiro: quantos blips por máscara de canais e por estilo. Mostra de uma vez quais
/// combinações de canais o jogo usa (os que NÃO têm o bit 2, por exemplo, são candidatos a "sem 3D").
pub fn resumo(ls: &[Leitura]) -> String {
    use std::collections::BTreeMap;
    let mut por: BTreeMap<u8, (usize, BTreeMap<u32, usize>)> = BTreeMap::new();
    let mut fora = 0usize;
    for l in ls {
        if !classificado(l.flags) {
            fora += 1;
        }
        let e = por.entry(l.canais).or_default();
        e.0 += 1;
        *e.1.entry(l.item.estilo).or_default() += 1;
    }
    let mut s = format!("pool com {} blips; {} ficam FORA das listas por canal (flags & 0x2023 != 3)\n", ls.len(), fora);
    for (m, (n, estilos)) in por {
        let mut v: Vec<(u32, usize)> = estilos.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let top: Vec<String> = v.iter().take(8).map(|(e, c)| format!("{e:#010x}x{c}")).collect();
        s.push_str(&format!("  canais {m:#04x} [{}]: {n} blips; estilos {}{}\n", nomes(m), top.join(" "), if v.len() > 8 { " ..." } else { "" }));
    }
    s
}

/// Os `n` mais próximos (distância 2D em metros) de `(handle, dist)`; sem distância (None) vão para o fim.
pub fn mais_proximos<'a>(ls: &'a [Leitura], dist: &std::collections::HashMap<i32, f32>, raio: f32, n: usize) -> Vec<(&'a Leitura, f32)> {
    let mut v: Vec<(&Leitura, f32)> = ls.iter().filter_map(|l| dist.get(&l.item.handle).map(|d| (l, *d))).filter(|(_, d)| *d <= raio).collect();
    v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    v.truncate(n);
    v
}

/// Passos do teste automático: (descrição, canais ligados no passo). Controle primeiro: com 0x00 o blip some de
/// TODAS as vistas por canal; se o ícone 3D continuar, ele não depende de +0xA9.
pub const PASSOS: [(&str, u8); 6] = [
    ("controle: nenhum canal (0x00)", 0x00),
    ("so radar (0x01)", 0x01),
    ("so pausemap (0x02)", 0x02),
    ("so canal2? (0x04)", 0x04),
    ("so compass (0x08)", 0x08),
    ("so legend (0x10)", 0x10),
];
/// Pausa (máscara original) entre passos e antes do primeiro.
pub const PAUSA_S: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fase {
    Preparo,
    Passo(usize),
    Pausa(usize),
    Fim,
}

/// Em que fase do teste está, `ms` depois do começo (cada passo dura `seg` s, depois `PAUSA_S` s de pausa).
pub fn fase(ms: u64, seg: u32) -> Fase {
    let pausa = PAUSA_S as u64 * 1000;
    if ms < pausa {
        return Fase::Preparo;
    }
    let t = ms - pausa;
    let passo = seg as u64 * 1000;
    let ciclo = passo + pausa;
    let i = (t / ciclo) as usize;
    if i >= PASSOS.len() {
        return Fase::Fim;
    }
    if t % ciclo < passo { Fase::Passo(i) } else { Fase::Pausa(i) }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    static INICIO: OnceLock<Instant> = OnceLock::new();
    /// -1 = `blip_so_mapa` desligado; senão a máscara (bits 0..4).
    static SO_MAPA: AtomicI32 = AtomicI32::new(-1);
    static PENDENTE: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Estado> = Mutex::new(Estado::vazio());

    #[derive(Default)]
    struct Estado {
        medir: Option<([f32; 3], f32)>,
        canais: Vec<(Option<i32>, u8)>,
        teste: Option<Teste>,
    }

    struct Teste {
        inicio_ms: u64,
        seg: u32,
        originais: Vec<(i32, u8)>,
        ultima: Option<Fase>,
    }

    impl Estado {
        const fn vazio() -> Estado {
            Estado { medir: None, canais: Vec::new(), teste: None }
        }
    }

    fn agora_ms() -> u64 {
        INICIO.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    /// Chamado por `blip::vivo::iniciar`. Com `so_mapa` ligado confere os bytes do arquivo; se não baterem,
    /// a opção fica desligada. Devolve linhas de log.
    pub fn configurar(so_mapa: Option<u8>, mem: &dyn Mem, base: u64) -> Vec<String> {
        let _ = INICIO.get_or_init(Instant::now);
        SO_MAPA.store(-1, Ordering::Release);
        let Some(m) = so_mapa else { return vec![] };
        let m = m & MASCARA_CANAIS;
        match conferir(mem, base).and_then(|_| crate::icones::conferir(mem, base)) {
            Ok(()) => {
                SO_MAPA.store(m as i32, Ordering::Release);
                vec![format!("blip: so_mapa LIGADO: canais {m:#04x} [{}] em todo blip do 6M (experimental, nunca rodou no jogo)", nomes(m))]
            }
            Err(e) => vec![format!("blip: so_mapa PARADO: {e}")],
        }
    }

    pub fn pedir_medir(pos: [f32; 3], raio: f32) {
        if let Ok(mut g) = ESTADO.lock() {
            g.medir = Some((pos, raio));
            PENDENTE.store(true, Ordering::Release);
        }
    }

    pub fn pedir_canal(handle: Option<i32>, mascara: u8) {
        if let Ok(mut g) = ESTADO.lock() {
            g.canais.push((handle, mascara));
            PENDENTE.store(true, Ordering::Release);
        }
    }

    pub fn pedir_teste(seg: u32) {
        if let Ok(mut g) = ESTADO.lock() {
            g.teste = Some(Teste { inicio_ms: agora_ms(), seg, originais: Vec::new(), ultima: None });
            PENDENTE.store(true, Ordering::Release);
        }
    }

    /// Barato (só atômicos): o gancho de scripts roda isto centenas de vezes por segundo.
    pub fn precisa() -> bool {
        PENDENTE.load(Ordering::Acquire) || (SO_MAPA.load(Ordering::Acquire) >= 0 && agora_ms() >= ULTIMO_MS.load(Ordering::Relaxed) + 1000)
    }

    fn escrever(addr: u64, v: u8) {
        // SAFETY: `addr` = item do pool lido agora (blip NOSSO, +0x14A == 0) + 0xA9, dentro dos 0x150 bytes; o jogo
        // só lê/grava este byte por quadro (classificador) e ao aplicar estilo, e escritas de 1 byte são atômicas.
        let w = unsafe { &*(addr as *const std::sync::atomic::AtomicU8) };
        w.store(v, Ordering::SeqCst);
    }

    fn achar_nossos(base: u64, nossos: &[i32]) -> Vec<Leitura> {
        if nossos.is_empty() {
            return vec![];
        }
        let m = crate::win::SelfMem;
        let Ok(itens) = crate::icones::ler(&m, base) else { return vec![] };
        let itens: Vec<Item> = itens.into_iter().filter(|i| nossos.contains(&i.handle)).collect();
        ler_todos(&m, &itens, nossos)
    }

    pub fn script_tick(base: u64, nossos: &[i32]) -> Vec<String> {
        let mut log = Vec::new();
        let m = crate::win::SelfMem;
        let Ok(mut g) = ESTADO.lock() else { return log };
        let agora = agora_ms();
        let fase_nova = g.teste.as_ref().and_then(|t| {
            let f = fase(agora.saturating_sub(t.inicio_ms), t.seg);
            (t.ultima != Some(f)).then_some(f)
        });
        let so = SO_MAPA.load(Ordering::Acquire);
        let so_devido = g.teste.is_none() && so >= 0 && agora >= ULTIMO_MS.load(Ordering::Relaxed) + 1000;
        if !(g.medir.is_some() || !g.canais.is_empty() || fase_nova.is_some() || so_devido) {
            PENDENTE.store(g.teste.is_some(), Ordering::Release);
            return log;
        }
        if let Err(e) = conferir(&m, base) {
            if g.medir.is_some() || !g.canais.is_empty() || g.teste.is_some() {
                log.push(format!("blipmundo: PARADO: {e}"));
            }
            g.medir = None;
            g.canais.clear();
            g.teste = None;
            SO_MAPA.store(-1, Ordering::Release);
            PENDENTE.store(false, Ordering::Release);
            return log;
        }
        if let Some((pos, raio)) = g.medir.take() {
            log.extend(medir(base, pos, raio, nossos));
        }
        for (h, mask) in std::mem::take(&mut g.canais) {
            let alvos = achar_nossos(base, nossos);
            let alvos: Vec<&Leitura> = alvos.iter().filter(|l| h.is_none_or(|h| l.item.handle == h)).collect();
            if alvos.is_empty() {
                log.push("blipcanal: nenhum blip do 6M com esse handle (ver N blips, marca (6M); `todos` = todos os nossos)".into());
            }
            for l in alvos {
                let novo = nova_mascara(l.canais, mask);
                escrever(l.item.addr + B_CANAIS, novo);
                log.push(format!("blipcanal: {:#x} +0xA9 {:#04x} [{}] -> {:#04x} [{}]", l.item.handle, l.canais, nomes(l.canais), novo, nomes(novo)));
            }
        }
        if let (Some(f), Some(t)) = (fase_nova, g.teste.as_mut()) {
            let alvos = achar_nossos(base, nossos);
            if alvos.is_empty() && t.originais.is_empty() {
                log.push("blipcanalteste: nenhum blip do 6M vivo; crie um antes (N blip aqui <estilo> 900) e repita".into());
                g.teste = None;
                PENDENTE.store(false, Ordering::Release);
                return log;
            }
            if t.originais.is_empty() {
                t.originais = alvos.iter().map(|l| (l.item.handle, l.canais)).collect();
            }
            let restaurar = |t: &Teste| {
                for l in &alvos {
                    if let Some(o) = t.originais.iter().find(|o| o.0 == l.item.handle) {
                        escrever(l.item.addr + B_CANAIS, o.1);
                    }
                }
            };
            match f {
                Fase::Preparo => log.push(format!(
                    "blipcanalteste: PREPARO ({PAUSA_S} s, tudo como estava): {} passos de {} s, pausa de {PAUSA_S} s entre eles. Olhe o icone 3D, o minimapa e o mapa",
                    PASSOS.len(),
                    t.seg
                )),
                Fase::Passo(i) => {
                    for l in &alvos {
                        escrever(l.item.addr + B_CANAIS, nova_mascara(l.canais, PASSOS[i].1));
                    }
                    log.push(format!("blipcanalteste: PASSO {}/{} AGORA: {} (por {} s)", i + 1, PASSOS.len(), PASSOS[i].0, t.seg));
                }
                Fase::Pausa(i) => {
                    restaurar(t);
                    log.push(format!("blipcanalteste: pausa depois do passo {}/{} (canais como antes)", i + 1, PASSOS.len()));
                }
                Fase::Fim => {
                    restaurar(t);
                    log.push("blipcanalteste: FIM (canais como antes)".into());
                }
            }
            t.ultima = Some(f);
            if f == Fase::Fim {
                g.teste = None;
            }
        } else if so_devido {
            ULTIMO_MS.store(agora, Ordering::Relaxed);
            for l in achar_nossos(base, nossos) {
                let novo = nova_mascara(l.canais, so as u8);
                if novo != l.canais {
                    escrever(l.item.addr + B_CANAIS, novo);
                    log.push(format!("blip: so_mapa {:#x} +0xA9 {:#04x} [{}] -> {:#04x} [{}]", l.item.handle, l.canais, nomes(l.canais), novo, nomes(novo)));
                }
            }
        }
        PENDENTE.store(g.teste.is_some() || g.medir.is_some() || !g.canais.is_empty(), Ordering::Release);
        log
    }

    /// `N blipmundo`: resumo do pool + os blips mais próximos do jogador (distância 2D por GET_BLIP_COORDS,
    /// o mesmo que `icones.rs` já chama) + despejo completo (0x150 bytes) do nosso e dos 3 mais próximos do jogo,
    /// com as diferenças byte a byte. Só leitura.
    fn medir(base: u64, pos: [f32; 3], raio: f32, nossos: &[i32]) -> Vec<String> {
        let m = crate::win::SelfMem;
        if let Err(e) = crate::icones::conferir(&m, base) {
            return vec![format!("blipmundo: PARADO: {e}")];
        }
        let itens = match crate::icones::ler(&m, base) {
            Ok(v) => v,
            Err(e) => return vec![format!("blipmundo: PARADO: {e}")],
        };
        let ls = ler_todos(&m, &itens, nossos);
        let mut dist = std::collections::HashMap::new();
        for it in itens.iter().take(1500) {
            // SAFETY: GET_BLIP_COORDS conferido por `icones::conferir`; (int @0) -> 16 bytes; pool, sem handler
            // (como `icones.rs` já chama a cada passada).
            let r = unsafe { crate::hook::call_native(base, crate::icones::GET_BLIP_COORDS.rva, &[it.handle as u32 as u64]) };
            let (x, y) = (f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32));
            if (x == 0.0 && y == 0.0) || !x.is_finite() || !y.is_finite() {
                continue;
            }
            dist.insert(it.handle, ((x - pos[0]).powi(2) + (y - pos[1]).powi(2)).sqrt());
        }
        let mut out = vec![format!("blipmundo: jogador em {:.1} {:.1} {:.1}, raio {raio} m; {} blips com posicao de {}\n{}", pos[0], pos[1], pos[2], dist.len(), itens.len(), resumo(&ls).trim_end())];
        let perto = mais_proximos(&ls, &dist, raio, 14);
        let mut txt = format!("blipmundo: {} blips do jogo a ate {raio} m (mais perto primeiro):\n", perto.iter().filter(|(l, _)| !l.nosso).count());
        for (l, d) in &perto {
            txt.push_str(&linha(l, Some(*d)));
            txt.push('\n');
        }
        for l in ls.iter().filter(|l| l.nosso) {
            txt.push_str(&linha(l, dist.get(&l.item.handle).copied()));
            txt.push('\n');
        }
        out.push(txt.trim_end().to_string());
        let nosso = ls.iter().find(|l| l.nosso).map(|l| l.item.handle);
        let jogo: Vec<i32> = perto.iter().filter(|(l, _)| !l.nosso).take(3).map(|(l, _)| l.item.handle).collect();
        if jogo.is_empty() {
            out.push("blipmundo: nenhum blip do jogo com posicao dentro do raio; aumente o raio (N blipmundo 300)".into());
        }
        for g in jogo {
            let hs: Vec<i32> = nosso.into_iter().chain(std::iter::once(g)).collect();
            out.push(format!("blipmundo: despejo {}\n{}", if nosso.is_some() { "(nosso, jogo)" } else { "(jogo)" }, crate::icones::blipdump(&m, base, &itens, &hs).trim_end()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leitura(handle: i32, estilo: u32, canais: u8, flags: u16, nosso: bool) -> Leitura {
        Leitura {
            item: Item { vaga: 0, handle, estilo, sprite: 0, nome: 0, addr: 0x1000 + handle as u64 },
            canais,
            flags,
            categoria: 0,
            prio: [-100; 4],
            cores: (0, 0),
            nosso,
        }
    }

    #[test]
    fn hashes_dos_canais_sao_joaat_dos_nomes() {
        for (n, h) in CANAIS {
            if n == "canal2?" {
                continue; // nome desconhecido
            }
            assert_eq!(crate::cru::joaat(n), h, "{n}");
        }
    }

    #[test]
    fn nomes_e_mascara() {
        assert_eq!(nomes(0x13), "radar+pausemap+legend");
        assert_eq!(nomes(0xE8 & 0x1F), "compass");
        assert_eq!(nomes(0), "(nenhum)");
        // bits 5..7 ficam como estão
        assert_eq!(nova_mascara(0xFF, 0x13), 0xF3);
        assert_eq!(nova_mascara(0xE8, 0x13), 0xF3);
        assert_eq!(nova_mascara(0xFF, 0x00), 0xE0);
        assert_eq!(nova_mascara(0x00, 0xFF), 0x1F);
        assert_eq!(MASCARA_SO_MAPA & 0x04, 0, "so_mapa tira o canal2");
    }

    #[test]
    fn classificador() {
        assert!(classificado(0x0093)); // valor visto no despejo do jogo (blip 0x1)
        assert!(classificado(0x0003));
        assert!(!classificado(0x0001));
        assert!(!classificado(0x0023));
        assert!(!classificado(0x2003));
    }

    #[test]
    fn fases_do_teste() {
        assert_eq!(fase(0, 10), Fase::Preparo);
        assert_eq!(fase(4_999, 10), Fase::Preparo);
        assert_eq!(fase(5_000, 10), Fase::Passo(0));
        assert_eq!(fase(14_999, 10), Fase::Passo(0));
        assert_eq!(fase(15_000, 10), Fase::Pausa(0));
        assert_eq!(fase(19_999, 10), Fase::Pausa(0));
        assert_eq!(fase(20_000, 10), Fase::Passo(1));
        let fim = 5_000 + PASSOS.len() as u64 * 15_000;
        assert_eq!(fase(fim - 1, 10), Fase::Pausa(PASSOS.len() - 1));
        assert_eq!(fase(fim, 10), Fase::Fim);
    }

    #[test]
    fn resumo_e_proximos() {
        let ls = vec![
            leitura(1, 0xAAAA_AAAA, 0xFF, 0x93, false),
            leitura(2, 0xAAAA_AAAA, 0xFF, 0x93, false),
            leitura(3, 0xBBBB_BBBB, 0xF7, 0x93, false),
            leitura(4, 0xCCCC_CCCC, 0xFF, 0x23, false),
            leitura(5, 0xDDDD_DDDD, 0xFB, 0x93, true),
        ];
        let r = resumo(&ls);
        assert!(r.contains("pool com 5 blips; 1 ficam FORA"), "{r}");
        assert!(r.contains("canais 0xff [radar+pausemap+canal2?+compass+legend]: 3 blips; estilos 0xaaaaaaaax2 0xccccccccx1"), "{r}");
        assert!(r.contains("canais 0xf7"), "{r}");
        let mut d = std::collections::HashMap::new();
        d.insert(1, 50.0f32);
        d.insert(2, 5.0);
        d.insert(3, 500.0);
        d.insert(5, 1.0);
        let p = mais_proximos(&ls, &d, 100.0, 10);
        assert_eq!(p.iter().map(|(l, _)| l.item.handle).collect::<Vec<_>>(), vec![5, 2, 1]);
        assert!(linha(p[0].0, Some(p[0].1)).contains("(6M)"));
        assert!(linha(&ls[3], None).contains("FORA das listas"));
    }

    #[test]
    fn le_um_blip_do_pool() {
        use crate::mem::FakeMem;
        let mut m = FakeMem::default();
        let mut b = vec![0u8; 0x150];
        b[0xA9] = 0xF3;
        b[0x114] = 0x93;
        b[0x8C..0x90].copy_from_slice(&(-5i32).to_le_bytes());
        b[0x110..0x114].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        m.put(0x5000, b);
        let it = Item { vaga: 0, handle: 9, estilo: 1, sprite: 2, nome: 0, addr: 0x5000 };
        let l = ler_um(&m, &it, &[9]).unwrap();
        assert_eq!((l.canais, l.flags, l.categoria, l.prio[0], l.nosso), (0xF3, 0x93, 0x1234_5678, -5, true));
        assert_eq!(ler_um(&m, &Item { addr: 0x9000, ..it }, &[]), None);
    }

    #[test]
    fn conferir_exige_os_bytes_do_arquivo() {
        use crate::mem::FakeMem;
        const BASE: u64 = 0x1_4000_0000;
        let mut m = FakeMem::default();
        assert!(conferir(&m, BASE).is_err());
        m.put(BASE + CLASSIFICADOR_RVA as u64, CLASSIFICADOR_BYTES.to_vec());
        assert!(conferir(&m, BASE).is_err());
        m.put(BASE + ESCRITOR_RVA as u64, ESCRITOR_BYTES.to_vec());
        assert!(conferir(&m, BASE).is_ok());
        let mut ruim = CLASSIFICADOR_BYTES.to_vec();
        ruim[24] = 0xAA; // o disp32 de +0xA9
        let mut m2 = FakeMem::default();
        m2.put(BASE + CLASSIFICADOR_RVA as u64, ruim);
        m2.put(BASE + ESCRITOR_RVA as u64, ESCRITOR_BYTES.to_vec());
        assert!(conferir(&m2, BASE).is_err());
    }

    /// Se o exe do jogo estiver na máquina, os bytes embutidos têm de ser os do arquivo (e as posições de +0xA9 e
    /// dos hashes são as que o texto acima afirma).
    #[test]
    fn bytes_batem_com_o_exe_se_ele_existir() {
        let p = "/mnt/user-data/uploads/GTA VI +Executavel by The Fox/game_scarlett_master.exe";
        let Ok(exe) = std::fs::read(p) else { return };
        // seção .text: RVA 0x1000 -> raw 0x400
        let raw = |rva: u32| (rva - 0x1000 + 0x400) as usize;
        let c = raw(CLASSIFICADOR_RVA);
        assert_eq!(&exe[c..c + CLASSIFICADOR_BYTES.len()], &CLASSIFICADOR_BYTES[..]);
        let e = raw(ESCRITOR_RVA);
        assert_eq!(&exe[e..e + ESCRITOR_BYTES.len()], &ESCRITOR_BYTES[..]);
        // imediatos dos hashes no escritor, na ordem radar, pausemap, c06e0b70, compass, a69555d4
        let esc = &ESCRITOR_BYTES[..];
        for (_, h) in CANAIS {
            let pat = h.to_le_bytes();
            assert!(esc.windows(4).any(|w| w == pat), "{h:#x}");
        }
    }
}
