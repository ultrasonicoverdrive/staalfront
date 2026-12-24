//! `--woods LIST` (WP11.20w-1): which of the cures of a wood's cost are on, so that one binary can measure each of
//! them alone (`docs/rules/foliage_look.md` "What a wood costs", `scripts/woods_cost.py`). A cure can only be
//! switched off here: its numbers are those of `foliage_look.ron` and `models.ron`.

use sf_data::foliage_look::{Cost, FoliageLook};

/// The cures, each on (as the shipped files have it) or off (as it was before WP11.20w-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WoodCures {
    /// `levels`: the plants' own switch sizes in `models.ron`.
    pub levels: bool,
    /// `skip`: `cost.skip_uncovered`.
    pub skip: bool,
    /// `shadow`: `cost.shadow_level`.
    pub shadow: bool,
    /// `taps`: `cost.shadow_taps`.
    pub taps: bool,
    /// `order`: `cost.near_to_far`.
    pub order: bool,
}

/// The names of the cures on the command line, in the order of the work package.
pub const NAMES: [&str; 5] = ["levels", "skip", "shadow", "taps", "order"];

impl WoodCures {
    pub const ALL: WoodCures = WoodCures {
        levels: true,
        skip: true,
        shadow: true,
        taps: true,
        order: true,
    };
    pub const NONE: WoodCures = WoodCures {
        levels: false,
        skip: false,
        shadow: false,
        taps: false,
        order: false,
    };

    /// `all`, `none`, or the names of the cures that are on, with commas between them.
    ///
    /// # Errors
    /// The name that is no cure.
    pub fn parse(list: &str) -> Result<WoodCures, String> {
        match list {
            "all" => return Ok(WoodCures::ALL),
            "none" => return Ok(WoodCures::NONE),
            _ => {}
        }
        let mut on = WoodCures::NONE;
        for name in list.split(',') {
            match name {
                "levels" => on.levels = true,
                "skip" => on.skip = true,
                "shadow" => on.shadow = true,
                "taps" => on.taps = true,
                "order" => on.order = true,
                other => {
                    return Err(format!(
                        "{other:?} is no cure: expected all, none or some of {}",
                        NAMES.join(",")
                    ));
                }
            }
        }
        Ok(on)
    }

    /// `look` with the cures that are off as they were before.
    pub fn look(self, mut look: FoliageLook) -> FoliageLook {
        let shipped = look.cost;
        let pick = |on: bool, a: u8, b: u8| if on { a } else { b };
        look.cost = Cost {
            skip_uncovered: self.skip && shipped.skip_uncovered,
            shadow_level: pick(self.shadow, shipped.shadow_level, Cost::NONE.shadow_level),
            shadow_taps: pick(self.taps, shipped.shadow_taps, Cost::NONE.shadow_taps),
            near_to_far: self.order && shipped.near_to_far,
        };
        look
    }

    /// The text of `models.ron`, without the switch sizes of single models when `levels` is off.
    pub fn models_ron(self, text: String) -> String {
        if self.levels {
            return text;
        }
        const OWN: &str = ", lod_px: [";
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(at) = rest.find(OWN) {
            out.push_str(&rest[..at]);
            let tail = &rest[at + OWN.len()..];
            rest = tail.find(']').map_or("", |end| &tail[end + 1..]);
        }
        out.push_str(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_render::glb::parse_pack_file;

    #[test]
    fn a_list_names_the_cures_that_are_on() {
        assert_eq!(WoodCures::parse("all"), Ok(WoodCures::ALL));
        assert_eq!(WoodCures::parse("none"), Ok(WoodCures::NONE));
        assert_eq!(WoodCures::parse(&NAMES.join(",")), Ok(WoodCures::ALL));
        for name in NAMES {
            let one = WoodCures::parse(name).unwrap();
            let on = [one.levels, one.skip, one.shadow, one.taps, one.order];
            assert_eq!(on, NAMES.map(|n| n == name), "{name}");
        }
        for bad in ["", "leaves", "taps,", "taps, skip"] {
            assert!(
                WoodCures::parse(bad).unwrap_err().contains("no cure"),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_cure_that_is_off_is_the_look_of_before_and_the_rest_the_shipped_one() {
        let shipped = FoliageLook::embedded();
        assert_eq!(WoodCures::ALL.look(shipped), shipped);
        let none = WoodCures::NONE.look(shipped);
        assert_eq!(none.cost, Cost::NONE);
        assert_eq!((none.wind, none.cutout), (shipped.wind, shipped.cutout));
        // Every cure of the look changes the shipped file, or measuring it would compare a thing with itself.
        for name in &NAMES[1..] {
            let one = WoodCures::parse(name).unwrap().look(shipped);
            assert_ne!(one.cost, Cost::NONE, "{name}");
        }
    }

    #[test]
    fn without_the_levels_every_model_switches_at_the_sizes_of_its_pack() {
        let text = include_str!("../../../assets/config/models.ron");
        let own = |text: &str| -> usize {
            let file = parse_pack_file(text).unwrap();
            let models = file.packs.values().flat_map(|p| &p.models);
            models.filter(|m| !m.lod_px.is_empty()).count()
        };
        let models = |text: &str| -> usize {
            let file = parse_pack_file(text).unwrap();
            file.packs.values().map(|p| p.models.len()).sum()
        };
        assert_eq!(own(text), 16);
        assert_eq!(WoodCures::ALL.models_ron(text.to_owned()), text);
        let without = WoodCures::NONE.models_ron(text.to_owned());
        assert_eq!(own(&without), 0);
        assert_eq!(models(&without), models(text));
        let packs = |t: &str| parse_pack_file(t).unwrap().packs["set_v6"].lod_px.clone();
        assert_eq!(packs(&without), packs(text));
    }
}
