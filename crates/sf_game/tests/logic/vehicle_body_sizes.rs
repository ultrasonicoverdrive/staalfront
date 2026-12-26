//! WP11.12p: the collision body of a vehicle (a disc of diameter `body`, or `size` when it has none,
//! `docs/rules/collision.md`) matches the hull of its set v6 model, so settled neighbours do not drive into
//! each other. Round 2 split the body from the `size`: the `size` (reach, hits, splash, sight, mass, wrecks)
//! is back at its numbers of before; the pushing, the formation lattice and the arrival slots use `body`.
//!
//! Three things are pinned here:
//!
//! * `the_shipped_sizes_are_these`: the `size` and the `body` of every vehicle of the shipped `unit_defs.ron`
//!   as literals (a changed value fails it), and where a disc could not cover the hull (the vessels) it says so;
//! * `a_land_vehicle_disc_covers_its_hull`: the diameter of the disc is at least the diagonal of the hull
//!   box measured from the model files (node transforms applied, the barrel left out, as the hull is the
//!   root part), so two touching discs cannot leave the hulls overlapping, whatever way they face;
//! * `a_settled_crowd_has_no_overlapping_hulls`: twelve vehicles of each land kind, six coming from the
//!   west and six from the north (so they face two ways), sent to one point in the real world with the
//!   shipped unit table; once all have stopped no two hull boxes (oriented by facing) overlap by more
//!   than `SLACK_M`.
//!
//! The hull boxes come from the same loader the game uses (`sf_render::glb::load_glb_file`). The box is the
//! root part `hull` of the finest level; turret and barrel are children and are not in it.
//! `HULL_PROBE=1 cargo test -p sf_game --test vehicle_body_sizes -- --nocapture` prints the numbers.

use std::path::{Path, PathBuf};

use sf_data::units::{Category, DefFile, DefSources, Model, UnitDefs};
use sf_math::{Fx, Vec2};
use sf_render::glam::{Mat4, Vec3};
use sf_render::glb::{self, AxisConvention};
use sf_sim::{Command, EntityId, Kind, Order, PlayerId, World, WorldConfig};

/// How deep two hull boxes may reach into each other at rest, in metres. The collision slack is a
/// thirty-second of a cell (0.125 m) per pair and the push settles to half of it; a quarter of a metre is
/// twice the slack, and about what a track's skirt hides.
const SLACK_M: f32 = 0.25;
const CELL_M: f32 = 4.0;
/// Ticks a crowd may take to settle.
const MAX_TICKS: u64 = 8000;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// A hull box on the ground: the extent along the facing (x) and across it (z) of the root part, metres.
#[derive(Copy, Clone, Debug)]
struct Hull {
    min: [f32; 2],
    max: [f32; 2],
}

impl Hull {
    fn length(&self) -> f32 {
        self.max[0] - self.min[0]
    }
    fn width(&self) -> f32 {
        self.max[1] - self.min[1]
    }
    /// The diameter of the circle around the box centred on the unit's origin: twice the farthest corner.
    fn reach_diameter_m(&self) -> f32 {
        let fx = self.min[0].abs().max(self.max[0].abs());
        let fz = self.min[1].abs().max(self.max[1].abs());
        2.0 * (fx * fx + fz * fz).sqrt()
    }
}

/// The hull box of a model file: the vertices of the root part of the finest level, node transforms applied.
fn hull_of(rel: &str) -> Hull {
    let model = glb::load_glb_file(&assets().join(rel), &AxisConvention::ENGINE)
        .unwrap_or_else(|e| panic!("{rel}: {e}"));
    let level = &model.levels[0];
    let mut world: Vec<Mat4> = Vec::new();
    for part in &level.parts {
        world.push(match part.parent {
            Some(p) => world[p] * part.rest,
            None => part.rest,
        });
    }
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for (i, part) in level.parts.iter().enumerate() {
        if part.parent.is_some() {
            continue; // turret and barrel
        }
        assert_eq!(part.name, "hull", "{rel}: the root part is the hull");
        for v in &part.mesh.vertices {
            let p = world[i].transform_point3(Vec3::from(v.position));
            min = [min[0].min(p.x), min[1].min(p.z)];
            max = [max[0].max(p.x), max[1].max(p.z)];
        }
    }
    Hull { min, max }
}

/// A role of the shipped table that is drawn with set v6: its id, kind, size in thousandths of a cell,
/// whether it floats, and the union of the hull boxes of its v6 files.
struct Vehicle {
    id: String,
    kind: u16,
    body_milli: i64,
    vessel: bool,
    hull: Hull,
}

fn vehicles(defs: &UnitDefs) -> Vec<Vehicle> {
    let mut out = Vec::new();
    for d in defs.units() {
        if !matches!(d.category, Category::Vehicle | Category::Vessel) {
            continue;
        }
        let files: Vec<&String> = std::iter::once(&d.model)
            .chain(d.models.values())
            .filter_map(|m| match m {
                Model::Glb(p) if p.starts_with("set_v6/") => Some(p),
                _ => None,
            })
            .collect();
        if files.is_empty() {
            continue;
        }
        let mut hull = hull_of(files[0]);
        for f in &files[1..] {
            let h = hull_of(f);
            for k in 0..2 {
                hull.min[k] = hull.min[k].min(h.min[k]);
                hull.max[k] = hull.max[k].max(h.max[k]);
            }
        }
        out.push(Vehicle {
            id: d.id.clone(),
            kind: d.kind,
            body_milli: d.body.unwrap_or(d.size).milli(),
            vessel: d.category == Category::Vessel,
            hull,
        });
    }
    out
}

fn defs() -> UnitDefs {
    let a = assets();
    UnitDefs::load(&a.join("config"), &a).expect("unit definitions load")
}

/// The shipped definitions, but in this test's table only the demolition team is not used up
/// (`consumed_on_use` off), so that it may fire at a vehicle and the rules of reach and contact can be driven
/// with its satchel. With `short` the satchel's range is also put back to 0.5 (its value before WP4.5-fix),
/// so that the contact rule still decides a case.
fn defs_with_a_satchel_for_vehicles(short: bool) -> UnitDefs {
    let mut sources = DefSources::embedded();
    let flag = "flags: (consumed_on_use: true),";
    assert_eq!(
        sources.units.text.matches(flag).count(),
        1,
        "the team's flag"
    );
    let units = sources
        .units
        .text
        .replace(flag, "flags: (consumed_on_use: false),");
    sources.units = DefFile {
        name: sources.units.name,
        text: &units,
    };
    let long = "id: \"satchel_charge\", range: 1.5,";
    assert!(sources.weapons.text.contains(long), "the satchel's line");
    let range = if short {
        "id: \"satchel_charge\", range: 0.5,"
    } else {
        long
    };
    let weapons = sources.weapons.text.replace(long, range);
    sources.weapons = DefFile {
        name: sources.weapons.name,
        text: &weapons,
    };
    UnitDefs::from_sources(&sources, None).expect("unit definitions with a satchel for vehicles")
}

/// The `size` and the collision body of the vehicles, in thousandths of a cell, as shipped (the body is the
/// size where the definition gives none: the vessels).
const SHIPPED_SIZES: [(&str, i64, i64); 11] = [
    ("harvester", 1500, 2200),
    ("light_tank", 1200, 1600),
    ("heavy_tank", 1500, 2000),
    ("siege_artillery", 1500, 1900),
    ("repair_truck", 1300, 1700),
    ("transport_truck", 1300, 1800),
    ("light_transport", 1200, 1700),
    ("amphibious_transport", 1500, 2000),
    ("gunboat", 1500, 1500),
    ("supply_truck", 1300, 1700),
    ("ferry", 3000, 3000),
];

#[test]
fn the_shipped_sizes_are_these() {
    let defs = defs();
    for (id, size, body) in SHIPPED_SIZES {
        let d = defs.unit(id).unwrap_or_else(|| panic!("{id} is shipped"));
        assert_eq!(d.size.milli(), size, "size of {id}");
        assert_eq!(d.body.unwrap_or(d.size).milli(), body, "body of {id}");
        // And the simulation gets that body, with the size beside it.
        let sim = defs.sim_unit(d.kind).unwrap();
        assert_eq!(
            sim.body,
            d.body.unwrap_or(d.size).to_fx(),
            "sim body of {id}"
        );
        assert_eq!(sim.size, d.size.to_fx(), "sim size of {id}");
        assert_ne!(sim.body == sim.size, body != size, "{id}");
    }
    // Every v6 vehicle of the table is in the list above.
    for v in vehicles(&defs) {
        assert!(
            SHIPPED_SIZES.iter().any(|(id, _, _)| *id == v.id),
            "{} is not pinned",
            v.id
        );
    }
}

#[test]
fn a_land_vehicle_disc_covers_its_hull() {
    let defs = defs();
    let mut seen = 0;
    for v in vehicles(&defs).iter().filter(|v| !v.vessel) {
        seen += 1;
        let disc_m = v.body_milli as f32 / 1000.0 * CELL_M;
        let need_m = v.hull.reach_diameter_m();
        if std::env::var_os("HULL_PROBE").is_some() {
            eprintln!(
                "{:22} hull {:.2} x {:.2} m, circle {:.2} m = {:.3} cells, size {:.3}",
                v.id,
                v.hull.length(),
                v.hull.width(),
                need_m,
                need_m / CELL_M,
                v.body_milli as f32 / 1000.0
            );
        }
        assert!(
            disc_m + 0.001 >= need_m,
            "{}: disc {disc_m:.2} m across, the hull needs {need_m:.2} m",
            v.id
        );
        // And it does not overshoot by more than a tenth of a cell (the data is in tenths).
        assert!(
            disc_m <= need_m + 0.1 * CELL_M + 0.001,
            "{}: disc {disc_m:.2} m is more than 0.1 cell wider than the {need_m:.2} m needed",
            v.id
        );
    }
    assert_eq!(seen, 9, "nine land vehicle roles wear a set v6 model");
}

#[test]
fn the_vessels_are_known_not_to_be_covered() {
    // A disc cannot cover an 18 m boat of 5 m beam (it would be 4.7 cells across); the vessels keep a body
    // that is a fraction of their length. This is the gap, written down: if somebody gives the boats a
    // covering size, or oriented bodies arrive, this test is the place to change.
    let defs = defs();
    for v in vehicles(&defs).iter().filter(|v| v.vessel) {
        let disc_m = v.body_milli as f32 / 1000.0 * CELL_M;
        assert!(
            disc_m < v.hull.reach_diameter_m(),
            "{}: now covered, drop it from the gap",
            v.id
        );
    }
}

/// Whether the hull boxes of two units overlap, and by how deep: the least overlap over the four axes
/// (separating axis test), in metres; zero or negative = apart.
fn depth(a: &(Hull, Vec2, Vec2), b: &(Hull, Vec2, Vec2)) -> f32 {
    // A box: centre (metres), forward and right unit vectors, half extents.
    fn frame(u: &(Hull, Vec2, Vec2)) -> ([f32; 2], [f32; 2], [f32; 2], [f32; 2]) {
        let h = &u.0;
        let f = [u.2.x.raw() as f32 / 65536.0, u.2.y.raw() as f32 / 65536.0];
        let r = [-f[1], f[0]];
        let (cx, cz) = ((h.min[0] + h.max[0]) / 2.0, (h.min[1] + h.max[1]) / 2.0);
        let px = u.1.x.raw() as f32 / 65536.0 * CELL_M;
        let py = u.1.y.raw() as f32 / 65536.0 * CELL_M;
        let centre = [px + f[0] * cx + r[0] * cz, py + f[1] * cx + r[1] * cz];
        (centre, f, r, [h.length() / 2.0, h.width() / 2.0])
    }
    let (ca, fa, ra, ea) = frame(a);
    let (cb, fb, rb, eb) = frame(b);
    let mut least = f32::MAX;
    for axis in [fa, ra, fb, rb] {
        let dot = |v: [f32; 2]| v[0] * axis[0] + v[1] * axis[1];
        let radius =
            |f: [f32; 2], r: [f32; 2], e: [f32; 2]| dot(f).abs() * e[0] + dot(r).abs() * e[1];
        let dist = dot([cb[0] - ca[0], cb[1] - ca[1]]).abs();
        least = least.min(radius(fa, ra, ea) + radius(fb, rb, eb) - dist);
    }
    least
}

/// One crowd of twelve of `v`: six from the west and six from the north sent to one point; the deepest
/// hull-on-hull overlap in metres once all have stopped.
fn settle_depth(v: &Vehicle, defs: &UnitDefs) -> (f32, u64) {
    let config = WorldConfig::new(7).with_map_size(64, 64);
    let world = World::new(config).expect("a plain world");
    let world = world
        .with_units(sf_bridge::unit_table(defs).expect("the unit table"))
        .expect("units before the start");
    let mut world = sf_game::playfield::with_movement(world, defs);
    let owner = PlayerId(0);
    let at = |x: i32, y: i32| Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
    let mut spots = Vec::new();
    for i in 0..6 {
        spots.push(at(10 + (i % 2) * 3, 28 + (i / 2) * 3));
        spots.push(at(28 + (i / 2) * 3, 10 + (i % 2) * 3));
    }
    for p in spots {
        world
            .schedule(
                world.tick(),
                owner,
                Command::SpawnUnit {
                    kind: Kind(v.kind),
                    pos: p,
                    owner,
                },
            )
            .expect("schedule a spawn");
    }
    world.step();
    let ids: Vec<EntityId> = world.snapshot().iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 12, "{}: twelve spawned", v.id);
    let command = sf_game::commands::move_command(&ids, at(32, 32), false).expect("an order");
    world
        .schedule(world.tick(), owner, command)
        .expect("schedule the order");
    let mut quiet = 0;
    let mut ticks = 0;
    while ticks < MAX_TICKS && quiet < 120 {
        world.step();
        ticks += 1;
        let moving = ids.iter().any(|&id| {
            world
                .get(id)
                .is_some_and(|e| e.pos != e.prev_pos || e.facing != e.prev_facing)
                || matches!(world.order_of(id), Some(Order::Move(_)))
        });
        quiet = if moving { 0 } else { quiet + 1 };
    }
    let boxes: Vec<(Hull, Vec2, Vec2)> = world
        .snapshot()
        .iter()
        .map(|e| (v.hull, e.pos, e.facing.to_vec2()))
        .collect();
    let mut worst = f32::MIN;
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            worst = worst.max(depth(&boxes[i], &boxes[j]));
        }
    }
    (worst, ticks)
}

#[test]
fn a_settled_crowd_has_no_overlapping_hulls() {
    let defs = defs();
    let mut bad = Vec::new();
    for v in vehicles(&defs).iter().filter(|v| !v.vessel) {
        let (worst, ticks) = settle_depth(v, &defs);
        if std::env::var_os("HULL_PROBE").is_some() {
            eprintln!(
                "{:22} deepest hull overlap {worst:.2} m after {ticks} ticks",
                v.id
            );
        }
        if worst > SLACK_M {
            bad.push(format!("{}: {worst:.2} m", v.id));
        }
    }
    assert!(
        bad.is_empty(),
        "hulls overlap by more than {SLACK_M} m in a settled crowd: {bad:?}"
    );
}

/// The wreck a vehicle leaves follows its `size` (`wrecks.ron`, by tenths of a cell), not its collision body:
/// every vehicle keeps the class it had before WP11.12p (0 light, 1 medium, 2 heavy).
#[test]
fn every_vehicle_leaves_the_wreck_of_its_class() {
    let defs = defs();
    let looks = sf_game::wreck_looks::WreckLooks::shipped();
    let expect = [
        ("light_tank", 0),
        ("light_transport", 0),
        ("repair_truck", 1),
        ("supply_truck", 1),
        ("transport_truck", 1),
        ("siege_artillery", 2),
        ("heavy_tank", 2),
        ("amphibious_transport", 2),
        ("harvester", 2),
    ];
    for (id, class) in expect {
        let tenths = defs.unit(id).unwrap().size.milli() / 100;
        assert_eq!(looks.vehicle_class(tenths), class, "{id}");
    }
}

/// How near a demolition team gets to the middle of a `target` standing still (player 0), sent at it by
/// player 1 with `order` (`None`: a move onto the target's middle, in a world without weapons), and the tick the
/// target was first hurt, if it was within 600 ticks.
fn satchel_run(defs: &UnitDefs, target: &str, attack: bool) -> (Fx, Option<u32>) {
    let kind = |id: &str| Kind(defs.unit(id).unwrap().kind);
    let config = WorldConfig::new(5).with_map_size(48, 48);
    let world = World::new(config)
        .expect("a plain world")
        .with_units(sf_bridge::unit_table(defs).expect("the unit table"))
        .expect("units before the start");
    let world = sf_game::playfield::with_movement(world, defs);
    let mut world = if attack {
        sf_game::playfield::with_combat(world, defs)
    } else {
        world
    };
    let at = |x: i32, y: i32| Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
    for (kind, pos, owner) in [
        (kind(target), at(20, 20), PlayerId(0)),
        (kind("demolition_team"), at(26, 20), PlayerId(1)),
    ] {
        world
            .schedule(world.tick(), owner, Command::SpawnUnit { kind, pos, owner })
            .expect("schedule a spawn");
    }
    world.step();
    let ids: Vec<EntityId> = world.snapshot().iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 2, "{target}");
    let (victim, team) = (ids[0], ids[1]);
    let full = world.get(victim).unwrap().hp;
    let order = if attack {
        Order::Attack(victim)
    } else {
        Order::Move(at(20, 20))
    };
    world
        .schedule(
            world.tick(),
            PlayerId(1),
            Command::Order {
                ids: vec![team],
                order,
                queued: false,
            },
        )
        .expect("schedule the order");
    let mut nearest = Fx::from_int(100);
    for t in 0..600 {
        world.step();
        let (Some(v), Some(m)) = (world.get(victim), world.get(team)) else {
            return (nearest, Some(t));
        };
        if v.hp < full {
            return (nearest, Some(t));
        }
        nearest = nearest.min((v.pos - m.pos).length());
    }
    (nearest, None)
}

/// WP11.12p round 3: the satchel charge of the demolition team against the widest bodies, which the crowd pass
/// holds at the sum of the two bodies' radii. Measured: the team gets to 1.22 cells of a heavy tank and to 1.32
/// of a harvester. Since WP4.5-fix (range 1.5 to the edge of the `size`, reach 2.25 against both) the range alone
/// covers both, and the contact rule (`sf_sim::weapons::reach_to`) changes no shipped pair (the test below drives
/// it with a short satchel).
/// The heavy tank is measured with a move, as it kills the team before it gets there.
/// Since WP4.5-consume the shipped team fires at structures only, so the hit is driven with a team that is not
/// used up.
#[test]
fn a_satchel_charge_reaches_a_heavy_tank_and_a_harvester() {
    let defs = defs();
    let reach = Fx::from_ratio(15, 10) + Fx::from_ratio(75, 100);
    assert_eq!(defs.weapon("satchel_charge").unwrap().range.milli(), 1500);
    let (near_tank, _) = satchel_run(&defs, "heavy_tank", false);
    assert!(near_tank <= reach, "heavy tank: {near_tank:?}");
    let (rest, _) = satchel_run(&defs, "harvester", false);
    assert!(rest <= reach, "harvester: {rest:?}");
    let (_, shipped) = satchel_run(&defs, "harvester", true);
    assert!(shipped.is_none(), "the shipped team fires at no vehicle");
    let (_, hit) = satchel_run(&defs_with_a_satchel_for_vehicles(false), "harvester", true);
    assert!(hit.is_some(), "the satchel reaches the harvester");
}

/// The contact rule in play: with the satchel's range at 0.5 (in this test's table only) the team rests against a
/// harvester beyond that range, and still hits it because the two bodies touch.
#[test]
fn a_short_satchel_reaches_the_harvester_it_touches() {
    let defs = defs_with_a_satchel_for_vehicles(true);
    let reach = Fx::from_ratio(5, 10) + Fx::from_ratio(75, 100);
    let contact = Fx::from_ratio(25, 100) + Fx::from_ratio(110, 100);
    let (rest, _) = satchel_run(&defs, "harvester", false);
    assert!(rest > reach && rest <= contact, "harvester: {rest:?}");
    let (_, hit) = satchel_run(&defs, "harvester", true);
    assert!(
        hit.is_some(),
        "the satchel reaches the harvester it touches"
    );
}

/// WP0.109 (final review B2): a unit scans for a target of its own within its farthest range plus the widest
/// radius of any kind (`sf_sim` `Arsenal::scan_reach`); the contact distance of the contact rule is not in it
/// (`docs/rules/weapons.md`). Over every shipped shooter and target kind (where a weapon hurts it), the scan
/// covers the contact distance, so no unit can stand touching a target it would hit and never pick it.
#[test]
fn the_target_scan_covers_the_contact_distance_for_every_shipped_pair() {
    let defs = defs();
    let units = sf_bridge::unit_table(&defs).expect("the unit table");
    let weapons = sf_bridge::weapon_table(&defs).expect("the weapon table");
    let short = sf_sim::scan_shortfalls(weapons, &units).expect("the shipped arsenal");
    assert!(short.is_empty(), "scan shorter than contact: {short:?}");
}
