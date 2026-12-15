//! Test helper: a fake second player that stays a fixed distance from the first real
//! player it sees. Lets one person test "seeing another player" alone, against any
//! server the client can talk to.
//!
//! The server only shows players near each other, so the ghost needs a starting point
//! near the real player: `--at x,y,z`, or the last position line of `sixm-client.log`
//! beside this executable.

use sixm_client::link::{self, Protocol};
use std::net::ToSocketAddrs;
use std::time::{Duration, Instant};

fn usage() -> ! {
    eprintln!("usage: sixm-ghost [--server IP:PORT] [--name NAME] [--offset METERS] [--protocol lv|sixm] [--at x,y,z]");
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

fn main() {
    let mut server = "127.0.0.1:30120".to_string();
    let mut name = "Fantasma".to_string();
    let mut offset = 4.0f64;
    let mut protocol = Protocol::Lv;
    let mut at: Option<[f64; 3]> = None;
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
            _ => usage(),
        }
    }
    let Some(addr) = server.to_socket_addrs().ok().and_then(|mut a| a.next()) else {
        eprintln!("bad server address: {server}");
        std::process::exit(2);
    };
    let log_path = std::env::current_exe().ok().map(|p| p.with_file_name("sixm-client.log"));

    println!("sixm-ghost: fake player \"{name}\", {offset} m from the real one. Server {addr}.");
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
        s.send_position(me.unwrap_or(pos), vel, Some(0.0));
        if last_status.elapsed() > Duration::from_secs(5) {
            let p = me.unwrap_or(pos);
            println!("at ({:.1}, {:.1}, {:.1}){}", p[0], p[1], p[2], if following.is_some() { "" } else { " - nobody in view yet" });
            last_status = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::last_logged_position;

    #[test]
    fn reads_the_last_position_line() {
        let log = "[  1.00s] pos x=-1.50 y=2.00 z=3.25 heading=90\n[  2.00s] cmd 1\n[  3.00s] pos x=-1857.52 y=-2389.09 z=4.99 heading=122\n[  4.00s] puppets: x\n";
        assert_eq!(last_logged_position(log), Some([-1857.52, -2389.09, 4.99]));
        assert_eq!(last_logged_position("nothing here"), None);
        assert_eq!(last_logged_position("[ 1s] pos x=abc y=1 z=2"), None);
    }
}
