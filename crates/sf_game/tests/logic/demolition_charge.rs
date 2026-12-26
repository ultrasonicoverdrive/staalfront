//! WP12.9-1: the demolition charge of F1-M02 and the enemy-owned transmitter, in a small flat world built from the
//! shipped definitions with the rules of a real match (`matchplay::configure` and `matchplay::schedule`).

use sf_data::mission::MissionDef;
use sf_data::sidebar_look::SidebarLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::matchplay;
use sf_game::sidebar::Catalog;
use sf_sim::{BuildSpeed, Command, EntityId, Kind, Order, PlayerId, World, WorldConfig};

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
    let flat = World::new(WorldConfig::new(def.seed).with_map_size(64, 64)).unwrap();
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
