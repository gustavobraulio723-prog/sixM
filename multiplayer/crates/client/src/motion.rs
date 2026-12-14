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
pub const TELEPORT_BEYOND_M: f32 = 20.0;
/// Faster than this the remote is not on foot (no vehicles for puppets yet): slide.
pub const ON_FOOT_MAX_MPS: f32 = 9.0;
/// How far ahead of the remote the walk target is placed, in seconds of its velocity.
pub const LEAD_S: f32 = 1.0;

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
    if speed < 0.3 && err < 1.0 {
        return Move::Stay;
    }
    // In the first game test (2026-12-14) a puppet at "run" fell 3-7 m behind a remote moving
    // at about 3.5 m/s, so the gait steps up early and again for every few metres of lag.
    let mut ratio: f32 = if speed <= 1.8 { 1.0 } else if speed <= 3.0 { 2.0 } else { 3.0 };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_fast_or_unknown_means_teleport() {
        let t = [10.0, 0.0, 0.0];
        assert_eq!(decide(None, t, [0.0; 3]), Move::Teleport);
        assert_eq!(decide(Some([f32::NAN, 0.0, 0.0]), t, [0.0; 3]), Move::Teleport);
        assert_eq!(decide(Some([-11.0, 0.0, 0.0]), t, [0.0; 3]), Move::Teleport, "21 m behind");
        assert!(matches!(decide(Some([0.0, 0.0, 0.0]), t, [0.0; 3]), Move::Walk { ratio, .. } if ratio == 3.0), "10 m behind: sprint, no jump");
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
