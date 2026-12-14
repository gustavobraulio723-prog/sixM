//! Vehicle messages. Same header as the player packets (magic, version, kind) but their own
//! kind numbers (40..63), so `decode_client`/`decode_server` answer `UnknownKind` for them and a
//! receiver tries `decode_vehicle_client`/`decode_vehicle_server` next.
//!
//! The model is an opaque 64-bit value chosen by the game adapter (a model hash in the game);
//! the protocol does not check it. Rotation is three angles (yaw, pitch, roll) in u16 turns,
//! like the player yaw. Which game axis each angle is depends on the adapter.

use crate::{DecodeError, EncodeError, MAGIC, VERSION};

const K_VEH_SPAWN_REQ: u8 = 40;
const K_VEH_STATE: u8 = 41;
const K_VEH_ENTER: u8 = 42;
const K_VEH_EXIT: u8 = 43;
const K_VEH_DELETE_REQ: u8 = 44;

const K_VEH_SPAWNED: u8 = 48;
const K_VEH_SNAPSHOT: u8 = 49;
const K_VEH_OCCUPANTS: u8 = 50;
const K_VEH_REMOVED: u8 = 51;
const K_VEH_DENIED: u8 = 52;

/// Seats per vehicle carried on the wire. Seat 0 is the driver.
pub const MAX_SEATS: usize = 8;
/// Marks an empty seat / no controller.
pub const NOBODY: u8 = 0xFF;
pub const DRIVER_SEAT: u8 = 0;

/// Encoded size of one VehicleState.
pub const VEH_STATE_SIZE: usize = 12 + 6 + 6 + 2;
const VEH_ENTRY_SIZE: usize = 2 + VEH_STATE_SIZE;
const VEH_SNAPSHOT_FIXED: usize = 4 + 4 + 1;
pub const MAX_VEH_SNAPSHOT_ENTRIES: usize = (crate::MAX_PACKET - VEH_SNAPSHOT_FIXED) / VEH_ENTRY_SIZE;

/// Why the server said no.
pub mod deny {
    pub const LIMIT_PER_PLAYER: u8 = 1;
    pub const LIMIT_SERVER: u8 = 2;
    pub const TOO_FAR: u8 = 3;
    pub const NO_SUCH_VEHICLE: u8 = 4;
    pub const SEAT_TAKEN: u8 = 5;
    pub const BAD_SEAT: u8 = 6;
    pub const NOT_ALLOWED: u8 = 7;
    pub const NO_POSITION: u8 = 8;
    pub const IMPLAUSIBLE: u8 = 9;
}

/// Why a vehicle went away.
pub mod removed {
    pub const DELETED_BY_OWNER: u8 = 1;
    pub const OWNER_LEFT: u8 = 2;
    pub const ABANDONED: u8 = 3;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehicleState {
    /// Centimetres, game coordinate system.
    pub pos: [i32; 3],
    /// Yaw, pitch, roll as u16 turns (0..65535 = 0..360 degrees).
    pub rot: [u16; 3],
    /// 1/16 m/s units.
    pub vel: [i16; 3],
    /// Adapter-defined (lights, siren, engine...). Opaque.
    pub flags: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VehicleClientMsg {
    /// Ask the server to create a vehicle. `req` is echoed back so the client can match replies.
    SpawnRequest { session: u8, req: u16, model: u64, pos: [i32; 3], yaw: u16 },
    /// Only accepted from the vehicle's current controller.
    State { session: u8, vehicle: u16, seq: u16, state: VehicleState },
    Enter { session: u8, vehicle: u16, seat: u8 },
    Exit { session: u8, vehicle: u16 },
    DeleteRequest { session: u8, vehicle: u16 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VehicleServerMsg {
    /// A vehicle exists. Sent to everybody when it is made and again to late joiners.
    Spawned { vehicle: u16, owner: u8, req: u16, model: u64, state: VehicleState },
    Snapshot { tick: u32, entries: Vec<(u16, VehicleState)> },
    /// Who sits where and who sends this vehicle's state. `NOBODY` for empty.
    Occupants { vehicle: u16, owner: u8, controller: u8, seats: [u8; MAX_SEATS] },
    Removed { vehicle: u16, reason: u8 },
    /// `req` for a refused spawn, otherwise the vehicle id.
    Denied { what: u16, reason: u8 },
}

fn header(out: &mut Vec<u8>, kind: u8) {
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.push(VERSION);
    out.push(kind);
}

fn put_pos(out: &mut Vec<u8>, p: &[i32; 3]) {
    for c in p {
        out.extend_from_slice(&c.to_le_bytes());
    }
}

fn put_state(out: &mut Vec<u8>, s: &VehicleState) {
    put_pos(out, &s.pos);
    for r in s.rot {
        out.extend_from_slice(&r.to_le_bytes());
    }
    for v in s.vel {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&s.flags.to_le_bytes());
}

pub fn encode_vehicle_client(m: &VehicleClientMsg, out: &mut Vec<u8>) {
    match m {
        VehicleClientMsg::SpawnRequest { session, req, model, pos, yaw } => {
            header(out, K_VEH_SPAWN_REQ);
            out.push(*session);
            out.extend_from_slice(&req.to_le_bytes());
            out.extend_from_slice(&model.to_le_bytes());
            put_pos(out, pos);
            out.extend_from_slice(&yaw.to_le_bytes());
        }
        VehicleClientMsg::State { session, vehicle, seq, state } => {
            header(out, K_VEH_STATE);
            out.push(*session);
            out.extend_from_slice(&vehicle.to_le_bytes());
            out.extend_from_slice(&seq.to_le_bytes());
            put_state(out, state);
        }
        VehicleClientMsg::Enter { session, vehicle, seat } => {
            header(out, K_VEH_ENTER);
            out.push(*session);
            out.extend_from_slice(&vehicle.to_le_bytes());
            out.push(*seat);
        }
        VehicleClientMsg::Exit { session, vehicle } => {
            header(out, K_VEH_EXIT);
            out.push(*session);
            out.extend_from_slice(&vehicle.to_le_bytes());
        }
        VehicleClientMsg::DeleteRequest { session, vehicle } => {
            header(out, K_VEH_DELETE_REQ);
            out.push(*session);
            out.extend_from_slice(&vehicle.to_le_bytes());
        }
    }
}

pub fn encode_vehicle_server(m: &VehicleServerMsg, out: &mut Vec<u8>) -> Result<(), EncodeError> {
    match m {
        VehicleServerMsg::Spawned { vehicle, owner, req, model, state } => {
            header(out, K_VEH_SPAWNED);
            out.extend_from_slice(&vehicle.to_le_bytes());
            out.push(*owner);
            out.extend_from_slice(&req.to_le_bytes());
            out.extend_from_slice(&model.to_le_bytes());
            put_state(out, state);
        }
        VehicleServerMsg::Snapshot { tick, entries } => {
            if entries.len() > MAX_VEH_SNAPSHOT_ENTRIES {
                return Err(EncodeError::TooLarge);
            }
            header(out, K_VEH_SNAPSHOT);
            out.extend_from_slice(&tick.to_le_bytes());
            out.push(entries.len() as u8);
            for (id, s) in entries {
                out.extend_from_slice(&id.to_le_bytes());
                put_state(out, s);
            }
        }
        VehicleServerMsg::Occupants { vehicle, owner, controller, seats } => {
            header(out, K_VEH_OCCUPANTS);
            out.extend_from_slice(&vehicle.to_le_bytes());
            out.push(*owner);
            out.push(*controller);
            out.extend_from_slice(seats);
        }
        VehicleServerMsg::Removed { vehicle, reason } => {
            header(out, K_VEH_REMOVED);
            out.extend_from_slice(&vehicle.to_le_bytes());
            out.push(*reason);
        }
        VehicleServerMsg::Denied { what, reason } => {
            header(out, K_VEH_DENIED);
            out.extend_from_slice(&what.to_le_bytes());
            out.push(*reason);
        }
    }
    Ok(())
}

struct R<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.p.checked_add(n).ok_or(DecodeError::TooShort)?;
        let s = self.b.get(self.p..end).ok_or(DecodeError::TooShort)?;
        self.p = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i16(&mut self) -> Result<i16, DecodeError> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, DecodeError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn pos(&mut self) -> Result<[i32; 3], DecodeError> {
        Ok([self.i32()?, self.i32()?, self.i32()?])
    }
    fn state(&mut self) -> Result<VehicleState, DecodeError> {
        let pos = self.pos()?;
        let rot = [self.u16()?, self.u16()?, self.u16()?];
        let vel = [self.i16()?, self.i16()?, self.i16()?];
        let flags = self.u16()?;
        Ok(VehicleState { pos, rot, vel, flags })
    }
    fn finish(&self) -> Result<(), DecodeError> {
        if self.p == self.b.len() { Ok(()) } else { Err(DecodeError::BadLength) }
    }
}

fn open(b: &[u8]) -> Result<(u8, R<'_>), DecodeError> {
    let mut r = R { b, p: 0 };
    if r.u16()? != MAGIC {
        return Err(DecodeError::BadMagic);
    }
    let v = r.u8()?;
    if v != VERSION {
        return Err(DecodeError::BadVersion(v));
    }
    let k = r.u8()?;
    Ok((k, r))
}

pub fn decode_vehicle_client(b: &[u8]) -> Result<VehicleClientMsg, DecodeError> {
    let (k, mut r) = open(b)?;
    let m = match k {
        K_VEH_SPAWN_REQ => VehicleClientMsg::SpawnRequest {
            session: r.u8()?,
            req: r.u16()?,
            model: r.u64()?,
            pos: r.pos()?,
            yaw: r.u16()?,
        },
        K_VEH_STATE => {
            VehicleClientMsg::State { session: r.u8()?, vehicle: r.u16()?, seq: r.u16()?, state: r.state()? }
        }
        K_VEH_ENTER => VehicleClientMsg::Enter { session: r.u8()?, vehicle: r.u16()?, seat: r.u8()? },
        K_VEH_EXIT => VehicleClientMsg::Exit { session: r.u8()?, vehicle: r.u16()? },
        K_VEH_DELETE_REQ => VehicleClientMsg::DeleteRequest { session: r.u8()?, vehicle: r.u16()? },
        k => return Err(DecodeError::UnknownKind(k)),
    };
    r.finish()?;
    Ok(m)
}

pub fn decode_vehicle_server(b: &[u8]) -> Result<VehicleServerMsg, DecodeError> {
    let (k, mut r) = open(b)?;
    let m = match k {
        K_VEH_SPAWNED => VehicleServerMsg::Spawned {
            vehicle: r.u16()?,
            owner: r.u8()?,
            req: r.u16()?,
            model: r.u64()?,
            state: r.state()?,
        },
        K_VEH_SNAPSHOT => {
            let tick = r.u32()?;
            let n = r.u8()? as usize;
            if b.len() - r.p != n * VEH_ENTRY_SIZE {
                return Err(DecodeError::BadLength);
            }
            let mut entries = Vec::with_capacity(n);
            for _ in 0..n {
                entries.push((r.u16()?, r.state()?));
            }
            VehicleServerMsg::Snapshot { tick, entries }
        }
        K_VEH_OCCUPANTS => {
            let vehicle = r.u16()?;
            let owner = r.u8()?;
            let controller = r.u8()?;
            let seats: [u8; MAX_SEATS] = r.take(MAX_SEATS)?.try_into().unwrap();
            VehicleServerMsg::Occupants { vehicle, owner, controller, seats }
        }
        K_VEH_REMOVED => VehicleServerMsg::Removed { vehicle: r.u16()?, reason: r.u8()? },
        K_VEH_DENIED => VehicleServerMsg::Denied { what: r.u16()?, reason: r.u8()? },
        k => return Err(DecodeError::UnknownKind(k)),
    };
    r.finish()?;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode_client, decode_server, MAX_PACKET};

    fn st() -> VehicleState {
        VehicleState { pos: [-5, 123_456, 7_000_000], rot: [1, 32768, 65535], vel: [-300, 0, 12], flags: 0xA5 }
    }

    #[test]
    fn client_roundtrip() {
        for m in [
            VehicleClientMsg::SpawnRequest { session: 3, req: 9, model: 0xDEAD_BEEF_0123_4567, pos: [1, -2, 3], yaw: 1000 },
            VehicleClientMsg::State { session: 1, vehicle: 700, seq: 65535, state: st() },
            VehicleClientMsg::Enter { session: 2, vehicle: 5, seat: 0 },
            VehicleClientMsg::Exit { session: 2, vehicle: 5 },
            VehicleClientMsg::DeleteRequest { session: 2, vehicle: 5 },
        ] {
            let mut b = Vec::new();
            encode_vehicle_client(&m, &mut b);
            assert_eq!(decode_vehicle_client(&b).unwrap(), m);
            // The player decoder must not mistake it for one of its own packets.
            assert!(matches!(decode_client(&b), Err(DecodeError::UnknownKind(_))));
            for n in 0..b.len() {
                assert!(decode_vehicle_client(&b[..n]).is_err());
            }
            b.push(0);
            assert_eq!(decode_vehicle_client(&b), Err(DecodeError::BadLength));
        }
    }

    #[test]
    fn server_roundtrip() {
        for m in [
            VehicleServerMsg::Spawned { vehicle: 1, owner: 4, req: 2, model: 77, state: st() },
            VehicleServerMsg::Snapshot { tick: 99, entries: vec![(1, st()), (65535, VehicleState::default())] },
            VehicleServerMsg::Snapshot { tick: 0, entries: vec![] },
            VehicleServerMsg::Occupants { vehicle: 3, owner: 1, controller: NOBODY, seats: [1, NOBODY, 2, NOBODY, NOBODY, NOBODY, NOBODY, 9] },
            VehicleServerMsg::Removed { vehicle: 3, reason: removed::OWNER_LEFT },
            VehicleServerMsg::Denied { what: 3, reason: deny::SEAT_TAKEN },
        ] {
            let mut b = Vec::new();
            encode_vehicle_server(&m, &mut b).unwrap();
            assert_eq!(decode_vehicle_server(&b).unwrap(), m);
            assert!(matches!(decode_server(&b), Err(DecodeError::UnknownKind(_))));
            for n in 0..b.len() {
                assert!(decode_vehicle_server(&b[..n]).is_err());
            }
        }
    }

    #[test]
    fn snapshot_fits_and_count_checked() {
        let full = vec![(1u16, st()); MAX_VEH_SNAPSHOT_ENTRIES];
        let mut b = Vec::new();
        encode_vehicle_server(&VehicleServerMsg::Snapshot { tick: 1, entries: full.clone() }, &mut b).unwrap();
        assert!(b.len() <= MAX_PACKET);
        let mut over = full;
        over.push((2, st()));
        assert_eq!(
            encode_vehicle_server(&VehicleServerMsg::Snapshot { tick: 1, entries: over }, &mut Vec::new()),
            Err(EncodeError::TooLarge)
        );
        let mut b = Vec::new();
        encode_vehicle_server(&VehicleServerMsg::Snapshot { tick: 1, entries: vec![(1, st())] }, &mut b).unwrap();
        b[8] = 3;
        assert_eq!(decode_vehicle_server(&b), Err(DecodeError::BadLength));
    }

    #[test]
    fn player_packets_are_unknown_here() {
        let mut b = Vec::new();
        crate::encode_client(&crate::ClientPacket::Disconnect { session: 1 }, &mut b).unwrap();
        assert!(matches!(decode_vehicle_client(&b), Err(DecodeError::UnknownKind(_))));
    }
}
