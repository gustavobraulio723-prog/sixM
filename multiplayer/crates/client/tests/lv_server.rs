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

    let mut a = link::connect(Protocol::Lv, addr, "ian", Duration::from_secs(5)).expect("client A connects");
    let mut b = link::connect(Protocol::Lv, addr, "amigo", Duration::from_secs(5)).expect("client B connects");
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
    let mut player = link::connect(Protocol::Lv, addr, "ian", Duration::from_secs(5)).unwrap();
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
