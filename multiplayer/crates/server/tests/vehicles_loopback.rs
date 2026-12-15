//! Vehicle messages end to end over loopback UDP.

use sixm_proto::vehicle::{self as veh, VehicleClientMsg as C, VehicleServerMsg as S, VehicleState};
use sixm_proto::{self as proto, ClientPacket, PlayerState, ServerPacket};
use sixm_server::{Config, Server};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

struct Bot {
    sock: UdpSocket,
    srv: SocketAddr,
    session: u8,
}

impl Bot {
    fn new(srv: SocketAddr, name: &str) -> Bot {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        let mut b = Vec::new();
        proto::encode_client(&ClientPacket::Connect { nonce: 1, name: name.into() }, &mut b).unwrap();
        sock.send_to(&b, srv).unwrap();
        let end = Instant::now() + Duration::from_secs(2);
        let mut buf = [0u8; 2048];
        while Instant::now() < end {
            if let Ok((n, _)) = sock.recv_from(&mut buf) {
                if let Ok(ServerPacket::Accept { session, .. }) = proto::decode_server(&buf[..n]) {
                    let bot = Bot { sock, srv, session };
                    let mut b = Vec::new();
                    proto::encode_client(&ClientPacket::State { session, seq: 1, state: PlayerState::default() }, &mut b).unwrap();
                    bot.sock.send_to(&b, srv).unwrap();
                    return bot;
                }
            }
        }
        panic!("no accept");
    }
    fn send(&self, m: &C) {
        let mut b = Vec::new();
        veh::encode_vehicle_client(m, &mut b);
        self.sock.send_to(&b, self.srv).unwrap();
    }
    fn wait(&self, pred: impl Fn(&S) -> bool) -> Option<S> {
        let end = Instant::now() + Duration::from_secs(2);
        let mut buf = [0u8; 2048];
        while Instant::now() < end {
            if let Ok((n, _)) = self.sock.recv_from(&mut buf) {
                if let Ok(m) = veh::decode_vehicle_server(&buf[..n]) {
                    if pred(&m) {
                        return Some(m);
                    }
                }
            }
        }
        None
    }
}

#[test]
fn spawn_drive_and_owner_leaves() {
    let mut cfg = Config::default();
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.snapshot_hz = 50;
    let mut server = Server::bind(cfg).unwrap();
    let addr = server.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let h = thread::spawn(move || server.run(&s2, |_| {}).unwrap());

    let a = Bot::new(addr, "a");
    let b = Bot::new(addr, "b");
    thread::sleep(Duration::from_millis(50)); // both states in
    a.send(&C::SpawnRequest { session: a.session, req: 7, model: 0x1234, pos: [200, 0, 0], yaw: 0 });
    let Some(S::Spawned { vehicle, owner, .. }) = b.wait(|m| matches!(m, S::Spawned { .. })) else { panic!("b never saw the spawn") };
    assert_eq!(owner, a.session);

    // b gets in as driver and becomes controller; its state reaches a.
    b.send(&C::Enter { session: b.session, vehicle, seat: 0 });
    assert!(a.wait(|m| matches!(m, S::Occupants { controller, .. } if *controller == b.session)).is_some());
    let st = VehicleState { pos: [250, 10, 0], ..Default::default() };
    b.send(&C::State { session: b.session, vehicle, seq: 1, state: st });
    assert!(a.wait(|m| matches!(m, S::Snapshot { entries, .. } if entries.contains(&(vehicle, st)))).is_some());

    // Owner disconnects: vehicle removed for b.
    let mut d = Vec::new();
    proto::encode_client(&ClientPacket::Disconnect { session: a.session }, &mut d).unwrap();
    a.sock.send_to(&d, addr).unwrap();
    assert!(b.wait(|m| matches!(m, S::Removed { vehicle: v, reason } if *v == vehicle && *reason == veh::removed::OWNER_LEFT)).is_some());

    stop.store(true, Ordering::Relaxed);
    h.join().unwrap();
}
