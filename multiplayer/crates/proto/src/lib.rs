//! Wire format and pure helpers for the 6M protocol.
//!
//! This crate knows nothing about any game. Positions are opaque fixed-point
//! integers (centimetres) in whatever coordinate system the game adapter uses;
//! the protocol never assumes which axis is "up". Yaw is degrees mapped to u16.
//! All multi-byte integers are little-endian.

pub mod appearance;

use std::fmt;

pub mod vehicle;
pub mod interp;

pub const MAGIC: u16 = 0x364D; // "M6" little-endian on the wire
pub const VERSION: u8 = 1;
/// Largest datagram we ever send. Stays under a typical 1280-byte IPv6 MTU minus headers.
pub const MAX_PACKET: usize = 1200;
pub const MAX_NAME: usize = 16;

pub const HEADER_SIZE: usize = 4;
/// Encoded size of one PlayerState.
pub const STATE_SIZE: usize = 24;
/// Encoded size of one snapshot entry: session id + state.
pub const ENTRY_SIZE: usize = 1 + STATE_SIZE;
const SNAPSHOT_FIXED: usize = HEADER_SIZE + 4 + 2 + 1;
/// How many entries fit in one snapshot datagram.
pub const MAX_SNAPSHOT_ENTRIES: usize = (MAX_PACKET - SNAPSHOT_FIXED) / ENTRY_SIZE;
/// Roster entries per datagram: worst case is id + len + MAX_NAME bytes each.
pub const MAX_ROSTER_ENTRIES: usize = (MAX_PACKET - HEADER_SIZE - 1) / (2 + MAX_NAME);

pub const POS_UNITS_PER_METER: f32 = 100.0;
/// Plausibility bound on any coordinate: 1000 km in centimetres.
pub const POS_LIMIT_CM: i32 = 100_000_000;
pub const VEL_UNITS_PER_MPS: f32 = 16.0;

const K_CONNECT: u8 = 1;
const K_STATE: u8 = 2;
const K_DISCONNECT: u8 = 3;
const K_ACCEPT: u8 = 16;
const K_REJECT: u8 = 17;
const K_SNAPSHOT: u8 = 18;
const K_ROSTER: u8 = 19;
/// Compressed snapshot: positions as i16 cm relative to a per-packet origin.
const K_SNAPSHOT_Q: u8 = 20;

/// Encoded size of one compressed snapshot entry: id + 3*i16 pos + yaw + 3*i16 vel + flags + anim.
pub const ENTRY_SIZE_Q: usize = 1 + 6 + 2 + 6 + 2 + 2;
const SNAPSHOT_Q_FIXED: usize = HEADER_SIZE + 4 + 2 + 12 + 1;
/// How many compressed entries fit in one datagram.
pub const MAX_SNAPSHOT_ENTRIES_Q: usize = (MAX_PACKET - SNAPSHOT_Q_FIXED) / ENTRY_SIZE_Q;
/// Largest offset from the origin a compressed entry can carry (cm), about 327 m.
pub const Q_RANGE_CM: i32 = i16::MAX as i32;

pub const REJECT_FULL: u8 = 1;
pub const REJECT_BAD_NAME: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerState {
    /// Position in centimetres, game coordinate system.
    pub pos: [i32; 3],
    /// Heading: 0..65535 maps to 0..360 degrees.
    pub yaw: u16,
    /// Velocity in 1/16 m/s units.
    pub vel: [i16; 3],
    /// Adapter-defined bit flags (on foot, in vehicle, aiming...). Opaque to the protocol.
    pub flags: u16,
    /// Adapter-defined animation / action id. Opaque to the protocol.
    pub anim: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientPacket {
    Connect { nonce: u32, name: String },
    State { session: u8, seq: u16, state: PlayerState },
    Disconnect { session: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerPacket {
    Accept { nonce: u32, session: u8, snapshot_hz: u8, max_players: u8 },
    Reject { nonce: u32, reason: u8 },
    Snapshot { tick: u32, ack_seq: u16, entries: Vec<(u8, PlayerState)> },
    Roster { entries: Vec<(u8, String)> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    TooShort,
    BadMagic,
    BadVersion(u8),
    UnknownKind(u8),
    BadLength,
    BadName,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DecodeError {}

#[derive(Debug, PartialEq, Eq)]
pub enum EncodeError {
    TooLarge,
    BadName,
}

// ---------------------------------------------------------------- pure math

/// Meters to centimetres. `None` if not finite or beyond the plausibility bound.
pub fn quantize_meters(m: f32) -> Option<i32> {
    if !m.is_finite() {
        return None;
    }
    let cm = (m * POS_UNITS_PER_METER).round();
    if cm.abs() > POS_LIMIT_CM as f32 {
        return None;
    }
    Some(cm as i32)
}

pub fn dequantize_cm(cm: i32) -> f32 {
    cm as f32 / POS_UNITS_PER_METER
}

/// m/s to 1/16 m/s, saturating at the i16 range. `None` if not finite.
pub fn quantize_velocity(mps: f32) -> Option<i16> {
    if !mps.is_finite() {
        return None;
    }
    Some((mps * VEL_UNITS_PER_MPS).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16)
}

pub fn dequantize_velocity(q: i16) -> f32 {
    q as f32 / VEL_UNITS_PER_MPS
}

/// Degrees (any finite value, wraps) to u16 turns.
pub fn quantize_yaw_deg(deg: f32) -> Option<u16> {
    if !deg.is_finite() {
        return None;
    }
    let turns = deg.rem_euclid(360.0) / 360.0;
    Some(((turns * 65536.0).round() as u32 & 0xFFFF) as u16)
}

pub fn dequantize_yaw_deg(q: u16) -> f32 {
    q as f32 * 360.0 / 65536.0
}

/// Squared distance in cm^2. Cannot overflow for coordinates inside POS_LIMIT_CM.
pub fn distance_sq_cm(a: &[i32; 3], b: &[i32; 3]) -> u64 {
    let mut sum = 0u64;
    for i in 0..3 {
        let d = (a[i] as i64 - b[i] as i64).unsigned_abs();
        sum += d * d;
    }
    sum
}

/// Every coordinate inside the plausibility bound.
pub fn state_is_plausible(s: &PlayerState) -> bool {
    s.pos.iter().all(|&c| c.unsigned_abs() <= POS_LIMIT_CM as u32)
}

/// Wrap-aware: is `a` strictly newer than `b` for 16-bit sequence numbers.
pub fn seq_newer(a: u16, b: u16) -> bool {
    (a.wrapping_sub(b) as i16) > 0
}

pub fn name_is_valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && !name.chars().any(|c| c.is_control())
}

// ----------------------------------------------------------------- encoding

fn header(out: &mut Vec<u8>, kind: u8) {
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.push(VERSION);
    out.push(kind);
}

fn put_state(out: &mut Vec<u8>, s: &PlayerState) {
    for c in s.pos {
        out.extend_from_slice(&c.to_le_bytes());
    }
    out.extend_from_slice(&s.yaw.to_le_bytes());
    for v in s.vel {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&s.flags.to_le_bytes());
    out.extend_from_slice(&s.anim.to_le_bytes());
}

/// Appends the encoded packet to `out`.
pub fn encode_client(p: &ClientPacket, out: &mut Vec<u8>) -> Result<(), EncodeError> {
    match p {
        ClientPacket::Connect { nonce, name } => {
            if !name_is_valid(name) {
                return Err(EncodeError::BadName);
            }
            header(out, K_CONNECT);
            out.extend_from_slice(&nonce.to_le_bytes());
            out.push(name.len() as u8);
            out.extend_from_slice(name.as_bytes());
        }
        ClientPacket::State { session, seq, state } => {
            header(out, K_STATE);
            out.push(*session);
            out.extend_from_slice(&seq.to_le_bytes());
            put_state(out, state);
        }
        ClientPacket::Disconnect { session } => {
            header(out, K_DISCONNECT);
            out.push(*session);
        }
    }
    Ok(())
}

/// Appends a snapshot datagram. Fails if `entries` does not fit in one datagram.
pub fn encode_snapshot(
    tick: u32,
    ack_seq: u16,
    entries: &[(u8, PlayerState)],
    out: &mut Vec<u8>,
) -> Result<(), EncodeError> {
    if entries.len() > MAX_SNAPSHOT_ENTRIES {
        return Err(EncodeError::TooLarge);
    }
    header(out, K_SNAPSHOT);
    out.extend_from_slice(&tick.to_le_bytes());
    out.extend_from_slice(&ack_seq.to_le_bytes());
    out.push(entries.len() as u8);
    for (id, s) in entries {
        out.push(*id);
        put_state(out, s);
    }
    Ok(())
}

/// True if every entry is within `Q_RANGE_CM` of `origin` on every axis,
/// i.e. `encode_snapshot_q` can carry it without loss.
pub fn fits_compressed(origin: &[i32; 3], entries: &[(u8, PlayerState)]) -> bool {
    entries.len() <= MAX_SNAPSHOT_ENTRIES_Q
        && entries.iter().all(|(_, s)| {
            (0..3).all(|i| ((s.pos[i] as i64) - (origin[i] as i64)).abs() <= Q_RANGE_CM as i64)
        })
}

/// Appends a compressed snapshot datagram (positions relative to `origin`, exact to 1 cm).
/// Decodes to the same `ServerPacket::Snapshot` as `encode_snapshot`.
/// Fails with `TooLarge` if an entry is out of range or too many entries are given.
pub fn encode_snapshot_q(
    tick: u32,
    ack_seq: u16,
    origin: &[i32; 3],
    entries: &[(u8, PlayerState)],
    out: &mut Vec<u8>,
) -> Result<(), EncodeError> {
    if !fits_compressed(origin, entries) {
        return Err(EncodeError::TooLarge);
    }
    header(out, K_SNAPSHOT_Q);
    out.extend_from_slice(&tick.to_le_bytes());
    out.extend_from_slice(&ack_seq.to_le_bytes());
    for c in origin {
        out.extend_from_slice(&c.to_le_bytes());
    }
    out.push(entries.len() as u8);
    for (id, s) in entries {
        out.push(*id);
        for i in 0..3 {
            out.extend_from_slice(&((s.pos[i] - origin[i]) as i16).to_le_bytes());
        }
        out.extend_from_slice(&s.yaw.to_le_bytes());
        for v in s.vel {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&s.flags.to_le_bytes());
        out.extend_from_slice(&s.anim.to_le_bytes());
    }
    Ok(())
}

pub fn encode_server(p: &ServerPacket, out: &mut Vec<u8>) -> Result<(), EncodeError> {
    match p {
        ServerPacket::Accept { nonce, session, snapshot_hz, max_players } => {
            header(out, K_ACCEPT);
            out.extend_from_slice(&nonce.to_le_bytes());
            out.extend_from_slice(&[*session, *snapshot_hz, *max_players]);
        }
        ServerPacket::Reject { nonce, reason } => {
            header(out, K_REJECT);
            out.extend_from_slice(&nonce.to_le_bytes());
            out.push(*reason);
        }
        ServerPacket::Snapshot { tick, ack_seq, entries } => {
            return encode_snapshot(*tick, *ack_seq, entries, out);
        }
        ServerPacket::Roster { entries } => {
            if entries.len() > MAX_ROSTER_ENTRIES {
                return Err(EncodeError::TooLarge);
            }
            header(out, K_ROSTER);
            out.push(entries.len() as u8);
            for (id, name) in entries {
                if !name_is_valid(name) {
                    return Err(EncodeError::BadName);
                }
                out.push(*id);
                out.push(name.len() as u8);
                out.extend_from_slice(name.as_bytes());
            }
        }
    }
    Ok(())
}

// ----------------------------------------------------------------- decoding

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.pos.checked_add(n).ok_or(DecodeError::TooShort)?;
        let s = self.buf.get(self.pos..end).ok_or(DecodeError::TooShort)?;
        self.pos = end;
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
    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
    fn state(&mut self) -> Result<PlayerState, DecodeError> {
        let pos = [self.i32()?, self.i32()?, self.i32()?];
        let yaw = self.u16()?;
        let vel = [self.i16()?, self.i16()?, self.i16()?];
        let flags = self.u16()?;
        let anim = self.u16()?;
        Ok(PlayerState { pos, yaw, vel, flags, anim })
    }
    fn name(&mut self, len: usize) -> Result<String, DecodeError> {
        let bytes = self.take(len)?;
        let s = std::str::from_utf8(bytes).map_err(|_| DecodeError::BadName)?;
        if !name_is_valid(s) {
            return Err(DecodeError::BadName);
        }
        Ok(s.to_owned())
    }
    fn finish(&self) -> Result<(), DecodeError> {
        if self.remaining() == 0 { Ok(()) } else { Err(DecodeError::BadLength) }
    }
}

fn open(buf: &[u8]) -> Result<(u8, Reader<'_>), DecodeError> {
    let mut r = Reader { buf, pos: 0 };
    if r.u16()? != MAGIC {
        return Err(DecodeError::BadMagic);
    }
    let v = r.u8()?;
    if v != VERSION {
        return Err(DecodeError::BadVersion(v));
    }
    let kind = r.u8()?;
    Ok((kind, r))
}

pub fn decode_client(buf: &[u8]) -> Result<ClientPacket, DecodeError> {
    let (kind, mut r) = open(buf)?;
    let p = match kind {
        K_CONNECT => {
            let nonce = r.u32()?;
            let len = r.u8()? as usize;
            let name = r.name(len)?;
            ClientPacket::Connect { nonce, name }
        }
        K_STATE => {
            let session = r.u8()?;
            let seq = r.u16()?;
            let state = r.state()?;
            ClientPacket::State { session, seq, state }
        }
        K_DISCONNECT => ClientPacket::Disconnect { session: r.u8()? },
        k => return Err(DecodeError::UnknownKind(k)),
    };
    r.finish()?;
    Ok(p)
}

pub fn decode_server(buf: &[u8]) -> Result<ServerPacket, DecodeError> {
    let (kind, mut r) = open(buf)?;
    let p = match kind {
        K_ACCEPT => {
            let nonce = r.u32()?;
            let session = r.u8()?;
            let snapshot_hz = r.u8()?;
            let max_players = r.u8()?;
            ServerPacket::Accept { nonce, session, snapshot_hz, max_players }
        }
        K_REJECT => {
            let nonce = r.u32()?;
            let reason = r.u8()?;
            ServerPacket::Reject { nonce, reason }
        }
        K_SNAPSHOT => {
            let tick = r.u32()?;
            let ack_seq = r.u16()?;
            let count = r.u8()? as usize;
            if r.remaining() != count * ENTRY_SIZE {
                return Err(DecodeError::BadLength);
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let id = r.u8()?;
                entries.push((id, r.state()?));
            }
            ServerPacket::Snapshot { tick, ack_seq, entries }
        }
        K_SNAPSHOT_Q => {
            let tick = r.u32()?;
            let ack_seq = r.u16()?;
            let origin = [r.i32()?, r.i32()?, r.i32()?];
            let count = r.u8()? as usize;
            if r.remaining() != count * ENTRY_SIZE_Q {
                return Err(DecodeError::BadLength);
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let id = r.u8()?;
                let mut pos = [0i32; 3];
                for (i, p) in pos.iter_mut().enumerate() {
                    *p = origin[i].saturating_add(r.i16()? as i32);
                }
                let yaw = r.u16()?;
                let vel = [r.i16()?, r.i16()?, r.i16()?];
                let flags = r.u16()?;
                let anim = r.u16()?;
                entries.push((id, PlayerState { pos, yaw, vel, flags, anim }));
            }
            ServerPacket::Snapshot { tick, ack_seq, entries }
        }
        K_ROSTER => {
            let count = r.u8()? as usize;
            if count > MAX_ROSTER_ENTRIES {
                return Err(DecodeError::BadLength);
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let id = r.u8()?;
                let len = r.u8()? as usize;
                entries.push((id, r.name(len)?));
            }
            ServerPacket::Roster { entries }
        }
        k => return Err(DecodeError::UnknownKind(k)),
    };
    r.finish()?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state() -> PlayerState {
        PlayerState { pos: [-123_456, 7, 99_999_999], yaw: 40_000, vel: [-5, 0, 300], flags: 0b101, anim: 77 }
    }

    #[test]
    fn constants_are_consistent() {
        assert_eq!(STATE_SIZE, 12 + 2 + 6 + 2 + 2);
        assert_eq!(MAX_SNAPSHOT_ENTRIES, 47);
        let mut out = Vec::new();
        let entries = vec![(1u8, sample_state()); MAX_SNAPSHOT_ENTRIES];
        encode_snapshot(1, 1, &entries, &mut out).unwrap();
        assert!(out.len() <= MAX_PACKET);
        let mut out = Vec::new();
        let names: Vec<(u8, String)> = (0..MAX_ROSTER_ENTRIES as u8).map(|i| (i, "x".repeat(MAX_NAME))).collect();
        encode_server(&ServerPacket::Roster { entries: names }, &mut out).unwrap();
        assert!(out.len() <= MAX_PACKET);
    }

    #[test]
    fn client_roundtrip() {
        for p in [
            ClientPacket::Connect { nonce: 0xDEADBEEF, name: "Ian".into() },
            ClientPacket::State { session: 63, seq: 65535, state: sample_state() },
            ClientPacket::Disconnect { session: 3 },
        ] {
            let mut b = Vec::new();
            encode_client(&p, &mut b).unwrap();
            assert_eq!(decode_client(&b).unwrap(), p);
        }
    }

    #[test]
    fn server_roundtrip() {
        for p in [
            ServerPacket::Accept { nonce: 9, session: 4, snapshot_hz: 20, max_players: 64 },
            ServerPacket::Reject { nonce: 9, reason: REJECT_FULL },
            ServerPacket::Snapshot { tick: 123456, ack_seq: 7, entries: vec![(1, sample_state()), (2, PlayerState::default())] },
            ServerPacket::Snapshot { tick: 0, ack_seq: 0, entries: vec![] },
            ServerPacket::Roster { entries: vec![(0, "a".into()), (9, "Zé da Silva".into())] },
        ] {
            let mut b = Vec::new();
            encode_server(&p, &mut b).unwrap();
            assert_eq!(decode_server(&b).unwrap(), p);
        }
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(decode_client(&[]), Err(DecodeError::TooShort));
        assert_eq!(decode_client(&[0, 0, 1, 2]), Err(DecodeError::BadMagic));
        let mut b = Vec::new();
        encode_client(&ClientPacket::Disconnect { session: 1 }, &mut b).unwrap();
        let mut bad_ver = b.clone();
        bad_ver[2] = 9;
        assert_eq!(decode_client(&bad_ver), Err(DecodeError::BadVersion(9)));
        let mut bad_kind = b.clone();
        bad_kind[3] = 200;
        assert_eq!(decode_client(&bad_kind), Err(DecodeError::UnknownKind(200)));
        let mut trailing = b.clone();
        trailing.push(0);
        assert_eq!(decode_client(&trailing), Err(DecodeError::BadLength));
        b.truncate(b.len() - 1);
        assert_eq!(decode_client(&b), Err(DecodeError::TooShort));
    }

    #[test]
    fn truncation_never_panics() {
        let mut full = Vec::new();
        encode_server(
            &ServerPacket::Snapshot { tick: 1, ack_seq: 2, entries: vec![(1, sample_state()); 5] },
            &mut full,
        )
        .unwrap();
        for n in 0..full.len() {
            assert!(decode_server(&full[..n]).is_err());
        }
        let mut st = Vec::new();
        encode_client(&ClientPacket::State { session: 1, seq: 1, state: sample_state() }, &mut st).unwrap();
        for n in 0..st.len() {
            assert!(decode_client(&st[..n]).is_err());
        }
    }

    #[test]
    fn snapshot_count_must_match_length() {
        let mut b = Vec::new();
        encode_snapshot(1, 1, &[(1, sample_state())], &mut b).unwrap();
        b[10] = 5; // claim 5 entries, only 1 present
        assert_eq!(decode_server(&b), Err(DecodeError::BadLength));
    }

    #[test]
    fn name_rules() {
        assert!(name_is_valid("Ian"));
        assert!(!name_is_valid(""));
        assert!(!name_is_valid(&"a".repeat(MAX_NAME + 1)));
        assert!(!name_is_valid("a\nb"));
        let mut b = Vec::new();
        assert_eq!(
            encode_client(&ClientPacket::Connect { nonce: 1, name: "bad\u{7}".into() }, &mut b),
            Err(EncodeError::BadName)
        );
        // invalid UTF-8 on the wire
        let mut raw = Vec::new();
        raw.extend_from_slice(&MAGIC.to_le_bytes());
        raw.extend_from_slice(&[VERSION, K_CONNECT, 1, 0, 0, 0, 2, 0xFF, 0xFE]);
        assert_eq!(decode_client(&raw), Err(DecodeError::BadName));
    }

    #[test]
    fn quantization_bounds() {
        assert_eq!(quantize_meters(f32::NAN), None);
        assert_eq!(quantize_meters(f32::INFINITY), None);
        assert_eq!(quantize_meters(2_000_000.0), None);
        assert_eq!(quantize_meters(-12.345), Some(-1235)); // rounds half away from zero
        assert_eq!(quantize_meters(1.0), Some(100));
        assert_eq!(quantize_velocity(f32::NAN), None);
        assert_eq!(quantize_velocity(1e9), Some(i16::MAX));
        assert_eq!(quantize_velocity(-1e9), Some(i16::MIN));
        assert_eq!(quantize_yaw_deg(f32::NAN), None);
    }

    #[test]
    fn yaw_wraps_and_roundtrips() {
        assert_eq!(quantize_yaw_deg(0.0), Some(0));
        assert_eq!(quantize_yaw_deg(360.0), Some(0));
        assert_eq!(quantize_yaw_deg(-90.0), quantize_yaw_deg(270.0));
        assert_eq!(quantize_yaw_deg(359.9999), Some(0)); // rounds up to a full turn, wraps to 0
        for deg in [0.0f32, 1.0, 45.5, 90.0, 180.0, 270.25, 359.0] {
            let back = dequantize_yaw_deg(quantize_yaw_deg(deg).unwrap());
            assert!((back - deg).abs() < 0.01, "{deg} -> {back}");
        }
    }

    #[test]
    fn position_roundtrip_error_is_half_a_centimetre() {
        for m in [0.0f32, 0.004, 1234.567, -9876.543, 99_999.99] {
            let back = dequantize_cm(quantize_meters(m).unwrap());
            // f32 has ~7 digits; allow quantization step + float error
            assert!((back - m).abs() <= 0.006 + m.abs() * 1e-6, "{m} -> {back}");
        }
    }

    #[test]
    fn distance_no_overflow_at_limits() {
        let a = [POS_LIMIT_CM, POS_LIMIT_CM, POS_LIMIT_CM];
        let b = [-POS_LIMIT_CM, -POS_LIMIT_CM, -POS_LIMIT_CM];
        let d = distance_sq_cm(&a, &b);
        assert_eq!(d, 3 * (2u64 * POS_LIMIT_CM as u64).pow(2));
        assert_eq!(distance_sq_cm(&[0, 0, 0], &[3, 4, 0]), 25);
    }

    #[test]
    fn plausibility() {
        assert!(state_is_plausible(&PlayerState::default()));
        let mut s = PlayerState::default();
        s.pos[1] = POS_LIMIT_CM + 1;
        assert!(!state_is_plausible(&s));
        s.pos[1] = i32::MIN;
        assert!(!state_is_plausible(&s));
    }

    #[test]
    fn sequence_numbers_wrap() {
        assert!(seq_newer(1, 0));
        assert!(!seq_newer(0, 1));
        assert!(!seq_newer(5, 5));
        assert!(seq_newer(0, 65535));
        assert!(!seq_newer(65535, 0));
        assert!(seq_newer(100, 65000));
    }

    #[test]
    fn compressed_snapshot_roundtrips_exactly() {
        let origin = [1_000_000, -2_000_000, 5_000];
        let mut a = sample_state();
        a.pos = [origin[0] + Q_RANGE_CM, origin[1] - Q_RANGE_CM, origin[2]];
        let mut b = sample_state();
        b.pos = [origin[0] - 1, origin[1] + 12_345, origin[2] - 300];
        let entries = vec![(3u8, a), (200u8, b)];
        let mut out = Vec::new();
        encode_snapshot_q(9, 77, &origin, &entries, &mut out).unwrap();
        assert_eq!(out.len(), SNAPSHOT_Q_FIXED + 2 * ENTRY_SIZE_Q);
        assert_eq!(decode_server(&out).unwrap(), ServerPacket::Snapshot { tick: 9, ack_seq: 77, entries });
        // smaller than the full format
        let mut full = Vec::new();
        encode_snapshot(9, 77, &[(3, a), (200, b)], &mut full).unwrap();
        assert_eq!(out.len() + 2 * (ENTRY_SIZE - ENTRY_SIZE_Q), full.len() + 12); // 6 B saved per entry, 12 B origin
    }

    #[test]
    fn compressed_rejects_out_of_range_and_truncation() {
        let origin = [0, 0, 0];
        let mut a = sample_state();
        a.pos = [Q_RANGE_CM + 1, 0, 0];
        assert!(!fits_compressed(&origin, &[(1, a)]));
        assert_eq!(encode_snapshot_q(1, 1, &origin, &[(1, a)], &mut Vec::new()), Err(EncodeError::TooLarge));
        a.pos = [10, 20, 30];
        let mut out = Vec::new();
        encode_snapshot_q(1, 1, &origin, &[(1, a)], &mut out).unwrap();
        for n in 0..out.len() {
            assert!(decode_server(&out[..n]).is_err());
        }
        out.push(0);
        assert!(decode_server(&out).is_err());
        assert!(MAX_SNAPSHOT_ENTRIES_Q > MAX_SNAPSHOT_ENTRIES);
    }
}
