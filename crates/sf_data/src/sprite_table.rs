//! What the animated effect sprites show for each event (WP11.11q1a), in `assets/config/sprites.ron`:
//! per weapon or damage class a shot, a hit, a miss, a death, a streak, and the flames of damage and
//! wrecks; the fill budget, the size limits of each entry and the order in which entries are dropped.
//! Presentation only; no checksum depends on it. **Nothing reads this table yet**: the renderer
//! (q1b) draws the sprites and the game (q1c) turns events into them. The rules are in
//! `docs/rules/sprite_look.md`.
//!
//! The file is checked three ways: [`SpriteTable::parse`] (ranges and shape, a key written twice, what one
//! event asks for), [`SpriteTable::check_atlas`] (every entry drawn is in the sprite atlas, fits the use and
//! has size limits), and [`SpriteTable::check_defs`] (every damage type and weapon named is real, every damage
//! type of the shipped data is mapped). [`SpriteTable::embedded`] runs the first two; `check_defs` is run by
//! the tests only, until the game that reads the table (q1c) calls it at load.
//!
//! ```
//! use sf_data::sprite_table::SpriteTable;
//!
//! let table = SpriteTable::embedded();
//! assert!(table.fill.max_fill_screens > 0.0);
//! assert!(table.fire_of("rifle", "bullet").is_some());
//! ```

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use serde::Deserialize;
use serde::de::{Deserializer, Error as _, MapAccess, Visitor};

use crate::sprites::{SpriteAtlas, SpriteKind, Turn};
use crate::units::UnitDefs;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_SPRITES: &str = include_str!("../../../assets/config/sprites.ron");

/// Most pieces of one kind an event may make.
pub const MAX_COUNT: u32 = 16;
/// Most pieces of all kinds together an event may make, the extra ones on armour included.
pub const MAX_EVENT_PIECES: u32 = 24;
/// Most sprites one burning object may have at a time: its flames, and what its emitters have in the air.
pub const MAX_FIRE_SPRITES: f32 = 32.0;
/// Most light quads a frame may have: what the buffer of the renderer holds.
pub const MAX_LIGHTS: u32 = 64;

/// How a piece is coloured by what is under it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Tint {
    /// As drawn.
    Plain,
    /// The colour of the ground at the event.
    Ground,
    /// [`Smoke::grey`], multiplied into a lit entry.
    GreySmoke,
    /// [`Smoke::black`], multiplied into a lit entry.
    BlackSmoke,
    /// [`Smoke::white`], multiplied into a lit entry: steam.
    WhiteSteam,
}

/// How a piece moves after it has started. All zero, or left out of a piece: it stays where it is.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// Away from the event, level, metres a second: each piece its own direction and a speed from 0 to
    /// this. `0.0..=30.0`.
    pub spread_mps: f32,
    /// Up, metres a second at the start, `0.0..=30.0`.
    pub rise_mps: f32,
    /// What it falls by, metres a second each second, `0.0..=30.0`; 0 = it keeps climbing.
    pub gravity_mps2: f32,
    /// How fast the outward speed dies out: after `t` seconds `e^(-drag t)` of it is left. The rise is not
    /// slowed. `0.0..=20.0`.
    pub drag_per_s: f32,
    /// The share of the wind it goes along with, `0.0..=1.0`.
    pub drift: f32,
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
    /// How long it is there, milliseconds, `10..=10000`. A book is played whole in that time.
    pub time_ms: u32,
    /// The pieces of one event start scattered over this many metres, `0.0..=10.0`.
    pub spread_m: f32,
    pub tint: Tint,
    /// It begins this much later than the event, `0..=2000` milliseconds.
    #[serde(default)]
    pub delay_ms: u32,
    #[serde(default)]
    pub motion: Motion,
}

/// A short flash of light on ground and units round an event.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// `0.5..=30.0` metres.
    pub radius_m: f32,
    /// sRGB bytes.
    pub colour: (u8, u8, u8),
    /// In the middle of the light the scene is multiplied by `1 + L`, with `L` the colour in linear light
    /// times this: 1.0 with white doubles it. `0.05..=8.0`.
    pub strength: f32,
    /// It falls to nothing in this time, `10..=2000` milliseconds.
    pub time_ms: u32,
}

/// A shot, a miss or a death: pieces and perhaps a light.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Burst {
    pub pieces: Vec<Piece>,
    #[serde(default)]
    pub light: Option<Light>,
    /// Fire and smoke are drawn this much nearer to the eye, `0.0..=10.0` metres: before the hull they come from. Read
    /// for deaths.
    #[serde(default)]
    pub nearer_m: f32,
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

/// The streak of an instant weapon: a spark that flies from the muzzle to the hit.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Streak {
    /// One shot in this many gets a streak, `1..=16`.
    pub one_in: u32,
    /// Times the spark's world size, `0.05..=8.0`: how thick it is.
    pub size: f32,
    /// How long it flies, `10..=2000` milliseconds.
    pub time_ms: u32,
    /// How long it is along its way, `0.0..=8.0` metres, never longer than it has flown; 0 = as long as the spark is.
    #[serde(default)]
    pub length_m: f32,
}

/// The shots: by damage type, and by weapon id where a weapon differs.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fire {
    #[serde(deserialize_with = "unique_map")]
    pub by_damage_type: BTreeMap<String, Burst>,
    #[serde(deserialize_with = "unique_map")]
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
    #[serde(deserialize_with = "unique_map")]
    pub by_damage_type: BTreeMap<String, Streak>,
    #[serde(deserialize_with = "unique_map")]
    pub by_weapon: BTreeMap<String, Streak>,
}

/// The sprite of a projectile in flight.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Projectile {
    pub entry: String,
    pub size: f32,
    /// As [`Streak::length_m`].
    #[serde(default)]
    pub length_m: f32,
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
    /// How many times its size at the start it is at the end, `1.0..=8.0` (left out = 1: it keeps its size).
    #[serde(default = "one")]
    pub grow: f32,
    pub motion: Motion,
}

fn one() -> f32 {
    1.0
}

/// A steady glow that flickers.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlameLight {
    /// `0.5..=30.0` metres.
    pub radius_m: f32,
    /// sRGB bytes.
    pub colour: (u8, u8, u8),
    /// As [`Light::strength`], `0.05..=8.0`.
    pub strength: f32,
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
    /// Times the flame's world size, `0.05..=8.0`, on a body of `body_m`; on another body everything is as much larger
    /// or smaller as the body is, between 0.6 and 2 times.
    pub size: f32,
    /// `0.5..=50.0` metres.
    pub body_m: f32,
    /// Where it burns on a model without anchors: this share of the body's length above the ground, `0.0..=1.0`, and
    /// behind its middle, `-0.5..=0.5`.
    pub height: f32,
    pub back: f32,
    /// There the flames stand within this many metres of the place, on a body of `body_m`, `0.0..=10.0`.
    pub spread_m: f32,
    /// On a model with anchors the first flame of each stands on it, and the others within this many metres, whatever the
    /// size of the body: a step further there may be no roof, `0.0..=2.0`.
    pub anchor_spread_m: f32,
    /// The flames are drawn so much nearer to the eye, so that the hull does not cut them off, `0.0..=10.0` metres.
    #[serde(default)]
    pub nearer_m: f32,
    pub emitters: Vec<Emitter>,
    #[serde(default)]
    pub light: Option<FlameLight>,
    /// How it burns down, from the first to the last moment of a wreck; what is between two rows is between their
    /// numbers. Empty: it burns the same all the time.
    #[serde(default)]
    pub life: Vec<Stage>,
}

/// How much of the fire there is at a moment of a wreck's life. All `0.0..=1.0`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    /// The share of its life that is over.
    pub at: f32,
    /// The share of the flames, embers and light.
    pub fire: f32,
    /// The share of the smoke, and how thick it is.
    pub smoke: f32,
    pub thick: f32,
}

/// The fire of damage and of wrecks.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlameTable {
    /// The share of `fill.max_fill_screens` that standing fires may take, and never more, `0.05..=0.9`.
    pub share: f32,
    /// The same of `lights.max_light_screens`, `0.05..=0.9`.
    pub light_share: f32,
    /// Their smoke goes with this many times the wind near the ground, `0.0..=20.0`.
    pub wind_times: f32,
    /// What a guided rocket leaves behind it.
    pub trail: Emitter,
    pub damage_vehicle: Flames,
    pub damage_structure: Flames,
    pub wreck: Flames,
    pub rubble: Flames,
}

/// What a finished building gives off while it stands (WP11.12v): from the anchors whose names start with `anchor`,
/// the first `max_anchors` of them.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IdleSmoke {
    pub anchor: String,
    pub emitter: Emitter,
}

/// A steady lamp at every anchor whose name starts with `anchor`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lamp {
    pub anchor: String,
    /// `0.5..=30.0` metres.
    pub radius_m: f32,
    /// sRGB bytes.
    pub colour: (u8, u8, u8),
    /// As [`Light::strength`], `0.05..=8.0`.
    pub strength: f32,
    /// Times the glow entry's world size, `0.05..=8.0`.
    pub glow_size: f32,
    /// Of the glow at its head in a light preset of `flash` 1, `0.05..=1.0`.
    pub glow_opacity: f32,
}

/// The smoke, steam and lamps of working buildings.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Working {
    /// Anchors of one prefix on one building that are used, `1..=8`.
    pub max_anchors: u32,
    /// The entry of the small glow at a lamp's head (the light on the ground alone is hard to see).
    pub glow: String,
    /// The glow is drawn this much nearer to the eye than its anchor, `0.0..=3.0` metres, so that the wall, frame or
    /// eave at the lamp does not slice it.
    pub glow_pull_m: f32,
    /// The glow fades out over this many metres before what is behind it, `0.05..=3.0`.
    pub glow_fade_m: f32,
    /// How much of what is behind it a glow hides, `0..=1`: 0 only adds light, 1 paints over it like a disc.
    pub glow_cover: f32,
    pub chimney: IdleSmoke,
    pub steam: IdleSmoke,
    /// A steam anchor lower than this above the ground is a vent, `0.5..=30.0` metres.
    pub tall_from_m: f32,
    pub vent: Emitter,
    pub door: Lamp,
    pub flood: Lamp,
    /// Lamp lights in a frame, `0..=64`: they take only what flashes and fires leave of `lights.max_lights`.
    pub max_lamps: u32,
    /// They cover at most this many screens of area together, `0.05..=4.0`, apart from `lights.max_light_screens`.
    pub max_lamp_screens: f32,
}

/// The fill an event frame may cost and what goes first when it is over.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    /// The quads of a frame cover at most this many screens of area together, `0.05..=4.0`.
    pub max_fill_screens: f32,
    /// Drawn smaller before anything is dropped, first to last: the entry and the least share of its side,
    /// `0.25..=1.0`. Each is in `drop_order`.
    pub shrink: Vec<(String, f32)>,
    /// How fast they grow back when there is room again, in shares of the side a second, `0.1..=20.0`.
    pub grow_back_per_s: f32,
    /// The entries dropped first to last (the oldest of one entry first); a muzzle flash may not be here.
    pub drop_order: Vec<String>,
    /// The entries that are drawn even when they alone are over the budget. Every entry with size limits
    /// is here or in `drop_order`, not in both.
    pub never_drop: Vec<String>,
}

/// One colour of smoke.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SmokeColour {
    /// sRGB bytes, multiplied into the entry in linear light.
    pub colour: (u8, u8, u8),
    /// Multiplied into colour and cover alike, `0.05..=1.0`.
    pub opacity: f32,
}

/// What [`Tint::GreySmoke`] and [`Tint::BlackSmoke`] stand for.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Smoke {
    pub grey: SmokeColour,
    pub black: SmokeColour,
    pub white: SmokeColour,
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
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lights {
    /// All light quads of a frame, `1..=64`.
    pub max_lights: u32,
    /// Of them, those of steady fires, `0..=max_lights`.
    pub max_flame_lights: u32,
    /// The light quads of a frame cover at most this many screens of area together, `0.05..=4.0`.
    pub max_light_screens: f32,
}

/// The whole table.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpriteTable {
    pub fill: Fill,
    #[serde(deserialize_with = "unique_map")]
    pub entries: BTreeMap<String, EntryLimits>,
    pub lights: Lights,
    pub smoke: Smoke,
    pub fire: Fire,
    #[serde(deserialize_with = "unique_map")]
    pub impact: BTreeMap<String, Impact>,
    pub miss: Burst,
    pub death: Death,
    pub streaks: Streaks,
    pub projectile: Projectile,
    pub flames: FlameTable,
    pub working: Working,
}

/// Reads a map and refuses a key that is written twice: a plain map keeps the last one without a word.
fn unique_map<'de, D, V>(d: D) -> Result<BTreeMap<String, V>, D::Error>
where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
{
    struct Unique<V>(PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Unique<V> {
        type Value = BTreeMap<String, V>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map without a key written twice")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((k, v)) = map.next_entry::<String, V>()? {
                if out.insert(k.clone(), v).is_some() {
                    return Err(A::Error::custom(format!("key \"{k}\" is written twice")));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Unique(PhantomData))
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
    )?;
    range_u(&format!("{at} ({}) delay_ms", p.entry), p.delay_ms, 0, 2000)?;
    check_motion(&format!("{at} ({})", p.entry), &p.motion)
}

fn check_motion(at: &str, m: &Motion) -> Result<(), String> {
    range_f(&format!("{at} spread_mps"), m.spread_mps, 0.0, 30.0)?;
    range_f(&format!("{at} rise_mps"), m.rise_mps, 0.0, 30.0)?;
    range_f(&format!("{at} gravity_mps2"), m.gravity_mps2, 0.0, 30.0)?;
    range_f(&format!("{at} drag_per_s"), m.drag_per_s, 0.0, 20.0)?;
    range_f(&format!("{at} drift"), m.drift, 0.0, 1.0)
}

/// The pieces of one event: each in range, and together not more than [`MAX_EVENT_PIECES`].
fn check_pieces(at: &str, pieces: &[Piece], armour: &[Piece]) -> Result<(), String> {
    if pieces.is_empty() {
        return Err(format!("{at} has no pieces"));
    }
    let mut total: u32 = 0;
    for p in pieces.iter().chain(armour) {
        check_piece(at, p)?;
        total = total.saturating_add(p.count);
    }
    if total > MAX_EVENT_PIECES {
        return Err(format!(
            "{at} makes {total} pieces, at most {MAX_EVENT_PIECES} an event"
        ));
    }
    Ok(())
}

fn check_strength(at: &str, strength: f32) -> Result<(), String> {
    range_f(&format!("{at} light.strength"), strength, 0.05, 8.0)
}

fn check_light(at: &str, l: &Option<Light>) -> Result<(), String> {
    if let Some(l) = l {
        range_f(&format!("{at} light.radius_m"), l.radius_m, 0.5, 30.0)?;
        check_strength(at, l.strength)?;
        range_u(&format!("{at} light.time_ms"), l.time_ms, 10, 2000)?;
    }
    Ok(())
}

fn check_burst(at: &str, b: &Burst) -> Result<(), String> {
    check_pieces(at, &b.pieces, &[])?;
    range_f(&format!("{at} nearer_m"), b.nearer_m, 0.0, 10.0)?;
    check_light(at, &b.light)
}

fn check_streak(at: &str, s: &Streak) -> Result<(), String> {
    range_u(&format!("{at} one_in"), s.one_in, 1, 16)?;
    range_f(&format!("{at} size"), s.size, 0.05, 8.0)?;
    range_f(&format!("{at} length_m"), s.length_m, 0.0, 8.0)?;
    range_u(&format!("{at} time_ms"), s.time_ms, 10, 2000)
}

fn check_emitter(at: &str, e: &Emitter) -> Result<(), String> {
    let w = format!("{at} emitter {}", e.entry);
    range_f(&format!("{w} per_s"), e.per_s, 0.0, 60.0)?;
    range_f(&format!("{w} size"), e.size, 0.05, 8.0)?;
    range_f(&format!("{w} grow"), e.grow, 1.0, 8.0)?;
    range_u(&format!("{w} time_ms"), e.time_ms, 10, 10_000)?;
    check_motion(&w, &e.motion)
}

fn check_flames(at: &str, f: &Flames) -> Result<(), String> {
    range_u(&format!("{at} flames_min"), f.flames_min, 1, 8)?;
    range_u(&format!("{at} flames_max"), f.flames_max, f.flames_min, 8)?;
    range_f(&format!("{at} size"), f.size, 0.05, 8.0)?;
    range_f(&format!("{at} body_m"), f.body_m, 0.5, 50.0)?;
    range_f(&format!("{at} height"), f.height, 0.0, 1.0)?;
    range_f(&format!("{at} back"), f.back, -0.5, 0.5)?;
    range_f(&format!("{at} spread_m"), f.spread_m, 0.0, 10.0)?;
    range_f(
        &format!("{at} anchor_spread_m"),
        f.anchor_spread_m,
        0.0,
        2.0,
    )?;
    range_f(&format!("{at} nearer_m"), f.nearer_m, 0.0, 10.0)?;
    for (i, s) in f.life.iter().enumerate() {
        for (name, v) in [
            ("at", s.at),
            ("fire", s.fire),
            ("smoke", s.smoke),
            ("thick", s.thick),
        ] {
            range_f(&format!("{at} life {name}"), v, 0.0, 1.0)?;
        }
        if i > 0 && s.at <= f.life[i - 1].at {
            return Err(format!("{at} life: the rows must be in order of `at`"));
        }
    }
    let mut sprites = f.flames_max as f32;
    for e in &f.emitters {
        check_emitter(at, e)?;
        sprites += e.per_s * e.time_ms as f32 / 1000.0;
    }
    if sprites > MAX_FIRE_SPRITES {
        return Err(format!(
            "{at} has {sprites} sprites at a time, at most {MAX_FIRE_SPRITES} an object"
        ));
    }
    if let Some(l) = &f.light {
        range_f(&format!("{at} light.radius_m"), l.radius_m, 0.5, 30.0)?;
        check_strength(at, l.strength)?;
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
        for (at, list) in [
            ("fill.drop_order", &t.fill.drop_order),
            ("fill.never_drop", &t.fill.never_drop),
        ] {
            for (i, name) in list.iter().enumerate() {
                if list[..i].contains(name) {
                    return Err(format!("{at} has \"{name}\" twice"));
                }
            }
        }
        for (i, (name, least)) in t.fill.shrink.iter().enumerate() {
            range_f(&format!("fill.shrink \"{name}\""), *least, 0.25, 1.0)?;
            if t.fill.shrink[..i].iter().any(|(n, _)| n == name) {
                return Err(format!("fill.shrink has \"{name}\" twice"));
            }
        }
        range_f("fill.grow_back_per_s", t.fill.grow_back_per_s, 0.1, 20.0)?;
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
        range_f(
            "lights.max_light_screens",
            t.lights.max_light_screens,
            0.05,
            4.0,
        )?;
        range_f("smoke.grey.opacity", t.smoke.grey.opacity, 0.05, 1.0)?;
        range_f("smoke.black.opacity", t.smoke.black.opacity, 0.05, 1.0)?;
        range_f("smoke.white.opacity", t.smoke.white.opacity, 0.05, 1.0)?;
        let w = &t.working;
        range_u("working.max_anchors", w.max_anchors, 1, 8)?;
        check_emitter("working.chimney", &w.chimney.emitter)?;
        check_emitter("working.steam", &w.steam.emitter)?;
        range_f("working.tall_from_m", w.tall_from_m, 0.5, 30.0)?;
        check_emitter("working.vent", &w.vent)?;
        for (at, l) in [("working.door", &w.door), ("working.flood", &w.flood)] {
            range_f(&format!("{at} radius_m"), l.radius_m, 0.5, 30.0)?;
            range_f(&format!("{at} strength"), l.strength, 0.05, 8.0)?;
            range_f(&format!("{at} glow_size"), l.glow_size, 0.05, 8.0)?;
            range_f(&format!("{at} glow_opacity"), l.glow_opacity, 0.05, 1.0)?;
        }
        range_f("working.glow_pull_m", w.glow_pull_m, 0.0, 3.0)?;
        range_f("working.glow_fade_m", w.glow_fade_m, 0.05, 3.0)?;
        range_f("working.glow_cover", w.glow_cover, 0.0, 1.0)?;
        range_u("working.max_lamps", w.max_lamps, 0, MAX_LIGHTS)?;
        range_f("working.max_lamp_screens", w.max_lamp_screens, 0.05, 4.0)?;
        for (k, b) in &t.fire.by_damage_type {
            check_burst(&format!("fire.by_damage_type \"{k}\""), b)?;
        }
        for (k, b) in &t.fire.by_weapon {
            check_burst(&format!("fire.by_weapon \"{k}\""), b)?;
        }
        for (k, i) in &t.impact {
            let at = format!("impact \"{k}\"");
            check_pieces(&at, &i.pieces, &i.armour)?;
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
        range_f("projectile.length_m", t.projectile.length_m, 0.0, 8.0)?;
        check_flames("flames.damage_vehicle", &t.flames.damage_vehicle)?;
        check_flames("flames.damage_structure", &t.flames.damage_structure)?;
        check_flames("flames.wreck", &t.flames.wreck)?;
        check_flames("flames.rubble", &t.flames.rubble)?;
        range_f("flames.share", t.flames.share, 0.05, 0.9)?;
        range_f("flames.light_share", t.flames.light_share, 0.05, 0.9)?;
        range_f("flames.wind_times", t.flames.wind_times, 0.0, 20.0)?;
        check_emitter("flames.trail", &t.flames.trail)?;
        Ok(t)
    }

    /// Every entry the table names: where, and which. The streaks and the flames name none: they are the
    /// atlas's Spark and Flame, which [`SpriteTable::check_atlas`] adds.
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
        u.push(("flames.trail".into(), self.flames.trail.entry.as_str()));
        u.push(("projectile".into(), self.projectile.entry.as_str()));
        for (at, f) in [
            ("flames.damage_vehicle", &self.flames.damage_vehicle),
            ("flames.damage_structure", &self.flames.damage_structure),
            ("flames.wreck", &self.flames.wreck),
            ("flames.rubble", &self.flames.rubble),
        ] {
            for e in &f.emitters {
                u.push((format!("{at} emitter"), e.entry.as_str()));
            }
        }
        for (at, i) in [
            ("working.chimney", &self.working.chimney),
            ("working.steam", &self.working.steam),
        ] {
            u.push((at.into(), i.emitter.entry.as_str()));
        }
        u.push(("working.vent".into(), self.working.vent.entry.as_str()));
        u.push(("working.glow".into(), self.working.glow.as_str()));
        u
    }

    /// That an entry something draws is in the atlas and has size limits.
    fn check_drawn(&self, atlas: &SpriteAtlas, at: &str, name: &str) -> Result<(), String> {
        if atlas.entry(name).is_none() {
            return Err(format!(
                "{at}: \"{name}\" is not an entry of the sprite atlas"
            ));
        }
        if !self.entries.contains_key(name) {
            return Err(format!("{at}: \"{name}\" has no row under entries"));
        }
        Ok(())
    }

    /// Checks the table against the sprite atlas: every entry that anything draws exists and has size
    /// limits (the spark of the streaks and the flame of the flames too), a row of `entries` is for a real
    /// entry, the streaks and the projectile use an entry that turns along a line, the flames use a looping
    /// flame, no muzzle flash is in the drop order, and every entry with limits is either in the drop order
    /// or never dropped.
    pub fn check_atlas(&self, atlas: &SpriteAtlas) -> Result<(), String> {
        for (at, name) in self.uses() {
            self.check_drawn(atlas, &at, name)?;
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
        for (name, _) in &self.fill.shrink {
            if !self.fill.drop_order.contains(name) {
                return Err(format!(
                    "fill.shrink has \"{name}\", not in fill.drop_order"
                ));
            }
        }
        for name in &self.fill.never_drop {
            if atlas.entry(name).is_none() {
                return Err(format!(
                    "fill.never_drop has \"{name}\", not an entry of the sprite atlas"
                ));
            }
        }
        for name in self.entries.keys() {
            let dropped = self.fill.drop_order.contains(name);
            let never = self.fill.never_drop.contains(name);
            if dropped && never {
                return Err(format!(
                    "\"{name}\" is in both fill.drop_order and fill.never_drop"
                ));
            }
            if !dropped && !never {
                return Err(format!(
                    "\"{name}\" is in neither fill.drop_order nor fill.never_drop"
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
            match atlas.of_kind(SpriteKind::Spark) {
                Some(e) if e.turn == Turn::Along => self.check_drawn(atlas, "streaks", &e.name)?,
                _ => return Err("streaks need a Spark entry that turns Along".into()),
            }
        }
        match atlas.of_kind(SpriteKind::Flame) {
            Some(e) if e.loops => self.check_drawn(atlas, "flames", &e.name)?,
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

    /// A piece that stays where it is.
    fn piece(entry: &str, count: u32, size: f32, time_ms: u32, spread_m: f32, tint: Tint) -> Piece {
        Piece {
            entry: entry.into(),
            count,
            size,
            time_ms,
            spread_m,
            tint,
            delay_ms: 0,
            motion: Motion::default(),
        }
    }

    /// Spread, rise, gravity, drag, drift.
    fn motion(m: [f32; 5]) -> Motion {
        Motion {
            spread_mps: m[0],
            rise_mps: m[1],
            gravity_mps2: m[2],
            drag_per_s: m[3],
            drift: m[4],
        }
    }

    fn later(p: Piece, delay_ms: u32) -> Piece {
        Piece { delay_ms, ..p }
    }

    fn moving(p: Piece, m: [f32; 5]) -> Piece {
        Piece {
            motion: motion(m),
            ..p
        }
    }

    fn light(r: f32, colour: (u8, u8, u8), strength: f32, time_ms: u32) -> Option<Light> {
        Some(Light {
            radius_m: r,
            colour,
            strength,
            time_ms,
        })
    }

    fn burst(pieces: Vec<Piece>, light: Option<Light>) -> Burst {
        Burst {
            pieces,
            light,
            nearer_m: 0.0,
        }
    }

    #[test]
    fn the_shipped_fill_entries_and_lights_are_pinned() {
        let t = shipped();
        assert_eq!(t.fill.max_fill_screens, 2.0);
        assert_eq!(
            t.fill.drop_order,
            [
                "wisp", "earth", "dust", "chunk", "ember", "fireball", "flame"
            ]
        );
        let shrink = [("wisp", 0.5), ("dust", 0.7), ("earth", 0.7)];
        assert_eq!(t.fill.shrink, shrink.map(|(n, s)| (n.to_owned(), s)));
        assert_eq!(t.fill.grow_back_per_s, 1.5);
        assert_eq!(
            t.fill.never_drop,
            [
                "muzzle_rifle",
                "muzzle_machine_gun",
                "muzzle_cannon",
                "spark",
                "dot"
            ]
        );
        assert_eq!(
            t.lights,
            Lights {
                max_lights: 64,
                max_flame_lights: 8,
                max_light_screens: 0.5
            }
        );
        assert_eq!(
            t.smoke,
            Smoke {
                grey: SmokeColour {
                    colour: (150, 150, 150),
                    opacity: 0.4
                },
                black: SmokeColour {
                    colour: (40, 38, 36),
                    opacity: 0.85
                },
                white: SmokeColour {
                    colour: (232, 236, 240),
                    opacity: 0.55
                }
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
                ("chunk", 6.0, 40.0),
                ("dot", 2.0, 64.0),
                ("dust", 18.0, 192.0),
                ("earth", 64.0, 512.0),
                ("ember", 4.0, 16.0),
                ("fireball", 20.0, 448.0),
                ("flame", 4.0, 160.0),
                ("muzzle_cannon", 64.0, 256.0),
                ("muzzle_machine_gun", 22.0, 96.0),
                ("muzzle_rifle", 20.0, 96.0),
                ("spark", 18.0, 64.0),
                ("wisp", 12.0, 256.0),
            ]
        );
    }

    #[test]
    fn the_shipped_shots_are_pinned() {
        use Tint::{GreySmoke, Ground, Plain};
        let t = shipped();
        let smoke = [1.0, 1.0, 0.0, 1.0, 0.5];
        let dust = [3.0, 0.3, 0.0, 3.0, 0.2];
        let bullet = burst(
            vec![piece("muzzle_rifle", 1, 1.0, 65, 0.0, Plain)],
            light(2.5, (255, 220, 150), 1.0, 65),
        );
        let precision = burst(
            vec![piece("muzzle_rifle", 1, 1.3, 70, 0.0, Plain)],
            light(3.0, (255, 245, 215), 1.0, 70),
        );
        let rocket = burst(
            vec![
                piece("fireball", 1, 0.4, 150, 0.0, Plain),
                moving(piece("wisp", 1, 0.4, 1200, 0.4, GreySmoke), smoke),
            ],
            light(4.0, (255, 170, 90), 1.5, 150),
        );
        let cannon = burst(
            vec![
                piece("muzzle_cannon", 1, 1.0, 80, 0.0, Plain),
                moving(piece("wisp", 2, 0.4, 1200, 0.6, GreySmoke), smoke),
                moving(piece("dust", 1, 0.5, 600, 1.0, Ground), dust),
            ],
            light(7.0, (255, 200, 110), 2.0, 90),
        );
        let shell = burst(
            vec![
                piece("muzzle_cannon", 1, 1.0, 80, 0.0, Plain),
                moving(piece("wisp", 2, 0.5, 1200, 0.8, GreySmoke), smoke),
                moving(piece("dust", 1, 0.6, 600, 1.2, Ground), dust),
            ],
            light(7.0, (255, 200, 110), 2.0, 90),
        );
        // A satchel is set down: no flash, no light.
        let puff = piece("dust", 1, 0.3, 400, 0.3, Ground);
        let demolition = burst(vec![moving(puff, [0.5, 0.3, 0.0, 3.0, 0.2])], None);
        let machine_gun = burst(
            vec![piece("muzzle_machine_gun", 1, 1.0, 60, 0.0, Plain)],
            light(3.0, (255, 220, 150), 1.0, 60),
        );
        let howitzer = burst(
            vec![
                piece("muzzle_cannon", 1, 1.4, 80, 0.0, Plain),
                moving(piece("wisp", 2, 0.6, 1200, 1.0, GreySmoke), smoke),
                moving(piece("dust", 1, 0.8, 600, 1.5, Ground), dust),
            ],
            light(7.0, (255, 200, 110), 2.0, 90),
        );
        // A weapon's own shot goes before that of its damage type.
        assert_eq!(t.fire_of("pistol", "bullet"), Some(&bullet));
        assert_eq!(t.fire_of("tower_gun", "bullet"), Some(&machine_gun));
        assert_eq!(t.fire_of("battery_shell", "shell"), Some(&shell));
        assert_eq!(t.fire_of("howitzer", "shell"), Some(&howitzer));

        let by_type = [
            ("bullet", bullet),
            ("precision", precision),
            ("rocket", rocket),
            ("cannon", cannon),
            ("shell", shell),
            ("demolition", demolition.clone()),
            // WP12.9-1: the transmitter charge, a copy of the satchel's.
            ("charge", demolition),
        ];
        assert_eq!(t.fire.by_damage_type.len(), by_type.len());
        for (name, b) in &by_type {
            assert_eq!(&t.fire.by_damage_type[*name], b, "{name}");
        }
        let by_weapon = [
            ("tower_gun", machine_gun.clone()),
            ("automated_gun", machine_gun),
            ("howitzer", howitzer),
        ];
        assert_eq!(t.fire.by_weapon.len(), by_weapon.len());
        for (id, b) in &by_weapon {
            assert_eq!(&t.fire.by_weapon[*id], b, "{id}");
        }
    }

    #[test]
    fn the_shipped_hits_misses_and_deaths_are_pinned() {
        use Tint::{BlackSmoke, Ground, Plain};
        let t = shipped();
        let up = |mps: f32| [0.0, mps, 0.0, 0.0, 0.0];
        let low = |spread: f32, rise: f32| [spread, rise, 0.0, 3.0, 0.2];
        let thrown = |spread: f32, rise: f32| [spread, rise, 9.8, 0.0, 0.0];
        let small_arms = |chunks: u32, spread_m: f32| Impact {
            pieces: vec![
                moving(piece("dust", 1, 0.3, 300, 0.2, Ground), low(1.0, 0.5)),
                moving(
                    piece("chunk", chunks, 1.0, 300, spread_m, Ground),
                    thrown(2.0, 1.5),
                ),
            ],
            armour: vec![moving(
                piece("spark", 2, 1.0, 200, 0.3, Plain),
                thrown(6.0, 2.0),
            )],
            light: None,
        };
        let gun = Impact {
            pieces: vec![
                piece("earth", 1, 0.8, 1200, 0.0, Ground),
                moving(piece("chunk", 4, 1.0, 800, 1.5, Ground), thrown(4.0, 4.0)),
                moving(piece("fireball", 1, 0.8, 350, 0.0, Plain), up(1.0)),
            ],
            armour: vec![],
            light: light(6.0, (255, 170, 90), 1.5, 120),
        };
        let shell = Impact {
            pieces: vec![
                piece("earth", 1, 1.5, 1200, 0.0, Ground),
                moving(piece("chunk", 8, 1.0, 1000, 2.5, Ground), thrown(6.0, 5.0)),
                moving(piece("fireball", 1, 1.2, 400, 0.0, Plain), up(1.0)),
                moving(
                    piece("wisp", 2, 0.8, 1800, 1.5, Ground),
                    [2.0, 2.0, 0.0, 1.5, 0.7],
                ),
            ],
            armour: vec![],
            light: light(10.0, (255, 160, 70), 2.5, 150),
        };
        let hits = [
            ("bullet", small_arms(2, 0.4)),
            ("precision", small_arms(1, 0.3)),
            ("rocket", gun.clone()),
            ("cannon", gun),
            ("shell", shell.clone()),
            ("demolition", shell.clone()),
            ("charge", shell),
        ];
        assert_eq!(t.impact.len(), hits.len());
        for (name, i) in &hits {
            assert_eq!(t.impact_of(name), Some(i), "{name}");
        }
        let miss = moving(piece("dust", 1, 0.5, 600, 0.3, Ground), low(1.5, 0.5));
        assert_eq!(t.miss, burst(vec![miss], None));

        let infantry = moving(piece("dust", 1, 0.35, 400, 0.2, Ground), low(1.0, 0.4));
        let small = vec![
            moving(
                piece("fireball", 1, 2.1, 600, 0.0, Plain),
                [0.0, 1.5, 0.0, 0.0, 0.0],
            ),
            piece("earth", 1, 1.0, 1100, 0.0, Ground),
            moving(
                piece("dust", 3, 1.0, 1000, 0.8, Ground),
                [6.0, 0.4, 0.0, 3.0, 0.2],
            ),
            moving(
                piece("chunk", 5, 1.4, 900, 1.0, Plain),
                [5.0, 4.4, 9.8, 0.0, 0.0],
            ),
            moving(
                piece("ember", 4, 1.0, 900, 1.0, Plain),
                [4.0, 4.5, 10.0, 0.5, 0.3],
            ),
            later(
                moving(
                    piece("wisp", 2, 2.15, 2400, 0.8, BlackSmoke),
                    [1.0, 1.0, 0.0, 1.5, 0.6],
                ),
                150,
            ),
            later(
                moving(
                    piece("wisp", 2, 1.95, 2400, 0.8, BlackSmoke),
                    [1.0, 2.6, 0.0, 1.5, 0.6],
                ),
                150,
            ),
            later(
                moving(
                    piece("wisp", 1, 1.7, 2400, 0.8, BlackSmoke),
                    [1.0, 4.2, 0.0, 1.5, 0.6],
                ),
                150,
            ),
        ];
        let vehicle = vec![
            moving(
                piece("fireball", 1, 2.7, 650, 0.0, Plain),
                [0.0, 1.5, 0.0, 0.0, 0.0],
            ),
            later(
                moving(
                    piece("fireball", 1, 1.85, 600, 2.0, Plain),
                    [1.0, 2.0, 0.0, 0.0, 0.0],
                ),
                130,
            ),
            piece("earth", 1, 1.5, 1200, 0.0, Ground),
            moving(
                piece("dust", 4, 1.6, 1100, 1.5, Ground),
                [9.0, 0.4, 0.0, 3.0, 0.2],
            ),
            moving(
                piece("chunk", 5, 1.8, 1200, 1.5, Plain),
                [7.0, 5.9, 9.8, 0.0, 0.0],
            ),
            moving(
                piece("ember", 5, 1.4, 1000, 1.5, Plain),
                [6.0, 6.0, 12.0, 0.5, 0.3],
            ),
            later(
                moving(
                    piece("wisp", 2, 2.8, 2800, 1.2, BlackSmoke),
                    [1.0, 1.0, 0.0, 1.5, 0.6],
                ),
                200,
            ),
            later(
                moving(
                    piece("wisp", 2, 2.6, 2800, 1.2, BlackSmoke),
                    [1.0, 2.8, 0.0, 1.5, 0.6],
                ),
                200,
            ),
            later(
                moving(
                    piece("wisp", 2, 2.4, 2800, 1.2, BlackSmoke),
                    [1.0, 4.6, 0.0, 1.5, 0.6],
                ),
                200,
            ),
        ];
        let structure = vec![
            moving(
                piece("fireball", 2, 3.4, 900, 2.5, Plain),
                [1.0, 1.5, 0.0, 0.0, 0.0],
            ),
            later(
                moving(
                    piece("fireball", 1, 2.1, 800, 4.0, Plain),
                    [1.0, 2.5, 0.0, 0.0, 0.0],
                ),
                180,
            ),
            piece("earth", 1, 2.0, 1300, 0.0, Ground),
            moving(
                piece("dust", 4, 1.6, 1300, 3.0, Ground),
                [12.0, 0.5, 0.0, 3.0, 0.2],
            ),
            moving(
                piece("chunk", 4, 2.0, 1400, 3.0, Plain),
                [8.0, 6.9, 9.8, 0.0, 0.0],
            ),
            moving(
                piece("ember", 4, 1.5, 1200, 3.0, Plain),
                [8.0, 7.2, 12.0, 0.5, 0.3],
            ),
            later(
                moving(
                    piece("wisp", 2, 3.4, 3000, 3.0, BlackSmoke),
                    [1.6, 1.2, 0.0, 1.5, 0.6],
                ),
                250,
            ),
            later(
                moving(
                    piece("wisp", 2, 3.2, 3000, 3.0, BlackSmoke),
                    [1.6, 3.4, 0.0, 1.5, 0.6],
                ),
                250,
            ),
            later(
                moving(
                    piece("wisp", 2, 3.0, 3000, 3.0, BlackSmoke),
                    [1.6, 5.6, 0.0, 1.5, 0.6],
                ),
                250,
            ),
        ];
        let fire = |r, strength, ms| light(r, (255, 150, 60), strength, ms);
        let near = |b: Burst, nearer_m| Burst { nearer_m, ..b };
        for (class, want) in [
            (DeathClass::Infantry, burst(vec![infantry], None)),
            (
                DeathClass::Small,
                near(burst(small, fire(8.0, 2.5, 220)), 2.5),
            ),
            (
                DeathClass::Vehicle,
                near(burst(vehicle, fire(12.0, 4.0, 300)), 3.5),
            ),
            (
                DeathClass::Structure,
                near(burst(structure, fire(15.0, 4.5, 350)), 6.0),
            ),
        ] {
            assert_eq!(t.death_of(class), &want, "{class:?}");
        }
    }

    /// A chunk that is thrown up is back at its height when its time is over, within a tenth.
    #[test]
    fn the_shipped_chunks_fly_out_and_fall_back() {
        for (name, i) in &shipped().impact {
            let p = i.pieces.iter().find(|p| p.entry == "chunk").expect(name);
            assert!(p.motion.spread_mps > 0.0, "{name}");
            let back_s = 2.0 * p.motion.rise_mps / p.motion.gravity_mps2;
            let share = back_s * 1000.0 / p.time_ms as f32;
            assert!((0.9..=1.1).contains(&share), "{name}: {share}");
        }
    }

    /// So are the chunks and the embers of a death: they fly in arcs, and the table says so, not the code.
    #[test]
    fn the_shipped_chunks_and_embers_of_a_death_fly_in_arcs() {
        let t = shipped();
        for class in [
            DeathClass::Small,
            DeathClass::Vehicle,
            DeathClass::Structure,
        ] {
            let burst = t.death_of(class);
            for entry in ["chunk", "ember"] {
                let p = burst.pieces.iter().find(|p| p.entry == entry).expect(entry);
                let back_s = 2.0 * p.motion.rise_mps / p.motion.gravity_mps2;
                let share = back_s * 1000.0 / p.time_ms as f32;
                assert!((0.9..=1.1).contains(&share), "{class:?} {entry}: {share}");
            }
        }
    }

    #[test]
    fn the_shipped_streaks_projectile_and_flames_are_pinned() {
        let t = shipped();
        let s = |one_in, size, time_ms, length_m| Streak {
            one_in,
            size,
            time_ms,
            length_m,
        };
        // A rifle: one shot in two; a machine gun: every shot; the sniper: every shot, longer.
        let by_type = [
            ("bullet", s(2, 0.7, 70, 3.5)),
            ("precision", s(1, 0.8, 90, 5.0)),
        ];
        let by_weapon = [
            ("tower_gun", s(1, 0.7, 60, 3.5)),
            ("automated_gun", s(1, 0.7, 60, 3.5)),
        ];
        for (all, want) in [
            (&t.streaks.by_damage_type, by_type),
            (&t.streaks.by_weapon, by_weapon),
        ] {
            assert_eq!(all.len(), want.len());
            for (k, v) in &want {
                assert_eq!(&all[*k], v, "{k}");
            }
        }
        assert_eq!(t.streak_of("rifle", "bullet"), Some(&s(2, 0.7, 70, 3.5)));
        assert_eq!(
            t.streak_of("tower_gun", "bullet"),
            Some(&s(1, 0.7, 60, 3.5))
        );
        assert_eq!(t.streak_of("satchel_charge", "demolition"), None);
        assert_eq!(
            t.projectile,
            Projectile {
                entry: "spark".into(),
                size: 1.0,
                length_m: 3.0
            }
        );
        let emitter = |(entry, tint): (&str, Tint), per_s, size, time_ms, grow, m| Emitter {
            entry: entry.into(),
            per_s,
            size,
            time_ms,
            tint,
            grow,
            motion: motion(m),
        };
        // An ember that spreads and rises, and black smoke that grows and goes with the wind.
        let ember = |per_s, size, time_ms, m: [f32; 2]| {
            let m = [m[0], m[1], 0.0, 0.0, 0.5];
            emitter(("ember", Tint::Plain), per_s, size, time_ms, 1.0, m)
        };
        let wisp = |per_s, size, time_ms, grow, m: [f32; 2]| {
            let m = [m[0], m[1], 0.0, 0.0, 1.0];
            emitter(("wisp", Tint::BlackSmoke), per_s, size, time_ms, grow, m)
        };
        // `place`: body, height, back, spread, nearer.
        let fire = |flames: [u32; 2], size, place: [f32; 5], emitters, radius_m| Flames {
            flames_min: flames[0],
            flames_max: flames[1],
            size,
            body_m: place[0],
            height: place[1],
            back: place[2],
            spread_m: place[3],
            anchor_spread_m: 0.5,
            nearer_m: place[4],
            emitters,
            light: Some(FlameLight {
                radius_m,
                colour: (255, 150, 60),
                strength: 0.8,
                flicker: 0.3,
            }),
            life: Vec::new(),
        };
        let burns_down = |f: Flames| Flames {
            life: [
                [0.0, 1.0, 1.0, 1.0],
                [0.3, 1.0, 1.0, 1.0],
                [0.5, 0.4, 0.6, 0.7],
                [0.65, 0.0, 0.2, 0.5],
                [0.88, 0.0, 0.0, 0.2],
            ]
            .map(|[at, fire, smoke, thick]| Stage {
                at,
                fire,
                smoke,
                thick,
            })
            .to_vec(),
            ..f
        };
        assert_eq!(
            t.flames,
            FlameTable {
                share: 0.75,
                light_share: 0.4,
                wind_times: 2.5,
                trail: emitter(
                    ("wisp", Tint::GreySmoke),
                    22.0,
                    0.22,
                    1100,
                    2.5,
                    [0.3, 0.4, 0.0, 0.0, 0.5]
                ),
                damage_vehicle: fire(
                    [1, 2],
                    0.75,
                    [6.0, 0.3, 0.3, 0.7, 1.5],
                    vec![
                        ember(3.0, 1.0, 900, [0.5, 2.4]),
                        wisp(5.0, 0.6, 2400, 2.2, [0.2, 2.2])
                    ],
                    5.0
                ),
                damage_structure: fire(
                    [3, 4],
                    1.6,
                    [12.0, 0.4, 0.0, 1.6, 1.5],
                    vec![
                        ember(3.0, 1.4, 1000, [0.8, 3.0]),
                        wisp(5.0, 0.8, 2800, 2.2, [0.5, 3.2])
                    ],
                    7.0
                ),
                wreck: burns_down(fire(
                    [3, 5],
                    1.1,
                    [6.0, 0.22, 0.2, 1.0, 1.5],
                    vec![
                        ember(4.0, 1.0, 900, [0.6, 2.6]),
                        wisp(6.0, 0.85, 2700, 2.2, [0.3, 2.4])
                    ],
                    5.0
                )),
                rubble: Flames {
                    anchor_spread_m: 2.0,
                    ..burns_down(fire(
                        [3, 5],
                        1.3,
                        [12.0, 0.06, 0.0, 3.0, 1.0],
                        vec![
                            ember(4.0, 1.2, 1000, [0.8, 2.8]),
                            wisp(6.0, 0.85, 2800, 2.2, [0.6, 2.8])
                        ],
                        7.0
                    ))
                },
            }
        );
    }

    fn bad(from: &str, to: &str) -> Result<SpriteTable, String> {
        assert!(EMBEDDED_SPRITES.contains(from), "{from}");
        SpriteTable::parse(&EMBEDDED_SPRITES.replacen(from, to, 1))
    }

    fn says(from: &str, to: &str, what: &str) {
        let e = bad(from, to).expect_err(to);
        assert!(e.contains(what), "{to}: {e}");
    }

    #[test]
    fn a_motion_out_of_range_is_refused() {
        // The first of each is a piece of a shot; the last two belong to an emitter.
        for (from, field, over) in [
            ("spread_mps: 1.0", "spread_mps", "30.5"),
            ("rise_mps: 1.0", "rise_mps", "30.5"),
            ("gravity_mps2: 0.0", "gravity_mps2", "30.5"),
            ("drag_per_s: 1.0", "drag_per_s", "20.5"),
            ("drift: 0.5", "drift", "1.5"),
            ("rise_mps: 2.6", "rise_mps", "30.5"),
            ("rise_mps: 3.2", "rise_mps", "30.5"),
        ] {
            for v in [over, "-0.5", "NaN"] {
                says(from, &format!("{field}: {v}"), field);
            }
        }
        // All five are written, or the whole motion is left out.
        says("gravity_mps2: 0.0, ", "", "gravity_mps2");
        says("spread_mps: 1.0", "speed_mps: 1.0", "speed_mps");
    }

    #[test]
    fn a_light_strength_out_of_range_is_refused() {
        // 2.0 is a cannon's flash, 0.8 a steady fire.
        for from in ["strength: 2.0", "strength: 0.8"] {
            for v in ["0.0", "8.5", "NaN"] {
                says(from, &format!("strength: {v}"), "light.strength");
            }
        }
    }

    #[test]
    fn a_key_written_twice_is_refused() {
        // One in each of the maps, by giving a row the name of its neighbour.
        for (from, old, new) in [
            ("\"flame\":  ", "flame", "earth"),
            (
                "\"precision\": (\n                pieces",
                "precision",
                "bullet",
            ),
            (
                "\"automated_gun\": (\n                pieces",
                "automated_gun",
                "tower_gun",
            ),
            (
                "\"precision\": (\n            pieces",
                "precision",
                "bullet",
            ),
            ("\"precision\": (one_in", "precision", "bullet"),
            ("\"automated_gun\": (one_in", "automated_gun", "tower_gun"),
        ] {
            says(
                from,
                &from.replace(old, new),
                &format!("\"{new}\" is written twice"),
            );
        }
    }

    #[test]
    fn an_event_that_asks_for_too_much_is_refused() {
        // A bullet's hit is one dust, and chunks, and sparks on armour. Every count stays in range.
        let hit = |chunks: u32, sparks: u32| {
            let mut text = EMBEDDED_SPRITES.to_owned();
            for (entry, count) in [("chunk", chunks), ("spark", sparks)] {
                let from = format!("(entry: \"{entry}\", count: 2,");
                assert!(text.contains(&from), "{from}");
                let to = format!("(entry: \"{entry}\", count: {count},");
                text = text.replacen(&from, &to, 1);
            }
            SpriteTable::parse(&text)
        };
        assert!(hit(16, 7).is_ok());
        let e = hit(16, 8).unwrap_err();
        assert!(e.contains("25 pieces"), "{e}");
        // A burning vehicle: 2 flames, 12 wisps, and embers of 0.9 seconds.
        assert!(bad("per_s: 3.0, size: 1.0", "per_s: 19.0, size: 1.0").is_ok());
        let what = "sprites at a time";
        says("per_s: 3.0, size: 1.0", "per_s: 21.0, size: 1.0", what);
    }

    #[test]
    fn a_broken_table_is_refused() {
        says(
            "max_fill_screens: 2.0",
            "max_fill_screens: 0.0",
            "max_fill_screens",
        );
        says(
            "max_fill_screens: 2.0",
            "max_fill_screens: 9.0",
            "max_fill_screens",
        );
        assert!(bad("max_fill_screens: 2.0", "max_fill_screens: NaN").is_err());
        says("\"chunk\", \"ember\"", "\"chunk\", \"chunk\"", "twice");
        says("(\"wisp\", 0.5)", "(\"wisp\", 0.2)", "fill.shrink");
        says("(\"wisp\", 0.5)", "(\"wisp\", 1.1)", "fill.shrink");
        says("(\"wisp\", 0.5)", "(\"dust\", 0.5)", "twice");
        says("grow_back_per_s: 1.5", "grow_back_per_s: 0.0", "grow_back");
        says("grow_back_per_s: 1.5", "grow_back_per_s: 21.0", "grow_back");
        says(
            "(min_px: 64.0, max_px: 512.0)",
            "(min_px: 0.0, max_px: 512.0)",
            "min_px",
        );
        says(
            "(min_px: 64.0, max_px: 512.0)",
            "(min_px: 64.0, max_px: 64.0)",
            "max_px",
        );
        says(
            "(min_px: 64.0, max_px: 512.0)",
            "(min_px: 64.0, max_px: 2000.0)",
            "max_px",
        );
        says("max_lights: 64", "max_lights: 0", "max_lights");
        says("max_lights: 64", "max_lights: 65", "max_lights");
        says(
            "max_light_screens: 0.5",
            "max_light_screens: 5.0",
            "max_light_screens",
        );
        says("opacity: 0.4", "opacity: 0.0", "smoke.grey.opacity");
        says("opacity: 0.85", "opacity: 1.5", "smoke.black.opacity");
        says("\"spark\", \"dot\"]", "\"dot\", \"dot\"]", "twice");
        says(
            "max_flame_lights: 8",
            "max_flame_lights: 65",
            "max_flame_lights",
        );
        says("count: 1, size: 1.3", "count: 0, size: 1.3", "count");
        says("count: 1, size: 1.3", "count: 17, size: 1.3", "count");
        says("size: 1.3", "size: 0.0", "size");
        says("size: 1.3", "size: 9.0", "size");
        says("time_ms: 70, spread_m", "time_ms: 5, spread_m", "time_ms");
        says(
            "time_ms: 70, spread_m",
            "time_ms: 99999, spread_m",
            "time_ms",
        );
        says("spread_m: 0.6", "spread_m: 11.0", "spread_m");
        says("radius_m: 2.5", "radius_m: 0.0", "radius_m");
        says("radius_m: 2.5", "radius_m: 99.0", "radius_m");
        says("one_in: 2", "one_in: 0", "one_in");
        says("one_in: 2", "one_in: 17", "one_in");
        says(
            "flames_min: 1, flames_max: 2, size: 0.75",
            "flames_min: 0, flames_max: 2, size: 0.75",
            "flames_min",
        );
        says(
            "flames_min: 1, flames_max: 2, size: 0.75",
            "flames_min: 3, flames_max: 2, size: 0.75",
            "flames_max",
        );
        says("nearer_m: 6.0", "nearer_m: 10.5", "nearer_m");
        says("delay_ms: 130", "delay_ms: 2001", "delay_ms");
        says("length_m: 5.0", "length_m: 8.5", "length_m");
        says("length_m: 3.0", "length_m: -1.0", "projectile.length_m");
        says("per_s: 3.0", "per_s: 99.0", "per_s");
        says("drift: 0.5", "drift: 2.0", "drift");
        says("flicker: 0.3", "flicker: 1.5", "flicker");
        says("share: 0.75", "share: 0.95", "flames.share");
        says("light_share: 0.4", "light_share: 0.95", "light_share");
        says("light_share: 0.4", "light_share: 0.0", "light_share");
        says(
            "anchor_spread_m: 0.5",
            "anchor_spread_m: 2.5",
            "anchor_spread_m",
        );
        says("wind_times: 2.5", "wind_times: 21.0", "wind_times");
        says("body_m: 6.0", "body_m: 0.0", "body_m");
        says("height: 0.3", "height: 1.1", "height");
        says("back: 0.3", "back: 0.6", "back");
        says("spread_m: 0.7", "spread_m: 10.5", "spread_m");
        says("grow: 2.5", "grow: 0.5", "grow");
        says("(at: 0.3, fire: 1.0", "(at: 0.3, fire: 1.1", "life fire");
        says("(at: 0.3, fire: 1.0", "(at: 0.0, fire: 1.0", "in order");
        says(
            "projectile: (entry: \"spark\", size: 1.0",
            "projectile: (entry: \"spark\", size: 0.0",
            "projectile.size",
        );
        // A field that is not there, a tint that is not one, a piece list that is empty.
        assert!(bad("tint: Ground", "tint: Mud").is_err());
        assert!(bad("miss: (", "mis: (").is_err());
        assert!(bad("time_ms: 400, spread_m: 0.2", "time_ms: 400, spread: 0.2").is_err());
        says(
            "pieces: [(entry: \"dust\", count: 1, size: 0.5, time_ms: 600, spread_m: 0.3, tint: Ground, \
             motion: (spread_mps: 1.5, rise_mps: 0.5, gravity_mps2: 0.0, drag_per_s: 3.0, drift: 0.2))],",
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
            "entry: \"muzzle_rifle\", count: 1, size: 1.0, time_ms: 65",
            "entry: \"muzle_rifle\", count: 1, size: 1.0, time_ms: 65",
        );
        assert!(e.contains("\"muzle_rifle\" is not an entry"), "{e}");
        let e = err("drop_order: [\"wisp\"", "drop_order: [\"wips\"");
        assert!(e.contains("wips"), "{e}");
        let e = err(
            "projectile: (entry: \"spark\"",
            "projectile: (entry: \"sparks\"",
        );
        assert!(e.contains("\"sparks\" is not an entry"), "{e}");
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
        // Only what may go is drawn smaller.
        let e = err("(\"wisp\", 0.5)", "(\"spark\", 0.5)");
        assert!(e.contains("\"spark\", not in fill.drop_order"), "{e}");
        let e = err(
            "projectile: (entry: \"spark\"",
            "projectile: (entry: \"dust\"",
        );
        assert!(e.contains("Along"), "{e}");
    }

    #[test]
    fn everything_that_is_drawn_has_size_limits() {
        let atlas = SpriteAtlas::embedded();
        // The flame is named by no piece: only the flames draw it. Without its row the file is refused.
        let row = "        \"flame\":              (min_px: 4.0, max_px: 160.0),\n";
        let e = bad(row, "").unwrap().check_atlas(&atlas).unwrap_err();
        assert!(e.contains("flames: \"flame\" has no row"), "{e}");
        // The spark of the streaks, when nothing else draws a spark.
        let mut t = shipped();
        t.projectile.entry = "muzzle_rifle".into();
        for i in t.impact.values_mut() {
            i.armour.clear();
        }
        t.check_atlas(&atlas).unwrap();
        t.entries.remove("spark");
        let e = t.check_atlas(&atlas).unwrap_err();
        assert!(e.contains("streaks: \"spark\" has no row"), "{e}");
        // The projectile, a piece on armour and an emitter, each with an entry whose row is gone.
        let refused = |change: &dyn Fn(&mut SpriteTable), says: &str| {
            let mut t = shipped();
            change(&mut t);
            t.entries.remove("dot");
            let e = t.check_atlas(&atlas).unwrap_err();
            assert!(e.contains(says), "{e}");
        };
        refused(
            &|t| t.projectile.entry = "dot".into(),
            "projectile: \"dot\" has no row",
        );
        refused(
            &|t| t.impact.get_mut("bullet").unwrap().armour[0].entry = "dot".into(),
            "armour piece: \"dot\" has no row",
        );
        refused(
            &|t| t.flames.wreck.emitters[0].entry = "dot".into(),
            "flames.wreck emitter: \"dot\" has no row",
        );
    }

    #[test]
    fn every_entry_is_dropped_in_turn_or_never() {
        let atlas = SpriteAtlas::embedded();
        let refused = |change: &dyn Fn(&mut Fill), says: &str| {
            let mut t = shipped();
            change(&mut t.fill);
            let e = t.check_atlas(&atlas).unwrap_err();
            assert!(e.contains(says), "{e}");
        };
        refused(
            &|f| f.never_drop.retain(|n| n != "spark"),
            "\"spark\" is in neither",
        );
        refused(
            &|f| f.never_drop.push("flame".into()),
            "\"flame\" is in both",
        );
        refused(
            &|f| f.never_drop.push("wips".into()),
            "fill.never_drop has \"wips\"",
        );
    }

    #[test]
    fn a_streak_needs_a_spark_that_turns_along_the_line() {
        let mut atlas = SpriteAtlas::embedded();
        for e in &mut atlas.entries {
            if e.kind == SpriteKind::Spark {
                e.turn = Turn::Free;
            }
        }
        // The projectile is something else that turns, so that its own check does not answer.
        let mut t = shipped();
        t.projectile.entry = "muzzle_rifle".into();
        let e = t.check_atlas(&atlas).unwrap_err();
        assert!(e.contains("streaks need a Spark entry"), "{e}");
        // Without streaks no spark is asked for.
        t.streaks.by_damage_type.clear();
        t.streaks.by_weapon.clear();
        t.check_atlas(&atlas).unwrap();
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
                "demolition",
                "charge"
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

#[cfg(test)]
mod working_pins {
    use super::*;

    /// The shipped numbers of the working buildings (WP11.12v).
    #[test]
    fn the_shipped_working_numbers() {
        let t = SpriteTable::embedded();
        let w = &t.working;
        assert_eq!((w.max_anchors, w.glow.as_str()), (4, "dot"));
        assert_eq!((w.max_lamps, w.max_lamp_screens), (24, 1.8));
        assert_eq!(w.glow_cover, 0.0);
        assert_eq!((w.glow_pull_m, w.glow_fade_m), (0.9, 0.6));
        let v = &w.vent;
        assert_eq!(
            (
                w.tall_from_m,
                v.entry.as_str(),
                v.per_s,
                v.size,
                v.time_ms,
                v.tint
            ),
            (5.5, "wisp", 3.0, 0.22, 1500, Tint::WhiteSteam)
        );
        for (i, anchor, per_s, size, time_ms, tint) in [
            (&w.chimney, "fx_chimney", 6.0, 0.6, 3600, Tint::GreySmoke),
            (&w.steam, "fx_steam", 6.0, 0.6, 3200, Tint::WhiteSteam),
        ] {
            let e = &i.emitter;
            assert_eq!((i.anchor.as_str(), e.entry.as_str()), (anchor, "wisp"));
            assert_eq!(
                (e.per_s, e.size, e.time_ms, e.tint),
                (per_s, size, time_ms, tint)
            );
        }
        for (l, anchor, radius, colour, strength, glow) in [
            (&w.door, "light_door", 11.0, (255, 172, 80), 8.0, 0.65),
            (&w.flood, "light_flood", 15.0, (255, 200, 130), 8.0, 0.9),
        ] {
            assert_eq!(
                (l.anchor.as_str(), l.radius_m, l.colour),
                (anchor, radius, colour)
            );
            assert_eq!(
                (l.strength, l.glow_size, l.glow_opacity),
                (strength, glow, 0.9)
            );
        }
        assert_eq!(
            (t.smoke.white.colour, t.smoke.white.opacity),
            ((232, 236, 240), 0.55)
        );
    }
}
