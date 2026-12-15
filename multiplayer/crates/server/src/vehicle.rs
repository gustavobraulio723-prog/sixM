//! Server-side vehicle authority. Pure: no sockets, time is passed in as seconds, and every
//! call returns the messages to send. `Server` in lib.rs only routes packets and delivers them.
//!
//! Rules:
//! - The server owns the list of vehicles, ids, seats and who may send each vehicle's state.
//! - Owner = the player who spawned it. Only the owner may delete it. When the owner leaves,
//!   their vehicles are removed.
//! - Controller = the one player whose state updates are accepted. It is the owner right after
//!   spawn, the driver while someone sits in seat 0, and stays the last driver after they get
//!   out (their game still has the car next to them and reports it settling). If the controller
//!   leaves the server, the new driver, else any occupant, else the owner takes over.
//! - Limits: vehicles per player, vehicles per server, spawn and enter distance from the
//!   player's last reported position, plausible coordinates, and a speed cap on state updates
//!   (a jump faster than `max_speed_mps` is dropped and counted).
//! - The server does not simulate physics; it relays the controller's state.

use sixm_proto::vehicle::{
    deny, removed, VehicleServerMsg, VehicleState, DRIVER_SEAT, MAX_SEATS, MAX_VEH_SNAPSHOT_ENTRIES, NOBODY,
};
use sixm_proto::{self as proto};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct VehicleConfig {
    pub max_per_player: usize,
    pub max_total: usize,
    pub max_spawn_distance_cm: u64,
    pub max_enter_distance_cm: u64,
    pub max_speed_mps: f32,
    /// Only vehicles this close to a viewer go into that viewer's snapshot.
    pub interest_radius_cm: u64,
}

impl Default for VehicleConfig {
    fn default() -> Self {
        VehicleConfig {
            max_per_player: 3,
            max_total: 512,
            max_spawn_distance_cm: 50 * 100,
            max_enter_distance_cm: 10 * 100,
            max_speed_mps: 150.0,
            interest_radius_cm: 400 * 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    One(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    pub owner: u8,
    pub model: u64,
    pub state: VehicleState,
    pub seats: [u8; MAX_SEATS],
    pub controller: u8,
    last_seq: Option<u16>,
    last_state_s: f64,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct VehicleStats {
    pub spawned: u64,
    pub removed: u64,
    pub denied: u64,
    pub not_controller: u64,
    pub stale_seq: u64,
    pub implausible: u64,
    pub too_fast: u64,
}

#[derive(Default)]
pub struct VehicleWorld {
    pub cfg: VehicleConfig,
    vehicles: BTreeMap<u16, Vehicle>,
    next_id: u16,
    pub stats: VehicleStats,
}

fn occupants(id: u16, v: &Vehicle) -> VehicleServerMsg {
    VehicleServerMsg::Occupants { vehicle: id, owner: v.owner, controller: v.controller, seats: v.seats }
}

impl VehicleWorld {
    pub fn new(cfg: VehicleConfig) -> Self {
        VehicleWorld { cfg, ..Default::default() }
    }

    pub fn get(&self, id: u16) -> Option<&Vehicle> {
        self.vehicles.get(&id)
    }

    pub fn len(&self) -> usize {
        self.vehicles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vehicles.is_empty()
    }

    fn denied(&mut self, player: u8, what: u16, reason: u8) -> Vec<(To, VehicleServerMsg)> {
        self.stats.denied += 1;
        vec![(To::One(player), VehicleServerMsg::Denied { what, reason })]
    }

    fn alloc_id(&mut self) -> Option<u16> {
        for _ in 0..=u16::MAX as u32 {
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1);
            if !self.vehicles.contains_key(&id) {
                return Some(id);
            }
        }
        None
    }

    /// `player_pos`: the requester's last reported position, `None` if it has not sent one.
    pub fn spawn(
        &mut self,
        player: u8,
        player_pos: Option<[i32; 3]>,
        req: u16,
        model: u64,
        pos: [i32; 3],
        yaw: u16,
        now_s: f64,
    ) -> Vec<(To, VehicleServerMsg)> {
        let Some(ppos) = player_pos else { return self.denied(player, req, deny::NO_POSITION) };
        if pos.iter().any(|c| c.unsigned_abs() > proto::POS_LIMIT_CM as u32) {
            return self.denied(player, req, deny::IMPLAUSIBLE);
        }
        let r = self.cfg.max_spawn_distance_cm;
        if proto::distance_sq_cm(&ppos, &pos) > r * r {
            return self.denied(player, req, deny::TOO_FAR);
        }
        if self.vehicles.values().filter(|v| v.owner == player).count() >= self.cfg.max_per_player {
            return self.denied(player, req, deny::LIMIT_PER_PLAYER);
        }
        if self.vehicles.len() >= self.cfg.max_total {
            return self.denied(player, req, deny::LIMIT_SERVER);
        }
        let Some(id) = self.alloc_id() else { return self.denied(player, req, deny::LIMIT_SERVER) };
        let state = VehicleState { pos, rot: [yaw, 0, 0], ..Default::default() };
        let v = Vehicle {
            owner: player,
            model,
            state,
            seats: [NOBODY; MAX_SEATS],
            controller: player,
            last_seq: None,
            last_state_s: now_s,
        };
        let msgs = vec![
            (To::All, VehicleServerMsg::Spawned { vehicle: id, owner: player, req, model, state }),
            (To::All, occupants(id, &v)),
        ];
        self.vehicles.insert(id, v);
        self.stats.spawned += 1;
        msgs
    }

    /// Takes `player` out of whatever seat it holds. Returns the ids that changed.
    fn unseat(&mut self, player: u8) -> Vec<u16> {
        let mut changed = Vec::new();
        for (id, v) in self.vehicles.iter_mut() {
            for s in v.seats.iter_mut() {
                if *s == player {
                    *s = NOBODY;
                    changed.push(*id);
                }
            }
        }
        changed
    }

    pub fn enter(&mut self, player: u8, player_pos: Option<[i32; 3]>, id: u16, seat: u8) -> Vec<(To, VehicleServerMsg)> {
        if seat as usize >= MAX_SEATS {
            return self.denied(player, id, deny::BAD_SEAT);
        }
        let Some(ppos) = player_pos else { return self.denied(player, id, deny::NO_POSITION) };
        let r = self.cfg.max_enter_distance_cm;
        let reason = match self.vehicles.get(&id) {
            None => Some(deny::NO_SUCH_VEHICLE),
            Some(v) if v.seats[seat as usize] == player => return Vec::new(),
            Some(v) if v.seats[seat as usize] != NOBODY => Some(deny::SEAT_TAKEN),
            Some(v) if proto::distance_sq_cm(&ppos, &v.state.pos) > r * r => Some(deny::TOO_FAR),
            Some(_) => None,
        };
        if let Some(reason) = reason {
            return self.denied(player, id, reason);
        }
        let mut changed = self.unseat(player);
        let v = self.vehicles.get_mut(&id).expect("checked above");
        v.seats[seat as usize] = player;
        if seat == DRIVER_SEAT {
            v.controller = player;
            v.last_seq = None; // a new sender starts its own sequence
        }
        changed.push(id);
        changed.sort_unstable();
        changed.dedup();
        changed.iter().map(|id| (To::All, occupants(*id, &self.vehicles[id]))).collect()
    }

    pub fn exit(&mut self, player: u8, id: u16) -> Vec<(To, VehicleServerMsg)> {
        match self.vehicles.get_mut(&id) {
            Some(v) if v.seats.contains(&player) => {
                for s in v.seats.iter_mut() {
                    if *s == player {
                        *s = NOBODY;
                    }
                }
                // The controller stays the last driver.
                vec![(To::All, occupants(id, v))]
            }
            Some(_) => self.denied(player, id, deny::NOT_ALLOWED),
            None => self.denied(player, id, deny::NO_SUCH_VEHICLE),
        }
    }

    pub fn delete(&mut self, player: u8, id: u16) -> Vec<(To, VehicleServerMsg)> {
        match self.vehicles.get(&id) {
            Some(v) if v.owner == player => {
                self.vehicles.remove(&id);
                self.stats.removed += 1;
                vec![(To::All, VehicleServerMsg::Removed { vehicle: id, reason: removed::DELETED_BY_OWNER })]
            }
            Some(_) => self.denied(player, id, deny::NOT_ALLOWED),
            None => self.denied(player, id, deny::NO_SUCH_VEHICLE),
        }
    }

    /// A state update. Silently dropped (and counted) unless it comes from the controller,
    /// is newer than the last one, plausible and not faster than the cap. Returns whether it
    /// was taken.
    pub fn state(&mut self, player: u8, id: u16, seq: u16, st: VehicleState, now_s: f64) -> bool {
        let max_speed = self.cfg.max_speed_mps;
        let Some(v) = self.vehicles.get_mut(&id) else {
            self.stats.not_controller += 1;
            return false;
        };
        if v.controller != player {
            self.stats.not_controller += 1;
            return false;
        }
        if let Some(last) = v.last_seq {
            if !proto::seq_newer(seq, last) {
                self.stats.stale_seq += 1;
                return false;
            }
        }
        if st.pos.iter().any(|c| c.unsigned_abs() > proto::POS_LIMIT_CM as u32) {
            self.stats.implausible += 1;
            return false;
        }
        let dt = (now_s - v.last_state_s).max(0.05);
        let dist_m = (proto::distance_sq_cm(&v.state.pos, &st.pos) as f64).sqrt() / 100.0;
        if dist_m / dt > max_speed as f64 {
            self.stats.too_fast += 1;
            return false;
        }
        v.state = st;
        v.last_seq = Some(seq);
        v.last_state_s = now_s;
        true
    }

    /// A player disconnected: their vehicles go, their seats free up, control moves on.
    pub fn player_left(&mut self, player: u8) -> Vec<(To, VehicleServerMsg)> {
        let mut out = Vec::new();
        let gone: Vec<u16> = self.vehicles.iter().filter(|(_, v)| v.owner == player).map(|(id, _)| *id).collect();
        for id in gone {
            self.vehicles.remove(&id);
            self.stats.removed += 1;
            out.push((To::All, VehicleServerMsg::Removed { vehicle: id, reason: removed::OWNER_LEFT }));
        }
        let mut changed = self.unseat(player);
        for (id, v) in self.vehicles.iter_mut() {
            if v.controller == player {
                let next = if v.seats[DRIVER_SEAT as usize] != NOBODY {
                    v.seats[DRIVER_SEAT as usize]
                } else {
                    v.seats.iter().copied().find(|s| *s != NOBODY).unwrap_or(v.owner)
                };
                v.controller = next;
                v.last_seq = None;
                changed.push(*id);
            }
        }
        changed.sort_unstable();
        changed.dedup();
        out.extend(changed.iter().map(|id| (To::All, occupants(*id, &self.vehicles[id]))));
        out
    }

    /// Everything a player who just joined needs to know.
    pub fn full_sync(&self, player: u8) -> Vec<(To, VehicleServerMsg)> {
        let mut out = Vec::with_capacity(self.vehicles.len() * 2);
        for (id, v) in &self.vehicles {
            out.push((To::One(player), VehicleServerMsg::Spawned { vehicle: *id, owner: v.owner, req: 0, model: v.model, state: v.state }));
            out.push((To::One(player), occupants(*id, v)));
        }
        out
    }

    /// Snapshot messages for one viewer: vehicles within the interest radius, nearest first,
    /// split across datagrams. Vehicles the viewer controls are left out (it already has them).
    pub fn snapshots_for(&self, viewer: u8, viewer_pos: &[i32; 3], tick: u32) -> Vec<VehicleServerMsg> {
        let r2 = self.cfg.interest_radius_cm * self.cfg.interest_radius_cm;
        let mut near: Vec<(u64, u16, VehicleState)> = self
            .vehicles
            .iter()
            .filter(|(_, v)| v.controller != viewer)
            .map(|(id, v)| (proto::distance_sq_cm(viewer_pos, &v.state.pos), *id, v.state))
            .filter(|e| e.0 <= r2)
            .collect();
        near.sort_unstable_by_key(|e| (e.0, e.1));
        near.chunks(MAX_VEH_SNAPSHOT_ENTRIES)
            .map(|c| VehicleServerMsg::Snapshot { tick, entries: c.iter().map(|e| (e.1, e.2)).collect() })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Option<[i32; 3]> = Some([0, 0, 0]);

    fn world() -> VehicleWorld {
        VehicleWorld::new(VehicleConfig::default())
    }

    fn spawn_ok(w: &mut VehicleWorld, player: u8) -> u16 {
        let m = w.spawn(player, P, 1, 42, [300, 0, 0], 0, 0.0);
        match m[0].1 {
            VehicleServerMsg::Spawned { vehicle, owner, .. } => {
                assert_eq!(owner, player);
                vehicle
            }
            ref x => panic!("{x:?}"),
        }
    }

    fn st(x_cm: i32) -> VehicleState {
        VehicleState { pos: [x_cm, 0, 0], ..Default::default() }
    }

    #[test]
    fn spawn_limits() {
        let mut w = world();
        assert_eq!(w.spawn(1, None, 5, 0, [0; 3], 0, 0.0)[0].1, VehicleServerMsg::Denied { what: 5, reason: deny::NO_POSITION });
        assert_eq!(w.spawn(1, P, 5, 0, [100 * 100, 0, 0], 0, 0.0)[0].1, VehicleServerMsg::Denied { what: 5, reason: deny::TOO_FAR });
        assert_eq!(
            w.spawn(1, Some([proto::POS_LIMIT_CM; 3]), 5, 0, [proto::POS_LIMIT_CM + 1, 0, 0], 0, 0.0)[0].1,
            VehicleServerMsg::Denied { what: 5, reason: deny::IMPLAUSIBLE }
        );
        for _ in 0..3 {
            spawn_ok(&mut w, 1);
        }
        assert_eq!(w.spawn(1, P, 6, 0, [0; 3], 0, 0.0)[0].1, VehicleServerMsg::Denied { what: 6, reason: deny::LIMIT_PER_PLAYER });
        w.cfg.max_total = 4;
        spawn_ok(&mut w, 2);
        assert_eq!(w.spawn(3, P, 7, 0, [0; 3], 0, 0.0)[0].1, VehicleServerMsg::Denied { what: 7, reason: deny::LIMIT_SERVER });
        assert_eq!(w.len(), 4);
    }

    #[test]
    fn spawn_broadcasts_and_owner_controls() {
        let mut w = world();
        let m = w.spawn(4, P, 9, 0xABC, [100, 0, 0], 777, 0.0);
        assert_eq!(m.len(), 2);
        assert!(m.iter().all(|(to, _)| *to == To::All));
        let id = match m[0].1 { VehicleServerMsg::Spawned { vehicle, req, .. } => { assert_eq!(req, 9); vehicle } _ => panic!() };
        assert_eq!(w.get(id).unwrap().controller, 4);
        assert_eq!(w.get(id).unwrap().state.rot[0], 777);
        assert!(w.state(4, id, 1, st(150), 0.1));
        assert!(!w.state(5, id, 2, st(150), 0.2), "only the controller");
        assert_eq!(w.stats.not_controller, 1);
    }

    #[test]
    fn driver_takes_control_and_keeps_it_after_exit() {
        let mut w = world();
        let id = spawn_ok(&mut w, 1);
        assert!(w.state(1, id, 10, st(310), 0.1));
        let m = w.enter(2, P, id, DRIVER_SEAT);
        assert_eq!(m, vec![(To::All, VehicleServerMsg::Occupants { vehicle: id, owner: 1, controller: 2, seats: {
            let mut s = [NOBODY; MAX_SEATS]; s[0] = 2; s } })]);
        assert!(!w.state(1, id, 11, st(320), 0.2), "owner lost control to the driver");
        assert!(w.state(2, id, 0, st(320), 0.2), "new driver starts its own sequence");
        w.exit(2, id);
        assert_eq!(w.get(id).unwrap().seats, [NOBODY; MAX_SEATS]);
        assert_eq!(w.get(id).unwrap().controller, 2);
        assert!(w.state(2, id, 1, st(321), 0.3));
    }

    #[test]
    fn seats_and_distance() {
        let mut w = world();
        let id = spawn_ok(&mut w, 1);
        assert_eq!(w.enter(2, P, id, MAX_SEATS as u8)[0].1, VehicleServerMsg::Denied { what: id, reason: deny::BAD_SEAT });
        assert_eq!(w.enter(2, P, 999, 0)[0].1, VehicleServerMsg::Denied { what: 999, reason: deny::NO_SUCH_VEHICLE });
        assert_eq!(w.enter(2, Some([5000, 0, 0]), id, 0)[0].1, VehicleServerMsg::Denied { what: id, reason: deny::TOO_FAR });
        w.enter(2, P, id, 0);
        assert_eq!(w.enter(3, P, id, 0)[0].1, VehicleServerMsg::Denied { what: id, reason: deny::SEAT_TAKEN });
        assert!(w.enter(2, P, id, 0).is_empty(), "already there");
        w.enter(3, P, id, 1);
        // Passenger moving to another seat frees the first one.
        w.enter(3, P, id, 2);
        let seats = w.get(id).unwrap().seats;
        assert_eq!(&seats[..3], &[2, NOBODY, 3]);
        assert_eq!(w.get(id).unwrap().controller, 2, "passengers never control");
        assert_eq!(w.exit(4, id)[0].1, VehicleServerMsg::Denied { what: id, reason: deny::NOT_ALLOWED });
    }

    #[test]
    fn switching_vehicle_frees_old_seat() {
        let mut w = world();
        let a = spawn_ok(&mut w, 1);
        let b = spawn_ok(&mut w, 1);
        w.enter(2, P, a, 0);
        let m = w.enter(2, P, b, 0);
        assert_eq!(m.len(), 2, "occupants for both vehicles");
        assert_eq!(w.get(a).unwrap().seats[0], NOBODY);
        assert_eq!(w.get(b).unwrap().seats[0], 2);
    }

    #[test]
    fn state_validation() {
        let mut w = world();
        let id = spawn_ok(&mut w, 1);
        assert!(w.state(1, id, 5, st(400), 1.0));
        assert!(!w.state(1, id, 5, st(410), 1.1));
        assert!(!w.state(1, id, 4, st(410), 1.1));
        assert_eq!(w.stats.stale_seq, 2);
        assert!(w.state(1, id, 6, st(410), 1.1));
        // 1 km in 0.1 s
        assert!(!w.state(1, id, 7, st(100_410), 1.2));
        assert_eq!(w.stats.too_fast, 1);
        let mut bad = st(0);
        bad.pos[2] = i32::MIN;
        assert!(!w.state(1, id, 8, bad, 5.0));
        assert_eq!(w.stats.implausible, 1);
        // 40 m/s highway speed is fine
        assert!(w.state(1, id, 9, st(410 + 400), 1.3));
        assert!(!w.state(1, 12345, 1, st(0), 2.0));
    }

    #[test]
    fn delete_only_by_owner() {
        let mut w = world();
        let id = spawn_ok(&mut w, 1);
        assert_eq!(w.delete(2, id)[0].1, VehicleServerMsg::Denied { what: id, reason: deny::NOT_ALLOWED });
        assert_eq!(w.delete(1, id)[0].1, VehicleServerMsg::Removed { vehicle: id, reason: removed::DELETED_BY_OWNER });
        assert!(w.is_empty());
        assert_eq!(w.delete(1, id)[0].1, VehicleServerMsg::Denied { what: id, reason: deny::NO_SUCH_VEHICLE });
    }

    #[test]
    fn leaving_player_cleans_up() {
        let mut w = world();
        let mine = spawn_ok(&mut w, 1);
        let other = spawn_ok(&mut w, 2);
        w.enter(1, P, other, 0); // player 1 drives player 2's car
        w.enter(3, P, other, 1);
        let m = w.player_left(1);
        assert!(m.contains(&(To::All, VehicleServerMsg::Removed { vehicle: mine, reason: removed::OWNER_LEFT })));
        let v = w.get(other).unwrap();
        assert_eq!(v.seats[0], NOBODY);
        assert_eq!(v.controller, 3, "passenger takes over");
        assert!(w.get(mine).is_none());
        w.player_left(3);
        assert_eq!(w.get(other).unwrap().controller, 2, "falls back to the owner");
    }

    #[test]
    fn snapshots_cull_and_skip_own() {
        let mut w = world();
        w.cfg.interest_radius_cm = 1000;
        let a = spawn_ok(&mut w, 1);
        let b = spawn_ok(&mut w, 2);
        w.state(2, b, 1, st(900), 1.0);
        let s = w.snapshots_for(1, &[0; 3], 7);
        assert_eq!(s, vec![VehicleServerMsg::Snapshot { tick: 7, entries: vec![(b, st(900))] }], "own vehicle {a} left out");
        let s = w.snapshots_for(3, &[0; 3], 7);
        match &s[0] { VehicleServerMsg::Snapshot { entries, .. } => assert_eq!(entries.iter().map(|e| e.0).collect::<Vec<_>>(), vec![a, b]), _ => panic!() }
        assert!(w.snapshots_for(3, &[50_000, 0, 0], 7).is_empty());
    }

    #[test]
    fn snapshots_split_across_datagrams() {
        let mut w = world();
        w.cfg.max_per_player = 1000;
        w.cfg.max_total = 1000;
        for _ in 0..(MAX_VEH_SNAPSHOT_ENTRIES + 3) {
            spawn_ok(&mut w, 1);
        }
        let s = w.snapshots_for(2, &[0; 3], 1);
        assert_eq!(s.len(), 2);
        for m in &s {
            let mut b = Vec::new();
            sixm_proto::vehicle::encode_vehicle_server(m, &mut b).unwrap();
            assert!(b.len() <= proto::MAX_PACKET);
        }
    }

    #[test]
    fn full_sync_goes_to_one_player() {
        let mut w = world();
        spawn_ok(&mut w, 1);
        spawn_ok(&mut w, 2);
        let m = w.full_sync(9);
        assert_eq!(m.len(), 4);
        assert!(m.iter().all(|(to, _)| *to == To::One(9)));
    }
}
