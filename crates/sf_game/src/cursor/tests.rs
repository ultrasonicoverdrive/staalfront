//! The cursor context without a window (WP3.5): every row of the decision
//! table in `docs/rules/cursor.md`, the modifiers, the terrain, the screen
//! edges, and that a right-click gives exactly the order the cursor shows.
//! Which entity is under the mouse on the screen is `sf_render`'s (tested
//! there for models and icons); here that answer is handed in as a [`Hover`].

use super::*;
use crate::commands::{self, LOCAL_PLAYER};
use crate::playfield;
use crate::sandbox::{MERIDIAN, NEUTRAL, VEYRAN};
use crate::sim_snapshot::SimSnapshot;
use sf_data::movement::MovementCosts;
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_sim::{Command, Kind, PlayerId, Terrain, World, WorldConfig};

const W: u32 = 64;
const SIZE: u32 = 64;

/// Terrain type ids of `assets/config/terrain_types.ron`.
const GRASS: u8 = 0;
const WATER: u8 = 2;
const ROCK: u8 = 3;

/// A cell that is grass, one in the river (columns 20 to 29) and one in the
/// rock (columns 40 to 44).
const LAND: Cell = Cell::new(10, 10);
const RIVER: Cell = Cell::new(25, 10);
const CLIFF: Cell = Cell::new(42, 10);

pub(crate) struct Scene {
    pub(crate) world: World,
    pub(crate) defs: UnitDefs,
}

impl Scene {
    /// The world as the presentation reads it.
    pub(crate) fn snap(&self) -> SimSnapshot {
        SimSnapshot::capture(&self.world)
    }

    pub(crate) fn new() -> Self {
        let defs = UnitDefs::embedded();
        let types = TerrainTypes::embedded();
        let costs = MovementCosts::embedded();
        let mut ids = vec![GRASS; (W * SIZE) as usize];
        for y in 0..SIZE {
            for x in 0..W {
                let id = match x {
                    20..=29 => WATER,
                    40..=44 => ROCK,
                    _ => GRASS,
                };
                ids[(y * W + x) as usize] = id;
            }
        }
        let terrain = Terrain::from_layer(W, SIZE, &ids, &sf_bridge::terrain_defs(&types, &costs))
            .expect("the layer is valid");
        let world = World::with_terrain(WorldConfig::new(7).with_map_size(W, SIZE), terrain)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        let world = playfield::with_movement(world, &defs);
        Scene { world, defs }
    }

    fn made(&mut self, command: Command, owner: u8) -> EntityId {
        let before: Vec<EntityId> = self.world.snapshot().iter().map(|v| v.id).collect();
        self.world
            .schedule(self.world.tick(), PlayerId(owner), command)
            .unwrap();
        self.world.step();
        self.world
            .snapshot()
            .iter()
            .map(|v| v.id)
            .find(|id| !before.contains(id))
            .expect("the command made an entity")
    }

    pub(crate) fn unit(&mut self, role: &str, owner: u8, x: i32, y: i32) -> EntityId {
        let kind = Kind(self.defs.kind_of(role).unwrap());
        let pos = sf_math::Vec2::from_ints(x, y);
        let command = Command::SpawnUnit {
            kind,
            pos,
            owner: PlayerId(owner),
        };
        self.made(command, owner)
    }

    pub(crate) fn structure(&mut self, role: &str, owner: u8, x: u32, y: u32) -> EntityId {
        let kind = Kind(self.defs.kind_of(role).unwrap());
        let command = Command::PlaceStructure {
            kind,
            cell: Cell::new(x, y),
            owner: PlayerId(owner),
        };
        self.made(command, owner)
    }

    /// The cursor, with no modifier.
    fn cursor(&self, sel: &Selection, hover: &Hover) -> CursorKind {
        self.with(sel, hover, Modifiers::default())
    }

    fn with(&self, sel: &Selection, hover: &Hover, mods: Modifiers) -> CursorKind {
        cursor_context(&self.snap(), sel, hover, mods)
    }

    /// Selects `ids` as a drag would: own mobile units.
    pub(crate) fn drag(&self, ids: &[EntityId]) -> Selection {
        let mut sel = Selection::new(LOCAL_PLAYER);
        sel.drag(&self.snap(), ids, false);
        sel
    }

    /// Selects one entity as a click would (own structures too).
    pub(crate) fn click(&self, id: EntityId) -> Selection {
        let mut sel = Selection::new(LOCAL_PLAYER);
        sel.click(&self.snap(), Some(id), false);
        sel
    }
}

const SHIFT: Modifiers = Modifiers {
    queue: true,
    attack_move: false,
    force_fire: false,
};
const FIGHT: Modifiers = Modifiers {
    queue: false,
    attack_move: true,
    force_fire: false,
};

fn nobody() -> Selection {
    Selection::new(LOCAL_PLAYER)
}

#[test]
fn the_roles_the_tests_use_are_armed_or_not_as_assumed() {
    let mut s = Scene::new();
    let armed = |s: &Scene, id| s.world.stats_of(id).unwrap().weapon_range > sf_math::Fx::ZERO;
    for role in ["light_tank", "rifleman", "scout", "gunboat"] {
        // A vessel is only spawned on water (WP4.1).
        let (x, y) = if role == "gunboat" { (25, 5) } else { (5, 5) };
        let id = s.unit(role, MERIDIAN, x, y);
        assert!(armed(&s, id), "{role} has a weapon");
    }
    for role in ["engineer", "harvester", "medic", "amphibious_transport"] {
        let id = s.unit(role, MERIDIAN, 6, 6);
        assert!(!armed(&s, id), "{role} has none");
    }
    let tower = s.structure("defence_tower", MERIDIAN, 8, 30);
    assert!(armed(&s, tower), "the defence tower has a weapon");
}

// ---- nothing selected -----------------------------------------------------

#[test]
fn with_nothing_selected_the_cursor_selects_or_inspects() {
    let mut s = Scene::new();
    let own = s.unit("light_tank", MERIDIAN, 10, 10);
    let own_building = s.structure("power_plant", MERIDIAN, 5, 30);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let enemy_building = s.structure("barracks", VEYRAN, 50, 30);
    let neutral = s.unit("civilian", NEUTRAL, 50, 12);
    let sel = nobody();
    let cases = [
        (Hover::ground(LAND), CursorKind::Select),
        (Hover::over(own, LAND), CursorKind::Select),
        (
            Hover::over(own_building, Cell::new(5, 30)),
            CursorKind::Select,
        ),
        (Hover::over(enemy, Cell::new(50, 10)), CursorKind::Inspect),
        (
            Hover::over(enemy_building, Cell::new(50, 30)),
            CursorKind::Inspect,
        ),
        (Hover::over(neutral, Cell::new(50, 12)), CursorKind::Inspect),
        // Even water and the sky: there is nothing to order.
        (Hover::ground(RIVER), CursorKind::Select),
        (Hover::default(), CursorKind::Select),
    ];
    for (hover, expected) in cases {
        assert_eq!(s.cursor(&sel, &hover), expected, "{hover:?}");
        // The modifiers mean nothing without units to order.
        for mods in [SHIFT, FIGHT] {
            assert_eq!(s.with(&sel, &hover, mods), expected, "{hover:?} {mods:?}");
        }
    }
}

#[test]
fn a_stale_hovered_id_counts_as_bare_ground() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 10, 10);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    s.world
        .schedule(s.world.tick(), LOCAL_PLAYER, Command::Despawn { id: enemy })
        .unwrap();
    s.world.step();
    let sel = s.drag(&[tank]);
    assert_eq!(
        s.cursor(&sel, &Hover::over(enemy, LAND)),
        CursorKind::Move,
        "a gone enemy is no target"
    );
    assert_eq!(
        s.cursor(&nobody(), &Hover::over(enemy, LAND)),
        CursorKind::Select
    );
}

// ---- own mobile units selected: ground ------------------------------------

#[test]
fn over_open_ground_the_cursor_is_move_queue_or_attack_move() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let sel = s.drag(&[tank]);
    let ground = Hover::ground(LAND);
    assert_eq!(s.cursor(&sel, &ground), CursorKind::Move);
    assert_eq!(s.with(&sel, &ground, SHIFT), CursorKind::Queue);
    assert_eq!(s.with(&sel, &ground, FIGHT), CursorKind::AttackMove);
    // Both held: the attack-move is the more specific order (and goes to the
    // queue: `is_queued`).
    let both = Modifiers {
        queue: true,
        attack_move: true,
        force_fire: false,
    };
    assert_eq!(s.with(&sel, &ground, both), CursorKind::AttackMove);
    assert!(is_queued(CursorKind::AttackMove, both));
    // No point under the mouse (the sky): nothing to order.
    assert_eq!(s.cursor(&sel, &Hover::default()), CursorKind::Select);
}

#[test]
fn attack_move_needs_a_weapon_in_the_selection() {
    let mut s = Scene::new();
    let harvester = s.unit("harvester", MERIDIAN, 12, 10);
    let tank = s.unit("light_tank", MERIDIAN, 14, 10);
    let ground = Hover::ground(LAND);
    // Unarmed units would only walk: the cursor says move, and the order is a move.
    let unarmed = s.drag(&[harvester]);
    assert_eq!(s.with(&unarmed, &ground, FIGHT), CursorKind::Move);
    let command = commands::right_click(&s.snap(), &unarmed, &ground, FIGHT);
    assert!(matches!(
        command,
        Some(Command::Order {
            order: Order::Move(_),
            ..
        })
    ));
    // One armed unit in the group is enough.
    let mixed = s.drag(&[harvester, tank]);
    assert_eq!(s.with(&mixed, &ground, FIGHT), CursorKind::AttackMove);
}

// ---- enemies, neutrals and friends -----------------------------------------

#[test]
fn over_an_enemy_an_armed_selection_attacks() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let harvester = s.unit("harvester", MERIDIAN, 14, 10);
    let enemy_unit = s.unit("rifleman", VEYRAN, 50, 10);
    let enemy_building = s.structure("barracks", VEYRAN, 50, 30);
    let at_unit = Hover::over(enemy_unit, Cell::new(50, 10));
    let at_building = Hover::over(enemy_building, Cell::new(50, 30));
    let armed = s.drag(&[tank]);
    let mixed = s.drag(&[tank, harvester]);
    let unarmed = s.drag(&[harvester]);
    for hover in [at_unit, at_building] {
        assert_eq!(s.cursor(&armed, &hover), CursorKind::Attack);
        assert_eq!(
            s.cursor(&mixed, &hover),
            CursorKind::Attack,
            "one weapon is enough"
        );
        // The modifiers do not turn it into something else.
        assert_eq!(s.with(&armed, &hover, FIGHT), CursorKind::Attack);
        assert_eq!(s.with(&armed, &hover, SHIFT), CursorKind::Attack);
        // Nothing that can shoot: the enemy is only a place on the ground.
        assert_eq!(s.cursor(&unarmed, &hover), CursorKind::Move);
    }
}

/// No Attack over an enemy that no selected weapon can do anything to: the satchel charge is for
/// structures. One other weapon in the selection is enough.
#[test]
fn a_demolition_team_shows_no_attack_over_a_unit() {
    // With the weapons, as a match has them.
    let Scene { world, defs } = Scene::new();
    let world = playfield::with_combat(world, &defs);
    let mut s = Scene { world, defs };
    let team = s.unit("demolition_team", MERIDIAN, 10, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 11, 10);
    let man = s.unit("rifleman", VEYRAN, 50, 10);
    let barracks = s.structure("barracks", VEYRAN, 50, 30);
    let at_man = Hover::over(man, Cell::new(50, 10));
    let alone = s.drag(&[team]);
    assert_eq!(s.cursor(&alone, &at_man), CursorKind::Move);
    assert_eq!(
        s.cursor(&s.drag(&[team, rifle]), &at_man),
        CursorKind::Attack
    );
    let at_barracks = Hover::over(barracks, Cell::new(50, 30));
    assert_eq!(s.cursor(&alone, &at_barracks), CursorKind::Attack);

    // The team never fires at a point, so ctrl gives it no force fire: not over the man, not over the ground.
    let force = Modifiers {
        force_fire: true,
        ..Modifiers::default()
    };
    assert_eq!(s.with(&alone, &at_man, force), CursorKind::Move);
    assert_eq!(
        s.with(&alone, &Hover::ground(LAND), force),
        CursorKind::Move
    );
    assert_eq!(
        s.with(&s.drag(&[team, rifle]), &Hover::ground(LAND), force),
        CursorKind::ForceFire
    );
    // Over one of ours ctrl leaves the team its guard: there is no spot to shoot at.
    let at_own = Hover::over(rifle, Cell::new(11, 10));
    assert_eq!(s.with(&alone, &at_own, force), CursorKind::Guard);
    // Nor an Attack on a neutral man.
    let civilian = s.unit("civilian", NEUTRAL, 50, 12);
    let at_civilian = Hover::over(civilian, Cell::new(50, 12));
    assert_eq!(s.with(&alone, &at_civilian, force), CursorKind::Move);
    assert_eq!(
        s.with(&s.drag(&[team, rifle]), &at_civilian, force),
        CursorKind::Attack
    );
}

/// Snipers have nothing against a tank: no Attack on it, but force fire at the spot stays theirs.
#[test]
fn snipers_show_no_attack_over_a_tank() {
    let Scene { world, defs } = Scene::new();
    let world = playfield::with_combat(world, &defs);
    let mut s = Scene { world, defs };
    let sniper = s.unit("sniper", MERIDIAN, 10, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 11, 10);
    let tank = s.unit("light_tank", VEYRAN, 50, 10);
    let at_tank = Hover::over(tank, Cell::new(50, 10));
    let alone = s.drag(&[sniper]);
    assert_eq!(s.cursor(&alone, &at_tank), CursorKind::Move);
    assert_eq!(
        s.cursor(&s.drag(&[sniper, rifle]), &at_tank),
        CursorKind::Attack
    );
    let force = Modifiers {
        force_fire: true,
        ..Modifiers::default()
    };
    assert_eq!(s.with(&alone, &at_tank, force), CursorKind::ForceFire);
}

#[test]
fn an_enemy_in_the_water_is_still_attacked() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let boat = s.unit("gunboat", VEYRAN, 25, 10);
    let sel = s.drag(&[tank]);
    assert_eq!(
        s.cursor(&sel, &Hover::over(boat, RIVER)),
        CursorKind::Attack
    );
}

#[test]
fn a_neutral_thing_is_ground_to_an_order_and_never_attacked() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let civilian = s.unit("civilian", NEUTRAL, 15, 12);
    let depot = s.structure("fuel_depot", NEUTRAL, 16, 30);
    let sel = s.drag(&[tank]);
    for hover in [
        Hover::over(civilian, Cell::new(15, 12)),
        Hover::over(depot, Cell::new(16, 30)),
    ] {
        assert_eq!(s.cursor(&sel, &hover), CursorKind::Move);
    }
}

#[test]
fn force_fire_over_a_neutral_thing_is_an_attack_on_it() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let engineer = s.unit("engineer", MERIDIAN, 12, 14);
    let civilian = s.unit("civilian", NEUTRAL, 15, 12);
    let depot = s.structure("fuel_depot", NEUTRAL, 16, 30);
    let sel = s.drag(&[tank]);
    let unarmed = s.drag(&[engineer]);
    let force = Modifiers {
        force_fire: true,
        ..Modifiers::default()
    };
    for (id, hover) in [
        (civilian, Hover::over(civilian, Cell::new(15, 12))),
        (depot, Hover::over(depot, Cell::new(16, 30))),
    ] {
        assert_eq!(s.with(&sel, &hover, force), CursorKind::Attack);
        assert_eq!(
            order_for(CursorKind::Attack, &hover),
            Some(Order::Attack(id))
        );
    }
    // Nothing armed: the modifier changes nothing.
    let hover = Hover::over(civilian, Cell::new(15, 12));
    assert_eq!(s.with(&unarmed, &hover, force), CursorKind::Move);
}

#[test]
fn over_one_of_ours_the_cursor_guards_without_a_modifier() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 14, 10);
    let plant = s.structure("power_plant", MERIDIAN, 5, 30);
    let sel = s.drag(&[tank]);
    let at_rifle = Hover::over(rifle, Cell::new(14, 10));
    let at_plant = Hover::over(plant, Cell::new(5, 30));
    assert_eq!(s.cursor(&sel, &at_rifle), CursorKind::Guard);
    assert_eq!(
        s.cursor(&sel, &at_plant),
        CursorKind::Guard,
        "a building too"
    );
    // The queue modifier queues the guard; attack-move has nothing to do with it.
    assert_eq!(s.with(&sel, &at_rifle, SHIFT), CursorKind::Guard);
    assert!(is_queued(CursorKind::Guard, SHIFT));
    assert_eq!(s.with(&sel, &at_rifle, FIGHT), CursorKind::Guard);
}

#[test]
fn a_unit_cannot_guard_itself_so_the_only_selected_unit_is_ground() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 14, 10);
    let at_tank = Hover::over(tank, Cell::new(12, 10));
    // Alone: a move to the spot under it.
    assert_eq!(s.cursor(&s.drag(&[tank]), &at_tank), CursorKind::Move);
    // Together with another: the other one guards it.
    assert_eq!(
        s.cursor(&s.drag(&[tank, rifle]), &at_tank),
        CursorKind::Guard
    );
}

// ---- terrain ----------------------------------------------------------------

#[test]
fn ground_no_selected_unit_can_enter_is_no_go() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 14, 10);
    let sel = s.drag(&[tank, rifle]);
    assert_eq!(s.cursor(&sel, &Hover::ground(LAND)), CursorKind::Move);
    for cell in [RIVER, CLIFF] {
        let hover = Hover::ground(cell);
        assert_eq!(s.cursor(&sel, &hover), CursorKind::NoGo, "{cell}");
        // The modifiers cannot make water walkable.
        assert_eq!(s.with(&sel, &hover, SHIFT), CursorKind::NoGo);
        assert_eq!(s.with(&sel, &hover, FIGHT), CursorKind::NoGo);
    }
    // Off the map: nobody can go there either.
    let off = Hover {
        point: Some(sf_math::Vec2::from_ints(-3, 10)),
        ..Hover::default()
    };
    assert_eq!(s.cursor(&sel, &off), CursorKind::NoGo);
    let far = Hover {
        point: Some(sf_math::Vec2::from_ints(100, 10)),
        ..Hover::default()
    };
    assert_eq!(s.cursor(&sel, &far), CursorKind::NoGo);
}

#[test]
fn every_movement_class_reads_its_own_costs() {
    let mut s = Scene::new();
    let foot = s.unit("rifleman", MERIDIAN, 5, 5);
    let tracked = s.unit("light_tank", MERIDIAN, 6, 5);
    let hover = s.unit("amphibious_transport", MERIDIAN, 7, 5);
    let vessel = s.unit("gunboat", MERIDIAN, 25, 5);
    let (land, river, cliff) = (
        Hover::ground(LAND),
        Hover::ground(RIVER),
        Hover::ground(CLIFF),
    );
    for (who, on_land, on_river, on_cliff) in [
        (foot, true, false, false),
        (tracked, true, false, false),
        // Land and water, but not rock.
        (hover, true, true, false),
        // Water only.
        (vessel, false, true, false),
    ] {
        let sel = s.drag(&[who]);
        for (hover, can) in [(land, on_land), (river, on_river), (cliff, on_cliff)] {
            let expected = if can {
                CursorKind::Move
            } else {
                CursorKind::NoGo
            };
            assert_eq!(s.cursor(&sel, &hover), expected, "{who} on {hover:?}");
        }
    }
    // One unit that can go is enough: the order goes to all and the sim
    // sorts out who arrives (path finding is phase 4).
    let mixed = s.drag(&[foot, hover]);
    assert_eq!(s.cursor(&mixed, &river), CursorKind::Move);
}

#[test]
fn the_cursor_asks_the_sims_cost_table_and_nothing_else() {
    // One source of truth (WP4.1): every class on every cell of the scene says
    // what `World::passable` says, which is what the units move by.
    let s = Scene::new();
    let classes = s.defs.classes();
    let kind = |name: &str| classes.movement_kind(name).unwrap();
    for class in &classes.movement_classes {
        for cell in [LAND, RIVER, CLIFF] {
            let mut scene = Scene::new();
            // A unit of that class, in the middle of the land.
            let role = s
                .defs
                .units()
                .iter()
                .find(|u| u.movement.as_deref() == Some(class.name.as_str()));
            let Some(role) = role else { continue };
            // A vessel is only spawned on water.
            let (x, y) = if class.name == "water" {
                (25, 5)
            } else {
                (5, 5)
            };
            let unit = scene.unit(&role.id, MERIDIAN, x, y);
            let sel = scene.drag(&[unit]);
            let want = if scene.world.passable(class.kind, cell) {
                CursorKind::Move
            } else {
                CursorKind::NoGo
            };
            assert_eq!(
                scene.cursor(&sel, &Hover::ground(cell)),
                want,
                "{} on {cell}",
                class.name
            );
        }
    }
    // The data decides: foot, wheeled and tracked cross land, not the river;
    // air crosses the rock.
    for name in ["foot", "wheeled", "tracked"] {
        assert!(s.world.passable(kind(name), LAND), "{name}");
        assert!(!s.world.passable(kind(name), RIVER), "{name}");
    }
    assert!(s.world.passable(kind("hover"), RIVER) && !s.world.passable(kind("hover"), CLIFF));
    assert!(s.world.passable(kind("water"), RIVER) && !s.world.passable(kind("water"), LAND));
    assert!(s.world.passable(kind("air"), CLIFF));
    // A class the data does not have is never blocked; a cell the map does not
    // have is nobody's.
    assert!(s.world.passable(999, RIVER));
    assert!(!s.world.passable(kind("air"), Cell::new(64, 0)));
}

// ---- structures --------------------------------------------------------------

#[test]
fn selected_structures_take_no_orders_so_the_cursor_only_selects_and_inspects() {
    let mut s = Scene::new();
    let plant = s.structure("power_plant", MERIDIAN, 5, 30);
    let tower = s.structure("defence_tower", MERIDIAN, 8, 30);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let own = s.unit("light_tank", MERIDIAN, 12, 10);
    for sel in [s.click(plant), s.click(tower)] {
        assert_eq!(sel.len(), 1);
        assert!(sel.orderable(&s.snap()).is_empty());
        // Over the own structure (even the one selected): select.
        assert_eq!(
            s.cursor(&sel, &Hover::over(plant, Cell::new(5, 30))),
            CursorKind::Select
        );
        assert_eq!(s.cursor(&sel, &Hover::over(own, LAND)), CursorKind::Select);
        // Over ground: no move, structures do not walk.
        assert_eq!(s.cursor(&sel, &Hover::ground(LAND)), CursorKind::Select);
        // An enemy: look at it. The tower's weapon does not make it an
        // attack: structures are never given orders (`Selection::orderable`).
        assert_eq!(
            s.cursor(&sel, &Hover::over(enemy, Cell::new(50, 10))),
            CursorKind::Inspect
        );
    }
}

#[test]
fn structures_in_a_mixed_selection_are_ignored_by_the_cursor() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let plant = s.structure("power_plant", MERIDIAN, 5, 30);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let mut sel = s.click(plant);
    sel.click(&s.snap(), Some(tank), true);
    assert_eq!(sel.len(), 2);
    assert_eq!(s.cursor(&sel, &Hover::ground(LAND)), CursorKind::Move);
    assert_eq!(s.cursor(&sel, &Hover::ground(RIVER)), CursorKind::NoGo);
    assert_eq!(
        s.cursor(&sel, &Hover::over(enemy, Cell::new(50, 10))),
        CursorKind::Attack
    );
    // The structure is not "another unit" for a guard of the tank.
    assert_eq!(
        s.cursor(&sel, &Hover::over(tank, Cell::new(12, 10))),
        CursorKind::Move
    );
    // An inspected enemy does not count as a selected unit.
    let mut looking = Selection::new(LOCAL_PLAYER);
    looking.click(&s.snap(), Some(enemy), false);
    assert_eq!(looking.inspected(), Some(enemy));
    assert_eq!(s.cursor(&looking, &Hover::ground(LAND)), CursorKind::Select);
}

// ---- the screen edges ----------------------------------------------------------

#[test]
fn the_screen_edges_give_the_eight_scroll_cursors_and_win_over_everything() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let edge = |left, right, top, bottom| Edges {
        left,
        right,
        top,
        bottom,
    };
    let table = [
        (edge(false, false, true, false), CursorKind::ScrollN),
        (edge(false, true, true, false), CursorKind::ScrollNe),
        (edge(false, true, false, false), CursorKind::ScrollE),
        (edge(false, true, false, true), CursorKind::ScrollSe),
        (edge(false, false, false, true), CursorKind::ScrollS),
        (edge(true, false, false, true), CursorKind::ScrollSw),
        (edge(true, false, false, false), CursorKind::ScrollW),
        (edge(true, false, true, false), CursorKind::ScrollNw),
    ];
    assert_eq!(table.len(), 8);
    let selections = [nobody(), s.drag(&[tank])];
    for (edges, expected) in table {
        assert!(expected.is_scroll());
        for sel in &selections {
            for hover in [
                Hover::default(),
                Hover::ground(LAND),
                Hover::over(enemy, Cell::new(50, 10)),
                Hover::ground(RIVER),
            ] {
                let hover = Hover { edges, ..hover };
                assert_eq!(s.cursor(sel, &hover), expected, "{hover:?}");
                assert_eq!(s.with(sel, &hover, SHIFT), expected);
                assert_eq!(order_for(expected, &hover), None, "a scroll orders nothing");
            }
        }
    }
    // No edge, and opposite edges at once (a window as narrow as two bands),
    // are not a scroll.
    assert_eq!(scroll_cursor(Edges::default()), None);
    assert_eq!(scroll_cursor(edge(true, true, false, false)), None);
    assert_eq!(scroll_cursor(edge(false, false, true, true)), None);
    // They cancel on one axis only.
    assert_eq!(
        scroll_cursor(edge(true, true, true, false)),
        Some(CursorKind::ScrollN)
    );
}

// ---- placeholders and the table of kinds -------------------------------------------

#[test]
fn the_kinds_are_numbered_named_and_classified_consistently() {
    let mut names: Vec<&str> = CursorKind::ALL.iter().map(|k| k.name()).collect();
    for (i, kind) in CursorKind::ALL.into_iter().enumerate() {
        assert_eq!(kind.index(), i, "{kind:?} is out of place in ALL");
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), CursorKind::ALL.len(), "a name twice");
    assert_eq!(CursorKind::ALL.iter().filter(|k| k.is_scroll()).count(), 8);
    assert_eq!(
        CursorKind::ALL
            .iter()
            .filter(|k| k.is_placeholder())
            .count(),
        8
    );
    assert!(
        CursorKind::ALL
            .iter()
            .all(|k| !(k.is_scroll() && k.is_placeholder()))
    );
}

#[test]
fn placeholders_never_come_out_of_the_context_and_never_order() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let harvester = s.unit("harvester", MERIDIAN, 13, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 14, 10);
    let plant = s.structure("power_plant", MERIDIAN, 5, 30);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let enemy_building = s.structure("barracks", VEYRAN, 50, 30);
    let civilian = s.unit("civilian", NEUTRAL, 50, 12);
    let selections = [
        nobody(),
        s.drag(&[tank]),
        s.drag(&[harvester]),
        s.drag(&[tank, rifle, harvester]),
        s.click(plant),
        s.click(tank),
    ];
    let hovers = [
        Hover::default(),
        Hover::ground(LAND),
        Hover::ground(RIVER),
        Hover::ground(CLIFF),
        Hover {
            prop: Some(3),
            ..Hover::ground(LAND)
        },
        Hover::over(tank, LAND),
        Hover::over(rifle, LAND),
        Hover::over(plant, Cell::new(5, 30)),
        Hover::over(enemy, Cell::new(50, 10)),
        Hover::over(enemy_building, Cell::new(50, 30)),
        Hover::over(civilian, Cell::new(50, 12)),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for sel in &selections {
        for hover in &hovers {
            for queue in [false, true] {
                for (attack_move, force_fire) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    let mods = Modifiers {
                        queue,
                        attack_move,
                        force_fire,
                    };
                    let kind = s.with(sel, hover, mods);
                    assert!(!kind.is_placeholder(), "{kind:?} for {hover:?} {mods:?}");
                    seen.insert(kind.index());
                }
            }
        }
    }
    // The sweep reaches every real cursor but the scrolls (those are the
    // edges') and the two rally cursors (they need a factory in the world and the
    // selection: `rally/tests.rs`).
    for kind in CursorKind::ALL {
        if !kind.is_scroll() && !kind.is_placeholder() && !kind.is_rally() {
            assert!(seen.contains(&kind.index()), "{kind:?} is never the answer");
        }
    }
    // And the placeholders give no order whatever is under the mouse.
    for kind in CursorKind::ALL.into_iter().filter(|k| k.is_placeholder()) {
        for hover in &hovers {
            assert_eq!(order_for(kind, hover), None, "{kind:?}");
            assert!(!is_queued(kind, SHIFT), "{kind:?}");
        }
    }
}

// ---- one source of truth ------------------------------------------------------------

/// What the order of a right-click is, in words, for the table below.
fn what(command: &Option<Command>) -> String {
    match command {
        None => "nothing".to_owned(),
        Some(Command::Order { order, queued, .. }) => {
            format!("{order:?}{}", if *queued { " queued" } else { "" })
        }
        Some(other) => format!("{other:?}"),
    }
}

#[test]
fn a_right_click_gives_exactly_the_order_the_cursor_shows() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let harvester = s.unit("harvester", MERIDIAN, 13, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 14, 10);
    let plant = s.structure("power_plant", MERIDIAN, 5, 30);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let civilian = s.unit("civilian", NEUTRAL, 50, 12);
    let selections = [
        nobody(),
        s.drag(&[tank]),
        s.drag(&[harvester]),
        s.drag(&[tank, rifle, harvester]),
        s.click(plant),
    ];
    let hovers = [
        Hover::default(),
        Hover::ground(LAND),
        Hover::ground(RIVER),
        Hover {
            prop: Some(3),
            ..Hover::ground(LAND)
        },
        Hover {
            prop: Some(3),
            ..Hover::ground(RIVER)
        },
        Hover::over(tank, LAND),
        Hover::over(rifle, LAND),
        Hover::over(plant, Cell::new(5, 30)),
        Hover::over(enemy, Cell::new(50, 10)),
        Hover::over(civilian, Cell::new(50, 12)),
        Hover {
            edges: Edges {
                left: true,
                ..Edges::default()
            },
            ..Hover::ground(LAND)
        },
    ];
    let mut orders = 0;
    for sel in &selections {
        for hover in &hovers {
            for queue in [false, true] {
                for (attack_move, force_fire) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    let mods = Modifiers {
                        queue,
                        attack_move,
                        force_fire,
                    };
                    let kind = s.with(sel, hover, mods);
                    let command = commands::right_click(&s.snap(), sel, hover, mods);
                    let expected = order_for(kind, hover);
                    let ctx = format!("{kind:?} for {hover:?} {mods:?}: {}", what(&command));
                    match (&command, expected) {
                        (None, None) => {}
                        // No units to give it to: no command, whatever the cursor.
                        (None, Some(_)) => assert!(sel.orderable(&s.snap()).is_empty(), "{ctx}"),
                        (Some(Command::Order { ids, order, queued }), Some(want)) => {
                            assert_eq!(*order, want, "{ctx}");
                            assert_eq!(*queued, is_queued(kind, mods), "{ctx}");
                            // The order goes to the units that can take it, all of them.
                            assert_eq!(*ids, sel.orderable(&s.snap()), "{ctx}");
                            orders += 1;
                        }
                        (Some(_), _) => panic!("a click that is not the cursor's: {ctx}"),
                    }
                }
            }
        }
    }
    assert!(orders > 50, "the sweep reached the orders: {orders}");
}

#[test]
fn each_cursor_gives_its_order_and_the_sim_carries_it_out() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 12, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 14, 10);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let sel = s.drag(&[tank]);
    let ground = Hover::ground(Cell::new(15, 20));
    let at_enemy = Hover::over(enemy, Cell::new(50, 10));
    let at_rifle = Hover::over(rifle, Cell::new(14, 10));
    let point = ground.point.unwrap();
    let go = |s: &mut Scene, hover: &Hover, mods: Modifiers| {
        let command = commands::right_click(&s.snap(), &sel, hover, mods)
            .expect("the cursor promised an order");
        s.world
            .schedule(s.world.tick(), LOCAL_PLAYER, command)
            .unwrap();
        s.world.step();
    };
    go(&mut s, &ground, Modifiers::default());
    assert_eq!(s.world.order_of(tank), Some(Order::Move(point)));
    go(&mut s, &ground, FIGHT);
    assert_eq!(s.world.order_of(tank), Some(Order::AttackMove(point)));
    go(&mut s, &at_enemy, Modifiers::default());
    assert_eq!(s.world.order_of(tank), Some(Order::Attack(enemy)));
    go(&mut s, &at_rifle, Modifiers::default());
    assert_eq!(
        s.world.order_of(tank),
        Some(Order::Guard(GuardTarget::Entity(rifle)))
    );
    // Shift queues behind the current order.
    go(&mut s, &ground, SHIFT);
    assert_eq!(
        s.world.order_of(tank),
        Some(Order::Guard(GuardTarget::Entity(rifle)))
    );
    assert_eq!(
        s.world.queued_orders_of(tank),
        Some(vec![Order::Move(point)])
    );
    // A no-go and a select give nothing, and the world has nothing to run.
    let before = s.world.pending_commands().len();
    for hover in [Hover::ground(RIVER), Hover::default()] {
        assert!(commands::right_click(&s.snap(), &sel, &hover, Modifiers::default()).is_none());
    }
    assert_eq!(s.world.pending_commands().len(), before);
}

#[test]
fn nothing_selected_means_a_right_click_does_nothing_even_over_an_enemy() {
    let mut s = Scene::new();
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let hover = Hover::over(enemy, Cell::new(50, 10));
    assert_eq!(s.cursor(&nobody(), &hover), CursorKind::Inspect);
    assert!(commands::right_click(&s.snap(), &nobody(), &hover, Modifiers::default()).is_none());
}

// ---- the pictures ----------------------------------------------------------------------

#[test]
fn every_kind_has_a_picture_in_the_shipped_set() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui/cursors");
    let set = CursorSet::load(&dir, &mut sf_ui::Atlas::default()).expect("the shipped set loads");
    let art = CursorArt::new(set).expect("every kind has a picture");
    let mut used: Vec<usize> = CursorKind::ALL.iter().map(|&k| art.sprite_of(k)).collect();
    used.sort_unstable();
    used.dedup();
    assert_eq!(
        used.len(),
        CursorKind::ALL.len(),
        "two kinds share a picture"
    );
    assert_eq!(
        art.set().len(),
        CursorKind::ALL.len(),
        "a picture no kind uses"
    );
}

#[test]
fn a_set_that_lacks_a_cursor_is_refused_by_name() {
    let dir = std::env::temp_dir().join(format!("sf_game_cursor_lack_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    sf_render::image::write_png(
        &dir.join("select.png"),
        &sf_render::Rgba8::new(8, 8, vec![255; 8 * 8 * 4]),
    )
    .unwrap();
    std::fs::write(
        dir.join("cursors.ron"),
        r#"(size_px: 16, cursors: {"select": (file: "select.png", hotspot: (0, 0))})"#,
    )
    .unwrap();
    let set = CursorSet::load(&dir, &mut sf_ui::Atlas::default()).unwrap();
    let err = CursorArt::new(set).err().expect("refused");
    assert!(
        err.contains("attack_move") && err.contains("scroll_n"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn force_fire_wins_over_guard_and_the_terrain_but_not_over_attacking_an_enemy() {
    let mut s = Scene::new();
    let rifle = s.unit("rifleman", MERIDIAN, 10, 12);
    let tank = s.unit("light_tank", MERIDIAN, 12, 12);
    let enemy = s.unit("rifleman", VEYRAN, 50, 10);
    let sel = s.drag(&[rifle, tank]);
    let force = Modifiers {
        force_fire: true,
        ..Modifiers::default()
    };
    // Over one of ours: guard without the modifier, a spot to shoot at with it.
    let own = Hover::over(tank, LAND);
    assert_eq!(s.cursor(&sel, &own), CursorKind::Guard);
    assert_eq!(s.with(&sel, &own, force), CursorKind::ForceFire);
    // Over the river nobody can enter: no-go, but a shell crosses it.
    let river = Hover::ground(RIVER);
    assert_eq!(s.cursor(&sel, &river), CursorKind::NoGo);
    assert_eq!(s.with(&sel, &river, force), CursorKind::ForceFire);
    // Over an enemy the attack stays an attack.
    assert_eq!(
        s.with(&sel, &Hover::over(enemy, Cell::new(50, 10)), force),
        CursorKind::Attack
    );
    // A prop under the mouse gives the prop cursor, and the order names it.
    let prop = Hover {
        prop: Some(7),
        ..Hover::ground(LAND)
    };
    assert_eq!(s.with(&sel, &prop, force), CursorKind::ForceFireProp);
    assert!(matches!(
        order_for(CursorKind::ForceFireProp, &prop),
        Some(Order::AttackProp { index: 7, .. })
    ));
    // The sky: nothing to shoot at.
    assert_eq!(s.with(&sel, &Hover::default(), force), CursorKind::Select);
    // With nothing armed selected the modifier changes nothing.
    let engineer = s.unit("engineer", MERIDIAN, 14, 12);
    let unarmed = s.drag(&[engineer]);
    assert_eq!(
        s.with(&unarmed, &Hover::ground(LAND), force),
        CursorKind::Move
    );
}
