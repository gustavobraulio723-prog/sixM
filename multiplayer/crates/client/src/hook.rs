//! Script-thread bridge: an inline hook on the game's script interpreter entry,
//! used to run native handlers on a game script thread.
//!
//! The hook is installed only on request. Every other thread is suspended while
//! the first bytes of the function are replaced, and the patch is retried if any
//! thread is executing inside those bytes.

use crate::game;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[repr(C)]
struct ThreadEntry32 {
    size: u32,
    usage: u32,
    thread_id: u32,
    owner_process_id: u32,
    base_pri: i32,
    delta_pri: i32,
    flags: u32,
}

#[repr(C, align(16))]
struct Context([u8; 0x4D0]);
const CONTEXT_FLAGS_OFF: usize = 0x30;
const CONTEXT_RIP_OFF: usize = 0xF8;
const CONTEXT_CONTROL: u32 = 0x0010_0001;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
    fn Thread32First(snap: *mut c_void, e: *mut ThreadEntry32) -> i32;
    fn Thread32Next(snap: *mut c_void, e: *mut ThreadEntry32) -> i32;
    fn OpenThread(access: u32, inherit: i32, tid: u32) -> *mut c_void;
    fn SuspendThread(h: *mut c_void) -> u32;
    fn ResumeThread(h: *mut c_void) -> u32;
    fn GetThreadContext(h: *mut c_void, ctx: *mut Context) -> i32;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn VirtualAlloc(addr: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn VirtualProtect(addr: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(p: *mut c_void, addr: *const c_void, size: usize) -> i32;
}

const PATCH_LEN: usize = game::SCRIPT_INTERP_PROLOGUE.len();

static TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
pub static TICKS: AtomicU64 = AtomicU64::new(0);
static BASE: AtomicU64 = AtomicU64::new(0);

/// Calls one native handler right now. Only valid on a game script thread
/// (inside the interpreter hook).
///
/// # Safety
/// `rva` must be a native handler of the validated build and `args` must follow its cell layout.
pub unsafe fn call_native(base: u64, rva: u32, args: &[u64]) -> [u64; 4] {
    let mut cells = [0u64; 32];
    let n = args.len().min(32);
    cells[..n].copy_from_slice(&args[..n]);
    let mut results = [0u64; 8];
    let mut ctx = NativeCtx { args: cells.as_mut_ptr(), result: results.as_mut_ptr(), arg_count: n as i32, reserved: 0 };
    let handler: unsafe extern "system" fn(*mut NativeCtx) = unsafe { std::mem::transmute((base + rva as u64) as usize) };
    unsafe { handler(&mut ctx) };
    [results[0], results[1], results[2], results[3]]
}

pub fn job_pending() -> bool {
    PENDING.load(Ordering::Relaxed)
}

pub fn installed() -> bool {
    INSTALLED.load(Ordering::Acquire)
}

/// The engine's native call frame. Layout from the VISE source (core_dll.cpp,
/// Gta6NativeCallCtx); every handler starts with `cmp dword ptr [rcx+10h], 0`.
#[repr(C)]
struct NativeCtx {
    args: *mut u64,
    result: *mut u64,
    arg_count: i32,
    reserved: i32,
}

pub struct Job {
    pub handler: usize,
    pub args: Vec<u64>,
    /// How many more times to run it (one per script tick that takes it).
    pub remaining: u32,
    /// Minimum time between runs.
    pub every: Duration,
    pub next: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct JobResult {
    pub runs: u32,
    pub script_thread: usize,
    pub os_thread: u32,
    pub results: [u64; 4],
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static RESULT: Mutex<Option<JobResult>> = Mutex::new(None);
static PENDING: AtomicBool = AtomicBool::new(false);

/// Names of the timed slots in `detour` (perf line every 10 s in the log).
/// v189: o slot 17 se chamava "proprio" mas media mundo_vazio + mapa_inteiro (o log de 20/12 culpava o thread próprio);
/// agora "vazio" = mundo_vazio e "mapa" = mapa_inteiro.
pub const PERF_NAMES: [&str; PERF_SLOTS] = [
    "job", "puppet", "cru", "pvp", "combat", "blip", "icones", "dev", "zerado", "clima", "hud", "pausa", "carro", "modelo", "armas", "autosave",
    "primeira", "vazio", "camera", "cena", "objeto", "mapa",
];
pub const PERF_SLOTS: usize = 22;
static PERF_NS: [AtomicU64; PERF_SLOTS] = [const { AtomicU64::new(0) }; PERF_SLOTS];
static PERF_MAX_NS: [AtomicU64; PERF_SLOTS] = [const { AtomicU64::new(0) }; PERF_SLOTS];
static PERF_TICKS: AtomicU64 = AtomicU64::new(0);

/// v189: "este tick é do story000?" com 1 leitura por tick (antes 2 leituras por módulo; mapa_inteiro.rs).
static STORY: crate::mapa_inteiro::CacheStory = crate::mapa_inteiro::CacheStory::new();

#[inline]
fn anotar(slot: usize, ns: u64) {
    PERF_NS[slot].fetch_add(ns, Ordering::Relaxed);
    // só escreve o pior quando é pior (leitura simples; o fetch_max sempre escrevia na linha de cache dividida)
    if ns > PERF_MAX_NS[slot].load(Ordering::Relaxed) {
        PERF_MAX_NS[slot].fetch_max(ns, Ordering::Relaxed);
    }
}

/// Tempo de um módulo solto (compatível com linhas antigas; o gancho e `modulos` usam `Volta`).
#[allow(dead_code)]
#[inline]
fn timed(slot: usize, f: impl FnOnce()) {
    let t = Instant::now();
    f();
    anotar(slot, t.elapsed().as_nanos() as u64);
}

/// v189: tempos em cadeia: 1 relógio por módulo (antes 2). O gancho roda ~3500 vezes/s com ~12 módulos cada.
struct Volta(Instant);

impl Volta {
    #[inline]
    fn new() -> Self {
        Volta(Instant::now())
    }
    #[inline]
    fn run(&mut self, slot: usize, f: impl FnOnce()) {
        f();
        let agora = Instant::now();
        anotar(slot, agora.saturating_duration_since(self.0).as_nanos() as u64);
        self.0 = agora;
    }
}

/// mundo_vazio e mapa_inteiro só agem no tick do story000: confere 1 vez (com cache) e só então chama os dois
/// (cada um confere o nome de novo, como antes).
#[inline]
fn modulos_story(v: &mut Volta, base: u64, a: u64, tick: u64) {
    let mut story = false;
    v.run(17, || {
        story = STORY.e_story(&crate::win::SelfMem, a, tick);
        if story {
            crate::mundo_vazio::vivo::script_tick(base, a);
        }
    });
    if story {
        v.run(21, || crate::mapa_inteiro::vivo::script_tick(base, a));
    }
}

/// Time spent inside our part of the script hook since the last call, per slot:
/// (ticks, [(name, total ms, worst single tick ms)]). Resets the counters.
pub fn perf_take() -> (u64, Vec<(&'static str, f64, f64)>) {
    let ticks = PERF_TICKS.swap(0, Ordering::Relaxed);
    let v = (0..PERF_SLOTS)
        .map(|i| {
            let ns = PERF_NS[i].swap(0, Ordering::Relaxed);
            let max = PERF_MAX_NS[i].swap(0, Ordering::Relaxed);
            (PERF_NAMES[i], ns as f64 / 1e6, max as f64 / 1e6)
        })
        .collect();
    (ticks, v)
}

unsafe extern "system" fn detour(a: usize, b: usize, c: usize, d: usize) -> u64 {
    let tick = TICKS.fetch_add(1, Ordering::Relaxed);
    PERF_TICKS.fetch_add(1, Ordering::Relaxed);
    if PENDING.load(Ordering::Acquire) {
        // v189: o relógio do "job" só quando há job (antes 2 relógios + 2 escritas em todo tick)
        let job_t = Instant::now();
        // try_lock: script threads run in parallel; only one takes the job, none waits.
        if let Ok(mut slot) = JOB.try_lock() {
            let now = Instant::now();
            if let Some(job) = slot.as_mut().filter(|j| now >= j.next) {
                let mut args = [0u64; 32];
                let n = job.args.len().min(32);
                args[..n].copy_from_slice(&job.args[..n]);
                let mut results = [0u64; 8];
                let mut ctx = NativeCtx { args: args.as_mut_ptr(), result: results.as_mut_ptr(), arg_count: n as i32, reserved: 0 };
                // SAFETY: `handler` is a native handler RVA checked against the image by the caller.
                let handler: unsafe extern "system" fn(*mut NativeCtx) = unsafe { std::mem::transmute(job.handler) };
                unsafe { handler(&mut ctx) };
                job.remaining -= 1;
                job.next = now + job.every;
                let finished = job.remaining == 0;
                if let Ok(mut r) = RESULT.lock() {
                    let prev_runs = r.as_ref().map_or(0, |r| r.runs);
                    *r = Some(JobResult {
                        runs: prev_runs + 1,
                        script_thread: a,
                        os_thread: unsafe { GetCurrentThreadId() },
                        results: [results[0], results[1], results[2], results[3]],
                    });
                }
                if finished {
                    *slot = None;
                    PENDING.store(false, Ordering::Release);
                }
            }
        }
        anotar(0, job_t.elapsed().as_nanos() as u64);
    }
    let base = BASE.load(Ordering::Relaxed);
    // thread_proprio (proprio.rs): guarda o contexto e toma o slot; quando o NOSSO thread roda, os módulos
    // saem daqui e rodam lá (não dependem mais do story000).
    crate::proprio::vivo::do_gancho(base, a as u64);
    if !crate::proprio::vivo::ativo() {
        modulos(base, a as u64);
    } else if a != 0 {
        let mut v = Volta::new();
        // v100m: com o nosso thread ligado, SÓ o personagem (modelo.rs) roda aqui, no tick do script real:
        // criar ped precisa do token de tarefa do programa deste script (o nosso thread não tem programa:
        // "nenhum script criou o ped"). Antes de qualquer pedido o tick sai logo (LIGADO=0 ou fila vazia).
        // O crash atribuído ao v93c (crashes-10.log, 13:13 UTC) é larp+0x22D3143 = PLAYER_ID chamado
        // pelo primeira.rs (corrigido no v99c); o +0x1852c69 é de 14/12 (SET_ENTITY_AS_MISSION_ENTITY
        // dos bonecos antigos). O carro (carro.rs) continua fora daqui.
        v.run(13, || crate::modelo::vivo::script_tick(base, a as u64));
        // v157: corpo OTHER (npc.rs): criar o ped precisa do token do programa deste script, como o modelo.rs
        v.run(13, || crate::npc::vivo::script_tick(base, a as u64));
        // v177: bonecos dos outros jogadores: a criação precisa do token do programa deste script (como o npc.rs)
        v.run(1, || crate::puppet::spawn_tick(base, a as u64));
        // v181: objetos (objeto.rs): criar precisa do token do programa deste script, como os bonecos
        v.run(20, || crate::objeto::vivo::script_tick(base, a as u64));
        // camera.rs: CREATE_CAMERA_WITH_PARAMS precisa do handler do script atual (o nosso thread não tem):
        // roda também no tick dos scripts reais (cria só quando 0x00A54D90 != 0 neste tick).
        v.run(18, || crate::camera::vivo::script_tick(base));
        // v170: blips (blip.rs): BLIP_ADD_FOR_COORDS/REMOVE_BLIP precisam do handler do script atual, que o nosso
        // thread não tem (v169c no jogo: "esperando um script com handler" para sempre). Roda também aqui.
        v.run(5, || crate::blip::vivo::script_tick(base));
        // cena.rs (v134): animações por cenário, como a câmera, no tick do script real
        v.run(19, || crate::cena::vivo::script_tick(base));
        // v137: troca Jason/Lucia (precisa de thread de script de verdade, como a câmera)
        v.run(19, || crate::protagonista::vivo::script_tick(base));
        // v140 mundo_vazio: só age no tick do story000 (o pedido fica preso ao script que chama)
        // v189: mundo_vazio + mapa_inteiro só no tick do story000 (1 leitura com cache em vez de 4 por tick)
        modulos_story(&mut v, base, a as u64, tick);
        // v140: roupa (roupa.rs): a busca da coleção precisa do token do programa, como o personagem
        v.run(13, || crate::roupa::vivo::script_tick(base, a as u64));
    }
    // SAFETY: the trampoline holds the original first bytes and jumps back into the function.
    let original: unsafe extern "system" fn(usize, usize, usize, usize) -> u64 =
        unsafe { std::mem::transmute(TRAMPOLINE.load(Ordering::Acquire)) };
    unsafe { original(a, b, c, d) }
}

/// Os ticks dos módulos. Chamado pelo gancho do interpretador ou pelo nosso thread (`proprio.rs`).
pub fn modulos(base: u64, a: u64) {
    let a = a as usize;
    let mut v = Volta::new();
    v.run(1, || crate::puppet::script_tick(base, a as u64));
    v.run(2, || crate::cru::vivo::script_tick(base, a as u64));
    v.run(3, || crate::pvp::vivo::script_tick(base));
    v.run(4, || crate::combat::vivo::script_tick(base));
    v.run(5, || crate::blip::vivo::script_tick(base));
    v.run(6, || crate::icones::vivo::script_tick(base));
    v.run(7, || crate::dev::vivo::script_tick(base));
    // morte instantânea (morte.rs): todo tick, para levantar o personagem no mesmo quadro em que o jogo matou (antes do zerado,
    // que contaria a volta da morte como nascimento)
    v.run(8, || crate::morte::vivo::script_tick(base));
    v.run(8, || crate::zerado::vivo::script_tick(base));
    v.run(8, || crate::vida::vivo::script_tick(base));
    v.run(12, || crate::combustivel::vivo::script_tick(base));
    v.run(12, || crate::veiculo::vivo::script_tick(base));
    v.run(12, || crate::painel::vivo::script_tick(base));
    v.run(12, || crate::projecao::vivo::script_tick(base));
    v.run(12, || crate::palco::vivo::script_tick(base));
    v.run(9, || crate::clima::vivo::script_tick(base));
    v.run(10, || crate::hud::vivo::script_tick(base));
    v.run(11, || crate::pausa::vivo::script_tick(base));
    // v94c: voltou a rodar só aqui (o v93c rodava no tick do script real e crashava ao abrir: nativa
    // 0x03C12F42 lendo 0 vinda do gancho 0x03DE2054, crashes-10.log).
    v.run(12, || crate::carro::vivo::script_tick(base, a as u64));
    // Com o nosso thread ligado o personagem roda no gancho do script real (detour acima), nunca aqui:
    // o nosso thread não tem programa, então criar o ped daria NoToken para sempre.
    if !crate::proprio::vivo::ativo() {
        v.run(13, || crate::modelo::vivo::script_tick(base, a as u64));
        v.run(13, || crate::npc::vivo::script_tick(base, a as u64));
        v.run(13, || crate::roupa::vivo::script_tick(base, a as u64));
        v.run(20, || crate::objeto::vivo::script_tick(base, a as u64));
    }
    v.run(14, || crate::armas::vivo::script_tick(base));
    v.run(14, || crate::esquiva::vivo::script_tick(base));
    v.run(15, || crate::autosave::vivo::script_tick(base));
    v.run(16, || crate::primeira::vivo::script_tick(base));
    v.run(16, || crate::historia_save::vivo::script_tick(base, a as u64));
    modulos_story(&mut v, base, a as u64, TICKS.load(Ordering::Relaxed));
    v.run(18, || crate::camera::vivo::script_tick(base));
    v.run(19, || crate::cena::vivo::script_tick(base));
    v.run(19, || crate::protagonista::vivo::script_tick(base));
}

fn abs_jump(to: u64) -> [u8; 14] {
    let mut j = [0xFF, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    j[6..].copy_from_slice(&to.to_le_bytes());
    j
}

/// Installs the hook. `Ok` also when it was already installed.
pub fn install(base: u64) -> Result<(), String> {
    if INSTALLED.load(Ordering::Acquire) {
        return Ok(());
    }
    BASE.store(base, Ordering::Release);
    let target = (base + game::SCRIPT_INTERP as u64) as *mut u8;
    // SAFETY: target is inside the validated game image; reading PATCH_LEN bytes of code.
    let live = unsafe { std::slice::from_raw_parts(target, PATCH_LEN) };
    if live != game::SCRIPT_INTERP_PROLOGUE {
        return Err("script interpreter prologue does not match this build (already hooked by something else?)".into());
    }

    // SAFETY: plain allocation of one executable page for the trampoline.
    let tramp = unsafe { VirtualAlloc(std::ptr::null_mut(), 0x1000, 0x3000, 0x40) } as *mut u8;
    if tramp.is_null() {
        return Err("VirtualAlloc for the trampoline failed".into());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(game::SCRIPT_INTERP_PROLOGUE.as_ptr(), tramp, PATCH_LEN);
        let back = abs_jump(target as u64 + PATCH_LEN as u64);
        std::ptr::copy_nonoverlapping(back.as_ptr(), tramp.add(PATCH_LEN), back.len());
    }
    TRAMPOLINE.store(tramp as usize, Ordering::Release);

    let mut patch = [0x90u8; PATCH_LEN];
    patch[..14].copy_from_slice(&abs_jump(detour as *const () as usize as u64));

    write_site(target, &patch)?;
    INSTALLED.store(true, Ordering::Release);
    Ok(())
}

/// Puts the original bytes back. The trampoline stays allocated: a thread may still be in it.
pub fn uninstall() -> Result<(), String> {
    if !INSTALLED.load(Ordering::Acquire) {
        return Ok(());
    }
    let target = (BASE.load(Ordering::Acquire) + game::SCRIPT_INTERP as u64) as *mut u8;
    write_site(target, &game::SCRIPT_INTERP_PROLOGUE)?;
    INSTALLED.store(false, Ordering::Release);
    Ok(())
}

/// Replaces the first bytes of the interpreter while every other thread is suspended and none
/// of them is executing inside those bytes.
fn write_site(target: *mut u8, patch: &[u8; PATCH_LEN]) -> Result<(), String> {
    write_code(target, patch)
}

/// v106: same as `write_site` for any length (all other threads suspended, none with RIP inside the bytes).
pub fn write_code(target: *mut u8, patch: &[u8]) -> Result<(), String> {
    let len = patch.len();
    // Collect thread ids and open handles first: nothing may allocate while threads are suspended.
    let (pid, me) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
    let mut handles: Vec<*mut c_void> = Vec::with_capacity(4096);
    unsafe {
        let snap = CreateToolhelp32Snapshot(4, 0);
        if snap as isize == -1 {
            return Err("thread snapshot failed".into());
        }
        let mut e: ThreadEntry32 = std::mem::zeroed();
        e.size = size_of::<ThreadEntry32>() as u32;
        let mut ok = Thread32First(snap, &mut e);
        while ok != 0 && handles.len() < handles.capacity() {
            if e.owner_process_id == pid && e.thread_id != me {
                let h = OpenThread(0x0002 | 0x0008, 0, e.thread_id);
                if !h.is_null() {
                    handles.push(h);
                }
            }
            ok = Thread32Next(snap, &mut e);
        }
        CloseHandle(snap);
    }

    let (lo, hi) = (target as u64, target as u64 + len as u64);
    let mut done = false;
    let mut protect_failed = false;
    for _attempt in 0..50 {
        let mut inside = false;
        // SAFETY: handles are valid thread handles; no allocation happens until every thread is resumed.
        unsafe {
            for &h in &handles {
                SuspendThread(h);
            }
            let mut ctx: Context = std::mem::zeroed();
            for &h in &handles {
                ctx.0[CONTEXT_FLAGS_OFF..CONTEXT_FLAGS_OFF + 4].copy_from_slice(&CONTEXT_CONTROL.to_le_bytes());
                if GetThreadContext(h, &mut ctx) != 0 {
                    let rip = u64::from_le_bytes(ctx.0[CONTEXT_RIP_OFF..CONTEXT_RIP_OFF + 8].try_into().unwrap());
                    if rip >= lo && rip < hi {
                        inside = true;
                    }
                }
            }
            if !inside {
                let mut old = 0u32;
                if VirtualProtect(target.cast(), len, 0x40, &mut old) != 0 {
                    std::ptr::copy_nonoverlapping(patch.as_ptr(), target, len);
                    let mut ignored = 0u32;
                    VirtualProtect(target.cast(), len, old, &mut ignored);
                    FlushInstructionCache(GetCurrentProcess(), target.cast(), len);
                    done = true;
                } else {
                    protect_failed = true;
                }
            }
            for &h in &handles {
                ResumeThread(h);
            }
        }
        if done || protect_failed {
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    for h in handles {
        unsafe { CloseHandle(h) };
    }
    if done {
        Ok(())
    } else if protect_failed {
        Err("VirtualProtect on the code bytes failed".into())
    } else {
        Err("a thread was inside the first bytes on every attempt".into())
    }
}

/// Queues a native call for the script thread and waits for it to finish.
/// `runs` > 1 repeats the same call, at most `hz` times per second.
pub fn run_native(base: u64, rva: u32, args: &[u64], runs: u32, hz: u32, timeout: Duration) -> Result<JobResult, String> {
    if rva < game::BUILD.text_rva.0 || rva >= game::BUILD.text_rva.1 {
        return Err("rva is outside the code section".into());
    }
    install(base)?;
    if PENDING.load(Ordering::Acquire) {
        return Err("another native job is still running".into());
    }
    *RESULT.lock().map_err(|_| "result lock poisoned")? = None;
    let every = if runs > 1 { Duration::from_millis(1000 / hz.max(1) as u64) } else { Duration::ZERO };
    *JOB.lock().map_err(|_| "job lock poisoned")? = Some(Job {
        handler: (base + rva as u64) as usize,
        args: args.to_vec(),
        remaining: runs.max(1),
        every,
        next: Instant::now(),
    });
    PENDING.store(true, Ordering::Release);
    let end = Instant::now() + timeout;
    while PENDING.load(Ordering::Acquire) {
        if Instant::now() > end {
            // Withdraw the job so it cannot run later, unexpectedly.
            if let Ok(mut j) = JOB.lock() {
                *j = None;
            }
            PENDING.store(false, Ordering::Release);
            let partial = RESULT.lock().ok().and_then(|r| r.clone());
            return match partial {
                Some(r) => Err(format!("timeout after {} run(s); last result {:x?}", r.runs, r.results)),
                None => Err(format!("timeout: no script tick took the job ({} ticks seen so far)", TICKS.load(Ordering::Relaxed))),
            };
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    RESULT.lock().ok().and_then(|r| r.clone()).ok_or_else(|| "job finished without a result".to_string())
}
