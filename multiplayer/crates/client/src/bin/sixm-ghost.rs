//! Test helper: a fake second player that stays a fixed distance from the first real
//! player it sees. Lets one person test "seeing another player" alone, against any
//! server the client can talk to.
//!
//! The server only shows players near each other, so the ghost needs a starting point
//! near the real player: `--at x,y,z`, or the last position line of `sixm-client.log`
//! beside this executable.
//!
//! `--carro MODELO` (nome ou 0x + 16 hex): o fantasma "dirige" esse carro em círculo (raio
//! `--raio`, padrão 12 m, a `--vel` m/s, padrão 8) em volta do ponto onde ele ficaria, e manda a
//! extensão do estado (carro, assento, pose) como um cliente de verdade. `--assento N` (padrão -1,
//! com a marca de motorista). `--pulo S`: a pé, manda "pulando" por 0,5 s a cada S segundos.

use sixm_client::link::{self, Protocol};
use std::net::ToSocketAddrs;
use std::time::{Duration, Instant};

fn usage() -> ! {
    eprintln!("usage: sixm-ghost [--server IP:PORT] [--name NAME] [--offset METERS] [--protocol lv|sixm] [--at x,y,z] [--carro MODELO] [--assento N] [--raio M] [--vel M/S] [--pulo S]");
    std::process::exit(2)
}

/// Last `pos x=.. y=.. z=..` line of a client log.
fn last_logged_position(text: &str) -> Option<[f64; 3]> {
    let line = text.lines().rev().find(|l| l.contains("] pos x="))?;
    let mut out = [0f64; 3];
    for (i, key) in ["x=", "y=", "z="].iter().enumerate() {
        let rest = &line[line.find(key)? + 2..];
        out[i] = rest.split_whitespace().next()?.parse().ok()?;
    }
    Some(out)
}

/// Pose of the ghost's car on a circle around `center` after `t` seconds: (position, velocity,
/// rotation in radians as GET_ENTITY_ROTATION order 2 gives it: x, y, yaw). Yaw follows the game's
/// heading convention (0 = +y, counter-clockwise), i.e. the forward vector is (-sin yaw, cos yaw).
pub fn car_pose(center: [f64; 3], t: f64, radius: f64, speed: f64) -> ([f64; 3], [f64; 3], [f32; 3]) {
    let w = if radius > 0.1 { speed / radius } else { 0.0 };
    let a = w * t;
    let pos = [center[0] + radius * a.cos(), center[1] + radius * a.sin(), center[2]];
    let vel = [-speed * a.sin(), speed * a.cos(), 0.0];
    let yaw = (-vel[0]).atan2(vel[1]) as f32;
    (pos, vel, [0.0, 0.0, yaw])
}

fn main() {
    let mut server = "127.0.0.1:30120".to_string();
    let mut name = "Fantasma".to_string();
    let mut offset = 4.0f64;
    let mut protocol = Protocol::Lv;
    let mut at: Option<[f64; 3]> = None;
    let mut carro: Option<u64> = None;
    let mut assento: i8 = -1;
    let mut raio = 12.0f64;
    let mut veloc = 8.0f64;
    let mut pulo: Option<f64> = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let Some(v) = args.next() else { usage() };
        match flag.as_str() {
            "--server" => server = v,
            "--name" => name = v,
            "--offset" => offset = v.parse().unwrap_or_else(|_| usage()),
            "--protocol" => protocol = if v == "sixm" { Protocol::Sixm } else { Protocol::Lv },
            "--at" => {
                let p: Vec<f64> = v.split(',').filter_map(|c| c.trim().parse().ok()).collect();
                if p.len() != 3 {
                    usage();
                }
                at = Some([p[0], p[1], p[2]]);
            }
            "--carro" => carro = Some(sixm_client::carro::modelo(&v).unwrap_or_else(|| usage())),
            "--assento" => assento = v.parse().unwrap_or_else(|_| usage()),
            "--raio" => raio = v.parse().unwrap_or_else(|_| usage()),
            "--vel" => veloc = v.parse().unwrap_or_else(|_| usage()),
            "--pulo" => pulo = Some(v.parse().unwrap_or_else(|_| usage())),
            _ => usage(),
        }
    }
    let Some(addr) = server.to_socket_addrs().ok().and_then(|mut a| a.next()) else {
        eprintln!("bad server address: {server}");
        std::process::exit(2);
    };
    let log_path = std::env::current_exe().ok().map(|p| p.with_file_name("sixm-client.log"));

    println!("sixm-ghost: fake player \"{name}\", {offset} m from the real one. Server {addr}.");
    if let Some(m) = carro {
        println!("dirigindo {} (assento {assento}) em circulo: raio {raio} m, {veloc} m/s", sixm_client::carro::nome_do_modelo(m));
    }
    let start = Instant::now();
    let mut session: Option<Box<dyn link::Link>> = None;
    let mut me: Option<[f64; 3]> = at;
    let mut following: Option<u16> = None;
    let mut last_status = Instant::now() - Duration::from_secs(10);
    // With nobody in view the ghost is in the wrong place (it started before the save finished
    // loading, or the player went far away): look the player up in the game's log again.
    let mut last_reseed = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if me.is_none() {
            me = log_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| last_logged_position(&t)).map(|p| [p[0] + offset, p[1], p[2]]);
            if me.is_none() {
                if last_status.elapsed() > Duration::from_secs(3) {
                    println!("waiting for the game: no position in sixm-client.log yet (or pass --at x,y,z)");
                    last_status = Instant::now();
                }
                continue;
            }
        }
        let Some(pos) = me else { continue };
        if session.as_ref().is_some_and(|s| s.closed().is_some() || s.last_rx().elapsed() > Duration::from_secs(8)) {
            println!("lost the server; reconnecting");
            session = None;
        }
        if session.is_none() {
            match link::connect(protocol, addr, &name, &Default::default(), Duration::from_secs(2)) {
                Ok(s) => {
                    println!("connected: {}", s.label());
                    session = Some(s);
                }
                Err(e) => {
                    if last_status.elapsed() > Duration::from_secs(3) {
                        println!("server not answering yet ({e})");
                        last_status = Instant::now();
                    }
                    continue;
                }
            }
        }
        let s = session.as_mut().unwrap();
        let mut vel = [0.0f64; 3];
        if let Some(remotes) = s.poll().remotes {
            // Follow one player: the one already followed, else the lowest id in view.
            let target = remotes.iter().find(|r| Some(r.id) == following).or_else(|| remotes.iter().min_by_key(|r| r.id));
            match target {
                Some(r) => {
                    if following != Some(r.id) {
                        println!("following player {} \"{}\"", r.id, r.name);
                        following = Some(r.id);
                    }
                    me = Some([r.pos[0] as f64 + offset, r.pos[1] as f64, r.pos[2] as f64]);
                    vel = [r.vel[0] as f64, r.vel[1] as f64, r.vel[2] as f64];
                }
                None => {
                    if following.take().is_some() {
                        println!("the player left my view");
                    }
                }
            }
        }
        if following.is_some() {
            last_reseed = Instant::now();
        } else if at.is_none() && last_reseed.elapsed() > Duration::from_secs(3) {
            last_reseed = Instant::now();
            let logged = log_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| last_logged_position(&t));
            if let Some(p) = logged {
                let there = [p[0] + offset, p[1], p[2]];
                if me.is_none_or(|m| (m[0] - there[0]).abs() + (m[1] - there[1]).abs() > 50.0) {
                    println!("nobody in view; going to the player's last logged position ({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]);
                    me = Some(there);
                }
            }
        }
        let t = start.elapsed().as_secs_f64();
        let mut send = me.unwrap_or(pos);
        let mut ext = sixm_client::estado::Ext::default();
        if let Some(modelo) = carro {
            let (p, v, rot) = car_pose(send, t, raio, veloc);
            send = p;
            vel = v;
            ext.carro = Some(sixm_client::estado::Carro {
                modelo,
                assento,
                motorista: assento == -1,
                pos: [p[0] as f32, p[1] as f32, p[2] as f32],
                rot,
                vel: [v[0] as f32, v[1] as f32, v[2] as f32],
                estado: None,
            });
        } else if let Some(cada) = pulo.filter(|c| *c > 0.5) {
            if t % cada < 0.5 {
                ext.corpo |= sixm_client::estado::CORPO_PULO;
            }
        }
        s.set_ext(&ext);
        let heading = ext.carro.map_or(0.0, |c| c.rot[2].to_degrees());
        s.send_position(send, vel, Some(heading));
        if last_status.elapsed() > Duration::from_secs(5) {
            let p = me.unwrap_or(pos);
            println!("at ({:.1}, {:.1}, {:.1}){}", p[0], p[1], p[2], if following.is_some() { "" } else { " - nobody in view yet" });
            last_status = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{car_pose, last_logged_position};

    #[test]
    fn car_goes_round_facing_forward() {
        let (p, v, r) = car_pose([100.0, 0.0, 5.0], 0.0, 10.0, 5.0);
        assert_eq!(p, [110.0, 0.0, 5.0]);
        assert!((v[1] - 5.0).abs() < 1e-9 && v[0].abs() < 1e-9);
        assert!(r[2].abs() < 1e-6); // going +y = heading 0
        let (_, v, r) = car_pose([0.0; 3], std::f64::consts::PI, 10.0, 5.0); // quarter turn later: going -x
        assert!((v[0] + 5.0).abs() < 1e-9);
        assert!((r[2] - std::f32::consts::FRAC_PI_2).abs() < 1e-5); // -x = heading 90 (counter-clockwise)
        let fwd = [-(r[2].sin()), r[2].cos()];
        assert!((fwd[0] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn reads_the_last_position_line() {
        let log = "[  1.00s] pos x=-1.50 y=2.00 z=3.25 heading=90\n[  2.00s] cmd 1\n[  3.00s] pos x=-1857.52 y=-2389.09 z=4.99 heading=122\n[  4.00s] puppets: x\n";
        assert_eq!(last_logged_position(log), Some([-1857.52, -2389.09, 4.99]));
        assert_eq!(last_logged_position("nothing here"), None);
        assert_eq!(last_logged_position("[ 1s] pos x=abc y=1 z=2"), None);
    }
}
