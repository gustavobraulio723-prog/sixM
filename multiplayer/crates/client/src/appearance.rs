//! Applying a `sixm_proto::appearance::Appearance` to a ped. OFF by default; nothing here calls the game.
//!
//! State for build 1.0.2.1: NO part can be applied yet. `MEASURED` is empty.
//!
//! [file] The VISE catalogue (profiles/natives.1.0.2.1.json, 6829 entries) has none of the GTA V
//! appearance natives: no SET_PED_COMPONENT_VARIATION, SET_PED_PROP_INDEX, SET_PED_HEAD_BLEND_DATA,
//! face feature, hair tint or ADD_PED_DECORATION. Do not port GTA V calls. What the catalogue does
//! have (hash and handler RVA verified there; arguments NOT read, all DESCONHECIDO, never called):
//!   PED::IS_PED_MALE 0x04BD10A0, PED::CLEAR_PED_DECORATIONS 0x04BC7D90,
//!   PED::_SET_PRESET_OUTFIT_FOR_PED 0x04BDB2C0, PED::_GET_EQUIPPED_OUTFIT_FOR_PED 0x03E855A0,
//!   PED::REQUEST_META_PED_COMPONENT 0x03CD5F60, PED::IS_META_PED_USING_COMPONENT 0x03E8BF70,
//!   MISC::_REQUEST_OUTFIT_COLLECTION 0x03E8F4A0, MISC::_INSERT_OUTFIT_COLLECTION_ITEM 0x03E82810,
//!   MISC::_RESOLVE_OUTFIT_COLLECTION_FROM_PED 0x03E8FC80, MISC::_GET_ELEMENTS_OF_OUTFIT 0x03E85370,
//!   MISC::_FORCE_APPLY_OUTFIT_FROM_COLLECTION_TO_PED 0x03E84630.
//! So clothes in this game look like "outfit collections" of items, not slot/drawable/texture. How
//! the wire model's `Item` maps to an outfit item is DESCONHECIDO; the wire format has a version
//! byte so it can change once this is measured.
//!
//! Recipe to measure (per part, in this order):
//!  1. Arguments: look the native up in ragetools/vi-natives, then read its handler at the RVA and
//!     note which cells it reads (as done for CREATE_PED_OUTFIT_VARIANT in `game::native`).
//!  2. Read before write: in game, call the read-only ones on the player ped first
//!     (IS_PED_MALE, _GET_EQUIPPED_OUTFIT_FOR_PED, _RESOLVE_OUTFIT_COLLECTION_FROM_PED +
//!     _GET_ELEMENTS_OF_OUTFIT) and log what comes back while changing clothes in the game's own
//!     wardrobe. That tells what an "item" is (hash? slot?) and settles the `Item` mapping.
//!  3. Write: on a ped we created (not the player), try _SET_PRESET_OUTFIT_FOR_PED with an outfit
//!     value read in step 2; then the collection path (request, insert item, force apply).
//!  4. Put the native in `game::native` with provenance, add the part to `MEASURED`, write the
//!     per-part code in the caller's `run`, and record the findings in HANDOFF.md.
//! Face, hair and tattoos: no candidate native found in the catalogue beyond CLEAR_PED_DECORATIONS;
//! search it again by the names seen in step 2 before assuming they exist.
//! Model/sex is chosen only when the ped is created (`spawn`, CREATE_PED_OUTFIT_VARIANT).

use sixm_proto::appearance::{Appearance, Sex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Model,
    Face,
    Hair,
    Clothes,
    Props,
    Tattoos,
}

/// Parts whose natives and arguments are measured for this build. Empty: all DESCONHECIDO.
pub const MEASURED: &[Part] = &[];

/// Master switch. Stays false until at least one part is in `MEASURED` and tested in game.
pub const ENABLED: bool = false;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub applied: Vec<Part>,
    /// Parts the appearance asks for that cannot be applied (not measured, or switched off).
    pub skipped: Vec<Part>,
}

/// The parts `a` actually sets (anything left at its default is not listed).
pub fn wanted(a: &Appearance) -> Vec<Part> {
    let mut v = Vec::new();
    let mut add = |on: bool, p: Part| {
        if on {
            v.push(p)
        }
    };
    add(a.model != 0 || a.sex != Sex::Unknown, Part::Model);
    add(a.face != Default::default(), Part::Face);
    add(a.hair != Default::default(), Part::Hair);
    add(!a.clothes.is_empty(), Part::Clothes);
    add(!a.props.is_empty(), Part::Props);
    add(!a.tattoos.is_empty(), Part::Tattoos);
    v
}

/// Calls `run(part)` for each wanted part that is in `measured`; everything else is reported as
/// skipped. With `enabled` false or an invalid appearance nothing runs.
pub fn apply(enabled: bool, measured: &[Part], a: &Appearance, run: &mut dyn FnMut(Part)) -> Report {
    let mut rep = Report::default();
    if a.validate().is_err() {
        return rep;
    }
    for p in wanted(a) {
        if enabled && measured.contains(&p) {
            run(p);
            rep.applied.push(p);
        } else {
            rep.skipped.push(p);
        }
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    use sixm_proto::appearance::{Item, Tattoo};

    fn look() -> Appearance {
        let mut a = Appearance::default();
        a.sex = Sex::Male;
        a.face.features = vec![10, -10];
        a.clothes = vec![Item { slot: 4, drawable: 2, texture: 1 }];
        a.tattoos = vec![Tattoo { collection: 5, overlay: 6 }];
        a
    }

    #[test]
    fn wanted_lists_only_what_is_set() {
        assert!(wanted(&Appearance::default()).is_empty());
        assert_eq!(wanted(&look()), [Part::Model, Part::Face, Part::Clothes, Part::Tattoos]);
    }

    #[test]
    fn off_by_default_and_nothing_measured() {
        assert!(!ENABLED);
        assert!(MEASURED.is_empty());
        let mut n = 0;
        let r = apply(ENABLED, MEASURED, &look(), &mut |_| n += 1);
        assert_eq!(n, 0);
        assert!(r.applied.is_empty());
        assert_eq!(r.skipped, wanted(&look()));
        // switched on but still nothing measured: still nothing runs
        apply(true, MEASURED, &look(), &mut |_| n += 1);
        assert_eq!(n, 0);
        // measured but switched off: nothing runs
        apply(false, &[Part::Clothes], &look(), &mut |_| n += 1);
        assert_eq!(n, 0);
    }

    #[test]
    fn only_measured_parts_run() {
        let mut seen = Vec::new();
        let r = apply(true, &[Part::Clothes, Part::Hair], &look(), &mut |p| seen.push(p));
        assert_eq!(seen, [Part::Clothes]);
        assert_eq!(r.applied, [Part::Clothes]);
        assert_eq!(r.skipped, [Part::Model, Part::Face, Part::Tattoos]);
    }

    #[test]
    fn invalid_appearance_is_not_applied() {
        let mut a = look();
        a.clothes.push(Item { slot: 4, drawable: 0, texture: 0 });
        let mut n = 0;
        let r = apply(true, &[Part::Clothes], &a, &mut |_| n += 1);
        assert_eq!((n, r), (0, Report::default()));
    }
}
