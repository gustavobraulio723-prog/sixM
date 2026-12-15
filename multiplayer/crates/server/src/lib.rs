//! 6M dedicated server core.
//!
//! Current scope: session handshake, per-client validation and rate limiting,
//! interest culling and snapshot broadcast. The server relays client-reported
//! state (client-authoritative); it does not simulate the world. Gameplay
//! authority (damage) is not implemented yet. Vehicles: see `vehicle` (ownership, seats,
//! who may send each vehicle's state, limits).

use sixm_proto::{
    self as proto, ClientPacket, PlayerState, ServerPacket, MAX_PACKET, MAX_ROSTER_ENTRIES,
    MAX_SNAPSHOT_ENTRIES,
};
pub mod vehicle;

use std::collections::HashMap;
use std::io;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    /// Session ids are u8, so at most 255.
    pub max_players: u8,
    pub snapshot_hz: u32,
    /// Players farther than this are not sent at all.
    pub interest_radius_cm: u64,
    /// Players inside this radius are sent every snapshot, up to 2x it every 2nd, beyond every 4th.
    pub near_radius_cm: u64,
    /// Nearest N players always sent every snapshot (see `Interest`).
    pub always_nearest: usize,
    /// Adaptive rate: target average entries per snapshot per viewer (see `Interest`).
    pub entry_budget: f32,
    /// Send snapshots with positions relative to the viewer (19 B/entry instead of 25).
    pub compress_positions: bool,
    /// Sustained client state packets per second allowed.
    pub rate_limit_pps: f32,
    pub rate_burst: f32,
    /// Movement faster than this (m/s) is counted as suspect. Not enforced yet.
    pub max_speed_mps: f32,
    pub client_timeout: Duration,
    /// Test mode: every viewer also receives a fake player that copies the viewer's own
    /// state, shifted by this offset (cm). Its id is `MIRROR_ID_BASE + viewer id`.
    pub mirror_offset_cm: Option<[i32; 3]>,
    /// Shown by the launcher's server browser (served by the TCP info responder).
    pub name: String,
    pub description: String,
    pub vehicles: vehicle::VehicleConfig,
}

pub const MIRROR_ID_BASE: u8 = 128;

impl Default for Config {
    fn default() -> Self {
        Config {
            bind: "0.0.0.0:30120".parse().unwrap(),
            max_players: 64,
            snapshot_hz: 20,
            interest_radius_cm: 300 * 100,
            near_radius_cm: 100 * 100,
            always_nearest: 8,
            entry_budget: 24.0,
            compress_positions: true,
            rate_limit_pps: 60.0,
            rate_burst: 90.0,
            max_speed_mps: 150.0,
            client_timeout: Duration::from_secs(10),
            mirror_offset_cm: None,
            name: "6M server".into(),
            description: String::new(),
            vehicles: vehicle::VehicleConfig::default(),
        }
    }
}

#[derive(Default, Clone, Debug)]
pub struct Stats {
    pub rx_packets: u64,
    pub rx_bytes: u64,
    pub tx_packets: u64,
    pub tx_bytes: u64,
    pub bad_packets: u64,
    pub spoofed: u64,
    pub rate_limited: u64,
    pub stale_seq: u64,
    pub implausible: u64,
    pub suspect_moves: u64,
    pub joins: u64,
    pub leaves: u64,
    /// Snapshot entries sent (all viewers).
    pub entries_sent: u64,
    /// Viewer-snapshots where the crowd budget lowered the rate.
    pub crowd_throttled: u64,
}

struct Client {
    addr: SocketAddr,
    name: String,
    state: PlayerState,
    has_state: bool,
    last_seq: u16,
    last_rx: Instant,
    last_state_at: Instant,
    tokens: f32,
    last_refill: Instant,
}

pub struct Server {
    cfg: Config,
    socket: UdpSocket,
    players: Arc<AtomicUsize>,
    slots: Vec<Option<Client>>,
    by_addr: HashMap<SocketAddr, u8>,
    snapshot_index: u32,
    roster_dirty: bool,
    pub stats: Stats,
    buf: Vec<u8>,
    out: Vec<u8>,
    entries: Vec<(u64, u8, PlayerState)>,
    chunk: Vec<(u8, PlayerState)>,
    pub vehicles: vehicle::VehicleWorld,
    t0: Instant,
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `info.json` body the launcher reads.
pub fn info_json(name: &str, description: &str, players: usize, max_players: u8) -> String {
    format!(
        "{{\"name\":{},\"description\":{},\"players\":{},\"maxPlayers\":{},\"tags\":[\"6M\"],\"version\":{}}}",
        json_string(name),
        json_string(description),
        players,
        max_players,
        json_string(env!("CARGO_PKG_VERSION"))
    )
}

/// Interest-management knobs used by `select_entries`.
#[derive(Clone, Copy, Debug)]
pub struct Interest {
    /// Players farther than this are not sent at all.
    pub radius_cm: u64,
    /// Distance tiers: <= near every snapshot, <= 2*near every 2nd, beyond every 4th.
    pub near_cm: u64,
    /// The N nearest players are always sent every snapshot, whatever the budget.
    pub always_nearest: usize,
    /// Average entries per snapshot a viewer should get. When the tiers would exceed it
    /// (a crowd), every player beyond the `always_nearest` is sent 2x/4x/8x less often.
    pub entry_budget: f32,
}

/// No player inside the interest radius is ever sent less often than once per this many
/// snapshots (0.4 s at 20 Hz), so the client's interpolation buffer never starves.
pub const MAX_INTERVAL: u32 = 8;

/// Base send interval (in snapshots) for a player at squared distance `d2`.
pub fn tier_interval(d2: u64, near_cm: u64) -> u32 {
    let n2 = near_cm * near_cm;
    if d2 <= n2 {
        1
    } else if d2 <= 4 * n2 {
        2
    } else {
        4
    }
}

/// Picks the entries `viewer` should receive in this snapshot, nearest first, and
/// returns the crowd multiplier that was applied (1, 2, 4 or 8).
/// Pure so it can be tested without sockets. `candidates` are (id, state) of
/// every other player that has reported a state. All intervals are powers of two and
/// phased by id, so a player with interval k is sent exactly once every k snapshots.
pub fn select_entries(
    viewer_pos: &[i32; 3],
    candidates: impl Iterator<Item = (u8, PlayerState)>,
    snapshot_index: u32,
    interest: &Interest,
    out: &mut Vec<(u64, u8, PlayerState)>,
) -> u32 {
    out.clear();
    let r2 = interest.radius_cm * interest.radius_cm;
    for (id, st) in candidates {
        let d2 = proto::distance_sq_cm(viewer_pos, &st.pos);
        if d2 <= r2 {
            out.push((d2, id, st));
        }
    }
    out.sort_unstable_by_key(|e| (e.0, e.1));
    let interval = |i: usize, d2: u64, m: u32| -> u32 {
        if i < interest.always_nearest { 1 } else { (tier_interval(d2, interest.near_cm) * m).min(MAX_INTERVAL) }
    };
    let mut mult = 1u32;
    while mult < 8 {
        let load: f32 = out.iter().enumerate().map(|(i, e)| 1.0 / interval(i, e.0, mult) as f32).sum();
        if load <= interest.entry_budget {
            break;
        }
        mult *= 2;
    }
    let mut keep = 0;
    for i in 0..out.len() {
        let e = out[i];
        if snapshot_index.wrapping_add(e.1 as u32) % interval(i, e.0, mult) == 0 {
            out[keep] = e;
            keep += 1;
        }
    }
    out.truncate(keep);
    mult
}

impl Server {
    pub fn bind(cfg: Config) -> io::Result<Server> {
        let socket = UdpSocket::bind(cfg.bind)?;
        let mut slots = Vec::with_capacity(cfg.max_players as usize);
        slots.resize_with(cfg.max_players as usize, || None);
        Ok(Server {
            vehicles: vehicle::VehicleWorld::new(cfg.vehicles.clone()),
            t0: Instant::now(),
            cfg,
            socket,
            players: Arc::new(AtomicUsize::new(0)),
            slots,
            by_addr: HashMap::new(),
            snapshot_index: 0,
            roster_dirty: false,
            stats: Stats::default(),
            buf: vec![0u8; 2048],
            out: Vec::with_capacity(MAX_PACKET),
            entries: Vec::new(),
            chunk: Vec::new(),
        })
    }

    /// Starts the TCP side on the same address and port as the UDP socket: the launcher's
    /// server browser measures ping with a TCP connect and reads live info from
    /// `http://host:port/info.json` (name, description, players, maxPlayers, tags, version).
    /// Runs on its own thread until `stop` is set.
    pub fn spawn_info_responder(&self, stop: Arc<AtomicBool>) -> io::Result<std::thread::JoinHandle<()>> {
        let listener = TcpListener::bind(self.socket.local_addr()?)?;
        listener.set_nonblocking(true)?;
        let players = self.players.clone();
        let (name, description, max) = (self.cfg.name.clone(), self.cfg.description.clone(), self.cfg.max_players);
        Ok(std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok((mut conn, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let _ = conn.set_nonblocking(false);
                let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                let _ = conn.set_write_timeout(Some(Duration::from_millis(500)));
                let mut buf = [0u8; 1024];
                // A bare connect (ping) sends nothing; only answer something that looks like HTTP GET.
                let n = conn.read(&mut buf).unwrap_or(0);
                if buf[..n].starts_with(b"GET ") {
                    let body = info_json(&name, &description, players.load(Ordering::Relaxed), max);
                    let _ = write!(
                        conn,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                }
            }
        }))
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub fn snapshot_hz(&self) -> u32 {
        self.cfg.snapshot_hz.max(1)
    }

    pub fn player_count(&self) -> usize {
        self.by_addr.len()
    }

    /// Runs until `stop` is set. `on_second` is called about once per second.
    pub fn run(&mut self, stop: &AtomicBool, mut on_second: impl FnMut(&Server)) -> io::Result<()> {
        let snap_every = Duration::from_secs_f64(1.0 / self.cfg.snapshot_hz.max(1) as f64);
        let roster_every = Duration::from_secs(1);
        let second = Duration::from_secs(1);
        let start = Instant::now();
        let mut next_snap = start + snap_every;
        let mut next_roster = start + roster_every;
        let mut next_second = start + second;

        while !stop.load(Ordering::Relaxed) {
            let now = Instant::now();
            if now >= next_snap {
                self.broadcast_snapshots();
                next_snap += snap_every;
                if next_snap <= now {
                    next_snap = now + snap_every; // fell behind: skip, do not burst
                }
            }
            if now >= next_roster || self.roster_dirty {
                self.send_rosters();
                self.expire_clients(now);
                if now >= next_roster {
                    next_roster += roster_every;
                }
            }
            if now >= next_second {
                on_second(self);
                next_second += second;
            }
            let deadline = next_snap.min(next_roster).min(next_second);
            let wait = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            self.socket.set_read_timeout(Some(wait))?;
            match self.socket.recv_from(&mut self.buf) {
                Ok((n, addr)) => {
                    let mut buf = std::mem::take(&mut self.buf);
                    self.handle(&buf[..n], addr, Instant::now());
                    std::mem::swap(&mut self.buf, &mut buf);
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn send(&mut self, addr: SocketAddr) {
        // UDP send errors (unreachable host, full buffer) are not fatal for the server.
        if self.socket.send_to(&self.out, addr).is_ok() {
            self.stats.tx_packets += 1;
            self.stats.tx_bytes += self.out.len() as u64;
        }
    }

    fn send_packet(&mut self, addr: SocketAddr, p: &ServerPacket) {
        self.out.clear();
        if proto::encode_server(p, &mut self.out).is_ok() {
            self.send(addr);
        }
    }

    fn handle(&mut self, data: &[u8], addr: SocketAddr, now: Instant) {
        self.stats.rx_packets += 1;
        self.stats.rx_bytes += data.len() as u64;
        let pkt = match proto::decode_client(data) {
            Ok(p) => p,
            Err(proto::DecodeError::UnknownKind(_)) => {
                match proto::vehicle::decode_vehicle_client(data) {
                    Ok(m) => self.on_vehicle(addr, m, now),
                    Err(_) => self.stats.bad_packets += 1,
                }
                return;
            }
            Err(_) => {
                self.stats.bad_packets += 1;
                return;
            }
        };
        match pkt {
            ClientPacket::Connect { nonce, name } => self.on_connect(addr, nonce, name, now),
            ClientPacket::State { session, seq, state } => self.on_state(addr, session, seq, state, now),
            ClientPacket::Disconnect { session } => {
                if self.owns(addr, session) {
                    self.remove(session);
                } else {
                    self.stats.spoofed += 1;
                }
            }
        }
    }

    fn owns(&self, addr: SocketAddr, session: u8) -> bool {
        matches!(self.slots.get(session as usize), Some(Some(c)) if c.addr == addr)
    }

    fn on_connect(&mut self, addr: SocketAddr, nonce: u32, name: String, now: Instant) {
        let accept = |s: &Server, id: u8| ServerPacket::Accept {
            nonce,
            session: id,
            snapshot_hz: s.cfg.snapshot_hz.min(255) as u8,
            max_players: s.cfg.max_players,
        };
        if let Some(&id) = self.by_addr.get(&addr) {
            // Retransmitted Connect: the Accept was probably lost. Answer again.
            let p = accept(self, id);
            self.send_packet(addr, &p);
            return;
        }
        let Some(free) = self.slots.iter().position(|s| s.is_none()) else {
            self.send_packet(addr, &ServerPacket::Reject { nonce, reason: proto::REJECT_FULL });
            return;
        };
        self.slots[free] = Some(Client {
            addr,
            name,
            state: PlayerState::default(),
            has_state: false,
            last_seq: 0,
            last_rx: now,
            last_state_at: now,
            tokens: self.cfg.rate_burst,
            last_refill: now,
        });
        self.by_addr.insert(addr, free as u8);
        self.players.store(self.by_addr.len(), Ordering::Relaxed);
        self.stats.joins += 1;
        self.roster_dirty = true;
        let p = accept(self, free as u8);
        self.send_packet(addr, &p);
        let sync = self.vehicles.full_sync(free as u8);
        self.deliver(sync);
    }

    /// Sends vehicle messages: `To::All` goes to every connected player.
    fn deliver(&mut self, msgs: Vec<(vehicle::To, proto::vehicle::VehicleServerMsg)>) {
        for (to, m) in msgs {
            let addrs: Vec<SocketAddr> = match to {
                vehicle::To::All => self.slots.iter().flatten().map(|c| c.addr).collect(),
                vehicle::To::One(id) => self.slots.get(id as usize).and_then(|s| s.as_ref()).map(|c| c.addr).into_iter().collect(),
            };
            self.out.clear();
            if proto::vehicle::encode_vehicle_server(&m, &mut self.out).is_ok() {
                for a in addrs {
                    self.send(a);
                }
            }
        }
    }

    fn on_vehicle(&mut self, addr: SocketAddr, m: proto::vehicle::VehicleClientMsg, now: Instant) {
        use proto::vehicle::VehicleClientMsg as V;
        let session = match m {
            V::SpawnRequest { session, .. } | V::State { session, .. } | V::Enter { session, .. } | V::Exit { session, .. } | V::DeleteRequest { session, .. } => session,
        };
        if !self.owns(addr, session) {
            self.stats.spoofed += 1;
            return;
        }
        // Vehicle messages share the player's token bucket.
        let (rate, burst) = (self.cfg.rate_limit_pps, self.cfg.rate_burst);
        let c = self.slots[session as usize].as_mut().expect("owns() checked the slot");
        c.last_rx = now;
        let dt = now.saturating_duration_since(c.last_refill).as_secs_f32();
        c.tokens = (c.tokens + dt * rate).min(burst);
        c.last_refill = now;
        if c.tokens < 1.0 {
            self.stats.rate_limited += 1;
            return;
        }
        c.tokens -= 1.0;
        let pos = if c.has_state { Some(c.state.pos) } else { None };
        let now_s = now.saturating_duration_since(self.t0).as_secs_f64();
        let msgs = match m {
            V::SpawnRequest { req, model, pos: at, yaw, .. } => self.vehicles.spawn(session, pos, req, model, at, yaw, now_s),
            V::State { vehicle, seq, state, .. } => {
                self.vehicles.state(session, vehicle, seq, state, now_s);
                Vec::new()
            }
            V::Enter { vehicle, seat, .. } => self.vehicles.enter(session, pos, vehicle, seat),
            V::Exit { vehicle, .. } => self.vehicles.exit(session, vehicle),
            V::DeleteRequest { vehicle, .. } => self.vehicles.delete(session, vehicle),
        };
        self.deliver(msgs);
    }

    fn on_state(&mut self, addr: SocketAddr, session: u8, seq: u16, state: PlayerState, now: Instant) {
        if !self.owns(addr, session) {
            self.stats.spoofed += 1;
            return;
        }
        let (rate, burst, max_speed) = (self.cfg.rate_limit_pps, self.cfg.rate_burst, self.cfg.max_speed_mps);
        let c = self.slots[session as usize].as_mut().expect("owns() checked the slot");
        c.last_rx = now;
        let dt = now.saturating_duration_since(c.last_refill).as_secs_f32();
        c.tokens = (c.tokens + dt * rate).min(burst);
        c.last_refill = now;
        if c.tokens < 1.0 {
            self.stats.rate_limited += 1;
            return;
        }
        c.tokens -= 1.0;
        if c.has_state && !proto::seq_newer(seq, c.last_seq) {
            self.stats.stale_seq += 1;
            return;
        }
        if !proto::state_is_plausible(&state) {
            self.stats.implausible += 1;
            return;
        }
        if c.has_state {
            let dt = now.saturating_duration_since(c.last_state_at).as_secs_f32().max(0.001);
            let dist_m = (proto::distance_sq_cm(&c.state.pos, &state.pos) as f64).sqrt() as f32 / 100.0;
            if dist_m / dt > max_speed {
                self.stats.suspect_moves += 1;
            }
        }
        c.state = state;
        c.has_state = true;
        c.last_seq = seq;
        c.last_state_at = now;
    }

    fn remove(&mut self, id: u8) {
        if let Some(c) = self.slots[id as usize].take() {
            self.by_addr.remove(&c.addr);
            self.players.store(self.by_addr.len(), Ordering::Relaxed);
            self.stats.leaves += 1;
            self.roster_dirty = true;
            let msgs = self.vehicles.player_left(id);
            self.deliver(msgs);
        }
    }

    fn expire_clients(&mut self, now: Instant) {
        let timeout = self.cfg.client_timeout;
        let dead: Vec<u8> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match s {
                Some(c) if now.saturating_duration_since(c.last_rx) > timeout => Some(i as u8),
                _ => None,
            })
            .collect();
        for id in dead {
            self.remove(id);
        }
    }

    fn broadcast_snapshots(&mut self) {
        self.snapshot_index = self.snapshot_index.wrapping_add(1);
        let tick = self.snapshot_index;
        let positions: Vec<(u8, PlayerState)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match s {
                Some(c) if c.has_state => Some((i as u8, c.state)),
                _ => None,
            })
            .collect();
        let interest = Interest {
            radius_cm: self.cfg.interest_radius_cm,
            near_cm: self.cfg.near_radius_cm,
            always_nearest: self.cfg.always_nearest,
            entry_budget: self.cfg.entry_budget,
        };
        let mut entries = std::mem::take(&mut self.entries);
        let mut chunk = std::mem::take(&mut self.chunk);
        for viewer in 0..self.slots.len() {
            let (addr, ack, viewer_state) = match &self.slots[viewer] {
                Some(c) if c.has_state => (c.addr, c.last_seq, c.state),
                _ => continue,
            };
            let mult = select_entries(
                &viewer_state.pos,
                positions.iter().copied().filter(|(id, _)| *id as usize != viewer),
                tick,
                &interest,
                &mut entries,
            );
            self.stats.entries_sent += entries.len() as u64;
            if mult > 1 {
                self.stats.crowd_throttled += 1;
            }
            if let (Some(off), true) = (self.cfg.mirror_offset_cm, viewer < MIRROR_ID_BASE as usize) {
                let mut ghost = viewer_state;
                for i in 0..3 {
                    ghost.pos[i] = ghost.pos[i].saturating_add(off[i]);
                }
                entries.insert(0, (0, MIRROR_ID_BASE + viewer as u8, ghost));
            }

            // Always send at least one packet so the client gets its ack and a tick heartbeat.
            // Compressed snapshots carry offsets from the viewer; fall back to the full
            // format if any entry is beyond +-327 m on an axis (e.g. radius set larger).
            let origin = viewer_state.pos;
            let compress = self.cfg.compress_positions
                && entries.iter().all(|e| proto::fits_compressed(&origin, &[(e.1, e.2)]));
            let per_packet = if compress { proto::MAX_SNAPSHOT_ENTRIES_Q } else { MAX_SNAPSHOT_ENTRIES };
            let mut parts = entries.chunks(per_packet);
            let mut first = true;
            loop {
                chunk.clear();
                match parts.next() {
                    Some(p) => chunk.extend(p.iter().map(|e| (e.1, e.2))),
                    None if first => {}
                    None => break,
                }
                first = false;
                self.out.clear();
                let ok = if compress {
                    proto::encode_snapshot_q(tick, ack, &origin, &chunk, &mut self.out).is_ok()
                } else {
                    proto::encode_snapshot(tick, ack, &chunk, &mut self.out).is_ok()
                };
                if ok {
                    self.send(addr);
                }
            }
            for m in self.vehicles.snapshots_for(viewer as u8, &viewer_state.pos, tick) {
                self.out.clear();
                if proto::vehicle::encode_vehicle_server(&m, &mut self.out).is_ok() {
                    self.send(addr);
                }
            }
        }
        self.entries = entries;
        self.chunk = chunk;
    }

    fn send_rosters(&mut self) {
        self.roster_dirty = false;
        let all: Vec<(u8, String)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|c| (i as u8, c.name.clone())))
            .collect();
        let addrs: Vec<SocketAddr> = self.slots.iter().flatten().map(|c| c.addr).collect();
        for addr in addrs {
            for part in all.chunks(MAX_ROSTER_ENTRIES) {
                let p = ServerPacket::Roster { entries: part.to_vec() };
                self.send_packet(addr, &p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // always_nearest 0 so the distance tiers alone decide in the older tests
    const I: Interest = Interest { radius_cm: 300 * 100, near_cm: 100 * 100, always_nearest: 0, entry_budget: 1000.0 };

    #[test]
    fn crowd_budget_thins_all_but_the_nearest() {
        // 63 players all within 20 m: tiers alone would send 63 per snapshot.
        let cands: Vec<(u8, PlayerState)> = (1..=63u8).map(|i| (i, st(i as i32 / 4))).collect();
        let it = Interest { always_nearest: 8, entry_budget: 16.0, ..I };
        let mut out = Vec::new();
        let mut sent = vec![0u32; 64];
        let mut total = 0;
        for idx in 0..80u32 {
            let m = select_entries(&[0; 3], cands.iter().copied(), idx, &it, &mut out);
            assert_eq!(m, 8); // 8 + 55/4 = 21.75 > 16, 8 + 55/8 = 14.9 <= 16
            total += out.len();
            for e in &out {
                sent[e.1 as usize] += 1;
            }
        }
        // the 8 nearest (ids 1..=8 are at 0-2 m) every snapshot, everyone else exactly every 8th
        for id in 1..=8 {
            assert_eq!(sent[id], 80, "id {id}");
        }
        for id in 9..=63 {
            assert_eq!(sent[id], 10, "id {id}");
        }
        assert!((total as f32 / 80.0) <= 16.0);
    }

    #[test]
    fn crowd_never_starves_far_players() {
        // 20 near + 43 at 250 m: far tier (4) times crowd multiplier must stay capped at 8.
        let cands: Vec<(u8, PlayerState)> =
            (1..=63u8).map(|i| (i, if i <= 20 { st(i as i32) } else { st(250) })).collect();
        let it = Interest { always_nearest: 8, entry_budget: 16.0, ..I };
        let mut out = Vec::new();
        let mut sent = vec![0u32; 64];
        for idx in 0..80u32 {
            assert!(select_entries(&[0; 3], cands.iter().copied(), idx, &it, &mut out) > 1);
            for e in &out {
                sent[e.1 as usize] += 1;
            }
        }
        for id in 21..=63 {
            assert_eq!(sent[id], 80 / MAX_INTERVAL, "id {id}");
        }
    }

    #[test]
    fn no_throttle_when_under_budget() {
        let cands: Vec<(u8, PlayerState)> = (1..=10u8).map(|i| (i, st(i as i32))).collect();
        let it = Interest { always_nearest: 8, entry_budget: 16.0, ..I };
        let mut out = Vec::new();
        assert_eq!(select_entries(&[0; 3], cands.into_iter(), 3, &it, &mut out), 1);
        assert_eq!(out.len(), 10);
    }

    #[test]
    fn tiers() {
        assert_eq!(tier_interval(100 * 100 * 100 * 100, 100 * 100), 1);
        assert_eq!(tier_interval(150 * 100 * 150 * 100, 100 * 100), 2);
        assert_eq!(tier_interval(250 * 100 * 250 * 100, 100 * 100), 4);
    }

    fn st(x_m: i32) -> PlayerState {
        PlayerState { pos: [x_m * 100, 0, 0], ..Default::default() }
    }

    #[test]
    fn culling_by_radius_and_sorted_by_distance() {
        let mut out = Vec::new();
        let cands = vec![(1u8, st(50)), (2, st(10)), (3, st(250)), (4, st(301)), (5, st(-20))];
        // snapshot_index chosen so far players (beyond near) pass the parity filter
        select_entries(&[0, 0, 0], cands.into_iter(), 0, &I, &mut out);
        let ids: Vec<u8> = out.iter().map(|e| e.1).collect();
        // 4 is outside 300 m. 3 (250 m, interval 4, (0+3)%4!=0) is skipped this round.
        assert_eq!(ids, vec![2, 5, 1]);
        select_entries(&[0, 0, 0], vec![(3u8, st(250))].into_iter(), 1, &I, &mut out);
        assert_eq!(out.len(), 1); // (1+3)%4==0, it is sent on the next snapshot
    }

    #[test]
    fn far_players_alternate_but_near_never_skipped() {
        let mut out = Vec::new();
        let mut far_hits = 0;
        for idx in 0..10u32 {
            select_entries(&[0; 3], vec![(7u8, st(200)), (8u8, st(5))].into_iter(), idx, &I, &mut out);
            assert!(out.iter().any(|e| e.1 == 8), "near player must be in every snapshot");
            if out.iter().any(|e| e.1 == 7) {
                far_hits += 1;
            }
        }
        assert_eq!(far_hits, 5);
    }

    #[test]
    fn info_json_escapes_text() {
        assert_eq!(
            info_json("A \"b\" \\ c", "linha\n2", 3, 64),
            format!(
                "{{\"name\":\"A \\\"b\\\" \\\\ c\",\"description\":\"linha\\u000a2\",\"players\":3,\"maxPlayers\":64,\"tags\":[\"6M\"],\"version\":\"{}\"}}",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn exactly_on_radius_is_included() {
        let mut out = Vec::new();
        select_entries(&[0; 3], vec![(2u8, st(100))].into_iter(), 0, &Interest { radius_cm: 100 * 100, ..I }, &mut out);
        assert_eq!(out.len(), 1);
    }
}
