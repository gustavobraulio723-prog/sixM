//! Remote players shown as "puppets": for each remote player the client takes an
//! existing ambient ped near the local player and moves it, every script tick, to
//! where the server says that player is. With `spawn = 1` it first asks the game to create a
//! new ped (a copy of the local player's model) and only borrows an ambient ped if that fails.
//!
//! The worker thread feeds positions from server snapshots; the script thread
//! (inside the interpreter hook) makes the native calls.

use crate::game::native;
use crate::hook;
use crate::motion;
use crate::spawn;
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
    /// Game heading in degrees last sent to the puppet, and the one read back.
    heading: f32,
    heading_readback: Option<f32>,
    /// When the last walk task was given, and counters for the log.
    last_task: Option<(Instant, [f32; 3], f32)>,
    tasks: u64,
    teleports: u64,
    /// A same-model ped that already stood at the spawn point before our request (not ours).
    spawn_ignore: Option<Entity>,
    /// Ticks left during which "visible" and full alpha are sent again. A spare may have been
    /// hidden by an earlier client from another script; repeating the call from the ticks of
    /// different scripts reaches the one that hid it.
    unhide_ticks: u32,
    failed_attempts: u32,
    /// The ped was created by us (and is deleted when the player leaves).
    created: bool,
    spawn: SpawnState,
    /// Console test player: kept alive by the script tick until this time.
    test_until: Option<Instant>,
    /// Player name from the roster (empty when unknown), for name plates.
    name: String,
    /// Character model announced for this player (see `set_appearance`); None = copy the local model.
    model: Option<u64>,
    /// What the remote is doing, from the received velocity (for the log and name plates).
    gait: motion::Gait,
    /// Outfit items announced for this player (`look.rs`); empty = none yet.
    items: Vec<u64>,
    /// The puppet entity that already got the "calm" calls (`boneco_calmo`).
    calmed: Option<Entity>,
    dress: Dress,
    /// Fold of the items the dressing under way started with.
    dress_fold: u64,
    /// Received positions with their arrival time, for `boneco_suave` (smoothed following).
    buf: sixm_proto::interp::Buffer,
    /// v190: facing the remote sent (degrees, `lv` heading), and the last aim task (when, goal, facing).
    facing: f32,
    aim_task: Option<(Instant, [f32; 3], f32)>,
    /// v192: the puppet already made to fall for this server death.
    dead_shown: Option<Entity>,
}

/// Dressing a created puppet in the remote player's outfit (`aparencia_vestir = 1`).
/// v140: after the fetch, the outfit natives of the report (roupa.rs: request of the collection ->
/// loaded? -> `_0x33E80177B03DA5B6` with BOOL false -> keep 8 s -> release; VI:MP outfitsync.h, from
/// ReVIved); the VISE add-to-ped task only when that path is refused or not ready.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Dress {
    Idle,
    Fetching { ped: Entity, coll: u32, task: u64, until: Instant },
    Applying { ped: Entity, coll: u32, req: (u64, u64), until: Instant },
    Holding { ped: Entity, coll: u32, until: Instant },
    Adding { ped: Entity, coll: u32, task: u64, until: Instant },
    /// The add task waits for a script with the outfit task token.
    AddPending { ped: Entity, coll: u32, until: Instant },
    /// Dressed (or failed) for this ped with this outfit (fold of the item list); redone when either changes.
    Done { ped: Entity, items: u64 },
}

/// Fold of an item list (order matters: the game keeps the order it captured).
fn fold(items: &[u64]) -> u64 {
    items.iter().fold(0xcbf2_9ce4_8422_2325u64 ^ items.len() as u64, |h, &i| (h ^ i).wrapping_mul(0x0000_0100_0000_01B3).rotate_left(5))
}

impl Remote {
    fn new(pos: [f32; 3], vel: [f32; 3], name: String, now: Instant, test_until: Option<Instant>) -> Self {
        Remote {
            pos,
            vel,
            at: now,
            entity: None,
            next_acquire: now,
            moves: 0,
            readback: None,
            heading: 0.0,
            heading_readback: None,
            last_task: None,
            tasks: 0,
            teleports: 0,
            spawn_ignore: None,
            unhide_ticks: 0,
            failed_attempts: 0,
            created: false,
            spawn: SpawnState::Idle,
            test_until,
            name,
            model: None,
            gait: motion::Gait::Idle,
            items: Vec::new(),
            calmed: None,
            dress: Dress::Idle,
            dress_fold: 0,
            buf: sixm_proto::interp::Buffer::new(SMOOTH_SAMPLES),
            facing: 0.0,
            aim_task: None,
            dead_shown: None,
        }
    }
}

/// v190 (`boneco_mira` = 1): while the remote aims (`CORPO_MIRA`), its puppet walks with its gun
/// raised, aimed ahead of where the remote faces (TASK_GO_TO_COORD_WHILE_AIMING_AT_COORD).
/// 0 = handler not checked yet, 1 = hash ok, 2 = wrong (never called).
static AIM_HANDLER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Where a puppet aims: 30 m ahead of the remote's facing (GTA heading: forward = (-sin h, cos h)), chest high.
pub fn aim_point(from: [f32; 3], facing_deg: f32) -> [f32; 3] {
    let h = facing_deg.to_radians();
    [from[0] - h.sin() * 30.0, from[1] + h.cos() * 30.0, from[2] + 0.6]
}

#[derive(Clone, Copy, PartialEq)]
enum SpawnState {
    Idle,
    /// Request handed to the script threads; waiting for one whose script can create peds.
    Wanted,
    /// The game accepted the request; looking for the new ped at `pos`.
    Waiting { pos: [f32; 3], model: u64, until: Instant, next_look: Instant, seen: Option<Entity> },
    GaveUp,
}

struct SpawnReq {
    id: u16,
    model: u64,
    pos: [f32; 3],
    deadline: Instant,
}

/// `boneco_suave = 1`: follow each remote player through a small jitter buffer (render a little
/// in the past, interpolate between received positions, snap on teleports) instead of chasing
/// the newest packet. Off by default: then the puppet behaves exactly as before.
static SMOOTH_ENABLED: AtomicBool = AtomicBool::new(false);
const SMOOTH_SAMPLES: usize = 16;
/// Never render further behind than this, however irregular the packets are (seconds).
const SMOOTH_MAX_DELAY_S: f64 = 0.35;
/// Past the newest packet, keep moving along the last velocity for at most this long (seconds).
const SMOOTH_MAX_EXTRAP_S: f64 = 0.25;
/// Two consecutive packets further apart than this are a teleport, not movement (metres).
const SMOOTH_SNAP_M: f32 = 30.0;
/// Our snapshots arrive at about 20 Hz (the 50 ms tick of the server).
const SMOOTH_SNAPSHOT_DT: f64 = 0.05;
static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

pub fn enable_smooth(on: bool) {
    SMOOTH_ENABLED.store(on, Ordering::Release);
}

fn clock_s(now: Instant) -> f64 {
    now.saturating_duration_since(*EPOCH.get_or_init(Instant::now)).as_secs_f64()
}

fn to_state(pos: [f32; 3], vel: [f32; 3]) -> Option<sixm_proto::PlayerState> {
    use sixm_proto::{quantize_meters, quantize_velocity};
    Some(sixm_proto::PlayerState {
        pos: [quantize_meters(pos[0])?, quantize_meters(pos[1])?, quantize_meters(pos[2])?],
        yaw: 0,
        vel: [quantize_velocity(vel[0])?, quantize_velocity(vel[1])?, quantize_velocity(vel[2])?],
        flags: 0,
        anim: 0,
    })
}

static SPAWN_ENABLED: AtomicBool = AtomicBool::new(false);
static WALK_ENABLED: AtomicBool = AtomicBool::new(false);

/// Created peds are handed to the next client over a reload through this list: (cell 0, cell 1).
/// The worker thread writes it to a file; a new client loads it into the spare list.
static CREATED: Mutex<Vec<Entity>> = Mutex::new(Vec::new());

/// Worker thread: every ped this client created or inherited, for the hand-over file.
pub fn created_peds() -> Vec<Entity> {
    CREATED.lock().map(|c| c.clone()).unwrap_or_default()
}

/// Worker thread, at start: peds created by the previous client in this game session.
pub fn inherit(peds: &[Entity]) {
    let Ok(mut guard) = SHARED.lock() else { return };
    let shared = guard.get_or_insert_with(Shared::default);
    shared.retired.extend_from_slice(peds);
    if let Ok(mut c) = CREATED.lock() {
        c.extend_from_slice(peds);
    }
}

/// Players whose puppet sits in a vehicle (carro.rs): the puppet is not moved or tasked while set.
static IN_VEHICLE: Mutex<Vec<u16>> = Mutex::new(Vec::new());

/// Script thread (carro.rs): mark/unmark a remote player's puppet as seated in a vehicle.
pub fn set_in_vehicle(id: u16, on: bool) {
    if let Ok(mut v) = IN_VEHICLE.lock() {
        v.retain(|x| *x != id);
        if on {
            v.push(id);
        }
    }
}

/// Script thread (pvp): (player id, puppet ped) for every remote that has a ped now.
/// Quando o trava está ocupado (a thread principal mexe nos bonecos) devolve a ÚLTIMA lista lida, não vazio:
/// medido em jogo 16/12 (log: "boneco do jogador 1 preparado" ~110 vezes em 2 min) que o vazio fazia o
/// combate esquecer o boneco, perder a vida lida e ficar sem alvo para tiro/soco/granada.
pub fn entidades() -> Vec<(u16, Entity)> {
    let fresca = match SHARED.try_lock() {
        Ok(guard) => Some(match guard.as_ref() {
            Some(shared) => shared.remotes.iter().filter_map(|(id, r)| r.entity.map(|e| (*id, e))).collect(),
            None => Vec::new(),
        }),
        Err(_) => None,
    };
    let mut ultimas = ENTIDADES_ULTIMAS.lock().unwrap_or_else(|e| e.into_inner());
    crate::pvp::lista_ou_ultima(fresca, &mut ultimas)
}

static ENTIDADES_ULTIMAS: Mutex<Vec<(u16, Entity)>> = Mutex::new(Vec::new());


pub fn enable_walk(on: bool) {
    WALK_ENABLED.store(on, Ordering::Release);
}
static SPAWN_PENDING: AtomicBool = AtomicBool::new(false);
static SPAWN_REQ: Mutex<Option<SpawnReq>> = Mutex::new(None);
/// Result of the last request: player id, the position asked for, and Ok(log text) or Err(reason).
static SPAWN_RESULT: Mutex<Option<(u16, [f32; 3], u64, Result<String, String>)>> = Mutex::new(None);

pub fn enable_spawn(on: bool) {
    SPAWN_ENABLED.store(on, Ordering::Release);
}

const TEST_ID: u16 = u16::MAX;

/// Console: a fake remote player 2 m from the local player for one minute, created as a new ped.
pub fn add_test_remote() -> String {
    let Ok(mut guard) = SHARED.lock() else { return "state lock poisoned".into() };
    let shared = guard.get_or_insert_with(Shared::default);
    if shared.remotes.contains_key(&TEST_ID) {
        return "the test player is still there".into();
    }
    let now = Instant::now();
    SPAWN_ENABLED.store(true, Ordering::Release);
    shared.remotes.insert(TEST_ID, Remote::new([f32::NAN; 3], [0.0; 3], "teste".into(), now, Some(now + Duration::from_secs(60))));
    "test player added for 60 s; results go to the log".into()
}

/// Script thread, any script: hands a pending creation request to the game if this script can.
fn try_spawn(base: u64, thread: u64) {
    let Ok(mut slot) = SPAWN_REQ.try_lock() else { return };
    let Some(req) = slot.as_ref() else { return };
    let outcome = if Instant::now() > req.deadline {
        Err(format!("no running script could create a ped within 15 s ({})", spawn::survey()))
    } else {
        // SAFETY: on a script thread of the validated build (interpreter hook).
        match unsafe { spawn::create(base, thread, req.model, req.pos, 0.0) } {
            spawn::Outcome::NoToken => return,
            spawn::Outcome::Queued { token, task, holder0 } => {
                Ok(format!("token {token}, task {task:#x}, pin handle {holder0:#x}; {}", spawn::survey()))
            }
            spawn::Outcome::Refused(why) => Err(why.to_string()),
        }
    };
    if let Ok(mut r) = SPAWN_RESULT.lock() {
        *r = Some((req.id, req.pos, req.model, outcome));
    }
    *slot = None;
    SPAWN_PENDING.store(false, Ordering::Release);
}

#[derive(Default)]
struct Shared {
    remotes: HashMap<u16, Remote>,
    events: Vec<String>,
    local: Option<[f32; 3]>,
    /// Peds already checked and found unsuitable (animals, drivers, the dead).
    rejected: Vec<Entity>,
    probe: usize,
    /// Peds we created whose player left: `retired` waits to be hidden on the next script tick,
    /// `spare` is hidden and ready for the next player. They are not deleted: DELETE_PED and
    /// SET_ENTITY_AS_MISSION_ENTITY look up the calling script's handler, which is null in our
    /// hook (that null was the crash of 2026-12-14 13:58 on a freshly created ped).
    retired: Vec<Entity>,
    spare: Vec<Entity>,
    /// Ambient peds we borrowed for a player who left: handed back to the game on the next tick
    /// (event blocking switched off again; the only thing we changed on them).
    released: Vec<Entity>,
    /// Character model per player id, announced before or after the player appears.
    appearance: HashMap<u16, u64>,
    /// Outfit items per player id (`look.rs`), announced before or after the player appears.
    items: HashMap<u16, Vec<u64>>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
/// A remote player is considered gone after this long without a snapshot (far players arrive
/// only every other snapshot, so a missing entry alone does not mean "left").
const LEFT_AFTER: Duration = Duration::from_secs(5);

/// Per-player character model for created puppets. OFF by default: DESCONHECIDO.
/// What is measured: CREATE_PED_OUTFIT_VARIANT created a copy of the LOCAL player's model (already
/// loaded). Not measured: REQUEST_MODEL (RVA in game.rs, never called), whether a model that is not
/// loaded can be created, and which model hashes the remote should send (the protocols have no
/// field for it; sixm `PlayerState.anim`/lv `anim` are 0 today).
/// Recipe: (1) from the console call REQUEST_MODEL(hash) for a model seen on an ambient ped
/// (GET_ENTITY_MODEL on a borrowed ped gives one), wait a few seconds, then create with that hash
/// and check the ped appears with that model; (2) add a model field to the Roster/connect packet
/// (proto crate + lv server) and call `set_appearance` from link.rs; (3) only then set
/// `appearance = 1` in sixm.ini.
static APPEARANCE_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn enable_appearance(on: bool) {
    APPEARANCE_ENABLED.store(on, Ordering::Release);
}

/// Worker thread: the character model a remote player chose. Used for the next ped created for
/// that player (an existing puppet is not swapped). Ignored unless `enable_appearance(true)`.
pub fn set_appearance(id: u16, model: u64) {
    let Ok(mut guard) = SHARED.lock() else { return };
    let shared = guard.get_or_insert_with(Shared::default);
    shared.appearance.insert(id, model);
    if let Some(r) = shared.remotes.get_mut(&id) {
        r.model = Some(model);
    }
}

/// Worker thread: model + outfit a remote player announced (server event `6m:aparencia`).
/// The model is used for the next ped created for that player (only with `appearance = 1`);
/// the items for dressing (only with `aparencia_vestir = 1`).
pub fn set_look(id: u16, look: &crate::look::Look) {
    set_appearance(id, look.model);
    let Ok(mut guard) = SHARED.lock() else { return };
    let shared = guard.get_or_insert_with(Shared::default);
    shared.items.insert(id, look.items.clone());
    if let Some(r) = shared.remotes.get_mut(&id) {
        r.items = look.items.clone();
    }
}

/// Name tags (`nomes = 1`): the script tick projects the point `tag height` above each puppet
/// with GET_SCREEN_COORD_FROM_WORLD_COORD (game.rs `look`, measured in the exe) and the worker
/// thread draws the names on the overlay layer (`tela.rs`). The height is a visual setting
/// (`nomes_altura`, metres above the entity coordinates), not a game value.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenTag {
    pub name: String,
    /// 0..1 across / down the game view, as the native returns them.
    pub sx: f32,
    pub sy: f32,
    /// Metres from the local player.
    pub dist: f32,
}

static TAGS_ENABLED: AtomicBool = AtomicBool::new(false);
static TAG_HEIGHT_MM: AtomicU64 = AtomicU64::new(1000);
static TAGS: Mutex<Option<(Instant, Vec<ScreenTag>)>> = Mutex::new(None);

pub fn enable_tags(on: bool, height_m: f32) {
    TAGS_ENABLED.store(on, Ordering::Release);
    TAG_HEIGHT_MM.store((height_m.clamp(0.0, 3.0) * 1000.0) as u64, Ordering::Relaxed);
}

/// Worker thread: the tags of the last script tick (empty when older than 300 ms).
pub fn screen_tags() -> Vec<ScreenTag> {
    let Ok(g) = TAGS.lock() else { return Vec::new() };
    match g.as_ref() {
        Some((at, v)) if at.elapsed() < Duration::from_millis(300) => v.clone(),
        _ => Vec::new(),
    }
}

/// `boneco_calmo = 1`: created puppets get SET_BLOCKING_OF_NON_TEMPORARY_EVENTS(1) (no fleeing,
/// no reacting to shots or cars; the same call is used live on borrowed peds since v13) and
/// SET_PED_KEEP_TASK(1) (keeps the walk task), once per ped. Off by default: never called on a
/// created (script-owned) ped yet.
static CALM_ENABLED: AtomicBool = AtomicBool::new(false);
/// `boneco_invencivel = 1`: every tick, created puppets get SET_ENTITY_INVINCIBLE(1) and
/// SET_ENTITY_CAN_BE_DAMAGED(0), so local bullets don't knock them down while the server keeps
/// moving them (PvP damage goes through `combate_tiro`, not the game's damage). The request map
/// is keyed by the calling script thread (dev.rs), hence repeated each tick.
/// NOT measured: whether this also stops the bullet stagger/ragdoll in this build.
static INVINCIBLE_ENABLED: AtomicBool = AtomicBool::new(false);
pub fn enable_invincible(on: bool) {
    INVINCIBLE_ENABLED.store(on, Ordering::Release);
}

/// v190: PED::SET_PED_CAN_RAGDOLL (RVA, hash). Source: ViceHook GTA VI NativeDB (tools/data, "corroborated",
/// args 3 cells: entity, bool). Read in the user's exe (game_scarlett_master.exe) with capstone on 2026-12-20: the
/// handler holds `movabs rcx, 0xA95AB1D54ED7C88F`, reads the entity from cells c0 c1 and the BOOL from the dword of c2,
/// resolves the ped (0x0526E340) and calls 0x04BE1B40(ped, bool != 0); direct call tree 5 levels deep reaches neither
/// 0x00A54D90 nor the current-thread functions 0x04F61E80/0x04F61F00.
pub const SET_PED_CAN_RAGDOLL: (u32, u64) = (0x04BD_83B0, 0xA95A_B1D5_4ED7_C88F);
/// v190: set by `pvp::vivo::iniciar` once the hash above is found in the live image. With `boneco_invencivel = 1`
/// created puppets then get SET_PED_CAN_RAGDOLL(0) every tick: a local bullet no longer knocks the puppet down while
/// the server keeps moving it (the user saw puppets fall and then jump/teleport back to the player's spot).
static NO_RAGDOLL_ALLOWED: AtomicBool = AtomicBool::new(false);
pub fn permitir_sem_ragdoll(on: bool) {
    NO_RAGDOLL_ALLOWED.store(on, Ordering::Release);
}
pub fn enable_calm(on: bool) {
    CALM_ENABLED.store(on, Ordering::Release);
}

/// `aparencia_vestir = 1`: dress created puppets with the remote player's outfit items.
static DRESS_ENABLED: AtomicBool = AtomicBool::new(false);
pub fn enable_dress(on: bool) {
    DRESS_ENABLED.store(on, Ordering::Release);
}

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

/// Worker thread: latest positions of the other players, from a server snapshot.
pub fn update_remotes(remotes: &[crate::link::Remote]) {
    let Ok(mut guard) = SHARED.lock() else { return };
    let shared = guard.get_or_insert_with(Shared::default);
    let now = Instant::now();
    let t = clock_s(now);
    for remote in remotes {
        // A broken or hostile packet must not move (or create) a ped somewhere absurd.
        if !motion::remote_ok(remote.pos, remote.vel) {
            continue;
        }
        let name_ok = remote.name.chars().count() <= 64;
        match shared.remotes.get_mut(&remote.id) {
            Some(r) => {
                if let Some(st) = to_state(remote.pos, remote.vel) {
                    r.buf.push(t, st);
                }
                r.pos = remote.pos;
                r.vel = remote.vel;
                r.at = now;
                r.facing = remote.heading_deg;
                if name_ok && !remote.name.is_empty() && r.name != remote.name {
                    r.name = remote.name.clone();
                }
            }
            None => {
                shared.events.push(format!(
                    "remote player {} \"{}\" appeared at {:.1},{:.1},{:.1}",
                    remote.id, remote.name, remote.pos[0], remote.pos[1], remote.pos[2]
                ));
                let model = shared.appearance.get(&remote.id).copied();
                let name = if name_ok { remote.name.clone() } else { String::new() };
                let mut r = Remote::new(remote.pos, remote.vel, name, now, None);
                r.facing = remote.heading_deg;
                if let Some(st) = to_state(remote.pos, remote.vel) {
                    r.buf.push(t, st);
                }
                r.model = model;
                r.items = shared.items.get(&remote.id).cloned().unwrap_or_default();
                shared.remotes.insert(remote.id, r);
            }
        }
    }
    let before = shared.remotes.len();
    let mut to_delete = std::mem::take(&mut shared.retired);
    let mut to_release = std::mem::take(&mut shared.released);
    let mut gone = Vec::new();
    shared.remotes.retain(|id, r| {
        let keep = now.duration_since(r.at) < LEFT_AFTER;
        if !keep {
            gone.push(*id);
            match (r.entity, r.created) {
                (Some(e), true) => to_delete.push(e),
                (Some(e), false) => to_release.push(e),
                _ => {}
            }
        }
        keep
    });
    for id in gone {
        shared.appearance.remove(&id);
        shared.items.remove(&id);
        // A creation still in flight for a player who left: drop the request so the new ped is
        // not created for nobody. (A request already accepted by the game cannot be withdrawn;
        // that ped stays unclaimed in the world, as before.)
        if let Ok(mut req) = SPAWN_REQ.try_lock() {
            if req.as_ref().is_some_and(|q| q.id == id) {
                *req = None;
                SPAWN_PENDING.store(false, Ordering::Release);
            }
        }
    }
    shared.retired = to_delete;
    shared.released = to_release;
    if shared.remotes.len() != before {
        shared.events.push(format!("{} remote player(s) left or timed out", before - shared.remotes.len()));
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
            "#{id} \"{}\" {:?} target=({:.1},{:.1},{:.1}) puppet={}{} ticks={} jumps={} walk-tasks={} readback={} heading={:.0} read={}",
            r.name,
            r.gait,
            r.pos[0],
            r.pos[1],
            r.pos[2],
            r.entity.map_or("none".to_string(), |e| format!("{:#x}:{:#x}", e.0, e.1)),
            if r.created { " (created)" } else { "" },
            r.moves,
            r.teleports,
            r.tasks,
            r.readback.map_or("?".to_string(), |p| format!("({:.1},{:.1},{:.1})", p[0], p[1], p[2])),
            r.heading,
            r.heading_readback.map_or("?".to_string(), |h| format!("{h:.0}")),
        ));
    }
    Some(format!("puppets: {}", parts.join(" | ")))
}

/// Script thread, called from the interpreter hook on every script tick.
/// Returns quickly unless enabled, due, and the state is free.
/// v177: só a criação pendente do boneco, para o tick dos scripts REAIS do jogo. Com `thread_proprio` ligado o
/// `script_tick` roda só no nosso thread, que não tem programa: criar o ped dava NoToken sempre ("no running script
/// could create a ped within 15 s", medido no jogo na base PvP com 3 bots). Mesmo motivo do npc.rs/modelo.rs.
pub fn spawn_tick(base: u64, thread: u64) {
    if ENABLED.load(Ordering::Acquire) && SPAWN_PENDING.load(Ordering::Acquire) {
        try_spawn(base, thread);
    }
}

/// ENTITY::SET_ENTITY_HEALTH (RVA, hash), the same handler pvp.rs uses.
const SET_ENTITY_HEALTH: (u32, u64) = (0x03C1_3BE0, 0x7420_54EA_53D8_9812);
static HEALTH_HANDLER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn health_handler_ok(base: u64) -> bool {
    match HEALTH_HANDLER.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let ok = crate::cru::conferir_hash(&crate::win::SelfMem, base, SET_ENTITY_HEALTH.0, SET_ENTITY_HEALTH.1);
            HEALTH_HANDLER.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
            ok
        }
    }
}

/// The aim task's handler carries its native hash (checked once in the image before the first call).
fn aim_handler_ok(base: u64) -> bool {
    match AIM_HANDLER.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let ok = crate::cru::conferir_hash(&crate::win::SelfMem, base, native::TASK_GO_TO_COORD_WHILE_AIMING_AT_COORD, 0xC7A4_753F_EECE_A54C);
            AIM_HANDLER.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
            ok
        }
    }
}

pub fn script_tick(base: u64, thread: u64) {
    if !ENABLED.load(Ordering::Acquire) {
        return;
    }
    if SPAWN_PENDING.load(Ordering::Acquire) {
        try_spawn(base, thread);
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
    if shared.remotes.is_empty() && shared.retired.is_empty() && shared.released.is_empty() {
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

    for e in std::mem::take(&mut shared.retired) {
        if unsafe { hook::call_native(base, native::DOES_ENTITY_EXIST, &[e.0, e.1]) }[0] & 1 != 0 {
            // Hidden with alpha only. SET_ENTITY_VISIBLE(false) is remembered per calling script
            // (vi-natives: a request map keyed by the current script), and our tick runs inside
            // whichever script comes first, so a later "visible" from another script did not
            // undo it: the user got an invisible clone on 2026-12-14.
            unsafe { hook::call_native(base, native::SET_ENTITY_ALPHA, &[e.0, e.1, 0, 0]) };
            shared.spare.push(e);
            shared.events.push(format!("hid the created ped {:#x}:{:#x} of a player who left; kept for the next player", e.0, e.1));
        }
    }
    for e in std::mem::take(&mut shared.released) {
        if unsafe { hook::call_native(base, native::DOES_ENTITY_EXIST, &[e.0, e.1]) }[0] & 1 != 0 {
            // Same native and cell layout as when it was taken, with 0: the ped reacts to the
            // world again and its own scripts take over. It is left where it stands.
            unsafe { hook::call_native(base, native::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[e.0, e.1, 0]) };
            shared.events.push(format!("gave the borrowed ped {:#x}:{:#x} back to the game", e.0, e.1));
        }
        shared.rejected.retain(|x| *x != e);
    }
    let mut spare = std::mem::take(&mut shared.spare);
    let spawn_on = SPAWN_ENABLED.load(Ordering::Acquire);
    let mut spawn_result = SPAWN_RESULT.try_lock().ok().and_then(|mut r| r.take());

    let mut used: Vec<Entity> = shared.remotes.values().filter_map(|r| r.entity).collect();
    let seated: Vec<u16> = IN_VEHICLE.try_lock().map(|v| v.clone()).unwrap_or_default();
    let mut rejected = std::mem::take(&mut shared.rejected);
    let mut probe = shared.probe;
    let mut events: Vec<String> = Vec::new();
    let tags_on = TAGS_ENABLED.load(Ordering::Acquire);
    let tag_height = TAG_HEIGHT_MM.load(Ordering::Relaxed) as f32 / 1000.0;
    let calm_on = CALM_ENABLED.load(Ordering::Acquire);
    let invincible_on = INVINCIBLE_ENABLED.load(Ordering::Acquire);
    let no_ragdoll = NO_RAGDOLL_ALLOWED.load(Ordering::Acquire);
    let dress_on = DRESS_ENABLED.load(Ordering::Acquire);
    let smooth_on = SMOOTH_ENABLED.load(Ordering::Acquire);
    let now_s = clock_s(now);
    let mut tags: Vec<ScreenTag> = Vec::new();
    for (id, r) in shared.remotes.iter_mut() {
        if let Some(until) = r.test_until {
            if !r.pos[0].is_finite() {
                r.pos = [my_pos[0] + 2.0, my_pos[1], my_pos[2]];
            }
            if now < until {
                r.at = now;
            }
        }
        let age = now.duration_since(r.at);
        if age > STALE {
            continue;
        }
        let mut lead = age.as_secs_f32().min(0.25);
        if smooth_on && !r.buf.is_empty() {
            let delay = sixm_proto::interp::suggested_delay(r.buf.last_gap(), SMOOTH_SNAPSHOT_DT).min(SMOOTH_MAX_DELAY_S);
            let render_t = now_s - delay;
            if let Some(p) = r.buf.sample_snap(render_t, SMOOTH_MAX_EXTRAP_S, SMOOTH_SNAP_M) {
                if p.pos.iter().chain(p.vel.iter()).all(|v| v.is_finite()) {
                    r.pos = p.pos;
                    r.vel = p.vel;
                    lead = 0.0;
                }
            }
            r.buf.trim(render_t);
        }
        let target = [r.pos[0] + r.vel[0] * lead, r.pos[1] + r.vel[1] * lead, r.pos[2] + r.vel[2] * lead];

        if let Some(e) = r.entity {
            let exists = unsafe { hook::call_native(base, native::DOES_ENTITY_EXIST, &[e.0, e.1]) }[0] & 1 != 0;
            if !exists {
                events.push(format!("puppet of player {id} ({:#x}:{:#x}) no longer exists after {} moves", e.0, e.1, r.moves));
                used.retain(|u| *u != e);
                r.entity = None;
                r.created = false;
                r.moves = 0;
                r.readback = None;
            }
        }

        if r.entity.is_none() && spawn_on {
            while let Some(e) = spare.pop() {
                if unsafe { hook::call_native(base, native::DOES_ENTITY_EXIST, &[e.0, e.1]) }[0] & 1 != 0
                    && unsafe { hook::call_native(base, native::IS_ENTITY_DEAD, &[e.0, e.1]) }[0] & 1 == 0
                {
                    r.unhide_ticks = 200;
                    events.push(format!("player {id}: reusing the created ped {:#x}:{:#x}", e.0, e.1));
                    used.push(e);
                    r.entity = Some(e);
                    r.created = true;
                    break;
                }
            }
        }
        if r.entity.is_none() && spawn_on {
            match r.spawn {
                SpawnState::Idle => {
                    if !spawn::pin_helper_matches(base) {
                        r.spawn = SpawnState::GaveUp;
                        events.push(format!("player {id}: cannot create a ped, the pin helper does not match this build"));
                    } else if spawn::holders_left() == 0 {
                        r.spawn = SpawnState::GaveUp;
                        events.push(format!("player {id}: cannot create a ped, the session limit of created peds is reached"));
                    } else if !SPAWN_PENDING.load(Ordering::Acquire) {
                        let local_model = unsafe { hook::call_native(base, native::GET_ENTITY_MODEL, &[me.0, me.1]) }[0];
                        let model = match r.model {
                            Some(m) if APPEARANCE_ENABLED.load(Ordering::Acquire) && m != 0 => m,
                            _ => local_model,
                        };
                        if model == 0 || !spawn::position_ok(target) {
                            r.spawn = SpawnState::GaveUp;
                            events.push(format!("player {id}: cannot create a ped (local model {model:#x})"));
                        } else if let Ok(mut req) = SPAWN_REQ.try_lock() {
                            // Remember a same-model ped already standing there (left by an earlier
                            // client after a reload), so it is not mistaken for the new one.
                            let mut out = [0u64; 4];
                            let (c0, c1) = pack_vec(target);
                            let found = unsafe {
                                hook::call_native(
                                    base,
                                    native::GET_CLOSEST_PED,
                                    &[c0, c1, f32_bits(5.0), 1, 1, out.as_mut_ptr() as u64, 0, 0, 0, 0],
                                )
                            }[0] & 1 != 0;
                            let near: Entity = (out[0], out[1]);
                            r.spawn_ignore = (found && near != (0, 0) && near != me
                                && unsafe { hook::call_native(base, native::GET_ENTITY_MODEL, &[near.0, near.1]) }[0] == model)
                                .then_some(near);
                            *req = Some(SpawnReq { id: *id, model, pos: target, deadline: now + Duration::from_secs(15) });
                            SPAWN_PENDING.store(true, Ordering::Release);
                            r.spawn = SpawnState::Wanted;
                            events.push(format!(
                                "player {id}: asking the game for a new ped, model {model:#x}, at ({:.1},{:.1},{:.1})",
                                target[0], target[1], target[2]
                            ));
                        }
                    }
                }
                SpawnState::Wanted => {
                    if let Some((_, pos, model, outcome)) = spawn_result.take_if(|(rid, ..)| rid == id) {
                        match outcome {
                            Ok(text) => {
                                r.spawn = SpawnState::Waiting { pos, model, until: now + Duration::from_secs(10), next_look: now + Duration::from_millis(500), seen: None };
                                events.push(format!("player {id}: the game accepted the request ({text})"));
                            }
                            Err(why) => {
                                r.spawn = SpawnState::GaveUp;
                                events.push(format!("player {id}: ped not created: {why}; borrowing a person instead"));
                            }
                        }
                    }
                }
                SpawnState::Waiting { pos, model, until, next_look, seen } => {
                    if now > until {
                        r.spawn = SpawnState::GaveUp;
                        events.push(format!("player {id}: the new ped did not show up in 10 s; borrowing a person instead"));
                    } else if now >= next_look {
                        let mut seen_now = None;
                        let mut out = [0u64; 4];
                        let (c0, c1) = pack_vec(pos);
                        let found = unsafe {
                            hook::call_native(
                                base,
                                native::GET_CLOSEST_PED,
                                &[c0, c1, f32_bits(5.0), 1, 1, out.as_mut_ptr() as u64, 0, 0, 0, 0],
                            )
                        }[0] & 1 != 0;
                        let cand: Entity = (out[0], out[1]);
                        if found && cand != (0, 0) && cand != me && !used.contains(&cand) && r.spawn_ignore != Some(cand) {
                            let cand_model = unsafe { hook::call_native(base, native::GET_ENTITY_MODEL, &[cand.0, cand.1]) }[0];
                            if cand_model == model {
                                seen_now = Some(cand);
                            }
                        }
                        r.spawn = SpawnState::Waiting { pos, model, until, next_look: now + Duration::from_millis(500), seen: seen_now };
                        // Adopt the ped only when two looks half a second apart found the same one,
                        // so it is not touched in the frame it appears.
                        if let Some(cand) = seen_now.filter(|c| seen == Some(*c)) {
                            unsafe {
                                hook::call_native(base, native::SET_ENTITY_VISIBLE, &[cand.0, cand.1, 1]);
                                hook::call_native(base, native::SET_ENTITY_ALPHA, &[cand.0, cand.1, 255, 0]);
                            }
                            events.push(format!("player {id}: new ped {:#x}:{:#x} is in the world", cand.0, cand.1));
                            if let Ok(mut c) = CREATED.try_lock() {
                                c.push(cand);
                            }
                            used.push(cand);
                            r.entity = Some(cand);
                            r.created = true;
                            r.spawn = SpawnState::Idle;
                        }
                    }
                }
                SpawnState::GaveUp => {}
            }
        }

        if r.entity.is_none() && (!spawn_on || r.spawn == SpawnState::GaveUp) && now >= r.next_acquire {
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
                // A ped with the local player's model is a clone we (or an earlier client) created:
                // script-owned, not an ambient person.
                let my_model = unsafe { hook::call_native(base, native::GET_ENTITY_MODEL, &[me.0, me.1]) }[0];
                let clone = my_model != 0 && unsafe { hook::call_native(base, native::GET_ENTITY_MODEL, &[cand.0, cand.1]) }[0] == my_model;
                if !human || dead || driving || clone {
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
                // SET_ENTITY_AS_MISSION_ENTITY is never called: on a ped that already has a script
                // owner it dereferences the calling script's handler, which is null in our hook
                // (crashes of 2026-12-14 13:58 and 14:14).
                unsafe { hook::call_native(base, native::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[cand.0, cand.1, 1]) };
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

        let morto_srv = crate::estado::BONECO_MORTE.load(Ordering::Relaxed) && crate::estado::morto(*id);
        if let Some(e) = r.entity.filter(|_| r.moves % 20 == 10 && !morto_srv) {
            // A killed puppet is dropped (its body stays where it fell) and a new ped is made.
            if unsafe { hook::call_native(base, native::IS_ENTITY_DEAD, &[e.0, e.1]) }[0] & 1 != 0 {
                events.push(format!("puppet of player {id} ({:#x}:{:#x}) is dead; making a new one", e.0, e.1));
                // v192: the body vanishes when the player respawns (peds cannot be deleted safely here: hidden with alpha)
                unsafe { hook::call_native(base, native::SET_ENTITY_ALPHA, &[e.0, e.1, 0, 0]) };
                used.retain(|u| *u != e);
                if let Ok(mut c) = CREATED.try_lock() {
                    c.retain(|x| *x != e);
                }
                r.entity = None;
                r.created = false;
                r.moves = 0;
                r.readback = None;
                r.last_task = None;
                r.spawn = SpawnState::Idle;
                r.spawn_ignore = None;
            }
        }
        if let Some(e) = r.entity {
            if morto_srv {
                // v192: dead on the server: the puppet falls like a real player (health 0, ragdoll allowed) and lies
                // there; nothing moves or tasks the body until the server respawns the player.
                if r.dead_shown != Some(e) && health_handler_ok(base) {
                    r.dead_shown = Some(e);
                    unsafe {
                        hook::call_native(base, crate::dev::SET_ENTITY_INVINCIBLE.rva, &[e.0, e.1, 0]);
                        hook::call_native(base, crate::dev::SET_ENTITY_CAN_BE_DAMAGED.rva, &[e.0, e.1, 1]);
                        if no_ragdoll {
                            hook::call_native(base, SET_PED_CAN_RAGDOLL.0, &[e.0, e.1, 1]);
                        }
                        // (Entity c0 c1, int c2, Entity c3 c4, BOOL c5, BOOL c6), as pvp.rs calls it
                        hook::call_native(base, SET_ENTITY_HEALTH.0, &[e.0, e.1, 0, 0, 0, 0, 0]);
                    }
                    r.aim_task = None;
                    r.last_task = None;
                    events.push(format!("player {id}: dead on the server; puppet falls"));
                }
                continue;
            }
            if r.dead_shown.take().is_some() {
                // respawned: the fallen body is dropped by the dead-puppet check and a new puppet is made
                events.push(format!("player {id}: respawned on the server; new puppet"));
                r.moves = 10;
                continue;
            }
            if r.unhide_ticks > 0 {
                r.unhide_ticks -= 1;
                unsafe {
                    hook::call_native(base, native::SET_ENTITY_VISIBLE, &[e.0, e.1, 1]);
                    hook::call_native(base, native::SET_ENTITY_ALPHA, &[e.0, e.1, 255, 0]);
                }
            }
            if let Some(h) = crate::link::heading_from_velocity(r.vel) {
                r.heading = h;
            }
            r.gait = motion::gait(r.vel);
            if seated.contains(id) {
                // In a vehicle (carro.rs moves the vehicle; moving or tasking the ped would pull it out).
                r.moves += 1;
                continue;
            }
            let walk = WALK_ENABLED.load(Ordering::Acquire);
            let actual = walk.then(|| unpack_vec(&unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[e.0, e.1, 1]) }));
            // Without walking every tick is a jump to the (slightly predicted) target, as before.
            let step = if walk { motion::decide(actual, r.pos, r.vel) } else { motion::Move::Teleport };
            if crate::estado::mergulhando(*id) {
                // v195: o boneco está mergulhando (esquiva do GTA VI): andar agora cortaria a animação
                r.last_task = None;
                r.moves += 1;
                continue;
            }
            let mira = crate::estado::BONECO_MIRA.load(Ordering::Relaxed) && crate::estado::mirando(*id) && aim_handler_ok(base);
            if mira && !matches!(step, motion::Move::Teleport) {
                let (to, ratio) = match step {
                    motion::Move::Walk { to, ratio } => (to, ratio),
                    _ => (r.pos, 1.0),
                };
                let again = r.aim_task.is_none_or(|(at, goal, f)| {
                    let d = ((goal[0] - to[0]).powi(2) + (goal[1] - to[1]).powi(2)).sqrt();
                    let df = ((f - r.facing + 540.0).rem_euclid(360.0) - 180.0).abs();
                    now.duration_since(at) > Duration::from_millis(400) || d > 0.75 || df > 8.0
                });
                if again {
                    let args = motion::aim_while_going_args(e, to, aim_point(to, r.facing), ratio.max(1.0));
                    unsafe { hook::call_native(base, native::TASK_GO_TO_COORD_WHILE_AIMING_AT_COORD, &args) };
                    if r.aim_task.is_none() {
                        shared.events.push(format!("player {id}: aiming (puppet raises its gun)"));
                    }
                    r.aim_task = Some((now, to, r.facing));
                    r.last_task = None;
                    r.tasks += 1;
                }
                r.moves += 1;
                continue;
            }
            if r.aim_task.take().is_some() {
                // stopped aiming: put the gun down (a plain walk task replaces the aim task)
                let args = motion::go_straight_args(e, r.pos, 1.0, -1, 0.25, motion::NO_HEADING);
                unsafe { hook::call_native(base, native::TASK_GO_STRAIGHT_TO_COORD, &args) };
                r.last_task = Some((now, r.pos, 1.0));
                r.tasks += 1;
            }
            match step {
                motion::Move::Teleport => {
                    let (c0, c1) = pack_vec(target);
                    unsafe {
                        hook::call_native(
                            base,
                            native::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED,
                            &[e.0, e.1, c0, c1, f32_bits(r.heading.to_radians()), 1, 1, f32_bits(-1.0)],
                        );
                    }
                    r.teleports += 1;
                    r.last_task = None;
                }
                motion::Move::Walk { to, ratio } => {
                    let last = r.last_task.map(|(at, goal, gait)| (goal, gait, now.duration_since(at).as_secs_f32()));
                    if motion::should_retask(last, to, ratio) {
                        let args = motion::go_straight_args(e, to, ratio, -1, 0.25, motion::NO_HEADING);
                        unsafe { hook::call_native(base, native::TASK_GO_STRAIGHT_TO_COORD, &args) };
                        r.last_task = Some((now, to, ratio));
                        r.tasks += 1;
                    }
                }
                motion::Move::Stay => {
                    // The remote stopped; if the ped is still heading for a goal placed ahead of
                    // the old movement, send it to the exact spot once instead of overshooting.
                    if motion::needs_settle(r.last_task.map(|(_, goal, _)| goal), r.pos) {
                        let args = motion::go_straight_args(e, r.pos, 1.0, -1, 0.25, motion::NO_HEADING);
                        unsafe { hook::call_native(base, native::TASK_GO_STRAIGHT_TO_COORD, &args) };
                        r.last_task = Some((now, r.pos, 1.0));
                        r.tasks += 1;
                    }
                }
            }
            r.moves += 1;
            if r.moves % 20 == 0 {
                // The game works in radians here; the log shows degrees.
                r.heading_readback = Some(
                    f32::from_bits(unsafe { hook::call_native(base, native::GET_ENTITY_HEADING, &[e.0, e.1]) }[0] as u32).to_degrees(),
                );
                r.readback = Some(actual.unwrap_or_else(|| unpack_vec(&unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[e.0, e.1, 1]) })));
            }
            if invincible_on && r.created {
                unsafe {
                    hook::call_native(base, crate::dev::SET_ENTITY_INVINCIBLE.rva, &[e.0, e.1, 1]);
                    hook::call_native(base, crate::dev::SET_ENTITY_CAN_BE_DAMAGED.rva, &[e.0, e.1, 0]);
                    if no_ragdoll {
                        // (Entity c0 c1, BOOL c2): see SET_PED_CAN_RAGDOLL above (hash checked in pvp::vivo::iniciar)
                        hook::call_native(base, SET_PED_CAN_RAGDOLL.0, &[e.0, e.1, 0]);
                    }
                }
            }
            if calm_on && r.created && r.calmed != Some(e) {
                // [file] both handlers read (Entity, BOOL) and do not reach the calling-script
                // lookup that crashed SET_ENTITY_AS_MISSION_ENTITY (game.rs `look`).
                unsafe {
                    hook::call_native(base, native::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[e.0, e.1, 1]);
                    hook::call_native(base, crate::game::look::SET_PED_KEEP_TASK, &[e.0, e.1, 1]);
                }
                r.calmed = Some(e);
                events.push(format!("player {id}: puppet {:#x}:{:#x} set to ignore events and keep its task", e.0, e.1));
            }
            if dress_on && r.created && !r.items.is_empty() {
                dress_step(base, thread, *id, r, e, now, &mut events);
            }
            if tags_on {
                let at = actual.unwrap_or_else(|| unpack_vec(&unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[e.0, e.1, 1]) }));
                let head = [at[0], at[1], at[2] + tag_height];
                if head.iter().all(|v| v.is_finite()) {
                    let (mut sx, mut sy) = (-1.0f32, -1.0f32);
                    let (c0, c1) = pack_vec(head);
                    // [file] (vector 2 cells, f32* x, f32* y) -> BOOL; see game.rs `look`.
                    let on = unsafe {
                        hook::call_native(
                            base,
                            crate::game::look::GET_SCREEN_COORD_FROM_WORLD_COORD,
                            &[c0, c1, &mut sx as *mut f32 as u64, &mut sy as *mut f32 as u64],
                        )
                    }[0] & 1
                        != 0;
                    if on {
                        let name = if r.name.is_empty() { format!("#{id}") } else { r.name.clone() };
                        tags.push(ScreenTag { name, sx, sy, dist: dist(at, my_pos) });
                    }
                }
            }
        }
    }
    if tags_on {
        if let Ok(mut t) = TAGS.try_lock() {
            *t = Some((now, tags));
        }
    }
    if let (Some(unclaimed), Ok(mut slot)) = (spawn_result, SPAWN_RESULT.try_lock()) {
        // The result belongs to a player not reached in this pass; keep it unless a newer one arrived.
        slot.get_or_insert(unclaimed);
    }
    shared.spare = spare;
    shared.rejected = rejected;
    shared.probe = probe;
    shared.events.extend(events);
    if shared.events.len() > 200 {
        let drop = shared.events.len() - 200;
        shared.events.drain(..drop);
    }
}

/// One step of dressing puppet `e` (collection with every item -> fetch task -> roupa.rs apply path,
/// or the VISE add-to-ped task -> release). Each task is pinned like ped creation. Runs only with
/// `aparencia_vestir = 1` on created peds.
fn dress_step(base: u64, thread: u64, id: u16, r: &mut Remote, e: Entity, now: Instant, events: &mut Vec<String>) {
    use crate::game::look as g;
    let release = |coll: u32| unsafe {
        hook::call_native(base, g::RELEASE_OUTFIT_COLLECTION, &[coll as u64]);
    };
    let want = fold(&r.items);
    let done = Dress::Done { ped: e, items: r.dress_fold };
    match r.dress {
        Dress::Done { ped, items } if ped == e && items == want => {}
        Dress::Idle | Dress::Done { .. } => {
            if r.moves % 10 != 0 {
                return; // at most one try every ~0.5 s
            }
            r.dress_fold = want;
            let done = Dress::Done { ped: e, items: want };
            let coll = unsafe { hook::call_native(base, g::REQUEST_OUTFIT_COLLECTION, &[]) }[0] as u32;
            if coll == 0 || coll & 0xFFFF == 0xFFFF {
                r.dress = done;
                events.push(format!("player {id}: no free outfit collection ({coll:#x}); not dressed"));
                return;
            }
            let inserted = r.items.iter().filter(|it| unsafe { hook::call_native(base, g::INSERT_OUTFIT_COLLECTION_ITEM, &[coll as u64, **it]) }[0] & 1 != 0).count();
            match unsafe { spawn::outfit_task(base, thread, coll, None) } {
                spawn::Outcome::Queued { task, .. } => {
                    events.push(format!("player {id}: dressing: {inserted}/{} items in collection {coll:#x}, fetch task {task:#x}", r.items.len()));
                    r.dress = Dress::Fetching { ped: e, coll, task, until: now + Duration::from_secs(10) };
                }
                spawn::Outcome::NoToken => release(coll),
                spawn::Outcome::Refused(why) => {
                    release(coll);
                    r.dress = done;
                    events.push(format!("player {id}: dressing refused: {why}"));
                }
            }
        }
        Dress::Applying { ped, coll, req, until } => {
            if ped != e || now > until {
                if ped == e {
                    events.push(format!("player {id}: outfit request {:016X}:{:08X} not loaded in 10 s; trying the add task", req.0, req.1 as u32));
                    add_task(base, thread, id, r, e, coll, now, events);
                } else {
                    release(coll);
                    r.dress = Dress::Idle;
                }
                return;
            }
            // SAFETY: roupa.rs checked these handlers' hashes in the image (`pronto`); cells measured there.
            if unsafe { hook::call_native(base, crate::roupa::PEDIDO_CARREGADO.rva, &[req.0, req.1]) }[0] as u8 == 0 {
                return;
            }
            let ok = unsafe { hook::call_native(base, crate::roupa::VESTIR.rva, &crate::roupa::celulas_vestir([e.0, e.1], req.0, req.1, false)) }[0] as u8 != 0;
            events.push(format!("player {id}: outfit request {:016X}:{:08X} applied with _0x33E80177B03DA5B6: {}", req.0, req.1 as u32, if ok { "ok" } else { "refused" }));
            if ok {
                r.dress = Dress::Holding { ped: e, coll, until: now + Duration::from_millis(crate::roupa::SEGURAR_MS) };
            } else {
                add_task(base, thread, id, r, e, coll, now, events);
            }
        }
        Dress::AddPending { ped, coll, until } => {
            if ped != e || now > until {
                release(coll);
                r.dress = if ped == e { done } else { Dress::Idle };
            } else {
                add_task(base, thread, id, r, e, coll, now, events);
            }
        }
        Dress::Holding { ped, coll, until } => {
            if ped != e || now >= until {
                release(coll);
                r.dress = if ped == e { done } else { Dress::Idle };
                if ped == e {
                    events.push(format!("player {id}: dressed with {} items (request kept 8 s, collection released)", r.items.len()));
                }
            }
        }
        Dress::Fetching { ped, coll, task, until } | Dress::Adding { ped, coll, task, until } => {
            let adding = matches!(r.dress, Dress::Adding { .. });
            if ped != e || now > until {
                release(coll);
                r.dress = done;
                if ped == e {
                    events.push(format!(
                        "player {id}: dressing timed out in the {} step (task status {:?})",
                        if adding { "add" } else { "fetch" },
                        spawn::task_status(task)
                    ));
                } else {
                    r.dress = Dress::Idle;
                }
                return;
            }
            if spawn::task_status(task) != Some(g::TASK_DONE) {
                return;
            }
            if adding {
                release(coll);
                r.dress = done;
                events.push(format!("player {id}: dressed with {} items (add task {task:#x} done)", r.items.len()));
                return;
            }
            if crate::roupa::pronto() {
                // SAFETY: as above.
                let c = unsafe { hook::call_native(base, crate::roupa::PEDIDO_DA_COLECAO.rva, &[coll as u64]) };
                let req = (c[0], c[1] & 0xFFFF_FFFF);
                events.push(format!("player {id}: fetch done; outfit request {:016X}:{:08X}", req.0, req.1 as u32));
                r.dress = Dress::Applying { ped: e, coll, req, until: now + Duration::from_millis(crate::roupa::CARREGAR_MS) };
            } else {
                add_task(base, thread, id, r, e, coll, now, events);
            }
        }
    }
}

/// The VISE add-to-ped task on a fetched collection (fallback of the apply path).
#[allow(clippy::too_many_arguments)]
fn add_task(base: u64, thread: u64, id: u16, r: &mut Remote, e: Entity, coll: u32, now: Instant, events: &mut Vec<String>) {
    let release = |coll: u32| unsafe {
        hook::call_native(base, crate::game::look::RELEASE_OUTFIT_COLLECTION, &[coll as u64]);
    };
    match unsafe { spawn::outfit_task(base, thread, coll, Some(e)) } {
        spawn::Outcome::Queued { task, .. } => {
            r.dress = Dress::Adding { ped: e, coll, task, until: now + Duration::from_secs(10) };
        }
        // no token in this script: keep the collection, try the add again from the next tick
        spawn::Outcome::NoToken => {
            if !matches!(r.dress, Dress::AddPending { .. }) {
                r.dress = Dress::AddPending { ped: e, coll, until: now + Duration::from_secs(10) };
            }
        }
        spawn::Outcome::Refused(why) => {
            release(coll);
            r.dress = Dress::Done { ped: e, items: r.dress_fold };
            events.push(format!("player {id}: dressing refused in the add step: {why}"));
        }
    }
}
