//! What the animated effect sprites show for each event (WP11.11q1a), in `assets/config/sprites.ron`:
//! per weapon or damage class a shot, a hit, a miss, a death, a streak, and the flames of damage and
//! wrecks; the fill budget, the size limits of each entry and the order in which entries are dropped.
//! Presentation only; no checksum depends on it. **Nothing reads this table yet**: the renderer
//! (q1b) draws the sprites and the game (q1c) turns events into them. The rules are in
//! `docs/rules/sprite_look.md`.
//!
//! The file is checked three ways: [`SpriteTable::parse`] (ranges and shape), [`SpriteTable::check_atlas`]
//! (every entry named is in the sprite atlas, and fits the use), and [`SpriteTable::check_defs`]
//! (every damage type and weapon named is real, every damage type of the shipped data is mapped).
//!
//! ```
//! use sf_data::sprite_table::SpriteTable;
//!
//! let table = SpriteTable::embedded();
//! assert!(table.fill.max_fill_screens > 0.0);
//! assert!(table.fire_of("rifle", "bullet").is_some());
//! ```

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::sprites::{SpriteAtlas, SpriteKind, Turn};
use crate::units::UnitDefs;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_SPRITES: &str = include_str!("../../../assets/config/sprites.ron");

/// Most pieces of one kind an event may make.
pub const MAX_COUNT: u32 = 16;
/// The flame lights and all lights of a frame may not exceed this.
pub const MAX_LIGHTS: u32 = 256;

/// How a piece is coloured by what is under it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Tint {
    /// As drawn.
    Plain,
    /// The colour of the ground at the event.
    Ground,
    /// A mid grey, multiplied into a lit entry.
    GreySmoke,
    /// A near black, multiplied into a lit entry.
    BlackSmoke,
}

/// One thing an event shows.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// A name in the sprite atlas.
    pub entry: String,
    /// How many, `1..=16`.
    pub count: u32,
    /// Times the entry's world size, `0.05..=8.0`.
    pub size: f32,
    /// How long it is there, milliseconds, `10..=10000`.
    pub time_ms: u32,
    /// The pieces of one event scatter over this many metres, `0.0..=10.0`.
    pub spread_m: f32,
    pub tint: Tint,
}

/// A short flash of light on ground and units round an event.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// `0.5..=30.0` metres.
    pub radius_m: f32,
    /// sRGB bytes.
    pub colour: (u8, u8, u8),
    /// `10..=2000` milliseconds.
    pub time_ms: u32,
}

/// A shot, a miss or a death: pieces and perhaps a light.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Burst {
    pub pieces: Vec<Piece>,
    #[serde(default)]
    pub light: Option<Light>,
}

/// A hit: pieces, more of them when the target is armoured, and perhaps a light.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Impact {
    pub pieces: Vec<Piece>,
    /// Added to `pieces` when the target is a vehicle or a structure.
    #[serde(default)]
    pub armour: Vec<Piece>,
    #[serde(default)]
    pub light: Option<Light>,
}

/// The streak of an instant weapon, from the muzzle to the hit.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Streak {
    /// One shot in this many gets a streak, `1..=16`.
    pub one_in: u32,
    /// Times the spark's world size, `0.05..=8.0`.
    pub size: f32,
    /// `10..=2000` milliseconds.
    pub time_ms: u32,
}

/// The shots: by damage type, and by weapon id where a weapon differs.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fire {
    pub by_damage_type: BTreeMap<String, Burst>,
    pub by_weapon: BTreeMap<String, Burst>,
}

/// The death of each class (the classes of `effects.ron`, `death`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Death {
    pub infantry: Burst,
    pub small: Burst,
    pub vehicle: Burst,
    pub structure: Burst,
}

/// What kind of thing died (the classes of `effects.ron`, `death`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathClass {
    Infantry,
    Small,
    Vehicle,
    Structure,
}

impl DeathClass {
    /// Every class, in the order of the file.
    pub const ALL: [DeathClass; 4] = [
        DeathClass::Infantry,
        DeathClass::Small,
        DeathClass::Vehicle,
        DeathClass::Structure,
    ];
}

/// Streaks: by damage type, and by weapon id where a weapon differs. A weapon in neither has none.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Streaks {
    pub by_damage_type: BTreeMap<String, Streak>,
    pub by_weapon: BTreeMap<String, Streak>,
}

/// The sprite of a projectile in flight.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Projectile {
    pub entry: String,
    pub size: f32,
}

/// A thing that is given off while something burns.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Emitter {
    pub entry: String,
    /// Pieces a second for each burning object, `0.0..=60.0`.
    pub per_s: f32,
    /// Times the entry's world size, `0.05..=8.0`.
    pub size: f32,
    /// `10..=10000` milliseconds.
    pub time_ms: u32,
    pub tint: Tint,
    /// The share of the wind it drifts with, `0.0..=1.0`.
    pub drift: f32,
}

/// A steady glow that flickers.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlameLight {
    /// `0.5..=30.0` metres.
    pub radius_m: f32,
    pub colour: (u8, u8, u8),
    /// The share of the radius it flickers by, `0.0..=1.0`.
    pub flicker: f32,
}

/// The fire on one kind of object.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Flames {
    /// Looping flames on the object, `1..=8` at least, at most `flames_max` (`<= 8`).
    pub flames_min: u32,
    pub flames_max: u32,
    /// Times the flame's world size, `0.05..=8.0`.
    pub size: f32,
    pub emitters: Vec<Emitter>,
    #[serde(default)]
    pub light: Option<FlameLight>,
}

/// The fire of damage and of wrecks.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlameTable {
    pub damage_vehicle: Flames,
    pub damage_structure: Flames,
    pub wreck: Flames,
}

/// The fill an event frame may cost and what goes first when it is over.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    /// The quads of a frame cover at most this many screens of area together, `0.05..=4.0`.
    pub max_fill_screens: f32,
    /// The entries dropped first to last (the oldest of one entry first); a muzzle flash may not be here.
    pub drop_order: Vec<String>,
}

/// The size of one sprite on the screen, physical pixels.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EntryLimits {
    /// `1.0..=64.0`.
    pub min_px: f32,
    /// `16.0..=1024.0`, more than `min_px`.
    pub max_px: f32,
}

/// The caps on light quads.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Lights {
    /// All light quads of a frame, `1..=256`.
    pub max_lights: u32,
    /// Of them, those of steady fires, `0..=max_lights`.
    pub max_flame_lights: u32,
}

/// The whole table.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpriteTable {
    pub fill: Fill,
    pub entries: BTreeMap<String, EntryLimits>,
    pub lights: Lights,
    pub fire: Fire,
    pub impact: BTreeMap<String, Impact>,
    pub miss: Burst,
    pub death: Death,
    pub streaks: Streaks,
    pub projectile: Projectile,
    pub flames: FlameTable,
}

fn range_f(name: &str, v: f32, lo: f32, hi: f32) -> Result<(), String> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be {lo} to {hi}, not {v}"))
    }
}

fn range_u(name: &str, v: u32, lo: u32, hi: u32) -> Result<(), String> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be {lo} to {hi}, not {v}"))
    }
}

fn check_piece(at: &str, p: &Piece) -> Result<(), String> {
    range_u(&format!("{at} ({}) count", p.entry), p.count, 1, MAX_COUNT)?;
    range_f(&format!("{at} ({}) size", p.entry), p.size, 0.05, 8.0)?;
    range_u(
        &format!("{at} ({}) time_ms", p.entry),
        p.time_ms,
        10,
        10_000,
    )?;
    range_f(
        &format!("{at} ({}) spread_m", p.entry),
        p.spread_m,
        0.0,
        10.0,
    )
}

fn check_light(at: &str, l: &Option<Light>) -> Result<(), String> {
    if let Some(l) = l {
        range_f(&format!("{at} light.radius_m"), l.radius_m, 0.5, 30.0)?;
        range_u(&format!("{at} light.time_ms"), l.time_ms, 10, 2000)?;
    }
    Ok(())
}

fn check_burst(at: &str, b: &Burst) -> Result<(), String> {
    if b.pieces.is_empty() {
        return Err(format!("{at} has no pieces"));
    }
    for p in &b.pieces {
        check_piece(at, p)?;
    }
    check_light(at, &b.light)
}

fn check_streak(at: &str, s: &Streak) -> Result<(), String> {
    range_u(&format!("{at} one_in"), s.one_in, 1, 16)?;
    range_f(&format!("{at} size"), s.size, 0.05, 8.0)?;
    range_u(&format!("{at} time_ms"), s.time_ms, 10, 2000)
}

fn check_flames(at: &str, f: &Flames) -> Result<(), String> {
    range_u(&format!("{at} flames_min"), f.flames_min, 1, 8)?;
    range_u(&format!("{at} flames_max"), f.flames_max, f.flames_min, 8)?;
    range_f(&format!("{at} size"), f.size, 0.05, 8.0)?;
    for e in &f.emitters {
        let w = format!("{at} emitter {}", e.entry);
        range_f(&format!("{w} per_s"), e.per_s, 0.0, 60.0)?;
        range_f(&format!("{w} size"), e.size, 0.05, 8.0)?;
        range_u(&format!("{w} time_ms"), e.time_ms, 10, 10_000)?;
        range_f(&format!("{w} drift"), e.drift, 0.0, 1.0)?;
    }
    if let Some(l) = &f.light {
        range_f(&format!("{at} light.radius_m"), l.radius_m, 0.5, 30.0)?;
        range_f(&format!("{at} light.flicker"), l.flicker, 0.0, 1.0)?;
    }
    Ok(())
}

impl SpriteTable {
    /// Reads the file and checks what needs neither the atlas nor the unit data: ranges and shape.
    /// The error says what is wrong.
    pub fn parse(text: &str) -> Result<SpriteTable, String> {
        let t: SpriteTable = ron::from_str(text).map_err(|e| e.to_string())?;
        range_f("fill.max_fill_screens", t.fill.max_fill_screens, 0.05, 4.0)?;
        for (i, name) in t.fill.drop_order.iter().enumerate() {
            if t.fill.drop_order[..i].contains(name) {
                return Err(format!("fill.drop_order has \"{name}\" twice"));
            }
        }
        for (name, l) in &t.entries {
            range_f(&format!("entries \"{name}\" min_px"), l.min_px, 1.0, 64.0)?;
            range_f(
                &format!("entries \"{name}\" max_px"),
                l.max_px,
                16.0,
                1024.0,
            )?;
            if l.max_px <= l.min_px {
                return Err(format!(
                    "entries \"{name}\": max_px {} must be more than min_px {}",
                    l.max_px, l.min_px
                ));
            }
        }
        range_u("lights.max_lights", t.lights.max_lights, 1, MAX_LIGHTS)?;
        range_u(
            "lights.max_flame_lights",
            t.lights.max_flame_lights,
            0,
            t.lights.max_lights,
        )?;
        for (k, b) in &t.fire.by_damage_type {
            check_burst(&format!("fire.by_damage_type \"{k}\""), b)?;
        }
        for (k, b) in &t.fire.by_weapon {
            check_burst(&format!("fire.by_weapon \"{k}\""), b)?;
        }
        for (k, i) in &t.impact {
            let at = format!("impact \"{k}\"");
            if i.pieces.is_empty() {
                return Err(format!("{at} has no pieces"));
            }
            for p in i.pieces.iter().chain(&i.armour) {
                check_piece(&at, p)?;
            }
            check_light(&at, &i.light)?;
        }
        check_burst("miss", &t.miss)?;
        for (c, b) in DeathClass::ALL.iter().zip([
            &t.death.infantry,
            &t.death.small,
            &t.death.vehicle,
            &t.death.structure,
        ]) {
            check_burst(&format!("death {c:?}"), b)?;
        }
        for (k, s) in &t.streaks.by_damage_type {
            check_streak(&format!("streaks.by_damage_type \"{k}\""), s)?;
        }
        for (k, s) in &t.streaks.by_weapon {
            check_streak(&format!("streaks.by_weapon \"{k}\""), s)?;
        }
        range_f("projectile.size", t.projectile.size, 0.05, 8.0)?;
        check_flames("flames.damage_vehicle", &t.flames.damage_vehicle)?;
        check_flames("flames.damage_structure", &t.flames.damage_structure)?;
        check_flames("flames.wreck", &t.flames.wreck)?;
        Ok(t)
    }

    /// Every use of an atlas entry in the table: where, and which entry.
    fn uses(&self) -> Vec<(String, &str)> {
        fn add<'a>(u: &mut Vec<(String, &'a str)>, at: String, ps: &'a [Piece]) {
            for p in ps {
                u.push((format!("{at} piece"), p.entry.as_str()));
            }
        }
        let mut u: Vec<(String, &str)> = Vec::new();
        for (k, b) in &self.fire.by_damage_type {
            add(&mut u, format!("fire.by_damage_type \"{k}\""), &b.pieces);
        }
        for (k, b) in &self.fire.by_weapon {
            add(&mut u, format!("fire.by_weapon \"{k}\""), &b.pieces);
        }
        for (k, i) in &self.impact {
            add(&mut u, format!("impact \"{k}\""), &i.pieces);
            add(&mut u, format!("impact \"{k}\" armour"), &i.armour);
        }
        add(&mut u, "miss".into(), &self.miss.pieces);
        for (c, b) in DeathClass::ALL.iter().zip([
            &self.death.infantry,
            &self.death.small,
            &self.death.vehicle,
            &self.death.structure,
        ]) {
            add(&mut u, format!("death {c:?}"), &b.pieces);
        }
        u.push(("projectile".into(), self.projectile.entry.as_str()));
        for (at, f) in [
            ("flames.damage_vehicle", &self.flames.damage_vehicle),
            ("flames.damage_structure", &self.flames.damage_structure),
            ("flames.wreck", &self.flames.wreck),
        ] {
            for e in &f.emitters {
                u.push((format!("{at} emitter"), e.entry.as_str()));
            }
        }
        u
    }

    /// Checks the table against the sprite atlas: every entry named exists, every entry used has size
    /// limits, a row of `entries` is for a real entry, the streaks and the projectile use an entry that
    /// turns along a line, the flames use a looping flame, and no muzzle flash is in the drop order.
    pub fn check_atlas(&self, atlas: &SpriteAtlas) -> Result<(), String> {
        for (at, name) in self.uses() {
            if atlas.entry(name).is_none() {
                return Err(format!(
                    "{at}: \"{name}\" is not an entry of the sprite atlas"
                ));
            }
            if !self.entries.contains_key(name) {
                return Err(format!("{at}: \"{name}\" has no row under entries"));
            }
        }
        for name in self.entries.keys() {
            if atlas.entry(name).is_none() {
                return Err(format!(
                    "entries has \"{name}\", not an entry of the sprite atlas"
                ));
            }
        }
        for name in &self.fill.drop_order {
            let Some(e) = atlas.entry(name) else {
                return Err(format!(
                    "fill.drop_order has \"{name}\", not an entry of the sprite atlas"
                ));
            };
            if e.kind.is_muzzle() {
                return Err(format!(
                    "fill.drop_order has \"{name}\": a muzzle flash is never dropped"
                ));
            }
        }
        let projectile = atlas.entry(&self.projectile.entry).expect("checked above");
        if projectile.turn != Turn::Along {
            return Err(format!(
                "projectile \"{}\" must turn Along its velocity",
                self.projectile.entry
            ));
        }
        // The streak is drawn with the entry `spark`; it must be there and turn along the line.
        if !self.streaks.by_damage_type.is_empty() || !self.streaks.by_weapon.is_empty() {
            match atlas.entries.iter().find(|e| e.kind == SpriteKind::Spark) {
                Some(e) if e.turn == Turn::Along => {}
                _ => return Err("streaks need a Spark entry that turns Along".into()),
            }
        }
        match atlas.entries.iter().find(|e| e.kind == SpriteKind::Flame) {
            Some(e) if e.loops => {}
            _ => return Err("flames need a Flame entry that loops".into()),
        }
        Ok(())
    }

    /// Checks the table against the unit data: every damage type has a shot and a hit, every name is a
    /// damage type or a weapon, and every weapon of the shipped data has a shot and a hit.
    pub fn check_defs(&self, defs: &UnitDefs) -> Result<(), String> {
        let classes = defs.classes();
        for t in &classes.damage_types {
            if !self.fire.by_damage_type.contains_key(&t.name) {
                return Err(format!(
                    "damage type \"{}\" has no fire.by_damage_type entry",
                    t.name
                ));
            }
            if !self.impact.contains_key(&t.name) {
                return Err(format!("damage type \"{}\" has no impact entry", t.name));
            }
        }
        let damage_names = self
            .fire
            .by_damage_type
            .keys()
            .map(|k| ("fire.by_damage_type", k))
            .chain(self.impact.keys().map(|k| ("impact", k)))
            .chain(
                self.streaks
                    .by_damage_type
                    .keys()
                    .map(|k| ("streaks.by_damage_type", k)),
            );
        for (at, name) in damage_names {
            if classes.damage_kind(name).is_none() {
                return Err(format!("{at} has \"{name}\", not a damage type"));
            }
        }
        let weapon_names = self
            .fire
            .by_weapon
            .keys()
            .map(|k| ("fire.by_weapon", k))
            .chain(
                self.streaks
                    .by_weapon
                    .keys()
                    .map(|k| ("streaks.by_weapon", k)),
            );
        for (at, id) in weapon_names {
            if defs.weapon(id).is_none() {
                return Err(format!("{at} has \"{id}\", not a weapon id"));
            }
        }
        for w in defs.weapons() {
            if self.fire_of(&w.id, &w.damage_type).is_none() {
                return Err(format!("weapon \"{}\" has no shot", w.id));
            }
            if self.impact_of(&w.damage_type).is_none() {
                return Err(format!("weapon \"{}\" has no hit", w.id));
            }
        }
        Ok(())
    }

    /// The shipped table, checked against the shipped atlas. Panics if the shipped files are wrong
    /// (a test reads them; the unit data is checked there too).
    pub fn embedded() -> SpriteTable {
        let table = SpriteTable::parse(EMBEDDED_SPRITES)
            .unwrap_or_else(|e| panic!("assets/config/sprites.ron: {e}"));
        table
            .check_atlas(&SpriteAtlas::embedded())
            .unwrap_or_else(|e| panic!("assets/config/sprites.ron: {e}"));
        table
    }

    /// The shot of a weapon: its own if `fire.by_weapon` has one, else its damage type's.
    pub fn fire_of(&self, weapon_id: &str, damage_type: &str) -> Option<&Burst> {
        self.fire
            .by_weapon
            .get(weapon_id)
            .or_else(|| self.fire.by_damage_type.get(damage_type))
    }

    /// The hit of a damage type.
    pub fn impact_of(&self, damage_type: &str) -> Option<&Impact> {
        self.impact.get(damage_type)
    }

    /// The streak of an instant weapon: its own, else its damage type's, else none.
    pub fn streak_of(&self, weapon_id: &str, damage_type: &str) -> Option<&Streak> {
        self.streaks
            .by_weapon
            .get(weapon_id)
            .or_else(|| self.streaks.by_damage_type.get(damage_type))
    }

    /// The death of a class.
    pub fn death_of(&self, class: DeathClass) -> &Burst {
        match class {
            DeathClass::Infantry => &self.death.infantry,
            DeathClass::Small => &self.death.small,
            DeathClass::Vehicle => &self.death.vehicle,
            DeathClass::Structure => &self.death.structure,
        }
    }

    /// The size limits of an entry.
    pub fn limits_of(&self, entry: &str) -> Option<&EntryLimits> {
        self.entries.get(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Effects;

    fn shipped() -> SpriteTable {
        SpriteTable::embedded()
    }

    fn piece(entry: &str, count: u32, size: f32, time_ms: u32, spread_m: f32, tint: Tint) -> Piece {
        Piece {
            entry: entry.into(),
            count,
            size,
            time_ms,
            spread_m,
            tint,
        }
    }

    fn light(radius_m: f32, colour: (u8, u8, u8), time_ms: u32) -> Option<Light> {
        Some(Light {
            radius_m,
            colour,
            time_ms,
        })
    }

    #[test]
    fn the_shipped_fill_entries_and_lights_are_pinned() {
        let t = shipped();
        assert_eq!(t.fill.max_fill_screens, 0.5);
        assert_eq!(t.fill.drop_order, ["wisp", "chunk", "ember", "earth"]);
        assert_eq!(
            t.lights,
            Lights {
                max_lights: 64,
                max_flame_lights: 8
            }
        );
        let px: Vec<(&str, f32, f32)> = t
            .entries
            .iter()
            .map(|(k, l)| (k.as_str(), l.min_px, l.max_px))
            .collect();
        assert_eq!(
            px,
            [
                ("chunk", 2.0, 32.0),
                ("dot", 2.0, 64.0),
                ("dust", 4.0, 192.0),
                ("earth", 8.0, 256.0),
                ("ember", 1.0, 16.0),
                ("fireball", 4.0, 256.0),
                ("flame", 4.0, 160.0),
                ("muzzle_cannon", 6.0, 256.0),
                ("muzzle_machine_gun", 6.0, 96.0),
                ("muzzle_rifle", 6.0, 96.0),
                ("spark", 2.0, 64.0),
                ("wisp", 4.0, 192.0),
            ]
        );
    }

    #[test]
    fn the_shipped_shots_are_pinned() {
        let t = shipped();
        let bullet = t.fire_of("rifle", "bullet").unwrap();
        assert_eq!(
            bullet.pieces,
            [piece("muzzle_rifle", 1, 1.0, 50, 0.0, Tint::Plain)]
        );
        assert_eq!(bullet.light, light(2.5, (255, 220, 150), 50));
        // The same flash for a pistol and a carbine: they share the damage type.
        assert_eq!(t.fire_of("pistol", "bullet"), Some(bullet));
        assert_eq!(t.fire_of("carbine", "bullet"), Some(bullet));
        let precision = t.fire_of("long_rifle", "precision").unwrap();
        assert_eq!(precision.pieces[0].size, 1.3);
        assert_eq!(precision.pieces[0].time_ms, 60);
        assert_eq!(precision.light, light(3.0, (255, 245, 215), 60));
        for id in ["tower_gun", "automated_gun"] {
            let mg = t.fire_of(id, "bullet").unwrap();
            assert_eq!(
                mg.pieces,
                [piece("muzzle_machine_gun", 1, 1.0, 40, 0.0, Tint::Plain)],
                "{id}"
            );
            assert_eq!(mg.light, light(3.0, (255, 220, 150), 40), "{id}");
        }
        let cannon = t.fire_of("cannon", "cannon").unwrap();
        assert_eq!(
            cannon.pieces,
            [
                piece("muzzle_cannon", 1, 1.0, 80, 0.0, Tint::Plain),
                piece("wisp", 2, 0.4, 1200, 0.6, Tint::GreySmoke),
                piece("dust", 1, 0.5, 600, 1.0, Tint::Ground),
            ]
        );
        assert_eq!(cannon.light, light(7.0, (255, 200, 110), 90));
        let howitzer = t.fire_of("howitzer", "shell").unwrap();
        assert_eq!(howitzer.pieces[0].size, 1.4);
        assert_eq!(howitzer.pieces[0].time_ms, 80);
        // A battery shell is a shell without the howitzer's bigger flash.
        assert_eq!(
            t.fire_of("battery_shell", "shell").unwrap().pieces[0].size,
            1.0
        );
        let rocket = t.fire_of("rocket", "rocket").unwrap();
        assert_eq!(
            rocket.pieces[0],
            piece("fireball", 1, 0.4, 150, 0.0, Tint::Plain)
        );
        assert_eq!(rocket.pieces[1].entry, "wisp");
        assert_eq!(rocket.light, light(4.0, (255, 170, 90), 150));
        // A satchel is set down: no flash, no light.
        let satchel = t.fire_of("satchel_charge", "demolition").unwrap();
        assert_eq!(satchel.pieces.len(), 1);
        assert_eq!(satchel.light, None);
    }

    #[test]
    fn the_shipped_hits_misses_and_deaths_are_pinned() {
        let t = shipped();
        let counts = |name: &str| -> Vec<(String, u32)> {
            t.impact_of(name)
                .unwrap()
                .pieces
                .iter()
                .map(|p| (p.entry.clone(), p.count))
                .collect()
        };
        let own = |v: &[(&str, u32)]| -> Vec<(String, u32)> {
            v.iter().map(|(n, c)| ((*n).to_owned(), *c)).collect()
        };
        assert_eq!(counts("bullet"), own(&[("dust", 1), ("chunk", 2)]));
        assert_eq!(counts("precision"), own(&[("dust", 1), ("chunk", 1)]));
        let cannon = own(&[("earth", 1), ("chunk", 4), ("fireball", 1)]);
        assert_eq!(counts("cannon"), cannon);
        assert_eq!(counts("rocket"), cannon);
        let shell = own(&[("earth", 1), ("chunk", 8), ("fireball", 1), ("wisp", 2)]);
        assert_eq!(counts("shell"), shell);
        assert_eq!(counts("demolition"), shell);
        let bullet = t.impact_of("bullet").unwrap();
        assert_eq!(
            bullet.armour,
            [piece("spark", 2, 1.0, 200, 0.3, Tint::Plain)]
        );
        assert_eq!(bullet.light, None);
        assert!(t.impact_of("cannon").unwrap().armour.is_empty());
        assert_eq!(t.impact_of("cannon").unwrap().pieces[0].size, 0.6);
        assert_eq!(t.impact_of("shell").unwrap().pieces[0].size, 1.0);
        assert_eq!(
            t.impact_of("cannon").unwrap().light,
            light(6.0, (255, 170, 90), 120)
        );
        assert_eq!(
            t.impact_of("rocket").unwrap().light,
            light(6.0, (255, 170, 90), 120)
        );
        assert_eq!(
            t.impact_of("shell").unwrap().light,
            light(10.0, (255, 160, 70), 150)
        );
        assert_eq!(
            t.miss.pieces,
            [piece("dust", 1, 0.5, 600, 0.3, Tint::Ground)]
        );
        assert_eq!(t.miss.light, None);
        let vehicle = t.death_of(DeathClass::Vehicle);
        assert_eq!(
            vehicle.pieces[0],
            piece("fireball", 1, 1.0, 800, 0.0, Tint::Plain)
        );
        assert_eq!(vehicle.pieces[1].entry, "ember");
        assert_eq!(vehicle.pieces[1].count, 6);
        assert_eq!(
            vehicle.pieces[2],
            piece("wisp", 3, 0.8, 2000, 1.2, Tint::BlackSmoke)
        );
        assert_eq!(vehicle.light, light(10.0, (255, 150, 60), 200));
        let structure = t.death_of(DeathClass::Structure);
        assert_eq!(structure.pieces[0].count, 2);
        assert_eq!(structure.light, light(10.0, (255, 150, 60), 200));
        assert_eq!(t.death_of(DeathClass::Small).pieces[0].size, 0.7);
        assert_eq!(t.death_of(DeathClass::Infantry).light, None);
        assert_eq!(t.death_of(DeathClass::Infantry).pieces[0].entry, "dust");
    }

    #[test]
    fn the_shipped_streaks_projectile_and_flames_are_pinned() {
        let t = shipped();
        let s = |one_in, time_ms| Streak {
            one_in,
            size: 1.0,
            time_ms,
        };
        // A rifle: one shot in two; a machine gun: every shot; the sniper: every shot, longer.
        assert_eq!(t.streak_of("rifle", "bullet"), Some(&s(2, 70)));
        assert_eq!(t.streak_of("long_rifle", "precision"), Some(&s(1, 90)));
        assert_eq!(t.streak_of("tower_gun", "bullet"), Some(&s(1, 60)));
        assert_eq!(t.streak_of("automated_gun", "bullet"), Some(&s(1, 60)));
        assert_eq!(t.streak_of("satchel_charge", "demolition"), None);
        assert_eq!(t.streak_of("cannon", "cannon"), None);
        assert_eq!(
            t.projectile,
            Projectile {
                entry: "spark".into(),
                size: 1.0
            }
        );
        let f = &t.flames;
        assert_eq!(
            (f.damage_vehicle.flames_min, f.damage_vehicle.flames_max),
            (2, 4)
        );
        assert_eq!(f.damage_vehicle.size, 1.0);
        assert_eq!(f.damage_structure.size, 2.0);
        assert_eq!(
            (f.wreck.flames_min, f.wreck.flames_max, f.wreck.size),
            (2, 3, 0.8)
        );
        for fl in [&f.damage_vehicle, &f.damage_structure, &f.wreck] {
            assert_eq!(fl.emitters[0].entry, "ember");
            assert_eq!(fl.emitters[0].per_s, 3.0);
            assert_eq!(fl.emitters[1].entry, "wisp");
            assert_eq!(fl.emitters[1].per_s, 2.0);
            assert_eq!(fl.emitters[1].tint, Tint::BlackSmoke);
            assert_eq!(
                fl.light,
                Some(FlameLight {
                    radius_m: 5.0,
                    colour: (255, 150, 60),
                    flicker: 0.3
                })
            );
        }
    }

    fn bad(from: &str, to: &str) -> Result<SpriteTable, String> {
        assert!(EMBEDDED_SPRITES.contains(from), "{from}");
        SpriteTable::parse(&EMBEDDED_SPRITES.replacen(from, to, 1))
    }

    #[test]
    fn a_broken_table_is_refused() {
        let says = |from: &str, to: &str, what: &str| {
            let e = bad(from, to).expect_err(to);
            assert!(e.contains(what), "{to}: {e}");
        };
        says(
            "max_fill_screens: 0.5",
            "max_fill_screens: 0.0",
            "max_fill_screens",
        );
        says(
            "max_fill_screens: 0.5",
            "max_fill_screens: 9.0",
            "max_fill_screens",
        );
        assert!(bad("max_fill_screens: 0.5", "max_fill_screens: NaN").is_err());
        says("\"chunk\", \"ember\"", "\"chunk\", \"chunk\"", "twice");
        says(
            "(min_px: 8.0, max_px: 256.0)",
            "(min_px: 0.0, max_px: 256.0)",
            "min_px",
        );
        says(
            "(min_px: 8.0, max_px: 256.0)",
            "(min_px: 8.0, max_px: 8.0)",
            "max_px",
        );
        says(
            "(min_px: 8.0, max_px: 256.0)",
            "(min_px: 8.0, max_px: 2000.0)",
            "max_px",
        );
        says("max_lights: 64", "max_lights: 0", "max_lights");
        says(
            "max_flame_lights: 8",
            "max_flame_lights: 65",
            "max_flame_lights",
        );
        says("count: 1, size: 1.3", "count: 0, size: 1.3", "count");
        says("count: 1, size: 1.3", "count: 17, size: 1.3", "count");
        says("size: 1.3", "size: 0.0", "size");
        says("size: 1.3", "size: 9.0", "size");
        says("time_ms: 60, spread_m", "time_ms: 5, spread_m", "time_ms");
        says(
            "time_ms: 60, spread_m",
            "time_ms: 99999, spread_m",
            "time_ms",
        );
        says("spread_m: 0.6", "spread_m: 11.0", "spread_m");
        says("radius_m: 2.5", "radius_m: 0.0", "radius_m");
        says("radius_m: 2.5", "radius_m: 99.0", "radius_m");
        says("one_in: 2", "one_in: 0", "one_in");
        says("one_in: 2", "one_in: 17", "one_in");
        says(
            "flames_min: 2, flames_max: 4, size: 1.0",
            "flames_min: 0, flames_max: 4, size: 1.0",
            "flames_min",
        );
        says(
            "flames_min: 2, flames_max: 4, size: 1.0",
            "flames_min: 3, flames_max: 2, size: 1.0",
            "flames_max",
        );
        says("per_s: 3.0", "per_s: 99.0", "per_s");
        says("drift: 0.5", "drift: 2.0", "drift");
        says("flicker: 0.3", "flicker: 1.5", "flicker");
        says(
            "projectile: (entry: \"spark\", size: 1.0)",
            "projectile: (entry: \"spark\", size: 0.0)",
            "projectile.size",
        );
        // A field that is not there, a tint that is not one, a piece list that is empty.
        assert!(bad("tint: Ground", "tint: Mud").is_err());
        assert!(bad("miss: (", "mis: (").is_err());
        assert!(bad("time_ms: 400, spread_m: 0.2", "time_ms: 400, spread: 0.2").is_err());
        says(
            "pieces: [(entry: \"dust\", count: 1, size: 0.5, time_ms: 600, spread_m: 0.3, tint: Ground)],",
            "pieces: [],",
            "no pieces",
        );
    }

    #[test]
    fn every_name_must_be_in_the_atlas() {
        let atlas = SpriteAtlas::embedded();
        let t = shipped();
        t.check_atlas(&atlas).unwrap();
        let err = |from: &str, to: &str| {
            assert!(EMBEDDED_SPRITES.contains(from), "{from}");
            SpriteTable::parse(&EMBEDDED_SPRITES.replacen(from, to, 1))
                .expect("valid on its own")
                .check_atlas(&atlas)
                .expect_err(to)
        };
        // A misspelt entry in a piece, in the limits, in the drop order, in the projectile.
        let e = err(
            "entry: \"muzzle_rifle\", count: 1, size: 1.0, time_ms: 50",
            "entry: \"muzle_rifle\", count: 1, size: 1.0, time_ms: 50",
        );
        assert!(e.contains("muzle_rifle"), "{e}");
        let e = err("drop_order: [\"wisp\"", "drop_order: [\"wips\"");
        assert!(e.contains("wips"), "{e}");
        let e = err(
            "projectile: (entry: \"spark\"",
            "projectile: (entry: \"sparks\"",
        );
        assert!(e.contains("sparks"), "{e}");
        // A row of limits for an entry that is not there, and an entry that has no row.
        let mut u = shipped();
        let l = u.entries.remove("wisp").unwrap();
        u.entries.insert("wips".into(), l);
        let e = u.check_atlas(&atlas).unwrap_err();
        assert!(e.contains("\"wisp\"") && e.contains("no row"), "{e}");
        let mut u = shipped();
        u.entries.insert(
            "wips".into(),
            EntryLimits {
                min_px: 1.0,
                max_px: 16.0,
            },
        );
        assert!(u.check_atlas(&atlas).unwrap_err().contains("wips"));
        // A flash may not be dropped; the projectile must turn along its line.
        let e = err("drop_order: [\"wisp\"", "drop_order: [\"muzzle_rifle\"");
        assert!(e.contains("never dropped"), "{e}");
        let e = err(
            "projectile: (entry: \"spark\"",
            "projectile: (entry: \"dust\"",
        );
        assert!(e.contains("Along"), "{e}");
    }

    #[test]
    fn every_damage_type_and_weapon_of_the_shipped_data_is_mapped() {
        let defs = UnitDefs::embedded();
        let t = shipped();
        t.check_defs(&defs).unwrap();
        let names: Vec<&str> = defs
            .classes()
            .damage_types
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "bullet",
                "precision",
                "rocket",
                "cannon",
                "shell",
                "demolition"
            ]
        );
        for n in &names {
            assert!(t.fire.by_damage_type.contains_key(*n), "fire {n}");
            assert!(t.impact.contains_key(*n), "impact {n}");
        }
        assert_eq!(t.fire.by_damage_type.len(), names.len());
        assert_eq!(t.impact.len(), names.len());
        for w in defs.weapons() {
            assert!(t.fire_of(&w.id, &w.damage_type).is_some(), "{}", w.id);
            assert!(t.impact_of(&w.damage_type).is_some(), "{}", w.id);
        }
        // The death classes are the ones effects.ron has, in the same order and with the same
        // names: a class added there is a field to add here.
        let effects = Effects::embedded();
        let death = &effects.death;
        for (class, list) in DeathClass::ALL.iter().zip([
            &death.infantry,
            &death.small,
            &death.vehicle,
            &death.structure,
        ]) {
            assert!(!list.is_empty(), "{class:?}");
            assert!(!t.death_of(*class).pieces.is_empty(), "{class:?}");
        }
        // Every weapon the table names exists, and every instant weapon of the data with a streak is one.
        for id in t.fire.by_weapon.keys().chain(t.streaks.by_weapon.keys()) {
            assert!(defs.weapon(id).is_some(), "{id}");
        }
        for id in t.streaks.by_weapon.keys() {
            let w = defs.weapon(id).unwrap();
            assert_eq!(w.projectile, crate::units::Projectile::Instant, "{id}");
        }
    }

    #[test]
    fn an_unmapped_damage_type_or_unknown_name_is_refused() {
        let defs = UnitDefs::embedded();
        // A damage type with no shot, none with no hit.
        let mut t = shipped();
        t.fire.by_damage_type.remove("precision");
        assert!(t.check_defs(&defs).unwrap_err().contains("\"precision\""));
        let mut t = shipped();
        t.impact.remove("demolition");
        assert!(t.check_defs(&defs).unwrap_err().contains("\"demolition\""));
        // A name that is no damage type, no weapon.
        let mut t = shipped();
        let b = t.fire.by_damage_type["bullet"].clone();
        t.fire.by_damage_type.insert("laser".into(), b);
        assert!(t.check_defs(&defs).unwrap_err().contains("\"laser\""));
        let mut t = shipped();
        let b = t.fire.by_weapon["howitzer"].clone();
        t.fire.by_weapon.insert("mortar".into(), b);
        assert!(t.check_defs(&defs).unwrap_err().contains("\"mortar\""));
        let mut t = shipped();
        let s = t.streaks.by_weapon["tower_gun"];
        t.streaks.by_weapon.insert("mortar".into(), s);
        assert!(t.check_defs(&defs).unwrap_err().contains("\"mortar\""));
        let mut t = shipped();
        let s = t.streaks.by_damage_type["bullet"];
        t.streaks.by_damage_type.insert("bulet".into(), s);
        assert!(t.check_defs(&defs).unwrap_err().contains("\"bulet\""));
    }

    #[test]
    fn a_mapped_but_empty_flame_atlas_is_refused() {
        // The flames need a looping Flame entry in the atlas.
        let mut atlas = SpriteAtlas::embedded();
        for e in &mut atlas.entries {
            if e.kind == SpriteKind::Flame {
                e.loops = false;
            }
        }
        assert!(shipped().check_atlas(&atlas).unwrap_err().contains("loops"));
    }
}
