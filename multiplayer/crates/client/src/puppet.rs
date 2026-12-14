//! Remote players shown as "puppets": for each remote player the client takes an
//! existing ambient ped near the local player and moves it, every script tick, to
//! where the server says that player is. Creating new peds is not implemented.
//!
//! The worker thread feeds positions from server snapshots; the script thread
//! (inside the interpreter hook) makes the native calls.

use crate::game::native;
use crate::hook;
use sixm_proto::{self as proto, PlayerState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Entity = (u64, u64);

struct Remote {
    pos: [f32; 3],
    vel: [f32; 3],
    at: Instant,
    entity: Option<Entity>,
    next_acquire: Instant,
    moves: u64,
    readback: Option<[f32; 3]>,
    failed_attempts: u32,
}

#[derive(Default)]
struct Shared {
    remotes: HashMap<u8, Remote>,
    events: Vec<String>,
    local: Option<[f32; 3]>,
    /// Peds already checked and found unsuitable (animals, drivers, the dead).
    rejected: Vec<Entity>,
    probe: usize,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
static ENABLED: AtomicBool = AtomicBool::new(false);
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static START: Mutex<Option<Instant>> = Mutex::new(None);

const TICK_EVERY_MS: u64 = 50;
const STALE: Duration = Duration::from_secs(2);
const SEARCH_RADIUS_M: f32 = 30.0;
/// Points probed with GET_CLOSEST_PED per acquisition attempt. The native only returns the
/// single closest ped, so several points are tried to get past animals and drivers.
const PROBES_PER_ATTEMPT: usize = 6;

/// Probe point `i` around `center`: the centre itself, then rings at 25 m and 60 m.
pub(crate) fn probe_point(center: [f32; 3], i: usize) -> [f32; 3] {
    let i = i % 17;
    if i == 0 {
        return center;
    }
    let (ring, k) = if i <= 8 { (25.0f32, i - 1) } else { (60.0f32, i - 9) };
    let angle = k as f32 * std::f32::consts::FRAC_PI_4 + if ring > 30.0 { 0.39 } else { 0.0 };
    [center[0] + ring * angle.cos(), center[1] + ring * angle.sin(), center[2]]
}
/// A candidate this close to the local player is left alone (it may be a mission companion).
const KEEP_AWAY_M: f32 = 4.0;

pub fn enable(on: bool) {
    ENABLED.store(on, Ordering::Release);
}

fn f32_bits(v: f32) -> u64 {
    v.to_bits() as u64
}

fn pack_vec(v: [f32; 3]) -> (u64, u64) {
    (f32_bits(v[0]) | (f32_bits(v[1]) << 32), f32_bits(v[2]))
}

fn unpack_vec(r: &[u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Worker thread: latest positions of the other players from a server snapshot.
pub fn update_from_snapshot(my_session: u8, entries: &[(u8, PlayerState)]) {
    let Ok(mut guard) = SHARED.lock() else { return };
    let shared = guard.get_or_insert_with(Shared::default);
    let now = Instant::now();
    for (id, s) in entries {
        if *id == my_session {
            continue;
        }
        let pos = [proto::dequantize_cm(s.pos[0]), proto::dequantize_cm(s.pos[1]), proto::dequantize_cm(s.pos[2])];
        let vel = [proto::dequantize_velocity(s.vel[0]), proto::dequantize_velocity(s.vel[1]), proto::dequantize_velocity(s.vel[2])];
        match shared.remotes.get_mut(id) {
            Some(r) => {
                r.pos = pos;
                r.vel = vel;
                r.at = now;
            }
            None => {
                shared.events.push(format!("remote player {id} appeared at {:.1},{:.1},{:.1}", pos[0], pos[1], pos[2]));
                shared.remotes.insert(*id, Remote { pos, vel, at: now, entity: None, next_acquire: now, moves: 0, readback: None, failed_attempts: 0 });
            }
        }
    }
    let before = shared.remotes.len();
    shared.remotes.retain(|_, r| now.duration_since(r.at) < Duration::from_secs(5));
    if shared.remotes.len() != before {
        shared.events.push(format!("{} remote player(s) timed out", before - shared.remotes.len()));
    }
}

/// Worker thread: everything that happened since the last call, for the log.
pub fn drain_report() -> Vec<String> {
    let Ok(mut guard) = SHARED.lock() else { return Vec::new() };
    let Some(shared) = guard.as_mut() else { return Vec::new() };
    std::mem::take(&mut shared.events)
}

/// Worker thread: one status line.
pub fn status() -> Option<String> {
    let guard = SHARED.lock().ok()?;
    let shared = guard.as_ref()?;
    if shared.remotes.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for (id, r) in &shared.remotes {
        parts.push(format!(
            "#{id} target=({:.1},{:.1},{:.1}) puppet={} moves={} readback={}",
            r.pos[0],
            r.pos[1],
            r.pos[2],
            r.entity.map_or("none".to_string(), |e| format!("{:#x}:{:#x}", e.0, e.1)),
            r.moves,
            r.readback.map_or("?".to_string(), |p| format!("({:.1},{:.1},{:.1})", p[0], p[1], p[2])),
        ));
    }
    Some(format!("puppets: {}", parts.join(" | ")))
}

/// Script thread, called from the interpreter hook on every script tick.
/// Returns quickly unless enabled, due, and the state is free.
pub fn script_tick(base: u64) {
    if !ENABLED.load(Ordering::Acquire) {
        return;
    }
    let start = {
        let Ok(mut s) = START.try_lock() else { return };
        *s.get_or_insert_with(Instant::now)
    };
    let now = Instant::now();
    let now_ms = now.duration_since(start).as_millis() as u64;
    let last = LAST_TICK_MS.load(Ordering::Relaxed);
    if now_ms < last + TICK_EVERY_MS || LAST_TICK_MS.compare_exchange(last, now_ms, Ordering::AcqRel, Ordering::Relaxed).is_err() {
        return;
    }
    let Ok(mut guard) = SHARED.try_lock() else { return };
    let Some(shared) = guard.as_mut() else { return };
    if shared.remotes.is_empty() {
        return;
    }

    // SAFETY (all native calls below): handlers are catalogue RVAs for the validated build,
    // called on a game script thread with the documented cell layout.
    let me = unsafe { hook::call_native(base, native::PLAYER_PED_ID, &[]) };
    let me: Entity = (me[0], me[1]);
    if me == (0, 0) {
        return;
    }
    let my_pos = unpack_vec(&unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[me.0, me.1, 1]) });
    if !my_pos.iter().all(|v| v.is_finite()) {
        return;
    }
    shared.local = Some(my_pos);

    let mut used: Vec<Entity> = shared.remotes.values().filter_map(|r| r.entity).collect();
    let mut rejected = std::mem::take(&mut shared.rejected);
    let mut probe = shared.probe;
    let mut events: Vec<String> = Vec::new();
    for (id, r) in shared.remotes.iter_mut() {
        let age = now.duration_since(r.at);
        if age > STALE {
            continue;
        }
        let lead = age.as_secs_f32().min(0.25);
        let target = [r.pos[0] + r.vel[0] * lead, r.pos[1] + r.vel[1] * lead, r.pos[2] + r.vel[2] * lead];

        if let Some(e) = r.entity {
            let exists = unsafe { hook::call_native(base, native::DOES_ENTITY_EXIST, &[e.0, e.1]) }[0] & 1 != 0;
            if !exists {
                events.push(format!("puppet of player {id} ({:#x}:{:#x}) no longer exists after {} moves", e.0, e.1, r.moves));
                used.retain(|u| *u != e);
                r.entity = None;
                r.moves = 0;
                r.readback = None;
            }
        }

        if r.entity.is_none() && now >= r.next_acquire {
            r.next_acquire = now + Duration::from_secs(1);
            let (mut none, mut unsuitable, mut near_me) = (0u32, 0u32, 0u32);
            for _ in 0..PROBES_PER_ATTEMPT {
                let point = probe_point(target, probe);
                probe = probe.wrapping_add(1);
                let mut out = [0u64; 4];
                let (c0, c1) = pack_vec(point);
                let found = unsafe {
                    hook::call_native(
                        base,
                        native::GET_CLOSEST_PED,
                        &[c0, c1, f32_bits(SEARCH_RADIUS_M), 1, 1, out.as_mut_ptr() as u64, 0, 0, 0, 0],
                    )
                }[0] & 1 != 0;
                let cand: Entity = (out[0], out[1]);
                if !found || cand == (0, 0) {
                    none += 1;
                    continue;
                }
                if cand == me || used.contains(&cand) || rejected.contains(&cand) {
                    unsuitable += 1;
                    continue;
                }
                let human = unsafe { hook::call_native(base, native::IS_PED_HUMAN, &[cand.0, cand.1]) }[0] & 1 != 0;
                let dead = unsafe { hook::call_native(base, native::IS_ENTITY_DEAD, &[cand.0, cand.1]) }[0] & 1 != 0;
                let driving =
                    unsafe { hook::call_native(base, native::IS_PED_IN_ANY_VEHICLE, &[cand.0, cand.1, 0, 0, 0]) }[0] & 1 != 0;
                if !human || dead || driving {
                    unsuitable += 1;
                    if rejected.len() < 256 {
                        rejected.push(cand);
                    }
                    continue;
                }
                let cpos = unpack_vec(&unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[cand.0, cand.1, 1]) });
                if dist(cpos, my_pos) < KEEP_AWAY_M {
                    near_me += 1;
                    continue;
                }
                unsafe {
                    hook::call_native(base, native::SET_ENTITY_AS_MISSION_ENTITY, &[cand.0, cand.1, 1, 1]);
                    hook::call_native(base, native::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[cand.0, cand.1, 1]);
                }
                events.push(format!(
                    "player {id}: took human ped {:#x}:{:#x} at ({:.1},{:.1},{:.1}), {:.1} m from the target",
                    cand.0,
                    cand.1,
                    cpos[0],
                    cpos[1],
                    cpos[2],
                    dist(cpos, target)
                ));
                used.push(cand);
                r.entity = Some(cand);
                break;
            }
            if r.entity.is_none() {
                r.failed_attempts += 1;
                if r.failed_attempts % 5 == 1 {
                    events.push(format!(
                        "player {id}: no usable person yet (attempt {}: {none} empty spots, {unsuitable} animals/drivers/used, {near_me} too close to you)",
                        r.failed_attempts
                    ));
                }
            }
        }

        if let Some(e) = r.entity {
            let (c0, c1) = pack_vec(target);
            unsafe {
                hook::call_native(
                    base,
                    native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED,
                    &[e.0, e.1, c0, c1, 0, 1, 1, f32_bits(-1.0)],
                );
            }
            r.moves += 1;
            if r.moves % 20 == 0 {
                r.readback = Some(unpack_vec(&unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[e.0, e.1, 1]) }));
            }
        }
    }
    shared.rejected = rejected;
    shared.probe = probe;
    shared.events.extend(events);
    if shared.events.len() > 200 {
        let drop = shared.events.len() - 200;
        shared.events.drain(..drop);
    }
}
