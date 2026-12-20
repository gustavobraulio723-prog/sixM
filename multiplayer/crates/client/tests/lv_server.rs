//! The client's `lv` protocol against the real `online/` server of this repository.
//! Needs the server built first (`./build-linux.sh` at the repository root, or set
//! LEONIDA_SERVER to the executable). Without it the test reports that and passes.

use sixm_client::link::{self, Protocol};
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn server_binary() -> Option<PathBuf> {
    let path = std::env::var_os("LEONIDA_SERVER")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../build-linux/leonida-server")));
    path.is_file().then_some(path)
}

#[test]
fn two_game_clients_see_each_other_through_the_online_server() {
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    // a free port: bind UDP on 0, read it, release it
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-lv-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server = Server(
        Command::new(bin)
            .current_dir(&dir)
            .args(["--port", &port.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

    let mut a = link::connect(Protocol::Lv, addr, "ian", &Default::default(), Duration::from_secs(5)).expect("client A connects");
    let mut b = link::connect(Protocol::Lv, addr, "amigo", &Default::default(), Duration::from_secs(5)).expect("client B connects");
    assert!(a.label().contains("protocol lv"), "{}", a.label());

    // B walks along +x at 2 m/s near A; A must receive B's name, position and velocity.
    let start = Instant::now();
    let mut seen: Option<([f32; 3], [f32; 3], String)> = None;
    while start.elapsed() < Duration::from_secs(5) {
        let t = start.elapsed().as_secs_f64();
        a.send_position([-1857.5, -2389.0, 4.9], [0.0; 3], Some(90.0));
        b.send_position([-1850.0 + 2.0 * t, -2380.0, 5.0], [2.0, 0.0, 0.0], Some(0.0));
        std::thread::sleep(Duration::from_millis(50));
        let _ = b.poll();
        if let Some(remotes) = a.poll().remotes {
            if let Some(r) = remotes.iter().find(|r| r.name == "amigo") {
                seen = Some((r.pos, r.vel, r.name.clone()));
                if t > 1.0 {
                    break;
                }
            }
        }
    }
    let (pos, vel, name) = seen.expect("client A never saw client B");
    assert_eq!(name, "amigo");
    assert!(pos[0] > -1850.0 && pos[0] < -1838.0, "x = {}", pos[0]);
    assert!((pos[1] + 2380.0).abs() < 0.01 && (pos[2] - 5.0).abs() < 0.01, "{pos:?}");
    assert!((vel[0] - 2.0).abs() < 0.05 && vel[1].abs() < 0.05, "{vel:?}");
    assert!(a.closed().is_none());

    // After B says goodbye it must disappear from A's view.
    b.close();
    let gone_by = Instant::now() + Duration::from_secs(5);
    let mut gone = false;
    while Instant::now() < gone_by && !gone {
        a.send_position([-1857.5, -2389.0, 4.9], [0.0; 3], Some(90.0));
        std::thread::sleep(Duration::from_millis(50));
        if let Some(remotes) = a.poll().remotes {
            gone = remotes.iter().all(|r| r.name != "amigo");
        }
    }
    assert!(gone, "client B stayed in A's view after leaving");
    a.close();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ghost_follows_the_real_player_through_the_online_server() {
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-ghost-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server = Server(
        Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let _ghost = Server(
        Command::new(env!("CARGO_BIN_EXE_sixm-ghost"))
            .args(["--server", &addr.to_string(), "--offset", "4", "--at", "-1853.5,-2389.0,4.9"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut player = link::connect(Protocol::Lv, addr, "ian", &Default::default(), Duration::from_secs(5)).unwrap();
    // The player walks along +y at 1.5 m/s; the ghost must stay 4 m away in x, at the same y.
    let start = Instant::now();
    let mut best: Option<(f64, f64)> = None;
    while start.elapsed() < Duration::from_secs(6) {
        let t = start.elapsed().as_secs_f64();
        let me = [-1857.5, -2389.0 + 1.5 * t, 4.9];
        player.send_position(me, [0.0, 1.5, 0.0], Some(90.0));
        std::thread::sleep(Duration::from_millis(50));
        if let Some(remotes) = player.poll().remotes {
            if let Some(g) = remotes.iter().find(|r| r.name == "Fantasma") {
                if t > 3.0 {
                    best = Some((g.pos[0] as f64 - me[0], g.pos[1] as f64 - me[1]));
                }
            }
        }
    }
    let (dx, dy) = best.expect("the player never saw the ghost");
    assert!((dx - 4.0).abs() < 0.05, "ghost x offset {dx}");
    assert!(dy.abs() < 0.6, "ghost lags {dy} m behind in y"); // one or two network ticks at 1.5 m/s
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ghost_in_a_car_reaches_the_player_with_vehicle_and_seat() {
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-ghostcar-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server = Server(
        Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let _ghost = Server(
        Command::new(env!("CARGO_BIN_EXE_sixm-ghost"))
            .args(["--server", &addr.to_string(), "--offset", "4", "--at", "-1853.5,-2389.0,4.9", "--carro", "akane", "--raio", "10", "--vel", "8"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut player = link::connect(Protocol::Lv, addr, "ian", &Default::default(), Duration::from_secs(5)).unwrap();
    let start = Instant::now();
    let mut car = None;
    while start.elapsed() < Duration::from_secs(6) && !(car.is_some() && start.elapsed() > Duration::from_secs(3)) {
        player.send_position([-1857.5, -2389.0, 4.9], [0.0; 3], Some(0.0));
        std::thread::sleep(Duration::from_millis(50));
        if let Some(remotes) = player.poll().remotes {
            if let Some(g) = remotes.iter().find(|r| r.name == "Fantasma") {
                if let Some(c) = g.ext.and_then(|e| e.carro) {
                    car = Some((c, g.pos));
                }
            }
        }
        assert!(player.closed().is_none());
    }
    let (c, pos) = car.expect("the player never got the ghost's car");
    assert_eq!(c.modelo, sixm_client::carro::model_hash("akane"));
    assert_eq!((c.assento, c.motorista), (-1, true));
    assert!((c.pos[0] - pos[0]).abs() < 0.01 && (c.pos[1] - pos[1]).abs() < 0.01, "car pos {:?} player pos {pos:?}", c.pos);
    let speed = (c.vel[0].powi(2) + c.vel[1].powi(2)).sqrt();
    assert!((speed - 8.0).abs() < 0.1, "speed {speed}");
    // yaw points along the velocity (forward = (-sin, cos))
    let fwd = [-c.rot[2].sin(), c.rot[2].cos()];
    assert!((fwd[0] * c.vel[0] + fwd[1] * c.vel[1]) / speed > 0.99, "{c:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chat_goes_through_the_online_server() {
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-chat-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server = Server(
        Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut a = link::connect(Protocol::Lv, addr, "ian", &Default::default(), Duration::from_secs(5)).expect("client A connects");
    let mut b = link::connect(Protocol::Lv, addr, "amigo", &Default::default(), Duration::from_secs(5)).expect("client B connects");

    let mut got_a: Vec<String> = Vec::new();
    let mut got_b: Vec<String> = Vec::new();
    let pump = |a: &mut Box<dyn link::Link>, b: &mut Box<dyn link::Link>, got_a: &mut Vec<String>, got_b: &mut Vec<String>, secs: f64| {
        let until = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < until {
            a.send_position([-1857.5, -2389.0, 4.9], [0.0; 3], Some(90.0));
            b.send_position([-1850.0, -2380.0, 5.0], [0.0; 3], Some(0.0));
            std::thread::sleep(Duration::from_millis(50));
            got_a.extend(a.poll().chat);
            got_b.extend(b.poll().chat);
        }
    };
    // let both learn each other's names from snapshots first
    pump(&mut a, &mut b, &mut got_a, &mut got_b, 1.0);

    // a plain line reaches everyone, with the author's name; an unknown command is answered only to the sender
    assert!(a.send_chat("bora na orla"));
    assert!(a.send_chat("/naoexiste 1 2"));
    assert!(!a.send_chat(" \n "), "empty text is not sent");
    pump(&mut a, &mut b, &mut got_a, &mut got_b, 1.5);
    assert_eq!(got_b.iter().filter(|l| *l == "ian: bora na orla").count(), 1, "{got_b:?}");
    assert_eq!(got_a.iter().filter(|l| *l == "ian: bora na orla").count(), 1, "{got_a:?}");
    assert!(got_a.iter().any(|l| l == "Servidor: Comando desconhecido: /naoexiste"), "{got_a:?}");
    assert!(!got_b.iter().any(|l| l.contains("naoexiste")), "{got_b:?}");

    // flood: only the burst passes, the sender gets one warning
    got_a.clear();
    got_b.clear();
    for i in 0..12 {
        assert!(b.send_chat(&format!("spam{i}")));
    }
    pump(&mut a, &mut b, &mut got_a, &mut got_b, 1.0);
    let passed = got_a.iter().filter(|l| l.starts_with("amigo: spam")).count();
    assert_eq!(passed, 5, "{got_a:?}");
    assert_eq!(got_b.iter().filter(|l| l.contains("Calma")).count(), 1, "{got_b:?}");
    a.close();
    b.close();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Combat against the real server with its default settings: a shot takes health, the victim's own
/// game death is reported once, and the server answers with death and respawn events.
#[test]
fn shots_death_and_respawn_through_the_online_server() {
    use sixm_client::combat::{self, Local, Reading, ServerEvent, Shot, Vitals, WEAPON_UNKNOWN};
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-lv-combat-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server =
        Server(Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut a = link::connect(Protocol::Lv, addr, "atirador", &Default::default(), Duration::from_secs(5)).expect("client A connects");
    let mut b = link::connect(Protocol::Lv, addr, "alvo", &Default::default(), Duration::from_secs(5)).expect("client B connects");
    let (a_id, b_id) = (a.my_id().unwrap(), b.my_id().unwrap());
    let (a_pos, b_pos) = ([100.0, 50.0, 5.0], [110.0, 50.0, 5.0]);

    let mut local_b = Local::default();
    let mut b_reading = Reading { dead: Some(false), ..Reading::default() };
    let mut b_vitals: Option<Vitals> = None;
    let mut a_events: Vec<ServerEvent> = Vec::new();
    let mut b_events: Vec<ServerEvent> = Vec::new();
    let mut b_seen_by_a: Option<Vitals> = None;
    let start = Instant::now();
    let (mut shots, mut death_at, mut full_health) = (0, None::<Instant>, 0u16);
    let mut respawn: Option<[f32; 3]> = None;
    while start.elapsed() < Duration::from_secs(20) && respawn.is_none() {
        std::thread::sleep(Duration::from_millis(50));
        let now = Instant::now();
        a.send_position(a_pos, [0.0; 3], Some(0.0));
        b.send_position(b_pos, [0.0; 3], Some(0.0));
        if let Some(l) = local_b.loadout(&b_reading, now) {
            b.send_loadout(&l);
        }
        a.send_loadout(&combat::Loadout { weapon: WEAPON_UNKNOWN, health: -1, armor: -1 });
        let ea = a.poll();
        let eb = b.poll();
        local_b.on_vitals(b_id, &eb.vitals);
        b_vitals = local_b.server.or(b_vitals);
        if let Some((_, v)) = ea.vitals.iter().find(|(id, _)| *id == b_id) {
            b_seen_by_a = Some(*v);
        }
        a_events.extend(ea.server_events.iter().filter_map(|(n, j)| combat::parse_event(n, j)));
        for ev in eb.server_events.iter().filter_map(|(n, j)| combat::parse_event(n, j)) {
            local_b.on_event(b_id, &ev);
            if let ServerEvent::Respawn { pos, .. } = ev {
                respawn = Some(pos);
            }
            b_events.push(ev);
        }
        // spawn protection lasts 3 s by default; shoot twice after it, 300 ms apart
        let t = start.elapsed();
        let Some(v) = b_vitals else { continue };
        if t > Duration::from_millis(3500) && shots < 2 && v.flags & combat::VITALS_PROTECTED == 0 {
            if shots == 0 {
                full_health = v.health;
            }
            let sent = a.send_shot(&Shot { weapon: WEAPON_UNKNOWN, origin: a_pos.map(|c| c as f32), dir: [1.0, 0.0, 0.0], target: b_id, zone: 0 });
            assert_eq!(sent, Some(shots + 1));
            shots += 1;
            std::thread::sleep(Duration::from_millis(300));
        }
        // then B's game shows the ped dead (a fall, say)
        if shots == 2 && death_at.is_none() && t > Duration::from_millis(4800) {
            assert_eq!(v.health, full_health - 50, "two body shots of the default 25");
            b_reading.dead = Some(true);
            death_at = Some(now);
        }
    }
    assert_eq!(shots, 2);
    let hits: Vec<_> = a_events.iter().filter(|e| matches!(e, ServerEvent::Damage { victim, attacker, damage: 25, .. } if *victim == b_id && *attacker == a_id)).collect();
    assert_eq!(hits.len(), 2, "the shooter is told about each hit: {a_events:?}");
    assert!(b_seen_by_a.is_some(), "the shooter receives the target's vitals");
    // v190: B's game showed the death 1 s after A's hits: the kill goes to A (last hit within 10 s), not to the world
    let deaths: Vec<_> = b_events.iter().filter(|e| matches!(e, ServerEvent::Death { victim, .. } if *victim == b_id)).collect();
    assert_eq!(deaths.len(), 1, "one death: {b_events:?}");
    assert!(matches!(deaths[0], ServerEvent::Death { killer, .. } if *killer == a_id), "credited to the last shooter: {b_events:?}");
    assert!(a_events.iter().any(|e| matches!(e, ServerEvent::Death { victim, .. } if *victim == b_id)), "everyone hears about a death");
    assert!(respawn.is_some(), "the server respawns the dead player: {b_events:?}");
    assert!(death_at.unwrap().elapsed() >= Duration::from_millis(4500), "not before the default 5 s");
    // The game still shows the ped dead: the respawn point waits, and the death is not reported again.
    assert!(local_b.take_spawn(&b_reading).is_none() && local_b.spawn_pending());
    assert_eq!(local_b.loadout(&b_reading, Instant::now() + combat::LOADOUT_EVERY).unwrap().health, -1);
    b_reading.dead = Some(false);
    assert_eq!(local_b.take_spawn(&b_reading).map(|(p, _)| p), respawn);
    a.close();
    b.close();
}

/// v190 (mata-mata): player A shoots player B until B dies, end to end through the real server: the shooter's
/// `Plano` turns a fire into a ray hit on B's puppet -> `Msg::Shot` (a weapon switch right before a shot goes as a
/// loadout first, so it is not refused) -> server damage -> B's `Plano` takes B's GAME health down with the server's ->
/// at 0 B's game ped is dead, and everyone hears the death with killer A and A's weapon.
#[test]
fn pvp_kill_end_to_end_through_the_online_server() {
    use sixm_client::combat::{self, Local, Reading, ServerEvent};
    use sixm_client::pvp::{self, Config, Jogo, Plano};
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    /// One player's game: health of the local ped (entity 1), coordinates, camera, shooting flag.
    struct Jogo1 {
        vida: i32,
        max: i32,
        atirando: bool,
        arma: u32,
        eu: [f32; 3],
        boneco: [f32; 3],
        aplicados: u32,
    }
    impl Jogo for Jogo1 {
        fn chamar(&mut self, n: usize, c: &[u64]) -> [u64; 4] {
            let v3 = |p: [f32; 3]| [(p[0].to_bits() as u64) | ((p[1].to_bits() as u64) << 32), p[2].to_bits() as u64, 0, 0];
            match n {
                pvp::PLAYER_PED_ID => [1, 2, 0, 0],
                pvp::GET_ENTITY_HEALTH => [self.vida.max(0) as u64, 0, 0, 0],
                pvp::GET_ENTITY_MAX_HEALTH => [self.max as u64, 0, 0, 0],
                pvp::GET_SELECTED_PED_WEAPON => [self.arma as u64, 0, 0, 0],
                pvp::IS_PED_SHOOTING => [self.atirando as u64, 0, 0, 0],
                pvp::IS_ENTITY_DEAD => [(self.vida <= 0) as u64, 0, 0, 0],
                pvp::SET_ENTITY_HEALTH => {
                    self.vida = c[2] as u32 as i32;
                    [0; 4]
                }
                pvp::APPLY_DAMAGE_TO_PED => {
                    self.vida -= c[2] as u32 as i32;
                    self.aplicados += 1;
                    [0; 4]
                }
                pvp::GET_ENTITY_COORDS => v3(if c[0] == 1 { self.eu } else { self.boneco }),
                pvp::GET_GAMEPLAY_CAM_COORD => v3([self.eu[0], self.eu[1] - 3.0, self.eu[2] + 0.5]),
                pvp::GET_GAMEPLAY_CAM_ROT => v3([0.0; 3]), // looking along +Y
                _ => [0; 4],
            }
        }
        fn mirando(&mut self) -> Option<(u64, u64)> {
            None
        }
    }
    const AK: u32 = 0x5875_B5DC;
    const M4: u32 = 0x5DD5_E66D;
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-lv-pvp-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server =
        Server(Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut a = link::connect(Protocol::Lv, addr, "atirador", &Default::default(), Duration::from_secs(5)).expect("client A connects");
    let mut b = link::connect(Protocol::Lv, addr, "alvo", &Default::default(), Duration::from_secs(5)).expect("client B connects");
    let (a_id, b_id) = (a.my_id().unwrap(), b.my_id().unwrap());
    // A at (100,50,5) looking +Y; B 12 m ahead
    let (a_pos, b_pos) = ([100.0f32, 50.0, 5.0], [100.0f32, 62.0, 5.0]);
    let cfg = Config { ler: true, tiro: true, dano: true, vida_servidor: true, taxa_ms: 150, ..Config::default() };
    let mut pa = Plano::novo(cfg.clone());
    let mut pb = Plano::novo(cfg);
    let mut ga = Jogo1 { vida: 130, max: 130, atirando: false, arma: AK, eu: a_pos, boneco: b_pos, aplicados: 0 };
    let mut gb = Jogo1 { vida: 130, max: 130, atirando: false, arma: AK, eu: b_pos, boneco: a_pos, aplicados: 0 };
    let (mut la, mut lb) = (Local::default(), Local::default());
    let (mut a_events, mut b_events) = (Vec::new(), Vec::new());
    let (mut max_b, mut sent, mut trocou) = (0i32, 0u32, false);
    let start = Instant::now();
    let mut ms = 0u64;
    while start.elapsed() < Duration::from_secs(20) && !b_events.iter().any(|e| matches!(e, ServerEvent::Death { .. })) {
        std::thread::sleep(Duration::from_millis(50));
        ms += 50;
        let now = Instant::now();
        a.send_position(a_pos.map(|c| c as f64), [0.0; 3], Some(0.0));
        b.send_position(b_pos.map(|c| c as f64), [0.0; 3], Some(0.0));
        for (pl, g, l, link) in [(&mut pa, &mut ga, &mut la, &mut a), (&mut pb, &mut gb, &mut lb, &mut b)] {
            pl.agora_ms = ms;
            pl.tick(g, &[]);
            let r = Reading { dead: Some(g.vida <= 0), health: None, armor: None, weapon: pl.ultima.map(|u| u.arma) };
            if let Some(lo) = l.loadout(&r, now) {
                link.send_loadout(&lo);
            }
        }
        let ea = a.poll();
        let eb = b.poll();
        pa.mortos.clear();
        if let Some((_, v)) = ea.vitals.iter().find(|(id, _)| *id == b_id) {
            if v.dead() || v.flags & combat::VITALS_PROTECTED != 0 {
                pa.mortos.insert(b_id);
            }
        }
        for (id, v) in &eb.vitals {
            if *id == b_id {
                max_b = max_b.max(v.health as i32);
                pb.vitals_meus(v);
            }
        }
        a_events.extend(ea.server_events.iter().filter_map(|(n, j)| combat::parse_event(n, j)));
        for ev in eb.server_events.iter().filter_map(|(n, j)| combat::parse_event(n, j)) {
            pb.evento_meu(&ev, b_id);
            let vida_max = pb.ultima.map_or(0, |u| u.vida_max);
            if let Some(ef) = pvp::efeito_do_evento(&ev, b_id, max_b, vida_max, false) {
                pb.pendentes.push(ef);
            }
            b_events.push(ev);
        }
        // A fires after B's spawn protection (3 s); halfway A switches AK -> M4 and fires at once
        if start.elapsed() > Duration::from_millis(3300) {
            if sent == 4 && !trocou {
                ga.arma = M4;
                trocou = true;
                pa.tick(&mut ga, &[]); // the 100 ms read sees the M4
            }
            ga.atirando = !ga.atirando; // each rising edge = a new shot
            pa.tick_rapido(&mut ga, &[(b_id, (7, 7))]);
            for hit in std::mem::take(&mut pa.acertos) {
                let shot = hit.shot();
                if let Some(lo) = la.arma_do_tiro(shot.weapon, now) {
                    a.send_loadout(&lo);
                }
                a.send_shot(&shot);
                sent += 1;
            }
        }
    }
    let hits: Vec<_> = a_events.iter().filter(|e| matches!(e, ServerEvent::Damage { victim, attacker, .. } if *victim == b_id && *attacker == a_id)).collect();
    assert!(hits.len() >= 8, "8 hits of the default 25 kill 200: sent {sent}, events {a_events:?}");
    assert!(hits.len() <= sent as usize, "no hit without a shot");
    let death = b_events.iter().find(|e| matches!(e, ServerEvent::Death { .. })).expect("B died on the server");
    assert!(matches!(death, ServerEvent::Death { victim, killer, weapon: M4, .. } if *victim == b_id && *killer == a_id), "kill credit: {death:?}");
    assert!(a_events.iter().any(|e| matches!(e, ServerEvent::Death { victim, killer, .. } if *victim == b_id && *killer == a_id)));
    pb.agora_ms = ms + 100;
    pb.tick(&mut gb, &[]);
    assert!(gb.vida <= 0, "B's game ped is dead: {} ({:?})", gb.vida, pb.log);
    assert!(gb.aplicados >= 8, "each hit reached B's game: {}", gb.aplicados);
    a.close();
    b.close();
}

#[test]
fn licence_and_account_go_through_the_online_server() {
    use sixm_client::conta::{Conta, Estado};
    use sixm_client::lv::Credentials;
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-conta-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server = Server(
        Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let creds = Credentials { license: format!("lv1-{}", "5a".repeat(32)), password: String::new() };
    // two sessions with the same licence: the second finds the character the first created
    for (round, expect_create) in [(0, true), (1, false)] {
        let mut s = link::connect(Protocol::Lv, addr, "ian", &creds, Duration::from_secs(5)).expect("connects with a licence");
        let mut conta = Conta::new(Some("Ana Silva".into()));
        let (op, json) = conta.conectou(true).unwrap();
        assert!(s.send_account(op, &json));
        let mut logs = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) && !matches!(conta.estado, Estado::Pronto(_) | Estado::Falhou(_)) {
            s.send_position([0.0, 0.0, 10.0], [0.0; 3], Some(0.0));
            std::thread::sleep(Duration::from_millis(30));
            for (op, json) in s.poll().account {
                let (next, line) = conta.resposta(op, &json);
                logs.push(line);
                if let Some((op, json)) = next {
                    s.send_account(op, &json);
                }
            }
        }
        assert!(matches!(conta.estado, Estado::Pronto(_)), "round {round}: {:?} {logs:?}", conta.estado);
        assert_eq!(logs.iter().any(|l| l.contains("criando")), expect_create, "round {round}: {logs:?}");
        s.close();
        std::thread::sleep(Duration::from_millis(300));
    }
    // without a licence the server answers with an error, and the account logic stops there
    let mut s = link::connect(Protocol::Lv, addr, "semlicenca", &Default::default(), Duration::from_secs(5)).unwrap();
    assert!(s.send_account(sixm_client::lv::account_op::LIST, "{}"));
    let start = Instant::now();
    let mut reply = None;
    while start.elapsed() < Duration::from_secs(3) && reply.is_none() {
        std::thread::sleep(Duration::from_millis(30));
        reply = s.poll().account.into_iter().next();
    }
    let (_, json) = reply.expect("server answers");
    assert!(json.contains("\"ok\":false") && json.contains("licen"), "{json}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn server_password_goes_in_the_hello() {
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-senha-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.json"), r#"{"password":"abc"}"#).unwrap();
    let _server = Server(
        Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let pw = |p: &str| sixm_client::lv::Credentials { license: String::new(), password: p.into() };
    let e = link::connect(Protocol::Lv, addr, "ian", &pw(""), Duration::from_secs(4)).err().expect("no password: refused");
    assert!(e.to_string().contains("senha"), "{e}");
    let e = link::connect(Protocol::Lv, addr, "ian", &pw("errada"), Duration::from_secs(4)).err().expect("wrong password: refused");
    assert!(e.to_string().contains("Senha errada"), "{e}");
    let mut ok = link::connect(Protocol::Lv, addr, "ian", &pw("abc"), Duration::from_secs(4)).expect("right password: in");
    ok.close();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Voice through the real server: a packet reaches a player within its range (with the speaker id,
/// seq and range), never one outside it, and the server's `__lv:voice` event parses for `voz.rs`.
#[test]
fn voice_goes_only_to_players_in_range() {
    let Some(bin) = server_binary() else {
        eprintln!("SKIPPED: online server not built (run ./build-linux.sh at the repository root)");
        return;
    };
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = std::env::temp_dir().join(format!("sixm-voice-test-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _server = Server(
        Command::new(bin).current_dir(&dir).args(["--port", &port.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap(),
    );
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut a = link::connect(Protocol::Lv, addr, "ian", &Default::default(), Duration::from_secs(5)).expect("A");
    let mut near = link::connect(Protocol::Lv, addr, "perto", &Default::default(), Duration::from_secs(5)).expect("near");
    let mut far = link::connect(Protocol::Lv, addr, "longe", &Default::default(), Duration::from_secs(5)).expect("far");
    let a_id = a.my_id().unwrap();
    let mut voice_event = None;
    let mut got_near = Vec::new();
    let mut got_far = Vec::new();
    let start = Instant::now();
    let mut seq = 0u16;
    while start.elapsed() < Duration::from_secs(3) {
        a.send_position([0.0, 0.0, 10.0], [0.0; 3], Some(0.0));
        near.send_position([4.0, 0.0, 10.0], [0.0; 3], Some(0.0));
        far.send_position([60.0, 0.0, 10.0], [0.0; 3], Some(0.0));
        if start.elapsed() > Duration::from_millis(800) {
            assert!(a.send_voice(seq, 8, &[0xF8, 0xFF, 0xFE, seq as u8]));
            seq += 1;
        }
        std::thread::sleep(Duration::from_millis(40));
        for (name, args) in a.poll().server_events {
            if name == "__lv:voice" {
                voice_event = sixm_client::voz::parse_server_voice(&args);
            }
        }
        got_near.extend(near.poll().voice);
        got_far.extend(far.poll().voice);
    }
    assert!(seq > 20);
    assert!(got_near.len() as u16 > seq / 2, "near got {} of {seq}", got_near.len());
    assert!(got_near.iter().all(|v| v.speaker == a_id && v.range == 8 && v.opus.len() == 4 && v.opus[3] == v.seq as u8), "{:?}", &got_near[..1]);
    assert!(got_far.is_empty(), "far got {}", got_far.len());
    let (enabled, ranges) = voice_event.expect("__lv:voice on join");
    assert!(enabled && !ranges.is_empty(), "{ranges:?}");
    a.close();
    near.close();
    far.close();
    let _ = std::fs::remove_dir_all(&dir);
}
