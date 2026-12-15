use sixm_server::{Config, Server, Stats};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn usage() -> ! {
    eprintln!(
        "usage: sixm-server [--bind ADDR] [--max-players N] [--snapshot-hz N] [--radius-m N] [--near-m N] [--name TEXT] [--mirror-m N] [--always N] [--budget N] [--compress 0|1]\n\
         defaults: --bind 0.0.0.0:30120 --max-players 64 --snapshot-hz 20 --radius-m 300 --near-m 100 --always 8 --budget 24 --compress 1"
    );
    std::process::exit(2)
}

fn parse_args() -> Config {
    let mut cfg = Config::default();
    // Optional `sixm-server.ini` beside the executable: name, description, max_players, bind, mirror_m.
    if let Some(text) = std::env::current_exe().ok().and_then(|p| std::fs::read_to_string(p.with_file_name("sixm-server.ini")).ok()) {
        for line in text.lines() {
            if let Some((k, v)) = line.split('#').next().unwrap_or("").split_once('=') {
                match k.trim() {
                    "mirror_m" => {
                        if let Ok(m) = v.trim().parse::<f32>() {
                            cfg.mirror_offset_cm = Some([(m * 100.0) as i32, 0, 0]);
                        }
                    }
                    "name" => cfg.name = v.trim().to_string(),
                    "description" => cfg.description = v.trim().to_string(),
                    "max_players" => {
                        if let Ok(n) = v.trim().parse::<u8>() {
                            cfg.max_players = n.clamp(1, 127);
                        }
                    }
                    "bind" => {
                        if let Ok(a) = v.trim().parse() {
                            cfg.bind = a;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let Some(val) = args.next() else { usage() };
        match flag.as_str() {
            "--bind" => cfg.bind = val.parse().unwrap_or_else(|_| usage()),
            "--max-players" => cfg.max_players = val.parse().unwrap_or_else(|_| usage()),
            "--snapshot-hz" => cfg.snapshot_hz = val.parse().unwrap_or_else(|_| usage()),
            "--radius-m" => cfg.interest_radius_cm = val.parse::<u64>().unwrap_or_else(|_| usage()) * 100,
            "--name" => cfg.name = val,
            "--always" => cfg.always_nearest = val.parse().unwrap_or_else(|_| usage()),
            "--budget" => cfg.entry_budget = val.parse().unwrap_or_else(|_| usage()),
            "--compress" => cfg.compress_positions = val != "0",
            "--near-m" => cfg.near_radius_cm = val.parse::<u64>().unwrap_or_else(|_| usage()) * 100,
            "--mirror-m" => cfg.mirror_offset_cm = Some([(val.parse::<f32>().unwrap_or_else(|_| usage()) * 100.0) as i32, 0, 0]),
            _ => usage(),
        }
    }
    if cfg.max_players == 0 || cfg.snapshot_hz == 0 || cfg.near_radius_cm > cfg.interest_radius_cm {
        usage();
    }
    cfg
}

/// Cumulative user+system CPU seconds of this process. Linux only; assumes CLK_TCK = 100.
fn cpu_seconds() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        // Field 2 (comm) may contain spaces; everything after the last ')' is regular.
        let rest = &stat[stat.rfind(')')? + 2..];
        let f: Vec<&str> = rest.split_whitespace().collect();
        let utime: f64 = f.get(11)?.parse().ok()?;
        let stime: f64 = f.get(12)?.parse().ok()?;
        Some((utime + stime) / 100.0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn main() {
    let cfg = parse_args();
    let mut server = match Server::bind(cfg.clone()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot bind {}: {e}", cfg.bind);
            std::process::exit(1);
        }
    };
    println!(
        "sixm-server listening on {} | max {} players | {} Hz snapshots | interest {} m (full rate within {} m)",
        server.local_addr().unwrap(),
        cfg.max_players,
        cfg.snapshot_hz,
        cfg.interest_radius_cm / 100,
        cfg.near_radius_cm / 100
    );
    if let Some(off) = cfg.mirror_offset_cm {
        println!("TEST MIRROR ON: each player also sees a copy of themselves {} m away", off[0] as f32 / 100.0);
    }

    let stop = std::sync::Arc::new(AtomicBool::new(false));
    match server.spawn_info_responder(stop.clone()) {
        Ok(_) => println!("launcher info on TCP {} (ping + http://host:port/info.json)", server.local_addr().unwrap()),
        Err(e) => eprintln!("TCP info responder not started ({e}); the launcher will show this server as offline"),
    }
    let mut last_stats = Stats::default();
    let mut last_cpu = cpu_seconds();
    let mut last_at = Instant::now();
    let result = server.run(&stop, |s| {
        let now = Instant::now();
        let secs = now.duration_since(last_at).as_secs_f64().max(0.001);
        let st = &s.stats;
        let cpu = cpu_seconds();
        let cpu_pct = match (cpu, last_cpu) {
            (Some(a), Some(b)) => format!("{:.1}%", (a - b) / secs * 100.0),
            _ => "n/a".into(),
        };
        println!(
            "players {:>2} | rx {:>5.0} pkt/s {:>7.1} kbit/s | tx {:>5.0} pkt/s {:>7.1} kbit/s | cpu {} | entries/viewer-snap {:.1} crowd-thinned {} | bad {} spoof {} ratelim {} stale {} implaus {} suspect {}",
            s.player_count(),
            (st.rx_packets - last_stats.rx_packets) as f64 / secs,
            (st.rx_bytes - last_stats.rx_bytes) as f64 * 8.0 / 1000.0 / secs,
            (st.tx_packets - last_stats.tx_packets) as f64 / secs,
            (st.tx_bytes - last_stats.tx_bytes) as f64 * 8.0 / 1000.0 / secs,
            cpu_pct,
            (st.entries_sent - last_stats.entries_sent) as f64
                / ((s.player_count().max(1) as f64) * secs * s.snapshot_hz() as f64),
            st.crowd_throttled - last_stats.crowd_throttled,
            st.bad_packets,
            st.spoofed,
            st.rate_limited,
            st.stale_seq,
            st.implausible,
            st.suspect_moves,
        );
        last_stats = st.clone();
        last_cpu = cpu;
        last_at = now;
    });
    if let Err(e) = result {
        eprintln!("server stopped: {e}");
        std::process::exit(1);
    }
    let _ = Duration::ZERO;
}
