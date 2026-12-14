//! The client's Session against the real server over loopback UDP.

use sixm_client::net::{make_state, Session};
use sixm_proto::ServerPacket;
use sixm_server::{Config, Server};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn two_clients_exchange_positions_through_the_server() {
    let cfg = Config { bind: "127.0.0.1:0".parse().unwrap(), snapshot_hz: 50, ..Config::default() };
    let mut server = Server::bind(cfg).unwrap();
    let addr = server.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let handle = std::thread::spawn(move || server.run(&s2, |_| {}).unwrap());

    let mut a = Session::connect(addr, "ian", Duration::from_secs(2)).unwrap();
    let mut b = Session::connect(addr, "amigo", Duration::from_secs(2)).unwrap();
    assert_ne!(a.session, b.session);

    let (mut saw_b_pos, mut saw_b_name) = (false, false);
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end && !(saw_b_pos && saw_b_name) {
        a.send_state(make_state([-2754.80, -2917.39, 12.29], None).unwrap());
        b.send_state(make_state([-2750.00, -2910.00, 12.00], None).unwrap());
        std::thread::sleep(Duration::from_millis(20));
        for p in a.poll() {
            match p {
                ServerPacket::Snapshot { entries, .. } => {
                    saw_b_pos |= entries.iter().any(|(id, s)| *id == b.session && s.pos == [-275000, -291000, 1200]);
                }
                ServerPacket::Roster { entries } => {
                    saw_b_name |= entries.iter().any(|(id, n)| *id == b.session && n == "amigo");
                }
                _ => {}
            }
        }
    }
    assert!(saw_b_pos, "client A never received B's position");
    assert!(saw_b_name, "client A never received B's name");

    a.disconnect();
    b.disconnect();
    stop.store(true, Ordering::Relaxed);
    handle.join().unwrap();
}

#[test]
fn connect_times_out_when_nothing_listens() {
    let t = Instant::now();
    let r = Session::connect("127.0.0.1:9".parse().unwrap(), "ian", Duration::from_millis(500));
    assert!(r.is_err());
    assert!(t.elapsed() < Duration::from_secs(3));
}
