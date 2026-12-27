//! WP12.9-1: the demolition charge of F1-M02 and the enemy-owned transmitter, in a small flat world built from the
//! shipped definitions with the rules of a real match (`matchplay::configure` and `matchplay::schedule`).

use sf_bridge::terrain_defs;
use sf_data::mission::MissionDef;
use sf_data::movement::MovementCosts;
use sf_data::sidebar_look::SidebarLook;
use sf_data::terrain::TerrainTypes;
use sf_data::units::{Faction, UnitDefs};
use sf_game::fx_events::{self, FxKind};
use sf_game::matchplay;
use sf_game::sidebar::Catalog;
use sf_math::{Fx, Vec2};
use sf_sim::{BuildSpeed, Command, EntityId, Kind, Order, PlayerId, Terrain, World, WorldConfig};

const ME: PlayerId = PlayerId(0);

/// Player 0 (Meridian) with `mine`, player 1 (Veyran) with `theirs`, each with a construction centre far off.
fn world(mine: &[(&str, u32, u32)], theirs: &[(&str, u32, u32)]) -> (World, UnitDefs) {
    let objects = |list: &[(&str, u32, u32)]| {
        list.iter()
            .map(|(role, x, y)| format!("(role: \"{role}\", cell: ({x}, {y})),"))
            .collect::<String>()
    };
    let def = MissionDef::from_ron(&format!(
        "(name: \"t\", map: \"m1\", seed: 1, players: [\
         (id: 0, faction: Meridian, credits: 0, objects: [(role: \"construction_center\", cell: (2, 2)), {}]),\
         (id: 1, faction: Veyran, credits: 0, objects: [(role: \"construction_center\", cell: (56, 56)), {}])])",
        objects(mine),
        objects(theirs)
    ))
    .unwrap();
    let defs = UnitDefs::embedded();
    def.check(&defs, (64, 64)).unwrap();
    // Grass everywhere: a world with terrain finds paths, as in a match (without it a unit walks straight at
    // its target and every reach looks good enough).
    let types = TerrainTypes::embedded();
    let grass = vec![types.id_of("grass").unwrap(); 64 * 64];
    let costs = terrain_defs(&types, &MovementCosts::embedded());
    let terrain = Terrain::from_layer(64, 64, &grass, &costs).unwrap();
    let flat =
        World::with_terrain(WorldConfig::new(def.seed).with_map_size(64, 64), terrain).unwrap();
    let mut world = matchplay::configure(flat, &def, &defs).unwrap();
    let start = matchplay::schedule(&mut world, &def, &defs).unwrap();
    let report = world.step();
    // Every starting object, the transmitter of a player too, is accepted on the first tick.
    assert_eq!(report.commands_executed, start.objects);
    assert_eq!(report.commands_ignored, 0);
    (world, defs)
}

/// The living entities of the role, in the order they were made.
fn all(world: &World, defs: &UnitDefs, role: &str) -> Vec<EntityId> {
    let kind = Kind(defs.kind_of(role).unwrap());
    world
        .snapshot()
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| e.id)
        .collect()
}

fn attack(world: &mut World, ids: Vec<EntityId>, target: EntityId) {
    let order = Command::Order {
        ids,
        order: Order::Attack(target),
        queued: false,
    };
    world.schedule(world.tick(), ME, order).unwrap();
}

/// Steps and says how many shots were fired.
fn run(world: &mut World, ticks: u32) -> u32 {
    (0..ticks).map(|_| world.step().shots).sum()
}

#[test]
fn the_demolition_engineer_walks_to_a_transmitter_and_destroys_it_from_every_side() {
    // The transmitter fills the cells (30, 30) to (31, 31); the engineer starts west, east, north, south and on
    // the diagonal.
    for (x, y) in [(26, 30), (35, 31), (30, 26), (31, 35), (27, 27)] {
        let (mut w, defs) = world(
            &[("demolition_engineer", x, y)],
            &[("guarded_transmitter", 30, 30)],
        );
        let man = all(&w, &defs, "demolition_engineer")[0];
        let mast = all(&w, &defs, "guarded_transmitter")[0];
        let from = w.get(man).unwrap().pos;
        attack(&mut w, vec![man], mast);
        let shots = run(&mut w, 300);
        assert!(w.get(mast).is_none(), "from ({x}, {y})");
        assert_eq!(shots, 1, "one charge is enough, from ({x}, {y})");
        assert_ne!(w.get(man).unwrap().pos, from, "it had to walk");
    }
}

#[test]
fn the_charge_is_used_again_on_a_second_transmitter() {
    let (mut w, defs) = world(
        &[("demolition_engineer", 27, 30)],
        &[
            ("guarded_transmitter", 30, 30),
            ("guarded_transmitter", 30, 34),
        ],
    );
    let man = all(&w, &defs, "demolition_engineer")[0];
    for mast in all(&w, &defs, "guarded_transmitter") {
        attack(&mut w, vec![man], mast);
        run(&mut w, 300);
        assert!(w.get(mast).is_none());
    }
    assert!(w.get(man).is_some());
}

#[test]
fn rifles_and_a_tank_cannot_hurt_a_transmitter_and_do_not_pick_it() {
    let (mut w, defs) = world(
        &[
            ("rifleman", 27, 29),
            ("rifleman", 27, 30),
            ("rifleman", 27, 31),
            ("rifleman", 27, 32),
            ("light_tank", 26, 30),
        ],
        &[("guarded_transmitter", 30, 30)],
    );
    let mast = all(&w, &defs, "guarded_transmitter")[0];
    let mut guns = all(&w, &defs, "rifleman");
    guns.extend(all(&w, &defs, "light_tank"));
    assert_eq!(guns.len(), 5);
    let before: Vec<_> = guns.iter().map(|&g| w.order_of(g)).collect();
    // Left alone, in range: nobody shoots and nobody takes a target.
    assert_eq!(run(&mut w, 200), 0);
    let after: Vec<_> = guns.iter().map(|&g| w.order_of(g)).collect();
    assert_eq!(before, after);
    // Ordered to: still nothing comes off.
    attack(&mut w, guns, mast);
    run(&mut w, 400);
    assert_eq!(w.get(mast).unwrap().hp, 400);
}

#[test]
fn the_charge_does_nothing_to_a_man_a_tank_or_a_power_plant() {
    for (role, x, y) in [
        ("rifleman", 31, 30),
        ("light_tank", 31, 30),
        ("power_plant", 31, 30),
    ] {
        let (mut w, defs) = world(&[("demolition_engineer", 30, 30)], &[(role, x, y)]);
        let man = all(&w, &defs, "demolition_engineer")[0];
        let target = all(&w, &defs, role)[0];
        let hp = w.get(target).unwrap().hp;
        // Alone with the enemy: it takes no target by itself.
        let idle = w.order_of(man);
        w.step();
        assert_eq!(w.order_of(man), idle, "{role}");
        attack(&mut w, vec![man], target);
        // While the engineer lives (the armed ones shoot back), the target keeps every hit point.
        for _ in 0..200 {
            w.step();
            assert_eq!(w.get(target).map(|t| t.hp), Some(hp), "{role}");
        }
    }
}

#[test]
fn the_sidebar_lacks_the_demolition_engineer_and_only_the_armed_engineer_counts_as_something_left()
{
    let defs = UnitDefs::embedded();
    // The sidebar of either side has the engineer and not the new role.
    let look = SidebarLook::embedded();
    let kind = |role: &str| Kind(defs.kind_of(role).unwrap());
    for faction in [Faction::Meridian, Faction::Veyran] {
        let catalog = Catalog::build(&defs, faction, &look, BuildSpeed::FULL);
        assert!(catalog.offers(kind("engineer")));
        assert!(!catalog.offers(kind("demolition_engineer")));
    }
    // Neither engineer has a weapon; a player with only an engineer has nothing left. The demolition_engineer is
    // armed and keeps its player in the match.
    let weapons = sf_bridge::weapon_table(&defs).unwrap();
    assert!(weapons.loadout(kind("engineer")).is_empty());
    for (role, over) in [("engineer", true), ("demolition_engineer", false)] {
        let def = MissionDef::from_ron(
            r#"(name: "t", map: "m1", seed: 1, players: [
                (id: 0, faction: Meridian, credits: 0, goals: (defeat: [NothingLeft], victory: [LastInMatch]),
                 objects: [(role: "construction_center", cell: (2, 2))]),
                (id: 1, faction: Veyran, credits: 0, goals: (defeat: [NothingLeft]),
                 objects: [(role: "barracks", cell: (50, 50)), (role: "engineer", cell: (40, 40))])])"#,
        )
        .unwrap();
        // The role to try stands where the engineer stands; the new role is Meridian's only.
        let mut def = def;
        def.players[1].objects[1].role = role.to_string();
        if role == "demolition_engineer" {
            def.players[1].faction = Faction::Meridian;
        }
        let flat = World::new(WorldConfig::new(1).with_map_size(64, 64)).unwrap();
        let mut w = matchplay::configure(flat, &def, &defs).unwrap();
        matchplay::schedule(&mut w, &def, &defs).unwrap();
        run(&mut w, 5);
        assert_eq!(w.match_result(), None, "{role}");
        // The barracks goes: only the one man is left.
        let barracks = all(&w, &defs, "barracks")[0];
        w.schedule(w.tick(), PlayerId(1), Command::Despawn { id: barracks })
            .unwrap();
        run(&mut w, 5);
        assert_eq!(w.match_result().is_some(), over, "{role}");
    }
}

/// WP4.5-fix: a demolition team ordered onto a structure blows it up from anywhere around it: 1 by 1, 2 by 2,
/// 3 by 4, 4 by 4 and
/// 4 by 5 (the footprint's top left cell is (30, 30)), from every cell of two rings around the footprint.
#[test]
fn the_demolition_team_destroys_a_structure_of_any_size_from_every_side() {
    let mut failed = Vec::new();
    let mut tried = 0;
    for (target, width, height) in [
        ("decoy_emplacement", 1, 1),
        ("radar", 2, 2),
        ("refinery", 3, 4),
        ("construction_center", 4, 4),
        ("shipyard", 4, 5),
    ] {
        for off in [2, 9] {
            let (left, right) = (30 - off, 29 + width + off);
            let (top, bottom) = (30 - off, 29 + height + off);
            let ring = (left..=right)
                .flat_map(|x| [(x, top), (x, bottom)])
                .chain((top + 1..bottom).flat_map(|y| [(left, y), (right, y)]));
            for (x, y) in ring {
                let (mut w, defs) = world(&[(target, 30, 30)], &[("demolition_team", x, y)]);
                let team = all(&w, &defs, "demolition_team")[0];
                // The one on the footprint: player 0's base has a construction centre of its own.
                let kind = Kind(defs.kind_of(target).unwrap());
                let middle =
                    |v: Fx, size: u32| v == Fx::from_int(30) + Fx::from_ratio(size.into(), 2);
                let building = w
                    .snapshot()
                    .iter()
                    .find(|e| e.kind == kind && middle(e.pos.x, width) && middle(e.pos.y, height))
                    .map(|e| e.id)
                    .expect("the target stands on its footprint");
                let order = Command::Order {
                    ids: vec![team],
                    order: Order::Attack(building),
                    queued: false,
                };
                w.schedule(w.tick(), PlayerId(1), order).unwrap();
                run(&mut w, 400);
                tried += 1;
                if w.get(building).is_some() {
                    let c = w.get(team).unwrap().pos;
                    failed.push(format!(
                        "{target} from ({x}, {y}), team stands at ({}, {}) thousandths",
                        (c.x.raw() * 1000) >> 16,
                        (c.y.raw() * 1000) >> 16
                    ));
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {tried}: {failed:#?}",
        failed.len()
    );
}

/// WP4.5-fix: the satchel's range covers the middle of every cell that shares a side with any shipped structure
/// (where a route to it can end), measured as the sim does: from the footprint's middle, less half its shorter side.
#[test]
fn the_satchel_reaches_every_cell_beside_every_shipped_structure() {
    let defs = UnitDefs::embedded();
    let range = defs.weapon("satchel_charge").unwrap().range.milli();
    let mut checked = 0;
    for d in defs.units() {
        let Some(f) = &d.footprint else { continue };
        let (w, h) = (i64::from(f.width), i64::from(f.height));
        // In half cells, from the top left corner: the middle is (w, h), a cell (x, y) is (2x + 1, 2y + 1).
        let cells = (0..w)
            .flat_map(|x| [(x, -1), (x, h)])
            .chain((0..h).flat_map(|y| [(-1, y), (w, y)]));
        for (x, y) in cells {
            let (dx, dy) = (2 * x + 1 - w, 2 * y + 1 - h);
            let reach = range + w.min(h) * 500;
            assert!(
                (dx * dx + dy * dy) * 500 * 500 <= reach * reach,
                "{}: cell ({x}, {y})",
                d.id
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

/// WP4.5-consume: the team (`consumed_on_use`) is gone in the tick its charge goes off. It is no death: nobody is
/// credited with a kill and its owner counts no loss. The shot and the hit are still shown.
#[test]
fn the_demolition_team_is_used_up_in_the_tick_its_charge_goes_off() {
    let (mut w, defs) = world(&[("radar", 30, 30)], &[("demolition_team", 26, 30)]);
    let team = all(&w, &defs, "demolition_team")[0];
    let radar = all(&w, &defs, "radar")[0];
    let order = Command::Order {
        ids: vec![team],
        order: Order::Attack(radar),
        queued: false,
    };
    w.schedule(w.tick(), PlayerId(1), order).unwrap();
    let mut ticks = 0;
    while w.get(radar).is_some() {
        assert!(w.get(team).is_some(), "gone before its charge");
        assert!(w.spent().is_empty());
        w.step();
        ticks += 1;
        assert!(ticks < 300, "the radar still stands");
    }
    assert!(w.get(team).is_none());
    assert_eq!(w.spent().iter().map(|s| s.id).collect::<Vec<_>>(), [team]);
    assert!(w.deaths().iter().all(|d| d.victim != team));
    assert_eq!(w.tally_of(ME).kills, 0);
    assert_eq!(w.tally_of(PlayerId(1)).kills, 1);
    assert_eq!(w.tally_of(PlayerId(1)).losses, 0);
    let mut events = Vec::new();
    assert_eq!(fx_events::record(&w, &mut events), 0);
    assert!(events.iter().any(|e| matches!(e.kind, FxKind::Fire { .. })));
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, FxKind::Impact { .. }))
    );
    w.step();
    assert!(w.spent().is_empty());
}

#[test]
fn a_demolition_team_whose_order_is_cancelled_stays() {
    let (mut w, defs) = world(&[("radar", 30, 30)], &[("demolition_team", 18, 30)]);
    let team = all(&w, &defs, "demolition_team")[0];
    let radar = all(&w, &defs, "radar")[0];
    let attack = Command::Order {
        ids: vec![team],
        order: Order::Attack(radar),
        queued: false,
    };
    for order in [attack, Command::Stop { ids: vec![team] }] {
        w.schedule(w.tick(), PlayerId(1), order).unwrap();
        run(&mut w, 5);
    }
    assert_eq!(run(&mut w, 400), 0);
    assert!(w.get(team).is_some());
    assert!(w.get(radar).is_some());
}

/// An order onto a unit does not reach a demolition team: it keeps what it was doing. The others in the same
/// selection take it.
#[test]
fn an_attack_order_on_a_unit_is_dropped_by_the_demolition_team_only() {
    let (mut w, defs) = world(
        &[("rifleman", 40, 30)],
        &[("demolition_team", 20, 30), ("rifleman", 20, 32)],
    );
    let team = all(&w, &defs, "demolition_team")[0];
    let men = all(&w, &defs, "rifleman");
    let (mine, theirs): (Vec<_>, Vec<_>) = men
        .into_iter()
        .partition(|&id| w.get(id).unwrap().owner == ME);
    let order = Command::Order {
        ids: vec![team, theirs[0]],
        order: Order::Attack(mine[0]),
        queued: false,
    };
    w.schedule(w.tick(), PlayerId(1), order).unwrap();
    w.step();
    assert_eq!(w.order_of(team), Some(Order::Idle));
    assert_eq!(w.order_of(theirs[0]), Some(Order::Attack(mine[0])));
}

/// Only a kind used up by its charge drops the order: a sniper takes one onto a tank it cannot hurt.
#[test]
fn a_sniper_still_takes_an_attack_order_on_a_tank() {
    let (mut w, defs) = world(&[("light_tank", 50, 30)], &[("sniper", 10, 30)]);
    let sniper = all(&w, &defs, "sniper")[0];
    let tank = all(&w, &defs, "light_tank")[0];
    let order = Command::Order {
        ids: vec![sniper],
        order: Order::Attack(tank),
        queued: false,
    };
    w.schedule(w.tick(), PlayerId(1), order).unwrap();
    w.step();
    assert_eq!(w.order_of(sniper), Some(Order::Attack(tank)));
}

/// The charge is for structures: a man or a tank beside the team is not hurt, by itself or by order.
#[test]
fn a_demolition_team_does_not_use_its_charge_on_a_unit() {
    for role in ["rifleman", "heavy_tank"] {
        let (mut w, defs) = world(&[(role, 31, 30)], &[("demolition_team", 30, 30)]);
        let team = all(&w, &defs, "demolition_team")[0];
        let target = all(&w, &defs, role)[0];
        let order = Command::Order {
            ids: vec![team],
            order: Order::Attack(target),
            queued: false,
        };
        w.schedule(w.tick(), PlayerId(1), order).unwrap();
        for _ in 0..200 {
            w.step();
            assert!(w.shots().iter().all(|s| s.attacker != team), "{role}");
        }
        assert!(w.get(target).is_some(), "{role}");
    }
}

/// Force fire on the ground does not set the charge off.
#[test]
fn a_demolition_team_does_not_use_its_charge_on_the_ground() {
    let (mut w, defs) = world(&[], &[("demolition_team", 30, 30)]);
    let team = all(&w, &defs, "demolition_team")[0];
    let order = Command::Order {
        ids: vec![team],
        order: Order::AttackGround(Vec2::new(Fx::from_int(31), Fx::from_int(30))),
        queued: false,
    };
    w.schedule(w.tick(), PlayerId(1), order).unwrap();
    assert_eq!(w.step().commands_ignored, 1);
    assert_eq!(w.order_of(team), Some(Order::Idle));
    assert_eq!(run(&mut w, 200), 0);
    assert!(w.get(team).is_some());
}

/// Which shipped kinds are used up by their charge: the demolition_team (18) and no other.
#[test]
fn only_the_demolition_team_is_used_up() {
    let table = sf_bridge::unit_table(&UnitDefs::embedded()).unwrap();
    assert_eq!(table.consumed(), [Kind(18)]);
}
