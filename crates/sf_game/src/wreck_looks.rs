//! How what destruction leaves is drawn (WP5.5): the wreck colour, the wreck model of a vehicle by its
//! size and the rubble model of a structure by its footprint. The numbers live in
//! `assets/config/wrecks.ron`, which is compiled in like `units.ron` (sf_render's `EMBEDDED_STYLE`) and
//! checked when it is parsed. Presentation only: nothing here reaches the simulation.

use std::sync::OnceLock;

use serde::Deserialize;
use sf_data::units::Faction;
use sf_sim::WreckView;

use crate::collapse::CollapseLooks;
use crate::wreck_pose::{PoseLooks, VARIANTS};

/// The text of `assets/config/wrecks.ron`, compiled in.
pub const EMBEDDED_WRECK_LOOKS: &str = include_str!("../../../assets/config/wrecks.ron");

/// The most vehicle wreck classes: their looks take the kind numbers `0xFFF0..=0xFFFF`.
pub const MAX_VEHICLE_CLASSES: usize = 16;

/// The most units with a wreck model of their own: their looks take the kind numbers
/// `0xFF00..=0xFF3F`, below the vehicle classes.
pub const MAX_BY_UNIT: usize = 64;

/// The most structures with a ruin of their own: their looks take the kind numbers `0xFF40..=0xFF7F`.
pub const MAX_RUINS: usize = 64;

/// The largest side of a rubble footprint: the kind number of a rubble look packs the two sides in
/// four bits each.
pub const MAX_RUBBLE_SIDE: u8 = 15;

/// One class of vehicle wreck.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VehicleWreck {
    /// What the F1 panel calls it (`wreck_light_vehicle`).
    pub id: String,
    /// The glTF file under `assets/`.
    pub model: String,
    /// The size, in tenths of a cell, of the vehicle the primitive stands in for when the model is missing.
    pub size_tenths: i64,
    /// A vehicle at most this many tenths of a cell across leaves this wreck; `None` for the last class.
    pub up_to_tenths: Option<i64>,
}

/// The rubble model of one footprint.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rubble {
    /// Cells wide, cells deep.
    pub footprint: (u8, u8),
    /// The glTF file under `assets/`.
    pub model: String,
}

/// A way a wreck is broken (WP11.12n-1); [`crate::wreck_pose`] turns each into a pose of the model.
#[derive(Copy, Clone, Debug, Deserialize, PartialEq, Eq)]
pub enum WreckWay {
    /// The turret lies beside the hull.
    #[serde(rename = "turret_off")]
    TurretOff,
    /// The turret is turned and tilted.
    #[serde(rename = "turret_twisted")]
    TurretTwisted,
    /// The barrel hangs down.
    #[serde(rename = "barrel_droop")]
    BarrelDroop,
    /// A side of the hull is torn open; the turret and the guns stay as the model has them.
    #[serde(rename = "side_torn")]
    SideTorn,
}

/// The wreck model of one unit kind (WP11.12n-1), taken in place of its size class.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ByUnit {
    /// The unit id of `units.ron` (`heavy_tank`), checked against the definitions when the roster is built.
    pub unit: String,
    /// The faction whose wreck this is; without one the entry serves every faction that has no entry of its own
    /// for the unit (the living tank has a model per faction, so its wreck has one too).
    #[serde(default)]
    pub faction: Option<Faction>,
    /// The glTF file under `assets/`.
    pub model: String,
    /// The ways this unit's wreck may be broken, at least one, each once.
    pub ways: Vec<WreckWay>,
}

/// The cold ruin of one structure of one faction (WP11.14l-5), taken in place of the rubble of its footprint.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ruin {
    /// The structure id of `units.ron`, checked against the definitions when the roster is built.
    pub unit: String,
    pub faction: Faction,
    /// The glTF file under `assets/`.
    pub model: String,
}

/// How far a vehicle wreck is gone, from its age (WP11.12n-7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WreckStage {
    /// The first moments: darkest, still blown apart.
    Blast,
    /// Burning fiercely.
    FierceFire,
    /// The fire is down to embers and smoke.
    Smoulder,
    /// Nothing burns any more; the rust shows.
    Cold,
}

/// The share of its light a vehicle wreck shows in each stage.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StageDim {
    pub blast: f32,
    pub fierce: f32,
    pub smoulder: f32,
    pub cold: f32,
}

/// Where the stages of a vehicle wreck end, in permille of its lifetime, and how dark each is.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StageLooks {
    pub blast_to: u32,
    pub fierce_to: u32,
    pub smoulder_to: u32,
    pub dim: StageDim,
}

impl StageLooks {
    fn check(&self) -> Result<(), String> {
        let (a, b, c) = (self.blast_to, self.fierce_to, self.smoulder_to);
        if a == 0 || a >= b || b >= c || c >= 1000 {
            return Err(format!(
                "stages: blast_to {a}, fierce_to {b}, smoulder_to {c} must rise from above 0 to under 1000"
            ));
        }
        let d = self.dim;
        for (name, v) in [
            ("blast", d.blast),
            ("fierce", d.fierce),
            ("smoulder", d.smoulder),
            ("cold", d.cold),
        ] {
            if !(0.2..=1.0).contains(&v) {
                return Err(format!("stages.dim.{name}: {v} is not 0.2 to 1"));
            }
        }
        Ok(())
    }

    /// The share of light of a stage.
    pub fn dim_of(&self, stage: WreckStage) -> f32 {
        match stage {
            WreckStage::Blast => self.dim.blast,
            WreckStage::FierceFire => self.dim.fierce,
            WreckStage::Smoulder => self.dim.smoulder,
            WreckStage::Cold => self.dim.cold,
        }
    }
}

/// The stage of the wreck `w`, from its age alone (no memory), in integers. A lifetime of 0 is cold.
pub fn stage_of(w: &WreckView) -> WreckStage {
    let s = &WreckLooks::shipped().stages;
    let age = u128::from(w.lifetime.saturating_sub(w.ticks_left));
    let at = |permille: u32| u128::from(permille) * u128::from(w.lifetime);
    let age = age * 1000;
    if w.lifetime == 0 || age >= at(s.smoulder_to) {
        WreckStage::Cold
    } else if age >= at(s.fierce_to) {
        WreckStage::Smoulder
    } else if age >= at(s.blast_to) {
        WreckStage::FierceFire
    } else {
        WreckStage::Blast
    }
}

/// The whole of `wrecks.ron`, checked.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WreckLooks {
    /// The sRGB of the wreck colour.
    pub colour: (u8, u8, u8),
    /// The vehicle wreck classes, light to heavy.
    pub vehicles: Vec<VehicleWreck>,
    /// The wreck models of single unit kinds; a unit not listed takes its size class.
    pub by_unit: Vec<ByUnit>,
    /// How far each way of breaking goes (WP11.12n-4).
    pub poses: PoseLooks,
    /// The time stages of a vehicle wreck (WP11.12n-7).
    pub stages: StageLooks,
    /// The rubble models by footprint.
    pub rubble: Vec<Rubble>,
    /// The ruins of single structures; a structure not listed leaves the rubble of its footprint.
    pub ruins: Vec<Ruin>,
    /// How a structure comes down (WP11.14l-3).
    pub collapse: CollapseLooks,
}

impl WreckLooks {
    /// Parses and checks `text`: at least one and at most [`MAX_VEHICLE_CLASSES`] vehicle classes with
    /// distinct ids, positive sizes, bounds that rise and only the last class unbounded; at least one
    /// rubble model, footprints of 1 to [`MAX_RUBBLE_SIDE`] cells a side, each once; every model a `.glb`.
    pub fn from_ron(text: &str) -> Result<WreckLooks, String> {
        let looks: WreckLooks = ron::from_str(text).map_err(|e| e.to_string())?;
        looks.check()?;
        Ok(looks)
    }

    /// The compiled-in `wrecks.ron`. A test keeps it valid, so this cannot fail in a build that passed.
    pub fn shipped() -> &'static WreckLooks {
        static SHIPPED: OnceLock<WreckLooks> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            WreckLooks::from_ron(EMBEDDED_WRECK_LOOKS)
                .unwrap_or_else(|e| panic!("assets/config/wrecks.ron: {e}"))
        })
    }

    fn check(&self) -> Result<(), String> {
        let n = self.vehicles.len();
        if n == 0 || n > MAX_VEHICLE_CLASSES {
            return Err(format!(
                "vehicles: {n} classes, want 1 to {MAX_VEHICLE_CLASSES}"
            ));
        }
        let mut last_bound: Option<i64> = None;
        for (i, v) in self.vehicles.iter().enumerate() {
            if v.id.is_empty() || self.vehicles[..i].iter().any(|o| o.id == v.id) {
                return Err(format!("vehicles[{i}]: id \"{}\" empty or twice", v.id));
            }
            check_model(&v.model).map_err(|e| format!("vehicles[{i}] ({}): {e}", v.id))?;
            if v.size_tenths <= 0 {
                return Err(format!("{}: size_tenths must be above 0", v.id));
            }
            match (v.up_to_tenths, i + 1 == n) {
                (None, true) => {}
                (None, false) => {
                    return Err(format!("{}: only the last class may have no bound", v.id));
                }
                (Some(_), true) => {
                    return Err(format!("{}: the last class must have no bound", v.id));
                }
                (Some(b), false) => {
                    if b <= 0 || last_bound.is_some_and(|l| b <= l) {
                        return Err(format!(
                            "{}: up_to_tenths {b} must be above 0 and above the class before",
                            v.id
                        ));
                    }
                    last_bound = Some(b);
                }
            }
        }
        if self.by_unit.len() > MAX_BY_UNIT {
            return Err(format!(
                "by_unit: {} entries, at most {MAX_BY_UNIT}",
                self.by_unit.len()
            ));
        }
        for (i, b) in self.by_unit.iter().enumerate() {
            if b.unit.is_empty()
                || self.by_unit[..i]
                    .iter()
                    .any(|o| o.unit == b.unit && o.faction == b.faction)
            {
                return Err(format!("by_unit[{i}]: unit \"{}\" empty or twice", b.unit));
            }
            check_model(&b.model).map_err(|e| format!("by_unit[{i}] ({}): {e}", b.unit))?;
            if b.ways.is_empty() {
                return Err(format!("by_unit[{i}] ({}): no ways", b.unit));
            }
            if b.ways
                .iter()
                .enumerate()
                .any(|(j, w)| b.ways[..j].contains(w))
            {
                return Err(format!("by_unit[{i}] ({}): a way twice", b.unit));
            }
        }
        self.poses.check().map_err(|e| format!("poses.{e}"))?;
        self.stages.check()?;
        if self.rubble.is_empty() {
            return Err("rubble: no models".to_owned());
        }
        for (i, r) in self.rubble.iter().enumerate() {
            let (w, h) = r.footprint;
            if !(1..=MAX_RUBBLE_SIDE).contains(&w) || !(1..=MAX_RUBBLE_SIDE).contains(&h) {
                return Err(format!(
                    "rubble[{i}]: footprint {w}x{h}, each side must be 1 to {MAX_RUBBLE_SIDE}"
                ));
            }
            if self.rubble[..i].iter().any(|o| o.footprint == r.footprint) {
                return Err(format!("rubble[{i}]: footprint {w}x{h} twice"));
            }
            check_model(&r.model).map_err(|e| format!("rubble[{i}]: {e}"))?;
        }
        if self.ruins.len() > MAX_RUINS {
            return Err(format!(
                "ruins: {} entries, at most {MAX_RUINS}",
                self.ruins.len()
            ));
        }
        for (i, r) in self.ruins.iter().enumerate() {
            if r.unit.is_empty()
                || self.ruins[..i]
                    .iter()
                    .any(|o| o.unit == r.unit && o.faction == r.faction)
            {
                return Err(format!("ruins[{i}]: unit \"{}\" empty or twice", r.unit));
            }
            check_model(&r.model).map_err(|e| format!("ruins[{i}] ({}): {e}", r.unit))?;
        }
        self.collapse.check().map_err(|e| format!("collapse.{e}"))
    }

    /// The index of the vehicle class a vehicle `tenths` tenths of a cell across leaves.
    pub fn vehicle_class(&self, tenths: i64) -> usize {
        self.vehicles
            .iter()
            .position(|v| v.up_to_tenths.is_none_or(|b| tenths <= b))
            .unwrap_or(self.vehicles.len() - 1)
    }

    /// The rubble file whose area is nearest to `w` x `h` (the smaller one on a tie).
    pub fn rubble_file(&self, w: u8, h: u8) -> &str {
        let area = |(a, b): (u8, u8)| i32::from(a) * i32::from(b);
        let want = area((w, h));
        self.rubble
            .iter()
            .min_by_key(|r| ((area(r.footprint) - want).abs(), area(r.footprint)))
            .map_or("", |r| r.model.as_str())
    }
}

/// How a wreck is broken: a stable hash of where and when it was made, modulo the number of `ways`.
/// No RNG and no clock, so it is the same on every machine and in a replay. `None` for no ways.
pub fn way_of(w: &WreckView, ways: &[WreckWay]) -> Option<WreckWay> {
    if ways.is_empty() {
        return None;
    }
    Some(ways[(hash_of(w) % ways.len() as u64) as usize])
}

/// Which of the [`VARIANTS`] poses of its way a wreck has: the top bits of the same hash, which the way (its lowest
/// bits) does not use.
pub fn variant_of(w: &WreckView) -> usize {
    (hash_of(w) >> 56) as usize % VARIANTS
}

/// The hash of where and when a wreck was made.
pub(crate) fn hash_of(w: &WreckView) -> u64 {
    // FNV-1a over the three numbers, byte by byte.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for n in [w.pos.x.raw() as u64, w.pos.y.raw() as u64, w.born.0] {
        for b in n.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

fn check_model(model: &str) -> Result<(), String> {
    if model.len() > 4 && model.ends_with(".glb") && !model.starts_with('/') {
        Ok(())
    } else {
        Err(format!("model \"{model}\" must be a relative .glb path"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers the game ships with (WP5.5), pinned: a change to wrecks.ron is a deliberate one.
    #[test]
    fn the_shipped_wreck_looks_are_valid_and_pinned() {
        let w = WreckLooks::shipped();
        assert_eq!(w.colour, (70, 66, 62));
        // WP11.12n-3 and WP11.12n-5: the burnt-out heavy and light tanks, one per faction.
        let by_unit: Vec<_> = w
            .by_unit
            .iter()
            .map(|b| (b.unit.as_str(), b.faction, b.model.as_str()))
            .collect();
        assert_eq!(
            by_unit,
            [
                (
                    "heavy_tank",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_heavy_tank.glb"
                ),
                (
                    "heavy_tank",
                    Some(Faction::Veyran),
                    "set_v6/veyran_wreck_heavy_tank.glb"
                ),
                (
                    "light_tank",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_light_tank.glb"
                ),
                (
                    "light_tank",
                    Some(Faction::Veyran),
                    "set_v6/veyran_wreck_light_tank.glb"
                ),
                (
                    "siege_artillery",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_siege_artillery.glb"
                ),
                (
                    "siege_artillery",
                    Some(Faction::Veyran),
                    "set_v6/veyran_wreck_siege_artillery.glb"
                ),
                (
                    "harvester",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_harvester.glb"
                ),
                (
                    "harvester",
                    Some(Faction::Veyran),
                    "set_v6/veyran_wreck_harvester.glb"
                ),
                (
                    "light_transport",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_light_transport.glb"
                ),
                (
                    "amphibious_transport",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_amphibious_transport.glb"
                ),
                (
                    "repair_truck",
                    Some(Faction::Meridian),
                    "set_v6/meridian_wreck_repair_truck.glb"
                ),
                (
                    "repair_truck",
                    Some(Faction::Veyran),
                    "set_v6/veyran_wreck_repair_truck.glb"
                ),
                (
                    "transport_truck",
                    Some(Faction::Veyran),
                    "set_v6/veyran_wreck_transport_truck.glb"
                ),
                (
                    "supply_truck",
                    Some(Faction::Neutral),
                    "set_v6/neutral_wreck_supply_truck.glb"
                ),
            ]
        );
        // WP11.12n-5b: the siege artillery never throws its gun mount; the harvester has no turret.
        use WreckWay::{BarrelDroop, SideTorn, TurretTwisted};
        for b in &w.by_unit[4..] {
            let want: &[WreckWay] = if b.unit != "siege_artillery" {
                &[SideTorn]
            } else {
                &[TurretTwisted, BarrelDroop, SideTorn]
            };
            assert_eq!(b.ways, want, "{}", b.model);
        }
        let classes: Vec<_> = w
            .vehicles
            .iter()
            .map(|v| {
                (
                    v.id.as_str(),
                    v.model.as_str(),
                    v.size_tenths,
                    v.up_to_tenths,
                )
            })
            .collect();
        assert_eq!(
            classes,
            [
                (
                    "wreck_light_vehicle",
                    "set_v5/neutral_wreck_light_vehicle.glb",
                    12,
                    Some(12)
                ),
                (
                    "wreck_medium_vehicle",
                    "set_v5/neutral_wreck_medium_vehicle.glb",
                    13,
                    Some(13)
                ),
                (
                    "wreck_heavy_vehicle",
                    "set_v5/neutral_wreck_heavy_vehicle.glb",
                    15,
                    None
                ),
            ]
        );
        let rubble: Vec<_> = w
            .rubble
            .iter()
            .map(|r| (r.footprint, r.model.as_str()))
            .collect();
        assert_eq!(
            rubble,
            [
                ((1, 1), "set_v6/neutral_rubble_1x1.glb"),
                ((2, 2), "set_v6/neutral_rubble_2x2.glb"),
                ((2, 3), "set_v6/neutral_rubble_2x3.glb"),
                ((3, 4), "set_v6/neutral_rubble_3x4.glb"),
                ((4, 4), "set_v6/neutral_rubble_4x4.glb"),
                ((4, 5), "set_v6/neutral_rubble_4x5.glb"),
            ]
        );
        // WP11.14l-5: the seven Meridian structures. WP11.14v1: and the Veyran power plant. WP11.14v2: and the Veyran barracks. WP11.14v3: and the Veyran refinery. WP11.14v5: and the Veyran construction center. WP11.14v4: and the Veyran vehicle factory. WP11.14v6: and the Veyran radar (last).
        let ruins: Vec<_> = w
            .ruins
            .iter()
            .map(|r| (r.unit.as_str(), r.faction, r.model.clone()))
            .collect();
        let mut want: Vec<_> = [
            "construction_center",
            "power_plant",
            "refinery",
            "barracks",
            "vehicle_factory",
            "radar",
            "ore_silo",
        ]
        .map(|u| {
            let model = format!("set_v6/meridian_{u}_ruin.glb");
            (u, Faction::Meridian, model)
        })
        .into();
        let veyran_plant = "set_v6/veyran_power_plant_ruin.glb".to_owned();
        want.insert(2, ("power_plant", Faction::Veyran, veyran_plant));
        let veyran_barracks = "set_v6/veyran_barracks_ruin.glb".to_owned();
        want.push(("barracks", Faction::Veyran, veyran_barracks));
        let veyran_refinery = "set_v6/veyran_refinery_ruin.glb".to_owned();
        want.push(("refinery", Faction::Veyran, veyran_refinery));
        let veyran_center = "set_v6/veyran_construction_center_ruin.glb".to_owned();
        want.push(("construction_center", Faction::Veyran, veyran_center));
        let veyran_factory = "set_v6/veyran_vehicle_factory_ruin.glb".to_owned();
        want.push(("vehicle_factory", Faction::Veyran, veyran_factory));
        let veyran_radar = "set_v6/veyran_radar_ruin.glb".to_owned();
        want.push(("radar", Faction::Veyran, veyran_radar));
        let veyran_silo = "set_v6/veyran_ore_silo_ruin.glb".to_owned();
        want.push(("ore_silo", Faction::Veyran, veyran_silo));
        // WP12.9-10: the relay mast's own rubble, for both roles and both sides.
        for unit in ["relay_transmitter", "guarded_transmitter"] {
            for faction in [Faction::Meridian, Faction::Veyran] {
                let model = "set_v5/neutral_relay_transmitter_rubble.glb".to_owned();
                want.push((unit, faction, model));
            }
        }
        for (faction, side) in [(Faction::Meridian, "meridian"), (Faction::Veyran, "veyran")] {
            want.push((
                "shipyard",
                faction,
                format!("set_v6/{side}_shipyard_ruin.glb"),
            ));
        }
        let bunker = "set_v6/veyran_fortified_bunker_ruin.glb".to_owned();
        want.push(("fortified_bunker", Faction::Veyran, bunker));
        for (unit, faction, side) in [
            ("defence_tower", Faction::Meridian, "meridian"),
            ("defence_tower", Faction::Veyran, "veyran"),
            ("decoy_emplacement", Faction::Meridian, "meridian"),
            ("advanced_defences", Faction::Meridian, "meridian"),
            ("advanced_defences", Faction::Veyran, "veyran"),
        ] {
            want.push((unit, faction, format!("set_v6/{side}_{unit}_ruin.glb")));
        }
        assert_eq!(ruins, want);
        // Every model the file names is on disk.
        let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for file in w
            .vehicles
            .iter()
            .map(|v| &v.model)
            .chain(w.rubble.iter().map(|r| &r.model))
            .chain(w.ruins.iter().map(|r| &r.model))
        {
            assert!(models.join(file).is_file(), "{file} missing");
        }
    }

    #[test]
    fn a_vehicle_takes_the_first_class_whose_bound_it_fits_and_rubble_the_nearest_area() {
        let w = WreckLooks::shipped();
        assert_eq!(
            [10, 12, 13, 14, 40].map(|t| w.vehicle_class(t)),
            [0, 0, 1, 2, 2]
        );
        assert_eq!(w.rubble_file(1, 1), "set_v6/neutral_rubble_1x1.glb");
        assert_eq!(w.rubble_file(3, 3), "set_v6/neutral_rubble_2x3.glb"); // 9: 6 and 12 tie, smaller wins
        assert_eq!(w.rubble_file(6, 6), "set_v6/neutral_rubble_4x5.glb");
    }

    /// Each broken edit of the shipped file is refused when it is parsed.
    #[test]
    fn a_broken_wrecks_file_is_refused() {
        let ok = EMBEDDED_WRECK_LOOKS;
        let broken = [
            // Bounds that do not rise.
            ok.replacen("up_to_tenths: Some(13)", "up_to_tenths: Some(12)", 1),
            // An unbounded class before the last.
            ok.replacen("up_to_tenths: Some(12)", "up_to_tenths: None", 1),
            // A bounded last class.
            ok.replacen("up_to_tenths: None", "up_to_tenths: Some(20)", 1),
            // A zero size.
            ok.replacen("size_tenths: 15", "size_tenths: 0", 1),
            // A footprint twice, and one out of range.
            ok.replacen("footprint: (2, 2)", "footprint: (1, 1)", 1),
            ok.replacen("footprint: (4, 5)", "footprint: (4, 16)", 1),
            // A model that is no glb.
            ok.replacen("neutral_rubble_1x1.glb", "neutral_rubble_1x1.obj", 1),
            // An id twice.
            ok.replacen("wreck_medium_vehicle\"", "wreck_light_vehicle\"", 1),
            // An unknown field.
            ok.replacen("colour:", "color2: (0, 0, 0),\n    colour:", 1),
        ];
        for (i, text) in broken.iter().enumerate() {
            assert_ne!(text, ok, "edit {i} did not apply");
            assert!(WreckLooks::from_ron(text).is_err(), "edit {i} was accepted");
        }
        assert!(WreckLooks::from_ron(ok).is_ok());
    }

    /// A bad `ruins` table is refused for its own reason; 64 entries fit.
    #[test]
    fn a_ruins_table_is_refused_with_the_reason() {
        let shipped = WreckLooks::shipped();
        let one = shipped.ruins[0].clone();
        let checked = |ruins: Vec<Ruin>| {
            let mut w = shipped.clone();
            w.ruins = ruins;
            w.check()
        };
        let many = |n: usize| {
            (0..n)
                .map(|i| Ruin {
                    unit: format!("structure_{i}"),
                    ..one.clone()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(checked(many(64)), Ok(()));
        let empty = Ruin {
            unit: String::new(),
            ..one.clone()
        };
        let obj = Ruin {
            model: "set_v6/ruin.obj".to_owned(),
            ..one.clone()
        };
        for (ruins, want) in [
            (many(65), "ruins: 65 entries, at most 64"),
            (vec![empty], "ruins[0]: unit \"\" empty or twice"),
            (vec![one.clone(), one.clone()], "ruins[1]: unit"),
            (vec![obj], "set_v6/ruin.obj"),
        ] {
            let e = checked(ruins).expect_err(want);
            assert!(e.contains(want), "want \"{want}\" in \"{e}\"");
        }
    }

    const BY_UNIT_OK: &str = r#"(unit: "heavy_tank", model: "set_v5/neutral_wreck_heavy_vehicle.glb", ways: [barrel_droop, side_torn])"#;

    /// The text of `wrecks.ron` with `entries` as the whole `by_unit` table.
    fn with_table(entries: &str) -> String {
        let a = EMBEDDED_WRECK_LOOKS.find("by_unit: [").expect("by_unit");
        let b = a + EMBEDDED_WRECK_LOOKS[a..].find("    ],").expect("end") + 4;
        format!(
            "{}by_unit: [{entries}{}",
            &EMBEDDED_WRECK_LOOKS[..a],
            &EMBEDDED_WRECK_LOOKS[b..]
        )
    }

    /// `wrecks.ron` with this text between the brackets of `by_unit`, parsed.
    fn with_by_unit(entries: &str) -> Result<WreckLooks, String> {
        let text = with_table(entries);
        assert!(text.contains(&format!("by_unit: [{entries}]")));
        WreckLooks::from_ron(&text)
    }

    /// `n` valid entries, each of another unit.
    fn many(n: usize) -> String {
        (0..n)
            .map(|i| BY_UNIT_OK.replace("heavy_tank", &format!("unit_{i}")))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// A good `by_unit` table is read as written, up to 64 entries; a bad one is refused for its own reason.
    #[test]
    fn a_by_unit_table_is_read_or_refused_with_the_reason() {
        let w = with_by_unit(BY_UNIT_OK).expect("a valid entry");
        assert_eq!(
            w.by_unit,
            [ByUnit {
                unit: "heavy_tank".to_owned(),
                faction: None,
                model: "set_v5/neutral_wreck_heavy_vehicle.glb".to_owned(),
                ways: vec![WreckWay::BarrelDroop, WreckWay::SideTorn],
            }]
        );
        assert_eq!(with_by_unit(&many(64)).expect("64 fit").by_unit.len(), 64);
        let of = |faction: &str| {
            BY_UNIT_OK.replace(
                "\"heavy_tank\",",
                &format!("\"heavy_tank\", faction: Some({faction}),"),
            )
        };
        let each = format!("{}, {}, {BY_UNIT_OK}", of("Meridian"), of("Veyran"));
        assert_eq!(
            with_by_unit(&each).expect("one per faction").by_unit.len(),
            3
        );
        let bad = [
            (
                format!("{}, {}", of("Meridian"), of("Meridian")),
                "by_unit[1]: unit \"heavy_tank\" empty or twice",
            ),
            (many(65), "by_unit: 65 entries, at most 64"),
            (
                BY_UNIT_OK.replace("heavy_tank", ""),
                "by_unit[0]: unit \"\" empty or twice",
            ),
            (
                format!("{BY_UNIT_OK}, {BY_UNIT_OK}"),
                "by_unit[1]: unit \"heavy_tank\" empty or twice",
            ),
            (BY_UNIT_OK.replace("side_torn", "melted"), "melted"),
            (
                BY_UNIT_OK.replace("[barrel_droop, side_torn]", "[]"),
                "by_unit[0] (heavy_tank): no ways",
            ),
            (
                BY_UNIT_OK.replace("side_torn", "barrel_droop"),
                "by_unit[0] (heavy_tank): a way twice",
            ),
            (
                BY_UNIT_OK.replace(".glb", ".obj"),
                "neutral_wreck_heavy_vehicle.obj",
            ),
        ];
        for (entries, want) in bad {
            let e = with_by_unit(&entries).expect_err(want);
            assert!(e.contains(want), "want \"{want}\" in \"{e}\"");
        }
    }

    fn wreck_at(x: i32, y: i32, born: u64) -> WreckView {
        use sf_math::{Facing, Fx, Vec2};
        WreckView {
            kind: sf_sim::WreckKind::Vehicle,
            unit: sf_sim::Kind(1),
            owner: sf_sim::PlayerId(0),
            pos: Vec2::new(Fx::from_int(x), Fx::from_int(y)),
            facing: Facing::default(),
            size: Fx::ONE,
            footprint: None,
            anchor: None,
            born: sf_sim::Tick(born),
            ticks_left: 10,
            lifetime: 10,
        }
    }

    const ALL_WAYS: [WreckWay; 4] = [
        WreckWay::TurretOff,
        WreckWay::TurretTwisted,
        WreckWay::BarrelDroop,
        WreckWay::SideTorn,
    ];

    /// The way of a wreck is stable, no ways gives none, and over 64 positions every way is reached.
    #[test]
    fn the_way_of_a_wreck_is_stable_and_every_way_is_reached() {
        let w = wreck_at(10, 20, 500);
        assert_eq!(way_of(&w, &ALL_WAYS), way_of(&w, &ALL_WAYS));
        assert_eq!(way_of(&w, &[]), None);
        assert_eq!(way_of(&w, &ALL_WAYS[2..3]), Some(WreckWay::BarrelDroop));
        let mut seen = [false; 4];
        for i in 0..64 {
            let got = way_of(&wreck_at(i % 8, i / 8, 100), &ALL_WAYS).unwrap();
            seen[ALL_WAYS.iter().position(|a| *a == got).unwrap()] = true;
        }
        assert_eq!(seen, [true; 4], "a way is never reached");
        // The tick it was made counts too: one place, many ticks, every way.
        let mut seen = [false; 4];
        for born in 0..64 {
            let got = way_of(&wreck_at(5, 5, born), &ALL_WAYS).unwrap();
            seen[ALL_WAYS.iter().position(|a| *a == got).unwrap()] = true;
        }
        assert_eq!(seen, [true; 4], "born does not reach every way");
        // A shorter list is still covered, and never indexes outside it.
        for i in 0..64 {
            let got = way_of(&wreck_at(i, 3, i as u64), &ALL_WAYS[..3]).unwrap();
            assert!(ALL_WAYS[..3].contains(&got));
        }
    }

    /// The way is the same value on every machine: pinned for three wrecks.
    #[test]
    fn the_way_of_three_wrecks_is_pinned() {
        let got = [(0, 0, 0), (10, 20, 500), (63, 1, 12345)]
            .map(|(x, y, b)| way_of(&wreck_at(x, y, b), &ALL_WAYS).unwrap());
        assert_eq!(got, PINNED_WAYS);
    }
    const PINNED_WAYS: [WreckWay; 3] = [
        WreckWay::TurretTwisted,
        WreckWay::TurretOff,
        WreckWay::BarrelDroop,
    ];

    fn wreck_aged(lifetime: u64, age: u64) -> WreckView {
        WreckView {
            kind: sf_sim::WreckKind::Vehicle,
            unit: sf_sim::Kind(0),
            owner: sf_sim::PlayerId(0),
            pos: sf_math::Vec2::from_ints(3, 3),
            facing: sf_math::Facing::default(),
            size: sf_math::Fx::from_int(1),
            footprint: None,
            anchor: None,
            born: sf_sim::Tick(10),
            ticks_left: lifetime.saturating_sub(age),
            lifetime,
        }
    }

    /// Mutation: a bound moved, `>` for `>=`, stages out of order, no guard for a lifetime of 0.
    #[test]
    fn the_stages_follow_the_age_at_their_pinned_bounds() {
        let s = WreckLooks::shipped().stages;
        assert_eq!((s.blast_to, s.fierce_to, s.smoulder_to), (50, 300, 650));
        assert_eq!(
            (s.dim.blast, s.dim.fierce, s.dim.smoulder, s.dim.cold),
            (0.55, 0.62, 0.80, 1.0)
        );
        // 600 ticks: bounds at 30, 180 and 390.
        for (age, want) in [
            (0, WreckStage::Blast),
            (29, WreckStage::Blast),
            (30, WreckStage::FierceFire),
            (179, WreckStage::FierceFire),
            (180, WreckStage::Smoulder),
            (389, WreckStage::Smoulder),
            (390, WreckStage::Cold),
            (600, WreckStage::Cold),
        ] {
            assert_eq!(stage_of(&wreck_aged(600, age)), want, "age {age}");
        }
        let mut last = WreckStage::Blast;
        for age in 0..=600 {
            let now = stage_of(&wreck_aged(600, age));
            assert!(now >= last, "never back at {age}");
            last = now;
        }
        // No lifetime: cold, no division by zero. An odd lifetime stays in order.
        assert_eq!(stage_of(&wreck_aged(0, 0)), WreckStage::Cold);
        assert_eq!(stage_of(&wreck_aged(7, 0)), WreckStage::Blast);
        // The stage is a function of the record alone: the same record gives the same stage again (a paused game).
        let w = wreck_aged(600, 200);
        assert_eq!(stage_of(&w), stage_of(&w.clone()));
    }

    /// Mutation: stage bounds that drift from the fire of sprites.ron (`flames.wreck.life`).
    #[test]
    fn the_stages_line_up_with_the_fire_of_the_wreck() {
        let table =
            sf_data::sprite_table::SpriteTable::parse(sf_data::sprite_table::EMBEDDED_SPRITES)
                .expect("sprites.ron");
        let life = &table.flames.wreck.life;
        let full_to = life.iter().rev().find(|r| r.fire >= 1.0).unwrap().at;
        let cold_from = life.iter().find(|r| r.fire <= 0.0).unwrap().at;
        let s = WreckLooks::shipped().stages;
        assert_eq!(s.fierce_to as f32 / 1000.0, full_to);
        assert_eq!(s.smoulder_to as f32 / 1000.0, cold_from);
    }

    /// Mutation: a stage table that is not checked.
    #[test]
    fn bad_stages_are_refused() {
        for (from, to, name) in [
            ("blast_to: 50", "blast_to: 0", "stages"),
            ("blast_to: 50", "blast_to: 300", "stages"),
            ("smoulder_to: 650", "smoulder_to: 1000", "stages"),
            ("blast: 0.55", "blast: 0.1", "stages.dim.blast"),
            ("cold: 1.0", "cold: 1.5", "stages.dim.cold"),
        ] {
            let text = EMBEDDED_WRECK_LOOKS.replacen(from, to, 1);
            assert_ne!(text, EMBEDDED_WRECK_LOOKS, "{from}");
            let e = WreckLooks::from_ron(&text).expect_err(to);
            assert!(e.contains(name), "{to}: {e}");
        }
    }
}
