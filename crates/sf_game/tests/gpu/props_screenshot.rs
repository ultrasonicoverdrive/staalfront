//! Map props (WP11.14i) through the real renderer on a software adapter (Mesa lavapipe / DX12 WARP): the demo
//! match `props_demo` at its start (the forest, hedge row and houses near the base are drawn, the trees on the
//! far side of the map, under shroud, are not) and the scenario `props_shelling` (two siege guns shell units among
//! trees, a house and a hedge: the props they hurt fall and lie where they fell).
//!
//! Everything goes through the production functions the runner calls: `matchplay::with_props`,
//! `prop_events::record`, `PropBook::update`, `runner::scene_motions_with`, `fog_view::sync_terrain`. The checks
//! look at pixels (a prop changes the picture where it stands and nowhere else). No golden image (the two
//! software drivers differ a little). Set `SF_SAVE_SHOTS=<dir>` to write the images
//! (`docs/screenshots/wp11.14i/`, named with the tick).
//!
//! Adapter rules as in `build_screenshot.rs`: a software adapter is preferred; on CI (`CI` set) a missing one is a
//! failure, locally any adapter is accepted.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::fog_view::{self, GhostBook};
use sf_game::looks::Looks;
use sf_game::matchplay;
use sf_game::population::Population;
use sf_game::prop_events::{self, PropQueue};
use sf_game::prop_view::PropBook;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::runner::scene_motions_with;
use sf_game::sim_snapshot::SimSnapshot;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::{
    Blend, Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet,
    Renderer, Style, TerrainGround,
};
use sf_sim::{World, WorldConfig};

pub(super) const W: u32 = 960;
pub(super) const H: u32 = 540;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn icon_set() -> sf_render::IconAtlas {
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    assert!(atlas.warnings().is_empty(), "{:?}", atlas.warnings());
    atlas
}

pub(super) fn renderer(map: &Map) -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    println!("adapter: {}", r.adapter_summary());
    r.set_scene(&[]);
    r.set_terrain(map);
    r.set_icon_atlas(&icon_set());
    r
}

pub(super) fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

/// The pixels of `a` and `b` inside `[x0, y0, x1, y1)` that differ.
pub(super) fn changed_in(a: &Rgba8, b: &Rgba8, [x0, y0, x1, y1]: [u32; 4]) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
        .count()
}

pub(super) struct Scene {
    decals: Option<sf_game::decal_feed::DecalFeed>,
    pub(super) map: Map,
    ground: Arc<TerrainGround>,
    world: World,
    queue: PropQueue,
    book: PropBook,
    looks: Looks,
    instancer: Instancer,
    ghosts: GhostBook,
    applied: Option<u64>,
}

impl Scene {
    fn new(world: World, map: Map) -> Scene {
        let ground = Arc::new(TerrainGround::new(&map));
        let defs = UnitDefs::embedded();
        let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
        let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
        let roster = Roster::build(&defs, &base, &icon_set(), &assets(), &models_ron, true)
            .expect("the roster builds");
        assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
        let placeholders = roster.style(&base);
        let pack = roster.pack().expect("the roles use glTF models");
        let style = pack.style_after(&placeholders).unwrap();
        let set = ModelSet::from_style(&placeholders)
            .concat(&pack.set)
            .unwrap();
        let mut instancer = Instancer::new(placeholders, (map.width() as f32, map.height() as f32));
        instancer.set_style_and_models(style, set);
        instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
        let queue = PropQueue::with_table(prop_events::table_of(&world));
        Scene {
            map,
            decals: None,
            ground,
            world,
            queue,
            book: PropBook::new(),
            looks: Looks::Roster {
                roster: Box::new(roster),
                crowd: Population::new(None),
            },
            instancer,
            ghosts: GhostBook::new(),
            applied: None,
        }
    }

    /// The demo match as the game starts it.
    fn demo_match() -> Scene {
        Scene::of_match("props_demo")
    }

    /// The map of a shipped match with its props and nothing else: without vision rules everything is in sight, so a
    /// place far from the start positions can be looked at.
    pub(super) fn of_map(name: &str) -> Scene {
        let def = matchplay::load(&matchplay::file_path(Some(Path::new(name)), &assets())).unwrap();
        let map = Map::load(&matchplay::map_dir(&def, &assets())).unwrap();
        let cells = map.size_in_cells();
        let config = WorldConfig::new(def.seed).with_map_size(cells.0, cells.1);
        let world = sf_game::playfield::make_world(config, &map).unwrap();
        let mut world =
            matchplay::with_props(world, &def, &UnitDefs::embedded(), &assets()).unwrap();
        world.step();
        Scene::new(world, map)
    }

    /// A shipped match as the game starts it: every rule, the props the mission names, the starting objects.
    pub(super) fn of_match(name: &str) -> Scene {
        let defs = UnitDefs::embedded();
        let def = matchplay::load(&matchplay::file_path(Some(Path::new(name)), &assets())).unwrap();
        let map = Map::load(&matchplay::map_dir(&def, &assets())).unwrap();
        let cells = map.size_in_cells();
        let world = sf_game::playfield::make_world(
            WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
            &map,
        )
        .unwrap();
        let world = matchplay::configure(world, &def, &defs).unwrap();
        let mut world = matchplay::with_props(world, &def, &defs, &assets()).unwrap();
        matchplay::schedule(&mut world, &def, &defs).unwrap();
        world.step();
        Scene::new(world, map)
    }

    /// The shelling scenario: no vision rules, units and props in the south-east of the map m1.
    fn shelling() -> Scene {
        let path = assets().join("scenarios/props_shelling.ron");
        let world = sf_headless::scenario::Scenario::load(&path)
            .unwrap()
            .build_world()
            .unwrap();
        let map = Map::load(&assets().join("maps/m1")).unwrap();
        Scene::new(world, map)
    }

    fn run_to(&mut self, tick: u64) {
        while self.world.tick().0 < tick {
            self.world.step();
            prop_events::record(&self.world, &mut self.queue);
        }
    }

    pub(super) fn camera(&self, zoom: f64, focus: (f64, f64)) -> Camera {
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            ..CameraConfig::default()
        };
        let mut c = Camera::new(cfg, W, H);
        c.set_ground(self.ground.clone());
        c.set_zoom(zoom);
        c.set_focus(DVec2::new(focus.0 * 4.0, focus.1 * 4.0));
        c
    }

    /// One frame the way the runner makes it. `props` false leaves the props out of the motions (the same
    /// frame without them, for the comparison).
    pub(super) fn shoot(
        &mut self,
        r: &mut Renderer,
        cam: &Camera,
        props: bool,
    ) -> (Rgba8, SimSnapshot) {
        self.shoot_fx(r, cam, props, None)
    }

    /// [`Scene::shoot`] with the effects of the frame (WP11.14j): the dust and the smoke of the props, then the
    /// particles, as `Runner::build_effects` does, `dt` seconds on.
    fn shoot_fx(
        &mut self,
        r: &mut Renderer,
        cam: &Camera,
        props: bool,
        mut fx: Option<(&mut sf_game::fx::FxPlayer, f32)>,
    ) -> (Rgba8, SimSnapshot) {
        let update = self.queue.drain();
        if let Some(table) = &update.table {
            self.book.install(table);
        }
        self.book.apply(&update.events);
        let snap = SimSnapshot::capture(&self.world);
        self.book.update(&snap, &self.looks);
        self.ghosts.update(&snap, &self.looks);
        let book = props.then_some(&self.book);
        self.instancer.update_tick(
            scene_motions_with(&self.looks, &snap, &self.ghosts, book).collect::<Vec<_>>(),
        );
        fog_view::sync_terrain(r, &snap, &mut self.applied);
        let vp = cam.view_proj();
        r.set_view_proj(vp);
        let frustum = Frustum::from_view_proj(vp);
        let eye = EyeView::from_view_proj(vp, H as f32);
        let ground = &self.ground;
        self.instancer.build_frame(
            &FrameView::new(&frustum, 0.0, eye, Blend::MODELS, 1.0),
            |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
        );
        r.upload_units(&self.instancer);
        if let Some((fx, dt)) = fx.as_mut() {
            let frame = sf_game::fx::FxFrame {
                view_proj: vp,
                focal_px: eye.focal_px,
                viewport: [W as f32, H as f32],
                model_weight: 1.0,
                reference_px: 100.0,
                icon_px: 24.0,
                dt: *dt,
                alpha: 1.0,
            };
            fx.prop_effects(&mut self.book, &**ground, &frame);
            let instances = fx.frame_with(&snap, &**ground, &sf_game::fx::NoAnchors, &frame);
            r.set_effects(instances);
            let (sprites, lights) = fx.sprites_and_lights();
            r.set_sprites(sprites);
            r.set_fx_lights(lights);
        }
        if let Some(decals) = &mut self.decals {
            let now = snap.tick().0 as f64 / 20.0;
            decals.burns(self.book.take_burns(), now, &**ground);
            let live = decals.frame(&snap, &**ground, &[], 1.0, now, &|_| false, None);
            r.set_decals(live);
        }
        (r.render_to_image().expect("render"), snap)
    }
}

/// The match as the player starts it: the forest, the hedge row and the houses near the base stand on the
/// ground; the trees on the far side of the map are under shroud and are not drawn.
#[test]
fn the_demo_match_draws_the_props_in_sight_and_not_the_unexplored_ones() {
    let mut scene = Scene::demo_match();
    let mut r = renderer(&scene.map);
    // Close on the base and the forest next to it (cells 12..30, 58..78).
    let cam = scene.camera(0.45, (22.0, 66.0));
    let (with, snap) = scene.shoot(&mut r, &cam, true);
    let (without, _) = scene.shoot(&mut r, &cam, false);
    let tick = snap.tick().0;
    save(&format!("props_demo_t{tick:05}_base.png"), &with);
    save(
        &format!("props_demo_t{tick:05}_base_without_props.png"),
        &without,
    );
    let full = [0, 0, W, H];
    let drawn = changed_in(&with, &without, full);
    assert!(
        drawn > 5_000,
        "the props change {drawn} pixels of the base view"
    );
    assert!(scene.book.motions().len() > 20);
    // The whole map: the near props are there, the far trees (cells 56..61, 8..13, under shroud) are not.
    let cam = scene.camera(0.77, (48.0, 48.0));
    let (with, _) = scene.shoot(&mut r, &cam, true);
    let (without, _) = scene.shoot(&mut r, &cam, false);
    save(&format!("props_demo_t{tick:05}_whole_map.png"), &with);
    let at = |x: f32, y: f32| {
        let m = ((x + 0.5) * 4.0, (y + 0.5) * 4.0);
        let h = scene.ground.height(f64::from(m.0), f64::from(m.1)) as f32;
        sf_render::pick::project_px(
            &cam.view_proj(),
            sf_render::glam::Vec3::new(m.0, h, m.1),
            [W as f32, H as f32],
        )
        .map(|(p, _)| (p[0] as i32, p[1] as i32))
        .expect("on the screen")
    };
    let window = |(x, y): (i32, i32), half: i32| {
        [
            (x - half).max(0) as u32,
            (y - half).max(0) as u32,
            ((x + half) as u32).min(W),
            ((y + half) as u32).min(H),
        ]
    };
    let far = changed_in(&with, &without, window(at(58.0, 10.0), 14));
    assert_eq!(
        far, 0,
        "unexplored trees are not drawn ({far} pixels differ)"
    );
    let near = changed_in(&with, &without, window(at(21.0, 63.0), 22));
    assert!(
        near > 100,
        "the forest near the base is drawn ({near} pixels)"
    );
}

/// Siege guns shell units among trees and a house: after the shelling some props lie where they fell and the
/// picture of the place differs from the one before it.
#[test]
fn shelled_props_fall_and_lie_where_they_fell() {
    let mut scene = Scene::shelling();
    let mut r = renderer(&scene.map);
    let cam = scene.camera(0.2, (73.0, 83.0));
    scene.run_to(1);
    let (first, _) = scene.shoot(&mut r, &cam, true);
    save("props_shelling_t00001.png", &first);
    let mut shots = vec![first];
    for tick in [120u64, 240, 600] {
        scene.run_to(tick);
        let (img, _) = scene.shoot(&mut r, &cam, true);
        save(&format!("props_shelling_t{tick:05}.png"), &img);
        shots.push(img);
    }
    let falls: usize = (0..scene.world.prop_count() as u32)
        .filter(|&i| scene.world.prop(i).unwrap().fell.is_some())
        .count();
    assert!(falls >= 3, "{falls} props fell");
    let full = [0, 0, W, H];
    let moved = changed_in(&shots[0], &shots[3], full);
    assert!(
        moved > 2_000,
        "the place looks different after the shelling: {moved} pixels"
    );
    // The same final tick without props in the frame: the fallen ones are in the picture too.
    let (bare, _) = scene.shoot(&mut r, &cam, false);
    let lying = changed_in(&shots[3], &bare, full);
    assert!(
        lying > 1_000,
        "props, standing and fallen, are {lying} pixels of the last frame"
    );
}

/// WP11.14j: trees seen falling tip over, then lie with a puff of dust; a house hurt to the heavy stage smokes. The
/// frames go through `PropBook::update`, `FxPlayer::prop_effects` and `FxPlayer::frame_with`, the calls of the runner.
#[test]
fn trees_fall_with_dust_and_a_hurt_house_smokes() {
    use sf_game::prop_events::PropEvent;
    let mut scene = Scene::demo_match();
    let mut r = renderer(&scene.map);
    let mut fx = sf_game::fx::FxPlayer::embedded();
    let cam = scene.camera(0.2, (20.0, 62.5));
    let house_cam = scene.camera(0.2, (21.0, 77.0));
    let index_at = |scene: &Scene, x: u32, y: u32| {
        (0..scene.world.prop_count() as u32)
            .find(|&i| {
                let p = scene.world.prop(i).unwrap();
                (p.cell.x, p.cell.y) == (x, y)
            })
            .unwrap()
    };
    let trees = [(18, 60, 4u8), (20, 60, 9), (22, 61, 13)]
        .map(|(x, y, d)| (index_at(&scene, x, y), x, y, d));
    let house = index_at(&scene, 20, 76);
    let (before, _) = scene.shoot_fx(&mut r, &cam, true, Some((&mut fx, 0.05)));
    save("fall_before.png", &before);
    let start = scene.world.tick().0;
    for &(index, _, _, d) in &trees {
        scene.queue.push(PropEvent {
            tick: start,
            index,
            hp: 0,
            fell: d,
        });
    }
    let mut frames = Vec::new();
    for elapsed in [1u64, 8, 14, 20, 26, 30] {
        scene.run_to(start + elapsed);
        let (img, snap) = scene.shoot_fx(&mut r, &cam, true, Some((&mut fx, 0.05)));
        save(
            &format!("fall_t{:05}_plus{elapsed:02}.png", snap.tick().0),
            &img,
        );
        frames.push(img);
    }
    assert_eq!(scene.book.landings(), 3, "all three landed");
    assert_eq!(fx.counters().prop_dust_puffs, 6 + 6 + 6);
    // Mid-fall the picture differs from the standing one, and after the landing from the mid-fall one.
    let full = [0, 0, W, H];
    assert!(changed_in(&before, &frames[1], full) > 300, "tipping");
    assert!(changed_in(&frames[1], &frames[4], full) > 300, "lying");
    // The house is hurt to the heavy stage: smoke and fire climb from it.
    let (house_before, _) = scene.shoot_fx(&mut r, &house_cam, true, Some((&mut fx, 0.0)));
    save("house_before.png", &house_before);
    scene.queue.push(PropEvent {
        tick: scene.world.tick().0,
        index: house,
        hp: 150,
        fell: sf_game::prop_events::STANDING,
    });
    let puffs = fx.counters().prop_smoke_puffs;
    let mut last = None;
    for n in 0..40 {
        let (img, snap) = scene.shoot_fx(&mut r, &house_cam, true, Some((&mut fx, 0.1)));
        if n == 39 {
            save(&format!("house_smoke_t{:05}.png", snap.tick().0), &img);
        }
        last = Some(img);
    }
    assert!(fx.counters().prop_smoke_puffs > puffs + 20);
    assert_eq!(fx.counters().prop_smoke_sources, 1);
    // Above the house (cells 20..22, 76..78) the picture has smoke that the first frame did not.
    let cam_at = |x: f32, y: f32| {
        let m = (x * 4.0, y * 4.0);
        let h = scene.ground.height(f64::from(m.0), f64::from(m.1)) as f32;
        sf_render::pick::project_px(
            &house_cam.view_proj(),
            sf_render::glam::Vec3::new(m.0, h, m.1),
            [W as f32, H as f32],
        )
        .map(|(p, _)| (p[0] as i32, p[1] as i32))
        .expect("on the screen")
    };
    let (x, y) = cam_at(21.0, 77.0);
    let window = [
        (x - 60).max(0) as u32,
        (y - 120).max(0) as u32,
        (x + 60) as u32,
        (y + 20) as u32,
    ];
    let smoked = changed_in(&house_before, last.as_ref().unwrap(), window);
    assert!(smoked > 300, "{smoked} pixels over the house changed");
}

/// Shells land in the wood: the trees round them catch, burn and stand black (WP11.12u). The impacts go in as the
/// sim's events do; `FxPlayer` picks the heavy ones and hands them to the book. With `SF_SAVE_SHOTS`: the wood
/// unburnt, burning twice and charred, at two zooms.
#[test]
fn a_shelled_wood_catches_burns_and_stands_black() {
    use sf_game::fx::{FxPlayer, SpriteBook};
    use sf_game::fx_events::{FxEvent, FxKind, NO_SHOOTER};
    use sf_game::tree_fire::Look;
    let mut scene = Scene::demo_match();
    let mut r = renderer(&scene.map);
    let sheet = sf_render::sprite::SpriteSheet::load(&assets()).expect("the effect sprites");
    r.set_sprite_sheet(Some(&sheet)).expect("the sheet uploads");
    let defs = UnitDefs::embedded();
    let table = sf_data::sprite_table::SpriteTable::embedded();
    let mut fx = FxPlayer::embedded();
    fx.set_sprites(Some(
        SpriteBook::new(&table, &sheet.entries, &defs).expect("the sprite book"),
    ));
    let look = sf_data::decal_look::DecalLook::embedded();
    let (atlas, _) = sf_render::decal::DecalAtlas::load(&look, &assets());
    r.set_decal_atlas(&atlas).expect("the decal atlas uploads");
    scene.decals = Some(sf_game::decal_feed::DecalFeed::new(&look, &atlas));
    let near = scene.camera(0.2, (21.0, 63.0));
    let far = scene.camera(0.45, (21.0, 63.0));
    let cams = [("close", &near), ("wide", &far)];
    let take = |scene: &mut Scene, r: &mut Renderer, fx: &mut FxPlayer, name: &str| {
        cams.map(|(zoom, cam)| {
            let (img, snap) = scene.shoot_fx(r, cam, true, Some((fx, 0.05)));
            save(&format!("{name}_{zoom}_t{:05}.png", snap.tick().0), &img);
            img
        })
    };
    let green = take(&mut scene, &mut r, &mut fx, "1_unburnt");
    let start = scene.world.tick().0;
    let cannon = defs
        .weapons()
        .iter()
        .find(|w| w.id == "cannon")
        .unwrap()
        .kind;
    let impacts: Vec<FxEvent> = [
        (18, 60),
        (20, 60),
        (22, 61),
        (21, 63),
        (20, 65),
        (24, 62),
        (23, 63),
        (18, 64),
        (24, 66),
        (21, 67),
    ]
    .into_iter()
    .flat_map(|(x, y): (u32, u32)| {
        [start - 1, start].map(|tick| FxEvent {
            tick,
            kind: FxKind::Impact {
                cause: sf_sim::ImpactCause::Proximity,
                hit: true,
                splash: true,
                body: 0,
            },
            weapon: cannon,
            player: 0,
            pos: [x as f32 * 4.0 + 2.0, y as f32 * 4.0 + 2.0],
            facing: 0,
            size: 3.0,
            shooter: NO_SHOOTER,
        })
    })
    .collect();
    fx.push_events(&impacts);
    // The first frame releases the events, the next hands the book what may set a tree alight.
    scene.run_to(start + 1);
    take(&mut scene, &mut r, &mut fx, "2_hit");
    scene.run_to(start + 6);
    take(&mut scene, &mut r, &mut fx, "2_splinters");
    let burning = |scene: &Scene| {
        (0..scene.book.len() as u32)
            .filter(|&i| matches!(scene.book.fire_look(i), Look::Burning { .. }))
            .count()
    };
    let mut shots = Vec::new();
    for (at, name) in [
        (130, "3_burning_early"),
        (300, "4_burning_late"),
        (900, "5_charred"),
    ] {
        scene.run_to(start + at);
        for _ in 0..40 {
            scene.shoot_fx(&mut r, &near, true, Some((&mut fx, 0.1)));
        }
        shots.push(take(&mut scene, &mut r, &mut fx, name));
        println!(
            "{name}: {} burning, {} flames",
            burning(&scene),
            scene.book.tree_flames().count()
        );
        if at == 300 {
            assert!(burning(&scene) >= 3, "trees burn");
        }
    }
    let charred = (0..scene.book.len() as u32)
        .filter(|&i| scene.book.fire_look(i) == Look::Charred)
        .count();
    assert!(charred >= 3, "{charred} charred");
    let full = [0, 0, W, H];
    assert!(changed_in(&green[0], &shots[1][0], full) > 2000, "burning");
    assert!(changed_in(&green[0], &shots[2][0], full) > 2000, "charred");
    // A charred tree that is felled lies black: its log brings no leaf green into the picture.
    let index = (0..scene.book.len() as u32)
        .filter(|&i| scene.book.fire_look(i) == Look::Charred)
        .find(|&i| {
            let p = scene.world.prop(i).unwrap();
            p.kind == 2
        })
        .expect("a charred tree");
    let cell = scene.world.prop(index).unwrap().cell;
    let cam = scene.camera(0.15, (f64::from(cell.x), f64::from(cell.y)));
    let (standing, _) = scene.shoot(&mut r, &cam, true);
    scene.queue.push(sf_game::prop_events::PropEvent {
        tick: scene.world.tick().0,
        index,
        hp: 0,
        fell: 4,
    });
    let start = scene.world.tick().0;
    let mut lying = standing.clone();
    for elapsed in [1u64, 10, 20, 30, 40] {
        scene.run_to(start + elapsed);
        lying = scene.shoot(&mut r, &cam, true).0;
    }
    save("6_charred_fallen.png", &lying);
    let leafy = |img: &Rgba8| {
        img.pixels
            .chunks_exact(4)
            .filter(|p| {
                let [r, g] = [u32::from(p[0]), u32::from(p[1])];
                g > 30 && g > r + 12
            })
            .count()
    };
    let (before, after) = (leafy(&standing), leafy(&lying));
    println!("6_charred_fallen: tree {index}, leaf green {before} -> {after}");
    assert!(changed_in(&standing, &lying, full) > 300, "it fell");
    assert!(after < before + 1000, "a green log: {before} -> {after}");
}
