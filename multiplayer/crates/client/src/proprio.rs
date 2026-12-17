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
pub const VT_LEN: usize = 64;
pub const TLS_CTX: u64 = 0x1478;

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
    static ULTIMO_CTX: AtomicU64 = AtomicU64::new(0);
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

    /// Do gancho do interpretador (qualquer script): guarda o contexto e toma o slot uma vez.
    pub fn do_gancho(base: u64, ctx: u64) {
        if ctx != 0 {
            ULTIMO_CTX.store(ctx, Ordering::Relaxed);
        }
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
            Ok(format!(
                "thread_proprio: slot {i}/{n} obj {obj:#x} id {id}; vtable do jogo RVA {:#010x} (rodar RVA {rodar_jogo:#010x}) -> nossa {:#x}",
                vt.wrapping_sub(base),
                nova as u64
            ))
        }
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
        let ctx = ULTIMO_CTX.load(Ordering::Relaxed);
        let tls = unsafe { tls_base() };
        if ctx == 0 || tls == 0 {
            return 0;
        }
        let n = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 {
            log(format!("thread_proprio: o jogo chamou NOSSO thread (1º tick); contexto VM {ctx:#x}"));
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

    fn story(base: u64) {
        let modo = STORY_MODO.load(Ordering::Relaxed);
        if modo == 0 {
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

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> Vec<String> {
        BASE.store(base, Ordering::Release);
        let mut l = vec![format!("proprio: thread_proprio {} thread_proprio_story {} sem_save {}", cfg.thread as u8, cfg.story, cfg.sem_save as u8)];
        if cfg.sem_save {
            l.push(aplicar_sem_save(mem, base));
        }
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

    pub fn restaurar() -> Vec<String> {
        let mut l = Vec::new();
        let obj = NOSSO.swap(0, Ordering::AcqRel);
        if obj != 0 {
            unsafe {
                std::ptr::write_volatile((obj + T_ID) as *mut u32, 0);
                std::ptr::write_volatile(obj as *mut u64, VT_ORIGINAL.load(Ordering::Acquire));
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
    fn config() {
        let mut c = Config::default();
        assert_eq!(c, Config { thread: false, story: 0, sem_save: false });
        c.set("thread_proprio", "1");
        c.set("thread_proprio_story", "9");
        c.set("sem_save", "1");
        assert_eq!(c, Config { thread: true, story: 2, sem_save: true });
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
