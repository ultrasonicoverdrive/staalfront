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
use sf_game::ground_dress::DressBook;
use sf_game::looks::{DRESS_SLOT_BASE, Looks, PROP_COLOUR_BASE, PROP_GENERATION, PROP_SLOT_BASE};
use sf_game::matchplay;
use sf_game::population::Population;
use sf_game::prop_events::{self, PropEvent, PropQueue, STANDING};
use sf_game::prop_looks::{PropLooks, PropPiece};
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
    // The duel on m1 names none (its result is pinned); the match a player starts does.
    let named = |name: &str| {
        matchplay::load(&matchplay::file_path(Some(Path::new(name)), &assets()))
            .unwrap()
            .props
    };
    assert_eq!(named("m1_duel"), None);
    assert_eq!(named("m1").as_deref(), Some("props.ron"));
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
    // Every kind has a model in set v6 (no box is left).
    let look = |k, p| {
        rig.roster()
            .prop_looks()
            .find(|(key, _)| *key == (k, p))
            .unwrap()
            .1
            .model
    };
    assert!(look(1, PropPiece::Standing));
    assert!(
        look(3, PropPiece::Standing),
        "the hedge has a model since WP11.12o"
    );
}

/// WP11.14g: a tree stands off the middle of its cell and has a size of its own, inside what `prop_looks.ron` says, the same
/// every time; what joins its neighbours stands in the middle at the model's size. What a tree leaves lies where it stood.
#[test]
fn trees_stand_loose_in_their_cells_and_hedges_in_the_middle() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let again = Rig::new(demo_world(), shipped_looks());
    let (mut trees, mut exact) = (0, 0);
    for index in 0..rig.world.prop_count() as u32 {
        let Some(m) = rig.motion_of(index) else {
            continue;
        };
        let p = rig.world.prop(index).unwrap();
        let middle = [
            (p.cell.x as f32 + f32::from(p.footprint.0) / 2.0) * 4.0,
            (p.cell.y as f32 + f32::from(p.footprint.1) / 2.0) * 4.0,
        ];
        let at = m.at(1.0).0;
        let off = [at[0] - middle[0], at[1] - middle[1]];
        if p.kind <= 2 {
            trees += 1;
            assert!(off[0].abs() < 1.401 && off[1].abs() < 1.401, "{off:?}");
            let least = if p.kind == 0 { 0.75 } else { 0.85 };
            assert!((least..=1.15).contains(&m.size()), "{}", m.size());
            assert!(off != [0.0; 2]);
        } else if p.kind <= 8 {
            exact += 1;
            assert_eq!((off, m.size()), ([0.0; 2], 1.0), "kind {}", p.kind);
        }
        let other = again.motion_of(index).unwrap();
        assert_eq!((other.at(1.0), other.size()), (m.at(1.0), m.size()));
    }
    assert!(trees > 5 && exact > 5, "{trees} trees, {exact} others");
    let pine = prop_index_at(&rig.world, 18, 60);
    let stood = rig.motion_of(pine).unwrap();
    let event = fall_event(&rig, pine, 4);
    rig.book.apply(&[event]);
    for _ in 0..40 {
        rig.step();
    }
    let lies = rig.motion_of(pine).unwrap();
    assert_ne!(lies.shape, stood.shape);
    assert_eq!(
        (lies.at(1.0).0, lies.size()),
        (stood.at(1.0).0, stood.size())
    );
}

/// A prop at a damage stage with its own model file is drawn with it; a fallen prop is drawn as what it left, along
/// the direction it fell in. Art set v6 (WP11.12o) has a damaged and a heavily damaged model for every destructible kind
/// (the stage models are found by the suffixes of damage.ron).
#[test]
fn a_prop_takes_the_stage_of_its_hit_points_and_a_fallen_one_lies_where_it_fell() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let house = prop_index_at(&rig.world, 20, 76);
    assert_eq!(rig.snap.visibility(Cell::new(20, 76)), Visibility::Visible);
    let shape = |rig: &Rig, piece| rig.roster().prop_shape(7, piece);
    let (whole, damaged, heavy) = (
        shape(&rig, PropPiece::Standing),
        shape(&rig, PropPiece::Damaged),
        shape(&rig, PropPiece::Heavy),
    );
    assert!(whole.is_some() && damaged.is_some() && heavy.is_some());
    assert!(whole != damaged && damaged != heavy && whole != heavy);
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
    assert_eq!(drawn(&rig), heavy.unwrap(), "198 of 600 is heavily damaged");
    // It falls in direction 4 of 16: the rubble look, turned a quarter of a quarter turn (16 steps of 256).
    rig.book.apply(&[PropEvent {
        tick: 9,
        index: house,
        hp: 0,
        fell: 4,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(rig.book.seen_of(house), Some(Seen::Fallen(4)));
    // Seen going down (WP11.14j): it is drawn as it stood (heavily damaged) and sinking until its fall time is over.
    assert_eq!(rig.motion_of(house).unwrap().shape, heavy.unwrap());
    // The fall event is stamped tick 9 and the snapshot is at tick 1: the fall runs to tick 39.
    while rig.book.falling() > 0 {
        rig.step();
        assert!(rig.snap.tick().0 < 60, "the fall never ended");
    }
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
    while rig.book.falling() > 0 {
        rig.step();
        assert!(rig.snap.tick().0 < 100, "the fall never ended");
    }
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
    // The force-fire lookup sees what the picture sees (sweep K2): the tree is still there for a click.
    assert_eq!(rig.book.prop_at(&rig.snap, at(56, 8)), Some(pine));
    // Long enough for the fall time to be over before anyone sees the tree.
    for _ in 0..30 {
        rig.step();
    }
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
    assert_eq!(
        rig.book.prop_at(&rig.snap, at(56, 8)),
        None,
        "seen down: gone"
    );
    // Nobody watched it fall (WP11.14j): no animation, no dust.
    assert_eq!((rig.book.falling(), rig.book.landings()), (0, 0));
    assert!(m.fall_at(0.5).is_upright());
}

fn world_without_vision() -> World {
    let defs = UnitDefs::embedded();
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    let cells = map.size_in_cells();
    let world =
        sf_game::playfield::make_world(WorldConfig::new(3).with_map_size(cells.0, cells.1), &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
    let world = sf_game::playfield::with_movement(world, &defs);
    matchplay::with_props(world, &demo_def(), &defs, &assets()).unwrap()
}

/// A world without vision rules shows every prop as it is, and a fall at once.
#[test]
fn without_vision_every_prop_is_shown_as_it_is() {
    let mut rig = Rig::new(world_without_vision(), shipped_looks());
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
    // The fall is watched (every prop is in sight here), then it lies.
    assert_eq!(rig.book.falling(), 1);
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

// ---- WP11.14j: the fall, the dust and the smoke ----------------------------------------------------------------

use sf_game::fx::{FxFrame, FxPlayer};
use sf_game::prop_fx::PropFx;
use sf_game::prop_view::Smoke;
use sf_render::FlatGround;

/// A camera straight above the middle of the map (96 cells of 4 m), 500 m up: 420 m of ground on a 1000 px square.
fn fx_frame(model_weight: f32, dt: f32) -> FxFrame {
    let view = sf_render::glam::camera::rh::view::look_at_mat4(
        sf_render::glam::Vec3::new(192.0, 500.0, 192.0),
        sf_render::glam::Vec3::new(192.0, 0.0, 192.0),
        sf_render::glam::Vec3::NEG_Z,
    );
    let proj = sf_render::glam::camera::rh::proj::directx::perspective(0.8, 1.0, 0.1, 2000.0);
    FxFrame {
        view_proj: proj * view,
        focal_px: 800.0,
        viewport: [1000.0, 1000.0],
        model_weight,
        reference_px: 200.0,
        icon_px: 24.0,
        dt,
        alpha: 1.0,
    }
}

fn fall_event(rig: &Rig, index: u32, dir: u8) -> PropEvent {
    PropEvent {
        tick: rig.snap.tick().0,
        index,
        hp: 0,
        fell: dir,
    }
}

/// A tree seen going down tips about its foot toward the way it falls for the fall time of `prop_fx.ron`, speeding up,
/// and then lies as what it left; the landing is reported once, with the dust of the file, at the middle of the prop.
#[test]
fn a_tree_seen_falling_tips_over_its_fall_time_then_lies_and_lands_once() {
    let rule = PropFx::shipped().fall_of("pine").unwrap().clone();
    assert_eq!(rule.ticks, 24);
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let pine = prop_index_at(&rig.world, 18, 60);
    let standing = rig.roster().prop_shape(1, PropPiece::Standing).unwrap();
    let start = rig.snap.tick().0;
    let event = fall_event(&rig, pine, 4);
    rig.book.apply(&[event]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(rig.book.falling(), 1);
    // Drawn standing, turned the way it falls (direction 4 of 16 = 64 steps of 256), upright at the first tick.
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(m.shape, standing);
    assert_eq!(m.at(1.0).1, 64.0);
    assert!(m.fall_at(1.0).is_upright());
    let mut last = 0.0;
    for n in 1..rule.ticks {
        rig.step();
        let elapsed = rig.snap.tick().0 - start;
        let m = rig.motion_of(pine).unwrap();
        assert_eq!(m.shape, standing, "still standing at {elapsed}");
        // The pose is the file's, at this tick and at the one before (the instancer interpolates between).
        assert_eq!(m.fall_at(1.0), rule.pose_at(elapsed), "n {n}");
        assert_eq!(m.fall_at(0.0), rule.pose_at(elapsed - 1));
        assert!(m.fall_at(1.0).tilt > last, "it keeps tipping");
        last = m.fall_at(1.0).tilt;
        assert!(last < std::f32::consts::FRAC_PI_2);
    }
    assert!(rig.book.take_impacts().is_empty(), "nothing landed yet");
    rig.step();
    // Landed: lies as what it left, nothing tipped, one landing.
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(
        m.shape,
        rig.roster().prop_shape(1, PropPiece::Fallen).unwrap()
    );
    assert!(m.fall_at(1.0).is_upright() && m.fall_at(0.0).is_upright());
    assert_eq!((rig.book.falling(), rig.book.landings()), (0, 1));
    let impacts = rig.book.take_impacts();
    assert_eq!(impacts.len(), 1);
    let i = impacts[0];
    assert_eq!((i.index, i.count, i.radius_m), (pine, 6, 2.0));
    let foot = [i.at.x, i.at.y].map(|v| sf_math::render_bridge::fx_to_f32(v) * 4.0);
    assert_eq!(foot, m.at(1.0).0, "where the tree is drawn");
    rig.step();
    assert!(rig.book.take_impacts().is_empty(), "a landing comes once");
}

/// A house sinks instead of tipping and keeps its facing; a fall that began longer ago than its time (a table read
/// after the fact, a fall out of sight) is not played.
#[test]
fn a_house_sinks_and_a_fall_that_is_over_is_not_played() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let house = prop_index_at(&rig.world, 20, 76);
    let facing = rig.motion_of(house).unwrap().at(1.0).1;
    let event = fall_event(&rig, house, 4);
    rig.book.apply(&[event]);
    for _ in 0..15 {
        rig.step();
    }
    let m = rig.motion_of(house).unwrap();
    let pose = m.fall_at(1.0);
    assert!(
        pose.tilt == 0.0 && pose.sink > 0.0 && pose.sink < 4.0,
        "{pose:?}"
    );
    assert_eq!(m.at(1.0).1, facing, "a sinking house does not turn");
    // The same fall of the pine reported 40 ticks late lies at once.
    let pine = prop_index_at(&rig.world, 18, 60);
    for _ in 0..40 {
        rig.step();
    }
    rig.book.apply(&[PropEvent {
        tick: rig.snap.tick().0 - 40,
        index: pine,
        hp: 0,
        fell: 2,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(
        m.shape,
        rig.roster().prop_shape(1, PropPiece::Fallen).unwrap()
    );
    // The house landed during the 40 ticks (one landing, its dust); the late fall of the pine made none.
    assert_eq!((rig.book.falling(), rig.book.landings()), (0, 1));
    let impacts = rig.book.take_impacts();
    assert_eq!(impacts.iter().map(|i| i.index).collect::<Vec<_>>(), [house]);
    assert_eq!((impacts[0].count, impacts[0].radius_m), (14, 4.0));
}

/// The dust of a landing: the particles of `prop_fx.ron` at the prop, none at strategic zoom, none a second time.
#[test]
fn a_landing_raises_the_dust_of_the_file_through_the_game_s_effect_player() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let mut fx = FxPlayer::embedded();
    let ground = FlatGround::default();
    let pine = prop_index_at(&rig.world, 18, 60);
    let event = fall_event(&rig, pine, 4);
    rig.book.apply(&[event]);
    for _ in 0..25 {
        rig.step();
    }
    assert_eq!(rig.book.landings(), 1);
    fx.prop_effects(&mut rig.book, &ground, &fx_frame(1.0, 0.05));
    assert_eq!(fx.counters().prop_dust_puffs, 6);
    assert_eq!(fx.pool_stats().alive, 6, "one particle a puff");
    fx.prop_effects(&mut rig.book, &ground, &fx_frame(1.0, 0.05));
    assert_eq!(fx.counters().prop_dust_puffs, 6, "once");
    // Seen from the strategic zoom a landing makes nothing, and does not come back when the camera moves in.
    let tall = prop_index_at(&rig.world, 22, 61);
    let event = fall_event(&rig, tall, 1);
    rig.book.apply(&[event]);
    for _ in 0..30 {
        rig.step();
    }
    assert_eq!(rig.book.landings(), 2);
    fx.prop_effects(&mut rig.book, &ground, &fx_frame(0.0, 0.05));
    fx.prop_effects(&mut rig.book, &ground, &fx_frame(1.0, 0.05));
    assert_eq!(fx.counters().prop_dust_puffs, 6);
}

/// A house in sight that stands damaged gives off the structure smoke of `damage.ron`, an intact one nothing, the
/// rubble of one that fell smokes for the time of the file and then stops.
#[test]
fn a_damaged_house_smokes_and_its_rubble_smokes_a_while() {
    let rule = PropFx::shipped().burning_of("house_small").unwrap().clone();
    assert_eq!(rule.rubble_smoke_ticks, 400);
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let mut fx = FxPlayer::embedded();
    let ground = FlatGround::default();
    let house = prop_index_at(&rig.world, 20, 76);
    let sources = |rig: &Rig| rig.book.smoke_sources().collect::<Vec<_>>();
    assert!(sources(&rig).is_empty(), "intact");
    // 600 hit points, 198 is the heavy threshold.
    rig.book.apply(&[PropEvent {
        tick: 3,
        index: house,
        hp: 150,
        fell: STANDING,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    let s = sources(&rig);
    assert_eq!(s.len(), 1);
    assert_eq!(
        (s[0].index, s[0].smoke, s[0].length_cells),
        (house, Smoke::Burning(sf_data::damage::Stage::Heavy), 2)
    );
    for _ in 0..40 {
        fx.prop_effects(&mut rig.book, &ground, &fx_frame(1.0, 0.1));
    }
    let c = fx.counters();
    assert_eq!(c.prop_smoke_sources, 1);
    // damage.ron: a heavily damaged structure makes smoke and fire puffs; 4 seconds of frames make plenty.
    assert!(c.prop_smoke_puffs >= 20, "{} puffs", c.prop_smoke_puffs);
    // At strategic zoom: nothing new.
    let before = fx.counters().prop_smoke_puffs;
    fx.prop_effects(&mut rig.book, &ground, &fx_frame(0.0, 0.1));
    assert_eq!(fx.counters().prop_smoke_puffs, before);
    // It falls: sinks (still burning), then lies and smokes as rubble, fading out over the file's tail.
    let event = fall_event(&rig, house, 0);
    rig.book.apply(&[event]);
    let start = rig.snap.tick().0;
    rig.step();
    assert!(matches!(sources(&rig)[0].smoke, Smoke::Burning(_)));
    for _ in 0..40 {
        rig.step();
    }
    let s = sources(&rig);
    assert_eq!(s.len(), 1);
    let Smoke::Rubble { per_second, fade } = s[0].smoke else {
        panic!("{:?}", s[0].smoke);
    };
    assert_eq!((per_second, fade), (3.0, 1.0));
    // 340 ticks after the fall, 60 of the 400 remain: of a tail of 160 that is 0.375.
    while rig.snap.tick().0 - start < 340 {
        rig.step();
    }
    let Smoke::Rubble { fade, .. } = sources(&rig)[0].smoke else {
        panic!()
    };
    let want = (400 - (rig.snap.tick().0 - start)) as f32 / 160.0;
    assert!((fade - want).abs() < 1e-6 && fade < 1.0, "{fade} vs {want}");
    while rig.snap.tick().0 - start < 400 {
        rig.step();
    }
    assert!(sources(&rig).is_empty(), "the rubble has stopped smoking");
}

/// A house the local player has never seen (under shroud) gives off nothing and raises no dust when it is hurt or falls:
/// smoke over it would give it away.
#[test]
fn a_house_under_shroud_makes_no_smoke_and_no_dust() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let far = prop_index_at(&rig.world, 60, 34);
    assert_eq!(rig.snap.visibility(Cell::new(60, 34)), Visibility::Shroud);
    rig.book.apply(&[PropEvent {
        tick: 3,
        index: far,
        hp: 100,
        fell: STANDING,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(rig.book.smoke_sources().count(), 0);
    let event = fall_event(&rig, far, 2);
    rig.book.apply(&[event]);
    for _ in 0..40 {
        rig.step();
    }
    assert_eq!(rig.book.smoke_sources().count(), 0);
    assert_eq!((rig.book.falling(), rig.book.landings()), (0, 0));
    assert!(rig.book.take_impacts().is_empty());
}

/// The sight gate of the smoke: a house the player has seen but does not see now (fog) makes no smoke, and smokes once its
/// cell is visible again.
#[test]
fn a_house_in_the_fog_does_not_smoke_until_it_is_seen_again() {
    let defs = UnitDefs::embedded();
    let def = demo_def();
    let mut world = match_world(&def);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    let scout = Kind(defs.kind_of("scout").unwrap());
    let at = |x: i32, y: i32| Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
    world
        .schedule(
            world.tick(),
            ME,
            Command::SpawnUnit {
                kind: scout,
                pos: at(54, 36),
                owner: ME,
            },
        )
        .unwrap();
    world.step();
    let mut rig = Rig::new(world, shipped_looks());
    let house = prop_index_at(&rig.world, 60, 34);
    let cell = Cell::new(60, 34);
    assert_eq!(rig.snap.visibility(cell), Visibility::Visible);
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
    // Hurt while in sight: it smokes.
    rig.book.apply(&[PropEvent {
        tick: 2,
        index: house,
        hp: 150,
        fell: STANDING,
    }]);
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!(rig.book.smoke_sources().count(), 1);
    // The scout goes away until the cell is only explored: no smoke over what the player does not see.
    go(&mut rig, 20, 36);
    let mut n = 0;
    while rig.snap.visibility(cell) == Visibility::Visible {
        rig.step();
        n += 1;
        assert!(n < 2000, "the scout never left");
    }
    assert_eq!(rig.snap.visibility(cell), Visibility::Fog);
    assert_eq!(
        rig.book.seen_of(house),
        Some(Seen::Standing(sf_data::damage::Stage::Heavy)),
        "it is still drawn as it was seen"
    );
    assert_eq!(rig.book.smoke_sources().count(), 0);
    go(&mut rig, 54, 36);
    while rig.snap.visibility(cell) != Visibility::Visible {
        rig.step();
        n += 1;
        assert!(n < 4000, "the scout never came back");
    }
    assert_eq!(rig.book.smoke_sources().count(), 1);
}

/// 200 trees falling in one tick: the pool takes every puff (1,200 of 4,096), the fall is played for all of them and
/// nothing is left over; and what the book costs a tick while they fall is measured.
#[test]
fn two_hundred_falling_trees_fit_the_particle_pool() {
    let defs = UnitDefs::embedded();
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    let cells = map.size_in_cells();
    // 4,000 pines on every other cell (a chessboard), as the cost test above.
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
    let mut rig = Rig::new(world, shipped_looks());
    let mut fx = FxPlayer::embedded();
    let ground = FlatGround::default();
    let events: Vec<_> = (0..200)
        .map(|i| fall_event(&rig, i * 20, (i % 16) as u8))
        .collect();
    rig.book.apply(&events);
    let started = Instant::now();
    rig.book.update(&rig.snap, &rig.looks);
    let first = started.elapsed();
    assert_eq!(rig.book.falling(), 200);
    let mut worst = first;
    for _ in 0..24 {
        let started = Instant::now();
        rig.book.update(&rig.snap, &rig.looks);
        worst = worst.max(started.elapsed());
        rig.snap = {
            rig.world.step();
            SimSnapshot::capture(&rig.world)
        };
    }
    rig.book.update(&rig.snap, &rig.looks);
    assert_eq!((rig.book.falling(), rig.book.landings()), (0, 200));
    fx.prop_effects(&mut rig.book, &ground, &fx_frame(1.0, 0.05));
    assert_eq!(fx.counters().prop_dust_puffs, 1_200);
    let stats = fx.pool_stats();
    assert_eq!((stats.alive, stats.dropped), (1_200, 0));
    assert!(stats.alive < fx.limits().max_particles);
    println!(
        "200 falling trees of 4000 props: book update while they fall, first {first:?}, worst {worst:?}"
    );
}

/// WP12.9-8: a hedge inside a `scrub` patch is drawn as the bushes of `prop_looks.ron`, all with the prop's id; outside a
/// patch it is the hedge.
#[test]
fn a_hedge_in_a_scrub_patch_is_drawn_as_bushes() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let hedge = prop_index_at(&rig.world, 16, 73);
    rig.book.set_scrub(&[sf_data::props::Patch {
        cell: (16, 73),
        size: (1, 1),
    }]);
    rig.book.install(&prop_events::table_of(&rig.world));
    rig.book.update(&rig.snap, &rig.looks);
    let drawn: Vec<_> = scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book))
        .filter(|m| prop_index_of(m.id) == Some(hedge))
        .collect();
    assert_eq!(drawn.len(), 8);
    let bush = |kind| rig.roster().prop_shape(kind, PropPiece::Standing);
    assert_eq!(Some(drawn[0].shape), bush(2), "a small oak");
    assert_eq!(Some(drawn[7].shape), bush(0), "a sapling");
    let outside = (0..rig.world.prop_count() as u32)
        .find(|&i| {
            i != hedge
                && rig.world.prop(i).is_some_and(|p| p.kind == 3)
                && rig.motion_of(i).is_some()
        })
        .expect("a hedge outside the patch");
    let whole: Vec<_> = scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book))
        .filter(|m| prop_index_of(m.id) == Some(outside))
        .collect();
    assert_eq!(whole.len(), 1);
    assert_eq!(Some(whole[0].shape), bush(3), "the hedge");
}

/// WP12.9-8: scrub seen being crushed goes down as its bushes, with the pose of the fall, and no whole hedge appears until
/// it lies.
#[test]
fn scrub_goes_down_as_its_bushes() {
    let rule = PropFx::shipped().fall_of("hedge").unwrap().clone();
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let hedge = prop_index_at(&rig.world, 16, 73);
    rig.book.set_scrub(&[sf_data::props::Patch {
        cell: (16, 73),
        size: (1, 1),
    }]);
    rig.book.install(&prop_events::table_of(&rig.world));
    rig.book.update(&rig.snap, &rig.looks);
    let drawn = |rig: &Rig| -> Vec<sf_render::Motion> {
        scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book))
            .filter(|m| prop_index_of(m.id) == Some(hedge))
            .collect()
    };
    let standing: Vec<_> = drawn(&rig).iter().map(|m| m.shape).collect();
    let start = rig.snap.tick().0;
    let event = fall_event(&rig, hedge, 4);
    rig.book.apply(&[event]);
    rig.book.update(&rig.snap, &rig.looks);
    for n in 0..rule.ticks {
        let elapsed = rig.snap.tick().0 - start;
        let now = drawn(&rig);
        assert_eq!(
            now.iter().map(|m| m.shape).collect::<Vec<_>>(),
            standing,
            "n {n}"
        );
        for m in &now {
            assert_eq!(m.fall_at(1.0), rule.pose_at(elapsed), "n {n}");
        }
        rig.step();
    }
    let lies = drawn(&rig);
    assert_eq!(lies.len(), 1);
    assert_eq!(
        Some(lies[0].shape),
        rig.roster().prop_shape(3, PropPiece::Fallen)
    );
}

/// WP12.9-8: the growth along the banks of f1_m02: none beside the footbridge, dark in the fog, none in the shroud, in the
/// slots from the far end of the range, and there without the kit of the outcrops.
#[test]
fn growth_stands_along_the_channel_but_not_beside_the_bridge() {
    let map = Map::load(&assets().join("maps/f1_m02")).unwrap();
    let file = sf_data::props::PropsFile::from_ron(
        &std::fs::read_to_string(assets().join("maps/f1_m02/props.ron")).unwrap(),
    )
    .unwrap();
    let looks = shipped_looks();
    let mut book = DressBook::new(&map, sf_render::ground_dress::Dress::embedded());
    book.set_reeds(looks.roster().unwrap(), &map, &file.ditches);
    book.update_with(&|_| Visibility::Visible);
    let all = book.motions().to_vec();
    let clumps: usize = file
        .ditches
        .iter()
        .map(|d| PropLooks::shipped().reeds.clumps_of(d).len())
        .sum();
    assert!(
        all.len() > 100 && all.len() < clumps,
        "{} of {clumps}",
        all.len()
    );
    let layer = map.terrain().unwrap();
    let bridge = sf_data::terrain::TerrainTypes::embedded().id_of("bridge");
    let decks: Vec<(f32, f32)> = (0..layer.height())
        .flat_map(|z| (0..layer.width()).map(move |x| (x, z)))
        .filter(|&(x, z)| layer.get(x, z) == bridge)
        .map(|(x, z)| (x as f32 * 4.0, z as f32 * 4.0))
        .collect();
    assert!(!decks.is_empty());
    for (i, m) in (0u32..).zip(&all) {
        let at = m.at(1.0).0;
        assert!(
            decks
                .iter()
                .all(|d| at[0] < d.0 - 4.0 || at[0] >= d.0 + 8.0 || (at[1] - d.1).abs() > 8.0),
            "{at:?}"
        );
        assert_eq!(m.dim(), 1.0);
        assert_eq!(
            m.id.index(),
            DRESS_SLOT_BASE + sf_sim::props::MAX_PROPS as u32 - 1 - i
        );
    }
    book.update_with(&|_| Visibility::Fog);
    assert_eq!(book.motions().len(), all.len());
    assert!(book.motions().iter().all(|m| (m.dim() - 0.45).abs() < 1e-6));
    book.update_with(&|_| Visibility::Shroud);
    assert!(book.motions().is_empty());
}

/// WP12.8-11: on the map of f1_m01 the houses in the `ruins` patch are drawn broken with their rubble, and the stone walls
/// are closed with pieces where their ends do not meet.
#[test]
fn mission_one_draws_ruins_and_closed_walls() {
    let looks = sf_game::prop_looks::PropLooks::shipped();
    assert_eq!(looks.ruins.of, ["house_small", "house_large"]);
    assert_eq!((looks.ruins.rubble, looks.ruins.soot), (1000, 500));
    assert_eq!(looks.joined.of, ["stone_wall"]);
    assert_eq!(looks.joined.size, 980);
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let house = (0..rig.world.prop_count() as u32)
        .find(|&i| {
            rig.world
                .prop(i)
                .is_some_and(|p| p.kind == 7 || p.kind == 8)
                && rig.motion_of(i).is_some()
        })
        .expect("a house");
    let table = prop_events::table_of(&rig.world);
    let cell = table[house as usize].cell;
    let kind = table[house as usize].kind;
    let drawn = |rig: &Rig| -> Vec<sf_render::Motion> {
        scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book))
            .filter(|m| prop_index_of(m.id) == Some(house))
            .collect()
    };
    assert_eq!(drawn(&rig).len(), 1);
    rig.book.set_ruins(&[sf_data::props::Patch {
        cell: (cell.x, cell.y),
        size: (1, 1),
    }]);
    rig.book.install(&table);
    rig.book.update(&rig.snap, &rig.looks);
    let now = drawn(&rig);
    let shape = |piece| rig.roster().prop_shape(kind, piece);
    assert_eq!(now.len(), 2);
    assert_eq!(
        Some(now[0].shape),
        shape(PropPiece::of_stage(sf_data::damage::Stage::Heavy))
    );
    assert_eq!(Some(now[1].shape), shape(PropPiece::Fallen));
}

/// WP12.8-11: a ruin that goes down in sight sinks as the broken house it was, sooted, and its rubble stays as it
/// was; after the fall the sooted rubble is what is left.
#[test]
fn a_ruin_seen_falling_stays_broken_and_sooted() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    let house = prop_index_at(&rig.world, 20, 76);
    let table = prop_events::table_of(&rig.world);
    let view = table[house as usize];
    rig.book.set_ruins(&[sf_data::props::Patch {
        cell: (view.cell.x, view.cell.y),
        size: (1, 1),
    }]);
    rig.book.install(&table);
    rig.book.update(&rig.snap, &rig.looks);
    let drawn = |rig: &Rig| -> Vec<sf_render::Motion> {
        scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book))
            .filter(|m| prop_index_of(m.id) == Some(house))
            .collect()
    };
    let shape = |piece| rig.roster().prop_shape(view.kind, piece).unwrap();
    let heavy = shape(PropPiece::of_stage(sf_data::damage::Stage::Heavy));
    let rubble = shape(PropPiece::Fallen);
    let before = drawn(&rig);
    let event = fall_event(&rig, house, 4);
    rig.book.apply(&[event]);
    for _ in 0..15 {
        rig.step();
    }
    assert_eq!(rig.book.falling(), 1);
    let now = drawn(&rig);
    assert_eq!(
        now.iter().map(|m| m.shape).collect::<Vec<_>>(),
        [heavy, rubble]
    );
    assert!(now.iter().all(|m| m.dim() == 0.5));
    assert!(now[0].fall_at(1.0).sink > 0.0);
    assert!(now[1].fall_at(1.0).is_upright());
    for _ in 0..30 {
        rig.step();
    }
    assert_eq!(rig.book.falling(), 0);
    let after = drawn(&rig);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].shape, rubble);
    assert_eq!(after[0].dim(), 0.5);
    assert_eq!(after[0].at(1.0), before[1].at(1.0));
    assert_eq!(after[0].size(), before[1].size());
}

/// The wall pieces of a book: where (in cells) and which way, sorted.
fn pieces(rig: &Rig) -> Vec<(f32, f32, f32)> {
    let mut all: Vec<_> = scene_motions_with(&rig.looks, &rig.snap, &rig.ghosts, Some(&rig.book))
        .filter(|m| prop_index_of(m.id).is_some() && m.size() == 0.98)
        .map(|m| {
            let (at, facing) = m.at(1.0);
            (at[0] / 4.0, at[1] / 4.0, facing)
        })
        .collect();
    all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    all
}

/// Installs stone walls at the cells and facings given, in place of the props of the rig.
fn install_walls(rig: &mut Rig, walls: &[(u32, u32, u8)]) {
    let kind = sf_data::props::PropDefs::embedded()
        .get("stone_wall")
        .unwrap()
        .kind;
    let one = *prop_events::table_of(&rig.world)
        .iter()
        .find(|v| v.kind == kind)
        .expect("a stone wall");
    let table: Vec<_> = (0u32..)
        .zip(walls)
        .map(|(index, &(x, y, facing))| {
            let mut v = one;
            v.index = index;
            v.cell = Cell::new(x, y);
            v.facing = sf_math::Facing::new(facing);
            v
        })
        .collect();
    rig.book.install(&table);
    rig.book.update(&rig.snap, &rig.looks);
}

/// WP12.8-11: the pieces that close the walls: at a corner and a diagonal step, none in a straight run or across a
/// wall in a shared cell, gone when an end falls.
#[test]
fn wall_pieces_close_corners_and_steps_and_go_with_their_ends() {
    let mut rig = Rig::new(demo_world(), shipped_looks());
    // All in sight: no fog.
    let mut open = Rig::new(world_without_vision(), shipped_looks());
    // A straight run.
    install_walls(&mut open, &[(10, 10, 0), (11, 10, 0), (12, 10, 0)]);
    assert_eq!(pieces(&open), []);
    // A corner.
    install_walls(&mut open, &[(20, 10, 0), (20, 11, 64)]);
    assert_eq!(pieces(&open), [(20.25, 10.75, 32.0)]);
    // A diagonal step.
    install_walls(&mut open, &[(30, 10, 0), (31, 11, 0)]);
    assert_eq!(pieces(&open), [(31.0, 11.0, 64.0)]);
    // A wall in a cell the two share: only the piece between the two below each other.
    install_walls(&mut open, &[(40, 10, 0), (41, 10, 0), (41, 11, 0)]);
    assert_eq!(pieces(&open), [(41.0, 11.0, 64.0)]);
    // Either end falls.
    for end in 0..2 {
        install_walls(&mut open, &[(30, 10, 0), (31, 11, 0)]);
        open.book.apply(&[PropEvent {
            tick: 1,
            index: end,
            hp: 0,
            fell: 4,
        }]);
        open.book.update(&open.snap, &open.looks);
        assert_eq!(pieces(&open), [], "end {end}");
    }
    // One end never seen.
    let sees = |x, y| rig.snap.visibility(Cell::new(x, y)) != Visibility::Shroud;
    let (x, y) = (1..100)
        .flat_map(|y| (1..100).map(move |x| (x, y)))
        .find(|&(x, y)| sees(x, y) && !sees(x + 1, y + 1))
        .expect("an edge of the shroud");
    install_walls(&mut rig, &[(x, y, 0), (x + 1, y + 1, 0)]);
    assert_eq!(pieces(&rig), []);
}

/// WP11.12u: a tree set alight out of sight is green until the player looks; one seen burning is charred when it is
/// seen or remembered later. Through `PropBook::heat` and `update`, and the motions the game draws.
#[test]
fn a_fire_in_the_fog_is_not_shown_and_a_seen_one_leaves_the_tree_charred() {
    use sf_game::tree_fire::{Heat, Look, Source};
    let defs = UnitDefs::embedded();
    let def = demo_def();
    let mut world = match_world(&def);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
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
    let burn = |rig: &mut Rig| {
        let tick = rig.world.tick().0;
        let heats: Vec<Heat> = (0..12)
            .map(|k| Heat {
                tick: tick + k,
                pos: [226.0, 34.0],
                source: Source::Death,
            })
            .collect();
        rig.book.heat(&heats)
    };
    let splinters = burn(&mut rig);
    assert!(!splinters.is_empty(), "splinters off a tree in sight");
    for _ in 0..110 {
        rig.step();
    }
    assert!(matches!(rig.book.fire_look(pine), Look::Burning { .. }));
    assert!(rig.book.tree_flames().any(|f| f.index == pine));
    // Its crown is brown and has lost leaves, and its ground is to be scorched, once.
    let (_, share, keep) = rig.motion_of(pine).unwrap().singe().expect("singed");
    assert!(share > 0.0 && keep < 1.0, "{share} {keep}");
    let burns = rig.book.take_burns();
    assert!(burns.iter().any(|b| b.1 == 7.0), "{burns:?}");
    rig.step();
    assert!(rig.book.take_burns().iter().all(|b| !burns.contains(b)));
    let scout_id = rig
        .world
        .snapshot()
        .iter()
        .find(|v| v.owner == ME && v.kind == scout)
        .unwrap()
        .id;
    let t = rig.world.tick();
    rig.world
        .schedule(
            t,
            ME,
            Command::MoveTo {
                ids: vec![scout_id],
                target: at(20, 10),
            },
        )
        .unwrap();
    for _ in 0..900 {
        rig.step();
    }
    assert_eq!(rig.snap.visibility(cell), Visibility::Fog);
    assert_eq!(rig.book.fire_look(pine), Look::Charred);
    assert!(rig.book.tree_flames().all(|f| f.index != pine));
    let m = rig.motion_of(pine).unwrap();
    assert_eq!(Some(m.shape), rig.roster().prop_shape(1, PropPiece::Burnt));
    assert!(splinters.len() < 20);

    // The same fire with nobody there: the tree stays as it was.
    let mut world = match_world(&def);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    let mut rig = Rig::new(world, shipped_looks());
    let heats: Vec<Heat> = (0..12)
        .map(|k| Heat {
            tick: 1 + k,
            pos: [226.0, 34.0],
            source: Source::Death,
        })
        .collect();
    assert!(
        rig.book.heat(&heats).is_empty(),
        "no splinters out of sight"
    );
    for _ in 0..200 {
        rig.step();
    }
    assert_ne!(rig.snap.visibility(cell), Visibility::Visible);
    assert_eq!(rig.book.fire_look(pine), Look::Green);
    assert!(rig.book.tree_flames().next().is_none());
    assert!(rig.book.take_burns().is_empty(), "no scorch out of sight");
}
