//! Local side of combat for the `lv` protocol (`online/server/combat.h` is the authority).
//! Pure logic: no game and no Windows code here, so it is tested on any machine.
//!
//! The server owns health and armour. This client only reports what the game shows
//! (`Loadout`: weapon in hand, health, armour; the server accepts drops only) and, when the
//! natives for it are measured, shots. See `game::combat` for what can be read today.

use std::time::{Duration, Instant};

/// The client cannot read the weapon in hand (`kWeaponUnknown` in `online/net/protocol.h`).
pub const WEAPON_UNKNOWN: u32 = 0xFFFF_FFFF;
pub const NO_TARGET: u16 = 0xFFFF;
pub const VITALS_DEAD: u8 = 1;
pub const VITALS_PROTECTED: u8 = 2;

/// What the server holds for one player (`Msg::Vitals`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vitals {
    pub health: u16,
    pub armor: u16,
    pub weapon: u32,
    pub flags: u8,
}

impl Vitals {
    pub fn dead(&self) -> bool {
        self.flags & VITALS_DEAD != 0
    }
}

/// `Msg::Loadout`. -1 = the client cannot read that value; the server then keeps its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loadout {
    pub weapon: u32,
    pub health: i16,
    pub armor: i16,
}

/// `Msg::Shot`. `zone`: 0 body, 1 head, 2 limb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub weapon: u32,
    pub origin: [f32; 3],
    pub dir: [f32; 3],
    pub target: u16,
    pub zone: u8,
}

/// What the game adapter could read this tick. `None` = not readable on this build yet.
/// `health` and `armor` are already in the server's scale (see `to_server_health`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub dead: Option<bool>,
    pub health: Option<i32>,
    pub armor: Option<i32>,
    pub weapon: Option<u32>,
}

/// Converts a raw game health value to the server's 0..=`server_max` scale.
/// `raw_dead_at` is the raw value at which the game considers the ped dead (in earlier games of
/// the series it was not 0); it has to be measured, so callers only have it when `game::combat` does.
pub fn to_server_health(raw: i32, raw_max: i32, raw_dead_at: i32, server_max: i32) -> Option<i32> {
    if raw_max <= raw_dead_at || server_max <= 0 {
        return None;
    }
    let span = (raw_max - raw_dead_at) as f64;
    let part = ((raw - raw_dead_at) as f64 / span).clamp(0.0, 1.0);
    let scaled = (part * server_max as f64).ceil() as i32;
    Some(if raw <= raw_dead_at { 0 } else { scaled.max(1) })
}

/// The server's combat events (reliable `Msg::Event`, names in `online/net/protocol.h`).
#[derive(Clone, Debug, PartialEq)]
pub enum ServerEvent {
    Damage { victim: u16, attacker: u16, weapon: u32, damage: i32, health: i32, armor: i32, zone: u8 },
    /// `killer` is `NO_TARGET` for a death by the world (fall, car, fire).
    Death { victim: u16, killer: u16, weapon: u32, respawn_ms: u32 },
    Respawn { pos: [f32; 3], heading: f32, health: i32, armor: i32 },
}

/// A flat JSON array of numbers, which is all the combat events carry. `None` for anything else.
pub fn parse_numbers(json: &str) -> Option<Vec<f64>> {
    let inner = json.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    inner.split(',').map(|t| t.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect()
}

/// v130: a origem do mapa (0,0,0) é onde o jogo deixa o jogador antes de pôr ele no mundo; não é posição de verdade (é mar).
pub fn posicao_de_verdade(p: [f32; 3]) -> bool {
    p.iter().all(|v| v.is_finite()) && (p[0].abs() > 2.0 || p[1].abs() > 2.0)
}

/// `__lv:teleport` [x, y, z, heading in degrees]: the server moves the local player (spawn, /tp, saved position).
/// Coordinates beyond 100 km are refused.
pub fn parse_teleport(name: &str, args: &str) -> Option<([f32; 3], f32)> {
    if name != "__lv:teleport" {
        return None;
    }
    match parse_numbers(args)?.as_slice() {
        [x, y, z, rest @ ..] if [x, y, z].iter().all(|v| v.abs() < 100_000.0) => {
            Some(([*x as f32, *y as f32, *z as f32], rest.first().copied().unwrap_or(0.0) as f32))
        }
        _ => None,
    }
}

pub fn parse_event(name: &str, args: &str) -> Option<ServerEvent> {
    let a = parse_numbers(args)?;
    let id = |v: f64| (0.0..=65535.0).contains(&v).then_some(v as u16);
    match (name, a.as_slice()) {
        ("__lv:damage", [victim, attacker, weapon, damage, health, armor, zone, ..]) => Some(ServerEvent::Damage {
            victim: id(*victim)?,
            attacker: id(*attacker)?,
            weapon: *weapon as u32,
            damage: *damage as i32,
            health: *health as i32,
            armor: *armor as i32,
            zone: *zone as u8,
        }),
        ("__lv:death", [victim, killer, weapon, respawn_ms, ..]) => {
            Some(ServerEvent::Death { victim: id(*victim)?, killer: id(*killer)?, weapon: *weapon as u32, respawn_ms: *respawn_ms as u32 })
        }
        ("__lv:respawn", [x, y, z, heading, health, armor, ..]) => Some(ServerEvent::Respawn {
            pos: [*x as f32, *y as f32, *z as f32],
            heading: *heading as f32,
            health: *health as i32,
            armor: *armor as i32,
        }),
        _ => None,
    }
}

/// How often the loadout is repeated when nothing changed (it travels unreliably).
pub const LOADOUT_EVERY: Duration = Duration::from_millis(250);

/// The local player's combat state between the game and the server.
#[derive(Default)]
pub struct Local {
    /// The server already knows about the death the game is showing now. Without this the
    /// client would kill the player again right after every server respawn, for as long as the
    /// game keeps the ped dead.
    death_acked: bool,
    last: Option<(Loadout, Instant)>,
    /// Where the server put us on respawn; applied once the game ped is alive again.
    spawn: Option<([f32; 3], f32)>,
    /// What the server holds for us.
    pub server: Option<Vitals>,
}

impl Local {
    /// The loadout to send now, if one is due: at once when something changed, else every `LOADOUT_EVERY`.
    pub fn loadout(&mut self, r: &Reading, now: Instant) -> Option<Loadout> {
        if r.dead == Some(false) {
            self.death_acked = false;
        }
        let clamp = |v: i32| v.clamp(0, i16::MAX as i32) as i16;
        let health = match r.dead {
            Some(true) if !self.death_acked => 0,
            Some(true) => -1,
            _ => r.health.map_or(-1, clamp),
        };
        let l = Loadout { weapon: r.weapon.unwrap_or(WEAPON_UNKNOWN), health, armor: r.armor.map_or(-1, clamp) };
        let due = match self.last {
            Some((prev, at)) => prev != l || now.duration_since(at) >= LOADOUT_EVERY,
            None => true,
        };
        if due {
            self.last = Some((l, now));
        }
        due.then_some(l)
    }

    /// v190: a shot is about to go with `weapon`. If the last loadout told the server another weapon (the player just
    /// switched, the loadout goes only every 250 ms), the loadout to send FIRST, so the server does not refuse the shot
    /// as "wrong weapon" (and count it towards the 30 refusals that drop the player). Health/armour go as -1 ("keep yours").
    pub fn arma_do_tiro(&mut self, weapon: u32, now: Instant) -> Option<Loadout> {
        if self.last.is_some_and(|(l, _)| l.weapon == weapon) {
            return None;
        }
        let l = Loadout { weapon, health: -1, armor: -1 };
        self.last = Some((l, now));
        Some(l)
    }

    /// `Msg::Vitals` from the server. `me` is our player id.
    pub fn on_vitals(&mut self, me: u16, list: &[(u16, Vitals)]) {
        if let Some((_, v)) = list.iter().rev().find(|(id, _)| *id == me) {
            if v.dead() {
                self.death_acked = true;
            }
            self.server = Some(*v);
        }
    }

    /// A combat event. Returns a line for the log when it concerns us or is a death.
    pub fn on_event(&mut self, me: u16, ev: &ServerEvent) -> Option<String> {
        match *ev {
            ServerEvent::Damage { victim, attacker, damage, health, armor, .. } if victim == me => {
                Some(format!("combat: player {attacker} hit us for {damage}; server health {health}, armour {armor}"))
            }
            ServerEvent::Damage { victim, attacker, damage, health, .. } if attacker == me => {
                Some(format!("combat: we hit player {victim} for {damage}; their health {health}"))
            }
            ServerEvent::Damage { .. } => None,
            ServerEvent::Death { victim, killer, respawn_ms, .. } => {
                if victim == me {
                    self.death_acked = true;
                }
                let who = if victim == me { "we".to_string() } else { format!("player {victim}") };
                let by = if killer == NO_TARGET { "the world".to_string() } else if killer == me { "us".to_string() } else { format!("player {killer}") };
                Some(format!("combat: {who} died, killed by {by}; respawn in {respawn_ms} ms"))
            }
            ServerEvent::Respawn { pos, heading, health, armor } => {
                self.spawn = Some((pos, heading));
                Some(format!("combat: server respawn at {:.1} {:.1} {:.1}, health {health}, armour {armor}", pos[0], pos[1], pos[2]))
            }
        }
    }

    /// The respawn position to move the local ped to, once: only when the game no longer shows
    /// the ped dead (moving a dead ped is not something we have measured).
    pub fn take_spawn(&mut self, r: &Reading) -> Option<([f32; 3], f32)> {
        if r.dead == Some(true) {
            return None;
        }
        self.spawn.take()
    }

    pub fn spawn_pending(&self) -> bool {
        self.spawn.is_some()
    }
}

/// Combat reads and the respawn move, run from the script hook (v73c). Before v73c the main loop
/// queued five separate `hook::run_native` jobs with 250 ms timeouts every 2 s; at low frame rates
/// no script tick came inside the window (`no script tick took the job`) and the main loop sat in
/// those waits. Now the reading is done here, on the game thread, like `carro.rs`/`pvp.rs`, and the
/// main loop only picks up the last one. Same natives and cells as before (`game::native`, `game::combat`).
#[cfg(windows)]
pub mod vivo {
    use crate::game;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    /// Raw values as the game returned them (health/max not scaled yet).
    #[derive(Clone, Copy, Debug)]
    pub struct Bruto {
        pub ent: [u64; 2],
        pub dead: bool,
        pub health: Option<i32>,
        pub max: Option<i32>,
        pub armor: Option<i32>,
        pub at: Instant,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);
    static LEITURA: Mutex<Option<Bruto>> = Mutex::new(None);
    static MOVER: Mutex<Option<[f32; 3]>> = Mutex::new(None);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    const A_CADA_MS: u64 = 200;

    pub fn ligar(v: bool) {
        LIGADO.store(v, Ordering::Release);
    }
    /// The last reading taken on a script tick.
    pub fn ultima() -> Option<Bruto> {
        LEITURA.lock().ok().and_then(|g| *g)
    }
    /// Asks the next script tick to move the local ped (server respawn point).
    pub fn mover(to: [f32; 3]) {
        if let Ok(mut m) = MOVER.lock() {
            *m = Some(to);
        }
    }
    pub fn drenar() -> Vec<String> {
        LOG.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let inicio = {
            let Ok(mut g) = INICIO.try_lock() else { return };
            *g.get_or_insert_with(Instant::now)
        };
        let agora = inicio.elapsed().as_millis() as u64 + A_CADA_MS;
        let ultimo = ULTIMO_MS.load(Ordering::Relaxed);
        if agora < ultimo + A_CADA_MS || ULTIMO_MS.compare_exchange(ultimo, agora, Ordering::AcqRel, Ordering::Relaxed).is_err() {
            return;
        }
        // SAFETY (all calls): handler RVAs of the validated build, cells as documented in game.rs,
        // called on a game script thread (inside the interpreter hook), as before through run_native.
        let me = unsafe { hook::call_native(base, game::native::PLAYER_PED_ID, &[]) };
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let ent = [me[0], me[1]];
        if let Some(to) = MOVER.try_lock().ok().and_then(|mut m| m.take()) {
            let c0 = to[0].to_bits() as u64 | (to[1].to_bits() as u64) << 32;
            let args = [ent[0], ent[1], c0, to[2].to_bits() as u64, 0, 1, 1, (-1.0f32).to_bits() as u64];
            unsafe { hook::call_native(base, game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, &args) };
            if let Ok(mut l) = LOG.try_lock() {
                l.push(format!("combat: moved to the respawn point {:.1} {:.1} {:.1} (script tick)", to[0], to[1], to[2]));
            }
        }
        let dead = unsafe { hook::call_native(base, game::native::IS_ENTITY_DEAD, &ent) }[0] & 1 != 0;
        let int = |rva: Option<u32>| rva.map(|rva| unsafe { hook::call_native(base, rva, &ent) }[0] as u32 as i32);
        let b = Bruto {
            ent,
            dead,
            health: int(game::combat::GET_ENTITY_HEALTH),
            max: int(game::combat::GET_ENTITY_MAX_HEALTH),
            armor: int(game::combat::GET_PED_ARMOUR),
            at: Instant::now(),
        };
        if let Ok(mut g) = LEITURA.try_lock() {
            *g = Some(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teleport_event_is_parsed_and_bounded() {
        assert_eq!(parse_teleport("__lv:teleport", "[-2403.33,-3507.56,9.24,246]"), Some(([-2403.33, -3507.56, 9.24], 246.0)));
        assert_eq!(parse_teleport("__lv:teleport", "[1,2,3]"), Some(([1.0, 2.0, 3.0], 0.0)));
        assert!(!posicao_de_verdade([0.0, 0.0, 0.0]) && !posicao_de_verdade([0.0, -0.0, -3.47]) && !posicao_de_verdade([f32::NAN, 5.0, 0.0]));
        assert!(posicao_de_verdade([-54.6, -1821.8, 4.6]) && posicao_de_verdade([0.0, 300.0, 10.0]));
        assert_eq!(parse_teleport("__lv:teleport", "[1,2]"), None);
        assert_eq!(parse_teleport("__lv:teleport", "[1e9,2,3,4]"), None);
        assert_eq!(parse_teleport("__lv:respawn", "[1,2,3,4]"), None);
    }

    #[test]
    fn events_parse_and_garbage_is_refused() {
        assert_eq!(parse_numbers(" [1, 2.5,-3] "), Some(vec![1.0, 2.5, -3.0]));
        assert_eq!(parse_numbers("[]"), Some(vec![]));
        assert_eq!(parse_numbers("[1,\"x\"]"), None);
        assert_eq!(parse_numbers("{}"), None);
        assert_eq!(parse_numbers("[1e999]"), None);
        assert_eq!(
            parse_event("__lv:death", "[9,65535,4294967295,5000]"),
            Some(ServerEvent::Death { victim: 9, killer: NO_TARGET, weapon: WEAPON_UNKNOWN, respawn_ms: 5000 })
        );
        assert_eq!(
            parse_event("__lv:respawn", "[1.5,-2.0,30.25,90.0,200,0]"),
            Some(ServerEvent::Respawn { pos: [1.5, -2.0, 30.25], heading: 90.0, health: 200, armor: 0 })
        );
        assert_eq!(
            parse_event("__lv:damage", "[2,1,7,30,70,0,1]"),
            Some(ServerEvent::Damage { victim: 2, attacker: 1, weapon: 7, damage: 30, health: 70, armor: 0, zone: 1 })
        );
        assert_eq!(parse_event("__lv:death", "[9,1]"), None, "too few arguments");
        assert_eq!(parse_event("__lv:death", "[70000,1,0,0]"), None, "id out of range");
        assert_eq!(parse_event("__lv:teleport", "[1,2,3,4]"), None, "not a combat event");
    }

    #[test]
    fn health_scale() {
        assert_eq!(to_server_health(200, 200, 100, 200), Some(200));
        assert_eq!(to_server_health(150, 200, 100, 200), Some(100));
        assert_eq!(to_server_health(101, 200, 100, 200), Some(2));
        assert_eq!(to_server_health(100, 200, 100, 200), Some(0), "at the dead threshold");
        assert_eq!(to_server_health(40, 200, 100, 200), Some(0));
        assert_eq!(to_server_health(500, 200, 100, 200), Some(200), "never above the maximum");
        assert_eq!(to_server_health(1, 1000, 0, 100), Some(1), "alive never rounds to dead");
        assert_eq!(to_server_health(50, 100, 100, 200), None, "nonsense range");
    }

    #[test]
    fn unknown_values_are_sent_as_minus_one_and_repeated() {
        let mut l = Local::default();
        let t = Instant::now();
        let alive = Reading { dead: Some(false), ..Reading::default() };
        assert_eq!(l.loadout(&alive, t), Some(Loadout { weapon: WEAPON_UNKNOWN, health: -1, armor: -1 }));
        assert_eq!(l.loadout(&alive, t + Duration::from_millis(50)), None, "nothing changed");
        assert!(l.loadout(&alive, t + LOADOUT_EVERY).is_some(), "repeated because the packet can be lost");
        let armed = Reading { dead: Some(false), health: Some(180), armor: Some(40), weapon: Some(7) };
        assert_eq!(l.loadout(&armed, t + LOADOUT_EVERY + Duration::from_millis(50)), Some(Loadout { weapon: 7, health: 180, armor: 40 }), "a change goes at once");
    }

    #[test]
    fn a_game_death_is_reported_until_the_server_knows_and_not_again_after_respawn() {
        let me = 4;
        let mut l = Local::default();
        let mut t = Instant::now();
        let mut step = |l: &mut Local, r: &Reading| {
            t += LOADOUT_EVERY;
            l.loadout(r, t).unwrap().health
        };
        let alive = Reading { dead: Some(false), ..Reading::default() };
        let dead = Reading { dead: Some(true), ..Reading::default() };
        assert_eq!(step(&mut l, &alive), -1);
        assert_eq!(step(&mut l, &dead), 0);
        assert_eq!(step(&mut l, &dead), 0, "still not acknowledged: keep telling the server");
        l.on_vitals(me, &[(9, Vitals::default()), (me, Vitals { flags: VITALS_DEAD, ..Vitals::default() })]);
        assert_eq!(step(&mut l, &dead), -1);
        // the server respawns us while the game still shows the ped dead
        l.on_event(me, &ServerEvent::Respawn { pos: [1.0, 2.0, 3.0], heading: 0.0, health: 200, armor: 0 });
        l.on_vitals(me, &[(me, Vitals { health: 200, ..Vitals::default() })]);
        assert_eq!(step(&mut l, &dead), -1, "must not die again on the server");
        assert_eq!(l.take_spawn(&dead), None, "a dead ped is not moved");
        assert!(l.spawn_pending());
        assert_eq!(step(&mut l, &alive), -1);
        assert_eq!(l.take_spawn(&alive), Some(([1.0, 2.0, 3.0], 0.0)));
        assert_eq!(l.take_spawn(&alive), None, "applied once");
        // a new death in the game is reported again
        assert_eq!(step(&mut l, &dead), 0);
        // the death event alone also acknowledges it
        assert!(l.on_event(me, &ServerEvent::Death { victim: me, killer: NO_TARGET, weapon: 0, respawn_ms: 5000 }).unwrap().contains("the world"));
        assert_eq!(step(&mut l, &dead), -1);
    }

    #[test]
    fn a_shot_with_a_new_weapon_sends_the_loadout_first() {
        let mut l = Local::default();
        let t = Instant::now();
        let ak = Reading { dead: Some(false), weapon: Some(0x5875_B5DC), ..Reading::default() };
        assert_eq!(l.loadout(&ak, t).unwrap().weapon, 0x5875_B5DC);
        assert_eq!(l.arma_do_tiro(0x5875_B5DC, t), None, "same weapon: nothing extra");
        // switched to the M4 and fired before the next loadout
        assert_eq!(l.arma_do_tiro(0x5DD5_E66D, t), Some(Loadout { weapon: 0x5DD5_E66D, health: -1, armor: -1 }));
        assert_eq!(l.arma_do_tiro(0x5DD5_E66D, t), None);
        let m4 = Reading { weapon: Some(0x5DD5_E66D), health: Some(180), ..ak };
        assert!(l.loadout(&m4, t + Duration::from_millis(10)).is_some(), "the health goes again with the next loadout");
        assert!(Local::default().arma_do_tiro(1, t).is_some(), "nothing sent yet");
    }

    #[test]
    fn other_players_events_do_not_touch_our_state() {
        let mut l = Local::default();
        assert!(l.on_event(4, &ServerEvent::Damage { victim: 8, attacker: 9, weapon: 0, damage: 5, health: 1, armor: 0, zone: 0 }).is_none());
        l.on_event(4, &ServerEvent::Death { victim: 8, killer: 9, weapon: 0, respawn_ms: 1 });
        l.on_vitals(4, &[(8, Vitals { flags: VITALS_DEAD, ..Vitals::default() })]);
        assert!(l.server.is_none());
        let dead = Reading { dead: Some(true), ..Reading::default() };
        assert_eq!(l.loadout(&dead, Instant::now()).unwrap().health, 0);
    }
}
