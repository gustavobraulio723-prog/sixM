//! Identify a mapped PE image by (TimeDateStamp, SizeOfImage).

use crate::mem::Mem;

pub fn image_id(mem: &dyn Mem, base: u64) -> Option<(u32, u32)> {
    if mem.u16(base)? != 0x5A4D {
        return None;
    }
    let pe = mem.u32(base + 0x3C)? as u64;
    if pe > 0x1000 || mem.u32(base + pe)? != 0x0000_4550 {
        return None;
    }
    Some((mem.u32(base + pe + 8)?, mem.u32(base + pe + 0x50)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    fn header(ts: u32, size: u32) -> Vec<u8> {
        let mut h = vec![0u8; 0x400];
        h[0..2].copy_from_slice(b"MZ");
        h[0x3C..0x40].copy_from_slice(&0x100u32.to_le_bytes());
        h[0x100..0x104].copy_from_slice(b"PE\0\0");
        h[0x108..0x10C].copy_from_slice(&ts.to_le_bytes());
        h[0x150..0x154].copy_from_slice(&size.to_le_bytes());
        h
    }

    #[test]
    fn reads_id_and_rejects_non_pe() {
        let mut m = FakeMem::default();
        m.put(0x1000_0000, header(0x6AF7_83D4, 0x0B06_D000));
        assert_eq!(image_id(&m, 0x1000_0000), Some((0x6AF7_83D4, 0x0B06_D000)));
        let mut bad = header(1, 2);
        bad[0] = b'X';
        let mut m = FakeMem::default();
        m.put(0x2000, bad);
        assert_eq!(image_id(&m, 0x2000), None);
        let mut bad = header(1, 2);
        bad[0x3C..0x40].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        let mut m = FakeMem::default();
        m.put(0x2000, bad);
        assert_eq!(image_id(&m, 0x2000), None);
        assert_eq!(image_id(&FakeMem::default(), 0x5000), None);
    }
}
