//! Probe: records raw memory around the local ped so the position field can
//! be found offline. Read-only; it never writes to the game.
//!
//! File format (little-endian): magic "SIXMPRB1", then records:
//!   u32 record_len (bytes after this field), u64 time_ms, u64 ped_addr, u32 handle, u32 block_count,
//!   then per block: u8 kind, u32 tag, u64 addr, u32 len, bytes.
//! kind 0 = ped object (tag 0), 1 = memory pointed to by ped+tag, 2 = ECS component (tag = component id).

use crate::game;
use crate::mem::Mem;

pub const MAGIC: &[u8; 8] = b"SIXMPRB1";
pub const PED_BYTES: usize = 0x800;
const POINTER_SCAN: usize = 0x400;
const POINTEE_BYTES: usize = 0x100;
const MAX_POINTEES: usize = 96;
const COMPONENT_BYTES: usize = 0x200;

pub struct Block {
    pub kind: u8,
    pub tag: u32,
    pub addr: u64,
    pub data: Vec<u8>,
}

pub struct Sample {
    pub ped: game::LocalPed,
    pub blocks: Vec<Block>,
}

pub fn sample(mem: &dyn Mem, base: u64) -> Option<Sample> {
    let ped = game::local_ped(mem, base)?;
    let obj = mem.bytes(ped.addr, PED_BYTES)?;
    let mut blocks = Vec::new();

    let mut seen: Vec<u64> = Vec::new();
    for off in (0..POINTER_SCAN).step_by(8) {
        let p = u64::from_le_bytes(obj[off..off + 8].try_into().unwrap());
        let inside_ped = p >= ped.addr && p < ped.addr + PED_BYTES as u64;
        if !game::ptr_ok(p) || inside_ped || seen.contains(&p) || seen.len() >= MAX_POINTEES {
            continue;
        }
        seen.push(p);
        if let Some(data) = mem.bytes(p, POINTEE_BYTES) {
            blocks.push(Block { kind: 1, tag: off as u32, addr: p, data });
        }
    }
    for c in game::ped_components(mem, base, ped.handle) {
        let len = (c.size as usize).min(COMPONENT_BYTES);
        if let Some(data) = mem.bytes(c.addr, len) {
            blocks.push(Block { kind: 2, tag: c.id as u32, addr: c.addr, data });
        }
    }
    blocks.insert(0, Block { kind: 0, tag: 0, addr: ped.addr, data: obj });
    Some(Sample { ped, blocks })
}

pub fn encode(time_ms: u64, s: &Sample) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&time_ms.to_le_bytes());
    body.extend_from_slice(&s.ped.addr.to_le_bytes());
    body.extend_from_slice(&s.ped.handle.to_le_bytes());
    body.extend_from_slice(&(s.blocks.len() as u32).to_le_bytes());
    for b in &s.blocks {
        body.push(b.kind);
        body.extend_from_slice(&b.tag.to_le_bytes());
        body.extend_from_slice(&b.addr.to_le_bytes());
        body.extend_from_slice(&(b.data.len() as u32).to_le_bytes());
        body.extend_from_slice(&b.data);
    }
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[test]
    fn sample_collects_ped_pointees_and_skips_unreadable() {
        let base = 0x7ff6_0000_0000u64;
        let ped = 0x2_0000_0000u64;
        let good = 0x2_1000_0000u64;
        let unreadable = 0x2_2000_0000u64;
        let mut obj = vec![0u8; PED_BYTES];
        obj[0x30] = game::ENTITY_TYPE_PED;
        obj[0x9C..0xA0].copy_from_slice(&0x0006_0001u32.to_le_bytes());
        obj[0x50..0x58].copy_from_slice(&good.to_le_bytes());
        obj[0x58..0x60].copy_from_slice(&good.to_le_bytes()); // duplicate, sampled once
        obj[0x60..0x68].copy_from_slice(&unreadable.to_le_bytes());
        obj[0x68..0x70].copy_from_slice(&(ped + 0x10).to_le_bytes()); // self pointer, skipped
        let mut m = FakeMem::default();
        m.put_u64(base + game::LOCAL_PLAYER as u64, ped);
        m.put(ped, obj);
        m.put(good, vec![7u8; POINTEE_BYTES]);
        let s = sample(&m, base).unwrap();
        assert_eq!(s.blocks.len(), 2);
        assert_eq!((s.blocks[0].kind, s.blocks[0].data.len()), (0, PED_BYTES));
        assert_eq!((s.blocks[1].kind, s.blocks[1].tag, s.blocks[1].addr), (1, 0x50, good));

        let rec = encode(1234, &s);
        let len = u32::from_le_bytes(rec[0..4].try_into().unwrap()) as usize;
        assert_eq!(len + 4, rec.len());
        assert_eq!(u64::from_le_bytes(rec[4..12].try_into().unwrap()), 1234);
        assert_eq!(u64::from_le_bytes(rec[12..20].try_into().unwrap()), ped);
        assert_eq!(u32::from_le_bytes(rec[24..28].try_into().unwrap()), 2);
    }

    #[test]
    fn no_sample_without_player() {
        assert!(sample(&FakeMem::default(), 0x1000).is_none());
    }
}
