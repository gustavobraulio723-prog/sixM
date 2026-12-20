//! How a puppet follows its remote player: walk there with a game task when that is plausible,
//! jump when it is too far or too fast. Pure decisions and argument packing; no game calls.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Put the ped at the target (too far behind, too fast for feet, or position unknown).
    Teleport,
    /// Give the ped a "go straight to" task. `ratio` is the game's move ratio: 1 walk, 2 run, 3 sprint.
    Walk { to: [f32; 3], ratio: f32 },
    /// Close enough and the remote player is standing: leave the ped alone.
    Stay,
}

/// Beyond this distance the ped is put in place instead of walking.
/// v179: 9 m (v178 6 m pulava ~50 vezes em 80 s com bots correndo em curva: o boneco "sumia e aparecia"; o servidor
/// agora compensa o atraso do tiro, então o boneco não precisa estar colado). v178: era 20 m; medido no jogo (PvP, bots correndo) o boneco ficava 10-20 m atrás e o tiro nele era recusado.
pub const TELEPORT_BEYOND_M: f32 = 9.0;
/// Faster than this the remote is not on foot (no vehicles for puppets yet): slide.
pub const ON_FOOT_MAX_MPS: f32 = 9.0;
/// How far ahead of the remote the walk target is placed, in seconds of its velocity.
pub const LEAD_S: f32 = 1.0;

/// What the remote player is doing, judged only from the position/velocity we receive.
/// The protocol's `anim`/`flags` fields carry nothing yet (lv sends anim 0; flags only mark
/// teleports), so this is the only measured source of "standing / walking / running / jumping".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gait {
    Idle,
    Walk,
    Run,
    Sprint,
    /// Clearly going up or down faster than a slope allows: a jump or a fall.
    Airborne,
}

/// Vertical speed beyond which a body on foot is taken to be in the air (m/s). Walking up the
/// steepest stairs is about 1 m/s vertical; a GTA-style jump starts near 4-5 m/s (not measured in VI).
pub const AIRBORNE_VZ_MPS: f32 = 2.0;

pub fn gait(vel: [f32; 3]) -> Gait {
    let speed = hspeed(vel);
    if vel[2].is_finite() && vel[2].abs() > AIRBORNE_VZ_MPS && speed <= ON_FOOT_MAX_MPS {
        return Gait::Airborne;
    }
    if !speed.is_finite() || speed < 0.3 {
        Gait::Idle
    } else if speed <= 1.8 {
        Gait::Walk
    } else if speed <= 3.0 {
        Gait::Run
    } else {
        Gait::Sprint
    }
}

/// Jump animation: DESCONHECIDO. No TASK_JUMP / ped-config native is measured for 1.0.2.1, so an
/// airborne remote is followed by deferred placement (the body traces the arc at 20 Hz, legs still).
/// Recipe: find TASK_JUMP in the VISE native catalogue for this build, read its handler's
/// argument reads like `go_straight_args` (RVA of callee, cells used), call it once from the
/// console on a created ped and watch it in game; only then switch `Gait::Airborne` to it.
pub const JUMP_TASK_KNOWN: bool = false;

/// Plausibility of a received remote position/velocity: finite, inside the map bounds the
/// spawn code accepts (|x|,|y| < 32768 m), a sane height, and a speed no vehicle reaches.
pub fn remote_ok(pos: [f32; 3], vel: [f32; 3]) -> bool {
    pos.iter().chain(vel.iter()).all(|v| v.is_finite())
        && pos[0].abs() < 32768.0
        && pos[1].abs() < 32768.0
        && pos[2] > -1000.0
        && pos[2] < 10000.0
        && vel.iter().all(|v| v.abs() < 300.0)
}

fn hspeed(vel: [f32; 3]) -> f32 {
    (vel[0] * vel[0] + vel[1] * vel[1]).sqrt()
}

pub fn decide(actual: Option<[f32; 3]>, target: [f32; 3], vel: [f32; 3]) -> Move {
    let Some(actual) = actual.filter(|a| a.iter().all(|v| v.is_finite())) else { return Move::Teleport };
    let err = ((actual[0] - target[0]).powi(2) + (actual[1] - target[1]).powi(2) + (actual[2] - target[2]).powi(2)).sqrt();
    let speed = hspeed(vel);
    if !err.is_finite() || !speed.is_finite() || err > TELEPORT_BEYOND_M || speed > ON_FOOT_MAX_MPS {
        return Move::Teleport;
    }
    let g = gait(vel);
    if g == Gait::Airborne && !JUMP_TASK_KNOWN {
        return Move::Teleport;
    }
    if g == Gait::Idle && err < 1.0 {
        return Move::Stay;
    }
    // In the first game test (2026-12-14) a puppet at "run" fell 3-7 m behind a remote moving
    // at about 3.5 m/s, so the gait steps up early and again for every few metres of lag.
    let mut ratio: f32 = match g {
        Gait::Idle | Gait::Walk => 1.0,
        Gait::Run => 2.0,
        _ => 3.0,
    };
    if err > 2.0 {
        ratio += 1.0;
    }
    if err > 6.0 {
        ratio += 1.0;
    }
    let ratio = ratio.min(3.0);
    let lead = if speed < 0.3 { 0.0 } else { LEAD_S };
    Move::Walk { to: [target[0] + vel[0] * lead, target[1] + vel[1] * lead, target[2] + vel[2] * lead], ratio }
}

/// Whether a new task is worth giving: the gait changed, the goal moved, or the old task is stale.
/// A new task makes the ped start the move again, so identical ones are not repeated.
pub fn should_retask(last: Option<([f32; 3], f32, f32)>, to: [f32; 3], ratio: f32) -> bool {
    let Some((last_to, last_ratio, age_s)) = last else { return true };
    if age_s < 0.25 {
        return false;
    }
    let moved = ((to[0] - last_to[0]).powi(2) + (to[1] - last_to[1]).powi(2) + (to[2] - last_to[2]).powi(2)).sqrt();
    last_ratio != ratio || moved > 1.5 || age_s > 2.0
}

/// When the remote stopped and the puppet is "close enough", it may still be walking towards
/// the last goal, which was placed up to `LEAD_S` ahead of a moving remote. Returns true when that
/// old goal is more than 1 m from where the remote actually stands, so a short walk to the exact
/// spot is given instead of letting the ped overshoot.
pub fn needs_settle(last_goal: Option<[f32; 3]>, target: [f32; 3]) -> bool {
    let Some(g) = last_goal else { return false };
    ((g[0] - target[0]).powi(2) + (g[1] - target[1]).powi(2) + (g[2] - target[2]).powi(2)).sqrt() > 1.0
}

/// "No final heading" value; the task function itself uses this constant as its default.
pub const NO_HEADING: f32 = 40000.0;

/// Argument cells of `TASK::TASK_GO_STRAIGHT_TO_COORD` on build 1.0.2.1.
///
/// After the ped (cells 0-1) the handler copies 80 bytes as one packed struct, not as one value
/// per cell. Layout read from the function it calls (RVA 0x044E7260):
/// +0x00 target x,y,z (f32) · +0x10 move ratio f32 · +0x14 timeout ms i32 (-1 = none, otherwise
/// must be > 0) · +0x18 flag u8 · +0x1C f32 (stored in the task; meaning not measured) ·
/// +0x20 final heading f32, used when the two fields after it are zero · +0x24 entity to face
/// (16 bytes) · +0x40 point to face (x,y,z).
pub fn go_straight_args(ped: (u64, u64), to: [f32; 3], ratio: f32, timeout_ms: i32, field_1c: f32, final_heading: f32) -> [u64; 12] {
    let b = |v: f32| v.to_bits() as u64;
    [
        ped.0,
        ped.1,
        b(to[0]) | (b(to[1]) << 32),
        b(to[2]),
        b(ratio) | ((timeout_ms as u32 as u64) << 32),
        b(field_1c) << 32,
        b(final_heading),
        0,
        0,
        0,
        0,
        0,
    ]
}

/// Argument cells of `TASK::TASK_GO_TO_COORD_WHILE_AIMING_AT_COORD` on build 1.0.2.1: the handler unpacks
/// +0 ped (16 B), +0x10 to (v3), +0x20 aim (v3), +0x30 f32 ratio, +0x38 f32 near, +0x40 i32 raise,
/// +0x48 i32 flags, +0x50 u32 firing pattern, +0x58 entity to aim at (16 B, none here).
pub fn aim_while_going_args(ped: (u64, u64), to: [f32; 3], aim: [f32; 3], ratio: f32) -> [u64; 13] {
    let b = |v: f32| v.to_bits() as u64;
    [ped.0, ped.1, b(to[0]) | (b(to[1]) << 32), b(to[2]), b(aim[0]) | (b(aim[1]) << 32), b(aim[2]), b(ratio), b(0.25), 1, 16, 0, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v190_mira_celulas() {
        let a = aim_while_going_args((7, 8), [1.0, 2.0, 3.0], [4.0, 5.0, 6.0], 2.0);
        assert_eq!(&a[..2], &[7, 8]);
        assert_eq!(f32::from_bits(a[2] as u32), 1.0);
        assert_eq!(f32::from_bits((a[2] >> 32) as u32), 2.0);
        assert_eq!(f32::from_bits(a[5] as u32), 6.0);
        assert_eq!(f32::from_bits(a[6] as u32), 2.0);
        assert_eq!((a[8], a[9], a[11], a[12]), (1, 16, 0, 0));
    }

    #[test]
    fn remote_plausibility() {
        assert!(remote_ok([100.0, -2000.0, 30.0], [3.0, 0.0, -1.0]));
        assert!(!remote_ok([f32::NAN, 0.0, 0.0], [0.0; 3]));
        assert!(!remote_ok([0.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0]));
        assert!(!remote_ok([40000.0, 0.0, 0.0], [0.0; 3]));
        assert!(!remote_ok([0.0, 0.0, 50000.0], [0.0; 3]));
        assert!(!remote_ok([0.0, 0.0, 0.0], [0.0, 900.0, 0.0]));
    }

    #[test]
    fn far_fast_or_unknown_means_teleport() {
        let t = [10.0, 0.0, 0.0];
        assert_eq!(decide(None, t, [0.0; 3]), Move::Teleport);
        assert_eq!(decide(Some([f32::NAN, 0.0, 0.0]), t, [0.0; 3]), Move::Teleport);
        assert_eq!(decide(Some([-11.0, 0.0, 0.0]), t, [0.0; 3]), Move::Teleport, "21 m behind");
        assert_eq!(decide(Some([0.0, 0.0, 0.0]), t, [0.0; 3]), Move::Teleport, "10 m behind: jumps (9 m since v179)");
        assert!(matches!(decide(Some([5.0, 0.0, 0.0]), t, [0.0; 3]), Move::Walk { ratio, .. } if ratio == 2.0), "5 m behind: run to catch up, no jump");
        assert_eq!(decide(Some([9.0, 0.0, 0.0]), t, [20.0, 0.0, 0.0]), Move::Teleport, "vehicle speed");
    }

    #[test]
    fn standing_close_is_left_alone() {
        assert_eq!(decide(Some([9.5, 0.0, 0.0]), [10.0, 0.0, 0.0], [0.1, 0.0, 0.0]), Move::Stay);
    }

    #[test]
    fn walking_runs_ahead_of_the_remote_and_picks_a_gait() {
        let t = [10.0, 0.0, 0.0];
        assert_eq!(decide(Some([9.0, 0.0, 0.0]), t, [1.5, 0.0, 0.0]), Move::Walk { to: [11.5, 0.0, 0.0], ratio: 1.0 });
        assert!(matches!(decide(Some([9.0, 0.0, 0.0]), t, [2.5, 0.0, 0.0]), Move::Walk { ratio, .. } if ratio == 2.0));
        assert!(matches!(decide(Some([9.0, 0.0, 0.0]), t, [4.0, 0.0, 0.0]), Move::Walk { ratio, .. } if ratio == 3.0));
        assert!(matches!(decide(Some([7.0, 0.0, 0.0]), t, [1.5, 0.0, 0.0]), Move::Walk { ratio, .. } if ratio == 2.0), "3 m behind: hurry");
        assert_eq!(decide(Some([8.0, 0.0, 0.0]), t, [0.0; 3]), Move::Walk { to: t, ratio: 1.0 }, "remote stopped 2 m away: walk to the exact spot");
    }

    #[test]
    fn gait_from_received_velocity() {
        assert_eq!(gait([0.0; 3]), Gait::Idle);
        assert_eq!(gait([1.2, 0.0, 0.0]), Gait::Walk);
        assert_eq!(gait([0.0, 2.5, 0.3]), Gait::Run, "small slope is still running");
        assert_eq!(gait([4.0, 0.0, 0.0]), Gait::Sprint);
        assert_eq!(gait([2.0, 0.0, 4.5]), Gait::Airborne, "jump");
        assert_eq!(gait([0.0, 0.0, -6.0]), Gait::Airborne, "fall");
        assert_eq!(decide(Some([9.5, 0.0, 0.0]), [10.0, 0.0, 0.0], [1.0, 0.0, 4.5]), Move::Teleport, "jump arc is placed, not walked");
    }

    #[test]
    fn stopped_remote_pulls_back_an_overshooting_goal() {
        assert!(!needs_settle(None, [0.0; 3]));
        assert!(!needs_settle(Some([0.5, 0.0, 0.0]), [0.0; 3]));
        assert!(needs_settle(Some([3.0, 0.0, 0.0]), [0.0; 3]));
    }

    #[test]
    fn identical_tasks_are_not_repeated() {
        let to = [1.0, 2.0, 3.0];
        assert!(should_retask(None, to, 1.0));
        assert!(!should_retask(Some((to, 1.0, 0.5)), to, 1.0), "same goal, same gait");
        assert!(should_retask(Some((to, 1.0, 0.5)), to, 2.0), "gait changed");
        assert!(should_retask(Some((to, 1.0, 0.5)), [3.0, 2.0, 3.0], 1.0), "goal moved 2 m");
        assert!(!should_retask(Some((to, 1.0, 0.1)), [3.0, 2.0, 3.0], 2.0), "not more often than 4 times a second");
        assert!(should_retask(Some((to, 1.0, 2.5)), to, 1.0), "refresh a stale task");
    }

    #[test]
    fn task_struct_is_packed_as_the_function_reads_it() {
        let a = go_straight_args((0xAAAA, 0xBBBB), [1.0, 2.0, 3.0], 2.0, -1, 0.25, NO_HEADING);
        let mut bytes = Vec::new();
        for c in &a[2..] {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        let f = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        assert_eq!((a[0], a[1]), (0xAAAA, 0xBBBB));
        assert_eq!([f(0x00), f(0x04), f(0x08)], [1.0, 2.0, 3.0]);
        assert_eq!(f(0x10), 2.0);
        assert_eq!(i32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()), -1);
        assert_eq!(bytes[0x18], 0);
        assert_eq!(f(0x1C), 0.25);
        assert_eq!(f(0x20), 40000.0);
        assert!(bytes[0x24..0x50].iter().all(|b| *b == 0), "no entity or point to face");
        assert_eq!(bytes.len(), 80);
    }
}
