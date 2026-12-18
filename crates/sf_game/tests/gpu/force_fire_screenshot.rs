//! WP11.14k: force fire in the picture, through the real renderer on a software adapter. The match `m1_props`, a siege
//! gun and a rifleman of the local player ordered by the game's own functions (`Hover::look_up_prop`,
//! `cursor::cursor_context`, `commands::right_click`, ctrl held): the gun at a hedge, the rifleman at a fence, then
//! the gun at bare ground. Each frame is made the way the runner makes it: the prop queue and `PropBook` (the fall
//! animation, WP11.14j), the effects queue (`fx_events::record`) and `FxPlayer` (muzzle flash, shell, impact, landing
//! dust). The world is run twice, alike: once to find the ticks of the first shots, the first impact and the falls
//! (read from the sim's own report), once to take the pictures at those ticks. Set `SF_SAVE_SHOTS=<dir>` to write them
//! (the ones in `docs/screenshots/11.14k/` were made so, with the tick in the name).
//!
//! No golden image. The checks: the frames of a shot and an impact carry effect instances, the picture changes where
//! a prop fell, and the ground order leaves the props where they are.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::commands::{self, LOCAL_PLAYER};
use sf_game::cursor::{self, CursorKind, Hover, Modifiers};
use sf_game::fog_view::{self, GhostBook};
use sf_game::fx::{FxFrame, FxPlayer, NoAnchors};
use sf_game::fx_events::{FxEvent, FxKind, record};
use sf_game::looks::Looks;
use sf_game::population::Population;
use sf_game::prop_events::{self, PropQueue};
use sf_game::prop_view::PropBook;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::runner::scene_motions_with;
use sf_game::selection::Selection;
use sf_game::sim_snapshot::SimSnapshot;
use sf_game::{bench_scene, matchplay, playfield};
use sf_math::Vec2;
use sf_math::render_bridge::vec2_cells_to_metres;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::pick::project_px;
use sf_render::{
    Blend, Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet,
    Renderer, Style, TerrainGround,
};
use sf_sim::{Command, EntityId, Kind, World};

const W: u32 = 960;
const H: u32 = 540;
const FORCE: Modifiers = Modifiers {
    queue: false,
    attack_move: false,
    force_fire: true,
};
/// The hedge the gun is ordered at and the fence the rifleman is ordered at (indices in `props_m1.ron`).
const HEDGE: u32 = 7;
const FENCE: u32 = 11;
/// The pine a second gun is ordered at.
const TREE: u32 = 3;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        image::write_png(&PathBuf::from(dir).join(name), img).expect("save shot");
    }
}

fn mid(x: i32, y: i32) -> Vec2 {
    Vec2::new(
        sf_math::Fx::from_int(x) + sf_math::Fx::HALF,
        sf_math::Fx::from_int(y) + sf_math::Fx::HALF,
    )
}

/// What the first pass found out, in ticks.
#[derive(Default, Debug)]
struct Marks {
    gun_fire: Option<u64>,
    gun_impact: Option<u64>,
    rifle_fire: Option<u64>,
    hedge_fell: Option<u64>,
    fence_fell: Option<u64>,
    tree_fire: Option<u64>,
    tree_fell: Option<u64>,
}

struct Scene {
    ground: Arc<TerrainGround>,
    map: Map,
    world: World,
    queue: PropQueue,
    book: PropBook,
    looks: Looks,
    ghosts: GhostBook,
    fx: FxPlayer,
    instancer: Instancer,
    cam: Camera,
    ids: Vec<EntityId>,
    applied: Option<u64>,
    /// Effect instances the last frame carried.
    instances: usize,
    marks: Marks,
}

impl Scene {
    fn new() -> Self {
        let assets = assets();
        let defs = UnitDefs::embedded();
        let def =
            matchplay::load(&matchplay::file_path(Some(Path::new("m1_props")), &assets)).unwrap();
        let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
        let cells = map.size_in_cells();
        let world = playfield::make_world(bench_scene::world_config(cells), &map).unwrap();
        let world = matchplay::configure(world, &def, &defs).unwrap();
        let mut world = matchplay::with_props(world, &def, &defs, &assets).unwrap();
        matchplay::schedule(&mut world, &def, &defs).unwrap();
        world.step();
        let mut ids = Vec::new();
        for (role, x, y) in [
            ("siege_artillery", 10, 70),
            ("rifleman", 12, 72),
            ("siege_artillery", 9, 71),
        ] {
            let before: Vec<EntityId> = world.snapshot().iter().map(|v| v.id).collect();
            let spawn = Command::SpawnUnit {
                kind: Kind(defs.kind_of(role).unwrap()),
                pos: mid(x, y),
                owner: LOCAL_PLAYER,
            };
            world.schedule(world.tick(), LOCAL_PLAYER, spawn).unwrap();
            world.step();
            ids.push(
                world
                    .snapshot()
                    .iter()
                    .map(|v| v.id)
                    .find(|id| !before.contains(id))
                    .unwrap(),
            );
        }
        let ground = Arc::new(TerrainGround::new(&map));
        let models_ron = std::fs::read_to_string(assets.join(MODELS_FILE)).unwrap();
        let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
        let atlas = sf_render::IconAtlas::load(&assets.join("icons"));
        let roster = Roster::build(&defs, &base, &atlas, &assets, &models_ron, true).unwrap();
        let placeholders = roster.style(&base);
        let pack = roster.pack().expect("glTF models");
        let style = pack.style_after(&placeholders).unwrap();
        let set = ModelSet::from_style(&placeholders)
            .concat(&pack.set)
            .unwrap();
        let mut instancer = Instancer::new(placeholders, (map.width() as f32, map.height() as f32));
        instancer.set_style_and_models(style, set);
        instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
        let looks = Looks::Roster {
            roster: Box::new(roster),
            crowd: Population::new(None),
        };
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, W, H);
        cam.set_ground(ground.clone());
        cam.set_zoom(0.3);
        let focus = vec2_cells_to_metres(Vec2::from_ints(10, 72));
        cam.set_focus(DVec2::new(f64::from(focus[0]), f64::from(focus[1])));
        let queue = PropQueue::with_table(prop_events::table_of(&world));
        Scene {
            ground,
            map,
            world,
            queue,
            book: PropBook::new(),
            looks,
            ghosts: GhostBook::new(),
            fx: FxPlayer::embedded(),
            instancer,
            cam,
            ids,
            applied: None,
            instances: 0,
            marks: Marks::default(),
        }
    }

    fn renderer(&self) -> Renderer {
        let mut r = Renderer::headless(W, H, &GpuOptions::software())
            .or_else(|e| {
                if std::env::var_os("CI").is_some() {
                    return Err(e);
                }
                Renderer::headless(W, H, &GpuOptions::test_hardware())
            })
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_terrain(&self.map);
        let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
        r.set_icon_atlas(&atlas);
        r
    }

    /// The prop book as the game keeps it, from the world's table now (for the cursor).
    fn book_now(&self) -> PropBook {
        let mut book = PropBook::new();
        book.install(&prop_events::table_of(&self.world));
        book
    }

    /// Ctrl and a right-click at the cell `(x, y)` for the unit `who`: what the game does, from the hover on.
    fn force(&mut self, who: usize, x: i32, y: i32) -> CursorKind {
        let snap = SimSnapshot::capture(&self.world);
        let mut sel = Selection::new(LOCAL_PLAYER);
        sel.drag(&snap, &[self.ids[who]], false);
        let mut hover = Hover {
            point: Some(mid(x, y)),
            ..Hover::default()
        };
        hover.look_up_prop(&snap, &self.book_now(), FORCE);
        let kind = cursor::cursor_context(&snap, &sel, &hover, FORCE);
        let command = commands::right_click(&snap, &sel, &hover, FORCE).expect("an order");
        self.world
            .schedule(self.world.tick(), LOCAL_PLAYER, command)
            .unwrap();
        kind
    }

    /// One tick, as the sim thread reports it to the picture, and the frame of the picture's own state (the book,
    /// the effects). With a renderer the frame is drawn too.
    fn advance(&mut self, r: Option<&mut Renderer>) -> Option<Rgba8> {
        self.world.step();
        prop_events::record(&self.world, &mut self.queue);
        let mut events: Vec<FxEvent> = Vec::new();
        record(&self.world, &mut events);
        self.fx.push_events(&events);
        let tick = self.world.tick().0;
        let gun = self.ids[0].index();
        let rifle = self.ids[1].index();
        let tree_gun = self.ids[2].index();
        let hedge_at = vec2_cells_to_metres(mid(8, 74));
        for e in &events {
            match e.kind {
                FxKind::Fire { .. } if e.shooter == gun => {
                    self.marks.gun_fire.get_or_insert(tick);
                }
                FxKind::Fire { .. } if e.shooter == tree_gun => {
                    self.marks.tree_fire.get_or_insert(tick);
                }
                FxKind::Fire { .. } if e.shooter == rifle => {
                    self.marks.rifle_fire.get_or_insert(tick);
                }
                FxKind::Impact { .. }
                    if self.marks.gun_fire.is_some()
                        && (e.pos[0] - hedge_at[0]).hypot(e.pos[1] - hedge_at[1]) < 6.0 =>
                {
                    self.marks.gun_impact.get_or_insert(tick);
                }
                _ => {}
            }
        }
        if self.world.prop(HEDGE).is_some_and(|p| p.fell.is_some()) {
            self.marks.hedge_fell.get_or_insert(tick);
        }
        if self.world.prop(FENCE).is_some_and(|p| p.fell.is_some()) {
            self.marks.fence_fell.get_or_insert(tick);
        }
        if self.world.prop(TREE).is_some_and(|p| p.fell.is_some()) {
            self.marks.tree_fell.get_or_insert(tick);
        }
        let update = self.queue.drain();
        if let Some(table) = &update.table {
            self.book.install(table);
        }
        self.book.apply(&update.events);
        let snap = SimSnapshot::capture(&self.world);
        self.book.update(&snap, &self.looks);
        self.ghosts.update(&snap, &self.looks);
        let vp = self.cam.view_proj();
        let eye = EyeView::from_view_proj(vp, H as f32);
        let frame = FxFrame {
            view_proj: vp,
            focal_px: eye.focal_px,
            viewport: [W as f32, H as f32],
            model_weight: 1.0,
            reference_px: 100.0,
            icon_px: 24.0,
            dt: 0.05,
            alpha: 1.0,
        };
        self.fx.prop_effects(&mut self.book, &*self.ground, &frame);
        let instances = self
            .fx
            .frame_with(&snap, &*self.ground, &NoAnchors, &frame)
            .to_vec();
        self.instances = instances.len();
        let r = r?;
        self.instancer.update_tick(
            scene_motions_with(&self.looks, &snap, &self.ghosts, Some(&self.book))
                .collect::<Vec<_>>(),
        );
        fog_view::sync_terrain(r, &snap, &mut self.applied);
        r.set_view_proj(vp);
        let frustum = Frustum::from_view_proj(vp);
        let ground = &self.ground;
        self.instancer.build_frame(
            &FrameView::new(&frustum, 0.0, eye, Blend::MODELS, 1.0),
            |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
        );
        r.upload_units(&self.instancer);
        r.set_effects(&instances);
        Some(r.render_to_image().expect("render"))
    }

    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.advance(None);
        }
    }

    fn screen(&self, at: Vec2) -> [f32; 2] {
        let [x, z] = vec2_cells_to_metres(at);
        let y = self.ground.height(f64::from(x), f64::from(z)) as f32;
        project_px(
            &self.cam.view_proj(),
            [x, y, z].into(),
            [W as f32, H as f32],
        )
        .expect("in front of the camera")
        .0
    }
}

fn changed(a: &Rgba8, b: &Rgba8, at: [f32; 2], half: f32) -> usize {
    let (x0, y0) = (
        (at[0] - half).max(0.0) as u32,
        (at[1] - half).max(0.0) as u32,
    );
    let (x1, y1) = (
        ((at[0] + half) as u32).min(W - 1),
        ((at[1] + half) as u32).min(H - 1),
    );
    let mut n = 0;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            let d: i32 = (0..3)
                .map(|i| (i32::from(p[i]) - i32::from(q[i])).abs())
                .sum();
            n += usize::from(d > 24);
        }
    }
    n
}

/// The two orders of the test, as the game gives them: the gun at the hedge, the rifleman at the fence.
fn give_orders(scene: &mut Scene) {
    assert_eq!(scene.force(0, 8, 74), CursorKind::ForceFireProp);
    assert_eq!(scene.force(1, 12, 74), CursorKind::ForceFireProp);
    assert_eq!(scene.force(2, 7, 66), CursorKind::ForceFireProp);
}

#[test]
fn force_fire_is_seen_firing_hitting_and_felling_and_the_ground_order_spares_the_props() {
    // Pass 1: find the ticks, from the sim's own report, without drawing.
    let mut scan = Scene::new();
    scan.advance(None); // the pass below draws a "before" frame first, so the runs are alike
    give_orders(&mut scan);
    scan.run(500);
    let marks = std::mem::take(&mut scan.marks);
    println!("marks: {marks:?}");
    let (gun_fire, impact, rifle_fire) = (
        marks.gun_fire.expect("the gun fired"),
        marks.gun_impact.expect("its shell went off"),
        marks.rifle_fire.expect("the rifleman fired"),
    );
    let (hedge_fell, fence_fell) = (
        marks.hedge_fell.expect("the hedge fell"),
        marks.fence_fell.expect("the fence fell"),
    );
    let (tree_fire, tree_fell) = (
        marks.tree_fire.expect("the second gun fired"),
        marks.tree_fell.expect("the pine fell"),
    );
    assert!(impact > gun_fire, "a shell flies: {marks:?}");
    drop(scan);

    // Pass 2: the same run, drawn at those ticks.
    let mut scene = Scene::new();
    let mut r = scene.renderer();
    let t0 = scene.world.tick().0;
    let before = scene.advance(Some(&mut r)).unwrap();
    save(&format!("t{:04}_before.png", t0 + 1), &before);
    give_orders(&mut scene);
    let mut shots: BTreeMap<u64, &str> = BTreeMap::new();
    shots.insert(gun_fire, "gun_fires");
    if impact - gun_fire > 3 {
        shots.insert(gun_fire + (impact - gun_fire) / 2, "shell_in_flight");
    }
    shots.insert(impact, "shell_hits_hedge");
    shots.insert(rifle_fire, "rifleman_fires");
    shots.insert(hedge_fell + 6, "hedge_mid_fall");
    shots.insert(fence_fell + 6, "fence_mid_fall");
    shots.insert(tree_fire, "tree_gun_fires");
    shots.insert(tree_fell + 14, "tree_mid_fall");
    shots.insert(tree_fell + 60, "tree_lying");
    let mut mids: BTreeMap<&str, (Rgba8, usize)> = BTreeMap::new();
    while scene.world.tick().0 < 500 {
        let tick = scene.world.tick().0 + 1;
        match shots.get(&tick) {
            Some(&name) => {
                let img = scene.advance(Some(&mut r)).unwrap();
                save(&format!("t{tick:04}_{name}.png"), &img);
                mids.insert(name, (img, scene.instances));
            }
            None => {
                scene.advance(None);
            }
        }
    }
    let after = scene.advance(Some(&mut r)).unwrap();
    save(&format!("t{:04}_after.png", scene.world.tick().0), &after);

    // The frames of a shot and of a hit carry effects.
    for name in ["gun_fires", "shell_hits_hedge", "rifleman_fires"] {
        assert!(mids[name].1 > 0, "{name}: no effect instance in the frame");
    }
    // The picture changes where the hedge and the fence stood, between the start and the end.
    for (x, y) in [(8, 74), (12, 74)] {
        let at = scene.screen(mid(x, y));
        assert!(
            changed(&before, &after, at, 18.0) > 40,
            "nothing changed at ({x}, {y})"
        );
    }
    // The pine tips and then lies: three different pictures at its place.
    let at = scene.screen(mid(7, 66));
    assert!(
        changed(&before, &mids["tree_mid_fall"].0, at, 40.0) > 40,
        "the pine is tipping in its frame"
    );
    assert!(
        changed(&mids["tree_mid_fall"].0, &mids["tree_lying"].0, at, 40.0) > 40,
        "and lies later"
    );
    // And the hedge tipping differs from the hedge standing.
    let at = scene.screen(mid(8, 74));
    assert!(
        changed(&before, &mids["hedge_mid_fall"].0, at, 30.0) > 40,
        "the hedge is mid-fall in its frame"
    );
    let w = &scene.world;
    assert!(w.prop(HEDGE).unwrap().fell.is_some(), "the hedge fell");
    assert!(w.prop(FENCE).unwrap().fell.is_some(), "the fence fell");
    assert!(w.prop(TREE).unwrap().fell.is_some(), "the pine fell");
    for p in [9, 10, 12, 13, 4] {
        assert!(
            w.prop(p).unwrap().fell.is_none(),
            "prop {p} was not ordered at"
        );
    }

    // A ground order at bare ground (15, 66): no prop is hurt, the order stays (it never ends by itself).
    let hp: Vec<u32> = (0..26).map(|i| scene.world.prop(i).unwrap().hp).collect();
    assert_eq!(scene.force(0, 15, 66), CursorKind::ForceFire);
    scene.run(199);
    let ground_fire = scene.advance(Some(&mut r)).unwrap();
    save(
        &format!("t{:04}_ground_fire.png", scene.world.tick().0),
        &ground_fire,
    );
    let hp_after: Vec<u32> = (0..26).map(|i| scene.world.prop(i).unwrap().hp).collect();
    assert_eq!(hp, hp_after, "bare ground is no prop");
    assert!(matches!(
        scene.world.order_of(scene.ids[0]),
        Some(sf_sim::Order::AttackGround(_))
    ));
}
