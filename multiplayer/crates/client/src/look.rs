//! What a remote player looks like: character model + outfit items, as the game stores them.
//!
//! An outfit item in this game is one u64: kit hash in the low 32 bits, state hash in the high 32
//! (game.rs `look`). We copy the local player's worn outfit into an outfit collection, read the
//! items straight from the collection pool (layout measured in the exe), and send them to the
//! server as a script event. The server (`base-6m/server/aparencia.lua`) passes them to everyone.
//! The other clients give the model to the puppet's creation and (gated) dress the puppet.
//!
//! Events (`lv` protocol, `Msg::Event`):
//!   client -> server  `6m:aparencia`  ["<model hex>", "<items hex, 16 digits each>"]
//!   server -> client  `6m:aparencia`  [src, "<model hex>", "<items hex>"]

use crate::mem::Mem;

pub const EVENT: &str = "6m:aparencia";
/// One outfit had 36..40 items in the VISE notes; more than this is refused.
pub const MAX_ITEMS: usize = 96;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub model: u64,
    pub items: Vec<u64>,
}

impl Look {
    /// Short form for the log.
    pub fn summary(&self) -> String {
        format!("model {:#x}, {} item(s)", self.model, self.items.len())
    }
}

fn items_hex(items: &[u64]) -> String {
    items.iter().map(|i| format!("{i:016x}")).collect()
}

fn parse_items(s: &str) -> Option<Vec<u64>> {
    if s.len() % 16 != 0 || s.len() / 16 > MAX_ITEMS {
        return None;
    }
    (0..s.len()).step_by(16).map(|i| s.get(i..i + 16).and_then(|h| u64::from_str_radix(h, 16).ok())).collect()
}

/// JSON arguments of the client -> server event.
pub fn encode_args(look: &Look) -> String {
    serde_json::json!([format!("{:x}", look.model), items_hex(&look.items)]).to_string()
}

/// Server -> client event: (player id, look). None for anything malformed.
pub fn parse_server(name: &str, args: &str) -> Option<(u16, Look)> {
    if name != EVENT {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    let a = v.as_array()?;
    let id = u16::try_from(a.first()?.as_u64()?).ok()?;
    let model = u64::from_str_radix(a.get(1)?.as_str()?, 16).ok()?;
    let items = parse_items(a.get(2)?.as_str()?)?;
    (model != 0).then_some((id, Look { model, items }))
}

/// Items of an outfit collection, read from the game's collection pool (game.rs `look`).
/// None when the handle does not resolve (wrong generation, slot out of range) or is too big.
pub fn read_collection(mem: &dyn Mem, base: u64, handle: u32) -> Option<Vec<u64>> {
    use crate::game::look as g;
    let pool = base + g::COLL_POOL as u64;
    let slot = handle & 0xFFFF;
    if slot >= mem.u32(pool + g::COLL_POOL_COUNT)? {
        return None;
    }
    let entry = pool + g::COLL_FIRST_ENTRY + slot as u64 * g::COLL_ENTRY_SIZE;
    if mem.u16(entry + g::COLL_ENTRY_GEN)? as u32 != handle >> 16 {
        return None;
    }
    let obj = entry + g::COLL_ENTRY_OBJECT;
    let count = mem.u32(obj + g::COLL_OBJ_COUNT)? as usize;
    if count > MAX_ITEMS {
        return None;
    }
    if count == 0 {
        return Some(Vec::new());
    }
    let items = mem.u64(obj + g::COLL_OBJ_ITEMS)?;
    let raw = mem.bytes(items, count * 8)?;
    Some(raw.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect())
}

/// Name tag placement: screen point (0..1 from the game) to pixels, tag centred above it.
/// None when the game said the point is off screen.
pub fn tag_pixels(on_screen: bool, sx: f32, sy: f32, w: u32, h: u32) -> Option<(f32, f32)> {
    if !on_screen || !(0.0..=1.0).contains(&sx) || !(0.0..=1.0).contains(&sy) {
        return None;
    }
    Some((sx * w as f32, sy * h as f32))
}

/// Tag size shrinks with distance (readable at 2 m, small at 50 m); beyond `max_m` no tag.
pub fn tag_px(dist_m: f32, max_m: f32) -> Option<u16> {
    if !dist_m.is_finite() || dist_m > max_m {
        return None;
    }
    Some((26.0 - dist_m.clamp(2.0, 50.0) * 0.25).round() as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[test]
    fn event_round_trip() {
        let look = Look { model: 0xfbf1_dae4_1545_b75d, items: vec![0x0CA9_532A_DAF6_AC13, 0x44E2_1C90_DC09_F658] };
        let args = encode_args(&look);
        let v: serde_json::Value = serde_json::from_str(&args).unwrap();
        let server = serde_json::json!([7, v[0], v[1]]).to_string();
        assert_eq!(parse_server(EVENT, &server), Some((7, look)));
        assert_eq!(parse_server("outro", &server), None);
        assert_eq!(parse_server(EVENT, r#"[7,"0",""]"#), None, "model 0");
        assert_eq!(parse_server(EVENT, r#"[7,"12","abc"]"#), None, "item hex not 16 digits");
        assert_eq!(parse_server(EVENT, r#"[70000,"12",""]"#), None);
        assert_eq!(parse_server(EVENT, &format!(r#"[1,"12","{}"]"#, "0".repeat(16 * (MAX_ITEMS + 1)))), None);
        assert_eq!(parse_server(EVENT, r#"[1,"12",""]"#), Some((1, Look { model: 0x12, items: vec![] })));
    }

    fn pool(base: u64, count: u32, slot: u32, generation: u16, items: &[u64]) -> FakeMem {
        use crate::game::look as g;
        let mut m = FakeMem::default();
        let pool = base + g::COLL_POOL as u64;
        let size = (g::COLL_FIRST_ENTRY + count as u64 * g::COLL_ENTRY_SIZE) as usize;
        let mut p = vec![0u8; size];
        p[4..8].copy_from_slice(&count.to_le_bytes());
        let e = (g::COLL_FIRST_ENTRY + slot as u64 * g::COLL_ENTRY_SIZE) as usize;
        p[e + 0x78..e + 0x7A].copy_from_slice(&generation.to_le_bytes());
        p[e + 0x48 + 4..e + 0x48 + 8].copy_from_slice(&(items.len() as u32).to_le_bytes());
        let arr = 0x7_0000_0000u64;
        p[e + 0x48 + 8..e + 0x48 + 16].copy_from_slice(&arr.to_le_bytes());
        m.put(pool, p);
        m.put(arr, items.iter().flat_map(|i| i.to_le_bytes()).collect());
        m
    }

    #[test]
    fn reads_items_of_a_live_handle_only() {
        let base = 0x1_4000_0000u64;
        let items = [0x44E2_1C90_DC09_F658u64, 0x44E2_1C90_18CD_978D, 0x44E2_1C90_DAF6_AC13];
        let m = pool(base, 0x50, 0x42, 0x78, &items);
        assert_eq!(read_collection(&m, base, 0x0078_0042), Some(items.to_vec()));
        assert_eq!(read_collection(&m, base, 0x0079_0042), None, "stale generation");
        assert_eq!(read_collection(&m, base, 0x0078_0051), None, "slot beyond the pool");
        let empty = pool(base, 0x50, 3, 1, &[]);
        assert_eq!(read_collection(&empty, base, 0x0001_0003), Some(vec![]));
    }

    #[test]
    fn tags() {
        assert_eq!(tag_pixels(true, 0.5, 0.25, 1920, 1080), Some((960.0, 270.0)));
        assert_eq!(tag_pixels(false, 0.5, 0.25, 1920, 1080), None);
        assert_eq!(tag_pixels(true, -1.0, -1.0, 1920, 1080), None);
        assert_eq!(tag_px(2.0, 60.0), Some(26));
        assert_eq!(tag_px(50.0, 60.0), Some(14));
        assert_eq!(tag_px(61.0, 60.0), None);
        assert_eq!(tag_px(f32::NAN, 60.0), None);
    }
}
