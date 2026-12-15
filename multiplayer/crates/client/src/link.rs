//! One interface over the two server protocols the client can speak:
//! `lv` (the `online/` server of this repository) and `sixm` (the Rust test server).

use crate::{lv, net};
use sixm_proto::ServerPacket;
use std::io;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Lv,
    Sixm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Remote {
    pub id: u16,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    /// Player name; for a world entity (`kind` != 0) the server puts the model name here.
    pub name: String,
    /// `lv` entity kind (4 high bits of the flags): 0 player, 1 vehicle, 2 object, 3 ped. Always 0 for `sixm`.
    pub kind: u8,
    /// Heading in degrees as the server sent it (`lv`); 0 for `sixm`.
    pub heading_deg: f32,
    /// Vehicle/seat/body state the player sent (`lv` extension, `estado.rs`); None when absent.
    pub ext: Option<crate::estado::Ext>,
}

/// Splits a snapshot into players and server vehicles. Objects and server peds are dropped (nothing
/// in the client draws them; before this they were taken for players and got a puppet).
pub fn split_world(remotes: Vec<Remote>) -> (Vec<Remote>, Vec<Remote>) {
    let (players, rest): (Vec<Remote>, Vec<Remote>) = remotes.into_iter().partition(|r| r.kind == 0);
    (players, rest.into_iter().filter(|r| r.kind == 1).collect())
}

#[derive(Default)]
pub struct Events {
    /// The other players currently visible, when a new snapshot arrived.
    pub remotes: Option<Vec<Remote>>,
    pub chat: Vec<String>,
    /// Reliable server events (name, JSON array of arguments), each delivered once. `lv` only.
    pub server_events: Vec<(String, String)>,
    /// Health/armour/weapon the server holds, per player id (ours included). `lv` only.
    pub vitals: Vec<(u16, crate::combat::Vitals)>,
    /// Account replies (op, JSON). `lv` only.
    pub account: Vec<(u8, String)>,
    /// Voice packets from players in range. `lv` only.
    pub voice: Vec<crate::lv::Voice>,
}

pub trait Link {
    fn send_position(&mut self, pos: [f64; 3], vel: [f64; 3], heading_deg: Option<f32>);
    /// Vehicle/seat/body state sent with every following position (`lv` only; others ignore it).
    fn set_ext(&mut self, _ext: &crate::estado::Ext) {}
    fn poll(&mut self) -> Events;
    /// Queues a chat line (a leading `/` runs a server command). False when this protocol has no chat.
    fn send_chat(&mut self, text: &str) -> bool;
    /// Combat exists only in the `lv` protocol; the others ignore these.
    fn send_loadout(&mut self, _loadout: &crate::combat::Loadout) {}
    /// Account request (`lv::account_op`). False when this protocol has no accounts.
    fn send_account(&mut self, _op: u8, _json: &str) -> bool {
        false
    }
    /// Script event to the server (`TriggerServerEvent`). False when this protocol has none.
    fn send_event(&mut self, _name: &str, _args_json: &str) -> bool {
        false
    }
    /// 20 ms of our voice (Opus). False when this protocol has no voice.
    fn send_voice(&mut self, _seq: u16, _range_m: u8, _opus: &[u8]) -> bool {
        false
    }
    /// Returns the shot's sequence number when it was sent.
    fn send_shot(&mut self, _shot: &crate::combat::Shot) -> Option<u16> {
        None
    }
    /// Our player id on the server, when the protocol has 16-bit ids.
    fn my_id(&self) -> Option<u16> {
        None
    }
    fn last_rx(&self) -> Instant;
    /// Set when the server said goodbye (kick, shutdown).
    fn closed(&self) -> Option<&str>;
    fn label(&self) -> String;
    fn close(&mut self);
}

pub fn connect(protocol: Protocol, server: SocketAddr, name: &str, creds: &lv::Credentials, timeout: Duration) -> io::Result<Box<dyn Link>> {
    Ok(match protocol {
        Protocol::Lv => Box::new(lv::Session::connect(server, name, creds, timeout)?),
        Protocol::Sixm => Box::new(SixmLink { session: net::Session::connect(server, name, timeout)?, names: Vec::new() }),
    })
}

struct SixmLink {
    session: net::Session,
    names: Vec<(u8, String)>,
}

impl Link for SixmLink {
    fn send_position(&mut self, pos: [f64; 3], vel: [f64; 3], heading_deg: Option<f32>) {
        // make_state derives velocity from a previous position; feed it one that gives `vel` back.
        let prev = ([pos[0] - vel[0], pos[1] - vel[1], pos[2] - vel[2]], 1.0);
        if let Some(state) = net::make_state_with_heading(pos, Some(prev), heading_deg) {
            self.session.send_state(state);
        }
    }

    fn poll(&mut self) -> Events {
        let mut events = Events::default();
        for packet in self.session.poll() {
            match packet {
                ServerPacket::Roster { entries } => self.names = entries,
                ServerPacket::Snapshot { entries, .. } => {
                    let me = self.session.session;
                    let remotes = entries
                        .iter()
                        .filter(|(id, _)| *id != me)
                        .map(|(id, s)| Remote {
                            id: *id as u16,
                            pos: [
                                sixm_proto::dequantize_cm(s.pos[0]),
                                sixm_proto::dequantize_cm(s.pos[1]),
                                sixm_proto::dequantize_cm(s.pos[2]),
                            ],
                            vel: [
                                sixm_proto::dequantize_velocity(s.vel[0]),
                                sixm_proto::dequantize_velocity(s.vel[1]),
                                sixm_proto::dequantize_velocity(s.vel[2]),
                            ],
                            name: self.names.iter().find(|(n, _)| n == id).map_or_else(String::new, |(_, n)| n.clone()),
                            kind: 0,
                            heading_deg: 0.0,
                            ext: None,
                        })
                        .collect();
                    // Far players arrive every other snapshot; merging is left to the consumer's timeout.
                    events.remotes = Some(remotes);
                }
                _ => {}
            }
        }
        events
    }

    fn send_chat(&mut self, _text: &str) -> bool {
        false // the sixm test protocol has no chat message
    }

    fn last_rx(&self) -> Instant {
        self.session.last_rx
    }

    fn closed(&self) -> Option<&str> {
        None
    }

    fn label(&self) -> String {
        format!("session {} ({} snapshots/s, protocol sixm)", self.session.session, self.session.snapshot_hz)
    }

    fn close(&mut self) {
        self.session.disconnect();
    }
}
/// Game heading in degrees for a body moving with `vel`, or None when it is (almost) standing.
/// Convention measured on build 1.0.2.1: heading 0 faces +y, and the forward vector we read
/// from memory then has atan2(y, x) = 90; counter-clockwise positive is assumed, as in GTA V.
pub fn heading_from_velocity(vel: [f32; 3]) -> Option<f32> {
    let speed = (vel[0] * vel[0] + vel[1] * vel[1]).sqrt();
    if !speed.is_finite() || speed < 0.5 {
        return None;
    }
    Some((vel[1].atan2(vel[0]).to_degrees() - 90.0).rem_euclid(360.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_follows_the_direction_of_travel() {
        assert_eq!(heading_from_velocity([0.0, 0.2, 0.0]), None, "standing");
        assert!((heading_from_velocity([0.0, 3.0, 0.0]).unwrap() - 0.0).abs() < 1e-3, "+y is heading 0");
        assert!((heading_from_velocity([-3.0, 0.0, 0.0]).unwrap() - 90.0).abs() < 1e-3);
        assert!((heading_from_velocity([3.0, 0.0, 9.0]).unwrap() - 270.0).abs() < 1e-3, "vertical speed is ignored");
        assert_eq!(heading_from_velocity([f32::NAN, 1.0, 0.0]), None);
    }
}
