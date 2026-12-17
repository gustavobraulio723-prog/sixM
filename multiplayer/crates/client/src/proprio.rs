//! `thread_proprio` (nosso próprio thread de script), `thread_proprio_story` (calar o story000), `sem_save`
//! (entrar sem save, sem prólogo) e a rota do motor (largada direta 0x02F5A23A passa pelo slot).
//! Tudo vem da config do DONO DO SERVIDOR (`servidor_cfg.rs`). NADA rodou no jogo.
//!
//! [file] Medido no exe (SHA-256 e95020b2...8993), capstone, 2026-12-16 — detalhes em `docs/thread-proprio.md`:
//! - Pool: `[RVA 0x09DF7858]` vetor de ponteiros, u16 `[RVA 0x09DF7860]` quantidade. Objeto: +0x344 u8 estado,
//!   +0x348 u32 id (0 = livre), +0x34C u32 (0x64 = o laço pula), +0x2B8 u32 hash do nome.
//! - Criar = 0x03DEC030(hash, desc): 1º slot com id 0; `id = [RVA 0x06C6A19C]++` (0x03DEC0C8..0x03DEC0DC);
//!   `vtable[+0x08](this, hash, desc)`. Chamada pela largada 0x029DEA20.
//! - Rodar todos = 0x03DEC110 (de 0x029ED097): id != 0; estado 5/6 -> `vtable[+0x50]`; `[+0x34C]==0x64` -> pula
//!   (0x03DEC1E0); estado 1 -> 0x01C18200 antes; depois `vtable[+0x18](this, arg)` (0x03DEC23A), retorno ignorado.
//! - Interpretador: 0x03DE2048 põe o contexto da VM em `[[gs:0x58]] + 0x1478` antes de 0x03DE2540 -> 0x03DE2550
//!   (nosso gancho) e devolve o antigo depois.
//! - Partida: 0x01B6B6B0 (de 0x0586E500): se modo == 1 e `[RVA 0x09DF77D0]` (nº de saves) > 0 -> +0x1B1 = 1 e
//!   carrega; depois "Story000" com flag de jogo novo `r8b = [+0x1B1] xor 1` (0x01B6B730 `41 80 F0 01`).
//!   `sem_save` troca para `41 80 F0 00`: Story000 parte sem `&NEWGAME` (caminho continuar), sem carregar save.
//! - Motor: 0x02F5A200 monta um descritor zerado e chama a função real 0x029DE990 direto (`E8` em 0x02F5A23A),
//!   sem passar pelo slot 0x06C32278. A ponte 0x03DEC100 é `mov rax,[0x06C32278]; jmp rax`. A rota troca o
//!   destino do `call` para 0x03DEC100: as largadas do motor passam pelo mesmo filtro do mundo branco.

use crate::mem::Mem;

pub const THREAD_ARRAY: u32 = 0x09DF_7858;
pub const THREAD_COUNT: u32 = 0x09DF_7860;
pub const ID_COUNTER: u32 = 0x06C6_A19C;
pub const T_STATE: u64 = 0x344;
pub const T_ID: u64 = 0x348;
pub const T_PULAR: u64 = 0x34C;
pub const T_NAME: u64 = 0x2B8;
pub const PULAR: u32 = 0x64;
pub const VT_RODAR: usize = 0x18 / 8;
/// `vtable[+0x50]` = encerrar. O do jogo (0x0159D6F0 -> 0x029D18B0) lê o programa em `+0x270` e passa para
/// 0x018963D0, que lê `[prog+0x10]`: no nosso slot o programa é 0 -> crash (v86l, 0x01896446). Chamado pelo
/// laço "encerrar todos" 0x03DE0E40 (id != 0 -> `vtable[+0x50]`) e por estado 5/6 em 0x03DEC188.
pub const VT_ENCERRAR: usize = 0x50 / 8;
pub const VT_LEN: usize = 64;
pub const TLS_CTX: u64 = 0x1478;
/// [file] O "contexto atual" em TLS+0x1478 só é lido pelas funções de thread atual em +0x08: 0x04F61F00 faz
/// `rdx=[tls+0x1478]; eax=[[rdx+8]+0x348]` (id do thread atual) e 0x04F61E80 troca o id pelo objeto no mapa
/// id->thread (0x04F61F30). Então o nosso contexto é um bloco nosso com +0x08 = NOSSO objeto do pool.
pub const CTX_THREAD: u64 = 0x08;
pub const CTX_TAM: usize = 0x400;
/// Mapa id -> thread ([file] busca 0x04F61F30, inserção em 0x01C184AD..): u32 capacidade (potência de 2) em
/// 0x098C1840, u32 quantidade em 0x098C1844, ponteiro da tabela em 0x098C1848; entrada de 16 bytes
/// {u32 id (0 = vazio), u32, u64 thread}; posição = fmix32(id) & (cap-1), sondagem +1; trava 0x098C1878
/// (adquire 0x00004B40, solta 0x04D9DAB0). A inserção do jogo cresce a tabela acima de 75% (0x01C18551).
pub const MAPA_CAP: u32 = 0x098C_1840;
pub const MAPA_QTD: u32 = 0x098C_1844;
pub const MAPA_TAB: u32 = 0x098C_1848;
pub const MAPA_TRAVA: u32 = 0x098C_1878;
pub const TRAVA_PEGA: u32 = 0x0000_4B40;
pub const TRAVA_SOLTA: u32 = 0x04D9_DAB0;
/// Código da busca no mapa conferido ao vivo (0x04F61F43: lea rcx,[trava]; call 0x4b40; mov r8d,[cap]).
pub const MAPA_CODIGO: (u32, &str) = (0x04F6_1F43, "488d0d2ef99504e8f12b0afb448b05eaf89504");

pub fn fmix32(id: u32) -> u32 {
    let mut h = id;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

/// Gerenciador de modos ([file] 0x01B6B6C1 grava +0x48 logo no começo da partida 0x01B6B6B0).
pub const GMM: u32 = 0x0AAE_3B70;
pub const GMM_PARTIDA: u64 = 0x48;
/// `_CONTINUE_STORY_MODE` 0x5A927AB28C7653A7: deeplink Story000 SEM `newgame` (docs/entrada-direta.md §3).
pub const CONTINUAR: crate::hud::Nat = crate::hud::Nat { nome: "_CONTINUE_STORY_MODE", hash: 0x5A92_7AB2_8C76_53A7, rva: 0x03CC_F820 };

pub const CODIGO_THREAD: [(u32, &str); 4] = [
    (0x03DE_C0C8, "8b05cee0e702"),
    (0x03DE_C0DC, "898348030000"),
    (0x03DE_C1E0, "83bf4c03000064"),
    (0x03DE_C232, "488b074889f989daff5018"),
];
pub const SEM_SAVE_SITE: u32 = 0x01B6_B730;
pub const SEM_SAVE_ANTES: [u8; 4] = [0x41, 0x80, 0xF0, 0x01];
pub const SEM_SAVE_DEPOIS: [u8; 4] = [0x41, 0x80, 0xF0, 0x00];
pub const SEM_SAVE_CONTEXTO: (u32, &str) = (0x01B6_B723, "488d15a2dfc10441b1014c89f14180f001");
pub const SAVES: u32 = 0x09DF_77D0;

pub const MOTOR_SITE: u32 = 0x02F5_A23A;
/// `call 0x029DE990` no arquivo.
pub const MOTOR_ANTES: [u8; 5] = [0xE8, 0x51, 0x47, 0xA8, 0xFF];
pub const PONTE: u32 = 0x03DE_C100;
pub const PONTE_BYTES: &str = "488b057161e40248ffe0";
pub const SLOT: u32 = 0x06C3_2278;
pub const STUB: u32 = 0x0000_4810;

pub fn motor_depois() -> [u8; 5] {
    let rel = (PONTE as i64 - (MOTOR_SITE as i64 + 5)) as i32;
    let mut b = [0xE8, 0, 0, 0, 0];
    b[1..].copy_from_slice(&rel.to_le_bytes());
    b
}

pub fn nome_hash() -> u32 {
    crate::cru::joaat("multisix")
}

pub fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

pub fn conferir(mem: &dyn Mem, base: u64, trechos: &[(u32, &str)]) -> Result<(), String> {
    for (rva, h) in trechos {
        let want = hex(h);
        match mem.bytes(base + *rva as u64, want.len()) {
            Some(got) if got == want => {}
            _ => return Err(format!("codigo em {rva:#010x} nao bate")),
        }
    }
    Ok(())
}

/// VM de script deste build ([file] interpretador 0x03DE2550): NÃO é o YSC do GTA V. Medido:
/// - contexto da VM (rcx): +0x10 u8 estado (1 = rodando), +0x48 ponteiro do quadro, +0x90 topo da pilha;
/// - quadro: +0x00 ponteiro do código (pc), +0x10 tabela de constantes (u64);
/// - opcode = u16 em [pc]; despacho `jmp [0x06553900 + ((op * 0x3315) & 0xFFFF) * 8]` (0x03DE2601..12);
/// - operandos ofuscados: 8 bytes em pc+2 `xor` constante 0x06178EE0, `vpmullw` por palavra 0x0615957C,
///   `vpshufb` 0x0615C660 (0x03DE258D..BA).
/// - programa do thread em `+0x270`; nele +0x144 u32 quantidade e +0x148 tabela de entradas de 0x18 bytes
///   (u32 chave em +0x08, ordenada; 0x03CE8CEF..0x03CE8D4B e 0x01C1822A..63, que pega `[+0x18]` de cada uma);
///   +0xC8 u32 e +0x100 ponteiro usados na largada por nome (0x03DEC2AD/B3).
pub const PROG: u64 = 0x270;
pub const PROG_QTD: u64 = 0x144;
pub const PROG_TAB: u64 = 0x148;
pub const PROG_ENT: u64 = 0x18;
pub const DESPACHO: u32 = 0x0655_3900;
/// [prog+0xE8] = base do código (o pc salvo é `pc - [prog+0xE8]`, 0x03DE74CB e 0x03DE581B).
pub const PROG_CODIGO: u64 = 0xE8;
/// [prog+0xF0] = pool de dados (tabela do switch: 0x03DE58FA).
pub const PROG_POOL: u64 = 0xF0;
const DUMP_MAX: usize = 16 << 20;

fn linha_hex(t: &mut String, addr: u64, b: &[u8]) {
    for (i, c) in b.chunks(32).enumerate() {
        t.push_str(&format!("{:016x}: ", addr + i as u64 * 32));
        for x in c {
            t.push_str(&format!("{x:02x}"));
        }
        t.push('\n');
    }
}

/// `N dumpscript <hash>`: acha o thread vivo com esse nome no pool e despeja (texto hex) o objeto do thread,
/// o programa (+0x270), a tabela de entradas (+0x148, +0x144 itens) e, de cada entrada, 0x4000 bytes do
/// ponteiro em +0x10 e +0x18 (páginas), mais 0x1000 bytes de cada ponteiro plausível dentro do programa.
pub fn despejar_programa(mem: &dyn Mem, base: u64, hash: u32) -> Result<String, String> {
    let plaus = |p: u64| (0x1_0000..0x7FFF_FFFF_0000).contains(&p);
    let arr = mem.u64(base + THREAD_ARRAY as u64).filter(|p| plaus(*p)).ok_or("pool vazio")?;
    let n = mem.u16(base + THREAD_COUNT as u64).ok_or("contagem")? as u64;
    let obj = (0..n.min(1024))
        .filter_map(|i| mem.u64(arr + i * 8).filter(|p| plaus(*p)))
        .find(|o| mem.u32(o + T_ID).unwrap_or(0) != 0 && mem.u32(o + T_NAME) == Some(hash))
        .ok_or("nenhum thread vivo com esse hash (N scripts lista)")?;
    let prog = mem.u64(obj + PROG).filter(|p| plaus(*p)).ok_or("thread sem programa em +0x270")?;
    let mut t = format!("# multiSIX dumpscript {hash:#010x} thread {obj:#x} programa {prog:#x} base {base:#x}\n# layout: proprio.rs (PROG*)\n");
    t.push_str("## thread (0x440)\n");
    linha_hex(&mut t, obj, &mem.bytes(obj, 0x440).unwrap_or_default());
    let pb = mem.bytes(prog, 0x400).ok_or("programa ilegivel")?;
    t.push_str("## programa (0x400)\n");
    linha_hex(&mut t, prog, &pb);
    // v83u: código ([prog+0xE8], base do pc: 0x03DE74CB) e pool ([prog+0xF0], tabelas de switch: 0x03DE58FA)
    // inteiros, em blocos de 0x1000 até a primeira página ilegível (máx. 16 MiB). tools/vm/disasm.py lê isto.
    for (off, nome) in [(PROG_CODIGO, "codigo"), (PROG_POOL, "pool")] {
        if let Some(p) = mem.u64(prog + off).filter(|p| plaus(*p)) {
            let mut todo = Vec::new();
            while todo.len() < DUMP_MAX {
                match mem.bytes(p + todo.len() as u64, 0x1000) {
                    Some(b) => todo.extend_from_slice(&b),
                    None => break,
                }
            }
            t.push_str(&format!("## {nome} [programa+{off:#x}] -> {p:#x} ({} bytes)\n", todo.len()));
            linha_hex(&mut t, p, &todo);
        }
    }
    let qtd = mem.u32(prog + PROG_QTD).unwrap_or(0).min(4096) as u64;
    let tab = mem.u64(prog + PROG_TAB).filter(|p| plaus(*p));
    if let Some(tab) = tab {
        t.push_str(&format!("## entradas ({qtd} x 0x18) em {tab:#x}\n"));
        linha_hex(&mut t, tab, &mem.bytes(tab, (qtd * 0x18) as usize).unwrap_or_default());
        for i in 0..qtd.min(512) {
            for off in [0x10u64, PROG_ENT] {
                if let Some(p) = mem.u64(tab + i * 0x18 + off).filter(|p| plaus(*p)) {
                    if let Some(b) = mem.bytes(p, 0x4000).or_else(|| mem.bytes(p, 0x1000)) {
                        t.push_str(&format!("## entrada {i} +{off:#x} -> {p:#x}\n"));
                        linha_hex(&mut t, p, &b);
                    }
                }
            }
        }
    }
    for k in 0..0x80u64 {
        let p = u64::from_le_bytes(pb[k as usize * 8..k as usize * 8 + 8].try_into().unwrap());
        if plaus(p) && Some(p) != tab && k * 8 != PROG_CODIGO && k * 8 != PROG_POOL {
            if let Some(b) = mem.bytes(p, 0x1000) {
                t.push_str(&format!("## programa+{:#x} -> {p:#x}\n", k * 8));
                linha_hex(&mut t, p, &b);
            }
        }
    }
    Ok(t)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    /// `thread_proprio = 1`: nosso thread no pool; os módulos rodam nele.
    pub thread: bool,
    /// `thread_proprio_story = 0|1|2`: 1 congela o story000 (+0x34C = 0x64); 2 pede o encerramento (estado 5).
    pub story: u8,
    /// `sem_save = 1`: Story000 sem `&NEWGAME` (sem prólogo), sem carregar save.
    pub sem_save: bool,
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) {
        match k {
            "thread_proprio" => self.thread = v == "1",
            "thread_proprio_story" => self.story = v.parse::<u8>().unwrap_or(0).min(2),
            "sem_save" => self.sem_save = v == "1",
            _ => {}
        }
    }
}

/// Último slot livre, deixando pelo menos outro livre para o jogo.
pub fn escolher_slot(ids: &[u32]) -> Option<usize> {
    let livres: Vec<usize> = ids.iter().enumerate().filter(|(_, id)| **id == 0).map(|(i, _)| i).collect();
    if livres.len() < 2 {
        return None;
    }
    livres.last().copied()
}

pub const TICKS_ANTES_STORY: u64 = 300;

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;

    unsafe extern "system" {
        fn VirtualAlloc(addr: *mut core::ffi::c_void, size: usize, ty: u32, protect: u32) -> *mut core::ffi::c_void;
        fn VirtualProtect(addr: *mut core::ffi::c_void, size: usize, new: u32, old: *mut u32) -> i32;
        fn FlushInstructionCache(p: *mut core::ffi::c_void, addr: *const core::ffi::c_void, size: usize) -> i32;
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
    }

    static BASE: AtomicU64 = AtomicU64::new(0);
    static LIGADO: AtomicBool = AtomicBool::new(false);
    static NOSSO_CTX: AtomicU64 = AtomicU64::new(0);
    static MAPA_ENTRADA: AtomicU64 = AtomicU64::new(0);
    static PARTIDA_TARDE: AtomicBool = AtomicBool::new(false);
    static NOSSO: AtomicU64 = AtomicU64::new(0);
    static VT_ORIGINAL: AtomicU64 = AtomicU64::new(0);
    static TICKS: AtomicU64 = AtomicU64::new(0);
    static STORY_MODO: AtomicU64 = AtomicU64::new(0);
    static MOTOR_FEITO: AtomicBool = AtomicBool::new(false);
    struct Estado {
        story_obj: u64,
        story_pular_antigo: Option<u32>,
        story_feito: bool,
        log: Vec<String>,
    }
    static ESTADO: Mutex<Estado> = Mutex::new(Estado { story_obj: 0, story_pular_antigo: None, story_feito: false, log: Vec::new() });

    fn log(s: String) {
        if let Ok(mut e) = ESTADO.try_lock() {
            if e.log.len() < 256 {
                e.log.push(s);
            }
        }
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().map(|mut e| std::mem::take(&mut e.log)).unwrap_or_default()
    }

    /// O jogo já chamou o nosso thread? Então o gancho do interpretador não roda mais os módulos.
    pub fn ativo() -> bool {
        NOSSO.load(Ordering::Acquire) != 0 && TICKS.load(Ordering::Relaxed) > 0
    }

    /// Do gancho do interpretador (contexto de script do jogo): toma o slot uma vez.
    pub fn do_gancho(base: u64, _ctx: u64) {
        if LIGADO.load(Ordering::Acquire) && NOSSO.load(Ordering::Acquire) == 0 {
            LIGADO.store(false, Ordering::Release);
            match unsafe { tomar_slot(base) } {
                Ok(l) => log(l),
                Err(e) => log(format!("thread_proprio: FALHOU ({e}); módulos continuam no gancho")),
            }
        }
    }

    fn plaus(p: u64) -> bool {
        (0x1_0000..0x7FFF_FFFF_0000).contains(&p)
    }

    unsafe fn tomar_slot(base: u64) -> Result<String, String> {
        let mem = crate::win::SelfMem;
        let arr = mem.u64(base + THREAD_ARRAY as u64).filter(|p| plaus(*p)).ok_or("pool vazio")?;
        let n = mem.u16(base + THREAD_COUNT as u64).ok_or("contagem")? as usize;
        if n == 0 || n > 1024 {
            return Err(format!("contagem do pool estranha ({n})"));
        }
        let mut objs = Vec::with_capacity(n);
        let mut ids = Vec::with_capacity(n);
        for i in 0..n {
            let o = mem.u64(arr + i as u64 * 8).filter(|p| plaus(*p)).ok_or("ponteiro do pool")?;
            objs.push(o);
            ids.push(mem.u32(o + T_ID).ok_or("id")?);
        }
        let i = escolher_slot(&ids).ok_or("menos de 2 slots livres no pool")?;
        let obj = objs[i];
        let vt = mem.u64(obj).filter(|p| plaus(*p)).ok_or("vtable")?;
        let (ini, fim) = crate::game::BUILD.text_rva;
        let mut tabela = [0u64; VT_LEN];
        for (k, t) in tabela.iter_mut().enumerate() {
            *t = mem.u64(vt + k as u64 * 8).unwrap_or(0);
        }
        for k in [1usize, 3, 10] {
            let r = tabela[k].wrapping_sub(base);
            if r < ini as u64 || r >= fim as u64 {
                return Err(format!("vtable[{:#x}] fora de .text", k * 8));
            }
        }
        let rodar_jogo = tabela[VT_RODAR] - base;
        tabela[VT_RODAR] = rodar as *const () as usize as u64;
        tabela[VT_ENCERRAR] = encerrar as *const () as usize as u64;
        let nova = unsafe { VirtualAlloc(std::ptr::null_mut(), VT_LEN * 8, 0x3000, 0x04) } as *mut u64;
        if nova.is_null() {
            return Err("VirtualAlloc".into());
        }
        let contador = (base + ID_COUNTER as u64) as *mut u32;
        unsafe {
            std::ptr::copy_nonoverlapping(tabela.as_ptr(), nova, VT_LEN);
            VT_ORIGINAL.store(vt, Ordering::Release);
            NOSSO.store(obj, Ordering::Release);
            std::ptr::write_volatile((obj + T_NAME) as *mut u32, nome_hash());
            std::ptr::write_volatile((obj + T_PULAR) as *mut u32, 0);
            std::ptr::write_volatile((obj + T_STATE) as *mut u8, 0);
            std::ptr::write_volatile(obj as *mut u64, nova as u64);
            // Igual a 0x03DEC0C8: id = contador++; o id vai POR ÚLTIMO (antes disso o laço nos pula).
            let id = std::ptr::read_volatile(contador);
            std::ptr::write_volatile(contador, id.wrapping_add(1));
            std::ptr::write_volatile((obj + T_ID) as *mut u32, id);
            // Nosso contexto: +0x08 = nosso objeto (o que 0x04F61F00 lê).
            let ctx = VirtualAlloc(std::ptr::null_mut(), CTX_TAM, 0x3000, 0x04) as *mut u64;
            if !ctx.is_null() {
                std::ptr::write(ctx.add(CTX_THREAD as usize / 8), obj);
                NOSSO_CTX.store(ctx as u64, Ordering::Release);
            }
            let mapa = registrar_no_mapa(base, id, obj);
            log(format!("thread_proprio: {mapa}"));
            Ok(format!(
                "thread_proprio: slot {i}/{n} obj {obj:#x} id {id}; vtable do jogo RVA {:#010x} (rodar RVA {rodar_jogo:#010x}) -> nossa {:#x}",
                vt.wrapping_sub(base),
                nova as u64
            ))
        }
    }

    /// Põe (id -> obj) no mapa id->thread, sob a trava do jogo, como a inserção 0x01C184AD faz.
    /// Não cresce a tabela: com 75% ou mais, desiste (log) e as nativas de "thread atual" veem 0.
    unsafe fn registrar_no_mapa(base: u64, id: u32, obj: u64) -> String {
        let mem = crate::win::SelfMem;
        if conferir(&mem, base, &[MAPA_CODIGO]).is_err() {
            return "mapa id->thread: codigo nao bate; nao registrado".into();
        }
        let pega: unsafe extern "system" fn(u64) = unsafe { std::mem::transmute((base + TRAVA_PEGA as u64) as usize) };
        let solta: unsafe extern "system" fn(u64) = unsafe { std::mem::transmute((base + TRAVA_SOLTA as u64) as usize) };
        let trava = base + MAPA_TRAVA as u64;
        unsafe { pega(trava) };
        let r = (|| {
            let cap = mem.u32(base + MAPA_CAP as u64)?;
            let qtd = mem.u32(base + MAPA_QTD as u64)?;
            let tab = mem.u64(base + MAPA_TAB as u64).filter(|p| plaus(*p))?;
            if cap == 0 || !cap.is_power_of_two() || (qtd as u64 + 1) * 100 >= cap as u64 * 75 {
                return Some(format!("mapa id->thread cheio ou estranho (cap {cap} qtd {qtd}); nao registrado"));
            }
            let mut i = fmix32(id) & (cap - 1);
            for _ in 0..cap {
                let e = tab + i as u64 * 16;
                let cur = mem.u32(e)?;
                if cur == 0 || cur == id {
                    unsafe {
                        std::ptr::write_volatile((e + 8) as *mut u64, obj);
                        std::ptr::write_volatile(e as *mut u32, id);
                        if cur == 0 {
                            std::ptr::write_volatile((base + MAPA_QTD as u64) as *mut u32, qtd + 1);
                        }
                    }
                    MAPA_ENTRADA.store(e, Ordering::Release);
                    return Some(format!("registrado no mapa id->thread (entrada {i} de {cap})"));
                }
                i = (i + 1) & (cap - 1);
            }
            Some("mapa id->thread sem vaga".into())
        })();
        unsafe { solta(trava) };
        r.unwrap_or_else(|| "mapa id->thread ilegivel; nao registrado".into())
    }

    unsafe fn tls_base() -> u64 {
        let t: u64;
        unsafe { core::arch::asm!("mov {}, gs:[0x58]", out(reg) t, options(nostack, readonly, preserves_flags)) };
        if t == 0 {
            return 0;
        }
        unsafe { *(t as *const u64) }
    }

    /// vtable+0x18 do nosso slot, chamado pelo jogo em 0x03DEC23A.
    unsafe extern "system" fn rodar(this: u64, _arg: u32) -> u64 {
        let base = BASE.load(Ordering::Relaxed);
        if this != NOSSO.load(Ordering::Acquire) || base == 0 {
            return 0;
        }
        let ctx = NOSSO_CTX.load(Ordering::Relaxed);
        let tls = unsafe { tls_base() };
        if ctx == 0 || tls == 0 {
            return 0;
        }
        let n = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 {
            log(format!("thread_proprio: o jogo chamou NOSSO thread (1º tick); contexto nosso {ctx:#x} (+8 = nosso objeto)"));
        }
        let slot = (tls + TLS_CTX) as *mut u64;
        unsafe {
            let antes = std::ptr::read(slot);
            std::ptr::write(slot, ctx);
            crate::hook::modulos(base, ctx);
            std::ptr::write(slot, antes);
        }
        if n >= TICKS_ANTES_STORY {
            story(base);
        }
        0
    }

    /// vtable+0x50 do nosso slot: o jogo encerra todos os threads (0x03DE0E40, ex.: _CONTINUE_STORY_MODE /
    /// recarga de sessão) ou o nosso tem estado 5/6. NÃO chama o encerrar do jogo (ele lê o programa +0x270,
    /// que não temos). Devolve o slot (id 0, vtable original, mapa) e pede para tomar de novo no próximo
    /// tick do interpretador; até lá os módulos voltam a rodar no gancho.
    unsafe extern "system" fn encerrar(this: u64) -> u64 {
        if this == 0 {
            return 0;
        }
        if this != NOSSO.load(Ordering::Acquire) {
            // Não é mais nosso (já devolvido): só garante que o slot fica livre.
            unsafe { std::ptr::write_volatile((this + T_ID) as *mut u32, 0) };
            return 0;
        }
        for l in restaurar() {
            log(l);
        }
        log("thread_proprio: o jogo encerrou os threads (vtable+0x50); slot devolvido sem tocar no +0x270; toma de novo no próximo tick".into());
        LIGADO.store(true, Ordering::Release);
        0
    }

    fn story(base: u64) {
        let modo = STORY_MODO.load(Ordering::Relaxed);
        if modo == 0 {
            return;
        }
        // v87c: com 0 saves o "continuar" do story000 escurece a tela e só ele clareia de novo
        // (_REVOKE_SCREEN_FADE_OUT só vale para o thread que escureceu). Congelar antes disso = tela
        // preta para sempre (v86l). Só congela depois que o jogador está livre (controle + tela clara
        // há LIVRE_MS, primeira.rs). Sem esse sinal, o story000 nunca é congelado.
        if !crate::primeira::jogador_pronto() {
            return;
        }
        let Ok(mut e) = ESTADO.try_lock() else { return };
        if e.story_feito {
            return;
        }
        let mem = crate::win::SelfMem;
        let alvo = crate::cru::joaat("story000");
        let Some(arr) = mem.u64(base + THREAD_ARRAY as u64).filter(|p| plaus(*p)) else { return };
        let n = mem.u16(base + THREAD_COUNT as u64).unwrap_or(0) as u64;
        for i in 0..n.min(1024) {
            let Some(o) = mem.u64(arr + i * 8).filter(|p| plaus(*p)) else { continue };
            if mem.u32(o + T_ID).unwrap_or(0) == 0 || mem.u32(o + T_NAME) != Some(alvo) {
                continue;
            }
            e.story_feito = true;
            e.story_obj = o;
            if modo == 1 {
                let antigo = mem.u32(o + T_PULAR).unwrap_or(0);
                e.story_pular_antigo = Some(antigo);
                // SAFETY: objeto do pool; campo u32 que o laço 0x03DEC110 só lê.
                unsafe { std::ptr::write_volatile((o + T_PULAR) as *mut u32, PULAR) };
                e.log.push(format!("thread_proprio: story000 CONGELADO (+0x34C {antigo:#x} -> 0x64): vivo, mas o jogo nao roda mais ele"));
            } else {
                unsafe { std::ptr::write_volatile((o + T_STATE) as *mut u8, 5) };
                e.log.push("thread_proprio: story000 estado 5 (o laço do jogo chama o encerrar dele)".into());
            }
            return;
        }
    }

    unsafe fn escrever_codigo(alvo: *mut u8, bytes: &[u8]) -> bool {
        let mut velho = 0u32;
        unsafe {
            if VirtualProtect(alvo.cast(), bytes.len(), 0x40, &mut velho) == 0 {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), alvo, bytes.len());
            VirtualProtect(alvo.cast(), bytes.len(), velho, &mut velho);
            FlushInstructionCache(GetCurrentProcess(), alvo.cast(), bytes.len());
        }
        true
    }

    // ---- v88c: escuro do story000 (fade por (id do thread, chave)) ----
    // [file] VISE cam-hud-streaming + capstone: _INITIATE_SCREEN_FADE_OUT 0x03CD38F0 chama 0x03CE15F0 em
    // 0x03CD3940 (`E8 AB DC 00 00`, 8 args: ecx = chave, ...). O pedido é guardado por (id do thread atual,
    // chave) (0x01DC53D0). _REVOKE_SCREEN_FADE_OUT 0x03CD6350 -> 0x03CDEE60 -> 0x01DC5300(ger, 3, chave) usa o
    // id do thread ATUAL (0x04F61E80 <- [[TLS+0x1478]+8]+0x348). Por isso: gravamos (objeto, id, chave) de cada
    // escurecimento e, para desfazer, chamamos o revogar com o contexto atual apontando para AQUELE thread.
    pub const FADE_SITE: u32 = 0x03CD_3940;
    pub const FADE_SITE_ANTES: [u8; 5] = [0xE8, 0xAB, 0xDC, 0x00, 0x00];
    pub const FADE_IMPL: u32 = 0x03CE_15F0;
    pub const REVOGAR: u32 = 0x03CD_6350;
    const FADES_MAX: usize = 16;
    static FADES: [[AtomicU64; 3]; FADES_MAX] = [const { [const { AtomicU64::new(0) }; 3] }; FADES_MAX];
    static FADES_N: AtomicU64 = AtomicU64::new(0);
    static FADE_CTX: AtomicU64 = AtomicU64::new(0);

    unsafe extern "system" fn fade_out(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64, g: u64, h: u64) -> u64 {
        let base = BASE.load(Ordering::Relaxed);
        unsafe {
            let tls = tls_base();
            if tls != 0 {
                let ctx = std::ptr::read((tls + TLS_CTX) as *const u64);
                if plaus(ctx) {
                    let obj = std::ptr::read((ctx + CTX_THREAD) as *const u64);
                    if plaus(obj) {
                        let id = std::ptr::read((obj + T_ID) as *const u32) as u64;
                        let chave = a & 0xFFFF_FFFF;
                        let n = FADES_N.load(Ordering::Relaxed) as usize;
                        let ja = (0..n.min(FADES_MAX)).any(|i| FADES[i][0].load(Ordering::Relaxed) == obj && FADES[i][1].load(Ordering::Relaxed) == id && FADES[i][2].load(Ordering::Relaxed) == chave);
                        if !ja {
                            let i = n % FADES_MAX;
                            FADES[i][0].store(obj, Ordering::Relaxed);
                            FADES[i][1].store(id, Ordering::Relaxed);
                            FADES[i][2].store(chave, Ordering::Relaxed);
                            FADES_N.store((n + 1) as u64, Ordering::Release);
                        }
                    }
                }
            }
            let f0: unsafe extern "system" fn(u64, u64, u64, u64, u64, u64, u64, u64) -> u64 =
                std::mem::transmute((base + FADE_IMPL as u64) as usize);
            f0(a, b, c, d, e, f, g, h)
        }
    }

    fn ganchar_fade(mem: &dyn Mem, base: u64) -> String {
        let site = base + FADE_SITE as u64;
        if mem.bytes(site, 5).as_deref() != Some(&FADE_SITE_ANTES[..]) {
            return "fade: 0x03CD3940 nao bate; escuro dos scripts nao registrado".into();
        }
        unsafe {
            // Página a menos de 2 GiB do site (o call é rel32): `jmp [rip+0]; abs64`.
            let mut stub: *mut u8 = std::ptr::null_mut();
            let mut a = site.saturating_sub(0x7000_0000) & !0xFFFF;
            while a < site + 0x7000_0000 {
                let p = VirtualAlloc(a as *mut _, 0x1000, 0x3000, 0x40) as *mut u8;
                if !p.is_null() {
                    stub = p;
                    break;
                }
                a += 0x10000;
            }
            if stub.is_null() {
                return "fade: sem pagina perto do jogo; nao registrado".into();
            }
            let mut b = vec![0xFF, 0x25, 0, 0, 0, 0];
            b.extend_from_slice(&(fade_out as *const () as usize as u64).to_le_bytes());
            std::ptr::copy_nonoverlapping(b.as_ptr(), stub, b.len());
            let rel = (stub as i64 - (site as i64 + 5)) as i32;
            let mut novo = [0xE8u8, 0, 0, 0, 0];
            novo[1..].copy_from_slice(&rel.to_le_bytes());
            if !escrever_codigo(site as *mut u8, &novo) {
                return "fade: VirtualProtect falhou".into();
            }
        }
        "fade: escurecimentos dos scripts registrados (0x03CD3940 -> nosso)".into()
    }

    /// Desfaz cada escurecimento registrado como se fosse o próprio thread que pediu. Só thread de script.
    pub fn revogar_escuros(base: u64, ms: u32) -> Vec<String> {
        let mut l = Vec::new();
        let n = (FADES_N.load(Ordering::Acquire) as usize).min(FADES_MAX);
        if n == 0 {
            l.push("fade: nenhum escurecimento de script registrado (o escuro nao veio de _INITIATE_SCREEN_FADE_OUT)".into());
            return l;
        }
        unsafe {
            let mut ctx = FADE_CTX.load(Ordering::Relaxed);
            if ctx == 0 {
                ctx = VirtualAlloc(std::ptr::null_mut(), CTX_TAM, 0x3000, 0x04) as u64;
                if ctx == 0 {
                    return vec!["fade: VirtualAlloc".into()];
                }
                FADE_CTX.store(ctx, Ordering::Relaxed);
            }
            let tls = tls_base();
            if tls == 0 {
                return vec!["fade: sem TLS".into()];
            }
            let slot = (tls + TLS_CTX) as *mut u64;
            for i in 0..n {
                let obj = FADES[i][0].load(Ordering::Relaxed);
                let id = FADES[i][1].load(Ordering::Relaxed) as u32;
                let chave = FADES[i][2].load(Ordering::Relaxed);
                let vivo = std::ptr::read_volatile((obj + T_ID) as *const u32);
                if vivo != id || id == 0 {
                    l.push(format!("fade: thread id {id} (chave {chave:#x}) nao existe mais; pulado"));
                    continue;
                }
                std::ptr::write((ctx + CTX_THREAD) as *mut u64, obj);
                let antes = std::ptr::read(slot);
                std::ptr::write(slot, ctx);
                crate::hook::call_native(base, REVOGAR, &[chave, ms as u64, 0]);
                std::ptr::write(slot, antes);
                l.push(format!("fade: _REVOKE_SCREEN_FADE_OUT chave {chave:#x} como thread id {id} ({obj:#x})"));
            }
        }
        l
    }

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> Vec<String> {
        BASE.store(base, Ordering::Release);
        let mut l = vec![format!("proprio: thread_proprio {} thread_proprio_story {} sem_save {}", cfg.thread as u8, cfg.story, cfg.sem_save as u8)];
        if cfg.sem_save {
            l.push(aplicar_sem_save(mem, base));
        }
        l.push(ganchar_fade(mem, base));
        if cfg.thread {
            match conferir(mem, base, &CODIGO_THREAD) {
                Ok(()) => {
                    STORY_MODO.store(cfg.story as u64, Ordering::Relaxed);
                    LIGADO.store(true, Ordering::Release);
                    l.push("thread_proprio: codigo conferido; o slot e tomado no proximo tick de script".into());
                }
                Err(e) => l.push(format!("thread_proprio: PARADO ({e})")),
            }
        }
        l
    }

    fn aplicar_sem_save(mem: &dyn Mem, base: u64) -> String {
        if mem.bytes(base + SEM_SAVE_SITE as u64, 4).as_deref() == Some(&SEM_SAVE_DEPOIS[..]) {
            return "sem_save: ja aplicado".into();
        }
        let (r, h) = SEM_SAVE_CONTEXTO;
        if let Err(e) = conferir(mem, base, &[(r, h)]) {
            return format!("sem_save: PARADO ({e})");
        }
        // SAFETY: 4 bytes de código conferidos acima.
        if !unsafe { escrever_codigo((base + SEM_SAVE_SITE as u64) as *mut u8, &SEM_SAVE_DEPOIS) } {
            return "sem_save: VirtualProtect falhou".into();
        }
        let saves = mem.u32(base + SAVES as u64).map_or("?".into(), |s| s.to_string());
        // A partida (0x01B6B6B0) já rodou? Ela grava +0x48 do gerenciador logo no começo (0x01B6B6C1).
        let partida = mem.u64(base + GMM as u64).filter(|p| plaus(*p)).and_then(|g| mem.u32(g + GMM_PARTIDA)).unwrap_or(0);
        if partida != 0 {
            PARTIDA_TARDE.store(true, Ordering::Release);
            return format!("sem_save: o cliente chegou DEPOIS da partida (gerenciador +0x48 = {partida:#x}); patch feito e _CONTINUE_STORY_MODE sera pedido uma vez (saves {saves})");
        }
        format!("sem_save: 0x01B6B730 agora 'xor r8b,0' (Story000 sem &NEWGAME, nenhum save copiado); saves no PC: {saves}")
    }

    /// Mundo branco: a largada direta do motor passa a ir pelo slot (filtro). Só depois que o jogo encheu o
    /// slot (antes disso a ponte cairia no `xor eax,eax; ret` e o motor não largaria nada). Chamado no laço.
    pub fn rotear_motor(mem: &dyn Mem, base: u64) -> Option<String> {
        if MOTOR_FEITO.load(Ordering::Acquire) {
            return None;
        }
        let slot = mem.u64(base + SLOT as u64)?;
        if slot == 0 || slot == base + STUB as u64 {
            return None;
        }
        MOTOR_FEITO.store(true, Ordering::Release);
        if let Err(e) = conferir(mem, base, &[(PONTE, PONTE_BYTES)]) {
            return Some(format!("mundo_branco: motor PARADO ({e})"));
        }
        let agora = mem.bytes(base + MOTOR_SITE as u64, 5)?;
        if agora == motor_depois() {
            return Some("mundo_branco: motor ja roteado".into());
        }
        if agora != MOTOR_ANTES {
            return Some("mundo_branco: motor PARADO (0x02F5A23A nao bate)".into());
        }
        // SAFETY: 5 bytes de um `call rel32` conferido; escrita atômica o bastante para um call alinhado? Não:
        // por isso só trocamos o deslocamento de 4 bytes (o E8 fica), uma escrita de u32.
        let ok = unsafe { escrever_codigo((base + MOTOR_SITE as u64 + 1) as *mut u8, &motor_depois()[1..]) };
        Some(if ok {
            "mundo_branco: largada direta do motor (0x02F5A23A) agora passa pelo slot 0x06C32278 (filtrada)".into()
        } else {
            "mundo_branco: motor VirtualProtect falhou".into()
        })
    }

    /// Partida tardia: pede `_CONTINUE_STORY_MODE` uma vez (deeplink Story000 sem newgame). Chamado no laço.
    pub fn continuar_tarde(mem: &dyn Mem, base: u64) -> Option<String> {
        if !PARTIDA_TARDE.swap(false, Ordering::AcqRel) {
            return None;
        }
        // Uma vez por processo do jogo (a variável de ambiente sobrevive à recarga do cliente).
        if std::env::var_os("SIXM_CONTINUAR_PEDIDO").is_some() {
            return None;
        }
        // SAFETY: só este laço do cliente mexe nesta variável.
        unsafe { std::env::set_var("SIXM_CONTINUAR_PEDIDO", "1") };
        // v90c: NÃO pede mais (com a partida já feita, recarregar a sessão encerrava todos os threads e
        // não clareava a tela). O patch vale na próxima abertura.
        if true {
            return Some("sem_save: partida ja feita; _CONTINUE_STORY_MODE NAO pedido (v90c), vale na proxima abertura".into());
        }
        if !crate::cru::conferir_hash(mem, base, CONTINUAR.rva, CONTINUAR.hash) {
            return Some("sem_save: _CONTINUE_STORY_MODE nao bate; nada pedido".into());
        }
        Some(match crate::hook::run_native(base, CONTINUAR.rva, &[], 1, 1, std::time::Duration::from_secs(5)) {
            Ok(_) => "sem_save: _CONTINUE_STORY_MODE pedido (Story000 continuar, sem prologo)".into(),
            Err(e) => format!("sem_save: _CONTINUE_STORY_MODE falhou ({e})"),
        })
    }

    /// Só na saída da DLL (win.rs), NÃO no encerrar do thread.
    pub fn restaurar_fade() -> Vec<String> {
        let mut l = Vec::new();
        let base = BASE.load(Ordering::Acquire);
        if base != 0 {
            let site = (base + FADE_SITE as u64) as *mut u8;
            // SAFETY: site do jogo conferido em ganchar_fade; volta o call original antes da DLL sair.
            if unsafe { std::ptr::read_volatile(site) } == 0xE8
                && unsafe { std::slice::from_raw_parts(site, 5) } != FADE_SITE_ANTES
                && unsafe { escrever_codigo(site, &FADE_SITE_ANTES) }
            {
                l.push("fade: 0x03CD3940 devolvido".into());
            }
        }
        l
    }

    pub fn restaurar() -> Vec<String> {
        let mut l = Vec::new();
        let obj = NOSSO.swap(0, Ordering::AcqRel);
        if obj != 0 {
            unsafe {
                std::ptr::write_volatile((obj + T_ID) as *mut u32, 0);
                std::ptr::write_volatile(obj as *mut u64, VT_ORIGINAL.load(Ordering::Acquire));
            }
            let e = MAPA_ENTRADA.swap(0, Ordering::AcqRel);
            if e != 0 {
                // A entrada fica (sondagem linear), mas sem objeto: a busca devolve 0 para o nosso id.
                unsafe { std::ptr::write_volatile((e + 8) as *mut u64, 0) };
            }
            l.push(format!("thread_proprio: slot devolvido depois de {} ticks", TICKS.swap(0, Ordering::Relaxed)));
        }
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.story_pular_antigo.take() {
                unsafe { std::ptr::write_volatile((e.story_obj + T_PULAR) as *mut u32, v) };
                l.push("thread_proprio: story000 descongelado".into());
            }
            e.story_feito = false;
        }
        l
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[test]
    fn encerrar_e_trocado_na_vtable() {
        // 0x03DE0E64 / 0x03DEC1A2: `call [rax+0x50]`; tomar_slot confere vtable[0x50] em .text.
        assert_eq!(VT_ENCERRAR, 10);
        assert!(VT_ENCERRAR < VT_LEN && VT_RODAR != VT_ENCERRAR);
    }

    #[test]
    fn config() {
        let mut c = Config::default();
        assert_eq!(c, Config { thread: false, story: 0, sem_save: false });
        c.set("thread_proprio", "1");
        c.set("thread_proprio_story", "9");
        c.set("sem_save", "1");
        assert_eq!(c, Config { thread: true, story: 2, sem_save: true });
    }

    #[test]
    fn fmix32_igual_ao_jogo() {
        // passos de 0x04F61F5F..0x04F61F81: shr 16/xor, *0x85ebca6b, shr 13/xor, *0xc2b2ae35, shr 16/xor
        assert_eq!(fmix32(0), 0);
        assert_eq!(fmix32(1), 0x514E_28B7);
        assert_eq!(hex(MAPA_CODIGO.1).len(), 19);
    }

    #[test]
    fn slot_deixa_um_livre() {
        assert_eq!(escolher_slot(&[5, 0, 7]), None);
        assert_eq!(escolher_slot(&[5, 0, 7, 0, 0]), Some(4));
    }

    #[test]
    fn sem_save_e_motor_batem_com_o_arquivo() {
        let c = hex(SEM_SAVE_CONTEXTO.1);
        assert_eq!(&c[c.len() - 4..], &SEM_SAVE_ANTES);
        assert_eq!(SEM_SAVE_CONTEXTO.0 + c.len() as u32 - 4, SEM_SAVE_SITE);
        // call original: 0x02F5A23F + 0xFFA84751 = 0x029DE990
        let rel = i32::from_le_bytes(MOTOR_ANTES[1..].try_into().unwrap());
        assert_eq!((MOTOR_SITE as i64 + 5 + rel as i64) as u32, 0x029D_E990);
        assert_eq!(motor_depois(), [0xE8, 0xC1, 0x1E, 0xE9, 0x00]);
        // ponte: mov rax,[rip+0x02e46171] em 0x03DEC100 -> 0x03DEC107 + disp = slot
        assert_eq!(0x03DE_C107u32 + 0x02E4_6171, SLOT);
    }

    #[test]
    fn conferir_le_a_memoria() {
        let mut m = FakeMem::default();
        m.put(0x1000 + 0x03DE_C1E0, hex("83bf4c03000064"));
        assert!(conferir(&m, 0x1000, &[(0x03DE_C1E0, "83bf4c03000064")]).is_ok());
        assert!(conferir(&m, 0x1000, &[(0x03DE_C1E0, "83bf4c03000065")]).is_err());
    }
}
