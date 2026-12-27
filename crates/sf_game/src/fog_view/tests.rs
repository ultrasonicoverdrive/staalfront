//! The presentation of shroud and fog (WP8.3, WP8.4): what is drawn, iconised, picked and put on the
//! minimap; the ghosts; the effects; the bookkeeping of the fog upload. Every test goes through the
//! production functions (`runner::motions_of`, `GhostBook`, `Instancer`, `Minimap::set_fog`,
//! `FxPlayer`) on a real world with vision rules, and asserts the other way round too (a visible
//! thing is there), so a swapped test or a filter that hides everything fails.

use std::collections::BTreeSet;

use sf_data::units::UnitDefs;
use sf_math::{Fx, Vec2};
use sf_render::camera::DVec2;
use sf_render::glam::{Mat4, Vec3};
use sf_render::model::EyeView;
use sf_render::{Blend, Camera, CameraConfig, FrameView, Frustum, Instancer, PickQuery, Style};
use sf_sim::{Cell, Command, EntityId, Kind, PlayerId, World, WorldConfig};

use super::*;
use crate::commands::LOCAL_PLAYER;
use crate::looks::Looks;
use crate::population::Population;
use crate::runner::{motions_of, scene_motions};
use crate::sim_snapshot::SimSnapshot;

const ENEMY: PlayerId = PlayerId(1);
const W: u32 = 64;
const H: u32 = 48;

fn at(x: i32, y: i32) -> Vec2 {
    Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
}

fn defs() -> UnitDefs {
    UnitDefs::embedded()
}

fn kind(role: &str) -> Kind {
    Kind(defs().kind_of(role).unwrap())
}

fn world(vision: bool) -> World {
    let d = defs();
    let w = World::new(WorldConfig::new(5).with_map_size(W, H))
        .unwrap()
        .with_units(sf_bridge::unit_table(&d).unwrap())
        .unwrap();
    if vision {
        crate::playfield::with_vision(w, &d)
    } else {
        w
    }
}

fn spawn(w: &mut World, owner: PlayerId, role: &str, x: i32, y: i32) {
    let t = w.tick();
    w.schedule(
        t,
        owner,
        Command::SpawnUnit {
            kind: kind(role),
            pos: at(x, y),
            owner,
        },
    )
    .unwrap();
}

fn place(w: &mut World, owner: PlayerId, role: &str, x: u32, y: u32) {
    let t = w.tick();
    w.schedule(
        t,
        owner,
        Command::PlaceStructure {
            kind: kind(role),
            cell: Cell::new(x, y),
            owner,
        },
    )
    .unwrap();
}

fn looks() -> Looks {
    Looks::Crowd(Population::new(None))
}

/// The ids the instancer is given for `snap`.
fn motion_ids(snap: &SimSnapshot) -> BTreeSet<u32> {
    motions_of(&looks(), snap).map(|m| m.id.index()).collect()
}

fn slot_of(w: &World, x: u32, y: u32) -> u32 {
    w.occupant_at(Cell::new(x, y)).unwrap().index()
}

/// The slot of the unit of `owner` whose cell column is `x` (the field's units stand in different columns).
fn slot_at_column(snap: &SimSnapshot, owner: PlayerId, x: i32) -> u32 {
    snap.views()
        .iter()
        .find(|v| v.owner == owner && v.pos.cell().0 == x)
        .expect("a unit in that column")
        .id
        .index()
}

/// The local scout (sight 8) at (10, 10), an enemy tank beside it at (13, 10) that it sees, an enemy
/// tank at (50, 30) that it does not, and a tank of the local player at (30, 40) far from the scout.
fn field() -> (World, SimSnapshot) {
    let mut w = world(true);
    spawn(&mut w, LOCAL_PLAYER, "scout", 10, 10);
    spawn(&mut w, ENEMY, "light_tank", 13, 10);
    spawn(&mut w, ENEMY, "light_tank", 50, 30);
    spawn(&mut w, LOCAL_PLAYER, "light_tank", 30, 40);
    w.step();
    let snap = SimSnapshot::capture(&w);
    (w, snap)
}

// ---- hiding: the list the instancer gets ---------------------------------------------------------

#[test]
fn an_enemy_unit_out_of_sight_is_not_given_to_the_instancer_and_the_others_are() {
    let (_w, snap) = field();
    assert_eq!(snap.views().len(), 4);
    assert_eq!(
        snap.shown_count(),
        3,
        "the counter on the screen does not count the hidden unit"
    );
    let ids = motion_ids(&snap);
    let scout = slot_at_column(&snap, LOCAL_PLAYER, 10);
    let near = slot_at_column(&snap, ENEMY, 13);
    let far = slot_at_column(&snap, ENEMY, 50);
    let tank = slot_at_column(&snap, LOCAL_PLAYER, 30);
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(ids.contains(&scout), "the scout (own, seen)");
    assert!(ids.contains(&near), "the enemy tank in sight");
    assert!(
        !ids.contains(&far),
        "the enemy tank in the shroud is hidden"
    );
    assert!(ids.contains(&tank), "an own tank is always shown");
}

#[test]
fn own_objects_are_shown_even_when_their_own_cell_is_not_in_sight() {
    // A legacy structure never stands, so it sees nothing; it is own, so it is shown anyway, and the
    // enemy's twin in fog is not.
    let mut w = world(true);
    let t = w.tick();
    w.schedule(
        t,
        LOCAL_PLAYER,
        Command::Place {
            kind: Kind(900),
            cell: Cell::new(5, 5),
            owner: LOCAL_PLAYER,
        },
    )
    .unwrap();
    w.schedule(
        t,
        ENEMY,
        Command::Place {
            kind: Kind(901),
            cell: Cell::new(20, 20),
            owner: ENEMY,
        },
    )
    .unwrap();
    w.step();
    let snap = SimSnapshot::capture(&w);
    let (own, theirs) = (slot_of(&w, 5, 5), slot_of(&w, 20, 20));
    let ids = motion_ids(&snap);
    assert!(ids.contains(&own), "own is shown");
    assert!(!ids.contains(&theirs), "the enemy's is hidden");
}

#[test]
fn a_world_without_vision_rules_hides_nothing() {
    let mut w = world(false);
    spawn(&mut w, LOCAL_PLAYER, "scout", 10, 10);
    spawn(&mut w, ENEMY, "light_tank", 50, 30);
    spawn(&mut w, ENEMY, "rifleman", 5, 40);
    w.step();
    let snap = SimSnapshot::capture(&w);
    assert_eq!(snap.fog_version(), None);
    assert_eq!(motion_ids(&snap).len(), 3, "every view is drawn");
    assert_eq!(snap.shown_count(), 3);
    assert!((0..3).all(|i| snap.view_shown(i)));
    assert!(snap.shown_at_metres([200.0, 100.0], ENEMY));
    let mut book = GhostBook::new();
    book.update(&snap, &looks());
    assert!(book.is_empty());
    assert_eq!(book.drawn(&snap).count(), 0);
    assert_eq!(book.motions(&snap, 100).len(), 0);
    assert_eq!(map_marks(&snap, &book, 9).count(), 3);
    assert_eq!(fog_step(None, snap.fog_version()), FogStep::Keep);
}

/// The camera matrix and frustum of a view of the whole map.
fn overhead() -> (Mat4, Frustum) {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(W) * 4.0, f64::from(H) * 4.0),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, 960, 720);
    cam.set_zoom(1.0);
    cam.set_focus(DVec2::new(f64::from(W) * 2.0, f64::from(H) * 2.0));
    let vp = cam.view_proj();
    (vp, Frustum::from_view_proj(vp))
}

fn instancer() -> Instancer {
    Instancer::new(
        crate::looks::with_wreck_colour(Style::embedded().scaled(3.0)),
        (W as f32 * 4.0, H as f32 * 4.0),
    )
}

#[test]
fn the_icon_list_and_the_model_lists_leave_out_what_is_not_seen() {
    let (_w, snap) = field();
    let (vp, frustum) = overhead();
    let eye = EyeView::from_view_proj(vp, 720.0);
    let mut inst = instancer();
    inst.update_tick(motions_of(&looks(), &snap));
    let flat = |_: f32, _: f32| 0.0;
    let stats = inst.build_frame(&FrameView::new(&frustum, 0.0, eye, Blend::ICONS, 1.0), flat);
    assert_eq!(stats.icons, 3, "scout, the enemy in sight, the own tank");
    assert_eq!(inst.icon_instances().len(), 3);
    let models = inst.build_frame(
        &FrameView::new(&frustum, 0.0, eye, Blend::MODELS, 1.0),
        flat,
    );
    assert_eq!(models.models, 3);
    assert_eq!(models.visible, 3);
    // The overlay band of play: models and icons together, and still only what is seen.
    let both = inst.build_frame(
        &FrameView::new(&frustum, 0.0, eye, Blend::overlay(0.5), 1.0),
        flat,
    );
    assert_eq!((both.models, both.icons), (3, 3));
    assert_eq!(inst.icon_instances().len(), 3);
}

/// The contact shadow (WP11.7a) belongs to a unit that is drawn: the enemy in the fog has none, and the
/// ones that are seen have one right under them, from the same motions the game draws.
#[test]
fn a_unit_the_player_does_not_see_has_no_shadow() {
    let (_w, snap) = field();
    let (_vp, frustum) = overhead();
    let mut inst = instancer();
    inst.update_tick(motions_of(&looks(), &snap));
    let stats = inst.build_frame(&FrameView::models_only(&frustum, 0.0), |_, _| 0.0);
    assert_eq!(stats.models, 3, "scout, the enemy in sight, the own tank");
    assert_eq!(stats.shadows, 3);
    let mut at: Vec<[f32; 2]> = inst
        .shadow_instances()
        .iter()
        .map(|s| [s.centre[0], s.centre[2]])
        .collect();
    // Where the motions of the seen units stand, in metres; the hidden one's cell is not among them.
    let mut want: Vec<[f32; 2]> = snap
        .views()
        .iter()
        .enumerate()
        .filter(|&(i, _)| snap.view_shown(i))
        .map(|(_, v)| {
            let m = crate::runner::motion_of(&looks(), &snap, v);
            m.at(0.0).0
        })
        .collect();
    let key = |p: &[f32; 2]| (p[0].to_bits(), p[1].to_bits());
    at.sort_by_key(key);
    want.sort_by_key(key);
    assert_eq!(at.len(), want.len());
    for (a, w) in at.iter().zip(&want) {
        // The ellipse is centred on the middle of the model's box, which for a model with an
        // off-centre box is not exactly the unit's point; the placeholders here are centred.
        assert!(
            (a[0] - w[0]).abs() < 1e-3 && (a[1] - w[1]).abs() < 1e-3,
            "{a:?} vs {w:?}"
        );
    }
    // With the shadows' own on/off: no more are made than there are models.
    assert_eq!(inst.shadow_instances().len(), stats.models as usize);
}

#[test]
fn picking_finds_a_seen_enemy_and_nothing_where_the_hidden_one_stands() {
    let (_w, snap) = field();
    let (vp, frustum) = overhead();
    let mut inst = instancer();
    inst.update_tick(motions_of(&looks(), &snap));
    inst.build_frame(&FrameView::models_only(&frustum, 0.0), |_, _| 0.0);
    let size = [960.0, 720.0];
    let px = |x: f32, z: f32| {
        sf_render::pick::project_px(&vp, Vec3::new(x * 4.0 + 2.0, 1.0, z * 4.0 + 2.0), size)
            .map(|(p, _)| p)
            .unwrap()
    };
    let near = inst.pick(&PickQuery::new(px(13.0, 10.0), vp, size));
    let near_slot = slot_at_column(&snap, ENEMY, 13);
    assert_eq!(
        near.map(|p| p.id.index()),
        Some(near_slot),
        "the enemy in sight"
    );
    let hidden = inst.pick(&PickQuery::new(px(50.0, 30.0), vp, size));
    assert!(hidden.is_none(), "{hidden:?}");
}

#[test]
fn selection_facts_and_the_inspected_unit_ignore_what_is_not_seen() {
    let (_w, snap) = field();
    let id_in = |x: i32| {
        snap.views()
            .iter()
            .find(|v| v.owner == ENEMY && v.pos.cell().0 == x)
            .expect("an enemy in that column")
            .id
    };
    let (near_enemy, far_enemy) = (id_in(13), id_in(50));
    assert!(crate::selection::facts(&snap, near_enemy).is_some());
    assert!(
        crate::selection::facts(&snap, far_enemy).is_none(),
        "a hidden unit has no facts: no inspect, no attack cursor"
    );
    // A click on the hidden one selects nothing.
    let mut sel = crate::selection::Selection::new(LOCAL_PLAYER);
    sel.click(&snap, Some(far_enemy), false);
    assert!(sel.inspected().is_none());
    sel.click(&snap, Some(near_enemy), false);
    assert_eq!(sel.inspected(), Some(near_enemy));
}

#[test]
fn bars_and_signs_hang_only_over_structures_the_local_player_sees() {
    // The one place the construction, storage, repair and production marks find a structure's front
    // edge: a structure out of sight has none.
    let mut w = world(true);
    spawn(&mut w, LOCAL_PLAYER, "scout", 10, 10);
    place(&mut w, ENEMY, "refinery", 14, 8);
    place(&mut w, ENEMY, "refinery", 40, 30);
    w.step();
    let snap = SimSnapshot::capture(&w);
    let (vp, _) = overhead();
    let frame = crate::placement_view::GhostFrame {
        view_proj: vp,
        viewport: [960.0, 720.0],
        ui_scale: 1.0,
    };
    let height = |_: f32, _: f32| 0.0;
    let near = w.occupant_at(Cell::new(14, 8)).unwrap();
    let far = w.occupant_at(Cell::new(40, 30)).unwrap();
    assert!(snap.seen(near) && !snap.seen(far));
    assert!(crate::construction_view::front_edge(&frame, &height, &snap, near).is_some());
    assert!(crate::construction_view::front_edge(&frame, &height, &snap, far).is_none());
}

// ---- ghosts ---------------------------------------------------------------------------------------

/// Who sees what: the scout of the local player at (10, 10) sees the enemy refinery anchored at (14, 8)
/// (3 by 4 cells), then walks off to (40, 40).
fn ghost_world() -> World {
    let mut w = world(true);
    spawn(&mut w, LOCAL_PLAYER, "scout", 10, 10);
    place(&mut w, ENEMY, "refinery", 14, 8);
    w.step();
    w
}

fn scout_id(w: &World) -> EntityId {
    w.snapshot()
        .iter()
        .find(|v| v.owner == LOCAL_PLAYER)
        .unwrap()
        .id
}

fn send_scout(w: &mut World, x: i32, y: i32) {
    let id = scout_id(w);
    let t = w.tick();
    w.schedule(
        t,
        LOCAL_PLAYER,
        Command::MoveTo {
            ids: vec![id],
            target: at(x, y),
        },
    )
    .unwrap();
}

fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step();
    }
}

#[test]
fn a_structure_seen_and_then_left_behind_becomes_a_ghost_and_is_removed_when_seen_gone() {
    let mut w = ghost_world();
    let refinery = w.occupant_at(Cell::new(14, 8)).unwrap();
    let mut book = GhostBook::new();
    let l = looks();

    // Seen: a record exists, nothing is drawn as a ghost (the real thing is drawn).
    let snap = SimSnapshot::capture(&w);
    assert!(snap.seen(refinery));
    book.update(&snap, &l);
    assert_eq!(book.len(), 1);
    assert_eq!(book.drawn(&snap).count(), 0, "it is drawn as itself");
    let g = book.get(refinery).unwrap();
    assert_eq!(g.owner, ENEMY);
    assert_eq!(g.kind, kind("refinery"));
    assert_eq!((g.anchor, g.width, g.height), (Cell::new(14, 8), 3, 4));

    // The scout leaves: the cells go to fog, the real refinery is hidden, the ghost is drawn.
    send_scout(&mut w, 40, 40);
    run(&mut w, 600);
    let snap = SimSnapshot::capture(&w);
    assert_eq!(snap.visibility(Cell::new(14, 8)), sf_sim::Visibility::Fog);
    assert!(!snap.seen(refinery));
    book.update(&snap, &l);
    let drawn: Vec<_> = book.drawn(&snap).map(|g| g.id).collect();
    assert_eq!(drawn, vec![refinery]);
    // As a model for the instancer, in the ghost colour, in a slot no entity has.
    let m = scene_motions(&l, &snap, &book).collect::<Vec<_>>();
    assert_eq!(
        m.len(),
        snap.views().len() - 1 + 1,
        "the scout and the ghost"
    );
    let ghost_motion = m.iter().find(|m| m.player == crate::looks::GHOST_COLOUR);
    let ghost_motion = ghost_motion.expect("a motion in the ghost colour");
    assert!(ghost_motion.id.index() >= crate::looks::first_wreck_slot(&snap));
    assert_eq!(ghost_motion.id.generation(), u32::MAX - 1);
    // A ghost is a structure: at the farthest zoom it is drawn at the structure scale (1.6, zoom fix
    // round 4), not at the units' 2.5, through the real instancer.
    assert!(ghost_motion.is_structure());
    assert!(
        ghost_motion.dark_windows(),
        "a remembered building is not lit"
    );
    let style = crate::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    assert_eq!(
        crate::drawn_scale_at_zoom_one(&style, *ghost_motion, W as f32 * 4.0),
        1.6
    );
    let scout = m
        .iter()
        .find(|m| m.player != crate::looks::GHOST_COLOUR)
        .unwrap();
    assert!(!scout.is_structure());
    assert_eq!(
        crate::drawn_scale_at_zoom_one(&style, *scout, W as f32 * 4.0),
        2.5
    );
    // On the minimap it is the mark of an enemy's structure at its middle, without an owner's colour.
    let ghost_marks: Vec<_> = map_marks(&snap, &book, 99)
        .filter(|m| m.owner.is_none())
        .collect();
    let [mark] = ghost_marks[..] else {
        panic!("{ghost_marks:?}");
    };
    assert_eq!((mark.kind, mark.side), (MarkKind::Structure, MarkSide::Foe));
    let (.., w0, h0) = snap_foot(&w, refinery);
    let cells = u16::from(w0) * u16::from(h0);
    let large = |cells| map_marks(&snap, &book, cells).find(|m| m.owner.is_none());
    assert_eq!(large(cells).unwrap().kind, MarkKind::LargeStructure);
    assert_eq!(large(cells + 1).unwrap().kind, MarkKind::Structure);

    // It is destroyed while nobody looks: the ghost stays, the player does not know.
    let t = w.tick();
    w.schedule(t, ENEMY, Command::Despawn { id: refinery })
        .unwrap();
    run(&mut w, 3);
    let snap = SimSnapshot::capture(&w);
    book.update(&snap, &l);
    assert_eq!(book.drawn(&snap).count(), 1, "still remembered");

    // The scout comes back and sees the empty place: the ghost goes.
    send_scout(&mut w, 11, 10);
    run(&mut w, 700);
    let snap = SimSnapshot::capture(&w);
    assert_eq!(
        snap.visibility(Cell::new(14, 8)),
        sf_sim::Visibility::Visible
    );
    book.update(&snap, &l);
    assert_eq!(book.len(), 0, "seen empty: removed");
    assert_eq!(book.drawn(&snap).count(), 0);
}

#[test]
fn a_ghost_is_not_removed_while_its_cells_are_still_fog_and_goes_back_to_the_real_thing() {
    let mut w = ghost_world();
    let refinery = w.occupant_at(Cell::new(14, 8)).unwrap();
    let mut book = GhostBook::new();
    let l = looks();
    book.update(&SimSnapshot::capture(&w), &l);
    send_scout(&mut w, 40, 40);
    run(&mut w, 600);
    let snap = SimSnapshot::capture(&w);
    book.update(&snap, &l);
    assert_eq!(book.drawn(&snap).count(), 1);
    // Many more ticks in fog: it stays.
    run(&mut w, 50);
    let snap = SimSnapshot::capture(&w);
    book.update(&snap, &l);
    assert_eq!(book.drawn(&snap).count(), 1);
    // Back in sight with the structure still standing: seen for real, no ghost drawn, record kept.
    send_scout(&mut w, 11, 10);
    run(&mut w, 700);
    let snap = SimSnapshot::capture(&w);
    assert!(snap.seen(refinery));
    book.update(&snap, &l);
    assert_eq!(book.len(), 1);
    assert_eq!(book.drawn(&snap).count(), 0);
}

#[test]
fn units_and_own_structures_leave_no_ghosts() {
    let mut w = world(true);
    spawn(&mut w, LOCAL_PLAYER, "scout", 10, 10);
    spawn(&mut w, ENEMY, "light_tank", 13, 10);
    place(&mut w, LOCAL_PLAYER, "power_plant", 8, 20);
    w.step();
    let mut book = GhostBook::new();
    book.update(&SimSnapshot::capture(&w), &looks());
    assert!(book.is_empty(), "an enemy unit and an own structure: none");
    send_scout(&mut w, 40, 40);
    run(&mut w, 600);
    let snap = SimSnapshot::capture(&w);
    book.update(&snap, &looks());
    assert!(book.is_empty());
    assert_eq!(snap.views().len(), 3);
}

#[test]
fn a_new_game_or_an_earlier_tick_clears_the_book() {
    let mut w = ghost_world();
    let mut book = GhostBook::new();
    let l = looks();
    run(&mut w, 5);
    book.update(&SimSnapshot::capture(&w), &l);
    assert_eq!(book.len(), 1);
    // A snapshot of an earlier tick (a restart) of a world where nothing is in view: the old record
    // is not visible there, so only the clear on an earlier tick can remove it.
    let earlier = SimSnapshot::capture(&world(true));
    assert!(earlier.fog_version().is_some());
    assert!(earlier.tick() < w.tick());
    book.update(&earlier, &l);
    assert!(book.is_empty(), "an earlier tick clears the ghost book");
    // The new game's own refinery, seen: one record, written after the clear.
    let mut other = ghost_world();
    run(&mut other, 0);
    book.update(&SimSnapshot::capture(&other), &l);
    assert_eq!(book.len(), 1);
    book.clear();
    assert!(book.is_empty());
    // A world that loses its vision rules (a no-fog scene) empties it too.
    book.update(&SimSnapshot::capture(&w), &l);
    assert_eq!(book.len(), 1);
    let no_rules = SimSnapshot::capture(&world(false));
    book.update(&no_rules, &l);
    assert!(book.is_empty());
}

// ---- the minimap ---------------------------------------------------------------------------------

/// The footprint of a structure as the world has it.
fn snap_foot(w: &World, id: EntityId) -> (Cell, u8, u8) {
    let snap = SimSnapshot::capture(w);
    let i = snap.views().iter().position(|v| v.id == id).unwrap();
    snap.footprint_at(i).unwrap()
}

/// Each kind has its own mark, at the unit's own cell, and the side says whose it is.
#[test]
fn a_mark_says_what_a_thing_is_and_whose() {
    let mut w = world(false);
    let want = [
        (
            "rifleman",
            5,
            LOCAL_PLAYER,
            MarkKind::Soldier,
            MarkSide::Own,
        ),
        ("light_tank", 8, ENEMY, MarkKind::Vehicle, MarkSide::Foe),
        ("gunboat", 11, ENEMY, MarkKind::Vessel, MarkSide::Foe),
        (
            "light_tank",
            14,
            PlayerId(crate::sandbox::NEUTRAL),
            MarkKind::Vehicle,
            MarkSide::Neutral,
        ),
    ];
    for (role, x, owner, ..) in want {
        let command = Command::SpawnUnit {
            kind: kind(role),
            pos: at(x, 7),
            owner,
        };
        w.schedule(w.tick(), owner, command).unwrap();
    }
    let command = Command::PlaceStructure {
        kind: kind("defence_tower"),
        cell: Cell::new(20, 7),
        owner: LOCAL_PLAYER,
    };
    w.schedule(w.tick(), LOCAL_PLAYER, command).unwrap();
    w.step();
    let snap = SimSnapshot::capture(&w);
    let mut marks: Vec<_> = map_marks(&snap, &GhostBook::new(), 9)
        .map(|m| (m.pos.cell().0, m.owner, m.kind, m.side))
        .collect();
    marks.sort_by_key(|m| m.0);
    let mut all: Vec<_> = want
        .iter()
        .map(|&(_, x, owner, kind, side)| (x, Some(owner.0), kind, side))
        .collect();
    all.push((20, Some(LOCAL_PLAYER.0), MarkKind::Structure, MarkSide::Own));
    assert_eq!(marks, all);
}

#[test]
fn the_minimap_states_follow_the_snapshot_bitsets_and_the_dots_follow_what_is_seen() {
    let (mut w, snap) = field();
    let (visible, explored) = snap.fog_words();
    let states = sf_ui::fog_states(W, H, visible, explored);
    for y in 0..H {
        for x in 0..W {
            let want = match snap.visibility(Cell::new(x, y)) {
                sf_sim::Visibility::Visible => sf_ui::VISIBLE,
                sf_sim::Visibility::Fog => sf_ui::FOG,
                sf_sim::Visibility::Shroud => sf_ui::SHROUD,
            };
            assert_eq!(states[(y * W + x) as usize], want, "cell {x},{y}");
        }
    }
    assert_eq!(
        states[(10 * W + 10) as usize],
        sf_ui::VISIBLE,
        "the scout's cell"
    );
    assert_eq!(
        states[(30 * W + 50) as usize],
        sf_ui::SHROUD,
        "the far enemy's cell"
    );
    // The dots: the three shown views, not the hidden enemy.
    let book = GhostBook::new();
    let marks: Vec<_> = map_marks(&snap, &book, 9).collect();
    assert_eq!(marks.len(), 3);
    assert!(marks.iter().all(|m| m.pos.cell() != (50, 30)));
    assert_eq!(marks.iter().filter(|m| m.owner == Some(1)).count(), 1);
    assert_eq!(marks.iter().filter(|m| m.owner == Some(0)).count(), 2);
    // And once the scout has left, the enemy in sight is gone from the dots too.
    send_scout(&mut w, 40, 40);
    run(&mut w, 600);
    let snap = SimSnapshot::capture(&w);
    let marks: Vec<_> = map_marks(&snap, &book, 9).collect();
    assert!(marks.iter().all(|m| m.owner == Some(0)), "{marks:?}");
}

// ---- when the fog is uploaded ---------------------------------------------------------------------

#[test]
fn the_fog_is_uploaded_only_when_the_version_changes_and_taken_off_without_rules() {
    assert_eq!(fog_step(None, Some(3)), FogStep::Upload(3));
    assert_eq!(fog_step(Some(3), Some(3)), FogStep::Keep);
    assert_eq!(fog_step(Some(3), Some(4)), FogStep::Upload(4));
    assert_eq!(
        fog_step(Some(4), Some(3)),
        FogStep::Upload(3),
        "any other version"
    );
    assert_eq!(fog_step(Some(3), None), FogStep::Clear);
    assert_eq!(fog_step(None, None), FogStep::Keep);
    let mut a = FogApplied {
        terrain: Some(2),
        minimap: Some(2),
    };
    a.forget();
    assert_eq!(a, FogApplied::default());
}

#[test]
fn the_snapshot_version_moves_only_when_what_is_seen_moves() {
    let (mut w, snap) = field();
    let v = snap.fog_version().unwrap();
    w.step();
    let again = SimSnapshot::capture(&w);
    assert_eq!(again.fog_version(), Some(v), "nothing moved: same picture");
    send_scout(&mut w, 40, 40);
    run(&mut w, 300);
    let moved = SimSnapshot::capture(&w);
    assert_ne!(moved.fog_version(), Some(v));
}

// ---- effects --------------------------------------------------------------------------------------

#[test]
fn an_effect_is_shown_by_the_cell_it_is_on_and_its_owner() {
    let (_w, snap) = field();
    // The scout at (10, 10) sees around it: metres 40..44. The far corner (50, 30) cells = 200 m.
    assert!(snap.shown_at_metres([42.0, 42.0], ENEMY), "a visible cell");
    assert!(
        !snap.shown_at_metres([202.0, 122.0], ENEMY),
        "a shroud cell hides an effect of the enemy"
    );
    assert!(
        snap.shown_at_metres([202.0, 122.0], LOCAL_PLAYER),
        "the local player's own effects always show"
    );
    // The cell boundaries are 4 m: the cell of metre 3.99 is 0, of 4.0 is 1.
    assert!(!snap.shown_at_metres([-0.5, 10.0], ENEMY), "off the map");
    assert!(!snap.shown_at_metres([10_000.0, 10.0], ENEMY));
    let edge = |m: f32| snap.shown_at_metres([m, 42.0], ENEMY);
    // The scout (sight 8) sees cells 2..=18 along its row; 18 -> metres 72..76, 19 -> 76..80.
    assert!(edge(75.9) && !edge(79.9), "{} {}", edge(75.9), edge(79.9));
}

fn fight_snapshot(local_involved: bool) -> SimSnapshot {
    use sf_sim::Order;
    let d = defs();
    let w = world(true);
    let mut w = crate::playfield::with_combat(w, &d);
    spawn(&mut w, LOCAL_PLAYER, "scout", 5, 5);
    let (a, b) = if local_involved {
        (LOCAL_PLAYER, ENEMY)
    } else {
        (ENEMY, PlayerId(2))
    };
    spawn(&mut w, a, "light_tank", 40, 30);
    spawn(&mut w, b, "light_tank", 44, 30);
    w.step();
    let ids: Vec<_> = w
        .snapshot()
        .iter()
        .filter(|v| v.owner == a && v.kind == kind("light_tank"))
        .map(|v| v.id)
        .collect();
    let t = w.tick();
    w.schedule(
        t,
        a,
        Command::Order {
            ids,
            order: Order::AttackMove(at(60, 30)),
            queued: false,
        },
    )
    .unwrap();
    for _ in 0..400 {
        w.step();
        if !SimSnapshot::capture(&w).projectiles().is_empty() {
            break;
        }
    }
    SimSnapshot::capture(&w)
}

#[test]
fn projectiles_in_the_shroud_are_hidden_and_the_local_players_are_not() {
    let hidden = fight_snapshot(false);
    let p = hidden
        .projectiles()
        .first()
        .copied()
        .expect("a projectile in flight");
    assert_eq!(p.player, ENEMY);
    assert!(
        !hidden.projectile_shown(&p),
        "an enemy shell far out of sight"
    );
    let mine = fight_snapshot(true);
    let p = mine
        .projectiles()
        .first()
        .copied()
        .expect("a projectile in flight");
    assert_eq!(p.player, LOCAL_PLAYER);
    assert!(mine.projectile_shown(&p), "the local player's own shell");
    // A world without vision rules shows every shell.
    assert!(SimSnapshot::capture(&world(false)).projectiles().is_empty());
}

// ---- wrecks ---------------------------------------------------------------------------------------

/// Two tanks of the other sides fight far from the local player's scout until one leaves a wreck; the
/// world as it is then.
fn world_with_a_wreck() -> World {
    use sf_sim::Order;
    let d = defs();
    let mut w = crate::playfield::with_combat(world(true), &d);
    spawn(&mut w, LOCAL_PLAYER, "scout", 5, 5);
    spawn(&mut w, ENEMY, "light_tank", 40, 30);
    spawn(&mut w, PlayerId(2), "light_tank", 44, 30);
    w.step();
    for owner in [ENEMY, PlayerId(2)] {
        let ids: Vec<_> = w
            .snapshot()
            .iter()
            .filter(|v| v.owner == owner)
            .map(|v| v.id)
            .collect();
        let t = w.tick();
        w.schedule(
            t,
            owner,
            Command::Order {
                ids,
                order: Order::AttackMove(at(42, 30)),
                queued: false,
            },
        )
        .unwrap();
    }
    for _ in 0..3000 {
        w.step();
        if w.snapshot().wrecks().next().is_some() {
            return w;
        }
    }
    panic!("no wreck within 3000 ticks");
}

#[test]
fn a_wreck_on_a_cell_out_of_sight_is_hidden_until_it_is_seen() {
    let mut w = world_with_a_wreck();
    let snap = SimSnapshot::capture(&w);
    let wreck = snap.wrecks().first().copied().expect("a wreck");
    assert_ne!(wreck.owner, LOCAL_PLAYER);
    assert!(!snap.wreck_shown(&wreck), "a wreck of the others far away");
    // The scout comes to look: the same wreck is shown.
    let (cx, cy) = wreck.pos.cell();
    spawn(&mut w, LOCAL_PLAYER, "scout", cx + 2, cy);
    w.step();
    w.step();
    let near = SimSnapshot::capture(&w);
    let same = near.wrecks().first().copied().expect("the wreck lies on");
    assert_eq!(same.pos, wreck.pos);
    assert!(near.wreck_shown(&same), "in the scout's sight");
}

// ---- cost (run with `--ignored --nocapture`; numbers in docs/rules/fog_look.md) ----------------------

/// `n` placeholder wanderers (the crowd of `wander_5000`) of the other side and `own` scouts of the
/// local player in a 256 by 256 world, with or without vision rules.
fn crowd_world(n: u32, own: u32, vision: bool) -> World {
    let d = defs();
    let w = World::new(WorldConfig::new(5).with_map_size(256, 256))
        .unwrap()
        .with_units(sf_bridge::unit_table(&d).unwrap())
        .unwrap();
    let mut w = if vision {
        crate::playfield::with_vision(w, &d)
    } else {
        w
    };
    let t = w.tick();
    for i in 0..n {
        w.schedule(
            t,
            ENEMY,
            Command::Spawn {
                kind: Kind(7),
                pos: Vec2::new(
                    Fx::from_int((i % 100) as i32 * 2 + 20) + Fx::HALF,
                    Fx::from_int((i / 100) as i32 * 2 + 20) + Fx::HALF,
                ),
                owner: ENEMY,
            },
        )
        .unwrap();
    }
    for i in 0..own {
        spawn(
            &mut w,
            LOCAL_PLAYER,
            "scout",
            20 + (i % 20) as i32 * 3,
            20 + (i / 20) as i32 * 3,
        );
    }
    w.step();
    w
}

fn median_us(mut f: impl FnMut()) -> f64 {
    let mut t: Vec<f64> = (0..21)
        .map(|_| {
            let s = std::time::Instant::now();
            f();
            s.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    t[10]
}

#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn measure_the_cost_of_hiding() {
    use crate::sim_snapshot::{Pace, Statics};
    for (label, n, own) in [
        ("200 units", 0, 200),
        ("wander_5000-sized, 5,000 views", 4900, 100),
    ] {
        let off = crowd_world(n, own, false);
        let on = crowd_world(n, own, true);
        let (so, sn) = (Statics::new(&off), Statics::new(&on));
        let mut snap_off = SimSnapshot::capture(&off);
        let mut snap_on = SimSnapshot::capture(&on);
        println!("{label}: {} views", snap_on.views().len());
        for round in 0..3 {
            let a = median_us(|| snap_off.fill(&off, &so, Pace::now()));
            let b = median_us(|| snap_on.fill(&on, &sn, Pace::now()));
            println!("  round {round}: snapshot fill  vision off {a:8.1} us   on {b:8.1} us");
        }
        let l = looks();
        for round in 0..3 {
            let mut out: Vec<sf_render::Motion> = Vec::with_capacity(6000);
            let a = median_us(|| {
                out.clear();
                out.extend(motions_of(&l, &snap_off));
                std::hint::black_box(&out);
            });
            let b = median_us(|| {
                out.clear();
                out.extend(motions_of(&l, &snap_on));
                std::hint::black_box(&out);
            });
            println!(
                "  round {round}: motions_of     vision off {a:8.1} us   on {b:8.1} us ({} of {} drawn)",
                motions_of(&l, &snap_on).count(),
                snap_on.views().len()
            );
        }
        let mut book = GhostBook::new();
        let c = median_us(|| book.update(&snap_on, &l));
        let d = median_us(|| {
            std::hint::black_box(map_marks(&snap_on, &book, 9).count());
        });
        println!("  ghost book update {c:8.1} us, map marks {d:8.1} us");
    }
}
