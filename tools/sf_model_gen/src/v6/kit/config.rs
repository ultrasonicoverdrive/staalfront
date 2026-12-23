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

/// The look of one faction's heavy tank (WP11.12j), see the file's `tanks`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TankLook {
    /// `(radius, x)` points of the barrel's profile from the breech.
    pub barrel: Vec<(i32, i32)>,
    /// Corners of the barrel's round part at level 0 (a power of two).
    pub barrel_segs: u32,
    /// The muzzle brake's `(radius, length)`.
    pub brake: (i32, i32),
    pub deck_half_z: i32,
    pub deck_stripes: Vec<(i32, i32)>,
    pub roof_half_z: i32,
    pub roof_stripes: Vec<(i32, i32)>,
    pub flank_stripes: Vec<(i32, i32)>,
    /// One band down each hull side: `(x0, width, slant)` in mm, the slant being how far the top edge is further
    /// forward than the bottom edge (a diagonal band); a width of 0 means none (G-C1, 17-12-2026).
    pub side_band: (i32, i32, i32),
    /// One band across the glacis plate: its `(x0, x1)`; `(0, 0)` means none.
    pub glacis_band: (i32, i32),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tanks {
    pub meridian: TankLook,
    pub veyran: TankLook,
}

/// The look of one more tracked vehicle (WP11.12j2: the light tanks, the siege artillery and the harvesters), by stem:
/// how big its running gear is next to the kit's, its barrel (a profile of `(radius, x from the breech)`, the muzzle
/// brake and the muzzle anchor's `x`; an empty profile means no barrel) and its team stripes. What the stripes lie on
/// is said per kind in `v6/tracked.rs`: the light tank's `deck_stripes` run across the hull deck, `roof_stripes`
/// across the turret roof, `flank_stripes` down the turret walls; the siege artillery's across the rear deck, across
/// the casemate roof and down the casemate walls; the harvester's across the bonnet, across the cab roof and down
/// the bin's walls.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UnitLook {
    pub stem: String,
    /// The kit's wheels, sprocket, idler and roller made this many permille as big.
    pub gear_permille: i32,
    pub barrel: Vec<(i32, i32)>,
    pub barrel_segs: u32,
    /// The muzzle brake's `(radius, length)`; `(0, 0)` for none.
    pub brake: (i32, i32),
    /// The muzzle anchor's `x` from the barrel node; 0 when there is no barrel.
    pub muzzle_x: i32,
    pub deck_half_z: i32,
    pub deck_stripes: Vec<(i32, i32)>,
    pub roof_half_z: i32,
    pub roof_stripes: Vec<(i32, i32)>,
    pub flank_stripes: Vec<(i32, i32)>,
    /// As [`TankLook::side_band`].
    pub side_band: (i32, i32, i32),
    /// As [`TankLook::glacis_band`].
    pub glacis_band: (i32, i32),
}

/// A side band and a glacis band must be 0 (none) or 1 to 1200 mm wide (G-C1).
fn check_bands(what: &str, side: (i32, i32, i32), glacis: (i32, i32)) -> Result<(), String> {
    if !(0..=1200).contains(&side.1) || side.2.abs() > 1200 {
        return Err(format!(
            "{what}.side_band: {side:?} must be 0 to 1200 wide with a slant of at most 1200 (G-C1)"
        ));
    }
    if glacis != (0, 0) && (glacis.1 <= glacis.0 || glacis.1 - glacis.0 > 1200) {
        return Err(format!(
            "{what}.glacis_band: {glacis:?} must be (0, 0) or 1 to 1200 wide (G-C1)"
        ));
    }
    Ok(())
}

impl UnitLook {
    fn check(&self) -> Result<(), String> {
        let n = &self.stem;
        within(
            &format!("units.{n}.gear_permille"),
            i64::from(self.gear_permille),
            300,
            1000,
        )?;
        if self.barrel.is_empty() {
            if self.muzzle_x != 0 || self.brake != (0, 0) {
                return Err(format!("units.{n}: no barrel, but a muzzle or a brake"));
            }
        } else {
            if self.barrel.len() < 2 || self.barrel[0].1 != 0 {
                return Err(format!(
                    "units.{n}.barrel: at least two points, the first at x 0"
                ));
            }
            for w in self.barrel.windows(2) {
                if w[1].1 <= w[0].1 {
                    return Err(format!("units.{n}.barrel: x must rise"));
                }
            }
            for (r, _) in &self.barrel {
                within(&format!("units.{n}.barrel radius"), i64::from(*r), 30, 400)?;
            }
            let end = self.barrel.last().map_or(0, |p| p.1);
            // A brake ends 20 mm past its length; the muzzle anchor sits at the end of barrel plus brake.
            let tip = if self.brake.1 > 0 {
                end + self.brake.1 + 20
            } else {
                end
            };
            if tip != self.muzzle_x {
                return Err(format!(
                    "units.{n}: barrel end {end} + brake {} gives {tip}, the muzzle anchor is at {}",
                    self.brake.1, self.muzzle_x
                ));
            }
            if !(self.barrel_segs.is_power_of_two() && (8..=32).contains(&self.barrel_segs)) {
                return Err(format!("units.{n}.barrel_segs: 8, 16 or 32"));
            }
            if self.brake.1 > 0 {
                within(
                    &format!("units.{n}.brake.0"),
                    i64::from(self.brake.0),
                    30,
                    400,
                )?;
            }
        }
        within(
            &format!("units.{n}.deck_half_z"),
            i64::from(self.deck_half_z),
            100,
            2000,
        )?;
        within(
            &format!("units.{n}.roof_half_z"),
            i64::from(self.roof_half_z),
            100,
            2000,
        )?;
        for (f, v) in [
            ("deck_stripes", &self.deck_stripes),
            ("roof_stripes", &self.roof_stripes),
            ("flank_stripes", &self.flank_stripes),
        ] {
            for (a, b) in v {
                if b <= a || b - a > 1200 {
                    return Err(format!(
                        "units.{n}.{f}: ({a}, {b}) must be 1 to 1200 wide (G-C1)"
                    ));
                }
            }
        }
        check_bands(&format!("units.{n}"), self.side_band, self.glacis_band)
    }
}

/// The layout of one wheeled vehicle or vessel of WP11.12k, by stem: the tyres, the axles and the numbers the
/// recipe reads (`dims`, by name), the team stripes (`stripes`, by name; what a name lies on is said in
/// `v6/wheeled.rs` and `v6/vessels.rs`) and, for the gunboat, the barrel. Every stripe is 1 to 1200 mm wide (G-C1).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HullLook {
    pub stem: String,
    /// Tyre radius and width; `(0, 0)` for a vessel.
    pub tyre: (i32, i32),
    /// The outer face of the tyres (half the track), 0 for a vessel.
    pub z_out: i32,
    /// The axles' `x`, front last; empty for a vessel.
    pub axles: Vec<i32>,
    pub dims: Vec<(String, i32)>,
    pub stripes: Vec<(String, Vec<(i32, i32)>)>,
    /// A barrel as in [`UnitLook::barrel`] (the gunboat's); empty for none.
    pub barrel: Vec<(i32, i32)>,
    pub barrel_segs: u32,
    /// The muzzle anchor's `x` from the barrel node (the barrel's end); 0 without a barrel.
    pub muzzle_x: i32,
}

impl HullLook {
    /// A named number of the layout.
    ///
    /// # Panics
    /// When the file has no such name for this stem (a test pins the names).
    pub fn dim(&self, name: &str) -> i32 {
        self.dims
            .iter()
            .find(|d| d.0 == name)
            .unwrap_or_else(|| panic!("hulls.{}: no dim `{name}`", self.stem))
            .1
    }

    /// The stripes of a named group, `(x0, x1)` each.
    ///
    /// # Panics
    /// When the file has no such group for this stem.
    pub fn stripes(&self, name: &str) -> &[(i32, i32)] {
        &self
            .stripes
            .iter()
            .find(|d| d.0 == name)
            .unwrap_or_else(|| panic!("hulls.{}: no stripes `{name}`", self.stem))
            .1
    }

    fn check(&self) -> Result<(), String> {
        let n = &self.stem;
        if self.tyre != (0, 0) {
            within(
                &format!("hulls.{n}.tyre.0"),
                i64::from(self.tyre.0),
                100,
                1000,
            )?;
            within(
                &format!("hulls.{n}.tyre.1"),
                i64::from(self.tyre.1),
                50,
                800,
            )?;
            within(
                &format!("hulls.{n}.z_out"),
                i64::from(self.z_out),
                500,
                2000,
            )?;
            if self.axles.len() < 2 || self.axles.windows(2).any(|w| w[1] <= w[0]) {
                return Err(format!("hulls.{n}.axles: at least two, rising"));
            }
        } else if !self.axles.is_empty() || self.z_out != 0 {
            return Err(format!("hulls.{n}: a vessel has no tyres, axles or z_out"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (name, _) in &self.dims {
            if !seen.insert(name.as_str()) {
                return Err(format!("hulls.{n}.dims: `{name}` twice"));
            }
        }
        for (g, v) in &self.stripes {
            for (a, b) in v {
                if b <= a || b - a > 1200 {
                    return Err(format!(
                        "hulls.{n}.stripes.{g}: ({a}, {b}) must be 1 to 1200 wide (G-C1)"
                    ));
                }
            }
        }
        if self.barrel.is_empty() {
            if self.muzzle_x != 0 {
                return Err(format!("hulls.{n}: no barrel, but a muzzle"));
            }
        } else {
            if self.barrel.len() < 2 || self.barrel[0].1 != 0 {
                return Err(format!(
                    "hulls.{n}.barrel: at least two points, the first at x 0"
                ));
            }
            if self.barrel.windows(2).any(|w| w[1].1 <= w[0].1) {
                return Err(format!("hulls.{n}.barrel: x must rise"));
            }
            let end = self.barrel.last().map_or(0, |p| p.1);
            if end != self.muzzle_x {
                return Err(format!(
                    "hulls.{n}: barrel end {end}, the muzzle anchor is at {}",
                    self.muzzle_x
                ));
            }
            if !(self.barrel_segs.is_power_of_two() && (8..=32).contains(&self.barrel_segs)) {
                return Err(format!("hulls.{n}.barrel_segs: 8, 16 or 32"));
            }
        }
        Ok(())
    }
}

/// One lump of ore of a load, millimetres in the frame of the node `load` (the middle of the bin, at the line
/// where a full heap meets the walls).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Lump {
    /// The middle of its foot (x, y, z); the foot is sunk in the earth.
    pub at: (i32, i32, i32),
    /// Its radius and height.
    pub r: i32,
    pub h: i32,
    /// How it is turned, in 64ths of a circle.
    pub turn: i32,
    /// In the lighter shade.
    pub light: bool,
}

/// The heap of ore of a full harvester and the bin it lies in (`v6::load`).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoadModel {
    /// The height of the bin's floor.
    pub floor_y: i32,
    /// The middle of the bin and the height where a full heap meets its walls: the place of the node.
    pub at: (i32, i32),
    /// The colours as permille of the ore's one colour (`stone_color` of `terrain_look.ron`), per channel.
    pub stone: (i32, i32, i32),
    pub light: (i32, i32, i32),
    pub bed: (i32, i32, i32),
    /// The earth the lumps lie in: (x, height of its crest) from the rear to the front, how far it reaches to the
    /// sides, and how much its four corners are pulled in (the bin's corners are cut).
    pub bed_crest: Vec<(i32, i32)>,
    pub bed_half_z: i32,
    pub bed_corner: i32,
    /// Lumps of the far levels: the first so many of the list.
    pub far_lumps: (usize, usize),
    /// How many of the first lumps have five sides in the full model (the rest have four).
    pub five_sided: usize,
    /// The big ones first: the far levels keep the start of the list.
    pub lumps: Vec<Lump>,
}

impl LoadModel {
    fn check(&self) -> Result<(), String> {
        let l =
            |n: &str, v: i32, lo: i64, hi: i64| within(&format!("load.{n}"), i64::from(v), lo, hi);
        l("floor_y", self.floor_y, 1000, 2500)?;
        l("at.1", self.at.1, i64::from(self.floor_y), 2690)?;
        for (n, c) in [
            ("stone", self.stone),
            ("light", self.light),
            ("bed", self.bed),
        ] {
            for v in [c.0, c.1, c.2] {
                l(n, v, 0, 1500)?;
            }
        }
        if self.bed_crest.len() < 3 || self.bed_crest.windows(2).any(|w| w[1].0 <= w[0].0) {
            return Err("load.bed_crest: at least three points, x rising".into());
        }
        for (x, y) in &self.bed_crest {
            l("bed_crest x", *x, -2000, 2000)?;
            l("bed_crest y", *y, 0, 600)?;
        }
        l("bed_half_z", self.bed_half_z, 100, 2000)?;
        l("bed_corner", self.bed_corner, 0, 500)?;
        let n = self.lumps.len();
        if !(self.far_lumps.1 <= self.far_lumps.0 && self.far_lumps.0 <= n && self.five_sided <= n)
        {
            return Err(format!(
                "load.far_lumps, load.five_sided: more than the {n} lumps, or rising"
            ));
        }
        for p in &self.lumps {
            l("lumps.r", p.r, 50, 600)?;
            l("lumps.h", p.h, 50, 600)?;
            l("lumps.turn", p.turn, 0, 63)?;
        }
        Ok(())
    }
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
    pub tanks: Tanks,
    pub units: Vec<UnitLook>,
    pub hulls: Vec<HullLook>,
    /// The ore in the bin of the harvesters.
    pub load: LoadModel,
    pub paint: VehicleLayers,
}

impl TankLook {
    fn check(&self, name: &str) -> Result<(), String> {
        if self.barrel.len() < 2 || self.barrel[0].1 != 0 {
            return Err(format!(
                "tanks.{name}.barrel: at least two points, the first at x 0"
            ));
        }
        for w in self.barrel.windows(2) {
            if w[1].1 <= w[0].1 {
                return Err(format!("tanks.{name}.barrel: x must rise"));
            }
        }
        for (r, _) in &self.barrel {
            within(
                &format!("tanks.{name}.barrel radius"),
                i64::from(*r),
                30,
                400,
            )?;
        }
        let end = self.barrel.last().map_or(0, |p| p.1);
        // The brake ends 20 mm past its length; the muzzle anchors of the node tree are at x 2870.
        if end + self.brake.1 + 20 != 2870 {
            return Err(format!(
                "tanks.{name}: barrel end {end} + brake {} + 20 must be 2870 (the muzzle anchors)",
                self.brake.1
            ));
        }
        if !(self.barrel_segs.is_power_of_two() && (8..=32).contains(&self.barrel_segs)) {
            return Err(format!("tanks.{name}.barrel_segs: 8, 16 or 32"));
        }
        within(
            &format!("tanks.{name}.brake.0"),
            i64::from(self.brake.0),
            30,
            400,
        )?;
        within(
            &format!("tanks.{name}.deck_half_z"),
            i64::from(self.deck_half_z),
            100,
            1800,
        )?;
        within(
            &format!("tanks.{name}.roof_half_z"),
            i64::from(self.roof_half_z),
            100,
            1200,
        )?;
        for (n, v) in [
            ("deck_stripes", &self.deck_stripes),
            ("roof_stripes", &self.roof_stripes),
            ("flank_stripes", &self.flank_stripes),
        ] {
            for (a, b) in v {
                if b <= a || b - a > 1200 {
                    return Err(format!(
                        "tanks.{name}.{n}: ({a}, {b}) must be 1 to 1200 wide (G-C1)"
                    ));
                }
            }
        }
        check_bands(&format!("tanks.{name}"), self.side_band, self.glacis_band)
    }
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

    /// The look of the heavy tank of the round (Meridian) or the angular (Veyran) style.
    pub fn tank(&self, round: bool) -> &TankLook {
        if round {
            &self.tanks.meridian
        } else {
            &self.tanks.veyran
        }
    }

    /// The look of a vehicle of `units` by its stem.
    ///
    /// # Panics
    /// When the file has no such stem (a test pins the list).
    pub fn unit(&self, stem: &str) -> &UnitLook {
        self.units
            .iter()
            .find(|u| u.stem == stem)
            .unwrap_or_else(|| panic!("model_paint_vehicle.ron has no unit `{stem}`"))
    }

    /// The layout of a wheeled vehicle or vessel of `hulls` by its stem.
    ///
    /// # Panics
    /// When the file has no such stem (a test pins the list).
    pub fn hull(&self, stem: &str) -> &HullLook {
        self.hulls
            .iter()
            .find(|u| u.stem == stem)
            .unwrap_or_else(|| panic!("model_paint_vehicle.ron has no hull `{stem}`"))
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
        self.load.check()?;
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
        for (n, t) in [
            ("meridian", &self.tanks.meridian),
            ("veyran", &self.tanks.veyran),
        ] {
            t.check(n)?;
        }
        let mut stems = std::collections::BTreeSet::new();
        for u in &self.units {
            if !stems.insert(u.stem.as_str()) {
                return Err(format!("units: `{}` twice", u.stem));
            }
            u.check()?;
        }
        let mut hulls = std::collections::BTreeSet::new();
        for h in &self.hulls {
            if !hulls.insert(h.stem.as_str()) {
                return Err(format!("hulls: `{}` twice", h.stem));
            }
            h.check()?;
        }
        self.paint.check()
    }
}
