//! Character appearance: a game-independent data model with a fixed binary form.
//!
//! The same bytes are used by the LV protocol (`online/net/appearance.h`, keep the two in step).
//! Nothing here knows offsets or natives; slot numbers are plain indices whose in-game meaning
//! is DESCONHECIDO (not measured) for this build.
//!
//! Layout (little-endian), version 1:
//!   u8 version | u8 sex | u32 model
//!   face: u8 mother | u8 father | u8 shape_mix | u8 skin_mix | u8 n | n * i8 feature
//!   hair: u16 style | u8 color | u8 highlight
//!   u8 n | n * (u8 slot, u16 drawable, u8 texture)        clothes
//!   u8 n | n * (u8 slot, u16 drawable, u8 texture)        props
//!   u8 n | n * (u32 collection, u32 overlay)              tattoos

pub const VERSION: u8 = 1;
pub const MAX_FEATURES: usize = 20;
pub const MAX_CLOTHES_SLOTS: u8 = 12;
pub const MAX_PROP_SLOTS: u8 = 8;
pub const MAX_TATTOOS: usize = 32;
pub const MIX_MAX: u8 = 100;
pub const FEATURE_LIMIT: i8 = 100;
/// Largest possible encoded size; fits well inside one 1200-byte packet.
pub const MAX_ENCODED: usize =
    6 + 5 + MAX_FEATURES + 4 + 1 + MAX_CLOTHES_SLOTS as usize * 4 + 1 + MAX_PROP_SLOTS as usize * 4 + 1 + MAX_TATTOOS * 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Sex {
    #[default]
    Unknown = 0,
    Male = 1,
    Female = 2,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub mother: u8,
    pub father: u8,
    /// 0..=100
    pub shape_mix: u8,
    /// 0..=100
    pub skin_mix: u8,
    /// Each -100..=100; at most `MAX_FEATURES`.
    pub features: Vec<i8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hair {
    pub style: u16,
    pub color: u8,
    pub highlight: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub slot: u8,
    pub drawable: u16,
    pub texture: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tattoo {
    pub collection: u32,
    pub overlay: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub sex: Sex,
    /// Model hash; 0 = keep the default model.
    pub model: u32,
    pub face: Face,
    pub hair: Hair,
    /// One entry per slot, slot < `MAX_CLOTHES_SLOTS`, no duplicates.
    pub clothes: Vec<Item>,
    /// One entry per slot, slot < `MAX_PROP_SLOTS`, no duplicates.
    pub props: Vec<Item>,
    pub tattoos: Vec<Tattoo>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    Version,
    Sex,
    Mix,
    TooManyFeatures,
    Feature,
    Slot,
    DuplicateSlot,
    TooManyTattoos,
    Truncated,
    TrailingBytes,
}

fn items_ok(items: &[Item], max: u8) -> Result<(), Invalid> {
    let mut seen = 0u32;
    for it in items {
        if it.slot >= max {
            return Err(Invalid::Slot);
        }
        if seen & (1 << it.slot) != 0 {
            return Err(Invalid::DuplicateSlot);
        }
        seen |= 1 << it.slot;
    }
    Ok(())
}

impl Appearance {
    pub fn validate(&self) -> Result<(), Invalid> {
        if self.face.shape_mix > MIX_MAX || self.face.skin_mix > MIX_MAX {
            return Err(Invalid::Mix);
        }
        if self.face.features.len() > MAX_FEATURES {
            return Err(Invalid::TooManyFeatures);
        }
        if self.face.features.iter().any(|f| *f < -FEATURE_LIMIT || *f > FEATURE_LIMIT) {
            return Err(Invalid::Feature);
        }
        items_ok(&self.clothes, MAX_CLOTHES_SLOTS)?;
        items_ok(&self.props, MAX_PROP_SLOTS)?;
        if self.tattoos.len() > MAX_TATTOOS {
            return Err(Invalid::TooManyTattoos);
        }
        Ok(())
    }

    /// Appends the encoded form. Refuses anything that `validate` refuses.
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), Invalid> {
        self.validate()?;
        out.push(VERSION);
        out.push(self.sex as u8);
        out.extend_from_slice(&self.model.to_le_bytes());
        let f = &self.face;
        out.extend_from_slice(&[f.mother, f.father, f.shape_mix, f.skin_mix, f.features.len() as u8]);
        out.extend(f.features.iter().map(|v| *v as u8));
        out.extend_from_slice(&self.hair.style.to_le_bytes());
        out.extend_from_slice(&[self.hair.color, self.hair.highlight]);
        for list in [&self.clothes, &self.props] {
            out.push(list.len() as u8);
            for it in list.iter() {
                out.push(it.slot);
                out.extend_from_slice(&it.drawable.to_le_bytes());
                out.push(it.texture);
            }
        }
        out.push(self.tattoos.len() as u8);
        for t in &self.tattoos {
            out.extend_from_slice(&t.collection.to_le_bytes());
            out.extend_from_slice(&t.overlay.to_le_bytes());
        }
        Ok(())
    }

    /// Decodes exactly one appearance occupying all of `buf`, then validates it.
    pub fn decode(buf: &[u8]) -> Result<Appearance, Invalid> {
        let mut r = R { b: buf, i: 0 };
        if r.u8()? != VERSION {
            return Err(Invalid::Version);
        }
        let sex = match r.u8()? {
            0 => Sex::Unknown,
            1 => Sex::Male,
            2 => Sex::Female,
            _ => return Err(Invalid::Sex),
        };
        let model = r.u32()?;
        let (mother, father, shape_mix, skin_mix) = (r.u8()?, r.u8()?, r.u8()?, r.u8()?);
        let n = r.u8()? as usize;
        if n > MAX_FEATURES {
            return Err(Invalid::TooManyFeatures);
        }
        let features = (0..n).map(|_| r.u8().map(|v| v as i8)).collect::<Result<_, _>>()?;
        let hair = Hair { style: r.u16()?, color: r.u8()?, highlight: r.u8()? };
        let mut lists = [Vec::new(), Vec::new()];
        for (k, max) in [MAX_CLOTHES_SLOTS, MAX_PROP_SLOTS].into_iter().enumerate() {
            let n = r.u8()?;
            if n > max {
                return Err(Invalid::Slot);
            }
            for _ in 0..n {
                lists[k].push(Item { slot: r.u8()?, drawable: r.u16()?, texture: r.u8()? });
            }
        }
        let n = r.u8()? as usize;
        if n > MAX_TATTOOS {
            return Err(Invalid::TooManyTattoos);
        }
        let tattoos = (0..n)
            .map(|_| Ok(Tattoo { collection: r.u32()?, overlay: r.u32()? }))
            .collect::<Result<_, Invalid>>()?;
        if r.i != buf.len() {
            return Err(Invalid::TrailingBytes);
        }
        let [clothes, props] = lists;
        let a = Appearance {
            sex,
            model,
            face: Face { mother, father, shape_mix, skin_mix, features },
            hair,
            clothes,
            props,
            tattoos,
        };
        a.validate()?;
        Ok(a)
    }
}

struct R<'a> {
    b: &'a [u8],
    i: usize,
}

impl R<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Invalid> {
        let s = self.b.get(self.i..self.i + N).ok_or(Invalid::Truncated)?;
        self.i += N;
        Ok(s.try_into().unwrap())
    }
    fn u8(&mut self) -> Result<u8, Invalid> {
        Ok(self.take::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16, Invalid> {
        Ok(u16::from_le_bytes(self.take()?))
    }
    fn u32(&mut self) -> Result<u32, Invalid> {
        Ok(u32::from_le_bytes(self.take()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> Appearance {
        Appearance {
            sex: Sex::Female,
            model: 0xDEAD_BEEF,
            face: Face { mother: 21, father: 4, shape_mix: 60, skin_mix: 35, features: vec![-100, 0, 17, 100] },
            hair: Hair { style: 300, color: 7, highlight: 12 },
            clothes: vec![Item { slot: 3, drawable: 1000, texture: 2 }, Item { slot: 11, drawable: 5, texture: 0 }],
            props: vec![Item { slot: 0, drawable: 9, texture: 1 }],
            tattoos: vec![Tattoo { collection: 1, overlay: 0xFFFF_FFFF }],
        }
    }

    #[test]
    fn roundtrip() {
        for a in [Appearance::default(), sample()] {
            let mut b = Vec::new();
            a.encode(&mut b).unwrap();
            assert_eq!(Appearance::decode(&b).unwrap(), a);
        }
    }

    #[test]
    fn known_bytes_match_cpp() {
        // Same bytes are asserted in online/tests/net_tests.cpp.
        let mut b = Vec::new();
        Appearance::default().encode(&mut b).unwrap();
        assert_eq!(b, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let mut b = Vec::new();
        sample().encode(&mut b).unwrap();
        assert_eq!(
            b,
            [
                1, 2, 0xEF, 0xBE, 0xAD, 0xDE, 21, 4, 60, 35, 4, 0x9C, 0, 17, 100, 0x2C, 1, 7, 12, 2, 3, 0xE8, 3, 2, 11,
                5, 0, 0, 1, 0, 9, 0, 1, 1, 1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF
            ]
        );
    }

    #[test]
    fn worst_case_fits_a_packet() {
        let a = Appearance {
            face: Face { features: vec![0; MAX_FEATURES], ..Default::default() },
            clothes: (0..MAX_CLOTHES_SLOTS).map(|s| Item { slot: s, drawable: 0, texture: 0 }).collect(),
            props: (0..MAX_PROP_SLOTS).map(|s| Item { slot: s, drawable: 0, texture: 0 }).collect(),
            tattoos: vec![Tattoo { collection: 0, overlay: 0 }; MAX_TATTOOS],
            ..Default::default()
        };
        let mut b = Vec::new();
        a.encode(&mut b).unwrap();
        assert_eq!(b.len(), MAX_ENCODED);
        assert!(MAX_ENCODED < crate::MAX_PACKET - 64);
    }

    #[test]
    fn limits_are_enforced() {
        let bad = |f: &dyn Fn(&mut Appearance)| {
            let mut a = sample();
            f(&mut a);
            a.validate().unwrap_err()
        };
        assert_eq!(bad(&|a| a.face.shape_mix = 101), Invalid::Mix);
        assert_eq!(bad(&|a| a.face.features = vec![0; 21]), Invalid::TooManyFeatures);
        assert_eq!(bad(&|a| a.face.features[0] = -101), Invalid::Feature);
        assert_eq!(bad(&|a| a.clothes[0].slot = 12), Invalid::Slot);
        assert_eq!(bad(&|a| a.props[0].slot = 8), Invalid::Slot);
        assert_eq!(bad(&|a| a.clothes[1].slot = 3), Invalid::DuplicateSlot);
        assert_eq!(bad(&|a| a.tattoos = vec![a.tattoos[0]; 33]), Invalid::TooManyTattoos);
        assert!(sample().encode(&mut Vec::new()).is_ok());
    }

    #[test]
    fn decode_rejects_garbage_without_panicking() {
        let mut b = Vec::new();
        sample().encode(&mut b).unwrap();
        for n in 0..b.len() {
            assert_eq!(Appearance::decode(&b[..n]), Err(Invalid::Truncated), "len {n}");
        }
        let mut t = b.clone();
        t.push(0);
        assert_eq!(Appearance::decode(&t), Err(Invalid::TrailingBytes));
        let mut v = b.clone();
        v[0] = 2;
        assert_eq!(Appearance::decode(&v), Err(Invalid::Version));
        let mut s = b.clone();
        s[1] = 3;
        assert_eq!(Appearance::decode(&s), Err(Invalid::Sex));
        let mut m = b.clone();
        m[8] = 200;
        assert_eq!(Appearance::decode(&m), Err(Invalid::Mix));
        // every single-byte change either decodes to something valid or errors cleanly
        for i in 0..b.len() {
            for x in [0u8, 0x7F, 0x80, 0xFF] {
                let mut c = b.clone();
                c[i] = x;
                if let Ok(a) = Appearance::decode(&c) {
                    assert!(a.validate().is_ok());
                }
            }
        }
    }
}
