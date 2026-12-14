//! Remote vehicles on the client: a snapshot buffer and a pure interpolation function, plus the
//! (switched off) game side.
//!
//! Interpolation: remote vehicles are drawn `INTERP_DELAY_S` in the past, between the two
//! snapshots around that time. Position is linear, angles take the short way round. If the
//! newest snapshot is older than the render time, the last state is carried forward with its
//! velocity for at most `MAX_EXTRAPOLATE_S`, then held. A gap bigger than `SNAP_BEYOND_M`
//! between two snapshots is not blended (the vehicle was teleported).
//!
//! Game side: DESCONHECIDO / OFF. No vehicle-creation native is in `game::native`, and the VISE
//! native catalogue (profiles/natives.1.0.2.1.json) is not in this repository, so no RVA, hash
//! or argument layout for CREATE_VEHICLE (or for putting a ped in a seat) is used here.
//! `GAME_VEHICLES_ENABLED` stays false and nothing in this file calls the game.
//!
//! Recipe to measure before switching it on:
//! 1. In the VISE catalogue for 1.0.2.1 look up CREATE_VEHICLE, SET_PED_INTO_VEHICLE,
//!    GET_VEHICLE_PED_IS_IN, GET_ENTITY_ROTATION, GET_ENTITY_VELOCITY, SET_ENTITY_ROTATION,
//!    SET_ENTITY_VELOCITY, DELETE_VEHICLE. Copy handler RVA and hash; confirm, like the other
//!    natives in game.rs, that the hash embedded in each handler matches the user's exe.
//! 2. Read each handler's argument cells in the disassembly (how many cells, which are a
//!    Vector3 / Entity two-cell value) and cross-check with ragetools/vi-natives.
//! 3. Check whether CREATE_VEHICLE returns an Entity directly or an async task object that must
//!    be pinned like ped creation (VISE ped_spawn.cpp); if a task, find which script programs
//!    carry its type hash (HANDOFF: the ped task hash was absent in the measured thread).
//! 4. In game, through the console: REQUEST_MODEL on a known vehicle model, then
//!    CREATE_VEHICLE next to the player; read back GET_ENTITY_COORDS and DOES_ENTITY_EXIST every
//!    second for a minute. Then SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED on it at 20 Hz
//!    and check it follows without crashing. Only then add the values to game.rs with
//!    [file]/[runtime] notes and flip `GAME_VEHICLES_ENABLED`.
//! 5. Measure which units GET_ENTITY_ROTATION returns (degrees expected, unverified) and which
//!    axis order, to map onto the protocol's (yaw, pitch, roll).

use sixm_proto::vehicle::VehicleState;
use sixm_proto::{dequantize_cm, dequantize_velocity, dequantize_yaw_deg};

/// Creation, seating and moving vehicles in the game. Off until the natives above are measured.
pub const GAME_VEHICLES_ENABLED: bool = false;

pub const INTERP_DELAY_S: f64 = 0.1;
pub const MAX_EXTRAPOLATE_S: f64 = 0.25;
pub const SNAP_BEYOND_M: f32 = 30.0;
pub const BUFFER_LEN: usize = 16;

/// A decoded state in metres / degrees / m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: [f32; 3],
    /// Yaw, pitch, roll in degrees, 0..360.
    pub rot: [f32; 3],
    pub vel: [f32; 3],
}

impl Pose {
    pub fn from_wire(s: &VehicleState) -> Pose {
        Pose {
            pos: s.pos.map(dequantize_cm),
            rot: s.rot.map(dequantize_yaw_deg),
            vel: s.vel.map(dequantize_velocity),
        }
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Angle blend that goes the short way round; result in 0..360.
pub fn lerp_angle_deg(a: f32, b: f32, t: f32) -> f32 {
    let d = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    (a + d * t).rem_euclid(360.0)
}

fn dist(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Pure: the pose to draw at `render_t` from samples `(time_s, pose)` sorted by time.
/// `None` if there are no samples.
pub fn sample(samples: &[(f64, Pose)], render_t: f64) -> Option<Pose> {
    let first = samples.first()?;
    if render_t <= first.0 {
        return Some(first.1);
    }
    for w in samples.windows(2) {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        if render_t >= t0 && render_t <= t1 {
            if t1 <= t0 || dist(&a.pos, &b.pos) > SNAP_BEYOND_M {
                return Some(if render_t < t1 { a } else { b });
            }
            let t = ((render_t - t0) / (t1 - t0)) as f32;
            return Some(Pose {
                pos: [0, 1, 2].map(|i| lerp(a.pos[i], b.pos[i], t)),
                rot: [0, 1, 2].map(|i| lerp_angle_deg(a.rot[i], b.rot[i], t)),
                vel: [0, 1, 2].map(|i| lerp(a.vel[i], b.vel[i], t)),
            });
        }
    }
    let (tl, last) = *samples.last()?;
    let ahead = (render_t - tl).min(MAX_EXTRAPOLATE_S).max(0.0) as f32;
    Some(Pose { pos: [0, 1, 2].map(|i| last.pos[i] + last.vel[i] * ahead), ..last })
}

/// Per-vehicle buffer of received states.
#[derive(Default, Clone, Debug)]
pub struct Track {
    samples: Vec<(f64, Pose)>,
}

impl Track {
    /// Adds a state received at `t` (local seconds). Out-of-order arrivals are inserted in place.
    pub fn push(&mut self, t: f64, s: &VehicleState) {
        let p = Pose::from_wire(s);
        let at = self.samples.partition_point(|e| e.0 <= t);
        if at > 0 && self.samples[at - 1].0 == t {
            self.samples[at - 1].1 = p;
        } else {
            self.samples.insert(at, (t, p));
        }
        if self.samples.len() > BUFFER_LEN {
            let extra = self.samples.len() - BUFFER_LEN;
            self.samples.drain(..extra);
        }
    }

    /// Pose to draw at local time `now`.
    pub fn pose(&self, now: f64) -> Option<Pose> {
        sample(&self.samples, now - INTERP_DELAY_S)
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, yaw: f32, vx: f32) -> Pose {
        Pose { pos: [x, 0.0, 0.0], rot: [yaw, 0.0, 0.0], vel: [vx, 0.0, 0.0] }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn empty_and_before_first() {
        assert_eq!(sample(&[], 1.0), None);
        assert_eq!(sample(&[(1.0, p(5.0, 0.0, 0.0))], 0.0), Some(p(5.0, 0.0, 0.0)));
    }

    #[test]
    fn linear_between_samples() {
        let s = [(0.0, p(0.0, 10.0, 10.0)), (1.0, p(10.0, 20.0, 10.0))];
        let m = sample(&s, 0.25).unwrap();
        assert!(close(m.pos[0], 2.5));
        assert!(close(m.rot[0], 12.5));
        assert_eq!(sample(&s, 1.0).unwrap().pos[0], 10.0);
    }

    #[test]
    fn angles_take_short_way() {
        assert!(close(lerp_angle_deg(350.0, 10.0, 0.5), 0.0));
        assert!(close(lerp_angle_deg(10.0, 350.0, 0.25), 5.0));
        assert!(close(lerp_angle_deg(90.0, 270.0, 0.5), 180.0) || close(lerp_angle_deg(90.0, 270.0, 0.5), 0.0));
        let s = [(0.0, p(0.0, 359.0, 0.0)), (1.0, p(0.0, 1.0, 0.0))];
        let y = sample(&s, 0.5).unwrap().rot[0];
        assert!(close(y, 0.0) || close(y, 360.0), "{y}");
    }

    #[test]
    fn extrapolates_then_holds() {
        let s = [(0.0, p(0.0, 0.0, 20.0)), (1.0, p(20.0, 0.0, 20.0))];
        assert!(close(sample(&s, 1.1).unwrap().pos[0], 22.0));
        assert!(close(sample(&s, 5.0).unwrap().pos[0], 20.0 + 20.0 * MAX_EXTRAPOLATE_S as f32));
    }

    #[test]
    fn teleport_is_not_blended() {
        let s = [(0.0, p(0.0, 0.0, 0.0)), (1.0, p(500.0, 0.0, 0.0))];
        assert_eq!(sample(&s, 0.5).unwrap().pos[0], 0.0);
        assert_eq!(sample(&s, 1.0).unwrap().pos[0], 500.0);
    }

    #[test]
    fn track_orders_dedups_and_bounds() {
        let mut t = Track::default();
        let w = |x_cm: i32| VehicleState { pos: [x_cm, 0, 0], ..Default::default() };
        t.push(1.0, &w(100));
        t.push(0.5, &w(50)); // late packet
        t.push(1.0, &w(110)); // same time replaces
        assert_eq!(t.len(), 2);
        let m = t.pose(0.75 + INTERP_DELAY_S).unwrap();
        assert!(close(m.pos[0], 0.8), "{:?}", m);
        for i in 0..40 {
            t.push(2.0 + i as f64, &w(0));
        }
        assert_eq!(t.len(), BUFFER_LEN);
    }

    #[test]
    fn wire_decoding_units() {
        let s = VehicleState { pos: [150, -200, 0], rot: [16384, 0, 49152], vel: [32, 0, -16], flags: 0 };
        let m = Pose::from_wire(&s);
        assert_eq!(m.pos, [1.5, -2.0, 0.0]);
        assert_eq!(m.rot, [90.0, 0.0, 270.0]);
        assert_eq!(m.vel, [2.0, 0.0, -1.0]);
    }

    #[test]
    fn game_side_is_off() {
        assert!(!GAME_VEHICLES_ENABLED);
    }
}
