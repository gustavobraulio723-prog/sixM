//! Teste sem jogo do OneSync: N bots (o cliente de verdade: `lv::Session` + `onesync.rs`) contra um
//! `leonida-server` com `"onesync": true`. Mede banda e confere se cada bot vê os carros certos.
//!
//! Uso: cargo run --release -p sixm-client --example onesync_bots -- [--server 127.0.0.1:30120] [--bots 64]
//!        [--secs 36] [--radius 300] [--hyst 20] [--leave 8]
//!
//! Roteiro: os bots ficam em grupos de 8, grupos a 400 m um do outro (o culling separa os grupos).
//! Cada bot anda em círculo (8 m/s, raio 20 m).
//!  1º terço: cada bot dirige o próprio carro (Create + estado a 20 Hz).
//!  2º terço: todos descem; o carro fica estacionado (batimento de 1 s); o bot volta a andar a pé.
//!  3º terço: `--leave` bots saem; os carros deles têm que continuar existindo e mudar de dono.
//! A cada segundo (depois do aquecimento) cada bot é comparado com a verdade: carros dentro de
//! radius-10 m têm que estar na visão dele; além de radius+hyst+10 m não podem estar; erro de posição.

use sixm_client::estado::{Carro, Ext};
use sixm_client::link::Link;
use sixm_client::lv::{Credentials, Session};
use sixm_client::onesync;
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

struct Bot {
    s: Option<Session>,
    center: [f32; 2],
    phase0: f32,
    pos: [f32; 3],
    car: Option<[f32; 3]>,
    car_id: Option<u16>,
}

fn arg(name: &str, def: &str) -> String {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned().unwrap_or_else(|| def.to_string())
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn main() {
    let server: SocketAddr = arg("--server", "127.0.0.1:30120").parse().expect("--server");
    let n: usize = arg("--bots", "64").parse().unwrap();
    let secs: f32 = arg("--secs", "36").parse().unwrap();
    let radius: f32 = arg("--radius", "300").parse().unwrap();
    let hyst: f32 = arg("--hyst", "20").parse().unwrap();
    let leave: usize = arg("--leave", "8").parse().unwrap();
    let spacing: f32 = arg("--spacing", "400").parse().unwrap();
    onesync::publish(onesync::Config { ligado: true, ocupados: false });

    let mut bots: Vec<Bot> = Vec::new();
    for i in 0..n {
        let g = i / 8;
        let center = [(g % 4) as f32 * spacing + (i % 8) as f32 * 2.0, (g / 4) as f32 * spacing];
        let s = Session::connect(server, &format!("bot{i}"), &Credentials::default(), Duration::from_secs(5)).expect("connect");
        bots.push(Bot { s: Some(s), center, phase0: i as f32 * 0.7, pos: [0.0; 3], car: None, car_id: None });
    }
    println!("{n} bots conectados em {server}");

    let start = Instant::now();
    let step = Duration::from_millis(50); // 20 Hz, como o cliente no jogo
    let t1 = secs / 3.0;
    let t2 = 2.0 * secs / 3.0;
    let warm = 3.0;
    let mut next = start;
    let mut next_check = start + Duration::from_secs_f32(warm);
    let mut base_bytes: Option<(Instant, Vec<(u64, u64, u64)>)> = None;
    let (mut expected, mut present, mut extra, mut checks) = (0u64, 0u64, 0u64, 0u64);
    let mut errs: Vec<f32> = Vec::new();
    let mut left_ids: Vec<u16> = Vec::new();
    let mut left_players: Vec<u16> = Vec::new();
    let mut left_done = false;
    let mut net_ids_seen = 0usize;
    loop {
        let t = start.elapsed().as_secs_f32();
        if t >= secs {
            break;
        }
        // 3º terço: alguns saem
        if t >= t2 && !left_done {
            left_done = true;
            for b in bots.iter_mut().step_by((n / leave.max(1)).max(1)).take(leave) {
                if let Some(id) = b.car_id {
                    left_ids.push(id);
                }
                if let Some(mut s) = b.s.take() {
                    left_players.push(s.id);
                    s.close();
                }
            }
            println!("t={t:.1}s: {} bots sairam; carros deles: {:?}", left_players.len(), left_ids);
        }
        for b in bots.iter_mut() {
            let Some(s) = b.s.as_mut() else { continue };
            let a = b.phase0 + t * 8.0 / 20.0;
            let prev = b.pos;
            b.pos = [b.center[0] + a.cos() * 20.0, b.center[1] + a.sin() * 20.0, 10.0];
            let vel = [(b.pos[0] - prev[0]) * 20.0, (b.pos[1] - prev[1]) * 20.0, 0.0];
            let ext = if t < t1 {
                b.car = Some(b.pos);
                Ext { corpo: 0, carro: Some(Carro { modelo: 0x1234_5678, assento: -1, motorista: true, pos: b.pos, rot: [0.0, 0.0, a], vel, estado: None }) }
            } else {
                Ext::default()
            };
            s.set_ext(&ext);
            s.send_position([b.pos[0] as f64, b.pos[1] as f64, b.pos[2] as f64], [vel[0] as f64, vel[1] as f64, 0.0], Some(0.0));
            let ev = s.poll();
            if let Some(id) = s.onesync().and_then(|o| o.driving()) {
                b.car_id = Some(id);
            }
            if let Some(c) = ev.chat.iter().find(|c| c.contains("recusou")) {
                println!("{c}");
            }
        }
        if base_bytes.is_none() && t >= warm {
            base_bytes = Some((Instant::now(), bots.iter().map(|b| b.s.as_ref().map_or((0, 0, 0), |s| (s.rx_bytes, s.tx_bytes, s.onesync().unwrap().stats.sync_bytes))).collect()));
        }
        // correção
        if Instant::now() >= next_check {
            next_check += Duration::from_secs(1);
            let truth: BTreeMap<u16, [f32; 3]> = bots.iter().filter_map(|b| Some((b.car_id?, b.car?))).collect();
            net_ids_seen = net_ids_seen.max(truth.len());
            for b in bots.iter() {
                let Some(s) = b.s.as_ref() else { continue };
                let view = &s.onesync().unwrap().ents;
                checks += 1;
                for (id, p) in &truth {
                    if Some(*id) == b.car_id {
                        continue;
                    }
                    let d = dist(b.pos, *p);
                    let have = view.get(id);
                    if d <= radius - 10.0 {
                        expected += 1;
                        if let Some(e) = have {
                            present += 1;
                            errs.push(dist(e.state().pos_m(), *p));
                        }
                    } else if d > radius + hyst + 10.0 && have.is_some() {
                        extra += 1;
                    }
                }
            }
        }
        next += step;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
    }
    // banda: só dos bots que ficaram até o fim
    let (b0, bt) = base_bytes.expect("aquecimento");
    let el = b0.elapsed().as_secs_f64();
    let mut down: Vec<f64> = Vec::new();
    let mut up: Vec<f64> = Vec::new();
    let mut syncd: Vec<f64> = Vec::new();
    for (b, (rx0, tx0, sy0)) in bots.iter().zip(bt) {
        let Some(s) = b.s.as_ref() else { continue };
        down.push((s.rx_bytes - rx0) as f64 / el);
        up.push((s.tx_bytes - tx0) as f64 / el);
        syncd.push((s.onesync().unwrap().stats.sync_bytes - sy0) as f64 / el);
    }
    let avg = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let max = |v: &Vec<f64>| v.iter().cloned().fold(0.0, f64::max);
    errs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f32| errs.get(((errs.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(0.0);
    // migração: carros de quem saiu continuam na visão de quem está perto, com outro dono
    let mut migrated_ok = 0;
    let mut migrated_seen = 0;
    for id in &left_ids {
        let mut seen = false;
        let mut ok = false;
        for b in bots.iter() {
            let Some(s) = b.s.as_ref() else { continue };
            if let Some(e) = s.onesync().unwrap().ents.get(id) {
                seen = true;
                if !left_players.contains(&e.owner) && e.owner != onesync::NO_OWNER {
                    ok = true;
                }
            }
        }
        migrated_seen += seen as usize;
        migrated_ok += ok as usize;
    }
    let stats: Vec<_> = bots.iter().filter_map(|b| b.s.as_ref()).map(|s| s.onesync().unwrap().stats.clone()).collect();
    let missing_base: u64 = stats.iter().map(|s| s.missing_base).sum();
    let denied: u64 = stats.iter().map(|s| s.denied).sum();
    println!("--- OneSync, {n} bots, {secs:.0} s, raio {radius} m ---");
    println!("carros em rede: {net_ids_seen} (1 por bot)");
    println!(
        "banda por bot (que ficou ate o fim): desce media {:.0} B/s, max {:.0} B/s | sobe media {:.0} B/s, max {:.0} B/s | so Sync desce media {:.0} B/s, max {:.0} B/s",
        avg(&down), max(&down), avg(&up), max(&up), avg(&syncd), max(&syncd)
    );
    println!("servidor manda no total ~{:.1} KB/s", down.iter().sum::<f64>() / 1024.0);
    println!(
        "correcao: {checks} conferencias; dentro do raio esperados {expected}, presentes {present} ({:.2}%); fora do raio e ainda visiveis {extra}",
        if expected > 0 { present as f64 * 100.0 / expected as f64 } else { 100.0 }
    );
    println!("erro de posicao (m): media {:.2}, p50 {:.2}, p95 {:.2}, max {:.2} (amostras {})", errs.iter().sum::<f32>() / errs.len().max(1) as f32, p(0.5), p(0.95), p(1.0), errs.len());
    println!("migracao: {} carros de bots que sairam; vistos depois {}; com dono novo {}", left_ids.len(), migrated_seen, migrated_ok);
    println!("deltas sem base no cliente: {missing_base}; creates recusados: {denied}");
    let ok = expected > 0
        && present * 1000 >= expected * 995
        && extra == 0
        && missing_base == 0
        && denied == 0
        && net_ids_seen == n
        && migrated_ok == left_ids.len()
        && p(0.95) < 3.0;
    println!("{}", if ok { "RESULTADO: OK" } else { "RESULTADO: FALHOU" });
    for b in bots.iter_mut() {
        if let Some(s) = b.s.as_mut() {
            s.close();
        }
    }
    std::process::exit(if ok { 0 } else { 1 });
}
