//! Everything that depends on one exact game build lives in this file.
//!
//! All offsets are RVAs (relative to the mapped image base, preferred base
//! 0x140000000). `None` means "not measured yet", which is different from 0.
//!
//! Provenance key:
//!  [file]   measured from the user's game_scarlett_master.exe on 2026-12-14
//!  [vodka]  taken from skuza-oss/vodka commit eeb86aee, crates/larp-hle/src/vehicle.rs,
//!           which targets this same build (same BLAKE3). Not yet observed at runtime by us.

use crate::mem::Mem;

pub struct Build {
    pub version: &'static str,
    /// BLAKE3 of the original executable. [file]
    pub blake3: &'static str,
    /// PE TimeDateStamp. [file]
    pub timestamp: u32,
    /// PE SizeOfImage. [file]
    pub size_of_image: u32,
    /// `.data` section RVA range; every global below must fall inside it. [file]
    pub data_rva: (u32, u32),
    /// `.text` section RVA range. [file]
    pub text_rva: (u32, u32),
}

pub const BUILD: Build = Build {
    version: "1.0.2.1 (Xbox Series, game_scarlett_master.exe)",
    blake3: "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    timestamp: 0x6AF7_83D4,
    size_of_image: 0x0B06_D000,
    data_rva: (0x067E_2000, 0x067E_2000 + 0x043E_C398),
    text_rva: (0x0000_1000, 0x0000_1000 + 0x05F3_F966),
};

/// Entry of the script interpreter, `void interp(scrThread*)`, called for every script thread.
/// RVA and prologue from the VISE profile for this same file (profiles/1.0.2.1.json, same SHA-256).
/// [file] the 19 bytes match in the user's executable. [runtime] 2026-12-14: the live bytes in
/// the running game were identical, so the layer does not patch this spot.
/// The bytes are pushes and a stack adjustment only, so they can be moved to a trampoline.
pub const SCRIPT_INTERP: u32 = 0x03DE_2550;
pub const SCRIPT_INTERP_PROLOGUE: [u8; 19] =
    [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xD8, 0x04, 0x00, 0x00];

/// Native handlers used so far. RVAs and hashes from the VISE native catalogue
/// (profiles/natives.1.0.2.1.json). [file] every one of the 6829 catalogue entries was
/// checked against the user's executable: the hash embedded in each handler matches.
/// Argument shapes from ragetools/vi-natives; an Entity and a Vector3 take two cells each.
/// [runtime] 2026-12-14, called through the script-thread hook in the running game:
///  - PLAYER_PED_ID returned a two-cell Entity (0xf36b53de8926a188 : 0x000200036b2024d0).
///  - GET_ENTITY_COORDS(entity, 1) returned (-1766.38, -4374.56, 1.25) while our own memory
///    read gave (-1766.42, -4374.53, 1.26). Vector result: cell 0 = x | y << 32, cell 1 low half = z.
///  - _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED(player, coords, 0, 1, 1, -1.0) moved the player:
///    asked for +3 m in x, the position 1.5 s later was 2.3 m further in x (and the ped had
///    dropped off the boat into the water, so the end point is not exact).
///  - The same native called 240 times at 20 per second on an ambient ped ran without a crash;
///    whether the ped was visibly held next to the player is NOT confirmed, and afterwards
///    GET_ENTITY_COORDS for that ped returned zeros.
///  - Puppet run (2026-12-14, free roam): DOES_ENTITY_EXIST, SET_ENTITY_AS_MISSION_ENTITY and
///    SET_BLOCKING_OF_NON_TEMPORARY_EVENTS were called; a ped taken with GET_CLOSEST_PED was held at the
///    target for 190 s (2831 deferred moves), still existed, and GET_ENTITY_COORDS read back the target
///    within 0.2 m while the target moved. It was not a human (IS_PED_HUMAN = 0), so nothing human-shaped
///    was seen next to the player.
///  - CREATE_PED_WITH_FLAGS has NOT been called. Per the VISE source, ped creation returns an
///    async task object that must be pinned or the game crashes; see `spawn` below.
pub mod native {
    pub const PLAYER_PED_ID: u32 = 0x0450_4480;
    pub const GET_ENTITY_COORDS: u32 = 0x03C0_9D00;
    pub const SET_ENTITY_COORDS_NO_OFFSET_DEFERRED: u32 = 0x03CD_7220;
    /// (Entity, Vector3, f32 heading, BOOL, BOOL, f32) queued like the call above; shape from
    /// ragetools/vi-natives. We pass (heading in radians, 1, 1, -1.0): the two flags and the last
    /// float mirror the call above; their meaning here is not measured.
    pub const SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED: u32 = 0x03CD_7190;
    /// (Entity) -> f32. [runtime] 2026-12-14: values between 0 and 5.x on a walking ped, so radians.
    pub const GET_ENTITY_HEADING: u32 = 0x03C0_9ED0;
    /// (Ped, then an 80-byte packed struct; see `motion::go_straight_args`). [file] layout read
    /// from the callee at RVA 0x044E7260. [runtime] 2026-12-14: 24 tasks in 20 s on a created ped,
    /// no crash; the ped stayed within about 2 m of a moving target with no teleports.
    pub const TASK_GO_STRAIGHT_TO_COORD: u32 = 0x044C_5BE0;
    pub const CREATE_PED_WITH_FLAGS: u32 = 0x04BC_9040;
    /// (Entity) -> BOOL. Not called by us yet.
    pub const DOES_ENTITY_EXIST: u32 = 0x03C0_7510;
    /// (Vector3, f32 radius, 1, 1, Entity* out, 0, 0, 0, 0) -> BOOL; flag values from the VISE
    /// npc_director script. [runtime] 2026-12-14: returned 1 and wrote a two-cell Entity to the
    /// out buffer with these flags; with the sixth flag set to 1 it returned 0.
    pub const GET_CLOSEST_PED: u32 = 0x04BC_A8C0;
    /// (Entity, BOOL, BOOL). Not called by us yet.
    pub const SET_ENTITY_AS_MISSION_ENTITY: u32 = 0x03C1_2F00;
    /// (Ped, BOOL).
    pub const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: u32 = 0x04BD_5CB0;
    /// (Ped) -> BOOL. [runtime] returned 0 for the ped the first puppet run had taken (a non-human at z 27.8).
    pub const IS_PED_HUMAN: u32 = 0x04BD_0A10;
    /// (Entity) -> BOOL. [runtime] called once, returned 0 for a live ped.
    pub const IS_ENTITY_DEAD: u32 = 0x03C0_DDB0;
    /// (Ped, BOOL, BOOL, BOOL) -> BOOL. [runtime] called once with zeros, returned 0.
    pub const IS_PED_IN_ANY_VEHICLE: u32 = 0x04BF_5E90;
    /// (Hash model, Vector3, f32 heading, 9 constant cells, u32 task token) -> async task object.
    /// [file] the handler reads cells 0..13 (last read is a u32 at +0x68). Cell values from VISE
    /// `ped_spawn.cpp`. [runtime] not called yet.
    pub const CREATE_PED_OUTFIT_VARIANT: u32 = 0x04BC_8CF0;
    /// (Hash, BOOL). VISE passes the hash only. [runtime] not called yet.
    pub const REQUEST_MODEL: u32 = 0x0446_1060;
    /// (Entity) -> 64-bit model hash. [runtime] not called yet.
    pub const GET_ENTITY_MODEL: u32 = 0x03C0_A460;
    /// (Entity, BOOL). [runtime] not called yet.
    pub const SET_ENTITY_VISIBLE: u32 = 0x03C1_4F80;
    /// (Entity, int alpha, BOOL). [runtime] not called yet.
    pub const SET_ENTITY_ALPHA: u32 = 0x03C1_2E30;
    /// (Entity* in/out). Not called: [file] it fetches the calling script's handler (0x140A54D90)
    /// like SET_ENTITY_AS_MISSION_ENTITY, which crashed on a created ped because that handler
    /// is null in our hook.
    pub const DELETE_PED: u32 = 0x04BC_9280;
}

/// Values needed to create a ped. Source: VISE `core/src/core_dll.cpp` and `profiles/1.0.2.1.json`
/// (same executable hash). What was checked on the user's executable is marked [file]; the rest
/// is taken from the VISE source and has not been measured by us. Nothing here has run in the game yet.
pub mod spawn {
    /// Game helper `pin(holder: *mut [u32; 4], task)`. [file] the VISE scan pattern matches exactly
    /// once, at this RVA; the function reads the script thread from TLS slot 0 at +0x1478 and the
    /// collector at +0x1470.
    pub const PIN_TASK: u32 = 0x0381_A110;
    pub const PIN_TASK_PROLOGUE: [u8; 16] =
        [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xD7];
    /// Offsets in the game's own TLS block: collector and current script thread.
    /// [file] PIN_TASK reads both; the only caller of the interpreter (RVA 0x3DE2048) stores the
    /// thread at +0x1478 before the call and restores the old value after.
    pub const TLS_COLLECTOR: u64 = 0x1470;
    pub const TLS_SCRIPT_THREAD: u64 = 0x1478;
    /// A `mov rax, gs:[0x58]` inside the script interpreter. [file] bytes 65 48 8B 04 25 58 00 00 00.
    /// VODKA rewrites these loads (the game's TLS block is not slot 0 there); the slot is read
    /// from the rewritten instruction. [runtime] 2026-12-14: reading slot 0 directly found no
    /// thread pointer on 37896 script ticks.
    pub const TLS_LOAD_SITE: u32 = 0x03DE_25C7;
    /// Script thread (the interpreter's first argument): running flag, current frame pointer;
    /// frame: program pointer. [file] the interpreter entry reads exactly these.
    /// [runtime] 2026-12-14: frames are 0x38 bytes, frame +0 = code position, +8 = program.
    pub const THREAD_RUNNING: u64 = 0x10;
    pub const THREAD_CUR_FRAME: u64 = 0x48;
    pub const FRAME_PROGRAM: u64 = 0x08;
    /// Program: u32 count of type ranges and pointer to the range table. [VISE source]
    /// [runtime] 2026-12-14, one program read through the console: count 1, one range
    /// {module = the program itself, tokens 0..1451}, records at module+0x30 with sorted 64-bit
    /// hashes at +0x10 of each 136-byte record. That program did not contain PED_TASK_TYPE_HASH.
    pub const PROGRAM_RANGE_COUNT: u64 = 0x144;
    pub const PROGRAM_RANGE_TABLE: u64 = 0x148;
    /// Range entry: module pointer, reserved u64, u32 first token, u32 end token. [VISE source]
    pub const RANGE_ENTRY_SIZE: u64 = 24;
    /// Module: pointer to its type records; record size and hash offset. [VISE source]
    pub const MODULE_RECORDS: u64 = 0x30;
    pub const RECORD_STRIDE: u64 = 136;
    pub const RECORD_HASH: u64 = 0x10;
    /// Type hash of the ped creation task. [VISE source]
    pub const PED_TASK_TYPE_HASH: u64 = 0x50C4_00F3_3D4A_0D55;
}

/// Global holding a pointer to the local player's ped. [vodka]
/// [file]: inside .data, referenced RIP-relative 1787 times from .text.
pub const LOCAL_PLAYER: u32 = 0x0AB5_6E38;
/// Byte in an entity that tells its type. [vodka]
pub const ENTITY_TYPE_OFF: u64 = 0x30;
pub const ENTITY_TYPE_PED: u8 = 3;
/// u32 entity handle inside the entity. [vodka]
pub const ENTITY_HANDLE_OFF: u64 = 0x9C;
/// Low 17 bits of a handle are the entity index; `(handle & 0x3E0000) == 0x60000` marks a ped. [vodka]
pub const HANDLE_INDEX_MASK: u32 = 0x0001_FFFF;
pub const HANDLE_KIND_MASK: u32 = 0x003E_0000;
pub const HANDLE_KIND_PED: u32 = 0x0006_0000;
/// Ped component tables (ECS): u32 stride, u16 map pointer, pools pointer. [vodka]
pub const PED_COMP_STRIDE: u32 = 0x0ABB_EECC;
pub const PED_COMP_MAP: u32 = 0x0ABB_EED8;
pub const PED_COMP_POOLS: u32 = 0x0ABB_EEE8;

/// Where the ped's world position is stored: three f32 (x, y, z) at +0x70 of
/// ped ECS component 0x32. Looks like the translation row of a 4x4 matrix
/// whose rotation rows start at +0x40 (rotation rows NOT confirmed).
/// [runtime] measured 2026-12-14 from one probe recording on this build
/// (239 samples): values are map-scale (x -2755..1834, y -2918..399, z 1.9..12.3),
/// move 0.3-0.6 m per half second while walking, freeze while standing, and
/// match the copy behind the pointer at ped+0xF0 within 0.18 m. The third
/// value stays near ground height, so z is taken as "up" (assumption).
/// [runtime] confirmed 2026-12-14 with the live client: straight boat run, 11
/// consecutive seconds, speed 19-25 m/s, position advancing along one line.
pub const PED_POSITION: Option<PositionLayout> =
    Some(PositionLayout { source: PositionSource::PedComponent(0x32), offset: 0x70, double_precision: false });

/// Offset, inside the same block as the position, of the ped's forward vector
/// (f32 x, y): row 1 of the 3x3 rotation that precedes the position.
/// [runtime] from the same recording: rows at +0x40/+0x50/+0x60 are unit length,
/// row 2 is (0,0,1) on flat ground (so z is up), and row 1 points along the
/// walking direction (dot product 0.97-0.99 on 1 m steps).
/// [runtime] confirmed 2026-12-14 with the live client: during a straight boat run
/// the heading read here (239-240 deg) equalled the direction of travel (239-240 deg)
/// for 11 consecutive seconds. On foot it follows the body, which can differ from
/// the direction of travel while turning.
pub const PED_FORWARD_OFFSET: Option<u32> = Some(0x50);

/// Ped pool globals. [vodka] Layout used: [pool]=storage, u32 [pool+8]=element size,
/// [pool+0x28]=flags array (u32 per slot), u32 [pool+0x30]=occupied mask.
/// [runtime] consistent with the two local peds seen (0x100 bytes apart, handle index 0 and 1).
/// [runtime] 2026-12-14 pool header dump: u32 [pool+0x0C] = 600 and u32 [pool+0x10] = 147 while the
/// scan below accepted 112 peds. Read as capacity 600 / used 147 (assumption from one dump; the 35
/// slots the scan rejected are not explained yet). Scans stay bounded by the caller.
pub const PED_POOL: u32 = 0x0ABB_6918;
pub const ENTITY_POOL_PED: u32 = 0x0ABB_E7D8;

#[derive(Clone, Copy, Debug)]
pub struct PositionLayout {
    pub source: PositionSource,
    pub offset: u32,
    pub double_precision: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum PositionSource {
    PedObject,
    PedComponent(u16),
}

pub fn ptr_ok(p: u64) -> bool {
    p >= 0x1_0000 && (p >> 47) == 0 && (p & 3) == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPed {
    pub addr: u64,
    pub handle: u32,
}

/// Reads and validates the local player ped. `None` when there is no player
/// yet (menus, loading) or anything looks wrong.
pub fn local_ped(mem: &dyn Mem, base: u64) -> Option<LocalPed> {
    let addr = mem.u64(base + LOCAL_PLAYER as u64)?;
    if !ptr_ok(addr) || mem.u8(addr + ENTITY_TYPE_OFF)? != ENTITY_TYPE_PED {
        return None;
    }
    let handle = mem.u32(addr + ENTITY_HANDLE_OFF)?;
    Some(LocalPed { addr, handle })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    pub id: u16,
    pub addr: u64,
    pub size: u32,
}

/// Lists the ECS components attached to a ped handle. Empty if the tables
/// are not plausible. Bounded: at most 0x400 components.
pub fn ped_components(mem: &dyn Mem, base: u64, handle: u32) -> Vec<Component> {
    let mut out = Vec::new();
    if handle & HANDLE_KIND_MASK != HANDLE_KIND_PED {
        return out;
    }
    let idx = (handle & HANDLE_INDEX_MASK) as u64;
    let (Some(stride), Some(map), Some(pools)) = (
        mem.u32(base + PED_COMP_STRIDE as u64),
        mem.u64(base + PED_COMP_MAP as u64),
        mem.u64(base + PED_COMP_POOLS as u64),
    ) else {
        return out;
    };
    let stride = stride as u64;
    if idx >= 0x1_0000 || stride == 0 || stride > 0x400 || map < 0x1_0000 || (map >> 47) != 0 || !ptr_ok(pools) {
        return out;
    }
    for id in 0..stride {
        let Some(slot) = mem.u16(map + (idx * stride + id) * 2) else { continue };
        if slot == 0xFFFF {
            continue;
        }
        let (Some(pool), Some(elem)) = (mem.u64(pools + id * 16), mem.u64(pools + id * 16 + 8)) else { continue };
        if !ptr_ok(pool) || !(1..=0x4_0000).contains(&elem) {
            continue;
        }
        let addr = pool + slot as u64 * elem;
        if ptr_ok(addr) {
            out.push(Component { id: id as u16, addr, size: elem as u32 });
        }
    }
    out
}

/// World position of the ped in the game's own units and axes. `None` when the
/// layout is unset, the memory is unreadable, or a value is not finite.
pub fn read_position(mem: &dyn Mem, base: u64, ped: &LocalPed) -> Option<[f64; 3]> {
    let (origin, layout) = position_block(mem, base, ped)?;
    let width = if layout.double_precision { 8 } else { 4 };
    let raw = mem.bytes(origin + layout.offset as u64, width * 3)?;
    let mut out = [0f64; 3];
    for (i, v) in out.iter_mut().enumerate() {
        let b = &raw[i * width..(i + 1) * width];
        *v = if layout.double_precision {
            f64::from_le_bytes(b.try_into().unwrap())
        } else {
            f32::from_le_bytes(b.try_into().unwrap()) as f64
        };
        if !v.is_finite() {
            return None;
        }
    }
    Some(out)
}

fn position_block(mem: &dyn Mem, base: u64, ped: &LocalPed) -> Option<(u64, PositionLayout)> {
    let layout = PED_POSITION?;
    let origin = match layout.source {
        PositionSource::PedObject => ped.addr,
        PositionSource::PedComponent(id) => ped_components(mem, base, ped.handle).into_iter().find(|c| c.id == id)?.addr,
    };
    Some((origin, layout))
}

/// Heading of the ped in degrees, counter-clockwise from the game's +x axis,
/// in 0..360. `None` when unset, unreadable or degenerate.
pub fn read_heading_deg(mem: &dyn Mem, base: u64, ped: &LocalPed) -> Option<f32> {
    let off = PED_FORWARD_OFFSET?;
    let (origin, layout) = position_block(mem, base, ped)?;
    if layout.double_precision {
        return None;
    }
    let raw = mem.bytes(origin + off as u64, 8)?;
    let x = f32::from_le_bytes(raw[0..4].try_into().unwrap());
    let y = f32::from_le_bytes(raw[4..8].try_into().unwrap());
    if !x.is_finite() || !y.is_finite() || (x * x + y * y) < 0.01 {
        return None;
    }
    Some(y.atan2(x).to_degrees().rem_euclid(360.0))
}

/// Every occupied ped slot, scanning at most `max_slots` slots. Each entry is
/// (slot index, ped). A slot is accepted only if its flag has the occupied
/// mask, the object says it is a ped, and its handle index equals the slot.
pub fn all_peds(mem: &dyn Mem, base: u64, max_slots: u32) -> Vec<(u32, LocalPed)> {
    let mut out = Vec::new();
    let mut pool = mem.u64(base + PED_POOL as u64).unwrap_or(0);
    if !ptr_ok(pool) {
        pool = mem.u64(base + ENTITY_POOL_PED as u64).unwrap_or(0);
    }
    if !ptr_ok(pool) {
        return out;
    }
    let (Some(storage), Some(elem), Some(flags), Some(occ)) =
        (mem.u64(pool), mem.u32(pool + 8), mem.u64(pool + 0x28), mem.u32(pool + 0x30))
    else {
        return out;
    };
    if !ptr_ok(storage) || !ptr_ok(flags) || occ == 0 || !(1..=0x4_0000).contains(&elem) {
        return out;
    }
    for idx in 0..max_slots.min(0x1_0000) {
        let Some(flag) = mem.u32(flags + idx as u64 * 4) else { break };
        if flag & occ != occ {
            continue;
        }
        let addr = storage + idx as u64 * elem as u64;
        if mem.u8(addr + ENTITY_TYPE_OFF) != Some(ENTITY_TYPE_PED) {
            continue;
        }
        let Some(handle) = mem.u32(addr + ENTITY_HANDLE_OFF) else { continue };
        if handle & HANDLE_INDEX_MASK == idx && handle & HANDLE_KIND_MASK == HANDLE_KIND_PED {
            out.push((idx, LocalPed { addr, handle }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[test]
    fn all_peds_validates_each_slot() {
        let base = 0x7ff6_0000_0000u64;
        let (pool, storage, flags) = (0x4_0000_0000u64, 0x1_0003_0000u64, 0x4_1000_0000u64);
        let mut m = FakeMem::default();
        m.put_u64(base + PED_POOL as u64, pool);
        let mut hdr = vec![0u8; 0x40];
        hdr[0..8].copy_from_slice(&storage.to_le_bytes());
        hdr[8..12].copy_from_slice(&0x100u32.to_le_bytes());
        hdr[0x28..0x30].copy_from_slice(&flags.to_le_bytes());
        hdr[0x30..0x34].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        m.put(pool, hdr);
        // slots: 0 ok, 1 free, 2 occupied but a vehicle, 3 occupied but handle index mismatch, 4 ok
        let fl: [u32; 5] = [0x8000_0000, 0, 0x8000_0000, 0x8000_0000, 0x8046_0000];
        m.put(flags, fl.iter().flat_map(|f| f.to_le_bytes()).collect());
        let mut objs = vec![0u8; 0x500];
        for (i, (ty, handle)) in [(3u8, 0x0046_0000u32), (3, 0x0046_0001), (2, 0x0046_0002), (3, 0x0046_0009), (3, 0x0046_0004)]
            .iter()
            .enumerate()
        {
            objs[i * 0x100 + 0x30] = *ty;
            objs[i * 0x100 + 0x9C..i * 0x100 + 0xA0].copy_from_slice(&handle.to_le_bytes());
        }
        m.put(storage, objs);
        let peds = all_peds(&m, base, 4096);
        assert_eq!(peds.iter().map(|p| p.0).collect::<Vec<_>>(), vec![0, 4], "scan stops where flags become unreadable");
        assert_eq!(peds[1].1, LocalPed { addr: storage + 0x400, handle: 0x0046_0004 });
        assert!(all_peds(&FakeMem::default(), base, 4096).is_empty());
    }

    #[test]
    fn position_is_read_from_the_configured_component() {
        let base = 0x7ff6_0000_0000u64;
        let (map, pools, pool) = (0x3_0000_0000u64, 0x3_1000_0000u64, 0x3_2000_0000u64);
        let stride = 0x40u32;
        let idx = 1u64;
        let build = |xyz: [f32; 3]| {
            let mut m = FakeMem::default();
            m.put(base + PED_COMP_STRIDE as u64, stride.to_le_bytes().to_vec());
            m.put_u64(base + PED_COMP_MAP as u64, map);
            m.put_u64(base + PED_COMP_POOLS as u64, pools);
            let mut row = vec![0xFFu8; stride as usize * 2];
            row[0x32 * 2..0x32 * 2 + 2].copy_from_slice(&3u16.to_le_bytes());
            m.put(map + idx * stride as u64 * 2, row);
            let mut p = vec![0u8; stride as usize * 16];
            p[0x32 * 16..0x32 * 16 + 8].copy_from_slice(&pool.to_le_bytes());
            p[0x32 * 16 + 8..0x32 * 16 + 16].copy_from_slice(&0x200u64.to_le_bytes());
            m.put(pools, p);
            let mut comp = vec![0u8; 0x200];
            for (i, v) in xyz.iter().enumerate() {
                comp[0x70 + i * 4..0x74 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            m.put(pool + 3 * 0x200, comp);
            m
        };
        let ped = LocalPed { addr: 0x2_0000_0000, handle: HANDLE_KIND_PED | idx as u32 };
        let m = build([-2754.8, -2917.39, 12.29]);
        let p = read_position(&m, base, &ped).unwrap();
        assert!((p[0] + 2754.8).abs() < 1e-3 && (p[1] + 2917.39).abs() < 1e-3 && (p[2] - 12.29).abs() < 1e-3);
        assert_eq!(read_heading_deg(&m, base, &ped), None, "zero forward vector is degenerate");
        let mut m2 = build([1.0, 2.0, 3.0]);
        // forward vector (0, 1) at +0x50 of the component -> 90 degrees; overlay region is searched first
        let mut fwd = Vec::new();
        fwd.extend_from_slice(&0f32.to_le_bytes());
        fwd.extend_from_slice(&1f32.to_le_bytes());
        m2.put_front(pool + 3 * 0x200 + 0x50, fwd);
        assert!((read_heading_deg(&m2, base, &ped).unwrap() - 90.0).abs() < 1e-3);
        assert_eq!(read_position(&build([f32::NAN, 0.0, 0.0]), base, &ped), None);
        assert_eq!(read_position(&FakeMem::default(), base, &ped), None);
    }

    #[test]
    fn globals_are_inside_data_section() {
        for rva in [LOCAL_PLAYER, PED_COMP_STRIDE, PED_COMP_MAP, PED_COMP_POOLS] {
            assert!(rva >= BUILD.data_rva.0 && rva + 8 <= BUILD.data_rva.1, "{rva:#x}");
            assert!(rva < BUILD.size_of_image);
        }
    }

    #[test]
    fn local_ped_requires_ped_type_and_sane_pointer() {
        let base = 0x7ff6_0000_0000u64;
        let ped = 0x2_0000_1000u64;
        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, 0);
        assert_eq!(local_ped(&m, base), None, "null player");

        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, ped);
        let mut obj = vec![0u8; 0x100];
        obj[0x30] = 2; // a vehicle, not a ped
        m.put(ped, obj.clone());
        assert_eq!(local_ped(&m, base), None, "wrong entity type");

        obj[0x30] = ENTITY_TYPE_PED;
        obj[0x9C..0xA0].copy_from_slice(&0x0006_0005u32.to_le_bytes());
        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, ped);
        m.put(ped, obj);
        assert_eq!(local_ped(&m, base), Some(LocalPed { addr: ped, handle: 0x0006_0005 }));

        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, 0x1234_5677); // misaligned
        assert_eq!(local_ped(&m, base), None);
        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, ped); // pointer to unreadable memory
        assert_eq!(local_ped(&m, base), None);
    }

    #[test]
    fn components_follow_map_and_pools() {
        let base = 0x7ff6_0000_0000u64;
        let (map, pools, pool1) = (0x3_0000_0000u64, 0x3_1000_0000u64, 0x3_2000_0000u64);
        let stride = 3u32;
        let idx = 5u64;
        let mut m = FakeMem::default();
        m.put(base + PED_COMP_STRIDE as u64, stride.to_le_bytes().to_vec());
        m.put_u64(base + PED_COMP_MAP as u64, map);
        m.put_u64(base + PED_COMP_POOLS as u64, pools);
        // map row for entity 5: comp0 absent, comp1 slot 2, comp2 slot 7 (but its pool is bogus)
        let mut row = Vec::new();
        for s in [0xFFFFu16, 2, 7] {
            row.extend_from_slice(&s.to_le_bytes());
        }
        m.put(map + idx * stride as u64 * 2, row);
        let mut p = Vec::new();
        for (b, e) in [(0u64, 0u64), (pool1, 0x40), (0x13, 0x40)] {
            p.extend_from_slice(&b.to_le_bytes());
            p.extend_from_slice(&e.to_le_bytes());
        }
        m.put(pools, p);
        let comps = ped_components(&m, base, HANDLE_KIND_PED | idx as u32);
        assert_eq!(comps, vec![Component { id: 1, addr: pool1 + 2 * 0x40, size: 0x40 }]);
        assert!(ped_components(&m, base, 0x0004_0005).is_empty(), "vehicle handle is not a ped");
    }
}

/// Combat natives (health, armour, weapon in hand, shooting, revive).
///
/// `catalogue` holds what the VISE native catalogue (`profiles/natives.1.0.2.1.json`, kept outside this
/// repository) says for this build: handler RVA and hash. [file] the hash embedded in every catalogue
/// handler was checked against the user's executable (see `native` above). What is NOT known for any of
/// them: the argument cells and the meaning of the result on this build. None was called by us.
/// So every switch below is `None` = DESCONHECIDO, the client does not call them, and it sends
/// "unknown" (-1 / `WEAPON_UNKNOWN`); the server stays authoritative with its own numbers.
///
/// What the client does use for combat today, both called live (see `native`):
/// `IS_ENTITY_DEAD` (local death -> server) and `SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` (server respawn
/// position -> local ped). [runtime] IS_ENTITY_DEAD has only ever been seen returning 0 (live ped);
/// that it returns 1 for the dead local player is expected, not seen.
///
/// Recipe to turn one on (console commands go in `sixm-cmd.txt`, numbers in hex, see `cmd.rs`):
///  1. [file] disassemble the handler at the catalogue RVA (`<seq> rva <rva> 200` dumps its bytes) and
///     write down which argument cells it reads (`[rcx]` is the cell array: +0, +8, ...) and what it
///     stores to the result (`[rcx+8]`): width, int or float. Compare with ragetools/vi-natives
///     (an Entity is two cells). If they disagree, the disassembly wins.
///  2. [runtime] in free roam: `<seq> native 4504480` (PLAYER_PED_ID) gives the two Entity cells in
///     `sixm-out-<seq>.txt`. Then `<seq> native <rva> <cell0> <cell1>` for each getter:
///       - health: at full health, after a fall (must go down), and right after dying. The value right
///         after dying is `HEALTH_DEAD_AT`; `GET_ENTITY_MAX_HEALTH` at full health gives the top of the scale.
///       - armour: without and with body armour on (`_GET_PED_TOTAL_ARMOUR`; the catalogue has no plain
///         GET_PED_ARMOUR for this game, armour is per body part).
///       - weapon: unarmed and with two different weapons; the value must change and be stable for the
///         same weapon across a game restart. Note whether the upper 32 bits are used.
///       - IS_PED_SHOOTING: call it 20 times per second while holding fire and while not.
///  3. Setters (SET_ENTITY_HEALTH, SET_PED_ARMOUR, a resurrect native): one call, then read back with
///     the getter. For resurrect: die, call it, check IS_ENTITY_DEAD goes back to 0 and the game's own
///     death screen/respawn does not also run.
///  4. Only then put `Some(catalogue::X.0)` in the switch with the date and what was seen, like `native`.
///  5. Weapon values seen in step 2 go into the server's `server.json` -> `combat.weapons` (damage/rpm/range).
///     A shot also needs the aimed-at entity mapped to a remote player: `puppet.rs` knows which ped
///     stands for which player id.
pub mod combat {
    /// (handler RVA, native hash) from the VISE catalogue for build 1.0.2.1. Not called by us.
    pub mod catalogue {
        pub const GET_ENTITY_HEALTH: (u32, u64) = (0x03C0_9F50, 0x158C_3F08_7DC9_7878);
        pub const GET_ENTITY_MAX_HEALTH: (u32, u64) = (0x03C0_A3E0, 0x92E8_F3C3_EA28_A89F);
        pub const SET_ENTITY_HEALTH: (u32, u64) = (0x03C1_3BE0, 0x7420_54EA_53D8_9812);
        pub const GET_PED_TOTAL_ARMOUR: (u32, u64) = (0x04BC_DA20, 0x6FC6_758E_4241_EB7C);
        pub const SET_PED_ARMOUR: (u32, u64) = (0x04BD_7A70, 0x3447_39AA_F8F2_9535);
        pub const GET_SELECTED_PED_WEAPON: (u32, u64) = (0x04A8_5C40, 0xA8FE_D254_7BDA_3A0F);
        pub const GET_CURRENT_PED_WEAPON: (u32, u64) = (0x04A8_2950, 0x465F_E2AB_C578_1BB4);
        pub const IS_PED_SHOOTING: (u32, u64) = (0x04BD_1930, 0x32F8_0E5E_CB9E_97D7);
        pub const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: (u32, u64) = (0x044F_F1E0, 0xF47C_F152_597E_83EE);
        pub const GET_PED_LAST_WEAPON_IMPACT_COORD: (u32, u64) = (0x04A8_5180, 0x6C87_037D_8038_A882);
        pub const GET_PED_LAST_DAMAGE_BONE: (u32, u64) = (0x04BD_CFE0, 0x4261_5B63_28A6_9F09);
        pub const APPLY_DAMAGE_TO_PED: (u32, u64) = (0x04BD_88B0, 0x29C0_E72B_968E_A831);
        pub const RESURRECT_PED: (u32, u64) = (0x04BD_5550, 0x7463_9FCA_8E43_717C);
        pub const NETWORK_RESURRECT_LOCAL_PLAYER: (u32, u64) = (0x04C1_5360, 0x557C_5304_15DC_3B61);
        pub const SET_ENTITY_INVINCIBLE: (u32, u64) = (0x03C1_4370, 0x3BD9_0347_5A3C_78C9);
    }

    /// Assumed (Entity) -> int. DESCONHECIDO until measured; candidate `catalogue::GET_ENTITY_HEALTH`.
    pub const GET_ENTITY_HEALTH: Option<u32> = None;
    /// Assumed (Entity) -> int. DESCONHECIDO; candidate `catalogue::GET_ENTITY_MAX_HEALTH`.
    pub const GET_ENTITY_MAX_HEALTH: Option<u32> = None;
    /// Raw health value at which the game considers the ped dead. DESCONHECIDO (step 2 of the recipe).
    pub const HEALTH_DEAD_AT: Option<i32> = None;
    /// Would apply the server's health to the local ped (and kill it when the server says dead).
    /// Arguments DESCONHECIDOS; candidate `catalogue::SET_ENTITY_HEALTH`. No code calls it.
    pub const SET_ENTITY_HEALTH: Option<u32> = None;
    /// Assumed (Ped) -> int, 0..=server `maxArmor` scale not known. DESCONHECIDO; candidate `catalogue::GET_PED_TOTAL_ARMOUR`.
    pub const GET_PED_ARMOUR: Option<u32> = None;
    /// Arguments DESCONHECIDOS; candidate `catalogue::SET_PED_ARMOUR`. No code calls it.
    pub const SET_PED_ARMOUR: Option<u32> = None;
    /// Weapon in hand. DESCONHECIDO: arguments, and whether the value is 32 or 64 bits (the wire has 32).
    /// Candidates `catalogue::GET_SELECTED_PED_WEAPON` / `GET_CURRENT_PED_WEAPON`. No code calls it.
    pub const GET_SELECTED_PED_WEAPON: Option<u32> = None;
    /// Shot detection. DESCONHECIDO; candidate `catalogue::IS_PED_SHOOTING`. No code calls it.
    pub const IS_PED_SHOOTING: Option<u32> = None;
    /// Which entity the player aims at. DESCONHECIDO; without it a shot cannot name a target. No code calls it.
    pub const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: Option<u32> = None;
    /// Revive the local ped on the server's respawn. DESCONHECIDO; candidates `catalogue::RESURRECT_PED` /
    /// `NETWORK_RESURRECT_LOCAL_PLAYER`. Until then the game's own respawn brings the ped back. No code calls it.
    pub const RESURRECT_LOCAL: Option<u32> = None;

    /// True when the client can read health in the server's scale.
    pub const fn health_readable() -> bool {
        GET_ENTITY_HEALTH.is_some() && GET_ENTITY_MAX_HEALTH.is_some() && HEALTH_DEAD_AT.is_some()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::game::BUILD;

        #[test]
        fn catalogue_rvas_are_in_the_code_section_and_nothing_unmeasured_is_on() {
            let all = [
                catalogue::GET_ENTITY_HEALTH,
                catalogue::GET_ENTITY_MAX_HEALTH,
                catalogue::SET_ENTITY_HEALTH,
                catalogue::GET_PED_TOTAL_ARMOUR,
                catalogue::SET_PED_ARMOUR,
                catalogue::GET_SELECTED_PED_WEAPON,
                catalogue::GET_CURRENT_PED_WEAPON,
                catalogue::IS_PED_SHOOTING,
                catalogue::GET_ENTITY_PLAYER_IS_FREE_AIMING_AT,
                catalogue::GET_PED_LAST_WEAPON_IMPACT_COORD,
                catalogue::GET_PED_LAST_DAMAGE_BONE,
                catalogue::APPLY_DAMAGE_TO_PED,
                catalogue::RESURRECT_PED,
                catalogue::NETWORK_RESURRECT_LOCAL_PLAYER,
                catalogue::SET_ENTITY_INVINCIBLE,
            ];
            for (i, (rva, hash)) in all.iter().enumerate() {
                assert!(*rva >= BUILD.text_rva.0 && *rva < BUILD.text_rva.1, "entry {i}");
                assert!(*hash != 0 && all.iter().filter(|(r, h)| r == rva || h == hash).count() == 1, "entry {i} repeated");
            }
            // Flip these only together with a dated [runtime] note on the constant (see the recipe).
            let switches = [
                GET_ENTITY_HEALTH,
                GET_ENTITY_MAX_HEALTH,
                SET_ENTITY_HEALTH,
                GET_PED_ARMOUR,
                SET_PED_ARMOUR,
                GET_SELECTED_PED_WEAPON,
                IS_PED_SHOOTING,
                GET_ENTITY_PLAYER_IS_FREE_AIMING_AT,
                RESURRECT_LOCAL,
            ];
            assert!(switches.iter().all(Option::is_none) && HEALTH_DEAD_AT.is_none() && !health_readable());
        }
    }
}
