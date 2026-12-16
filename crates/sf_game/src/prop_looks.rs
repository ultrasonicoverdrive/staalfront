//! How the map props are drawn (WP11.14e): a placeholder primitive per kind of `prop_defs.ron` while it stands and
//! one for what it leaves once it fell, and the colours they are drawn in. The numbers live in
//! `assets/config/prop_looks.ron`, compiled in and checked when it is parsed. Presentation only: nothing here
//! reaches the simulation. `docs/rules/props.md`, "In the game".

use std::sync::OnceLock;

use serde::Deserialize;
use sf_data::props::PropDefs;
use sf_data::units::ModelShape;

/// The text of `assets/config/prop_looks.ron`, compiled in.
pub const EMBEDDED_PROP_LOOKS: &str = include_str!("../../../assets/config/prop_looks.ron");

/// The largest side of a look, in centimetres (50 m: the largest footprint of `prop_defs.ron` is 15 cells of 4 m,
/// and a look may stand out over it a little).
pub const MAX_SIZE_CM: u32 = 5000;

/// The most colours the file may name.
pub const MAX_COLOURS: usize = 32;

/// One colour.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PropColour {
    /// The name a look uses.
    pub id: String,
    /// sRGB.
    pub srgb: (u8, u8, u8),
}

/// One look: a primitive, its size and its colour.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// The primitive.
    pub shape: ModelShape,
    /// Centimetres along the prop's facing, up, and across.
    pub size_cm: (u32, u32, u32),
    /// A colour of [`PropLooks::colours`].
    pub colour: String,
}

/// The looks of one kind.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KindLooks {
    /// The kind's id in `prop_defs.ron`.
    pub id: String,
    /// While it stands.
    pub standing: Look,
    /// Once it fell; `None` draws nothing.
    pub down: Option<Look>,
}

/// The whole of `prop_looks.ron`, checked.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PropLooks {
    /// The colours, in the order they are appended to the palette.
    pub colours: Vec<PropColour>,
    /// The looks, one entry per kind of the definitions.
    pub props: Vec<KindLooks>,
}

impl PropLooks {
    /// Parses `text` and checks it against `defs`: 1 to [`MAX_COLOURS`] colours with distinct non-empty ids; one
    /// entry for every kind of `defs` and none other, each once; every colour named is listed; every side of every
    /// size `1..=`[`MAX_SIZE_CM`].
    pub fn from_ron(text: &str, defs: &PropDefs) -> Result<PropLooks, String> {
        let looks: PropLooks = ron::from_str(text).map_err(|e| e.to_string())?;
        looks.check(defs)?;
        Ok(looks)
    }

    /// The compiled-in `prop_looks.ron`, checked against the shipped `prop_defs.ron`. A test keeps it valid.
    pub fn shipped() -> &'static PropLooks {
        static SHIPPED: OnceLock<PropLooks> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            PropLooks::from_ron(EMBEDDED_PROP_LOOKS, &PropDefs::embedded())
                .unwrap_or_else(|e| panic!("assets/config/prop_looks.ron: {e}"))
        })
    }

    fn check(&self, defs: &PropDefs) -> Result<(), String> {
        let n = self.colours.len();
        if n == 0 || n > MAX_COLOURS {
            return Err(format!("colours: {n}, want 1 to {MAX_COLOURS}"));
        }
        for (i, c) in self.colours.iter().enumerate() {
            if c.id.is_empty() || self.colours[..i].iter().any(|o| o.id == c.id) {
                return Err(format!("colours[{i}]: id \"{}\" empty or twice", c.id));
            }
        }
        for (i, k) in self.props.iter().enumerate() {
            if defs.get(&k.id).is_none() {
                return Err(format!(
                    "props[{i}]: \"{}\" is no kind of prop_defs.ron",
                    k.id
                ));
            }
            if self.props[..i].iter().any(|o| o.id == k.id) {
                return Err(format!("props[{i}]: \"{}\" twice", k.id));
            }
            for (part, look) in [("standing", Some(&k.standing)), ("down", k.down.as_ref())] {
                let Some(look) = look else { continue };
                let (x, y, z) = look.size_cm;
                if [x, y, z].iter().any(|v| !(1..=MAX_SIZE_CM).contains(v)) {
                    return Err(format!(
                        "{} {part}: size_cm ({x}, {y}, {z}), each side must be 1 to {MAX_SIZE_CM}",
                        k.id
                    ));
                }
                if self.colour_index(&look.colour).is_none() {
                    return Err(format!(
                        "{} {part}: colour \"{}\" is not in colours",
                        k.id, look.colour
                    ));
                }
            }
        }
        if let Some(d) = defs
            .props
            .iter()
            .find(|d| !self.props.iter().any(|k| k.id == d.id))
        {
            return Err(format!("props: no look for \"{}\"", d.id));
        }
        Ok(())
    }

    /// The place of the colour `id` in [`PropLooks::colours`].
    pub fn colour_index(&self, id: &str) -> Option<usize> {
        self.colours.iter().position(|c| c.id == id)
    }

    /// The looks of the kind `id`.
    pub fn get(&self, id: &str) -> Option<&KindLooks> {
        self.props.iter().find(|k| k.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs() -> PropDefs {
        PropDefs::embedded()
    }

    #[test]
    fn the_shipped_file_is_valid_and_its_values_are_pinned() {
        let l = PropLooks::shipped();
        assert_eq!(l.colours.len(), 8);
        assert_eq!(
            l.colours[0],
            PropColour {
                id: "foliage".into(),
                srgb: (62, 84, 48)
            }
        );
        assert_eq!(
            l.colours[7],
            PropColour {
                id: "steel".into(),
                srgb: (78, 78, 80)
            }
        );
        assert_eq!(l.props.len(), 13);
        let pine = l.get("pine").unwrap();
        assert_eq!(pine.standing.shape, ModelShape::Cone);
        assert_eq!(pine.standing.size_cm, (320, 900, 320));
        assert_eq!(pine.standing.colour, "foliage");
        let trunk = pine.down.as_ref().unwrap();
        assert_eq!(
            (trunk.shape, trunk.size_cm),
            (ModelShape::Cube, (800, 50, 50))
        );
        assert_eq!(trunk.colour, "wood");
        let house = l.get("house_large").unwrap();
        assert_eq!(house.standing.size_cm, (1150, 650, 750));
        assert_eq!(house.down.as_ref().unwrap().size_cm, (1180, 150, 780));
        assert_eq!(l.get("hedge").unwrap().standing.size_cm, (400, 150, 120));
        assert_eq!(l.get("rock_large").unwrap().down, None);
        assert_eq!(l.get("tank_trap").unwrap().standing.shape, ModelShape::Cone);
    }

    fn with(old: &str, new: &str) -> Result<PropLooks, String> {
        assert!(EMBEDDED_PROP_LOOKS.contains(old), "{old}");
        PropLooks::from_ron(&EMBEDDED_PROP_LOOKS.replacen(old, new, 1), &defs())
    }

    #[test]
    fn every_check_refuses_with_the_field_named() {
        let e = with("(id: \"cliff\"", "(id: \"cliffs\"").unwrap_err();
        assert!(e.contains("cliffs") && e.contains("prop_defs"), "{e}");
        let e = with(
            "        (id: \"tank_trap\", standing: (shape: Cone, size_cm: (200, 150, 200), colour: \"steel\"), down: None),\n",
            "",
        )
        .unwrap_err();
        assert!(e.contains("no look for \"tank_trap\""), "{e}");
        let e = with("(id: \"cliff\"", "(id: \"pine\"").unwrap_err();
        assert!(e.contains("pine") && e.contains("twice"), "{e}");
        let e = with("(320, 900, 320)", "(320, 0, 320)").unwrap_err();
        assert!(e.contains("pine standing") && e.contains("size_cm"), "{e}");
        let e = with("(800, 50, 50)", "(800, 50, 5001)").unwrap_err();
        assert!(e.contains("pine down"), "{e}");
        let e = with(
            "colour: \"steel\"), down: None",
            "colour: \"chrome\"), down: None",
        )
        .unwrap_err();
        assert!(
            e.contains("tank_trap standing") && e.contains("chrome"),
            "{e}"
        );
        let e = with("(id: \"hedge\", srgb", "(id: \"foliage\", srgb").unwrap_err();
        assert!(e.contains("colours[1]"), "{e}");
    }
}
