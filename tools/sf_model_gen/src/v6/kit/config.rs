//! The numbers of the vehicle kit, read from `assets/design/model_paint_vehicle.ron` (compiled in) and checked when
//! they load (PLAN section 5 rule 6: presentation data lives in RON, not in constants).

use serde::Deserialize;

use crate::kit::Lod;
use crate::paint::config::VehicleLayers;

/// The shipped file.
pub const VEHICLE_RON: &str = include_str!("../../../../../assets/design/model_paint_vehicle.ron");

/// One row of the per-piece level table.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PieceRule {
    pub name: String,
    /// The piece is built in every level up to this one.
    pub last_level: u8,
    /// Corners of its round parts at level 0 (a power of two); 0 = no round part.
    pub segs: u32,
}

impl PieceRule {
    /// Whether the piece is built at `lod`.
    pub fn on(&self, lod: Lod) -> bool {
        lod.0 <= self.last_level
    }

    /// Corners of the round parts at `lod`: halved per level, at least 4.
    pub fn segs_at(&self, lod: Lod) -> u32 {
        (self.segs >> lod.0).max(4)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RoadWheel {
    pub radius_mm: i32,
    pub width_mm: i32,
    pub rim_mm: i32,
    pub hub_radius_mm: i32,
    pub hub_height_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sprocket {
    pub radius_mm: i32,
    pub width_mm: i32,
    pub dish_mm: i32,
    pub teeth: u32,
    pub tooth_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Wheel {
    pub radius_mm: i32,
    pub width_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub thickness_mm: i32,
    pub shoe_tone: u16,
    pub shoe_mm: i32,
    pub shoe_len_mm: i32,
    pub shoe_pitch_mm: i32,
    pub sag_mm: i32,
    pub arc_shoes: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tread {
    pub ribs: u32,
    pub rib_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Gear {
    pub road_wheel: RoadWheel,
    pub sprocket: Sprocket,
    pub idler: Wheel,
    pub return_roller: Wheel,
    pub track: Track,
    pub tyre_tread: Tread,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Plates {
    pub bevel_mm: i32,
    pub skirt_mm: i32,
    pub skirt_gap_mm: i32,
    pub headlight_mm: (i32, i32, i32),
    pub grille_bar_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Stowage {
    pub jerrycan: (i32, i32, i32),
    pub crate_box: (i32, i32, i32),
    pub bedroll: (i32, i32),
    pub drum: (i32, i32),
    pub tarp_mm: i32,
    pub spare_link_mm: (i32, i32, i32),
    pub antenna_mm: i32,
    pub dish_mm: i32,
    pub tube_mm: (i32, i32),
    pub pipe_mm: i32,
    pub cupola_mm: (i32, i32),
    pub mg_mm: (i32, i32),
    pub tool_mm: (i32, i32),
}

/// The whole file.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VehicleConfig {
    pub budget: (u32, u32, u32),
    pub pieces: Vec<PieceRule>,
    pub gear: Gear,
    pub plates: Plates,
    pub stowage: Stowage,
    pub paint: VehicleLayers,
}

fn within(name: &str, v: i64, lo: i64, hi: i64) -> Result<(), String> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} = {v}: must be {lo} to {hi}"))
    }
}

impl VehicleConfig {
    /// Parse and range-check the file.
    ///
    /// # Errors
    /// Text naming the field when it does not parse or is out of range.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: VehicleConfig = ron::from_str(text).map_err(|e| e.to_string())?;
        c.check()?;
        Ok(c)
    }

    /// The shipped config.
    ///
    /// # Panics
    /// When the shipped file does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(VEHICLE_RON).expect("assets/design/model_paint_vehicle.ron")
    }

    /// The level rule of a piece.
    ///
    /// # Panics
    /// When the table has no such piece (a recipe asked for a name the file lacks).
    pub fn rule(&self, name: &str) -> &PieceRule {
        self.pieces
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("model_paint_vehicle.ron has no piece `{name}`"))
    }

    fn check(&self) -> Result<(), String> {
        for (n, v) in [
            ("budget.0", self.budget.0),
            ("budget.1", self.budget.1),
            ("budget.2", self.budget.2),
        ] {
            within(n, i64::from(v), 10, 100_000)?;
        }
        if !(self.budget.0 > self.budget.1 && self.budget.1 > self.budget.2) {
            return Err("budget: must fall from level 0 to level 2".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for p in &self.pieces {
            if !seen.insert(p.name.as_str()) {
                return Err(format!("pieces: `{}` twice", p.name));
            }
            within("pieces.last_level", i64::from(p.last_level), 0, 2)?;
            if p.segs != 0 && !(p.segs.is_power_of_two() && (4..=64).contains(&p.segs)) {
                return Err(format!(
                    "pieces.{}.segs = {}: 0 or a power of two from 4 to 64",
                    p.name, p.segs
                ));
            }
        }
        let g = &self.gear;
        let w = &g.road_wheel;
        within("road_wheel.radius_mm", i64::from(w.radius_mm), 50, 2000)?;
        within("road_wheel.width_mm", i64::from(w.width_mm), 20, 1000)?;
        within(
            "road_wheel.rim_mm",
            i64::from(w.rim_mm),
            10,
            i64::from(w.radius_mm),
        )?;
        within(
            "road_wheel.hub_radius_mm",
            i64::from(w.hub_radius_mm),
            10,
            i64::from(w.radius_mm - w.rim_mm),
        )?;
        // The sheet test counts the road wheels as the metal discs of one size: the hub boss must be
        // clearly smaller than the wheel's face, or the two would be one size.
        if w.hub_radius_mm * 10 >= (w.radius_mm - w.rim_mm) * 9 {
            return Err("road_wheel.hub_radius_mm: not clearly under the face".into());
        }
        within(
            "road_wheel.hub_height_mm",
            i64::from(w.hub_height_mm),
            1,
            300,
        )?;
        let s = &g.sprocket;
        within("sprocket.radius_mm", i64::from(s.radius_mm), 50, 2000)?;
        within("sprocket.width_mm", i64::from(s.width_mm), 20, 1000)?;
        within("sprocket.dish_mm", i64::from(s.dish_mm), 1, 300)?;
        if !(s.teeth.is_power_of_two() && (8..=32).contains(&s.teeth)) {
            return Err(format!("sprocket.teeth = {}: 8, 16 or 32", s.teeth));
        }
        within("sprocket.tooth_mm", i64::from(s.tooth_mm), 5, 300)?;
        for (n, x) in [("idler", &g.idler), ("return_roller", &g.return_roller)] {
            within(&format!("{n}.radius_mm"), i64::from(x.radius_mm), 20, 2000)?;
            within(&format!("{n}.width_mm"), i64::from(x.width_mm), 10, 1000)?;
        }
        let t = &g.track;
        within("track.thickness_mm", i64::from(t.thickness_mm), 10, 300)?;
        within("track.shoe_tone", i64::from(t.shoe_tone), 1, 1000)?;
        within("track.shoe_mm", i64::from(t.shoe_mm), 5, 200)?;
        within("track.shoe_len_mm", i64::from(t.shoe_len_mm), 50, 1000)?;
        within("track.shoe_pitch_mm", i64::from(t.shoe_pitch_mm), 70, 3000)?;
        if t.shoe_pitch_mm < t.shoe_len_mm + 20 {
            return Err("track.shoe_pitch_mm: shoes would touch".into());
        }
        within("track.sag_mm", i64::from(t.sag_mm), 0, 300)?;
        within("track.arc_shoes", i64::from(t.arc_shoes), 1, 5)?;
        if !(g.tyre_tread.ribs.is_power_of_two() && (8..=32).contains(&g.tyre_tread.ribs)) {
            return Err("tyre_tread.ribs: 8, 16 or 32".into());
        }
        within("tyre_tread.rib_mm", i64::from(g.tyre_tread.rib_mm), 2, 100)?;
        let p = &self.plates;
        within("plates.bevel_mm", i64::from(p.bevel_mm), 0, 200)?;
        within("plates.skirt_mm", i64::from(p.skirt_mm), 10, 300)?;
        within("plates.skirt_gap_mm", i64::from(p.skirt_gap_mm), 0, 200)?;
        let o = &self.stowage;
        for (n, v) in [
            ("jerrycan", [o.jerrycan.0, o.jerrycan.1, o.jerrycan.2]),
            ("crate", [o.crate_box.0, o.crate_box.1, o.crate_box.2]),
            (
                "spare_link_mm",
                [o.spare_link_mm.0, o.spare_link_mm.1, o.spare_link_mm.2],
            ),
        ] {
            for x in v {
                within(&format!("stowage.{n}"), i64::from(x), 10, 3000)?;
            }
        }
        within("stowage.bedroll.0", i64::from(o.bedroll.0), 20, 600)?;
        within("stowage.bedroll.1", i64::from(o.bedroll.1), 100, 3000)?;
        within("stowage.drum.0", i64::from(o.drum.0), 50, 800)?;
        within("stowage.drum.1", i64::from(o.drum.1), 200, 3000)?;
        within("stowage.tarp_mm", i64::from(o.tarp_mm), 5, 200)?;
        within("stowage.antenna_mm", i64::from(o.antenna_mm), 2, 100)?;
        within("stowage.dish_mm", i64::from(o.dish_mm), 40, 800)?;
        within("stowage.tube_mm.0", i64::from(o.tube_mm.0), 10, 200)?;
        within("stowage.tube_mm.1", i64::from(o.tube_mm.1), 50, 1500)?;
        within("stowage.pipe_mm", i64::from(o.pipe_mm), 10, 300)?;
        within("stowage.cupola_mm.0", i64::from(o.cupola_mm.0), 100, 800)?;
        within("stowage.cupola_mm.1", i64::from(o.cupola_mm.1), 30, 500)?;
        within("stowage.mg_mm.0", i64::from(o.mg_mm.0), 5, 100)?;
        within("stowage.mg_mm.1", i64::from(o.mg_mm.1), 100, 1500)?;
        within("stowage.tool_mm.0", i64::from(o.tool_mm.0), 100, 2000)?;
        within("stowage.tool_mm.1", i64::from(o.tool_mm.1), 20, 600)?;
        within("plates.headlight_x", i64::from(p.headlight_mm.0), 10, 500)?;
        within("plates.headlight_y", i64::from(p.headlight_mm.1), 10, 500)?;
        within("plates.headlight_z", i64::from(p.headlight_mm.2), 10, 500)?;
        within("plates.grille_bar_mm", i64::from(p.grille_bar_mm), 5, 200)?;
        self.paint.check()
    }
}
