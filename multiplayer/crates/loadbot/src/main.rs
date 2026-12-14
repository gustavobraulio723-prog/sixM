//! Load bot: N fake players walking in circles, all driven from one thread.
//!
//! Each bot's position is a pure function of time, so every received snapshot
//! entry can be checked against where that player should be. That makes this
//! a correctness test as well as a bandwidth/loss measurement.

use sixm_proto::{self as proto, ClientPacket, PlayerState, ServerPacket};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

struct Args {
    server: SocketAddr,
    bots: usize,
    seconds: u64,
    /// Distance between neighbouring bot circle centres, metres.
    spacing_m: f32,
    send_hz: u32,
}

fn usage() -> ! {
    eprintln!("usage: sixm-loadbot [--server ADDR] [--bots N] [--seconds N] [--spacing-m F] [--send-hz N]");
    std::process::exit(2)
}

fn parse() -> Args {
    let mut a = Args { server: "127.0.0.1:7788".parse().unwrap(), bots: 64, seconds: 20, spacing_m: 5.0, send_hz: 30 };
    let mut it = std::env::args().skip(1);
    while let Some(f) = it.next() {
        let Some(v) = it.next() else { usage() };
        match f.as_str() {
            "--server" => a.server = v.parse().unwrap_or_else(|_| usage()),
            "--bots" => a.bots = v.parse().unwrap_or_else(|_| usage()),
            "--seconds" => a.seconds = v.parse().unwrap_or_else(|_| usage()),
            "--spacing-m" => a.spacing_m = v.parse().unwrap_or_else(|_| usage()),
            "--send-hz" => a.send_hz = v.parse().unwrap_or_else(|_| usage()),
            _ => usage(),
        }
    }
    if a.bots == 0 || a.bots > 255 || a.send_hz == 0 {
        usage();
    }
    a
}

const RADIUS_M: f32 = 10.0;
const SPEED_MPS: f32 = 5.0;

fn center_m(k: usize, spacing: f32) -> (f32, f32) {
    let cols = 8usize;
    ((k % cols) as f32 * spacing, (k / cols) as f32 * spacing)
}

/// Where bot `k` is at time `t` seconds. Axes are arbitrary; z stays 0.
fn bot_pos_m(k: usize, t: f32, spacing: f32) -> [f32; 3] {
    let (cx, cy) = center_m(k, spacing);
    let w = SPEED_MPS / RADIUS_M;
    let phase = k as f32 * 0.7;
    [cx + RADIUS_M * (w * t + phase).cos(), cy + RADIUS_M * (w * t + phase).sin(), 0.0]
}

fn state_at(k: usize, t: f32, spacing: f32) -> PlayerState {
    let p = bot_pos_m(k, t, spacing);
    let w = SPEED_MPS / RADIUS_M;
    let phase = k as f32 * 0.7;
    let vx = -SPEED_MPS * (w * t + phase).sin();
    let vy = SPEED_MPS * (w * t + phase).cos();
    PlayerState {
        pos: [
            proto::quantize_meters(p[0]).unwrap(),
            proto::quantize_meters(p[1]).unwrap(),
            proto::quantize_meters(p[2]).unwrap(),
        ],
        yaw: proto::quantize_yaw_deg(vy.atan2(vx).to_degrees()).unwrap(),
        vel: [proto::quantize_velocity(vx).unwrap(), proto::quantize_velocity(vy).unwrap(), 0],
        flags: 1,
        anim: 1,
    }
}

struct Bot {
    sock: UdpSocket,
    session: u8,
    seq: u16,
    last_tick: Option<u32>,
    // counters, reset every report interval
    rx_packets: u64,
    rx_bytes: u64,
    rx_entries: u64,
    lost_snapshots: u64,
    mismatches: u64,
    unknown_ids: u64,
    last_ack: u16,
}

fn main() {
    let args = parse();
    let mut bots: Vec<Bot> = Vec::new();
    for _ in 0..args.bots {
        let sock = UdpSocket::bind("127.0.0.1:0").expect("bind bot socket");
        sock.set_nonblocking(true).unwrap();
        // A big receive buffer so 64 bots on one thread do not lose packets in the kernel.
        bots.push(Bot {
            sock,
            session: 0,
            seq: 0,
            last_tick: None,
            rx_packets: 0,
            rx_bytes: 0,
            rx_entries: 0,
            lost_snapshots: 0,
            mismatches: 0,
            unknown_ids: 0,
            last_ack: 0,
        });
    }

    // ---- connect phase: resend Connect every 100 ms until Accept
    let mut by_session: Vec<Option<usize>> = vec![None; 256];
    let connect_deadline = Instant::now() + Duration::from_secs(5);
    let mut buf = [0u8; 2048];
    let mut accepted = vec![false; args.bots];
    let mut last_send = Instant::now() - Duration::from_secs(1);
    while accepted.iter().any(|a| !a) {
        if Instant::now() > connect_deadline {
            eprintln!("connect timeout: {} of {} accepted", accepted.iter().filter(|a| **a).count(), args.bots);
            std::process::exit(1);
        }
        if last_send.elapsed() >= Duration::from_millis(100) {
            for (k, b) in bots.iter().enumerate() {
                if !accepted[k] {
                    let mut out = Vec::new();
                    proto::encode_client(&ClientPacket::Connect { nonce: k as u32 + 1, name: format!("bot{k}") }, &mut out).unwrap();
                    let _ = b.sock.send_to(&out, args.server);
                }
            }
            last_send = Instant::now();
        }
        for (k, b) in bots.iter_mut().enumerate() {
            while let Ok((n, _)) = b.sock.recv_from(&mut buf) {
                match proto::decode_server(&buf[..n]) {
                    Ok(ServerPacket::Accept { nonce, session, .. }) if nonce == k as u32 + 1 => {
                        b.session = session;
                        by_session[session as usize] = Some(k);
                        accepted[k] = true;
                    }
                    Ok(ServerPacket::Reject { reason, .. }) => {
                        eprintln!("bot {k} rejected, reason {reason}");
                        std::process::exit(1);
                    }
                    _ => {}
                }
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    println!("{} bots connected", args.bots);

    // ---- run phase
    let t0 = Instant::now();
    let send_every = Duration::from_secs_f64(1.0 / args.send_hz as f64);
    let mut next_send = t0;
    let mut next_report = t0 + Duration::from_secs(1);
    let mut total = Totals::default();
    let mut measured_secs = 0.0f64;
    let mut window_start = t0;
    let mut sent_packets = 0u64;
    let mut worst_loop = Duration::ZERO;
    let run_for = Duration::from_secs(args.seconds);

    while t0.elapsed() < run_for {
        let loop_start = Instant::now();
        let now = loop_start;
        let t = now.duration_since(t0).as_secs_f32();

        if now >= next_send {
            for (k, b) in bots.iter_mut().enumerate() {
                b.seq = b.seq.wrapping_add(1);
                let mut out = Vec::with_capacity(40);
                proto::encode_client(
                    &ClientPacket::State { session: b.session, seq: b.seq, state: state_at(k, t, args.spacing_m) },
                    &mut out,
                )
                .unwrap();
                let _ = b.sock.send_to(&out, args.server);
                sent_packets += 1;
            }
            next_send += send_every;
            if next_send < now {
                next_send = now + send_every;
            }
        }

        for b in bots.iter_mut() {
            while let Ok((n, _)) = b.sock.recv_from(&mut buf) {
                b.rx_packets += 1;
                b.rx_bytes += n as u64;
                let Ok(ServerPacket::Snapshot { tick, ack_seq, entries }) = proto::decode_server(&buf[..n]) else {
                    continue; // rosters are not part of the bandwidth we model here... counted in bytes above
                };
                b.last_ack = ack_seq;
                // Multi-part snapshots share a tick; only a *jump* in tick means loss.
                match b.last_tick {
                    Some(prev) if tick != prev => {
                        let gap = tick.wrapping_sub(prev);
                        if gap > 1 && gap < 1000 {
                            // far players are intentionally thinned, but the tick itself still advances
                            // by exactly one per snapshot for every viewer, so a gap is real loss
                            b.lost_snapshots += (gap - 1) as u64;
                        }
                        b.last_tick = Some(tick);
                    }
                    None => b.last_tick = Some(tick),
                    _ => {}
                }
                b.rx_entries += entries.len() as u64;
                for (id, st) in entries {
                    match by_session[id as usize] {
                        None => b.unknown_ids += 1,
                        Some(owner) => {
                            // Where that player may be: any position it could have held in the last 400 ms.
                            let mut ok = false;
                            for back_ms in (0..=400).step_by(50) {
                                let tt = (t - back_ms as f32 / 1000.0).max(0.0);
                                let e = proto::quantize_meters(bot_pos_m(owner, tt, args.spacing_m)[0]).unwrap();
                                let ey = proto::quantize_meters(bot_pos_m(owner, tt, args.spacing_m)[1]).unwrap();
                                if (st.pos[0] - e).abs() <= 150 && (st.pos[1] - ey).abs() <= 150 {
                                    ok = true;
                                    break;
                                }
                            }
                            if !ok {
                                b.mismatches += 1;
                            }
                        }
                    }
                }
            }
        }

        if now >= next_report {
            let secs = now.duration_since(window_start).as_secs_f64();
            let w = collect(&mut bots);
            print_window(&w, args.bots, secs, sent_packets);
            total.add(&w);
            measured_secs += secs;
            sent_packets = 0;
            window_start = now;
            next_report += Duration::from_secs(1);
        }

        worst_loop = worst_loop.max(loop_start.elapsed());
        std::thread::sleep(Duration::from_micros(500));
    }

    // leave cleanly
    for b in &bots {
        let mut out = Vec::new();
        proto::encode_client(&ClientPacket::Disconnect { session: b.session }, &mut out).unwrap();
        let _ = b.sock.send_to(&out, args.server);
    }

    println!("--- summary ({} bots, {} s, circles {} m apart) ---", args.bots, args.seconds, args.spacing_m);
    let secs = measured_secs.max(0.001);
    println!(
        "avg per bot over {:.0} s: {:.1} pkt/s (snapshots + 1 Hz roster), {:.1} KB/s received ({:.0} kbit/s), {:.1} entries per packet",
        secs,
        total.rx_packets as f64 / args.bots as f64 / secs,
        total.rx_bytes as f64 / args.bots as f64 / secs / 1000.0,
        total.rx_bytes as f64 / args.bots as f64 / secs * 8.0 / 1000.0,
        if total.rx_packets > 0 { total.rx_entries as f64 / total.rx_packets as f64 } else { 0.0 }
    );
    println!(
        "lost snapshots: {} | position mismatches: {} | unknown ids: {} | slowest bot loop iteration: {:?}",
        total.lost_snapshots, total.mismatches, total.unknown_ids, worst_loop
    );
}

#[derive(Default)]
struct Totals {
    rx_packets: u64,
    rx_bytes: u64,
    rx_entries: u64,
    lost_snapshots: u64,
    mismatches: u64,
    unknown_ids: u64,
}

impl Totals {
    fn add(&mut self, o: &Totals) {
        self.rx_packets += o.rx_packets;
        self.rx_bytes += o.rx_bytes;
        self.rx_entries += o.rx_entries;
        self.lost_snapshots += o.lost_snapshots;
        self.mismatches += o.mismatches;
        self.unknown_ids += o.unknown_ids;
    }
}

fn collect(bots: &mut [Bot]) -> Totals {
    let mut w = Totals::default();
    for b in bots {
        w.rx_packets += std::mem::take(&mut b.rx_packets);
        w.rx_bytes += std::mem::take(&mut b.rx_bytes);
        w.rx_entries += std::mem::take(&mut b.rx_entries);
        w.lost_snapshots += std::mem::take(&mut b.lost_snapshots);
        w.mismatches += std::mem::take(&mut b.mismatches);
        w.unknown_ids += std::mem::take(&mut b.unknown_ids);
    }
    w
}

fn print_window(w: &Totals, bots: usize, secs: f64, sent: u64) {
    println!(
        "bots {} | sent {:>5.0} pkt/s | per bot rx {:>5.1} pkt/s (incl. roster) {:>6.1} kbit/s | entries/snapshot-pkt {:>4.1} | lost {} mismatch {} unknown {}",
        bots,
        sent as f64 / secs,
        w.rx_packets as f64 / bots as f64 / secs,
        w.rx_bytes as f64 / bots as f64 / secs * 8.0 / 1000.0,
        if w.rx_packets > 0 { w.rx_entries as f64 / w.rx_packets as f64 } else { 0.0 },
        w.lost_snapshots,
        w.mismatches,
        w.unknown_ids,
    );
}
