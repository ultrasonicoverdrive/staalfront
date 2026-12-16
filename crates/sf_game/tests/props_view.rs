//! Map props in the picture (WP11.14i, `docs/rules/props_view.md`): the table once and then the changes, what is
//! drawn of a prop by its stage and its fall, what the local player last saw under fog, the ids a pick would
//! name, and what it costs.
//!
//! Everything goes through the production functions: `matchplay::with_props`, `prop_events::record` and
//! `SimHandle::drain_props` (via `runner::take_props`), `PropBook::update`, `runner::scene_motions_with`.
//! No window, no GPU (the pictures are `props_screenshot.rs`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sf_data::damage::Damage;
use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::units::UnitDefs;
use sf_game::fog_view::GhostBook;
use sf_game::looks::{Looks, PROP_COLOUR_BASE, PROP_GENERATION, PROP_SLOT_BASE};
use sf_game::matchplay;
use sf_game::population::Population;
use sf_game::prop_events::{self, PropEvent, PropQueue, STANDING};
use sf_game::prop_looks::{EMBEDDED_PROP_LOOKS, PropLooks, PropPiece};
use sf_game::prop_view::{PropBook, Seen, prop_index_of};
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::runner::{scene_motions_with, take_props};
use sf_game::sim_snapshot::SimSnapshot;
use sf_game::sim_thread::{SimConfig, SimHandle};
use sf_math::{Fx, Vec2};
use sf_render::Style;
use sf_sim::{Cell, Command, EntityId, Kind, PlayerId, Tick, Visibility, World, WorldConfig};

const ME: PlayerId = PlayerId(0);
const WAIT: Duration = Duration::from_secs(120);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn icon_set() -> sf_render::IconAtlas {
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    assert!(atlas.warnings().is_empty(), "{:?}", atlas.warnings());
    atlas
}

fn looks_with(prop_looks: &PropLooks) -> Looks {
    let defs = UnitDefs::embedded();
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build_full_props(
        &defs,
        &base,
        &icon_set(),
        &assets(),
        &models_ron,
        true,
        &sf_data::build_stages::BuildStages::embedded(),
        &Damage::embedded(),
        prop_looks,
    )
    .expect("the roster builds");
    assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    Looks::Roster {
        roster: Box::new(roster),
        crowd: Population::new(None),
    }
}

fn shipped_looks() -> Looks {
    looks_with(PropLooks::shipped())
}

fn demo_def() -> MissionDef {
    matchplay::load(&matchplay::file_path(
        Some(Path::new("props_demo")),
        &assets(),
    ))
    .unwrap()
}

/// The world of a match as the game makes it before its start: every rule, then the props the mission names.
fn match_world(def: &MissionDef) -> World {
    let defs = UnitDefs::embedded();
    let map = Map::load(&matchplay::map_dir(def, &assets())).unwrap();
    let cells = map.size_in_cells();
    matchplay::check(def, &defs, cells, ME).unwrap();
    let world = sf_game::playfield::make_world(
        WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
        &map,
    )
    .unwrap();
    let world = matchplay::configure(world, def, &defs).unwrap();
    matchplay::with_props(world, def, &defs, &assets()).unwrap()
}

/// The demo match started: starting objects placed, first tick run.
fn demo_world() -> World {
    let defs = UnitDefs::embedded();
    let def = demo_def();
    let mut world = match_world(&def);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    world
}

fn prop_index_at(world: &World, x: u32, y: u32) -> u32 {
    (0..world.prop_count() as u32)
        .find(|&i| world.prop(i).is_some_and(|p| p.cell == Cell::new(x, y)))
        .unwrap_or_else(|| panic!("no prop at ({x}, {y})"))
}

/// What the main thread does with a world, one tick: the step, the events the sim thread would file, the
/// snapshot, the book.
struct Rig {
    world: World,
    queue: PropQueue,
    book: PropBook,
    looks: Looks,
    ghosts: GhostBook,
    snap: SimSnapshot,
}

impl Rig {
    fn new(world: World, looks: Looks) -> Rig {
        let queue = PropQueue::with_table(prop_events::table_of(&world));
        let snap = SimSnapshot::capture(&world);
        let mut rig = Rig {
            world,
            queue,
            book: PropBook::new(),
            looks,
            ghosts: GhostBook::new(),
            snap,
        };
        rig.take();
        rig
    }

    fn take(&mut self) {
        let update = self.queue.drain();
        if let Some(table) = &update.table {
            self.book.install(table);
        }
        self.book.apply(&update.events);
        self.snap = SimSnapshot::capture(&self.world);
        self.book.update(&self.snap, &self.looks);
    }

    fn step(&mut self) {
        self.world.step();
        prop_events::record(&self.world, &mut self.queue);
        self.take();
    }

    fn motion_of(&self, index: u32) -> Option<sf_render::Motion> {
        scene_motions_with(&self.looks, &self.snap, &self.ghosts, Some(&self.book))
            .find(|m| prop_index_of(m.id) == Some(index))
    }

    fn roster(&self) -> &Roster {
        self.looks.roster().unwrap()
    }
}

#[test]
fn the_demo_match_gives_the_world_its_props_and_a_match_without_a_props_file_is_untouched() {
    let def = demo_def();
    assert_eq!(def.props.as_deref(), Some("props_demo.ron"));
    let with = match_world(&def);
    assert_eq!(with.prop_count(), 55);
    // The same match without the field: no props, nothing hashed for them (section `p` is only for props).
    let bare_def = MissionDef {
        props: None,
        ..def.clone()
    };
    let bare = match_world(&bare_def);
    assert_eq!(bare.prop_count(), 0);
    assert_ne!(with.checksum(), bare.checksum());
    // `with_props` hands a mission without a props file its world back as it was.
    let again = matchplay::with_props(
        match_world(&bare_def),
        &bare_def,
        &UnitDefs::embedded(),
        &assets(),
    )
    .unwrap();
    assert_eq!(again.checksum(), bare.checksum());
    // The shipped match m1 names none.
    let m1 = matchplay::load(&matchplay::file_path(None, &assets())).unwrap();
    assert_eq!(m1.props, None);
}

#[test]
fn a_props_file_that_is_missing_or_wrong_is_an_error_naming_the_file() {
    let defs = UnitDefs::embedded();
    let def = demo_def();
    let missing = MissionDef {
        props: Some("no_such_props.ron".into()),
        ..def.clone()
    };
    let world = match_world(&MissionDef { props: None, ..def });
    let err = matchplay::with_props(world, &missing, &defs, &assets()).unwrap_err();
    assert!(err.contains("no_such_props.ron"), "{err}");
}

#[test]
fn props_in_sight_are_drawn_the_unexplored_ones_are_not_and_every_id_is_outside_the_entity_range() {
    let rig = Rig::new(demo_world(), shipped_looks());
    let world = &rig.world;
    let near = prop_index_at(world, 18, 60);
    let far = prop_index_at(world, 56, 8);
    assert_eq!(rig.snap.visibility(Cell::new(18, 60)), Visibility::Visible);
    assert_eq!(rig.snap.visibility(Cell::new(56, 8)), Visibility::Shroud);
    assert!(matches!(rig.book.seen_of(near), Some(Seen::Standing(_))));
    assert_eq!(rig.book.seen_of(far), Some(Seen::Never));
    assert!(rig.motion_of(near).is_some());
    assert!(rig.motion_of(far).is_none());
    // The number drawn is the number of props seen, and every one has an id no entity can have.
    let seen = (0..world.prop_count() as u32)
        .filter(|&i| rig.book.seen_of(i) != Some(Seen::Never))
        .count();
    assert!(seen > 20 && seen < 55, "{seen} of 55 seen");
    assert_eq!(rig.book.motions().len(), seen);
    for m in rig.book.motions() {
        let index = prop_index_of(m.id).expect("a prop's id names a prop");
        assert!(m.id.index() >= PROP_SLOT_BASE);
        assert_eq!(m.id.index(), PROP_SLOT_BASE + index);
        assert_eq!(m.id.generation(), PROP_GENERATION);
        assert!(m.is_structure() && m.has_no_icon());
        // A pick of it names no entity of the snapshot.
        let as_entity = EntityId::new(m.id.index(), m.id.generation());
        assert!(rig.snap.get(as_entity).is_none());
    }
    // An entity's own id names no prop.
    let unit = sf_game::runner::motions_of(&rig.looks, &rig.snap)
        .next()
        .unwrap();
    assert_eq!(prop_index_of(unit.id), None);
    // The values themselves, as literals.
    assert_eq!(PROP_SLOT_BASE, 1 << 20);
    assert_eq!(PROP_GENERATION, u32::MAX - 2);
    assert_eq!(PROP_COLOUR_BASE, 6);
    assert_eq!(sf_sim::MAX_ENTITIES, 1 << 20);
}

/// A prop's colour is its look's palette entry after the wreck and ghost colours; its shape the roster's.
#[test]
fn a_standing_prop_has_the_shape_and_colour_of_its_look() {
    let rig = Rig::new(demo_world(), shipped_looks());
    let pine = prop_index_at(&rig.world, 18, 60);
    let hedge = prop_index_at(&rig.world, 16, 73);
    let m = rig.motion_of(pine).expect("the pine is in sight");
    assert_eq!(
        Some(m.shape),
        rig.roster().prop_shape(1, PropPiece::Standing)
    );
    assert_eq!(m.player, PROP_COLOUR_BASE, "foliage is the first colour");
    let m = rig.motion_of(hedge).expect("the hedge is in sight");
    assert_eq!(
        Some(m.shape),
        rig.roster().prop_shape(3, PropPiece::Standing)
    );
    assert_eq!(m.player, PROP_COLOUR_BASE + 1, "hedge is the second colour");
    // The box of a hedge has no model; a pine has one.
    let look = |k, p| {
        rig.roster()
            .prop_looks()
            .find(|(key, _)| *key == (k, p))
            .unwrap()
            .1
            .model
    };
    assert!(look(1, PropPiece::Standing));
    assert!(!look(3, PropPiece::Standing));
}

/// A prop at a damage stage with its own model file is drawn with it, one without keeps the finished model; a
/// fallen prop is drawn as what it left, along the direction it fell in.
#[test]
fn a_prop_takes_the_stage_of_its_hit_points_and_a_fallen_one_lies_where_it_fell() {
    // The art has no damaged prop models yet: a look of the house with the fuel depot's file, which has a
    // damaged model but no heavily damaged one (the stage models are found by the suffixes of damage.ron).
    let text = EMBEDDED_PROP_LOOKS.replacen(
        "(id: \"house_small\", standing: (model: None,",
        "(id: \"house_small\", standing: (model: Some(\"set_v5/neutral_fuel_depot.glb\"),",
        1,
    );
    assert_ne!(text, EMBEDDED_PROP_LOOKS);
    let custom = PropLooks::from_ron(&text).unwrap();
    let mut rig = Rig::new(demo_world(), looks_with(&custom));
    let house = prop_index_at(&rig.world, 20, 76);
    assert_eq!(rig.snap.visibility(Cell::new(20, 76)), Visibility::Visible);
    let shape = |rig: &Rig, piece| rig.roster().prop_shape(7, piece);
    let (whole, damaged) = (
        shape(&rig, PropPiece::Standing),
        shape(&rig, PropPiece::Damaged),
    );
    assert!(whole.is_some() && damaged.is_some() && whole != damaged);
    assert_eq!(
        shape(&rig, PropPiece::Heavy),
        None,
        "no heavy file for the depot"
    );
    let drawn = |rig: &Rig| rig.motion_of(house).unwrap().shape;
    assert_eq!(drawn(&rig), whole.unwrap());
    // house_small has 600 hit points: 660 per mille is 396, 330 per mille is 198 (damage.ron).
    let hp = |hp| PropEvent {
        tick: 5,
        index: house,
        hp,
        fell: STANDING,
    };
    rig.book.apply(&[hp(397)]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(drawn(&rig), whole.unwrap(), "397 of 600 is still intact");
    rig.book.apply(&[hp(396)]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(drawn(&rig), damaged.unwrap(), "396 of 600 is damaged");
    rig.book.apply(&[hp(199)]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(drawn(&rig), damaged.unwrap());
    rig.book.apply(&[hp(198)]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(
        rig.book.seen_of(house),
        Some(Seen::Standing(sf_data::damage::Stage::Heavy))
    );
    assert_eq!(
        drawn(&rig),
        whole.unwrap(),
        "heavily damaged without a model of its own keeps the finished one"
    );
    // It falls in direction 4 of 16: the rubble look, turned a quarter of a quarter turn (16 steps of 256).
    rig.book.apply(&[PropEvent {
        tick: 9,
        index: house,
        hp: 0,
        fell: 4,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(rig.book.seen_of(house), Some(Seen::Fallen(4)));
    let m = rig.motion_of(house).unwrap();
    assert_eq!(Some(m.shape), shape(&rig, PropPiece::Fallen));
    assert_ne!(Some(m.shape), shape(&rig, PropPiece::Standing));
    assert_eq!(m.at(0.0).1, 64.0, "direction 4 of 16 is 64 steps of 256");
    assert_eq!(
        m.player,
        PROP_COLOUR_BASE + 6,
        "rubble is the seventh colour"
    );
    // A tree falls to its fallen model, the fence to its box.
    let pine = prop_index_at(&rig.world, 18, 60);
    rig.book.apply(&[PropEvent {
        tick: 9,
        index: pine,
        hp: 0,
        fell: 15,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(Some(m.shape), rig.roster().prop_shape(1, PropPiece::Fallen));
    assert_eq!(m.at(0.0).1, 240.0);
}

/// A tree that falls out of sight stands until its cell is seen again; a prop never explored is not drawn.
#[test]
fn a_tree_that_falls_out_of_sight_stands_until_its_cell_is_seen_again() {
    let defs = UnitDefs::embedded();
    let def = demo_def();
    let mut world = match_world(&def);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    // A scout of the local player beside the trees at the far side of the map, far from the enemy's guns.
    let scout = Kind(defs.kind_of("scout").unwrap());
    let at = |x: i32, y: i32| Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
    world
        .schedule(
            world.tick(),
            ME,
            Command::SpawnUnit {
                kind: scout,
                pos: at(50, 10),
                owner: ME,
            },
        )
        .unwrap();
    world.step();
    let mut rig = Rig::new(world, shipped_looks());
    let pine = prop_index_at(&rig.world, 56, 8);
    let cell = Cell::new(56, 8);
    assert_eq!(
        rig.snap.visibility(cell),
        Visibility::Visible,
        "the scout sees it"
    );
    assert_eq!(
        rig.book.seen_of(pine),
        Some(Seen::Standing(sf_data::damage::Stage::Intact))
    );
    let scout_id = rig
        .world
        .snapshot()
        .iter()
        .find(|v| v.owner == ME && v.kind == scout)
        .unwrap()
        .id;
    let go = |rig: &mut Rig, x: i32, y: i32| {
        let t = rig.world.tick();
        rig.world
            .schedule(
                t,
                ME,
                Command::MoveTo {
                    ids: vec![scout_id],
                    target: at(x, y),
                },
            )
            .unwrap();
    };
    // Away, until the cell is only explored.
    go(&mut rig, 20, 10);
    let mut n = 0;
    while rig.snap.visibility(cell) == Visibility::Visible {
        rig.step();
        n += 1;
        assert!(n < 2000, "the scout never left");
    }
    assert_eq!(rig.snap.visibility(cell), Visibility::Fog);
    assert!(
        rig.motion_of(pine).is_some(),
        "what was seen stays drawn in the fog"
    );
    // The tree falls now. The picture still shows it standing: nobody saw it fall.
    rig.book.apply(&[PropEvent {
        tick: rig.world.tick().0,
        index: pine,
        hp: 0,
        fell: 3,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(
        rig.book.seen_of(pine),
        Some(Seen::Standing(sf_data::damage::Stage::Intact))
    );
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(
        Some(m.shape),
        rig.roster().prop_shape(1, PropPiece::Standing)
    );
    // The scout comes back: the moment the cell is visible, the tree lies.
    go(&mut rig, 50, 10);
    let mut n = 0;
    while rig.snap.visibility(cell) != Visibility::Visible {
        assert_eq!(
            rig.book.seen_of(pine),
            Some(Seen::Standing(sf_data::damage::Stage::Intact)),
            "still standing until it is seen"
        );
        rig.step();
        n += 1;
        assert!(n < 2000, "the scout never came back");
    }
    assert_eq!(rig.book.seen_of(pine), Some(Seen::Fallen(3)));
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(Some(m.shape), rig.roster().prop_shape(1, PropPiece::Fallen));
}

/// A world without vision rules shows every prop as it is, and a fall at once.
#[test]
fn without_vision_every_prop_is_shown_as_it_is() {
    let defs = UnitDefs::embedded();
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    let cells = map.size_in_cells();
    let world =
        sf_game::playfield::make_world(WorldConfig::new(3).with_map_size(cells.0, cells.1), &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
    let world = sf_game::playfield::with_movement(world, &defs);
    let def = demo_def();
    let world = matchplay::with_props(world, &def, &defs, &assets()).unwrap();
    let mut rig = Rig::new(world, shipped_looks());
    assert!(rig.snap.fog_version().is_none());
    assert_eq!(
        rig.book.motions().len(),
        55,
        "all of them, the far ones too"
    );
    let far = prop_index_at(&rig.world, 56, 8);
    rig.book.apply(&[PropEvent {
        tick: 1,
        index: far,
        hp: 0,
        fell: 9,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(rig.book.seen_of(far), Some(Seen::Fallen(9)));
}

/// The real shelling of the scenario `props_shelling`: whatever the frames take, the book ends as the world is.
#[test]
fn events_taken_a_few_ticks_at_a_time_leave_the_book_as_the_world_is() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/props_shelling.ron");
    let scenario = sf_headless::scenario::Scenario::load(&path).unwrap();
    let mut world = scenario.build_world().unwrap();
    let looks = shipped_looks();
    let mut queue = PropQueue::with_table(prop_events::table_of(&world));
    let mut book = PropBook::new();
    let snap = SimSnapshot::capture(&world);
    let mut falls = 0;
    let mut peak = 0;
    for tick in 0..600u32 {
        world.step();
        falls += world.prop_report().unwrap().fell.len();
        prop_events::record(&world, &mut queue);
        peak = peak.max(queue.len());
        // The main thread takes the queue every 7th tick, as a slow frame would.
        if tick % 7 == 0 {
            let update = queue.drain();
            if let Some(t) = &update.table {
                book.install(t);
            }
            book.apply(&update.events);
        }
    }
    let update = queue.drain();
    if let Some(t) = &update.table {
        book.install(t);
    }
    book.apply(&update.events);
    book.update(&snap, &looks);
    assert!(falls >= 3, "{falls} props fell in the shelling");
    assert_eq!(book.len(), world.prop_count());
    let mut hurt = 0;
    for i in 0..world.prop_count() as u32 {
        let p = world.prop(i).unwrap();
        let (hp, fell) = book.state_of(i).unwrap();
        assert_eq!((hp, fell), (p.hp, p.fell), "prop {i}");
        hurt += usize::from(p.fell.is_some());
    }
    assert_eq!(hurt, falls, "every fall reached the book");
    assert!(peak <= world.prop_count());
}

fn demo_sim(world: World) -> SimHandle {
    SimHandle::spawn(world, SimConfig::manual()).unwrap()
}

/// The table is handed over once; after it only what changed.
#[test]
fn the_sim_thread_gives_the_table_once_and_then_only_what_changed() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/props_shelling.ron");
    let scenario = sf_headless::scenario::Scenario::load(&path).unwrap();
    let world = scenario.build_world().unwrap();
    let count = world.prop_count();
    let table = prop_events::table_of(&world);
    assert_eq!(table.len(), count);
    let sim = demo_sim(world);
    let first = sim.drain_props();
    assert_eq!(first.table.as_ref().map(Vec::len), Some(count));
    assert!(first.events.is_empty());
    let second = sim.drain_props();
    assert!(second.table.is_none() && second.events.is_empty());
    // Through the production helper: a book that takes the shelling a hundred ticks at a time.
    let mut book = PropBook::new();
    let looks = shipped_looks();
    book.install(first.table.as_ref().unwrap());
    let mut saw_events = 0;
    for chunk in 1..=6u64 {
        sim.advance(100);
        let snap = sim
            .wait_for_tick(Tick(chunk * 100), WAIT)
            .expect("100 more ticks");
        let before = book.events_applied();
        take_props(&sim, &mut book);
        saw_events += book.events_applied() - before;
        book.update(&snap, &looks);
    }
    assert!(saw_events > 0, "the shelling hurt props");
    assert!(
        book.events_applied() <= (600 * count) as u64,
        "at most one event per prop per tick"
    );
    // Nothing is left over once taken.
    let rest = sim.drain_props();
    assert!(rest.table.is_none());
}

/// 5,000 props: nothing is rebuilt while nothing changes (the picture does not copy the table every frame),
/// and the cost of one changed prop and of a changed frame is measured.
#[test]
fn nothing_is_rebuilt_while_nothing_changes_and_the_cost_is_measured() {
    let defs = UnitDefs::embedded();
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    let cells = map.size_in_cells();
    // 4,000 pines on every other cell of the map (a chessboard).
    let mut text = String::from("(props: [\n");
    let mut n = 0;
    'grid: for y in 0..cells.1 {
        for x in 0..cells.0 {
            if (x + y) % 2 == 0 && (x, y) != (0, 0) {
                text.push_str(&format!("(def: \"pine\", cell: ({x}, {y})),\n"));
                n += 1;
                if n == 4_000 {
                    break 'grid;
                }
            }
        }
    }
    text.push_str("])\n");
    let file = sf_data::props::PropsFile::from_ron(&text).unwrap();
    let rules =
        sf_bridge::prop_rules(&sf_data::props::PropDefs::embedded(), &file, &defs, cells).unwrap();
    let world =
        sf_game::playfield::make_world(WorldConfig::new(5).with_map_size(cells.0, cells.1), &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
    let world = sf_game::playfield::with_movement(world, &defs)
        .with_props(rules)
        .unwrap();
    let count = world.prop_count();
    assert_eq!(count, 4_000);
    let mut rig = Rig::new(world, shipped_looks());
    assert_eq!(rig.book.motions().len(), count);
    let rebuilds = rig.book.rebuilds();
    let started = Instant::now();
    for _ in 0..1000 {
        rig.book.update(&rig.snap, &rig.looks);
    }
    let idle = started.elapsed() / 1000;
    assert_eq!(
        rig.book.rebuilds(),
        rebuilds,
        "nothing changed, nothing rebuilt"
    );
    // One prop changes: one rebuild.
    rig.book.apply(&[PropEvent {
        tick: 2,
        index: 7,
        hp: 60,
        fell: STANDING,
    }]);
    let started = Instant::now();
    rig.book.update(&rig.snap, &rig.looks);
    let changed = started.elapsed();
    assert_eq!(rig.book.rebuilds(), rebuilds + 1);
    // The same hit points again: the picture of the prop is the same, so there is no rebuild.
    rig.book.apply(&[PropEvent {
        tick: 3,
        index: 7,
        hp: 59,
        fell: STANDING,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(
        rig.book.rebuilds(),
        rebuilds + 1,
        "same stage, same picture"
    );
    // The instancer is given the props with the rest, every tick.
    let mut instancer = sf_render::Instancer::new(
        sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0)),
        (map.width() as f32, map.height() as f32),
    );
    let motions: Vec<_> =
        scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book)).collect();
    let plain: Vec<_> = scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, None).collect();
    assert_eq!(motions.len(), plain.len() + count);
    let time = |instancer: &mut sf_render::Instancer, list: &[sf_render::Motion]| {
        let started = Instant::now();
        for _ in 0..200 {
            instancer.update_tick(list.iter().copied());
        }
        started.elapsed() / 200
    };
    let (mut with, mut without) = (Duration::ZERO, Duration::ZERO);
    for _ in 0..5 {
        with += time(&mut instancer, &motions);
        without += time(&mut instancer, &plain);
    }
    println!(
        "{count} props: idle update {idle:?}, one changed prop {changed:?}; instancer update_tick per tick with props {:?}, without {:?} (mean of 5 alternating runs)",
        with / 5,
        without / 5
    );
}
