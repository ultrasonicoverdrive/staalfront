//! WP11.14k: force fire with ctrl. The game's own functions decide: `Hover::look_up_prop` (the prop under the mouse),
//! `cursor::cursor_context` (the picture), `commands::right_click` (the order), and the world runs the command the
//! way the sim thread would give it. Built as `props_in_game.rs` builds the match `m1_props`.

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::commands::{self, LOCAL_PLAYER};
use sf_game::cursor::{self, CursorKind, Hover, Modifiers};
use sf_game::prop_events;
use sf_game::prop_view::PropBook;
use sf_game::selection::Selection;
use sf_game::sim_snapshot::SimSnapshot;
use sf_game::{bench_scene, matchplay, playfield};
use sf_math::Vec2;
use sf_sim::{Command, EntityId, Kind, Order, PlayerId, World};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

const FORCE: Modifiers = Modifiers {
    queue: false,
    attack_move: false,
    force_fire: true,
};

/// The match `m1_props` as the game starts it, with a rifleman of the local player at `(12, 72)` (two cells from the
/// fence of prop 11 at `(12, 74)`), and the rifleman.
fn scene() -> (World, EntityId) {
    scene_with("rifleman")
}

/// [`scene`] with a unit of `role` in the rifleman's place.
fn scene_with(role: &str) -> (World, EntityId) {
    let assets = assets();
    let def = matchplay::load(&matchplay::file_path(Some(Path::new("m1_props")), &assets)).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let world = playfield::make_world(bench_scene::world_config(cells), &map).unwrap();
    let world = matchplay::configure(world, &def, &defs).unwrap();
    let mut world = matchplay::with_props(world, &def, &defs, &assets).unwrap();
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    let before: Vec<EntityId> = world.snapshot().iter().map(|v| v.id).collect();
    let spawn = Command::SpawnUnit {
        kind: Kind(defs.kind_of(role).unwrap()),
        pos: Vec2::new(
            sf_math::Fx::from_ratio(25, 2),
            sf_math::Fx::from_ratio(145, 2),
        ),
        owner: LOCAL_PLAYER,
    };
    world.schedule(world.tick(), LOCAL_PLAYER, spawn).unwrap();
    world.step();
    let id = world
        .snapshot()
        .iter()
        .map(|v| v.id)
        .find(|id| !before.contains(id))
        .expect("the unit");
    (world, id)
}

fn middle(x: i32, y: i32) -> Vec2 {
    Vec2::new(
        sf_math::Fx::from_int(x) + sf_math::Fx::HALF,
        sf_math::Fx::from_int(y) + sf_math::Fx::HALF,
    )
}

/// The hover over the middle of `(x, y)` as the runner makes it while ctrl is held.
/// The book of props the game keeps, read from the world's table now (what `take_props` does at the start).
fn book_of(w: &World) -> PropBook {
    let mut book = PropBook::new();
    book.install(&prop_events::table_of(w));
    book
}

fn hover(w: &World, snap: &SimSnapshot, x: i32, y: i32, mods: Modifiers) -> Hover {
    let mut h = Hover {
        point: Some(middle(x, y)),
        ..Hover::default()
    };
    h.look_up_prop(snap, &book_of(w), mods);
    h
}

fn selected(snap: &SimSnapshot, id: EntityId) -> Selection {
    let mut sel = Selection::new(LOCAL_PLAYER);
    sel.drag(snap, &[id], false);
    sel
}

#[test]
fn ctrl_over_a_prop_shows_the_prop_cursor_and_orders_an_attack_on_it() {
    let (w, id) = scene();
    let snap = SimSnapshot::capture(&w);
    let sel = selected(&snap, id);
    // Prop 11 is the first fence, on (12, 74).
    let h = hover(&w, &snap, 12, 74, FORCE);
    assert_eq!(h.prop, Some(11));
    assert_eq!(
        cursor::cursor_context(&snap, &sel, &h, FORCE),
        CursorKind::ForceFireProp
    );
    match commands::right_click(&snap, &sel, &h, FORCE) {
        Some(Command::Order {
            ids,
            order: Order::AttackProp { index: 11, .. },
            queued: false,
        }) => assert_eq!(ids, vec![id]),
        other => panic!("{other:?}"),
    }
    // Without ctrl the same spot is only ground: a move, and no prop is looked up.
    let plain = hover(&w, &snap, 12, 74, Modifiers::default());
    assert_eq!(plain.prop, None);
    assert_eq!(
        cursor::cursor_context(&snap, &sel, &plain, Modifiers::default()),
        CursorKind::Move
    );
}

#[test]
fn ctrl_over_bare_ground_or_an_indestructible_prop_orders_fire_at_the_spot() {
    let (w, id) = scene();
    let snap = SimSnapshot::capture(&w);
    let sel = selected(&snap, id);
    // Bare ground, and a small rock (prop 21 at (10, 66)): a rock cannot be hurt, so it is only a spot.
    for (x, y) in [(15, 72), (10, 66)] {
        let h = hover(&w, &snap, x, y, FORCE);
        assert_eq!(h.prop, None, "({x}, {y})");
        assert_eq!(
            cursor::cursor_context(&snap, &sel, &h, FORCE),
            CursorKind::ForceFire
        );
        match commands::right_click(&snap, &sel, &h, FORCE) {
            Some(Command::Order {
                order: Order::AttackGround(p),
                ..
            }) => assert_eq!(p, middle(x, y)),
            other => panic!("{other:?}"),
        }
    }
    // Shift queues it behind the orders.
    let queue = Modifiers {
        queue: true,
        ..FORCE
    };
    let h = hover(&w, &snap, 15, 72, queue);
    assert!(matches!(
        commands::right_click(&snap, &sel, &h, queue),
        Some(Command::Order { queued: true, .. })
    ));
}

#[test]
fn a_prop_footprint_is_hit_on_every_cell_and_a_fallen_one_is_not_there() {
    let (mut w, _) = scene();
    let snap = SimSnapshot::capture(&w);
    // The large house (prop 20) is 3 x 2 cells from (19, 74).
    for (x, y, want) in [
        (19, 74, Some(20)),
        (21, 75, Some(20)),
        (22, 75, None),
        (21, 76, None),
    ] {
        assert_eq!(book_of(&w).prop_at(&snap, middle(x, y)), want, "({x}, {y})");
    }
    // Shell the fence to pieces with a spare siege gun of the local player, then it is gone for the click.
    let defs = UnitDefs::load(&assets().join("config"), &assets()).unwrap();
    let before: Vec<EntityId> = w.snapshot().iter().map(|v| v.id).collect();
    let gun = Command::SpawnUnit {
        kind: Kind(defs.kind_of("siege_artillery").unwrap()),
        pos: middle(10, 70),
        owner: LOCAL_PLAYER,
    };
    w.schedule(w.tick(), LOCAL_PLAYER, gun).unwrap();
    w.step();
    let id = w
        .snapshot()
        .iter()
        .map(|v| v.id)
        .find(|id| !before.contains(id))
        .unwrap();
    let snap = SimSnapshot::capture(&w);
    let sel = selected(&snap, id);
    let h = hover(&w, &snap, 12, 74, FORCE);
    let command = commands::right_click(&snap, &sel, &h, FORCE).unwrap();
    w.schedule(w.tick(), LOCAL_PLAYER, command).unwrap();
    for _ in 0..200 {
        w.step();
    }
    assert!(
        w.prop(11).unwrap().fell.is_some(),
        "the shell fells the fence"
    );
    assert_eq!(
        book_of(&w).prop_at(&SimSnapshot::capture(&w), middle(12, 74)),
        None
    );
    let _ = PlayerId(0);
}

#[test]
fn the_order_a_right_click_gives_makes_a_rifleman_fell_a_fence() {
    let (mut w, id) = scene();
    let snap = SimSnapshot::capture(&w);
    let sel = selected(&snap, id);
    let h = hover(&w, &snap, 12, 74, FORCE);
    let command = commands::right_click(&snap, &sel, &h, FORCE).unwrap();
    w.schedule(w.tick(), LOCAL_PLAYER, command).unwrap();
    for _ in 0..400 {
        w.step();
    }
    let fence = w.prop(11).unwrap();
    assert!(fence.fell.is_some(), "{fence:?}");
    // The order ended with the prop.
    assert_eq!(w.order_of(id), Some(Order::Idle));
}

/// A kind used up by its charge never fires at a point: no force fire cursor, no order from the click, and the world
/// refuses the order on a prop.
#[test]
fn a_demolition_team_has_no_force_fire_on_a_prop() {
    let (mut w, id) = scene_with("demolition_team");
    let snap = SimSnapshot::capture(&w);
    let sel = selected(&snap, id);
    let h = hover(&w, &snap, 12, 74, FORCE);
    assert_eq!(h.prop, Some(11));
    assert!(!matches!(
        cursor::cursor_context(&snap, &sel, &h, FORCE),
        CursorKind::ForceFire | CursorKind::ForceFireProp
    ));
    assert!(!matches!(
        commands::right_click(&snap, &sel, &h, FORCE),
        Some(Command::Order {
            order: Order::AttackProp { .. } | Order::AttackGround(_),
            ..
        })
    ));
    let before = w.order_of(id);
    let order = Command::Order {
        ids: vec![id],
        order: Order::AttackProp {
            index: 11,
            at: Vec2::ZERO,
            edge: sf_math::Fx::ZERO,
        },
        queued: false,
    };
    w.schedule(w.tick(), LOCAL_PLAYER, order).unwrap();
    assert_eq!(w.step().commands_ignored, 1);
    assert_eq!(w.order_of(id), before);
}
