//! End-to-end tests over real loopback UDP sockets.

use sixm_proto::{self as proto, ClientPacket, PlayerState, ServerPacket};
use sixm_server::{Config, Server};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

struct Running {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn start(mut cfg: Config) -> Running {
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.snapshot_hz = 50;
    let mut server = Server::bind(cfg).unwrap();
    let addr = server.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let handle = thread::spawn(move || {
        server.run(&s2, |_| {}).unwrap();
    });
    Running { addr, stop, handle: Some(handle) }
}

struct Client {
    sock: UdpSocket,
    server: SocketAddr,
    session: u8,
    seq: u16,
}

impl Client {
    fn new(server: SocketAddr) -> Client {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        Client { sock, server, session: 0, seq: 0 }
    }
    fn send(&self, p: &ClientPacket) {
        let mut b = Vec::new();
        proto::encode_client(p, &mut b).unwrap();
        self.sock.send_to(&b, self.server).unwrap();
    }
    fn recv(&self) -> Option<ServerPacket> {
        let mut buf = [0u8; 2048];
        let (n, from) = self.sock.recv_from(&mut buf).ok()?;
        assert_eq!(from, self.server);
        Some(proto::decode_server(&buf[..n]).expect("server sent an undecodable packet"))
    }
    fn connect(&mut self, name: &str) -> ServerPacket {
        self.send(&ClientPacket::Connect { nonce: 42, name: name.into() });
        loop {
            match self.recv().expect("no reply to Connect") {
                p @ ServerPacket::Accept { .. } => {
                    if let ServerPacket::Accept { session, .. } = &p {
                        self.session = *session;
                    }
                    return p;
                }
                p @ ServerPacket::Reject { .. } => return p,
                _ => {}
            }
        }
    }
    fn send_state(&mut self, x_m: i32) {
        self.seq = self.seq.wrapping_add(1);
        self.send(&ClientPacket::State {
            session: self.session,
            seq: self.seq,
            state: PlayerState { pos: [x_m * 100, 0, 0], ..Default::default() },
        });
    }
    /// Waits until a snapshot satisfying `pred` arrives or the timeout passes.
    fn wait_snapshot(&self, timeout: Duration, pred: impl Fn(&[(u8, PlayerState)], u16) -> bool) -> bool {
        let end = Instant::now() + timeout;
        while Instant::now() < end {
            if let Some(ServerPacket::Snapshot { entries, ack_seq, .. }) = self.recv() {
                if pred(&entries, ack_seq) {
                    return true;
                }
            }
        }
        false
    }
}

#[test]
fn two_players_see_each_other_and_ack_is_returned() {
    let srv = start(Config::default());
    let mut a = Client::new(srv.addr);
    let mut b = Client::new(srv.addr);
    assert!(matches!(a.connect("alice"), ServerPacket::Accept { .. }));
    assert!(matches!(b.connect("bob"), ServerPacket::Accept { .. }));
    assert_ne!(a.session, b.session);
    for _ in 0..10 {
        a.send_state(10);
        b.send_state(20);
        thread::sleep(Duration::from_millis(10));
    }
    let bs = b.session;
    assert!(a.wait_snapshot(Duration::from_secs(2), |e, ack| {
        ack == a.seq && e.iter().any(|(id, s)| *id == bs && s.pos[0] == 2000)
    }));
}

#[test]
fn spoofed_session_is_ignored() {
    let srv = start(Config::default());
    let mut a = Client::new(srv.addr);
    let mut victim = Client::new(srv.addr);
    a.connect("alice");
    victim.connect("victim");
    victim.send_state(5);
    // attacker sends state claiming the victim's session id from a different socket
    let mut fake = Client::new(srv.addr);
    fake.session = victim.session;
    for _ in 0..5 {
        fake.send_state(999);
    }
    a.send_state(0);
    let vs = victim.session;
    // alice must see the victim at 5 m, never at 999 m
    let mut saw_victim = false;
    let end = Instant::now() + Duration::from_millis(600);
    while Instant::now() < end {
        a.send_state(0);
        if let Some(ServerPacket::Snapshot { entries, .. }) = a.recv() {
            for (id, s) in entries {
                if id == vs {
                    assert_eq!(s.pos[0], 500, "spoofed state leaked into the victim's position");
                    saw_victim = true;
                }
            }
        }
    }
    assert!(saw_victim);
}

#[test]
fn server_rejects_when_full() {
    let cfg = Config { max_players: 2, ..Config::default() };
    let srv = start(cfg);
    let mut c: Vec<Client> = (0..3).map(|_| Client::new(srv.addr)).collect();
    assert!(matches!(c[0].connect("a"), ServerPacket::Accept { .. }));
    assert!(matches!(c[1].connect("b"), ServerPacket::Accept { .. }));
    assert!(matches!(c[2].connect("c"), ServerPacket::Reject { reason: proto::REJECT_FULL, .. }));
}

#[test]
fn retransmitted_connect_gets_the_same_session() {
    let srv = start(Config::default());
    let mut a = Client::new(srv.addr);
    let first = a.connect("alice");
    let second = a.connect("alice");
    assert_eq!(first, second);
}

#[test]
fn far_players_are_culled() {
    let srv = start(Config::default());
    let mut a = Client::new(srv.addr);
    let mut near = Client::new(srv.addr);
    let mut far = Client::new(srv.addr);
    a.connect("a");
    near.connect("near");
    far.connect("far");
    for _ in 0..10 {
        a.send_state(0);
        near.send_state(30);
        far.send_state(900);
        thread::sleep(Duration::from_millis(10));
    }
    let (ns, fs) = (near.session, far.session);
    let mut saw_near = false;
    let end = Instant::now() + Duration::from_millis(500);
    while Instant::now() < end {
        if let Some(ServerPacket::Snapshot { entries, .. }) = a.recv() {
            for (id, _) in entries {
                assert_ne!(id, fs, "player 900 m away must be culled with a 300 m radius");
                saw_near |= id == ns;
            }
        }
    }
    assert!(saw_near);
}

#[test]
fn rate_limit_drops_floods() {
    let cfg = Config { rate_limit_pps: 10.0, rate_burst: 10.0, ..Config::default() };
    let srv = start(cfg);
    let mut a = Client::new(srv.addr);
    a.connect("flood");
    // 200 packets back to back. Only ~burst can be accepted; ack must stay far below 200.
    for _ in 0..200 {
        a.send_state(1);
    }
    thread::sleep(Duration::from_millis(100));
    let mut max_ack = 0u16;
    let end = Instant::now() + Duration::from_millis(300);
    while Instant::now() < end {
        if let Some(ServerPacket::Snapshot { ack_seq, .. }) = a.recv() {
            max_ack = max_ack.max(ack_seq);
        }
    }
    assert!(max_ack > 0, "some packets must get through");
    assert!(max_ack < 100, "flood was not limited, ack reached {max_ack}");
}

#[test]
fn garbage_does_not_crash_the_server() {
    let srv = start(Config::default());
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    for n in 0..200usize {
        let junk: Vec<u8> = (0..n).map(|i| (i * 31 + n) as u8).collect();
        s.send_to(&junk, srv.addr).unwrap();
    }
    let mut a = Client::new(srv.addr);
    assert!(matches!(a.connect("still-alive"), ServerPacket::Accept { .. }));
}

#[test]
fn mirror_mode_sends_a_shifted_copy_of_the_viewer() {
    let cfg = Config { mirror_offset_cm: Some([300, 0, 0]), ..Config::default() };
    let srv = start(cfg);
    let mut a = Client::new(srv.addr);
    a.connect("solo");
    for _ in 0..10 {
        a.send_state(10);
        thread::sleep(Duration::from_millis(10));
    }
    let ghost = sixm_server::MIRROR_ID_BASE + a.session;
    assert!(a.wait_snapshot(Duration::from_secs(2), |e, _| e.iter().any(|(id, s)| *id == ghost && s.pos == [1300, 0, 0])));
}

#[test]
fn launcher_can_ping_and_read_info_over_tcp() {
    use std::io::{Read, Write};
    let mut cfg = Config { name: "Servidor \"teste\"".into(), max_players: 32, ..Config::default() };
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    let server = Server::bind(cfg).unwrap();
    let addr = server.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let responder = server.spawn_info_responder(stop.clone()).unwrap();
    let mut server = server;
    let s2 = stop.clone();
    let run = thread::spawn(move || server.run(&s2, |_| {}).unwrap());

    // a bare TCP connect is the launcher's ping
    drop(std::net::TcpStream::connect(addr).unwrap());

    let mut c = Client::new(addr);
    c.connect("ian");
    let mut tcp = std::net::TcpStream::connect(addr).unwrap();
    tcp.write_all(b"GET /info.json HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut text = String::new();
    tcp.read_to_string(&mut text).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
    let body = text.split("\r\n\r\n").nth(1).unwrap();
    assert!(body.contains("\"players\":1"), "{body}");
    assert!(body.contains("\"maxPlayers\":32"), "{body}");
    assert!(body.contains("\"name\":\"Servidor \\\"teste\\\"\""), "{body}");

    stop.store(true, Ordering::Relaxed);
    run.join().unwrap();
    responder.join().unwrap();
}
