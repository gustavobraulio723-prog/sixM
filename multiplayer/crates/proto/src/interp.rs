//! Client-side interpolation / extrapolation buffer for remote players.
//!
//! Pure: no clock, no I/O. The caller feeds samples stamped with *server*
//! time (`tick / snapshot_hz`) and asks for the pose at a render time that
//! lags the newest sample by `delay` (typically 2-3 snapshot intervals, so
//! there are normally two samples around it even when far players are only
//! sent every 2nd or 4th snapshot). If the render time passes the newest
//! sample (loss, or the player stopped being sent) the pose is extrapolated
//! from the last velocity, for at most `max_extrapolation` seconds, then held.

use crate::{dequantize_cm, dequantize_velocity, dequantize_yaw_deg, PlayerState};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Metres, game coordinate system.
    pub pos: [f32; 3],
    /// Degrees, 0..360.
    pub yaw_deg: f32,
    /// m/s.
    pub vel: [f32; 3],
    pub flags: u16,
    pub anim: u16,
    /// True when render time was past the newest sample.
    pub extrapolated: bool,
}

#[derive(Clone, Debug)]
pub struct Buffer {
    samples: VecDeque<(f64, PlayerState)>,
    capacity: usize,
}

/// Shortest signed angle from `a` to `b`, degrees, in (-180, 180].
pub fn angle_delta_deg(a: f32, b: f32) -> f32 {
    let mut d = (b - a) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d <= -180.0 {
        d += 360.0;
    }
    d
}

/// How far behind the newest sample to render a player that is currently sent every
/// `gap` seconds: one gap plus one snapshot interval of slack for jitter, never less than
/// two snapshot intervals. With this the render time normally sits between two samples
/// (pure interpolation) at every adaptive rate.
pub fn suggested_delay(gap: Option<f64>, snapshot_dt: f64) -> f64 {
    (gap.unwrap_or(snapshot_dt) + snapshot_dt).max(2.0 * snapshot_dt)
}

fn wrap360(d: f32) -> f32 {
    let r = d % 360.0;
    if r < 0.0 { r + 360.0 } else { r }
}

fn pose_of(s: &PlayerState, extrapolated: bool) -> Pose {
    Pose {
        pos: [dequantize_cm(s.pos[0]), dequantize_cm(s.pos[1]), dequantize_cm(s.pos[2])],
        yaw_deg: dequantize_yaw_deg(s.yaw),
        vel: [dequantize_velocity(s.vel[0]), dequantize_velocity(s.vel[1]), dequantize_velocity(s.vel[2])],
        flags: s.flags,
        anim: s.anim,
        extrapolated,
    }
}

/// Whether two samples are further apart than `snap_m` metres (a teleport, not movement).
pub fn is_jump(a: &PlayerState, b: &PlayerState, snap_m: f32) -> bool {
    if !snap_m.is_finite() {
        return false;
    }
    let lim_cm = (snap_m.max(0.0) as f64 * 100.0) as u64;
    crate::distance_sq_cm(&a.pos, &b.pos) > lim_cm.saturating_mul(lim_cm)
}

impl Buffer {
    pub fn new(capacity: usize) -> Buffer {
        Buffer { samples: VecDeque::with_capacity(capacity.max(2)), capacity: capacity.max(2) }
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Newest sample time, if any.
    pub fn newest_time(&self) -> Option<f64> {
        self.samples.back().map(|s| s.0)
    }

    /// Time between the two newest samples (how often this player is being sent right now).
    pub fn last_gap(&self) -> Option<f64> {
        let n = self.samples.len();
        if n < 2 { None } else { Some(self.samples[n - 1].0 - self.samples[n - 2].0) }
    }

    /// Adds a sample. Samples not newer than the newest one (duplicates from
    /// multi-part snapshots, reordered datagrams) are dropped. Returns whether it was kept.
    pub fn push(&mut self, t: f64, state: PlayerState) -> bool {
        if let Some(&(last, _)) = self.samples.back() {
            if t <= last {
                return false;
            }
        }
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back((t, state));
        true
    }

    /// Pose at `render_t` (server seconds). None only when empty.
    pub fn sample(&self, render_t: f64, max_extrapolation: f64) -> Option<Pose> {
        self.sample_snap(render_t, max_extrapolation, f32::INFINITY)
    }

    /// Like `sample`, but two neighbouring samples further apart than `snap_m` metres are a
    /// teleport (respawn, warp, entering a far interior): the pose holds the older sample and
    /// switches to the newer one at its time instead of sliding across the map. Extrapolation
    /// also stops (velocity zero) when the newest step was such a jump.
    pub fn sample_snap(&self, render_t: f64, max_extrapolation: f64, snap_m: f32) -> Option<Pose> {
        let (&(t0, ref first), &(tn, ref last)) = (self.samples.front()?, self.samples.back()?);
        if render_t <= t0 {
            return Some(pose_of(first, false));
        }
        if render_t >= tn {
            let mut p = pose_of(last, render_t > tn);
            let n = self.samples.len();
            if n >= 2 && is_jump(&self.samples[n - 2].1, last, snap_m) {
                p.vel = [0.0; 3];
            }
            let dt = (render_t - tn).min(max_extrapolation.max(0.0)) as f32;
            for i in 0..3 {
                p.pos[i] += p.vel[i] * dt;
            }
            return Some(p);
        }
        // first sample strictly after render_t; there is one before it because render_t > t0
        let hi = self.samples.partition_point(|s| s.0 <= render_t);
        let (ta, ref a) = self.samples[hi - 1];
        let (tb, ref b) = self.samples[hi];
        let f = ((render_t - ta) / (tb - ta)) as f32;
        let (pa, pb) = (pose_of(a, false), pose_of(b, false));
        if is_jump(a, b, snap_m) {
            return Some(pa);
        }
        let lerp = |x: f32, y: f32| x + (y - x) * f;
        Some(Pose {
            pos: [lerp(pa.pos[0], pb.pos[0]), lerp(pa.pos[1], pb.pos[1]), lerp(pa.pos[2], pb.pos[2])],
            yaw_deg: wrap360(pa.yaw_deg + angle_delta_deg(pa.yaw_deg, pb.yaw_deg) * f),
            vel: [lerp(pa.vel[0], pb.vel[0]), lerp(pa.vel[1], pb.vel[1]), lerp(pa.vel[2], pb.vel[2])],
            // discrete fields switch at the later sample
            flags: if f < 1.0 { pa.flags } else { pb.flags },
            anim: if f < 1.0 { pa.anim } else { pb.anim },
            extrapolated: false,
        })
    }

    /// Drops samples that can no longer be needed for `render_t` (keeps one at or before it).
    pub fn trim(&mut self, render_t: f64) {
        while self.samples.len() > 2 && self.samples[1].0 <= render_t {
            self.samples.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{quantize_meters, quantize_velocity, quantize_yaw_deg};

    fn st(x_m: f32, yaw: f32, vx: f32) -> PlayerState {
        PlayerState {
            pos: [quantize_meters(x_m).unwrap(), 0, 0],
            yaw: quantize_yaw_deg(yaw).unwrap(),
            vel: [quantize_velocity(vx).unwrap(), 0, 0],
            flags: 1,
            anim: 2,
        }
    }

    #[test]
    fn empty_gives_none() {
        assert!(Buffer::new(8).sample(1.0, 0.25).is_none());
    }

    #[test]
    fn interpolates_between_samples() {
        let mut b = Buffer::new(8);
        b.push(1.0, st(0.0, 0.0, 10.0));
        b.push(1.1, st(1.0, 90.0, 10.0));
        let p = b.sample(1.05, 0.25).unwrap();
        assert!((p.pos[0] - 0.5).abs() < 0.01, "{p:?}");
        assert!((p.yaw_deg - 45.0).abs() < 0.1);
        assert!(!p.extrapolated);
        // exactly on a sample
        assert!((b.sample(1.1, 0.25).unwrap().pos[0] - 1.0).abs() < 0.01);
    }

    #[test]
    fn uneven_spacing_from_adaptive_rate() {
        let mut b = Buffer::new(8);
        b.push(0.0, st(0.0, 0.0, 0.0));
        b.push(0.2, st(2.0, 0.0, 0.0)); // far player sent every 4th snapshot
        b.push(0.25, st(2.5, 0.0, 0.0));
        assert!((b.sample(0.1, 0.0).unwrap().pos[0] - 1.0).abs() < 0.01);
        assert!((b.sample(0.225, 0.0).unwrap().pos[0] - 2.25).abs() < 0.01);
    }

    #[test]
    fn yaw_takes_shortest_way_across_zero() {
        let mut b = Buffer::new(8);
        b.push(0.0, st(0.0, 350.0, 0.0));
        b.push(1.0, st(0.0, 10.0, 0.0));
        let y = b.sample(0.5, 0.0).unwrap().yaw_deg;
        assert!(y < 0.1 || y > 359.9, "{y}");
        assert!((angle_delta_deg(10.0, 350.0) + 20.0).abs() < 1e-4);
        assert!((angle_delta_deg(-170.0, 170.0) + 20.0).abs() < 1e-4);
    }

    #[test]
    fn extrapolates_then_holds() {
        let mut b = Buffer::new(8);
        b.push(0.0, st(0.0, 0.0, 4.0));
        b.push(0.1, st(0.4, 0.0, 4.0));
        let p = b.sample(0.2, 0.25).unwrap();
        assert!(p.extrapolated);
        assert!((p.pos[0] - 0.8).abs() < 0.01);
        // capped at 0.25 s past the newest sample
        let p = b.sample(5.0, 0.25).unwrap();
        assert!((p.pos[0] - 1.4).abs() < 0.01, "{p:?}");
    }

    #[test]
    fn delay_follows_the_send_rate() {
        let mut b = Buffer::new(8);
        assert_eq!(b.last_gap(), None);
        assert!((suggested_delay(b.last_gap(), 0.05) - 0.1).abs() < 1e-9);
        b.push(0.0, st(0.0, 0.0, 0.0));
        b.push(0.4, st(1.0, 0.0, 0.0)); // sent every 8th snapshot at 20 Hz
        assert!((b.last_gap().unwrap() - 0.4).abs() < 1e-9);
        let d = suggested_delay(b.last_gap(), 0.05);
        assert!((d - 0.45).abs() < 1e-9);
        // rendering `d` behind the arrival of the newest sample is still inside the buffer
        assert!(!b.sample(0.4 + 0.04 - d, 0.25).unwrap().extrapolated);
    }

    #[test]
    fn far_jump_snaps_instead_of_sliding() {
        let mut b = Buffer::new(8);
        b.push(0.0, st(0.0, 0.0, 0.0));
        b.push(0.1, st(500.0, 0.0, 0.0)); // respawn across the map
        let p = b.sample_snap(0.05, 0.25, 30.0).unwrap();
        assert_eq!(p.pos[0], 0.0, "holds the old place until the jump");
        assert_eq!(b.sample_snap(0.1, 0.25, 30.0).unwrap().pos[0], 500.0);
        // plain sample still interpolates (old behaviour)
        assert!((b.sample(0.05, 0.25).unwrap().pos[0] - 250.0).abs() < 0.1);
        // short steps still interpolate with snapping on
        b.push(0.2, st(501.0, 0.0, 10.0));
        assert!((b.sample_snap(0.15, 0.25, 30.0).unwrap().pos[0] - 500.5).abs() < 0.01);
    }

    #[test]
    fn no_extrapolation_right_after_a_jump() {
        let mut b = Buffer::new(8);
        b.push(0.0, st(0.0, 0.0, 0.0));
        b.push(0.1, st(800.0, 0.0, 50.0));
        let p = b.sample_snap(0.3, 0.25, 30.0).unwrap();
        assert_eq!(p.pos[0], 800.0);
        assert!(!is_jump(&st(0.0, 0.0, 0.0), &st(29.0, 0.0, 0.0), 30.0));
        assert!(!is_jump(&st(0.0, 0.0, 0.0), &st(900.0, 0.0, 0.0), f32::INFINITY));
    }

    #[test]
    fn before_first_sample_holds_first() {
        let mut b = Buffer::new(8);
        b.push(1.0, st(3.0, 0.0, 9.0));
        b.push(2.0, st(4.0, 0.0, 9.0));
        let p = b.sample(0.0, 1.0).unwrap();
        assert_eq!(p.pos[0], 3.0);
        assert!(!p.extrapolated);
    }

    #[test]
    fn drops_old_and_duplicate_samples_and_caps_capacity() {
        let mut b = Buffer::new(3);
        assert!(b.push(1.0, st(1.0, 0.0, 0.0)));
        assert!(!b.push(1.0, st(9.0, 0.0, 0.0)));
        assert!(!b.push(0.5, st(9.0, 0.0, 0.0)));
        for i in 2..10 {
            assert!(b.push(i as f64, st(i as f32, 0.0, 0.0)));
        }
        assert_eq!(b.len(), 3);
        assert_eq!(b.newest_time(), Some(9.0));
        b.trim(8.5);
        assert_eq!(b.len(), 2);
        assert!((b.sample(8.5, 0.0).unwrap().pos[0] - 8.5).abs() < 0.01);
    }
}
