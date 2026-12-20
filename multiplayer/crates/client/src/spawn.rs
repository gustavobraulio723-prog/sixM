//! Creating a new ped for a remote player.
//!
//! The game creates peds asynchronously: the native returns a task object, and the task must be
//! "pinned" in the script collector or it is freed while the game still uses it. The native also
//! needs the current script program's ped-task token in its last cell. Both steps follow the VISE
//! source (`core/src/ped_spawn.cpp`, `core/src/core_dll.cpp`); the build values are in `game::spawn`.
//!
//! The functions in this file that read memory go through `Mem` and can be tested without the game.

use crate::game::spawn as cfg;
use crate::mem::Mem;

/// Looks for the ped task type in a script program's type table and returns its token.
/// Bounded like the VISE scan: at most `MAX_BLOCKS` blocks of 64 records.
pub fn find_task_token(mem: &dyn Mem, program: u64, type_hash: u64) -> Option<u32> {
    const BATCH: u32 = 64;
    const MAX_BLOCKS: u32 = 8192;
    let range_count = mem.u32(program + cfg::PROGRAM_RANGE_COUNT)?;
    let table = mem.u64(program + cfg::PROGRAM_RANGE_TABLE)?;
    if range_count == 0 || range_count > 64 || table < 0x10000 {
        return None;
    }
    let mut blocks = 0u32;
    for i in 0..range_count as u64 {
        let entry = table + i * cfg::RANGE_ENTRY_SIZE;
        let (Some(module), Some(base_token), Some(end_token)) = (mem.u64(entry), mem.u32(entry + 16), mem.u32(entry + 20)) else {
            return None;
        };
        if module < 0x10000 || end_token <= base_token || end_token - base_token > 200_000 {
            continue;
        }
        let Some(records) = mem.u64(module + cfg::MODULE_RECORDS).filter(|r| *r >= 0x10000) else { continue };
        let mut first = base_token;
        while first < end_token {
            if blocks >= MAX_BLOCKS {
                return None;
            }
            blocks += 1;
            let n = BATCH.min(end_token - first);
            let block = records + (first - base_token) as u64 * cfg::RECORD_STRIDE;
            let Some(bytes) = mem.bytes(block, n as usize * cfg::RECORD_STRIDE as usize) else { break };
            for t in 0..n as usize {
                let at = t * cfg::RECORD_STRIDE as usize + cfg::RECORD_HASH as usize;
                if u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) == type_hash {
                    return Some(first + t as u32);
                }
            }
            first += n;
        }
    }
    None
}

/// The 14 argument cells of `PED::_CREATE_PED_OUTFIT_VARIANT`, with the constant cells VISE passes.
pub fn create_args(model: u64, pos: [f32; 3], heading_rad: f32, token: u32) -> [u64; 14] {
    let bits = |v: f32| v.to_bits() as u64;
    [
        model,
        bits(pos[0]) | (bits(pos[1]) << 32),
        bits(pos[2]),
        bits(heading_rad),
        1,
        0,
        1,
        0,
        0,
        (-15_793_149i32) as u32 as u64,
        1,
        0,
        0,
        token as u64,
    ]
}

/// The game refuses coordinates at or beyond this bound (VISE: `kSpawnCoordLimit`).
pub fn position_ok(pos: [f32; 3]) -> bool {
    pos.iter().all(|v| v.is_finite()) && pos[0].abs() < 32768.0 && pos[1].abs() < 32768.0
}

/// Which slot of a thread's TLS array holds the game's own thread-local block.
///
/// In a normal exe it is slot 0 and the game reads it as `mov r, gs:[0x58]` then `[r]`. VODKA maps
/// the game as a DLL, so the slot differs; its loader (`larp-loader/src/tls.rs`) rewrites every
/// such load into a call to a thunk `mov r, gs:[0x58]; lea r, [r + slot*8]; ret`. This reads the
/// load at `site` (address of a known `mov rax, gs:[0x58]` in the game) and returns the slot:
/// 0 when the instruction is untouched, the thunk's slot when it was rewritten, None otherwise.
pub fn title_tls_slot(mem: &dyn Mem, site: u64) -> Option<u32> {
    const LOAD_RAX: [u8; 9] = [0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00];
    let at = mem.bytes(site, 9)?;
    if at == LOAD_RAX {
        return Some(0);
    }
    if at[0] != 0xE8 || at[5..] != [0x0F, 0x1F, 0x40, 0x00] {
        return None;
    }
    let rel = i32::from_le_bytes(at[1..5].try_into().unwrap()) as i64;
    let thunk = (site as i64 + 5 + rel) as u64;
    let code = mem.bytes(thunk, 17)?;
    if code[..9] != LOAD_RAX || code[9..12] != [0x48, 0x8D, 0x80] || code[16] != 0xC3 {
        return None;
    }
    let disp = u32::from_le_bytes(code[12..16].try_into().unwrap());
    (disp % 8 == 0 && disp / 8 < 1088).then_some(disp / 8)
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::game::native;
    use crate::hook;
    use crate::win::SelfMem;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// Pinned task holders. A holder is never released: releasing needs the collector's
    /// "finished" check, which is not ported. One holder (16 bytes) per created ped stays in use
    /// until the game closes, so creation stops after `HOLDERS` peds in one session.
    const HOLDERS: usize = 96;
    static mut HOLDER_WORDS: [[u32; 4]; HOLDERS] = [[0; 4]; HOLDERS];
    static NEXT_HOLDER: AtomicUsize = AtomicUsize::new(0);
    /// Token per script program (0 = that program has no ped task type).
    static TOKENS: Mutex<Vec<(u64, u64, u32)>> = Mutex::new(Vec::new());
    static TLS_SAME: AtomicUsize = AtomicUsize::new(0);
    static TLS_DIFF: AtomicUsize = AtomicUsize::new(0);
    static TLS_NULL: AtomicUsize = AtomicUsize::new(0);

    pub fn holders_left() -> usize {
        HOLDERS.saturating_sub(NEXT_HOLDER.load(Ordering::Relaxed))
    }

    /// Title TLS slot + 1 (0 = not looked up yet, u32::MAX = lookup failed).
    static TLS_SLOT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn tls_block0(base: u64) -> u64 {
        let slot = match TLS_SLOT.load(Ordering::Relaxed) {
            0 => {
                let found = title_tls_slot(&SelfMem, base + cfg::TLS_LOAD_SITE as u64);
                TLS_SLOT.store(found.map_or(u32::MAX, |s| s + 1), Ordering::Relaxed);
                match found {
                    Some(s) => s,
                    None => return 0,
                }
            }
            u32::MAX => return 0,
            s => s - 1,
        };
        let tls_array: u64;
        // SAFETY: reads the thread's TLS array pointer from the TEB.
        unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) tls_array, options(nostack, readonly, preserves_flags)) };
        if tls_array < 0x10000 {
            return 0;
        }
        SelfMem.u64(tls_array + slot as u64 * 8).unwrap_or(0)
    }

    /// The script program the interpreter is about to run for `thread` (its first argument), or 0.
    /// Same read the interpreter entry does: running flag, current frame, program in the frame.
    fn program_of(thread: u64) -> u64 {
        let mem = SelfMem;
        if thread < 0x10000 || mem.u8(thread + cfg::THREAD_RUNNING) != Some(1) {
            return 0;
        }
        let Some(frame) = mem.u64(thread + cfg::THREAD_CUR_FRAME).filter(|f| *f >= 0x10000) else { return 0 };
        mem.u64(frame + cfg::FRAME_PROGRAM).filter(|p| *p >= 0x10000).unwrap_or(0)
    }

    /// Programs seen / programs that have `type_hash`, plus the TLS counters.
    pub fn survey_tipo(type_hash: u64) -> String {
        let (with, total) = TOKENS.lock().map(|c| (c.iter().filter(|(_, h, t)| *h == type_hash && *t != 0).count(), c.iter().filter(|(_, h, _)| *h == type_hash).count())).unwrap_or((0, 0));
        format!(
            "{total} programa(s) de script vistos, {with} com o tipo {type_hash:#018x}; TLS igual {} / diferente {} / vazio {}",
            TLS_SAME.load(Ordering::Relaxed),
            TLS_DIFF.load(Ordering::Relaxed),
            TLS_NULL.load(Ordering::Relaxed)
        )
    }

    /// What the script threads looked like while a request was waiting (for the log).
    pub fn survey() -> String {
        let (with, total) = TOKENS.lock().map(|c| (c.iter().filter(|(_, h, t)| *h == cfg::PED_TASK_TYPE_HASH && *t != 0).count(), c.iter().filter(|(_, h, _)| *h == cfg::PED_TASK_TYPE_HASH).count())).unwrap_or((0, 0));
        format!(
            "{total} script program(s) seen, {with} can create peds; game TLS slot {}; thread pointer in TLS: same {} / different {} / empty {}",
            match TLS_SLOT.load(Ordering::Relaxed) {
                0 => "not looked up".to_string(),
                u32::MAX => "NOT FOUND".to_string(),
                s => (s - 1).to_string(),
            },
            TLS_SAME.load(Ordering::Relaxed),
            TLS_DIFF.load(Ordering::Relaxed),
            TLS_NULL.load(Ordering::Relaxed)
        )
    }

    /// Checks once that the pin helper still has the bytes measured for this build.
    pub fn pin_helper_matches(base: u64) -> bool {
        SelfMem.bytes(base + cfg::PIN_TASK as u64, cfg::PIN_TASK_PROLOGUE.len()).is_some_and(|b| b == cfg::PIN_TASK_PROLOGUE)
    }

    pub enum Outcome {
        /// The game accepted the request; the ped arrives some frames later.
        Queued { token: u32, task: u64, holder0: u32 },
        /// This script has no ped task token; try again from another script's tick.
        NoToken,
        Refused(&'static str),
    }

    /// Type token for `type_hash` in the program `thread` is running, once the TLS state lets the
    /// pin helper work. Shared by ped creation and the outfit tasks (`dress`).
    fn token_for(base: u64, thread: u64, type_hash: u64) -> Result<u32, Outcome> {
        let program = program_of(thread);
        if program < 0x10000 {
            return Err(Outcome::NoToken);
        }
        let block = tls_block0(base);
        let tls_thread = if block < 0x10000 { 0 } else { SelfMem.u64(block + cfg::TLS_SCRIPT_THREAD).unwrap_or(0) };
        let collector = if block < 0x10000 { 0 } else { SelfMem.u64(block + cfg::TLS_COLLECTOR).unwrap_or(0) };
        let counter = if tls_thread == 0 { &TLS_NULL } else if tls_thread == thread { &TLS_SAME } else { &TLS_DIFF };
        counter.fetch_add(1, Ordering::Relaxed);
        let token = {
            let Ok(mut cache) = TOKENS.try_lock() else { return Err(Outcome::NoToken) };
            match cache.iter().find(|(p, h, _)| *p == program && *h == type_hash) {
                Some((_, _, t)) => *t,
                None => {
                    let t = find_task_token(&SelfMem, program, type_hash).unwrap_or(0);
                    if cache.len() >= 512 {
                        cache.clear();
                    }
                    cache.push((program, type_hash, t));
                    t
                }
            }
        };
        if token == 0 {
            return Err(Outcome::NoToken);
        }
        if tls_thread != thread || collector < 0x10000 {
            // The pin helper takes the script thread and the collector from TLS: without the
            // thread it silently does nothing (an unpinned task is the known crash), without
            // the collector it would fault. The game sets both before it runs a script.
            return Err(Outcome::NoToken);
        }
        Ok(token)
    }

    /// Pins a task object the game returned, so the collector keeps it. None when no holder is left.
    unsafe fn pin_task(base: u64, task: u64) -> Option<u32> {
        let slot = NEXT_HOLDER.fetch_add(1, Ordering::AcqRel);
        if slot >= HOLDERS {
            return None;
        }
        // SAFETY: each slot is handed out once; the game writes the 16 bytes of the holder.
        let holder = unsafe { std::ptr::addr_of_mut!(HOLDER_WORDS[slot]) } as *mut u32;
        let pin: unsafe extern "system" fn(*mut u32, u64) = unsafe { std::mem::transmute((base + cfg::PIN_TASK as u64) as usize) };
        unsafe { pin(holder, task) };
        Some(unsafe { holder.read() })
    }

    /// Asks the game to create a ped of `model` at `pos`. `thread` is the interpreter's first argument.
    ///
    /// # Safety
    /// Must run on a game script thread of the validated build, inside the interpreter hook.
    pub unsafe fn create(base: u64, thread: u64, model: u64, pos: [f32; 3], heading_rad: f32) -> Outcome {
        if model == 0 || !position_ok(pos) || !heading_rad.is_finite() {
            return Outcome::Refused("bad model or position");
        }
        if holders_left() == 0 {
            return Outcome::Refused("no free task holder left in this session");
        }
        let token = match token_for(base, thread, cfg::PED_TASK_TYPE_HASH) {
            Ok(t) => t,
            Err(o) => return o,
        };
        unsafe { hook::call_native(base, native::REQUEST_MODEL, &[model]) };
        let args = create_args(model, pos, heading_rad, token);
        let task = unsafe { hook::call_native(base, native::CREATE_PED_OUTFIT_VARIANT, &args) }[0];
        if task == 0 {
            return Outcome::Refused("the game returned no task");
        }
        let mut holder0 = 0;
        if task >= 0x10000 {
            match unsafe { pin_task(base, task) } {
                // Cannot pin: the request is already queued, so report it; the caller stops creating.
                None => return Outcome::Queued { token, task, holder0: 0 },
                Some(h) => holder0 = h,
            }
        }
        Outcome::Queued { token, task, holder0 }
    }

    /// Asks the game to create a vehicle of `model` at `pos` (`carro.rs`). Same token/pin path as
    /// `create`, with the vehicle task type and `_CREATE_VEHICLE_FROM_SETUP_ASYNC` (`carro::celulas_criar`).
    /// The model must already be loaded (the caller polls HAS_MODEL_LOADED).
    ///
    /// # Safety
    /// Same as `create`.
    pub unsafe fn create_vehicle(base: u64, thread: u64, model: u64, pos: [f32; 3], heading_rad: f32) -> Outcome {
        if model == 0 || !position_ok(pos) || !heading_rad.is_finite() {
            return Outcome::Refused("bad model or position");
        }
        if holders_left() == 0 {
            return Outcome::Refused("no free task holder left in this session");
        }
        let token = match token_for(base, thread, cfg::VEHICLE_TASK_TYPE_HASH) {
            Ok(t) => t,
            Err(o) => return o,
        };
        let args = crate::carro::celulas_criar(model, pos, heading_rad, token);
        let task = unsafe { hook::call_native(base, crate::game::carro::CREATE_VEHICLE_FROM_SETUP_ASYNC.0, &args) }[0];
        if task < 0x10000 {
            return Outcome::Refused("the game returned no task");
        }
        // An unpinned task was the ped crash; without a holder the request is already queued, so report it.
        let holder0 = unsafe { pin_task(base, task) }.unwrap_or(0);
        Outcome::Queued { token, task, holder0 }
    }

    /// Asks the game to create an object (prop) of `model` at `pos` (`objeto.rs`). Same token/pin path as
    /// `create`, with the object task type and VI_CREATE_OBJECT_ASYNC (11 cells, `game::objeto`).
    ///
    /// # Safety
    /// Same as `create`.
    pub unsafe fn create_object(base: u64, thread: u64, model: u64, pos: [f32; 3]) -> Outcome {
        use crate::game::objeto as g;
        if model == 0 || !position_ok(pos) || !pos[2].is_finite() || pos[2].abs() >= 2700.0 {
            return Outcome::Refused("bad model or position");
        }
        if holders_left() == 0 {
            return Outcome::Refused("no free task holder left in this session");
        }
        let token = match token_for(base, thread, g::OBJECT_TASK_TYPE_HASH) {
            Ok(t) => t,
            Err(o) => return o,
        };
        unsafe { hook::call_native(base, native::REQUEST_MODEL, &[model]) };
        let args = crate::objeto::celulas_criar(model, pos, token);
        let task = unsafe { hook::call_native(base, g::CREATE_OBJECT_ASYNC.rva, &args) }[0];
        if task < 0x10000 {
            return Outcome::Refused("the game returned no task");
        }
        let holder0 = unsafe { pin_task(base, task) }.unwrap_or(0);
        Outcome::Queued { token, task, holder0 }
    }

    /// One outfit task (`_FETCH_OUTFIT_COLLECTION_KITS_ASYNC` or `_ADD_INVENTORY_ITEM_TO_PED`) with
    /// the outfit type token of the running program. `ped` = None runs the fetch for `collection`.
    /// Gated by the caller (`aparencia_vestir`); the type hash and the task layout come from VISE.
    ///
    /// # Safety
    /// Same as `create`.
    pub unsafe fn outfit_task(base: u64, thread: u64, collection: u32, ped: Option<(u64, u64)>) -> Outcome {
        use crate::game::look as g;
        if holders_left() == 0 {
            return Outcome::Refused("no free task holder left in this session");
        }
        let token = match token_for(base, thread, g::OUTFIT_TASK_TYPE_HASH) {
            Ok(t) => t,
            Err(o) => return o,
        };
        let task = match ped {
            None => (unsafe { hook::call_native(base, g::FETCH_OUTFIT_COLLECTION_KITS_ASYNC, &[collection as u64, 0, token as u64]) })[0],
            Some(e) => (unsafe { hook::call_native(base, g::ADD_INVENTORY_ITEM_TO_PED, &[e.0, e.1, collection as u64, 0, token as u64]) })[0],
        };
        if task < 0x10000 {
            return Outcome::Refused("the game returned no task");
        }
        let holder0 = unsafe { pin_task(base, task) }.unwrap_or(0);
        Outcome::Queued { token, task, holder0 }
    }

    /// Status byte of a pinned task (VISE: 5 = done). None when unreadable.
    pub fn task_status(task: u64) -> Option<u8> {
        SelfMem.u8(task + crate::game::look::TASK_STATUS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    fn program_with(ranges: &[(u64, u32, u32)]) -> (FakeMem, u64) {
        let (program, table) = (0x5_0000_0000u64, 0x5_1000_0000u64);
        let mut m = FakeMem::default();
        let mut head = vec![0u8; 0x150];
        head[0x144..0x148].copy_from_slice(&(ranges.len() as u32).to_le_bytes());
        head[0x148..0x150].copy_from_slice(&table.to_le_bytes());
        m.put(program, head);
        let mut t = Vec::new();
        for (module, b, e) in ranges {
            t.extend_from_slice(&module.to_le_bytes());
            t.extend_from_slice(&0u64.to_le_bytes());
            t.extend_from_slice(&b.to_le_bytes());
            t.extend_from_slice(&e.to_le_bytes());
        }
        m.put(table, t);
        (m, program)
    }

    fn add_module(m: &mut FakeMem, module: u64, records: u64, hashes: &[u64]) {
        let mut head = vec![0u8; 0x38];
        head[0x30..0x38].copy_from_slice(&records.to_le_bytes());
        m.put(module, head);
        let mut r = vec![0u8; hashes.len() * 136];
        for (i, h) in hashes.iter().enumerate() {
            r[i * 136 + 0x10..i * 136 + 0x18].copy_from_slice(&h.to_le_bytes());
        }
        m.put(records, r);
    }

    #[test]
    fn token_is_base_plus_record_index() {
        let hash = cfg::PED_TASK_TYPE_HASH;
        let (mut m, program) = program_with(&[(0x6_0000_0000, 100, 103), (0x6_1000_0000, 500, 700)]);
        add_module(&mut m, 0x6_0000_0000, 0x7_0000_0000, &[1, 2, 3]);
        let mut second = vec![9u64; 200];
        second[130] = hash; // in the third 64-record block
        add_module(&mut m, 0x6_1000_0000, 0x7_1000_0000, &second);
        assert_eq!(find_task_token(&m, program, hash), Some(630));
        assert_eq!(find_task_token(&m, program, 0xDEAD), None);
    }

    #[test]
    fn tls_slot_is_read_from_the_rewritten_load() {
        let load = vec![0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0, 0, 0];
        let site = 0x7ff9_cf74_25c7u64;
        let mut m = FakeMem::default();
        m.put(site, load.clone());
        assert_eq!(title_tls_slot(&m, site), Some(0), "untouched exe");

        let thunk = site - 0x0400_0000;
        let rel = (thunk as i64 - (site as i64 + 5)) as i32;
        let mut call = vec![0xE8];
        call.extend_from_slice(&rel.to_le_bytes());
        call.extend_from_slice(&[0x0F, 0x1F, 0x40, 0x00]);
        let mut code = load.clone();
        code.extend_from_slice(&[0x48, 0x8D, 0x80]);
        code.extend_from_slice(&(7u32 * 8).to_le_bytes());
        code.push(0xC3);
        let mut m = FakeMem::default();
        m.put(site, call.clone());
        m.put(thunk, code.clone());
        assert_eq!(title_tls_slot(&m, site), Some(7), "VODKA thunk for rax");

        code[16] = 0x90;
        let mut m = FakeMem::default();
        m.put(site, call);
        m.put(thunk, code);
        assert_eq!(title_tls_slot(&m, site), None, "not the expected thunk");
        let mut m = FakeMem::default();
        m.put(site, vec![0x90; 9]);
        assert_eq!(title_tls_slot(&m, site), None, "unknown bytes");
        assert_eq!(title_tls_slot(&FakeMem::default(), site), None);
    }

    #[test]
    fn broken_tables_give_no_token() {
        let hash = cfg::PED_TASK_TYPE_HASH;
        assert_eq!(find_task_token(&FakeMem::default(), 0x5_0000_0000, hash), None, "unreadable program");
        let (m, program) = program_with(&[]);
        assert_eq!(find_task_token(&m, program, hash), None, "no ranges");
        let (m, program) = program_with(&[(0x6_0000_0000, 10, 5), (0x20, 0, 4), (0x6_2000_0000, 0, 300_000)]);
        assert_eq!(find_task_token(&m, program, hash), None, "inverted, null and oversized ranges are skipped");
        let (m, program) = program_with(&[(0x6_0000_0000, 0, 4)]);
        assert_eq!(find_task_token(&m, program, hash), None, "module unreadable");
    }

    #[test]
    fn create_cells_match_the_reference_call() {
        let a = create_args(0x1122_3344_5566_7788, [1.5, -2.0, 30.25], 0.5, 77);
        assert_eq!(a[0], 0x1122_3344_5566_7788);
        assert_eq!(a[1], 1.5f32.to_bits() as u64 | ((-2.0f32).to_bits() as u64) << 32);
        assert_eq!(a[2], 30.25f32.to_bits() as u64);
        assert_eq!(a[3], 0.5f32.to_bits() as u64);
        assert_eq!(&a[4..9], &[1, 0, 1, 0, 0]);
        assert_eq!(a[9], 0xFF0F_0403, "-15793149 as an unsigned 32-bit cell");
        assert_eq!(&a[10..13], &[1, 0, 0]);
        assert_eq!(a[13], 77);
    }

    #[test]
    fn positions_outside_the_map_bound_are_refused() {
        assert!(position_ok([-2599.0, -2079.0, 5.0]));
        assert!(!position_ok([32768.0, 0.0, 0.0]));
        assert!(!position_ok([0.0, -40000.0, 0.0]));
        assert!(!position_ok([f32::NAN, 0.0, 0.0]));
    }
}
