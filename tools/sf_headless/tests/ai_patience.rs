//! WP9.7a, the attack's patience grows with the march (`docs/rules/ai.md`, "Attack patience by distance"): on the
//! large maps `m6` and `m7` a group of riflemen launched from its gather cell reaches the enemy construction centre
//! and damages it, from both start sites; with `patience_per_cell` 0 the same group on `m6` turns back on the way.
//!
//! The situation is built, not played: the players of the duel match file have their construction centre, the marching
//! side (the player on the site asked for) also the riflemen, the other never thinks. The marching side runs the army turn of the AI
//! (`army::turn`, the launch, the staging, the patience and the orders as in a game) with only the launch trigger
//! set to "now".

use std::collections::BTreeMap;
use std::path::Path;

use sf_ai::{AiState, Lens, Observation, army};
use sf_data::ai_profile::AiProfile;
use sf_headless::tournament::{load_setup, prepare_sited};
use sf_sim::{EntityId, PlayerId, World};

/// The riflemen of the group.
const RIFLEMEN: usize = 8;
/// An army turn every this many ticks (one think in four of the shipped `think_interval` 10).
const TURN: u64 = 40;
/// The launch is not before this tick: the riflemen have walked to the gather cell by then.
const MUSTER: u32 = 800;
/// The run is over after this many ticks.
const CAP: u64 = 14_000;

/// What a march ended in.
#[derive(Debug)]
struct March {
    /// The tick the enemy construction centre first lost hit points.
    hit: Option<u64>,
    /// The tick the strike was given up.
    gave_up: Option<u64>,
    /// Cells (Chebyshev) from the gather cell to the target.
    cells: u32,
}

/// The duel of `map` with `RIFLEMEN` riflemen of the player on start site `site` (0 or 1, the order of the file)
/// beside its construction centre; that player marches on the other's.
fn march(map: &str, site: u8, per_cell: u32) -> March {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let text = std::fs::read_to_string(assets.join(format!("matches/{map}_duel.ron"))).unwrap();
    let centres: Vec<(u32, u32)> = text
        .split("(role: \"construction_center\", cell: (")
        .skip(1)
        .map(|rest| {
            let mut xy = rest
                .split(')')
                .next()
                .unwrap()
                .split(", ")
                .map(|n| n.parse::<u32>().unwrap());
            (xy.next().unwrap(), xy.next().unwrap())
        })
        .collect();
    assert_eq!(centres.len(), 2);
    let (x, y) = centres[usize::from(site)];
    // The riflemen stand a few cells from the centre towards the middle of the map (the first site is in the
    // south-west, the second is its half turn), so they are gathered from there.
    let riflemen: String = (0..RIFLEMEN as u32)
        .map(|i| {
            let (dx, dy) = (9 + i % 4, 6 - i / 4);
            let (cx, cy) = if site == 0 {
                (x + dx, y - dy)
            } else {
                (x + 3 - dx, y + 3 + dy)
            };
            format!("(role: \"rifleman\", cell: ({cx}, {cy})),")
        })
        .collect();
    let mine = format!("(role: \"construction_center\", cell: ({x}, {y})),");
    let text = text.replacen(&mine, &format!("{mine}{riflemen}"), 1);
    let file = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("patience_{map}_{site}_{per_cell}.ron"));
    std::fs::write(&file, text).unwrap();
    let setup = load_setup(&assets, &file).unwrap();
    let prepared = prepare_sited(&setup, setup.file_factions(), false, 1, 1).unwrap();
    let mut world = prepared.world;
    let me = PlayerId(site);
    let old = prepared.ais[usize::from(site)].state().clone();
    assert_eq!(old.player, me);
    let mut profile = old.profile.clone();
    assert_eq!(
        profile.army.patience_per_cell,
        AiProfile::embedded().army.patience_per_cell
    );
    profile.army.patience_per_cell = per_cell;
    profile.army.first_attack_tick = MUSTER;
    profile.army.attack_value = 1;
    profile.army.scouts_max = 0;
    let mut state = AiState::new(me, profile, 1, old.start_sites);
    let enemy_centre = centre(&world, me);
    let full = world.get(enemy_centre).unwrap().hp;
    let mut result = March {
        hit: None,
        gave_up: None,
        cells: 0,
    };
    let mut launched = false;
    let mut wanted = Vec::new();
    while world.tick().0 < CAP && result.hit.is_none() && result.gave_up.is_none() {
        let tick = world.tick().0;
        if tick.is_multiple_of(TURN) {
            wanted.clear();
            let obs = Observation::build(&world, me, &BTreeMap::new());
            let mut lens = Lens::new(&world, me);
            army::turn(&mut state, &obs, &mut lens, &mut wanted);
            match state.strike() {
                Some(strike) => {
                    if !launched {
                        assert_eq!(strike.members.len(), RIFLEMEN);
                        let gather = state.gather.unwrap();
                        let goal = strike.goal;
                        result.cells = gather.x.abs_diff(goal.x).max(gather.y.abs_diff(goal.y));
                    }
                    launched = true;
                }
                None if launched => result.gave_up = Some(tick),
                None => {}
            }
            for command in wanted.drain(..) {
                world.schedule(world.tick(), me, command).unwrap();
            }
        }
        world.step();
        if world.get(enemy_centre).is_none_or(|e| e.hp < full) {
            result.hit = Some(world.tick().0);
        }
    }
    assert!(launched, "{map} site {site}: never launched");
    println!("{map} site {site} patience_per_cell {per_cell}: {result:?}");
    result
}

/// The construction centre of the player that is not `me`.
fn centre(world: &World, me: PlayerId) -> EntityId {
    let other = PlayerId(1 - me.0);
    let obs = Observation::build(world, other, &BTreeMap::new());
    let lens = Lens::new(world, other);
    obs.own
        .iter()
        .find(|o| {
            lens.building(o.kind)
                .is_some_and(|b| b.function == sf_sim::BuildingFunction::Anchor)
        })
        .unwrap()
        .id
}

fn arrives(map: &str, site: u8) {
    let per_cell = AiProfile::embedded().army.patience_per_cell;
    let m = march(map, site, per_cell);
    assert!(
        m.hit.is_some() && m.gave_up.is_none(),
        "{map} site {site}: {m:?}"
    );
}

#[test]
fn riflemen_reach_the_enemy_centre_on_m6_from_both_sites() {
    arrives("m6", 0);
    arrives("m6", 1);
}

#[test]
fn riflemen_reach_the_enemy_centre_on_m7_from_both_sites() {
    arrives("m7", 0);
    arrives("m7", 1);
}

#[test]
fn with_the_fixed_patience_the_riflemen_of_m6_turn_back_before_they_arrive() {
    for site in [0, 1] {
        let m = march("m6", site, 0);
        assert!(m.gave_up.is_some() && m.hit.is_none(), "site {site}: {m:?}");
    }
}
