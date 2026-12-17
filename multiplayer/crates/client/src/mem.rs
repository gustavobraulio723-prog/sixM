//! Memory access behind a trait so game logic can be tested without the game.

pub trait Mem {
    /// Fills `out` from `addr`. Returns false on any failure; a partial read is a failure.
    fn read(&self, addr: u64, out: &mut [u8]) -> bool;

    fn u8(&self, addr: u64) -> Option<u8> {
        let mut b = [0u8; 1];
        self.read(addr, &mut b).then_some(b[0])
    }
    fn u16(&self, addr: u64) -> Option<u16> {
        let mut b = [0u8; 2];
        self.read(addr, &mut b).then(|| u16::from_le_bytes(b))
    }
    fn u32(&self, addr: u64) -> Option<u32> {
        let mut b = [0u8; 4];
        self.read(addr, &mut b).then(|| u32::from_le_bytes(b))
    }
    fn u64(&self, addr: u64) -> Option<u64> {
        let mut b = [0u8; 8];
        self.read(addr, &mut b).then(|| u64::from_le_bytes(b))
    }
    fn bytes(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        let mut v = vec![0u8; len];
        self.read(addr, &mut v).then_some(v)
    }
}

/// Test double: a set of readable regions.
#[derive(Default)]
pub struct FakeMem {
    pub regions: Vec<(u64, Vec<u8>)>,
}

impl FakeMem {
    pub fn put(&mut self, addr: u64, data: Vec<u8>) {
        self.regions.push((addr, data));
    }
    /// Like `put`, but takes priority over regions added earlier.
    pub fn put_front(&mut self, addr: u64, data: Vec<u8>) {
        self.regions.insert(0, (addr, data));
    }
    pub fn put_u64(&mut self, addr: u64, v: u64) {
        self.put(addr, v.to_le_bytes().to_vec());
    }
}

impl Mem for FakeMem {
    fn read(&self, addr: u64, out: &mut [u8]) -> bool {
        for (start, data) in &self.regions {
            if addr >= *start && addr + out.len() as u64 <= *start + data.len() as u64 {
                let o = (addr - start) as usize;
                out.copy_from_slice(&data[o..o + out.len()]);
                return true;
            }
        }
        false
    }
}
