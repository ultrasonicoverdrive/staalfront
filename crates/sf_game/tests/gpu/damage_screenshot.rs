//! The damage display (WP6.8) in a real fight, through the real renderer on a software adapter (Mesa
//! lavapipe / DX12 WARP): a power plant of each faction is shot by three enemy tanks until it is damaged,
//! then heavily damaged, then destroyed; the picture of each stage is the stage model the art set has,
//! with smoke at its `fx_smoke` anchor and (heavily damaged) fire at its `fx_fire` anchor, and when the
//! plant is destroyed the damage effect stops and the wreck's smoke takes over.
//!
//! Everything goes through the production functions: the sandbox world with combat, `runner::motions_of`
//! for the shapes (`Looks::shape_in_state` and `SimSnapshot::damage_stage` inside), `fx_events::record` and
//! `FxPlayer::frame_with` with the instancer's anchors for the effects. No golden image (the two software
//! drivers differ a little). Set `SF_SAVE_SHOTS=<dir>` to write the images
//! (`docs/screenshots/wp6.8/`, named with the stage and the tick).
//!
//! Adapter rules as in `build_screenshot.rs`: a software adapter is preferred; on CI (`CI` set) a missing
//! one is a failure, locally any adapter is accepted.

use std::path::PathBuf;
use std::sync::Arc;

use sf_data::damage::{Damage, EMBEDDED_DAMAGE, Stage};
use sf_data::effects::Effects;
use sf_data::map::{Map, generate::generate_cells};
use sf_data::units::UnitDefs;
use sf_game::fx::{DrawnAnchors, FxFrame, FxPlayer};
use sf_game::fx_events::{FxEvent, record};
use sf_game::looks::Looks;
use sf_game::playfield::{make_world, with_buildings, with_combat, with_movement};
use sf_game::population::Population;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::runner;
use sf_game::sandbox::{self, MERIDIAN, VEYRAN};
use sf_game::sim_snapshot::SimSnapshot;
use sf_math::Vec2;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::pick::project_px;
use sf_render::{
    Blend, Camera, CameraConfig, EffectInstance, FrameView, Frustum, GpuOptions, Ground, Instancer,
    ModelSet, Renderer, Style, TerrainGround,
};
use sf_sim::{Cell, Command, EntityId, Kind, Order, PlayerId, World, WorldConfig};

const W: u32 = 960;
const H: u32 = 540;
const CELLS: u32 = 64;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn icon_set() -> sf_render::IconAtlas {
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    assert!(atlas.warnings().is_empty(), "{:?}", atlas.warnings());
    atlas
}

fn renderer(map: &Map) -> Renderer {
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

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

/// The sandbox with combat and the real models, as the game draws it.
struct Scene {
    map: Map,
    ground: Arc<TerrainGround>,
    world: World,
    defs: UnitDefs,
    looks: Looks,
    instancer: Instancer,
    fx: FxPlayer,
    events: Vec<FxEvent>,
}

impl Scene {
    fn new() -> Self {
        let map = generate_cells(CELLS, CELLS, 1);
        let ground = Arc::new(TerrainGround::new(&map));
        let defs = UnitDefs::embedded();
        let config = WorldConfig::new(1).with_map_size(CELLS, CELLS);
        let world = make_world(config, &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        let world = with_buildings(world, &defs);
        let world = with_combat(with_movement(world, &defs), &defs);
        assert!(world.destruction_config().is_some(), "the world destroys");
        let mut world = world;
        sandbox::schedule(&mut world, &defs);
        world.step();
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
        Scene {
            map,
            ground,
            world,
            defs,
            looks: Looks::Roster {
                roster: Box::new(roster),
                crowd: Population::new(None),
            },
            instancer,
            fx: FxPlayer::embedded(),
            events: Vec::new(),
        }
    }

    /// The player as WP6.8 shipped it: structures burn with the vehicle effects and rates (the table
    /// with the structure entries pointed at the mobile ones). The baseline of "bigger than before".
    fn vehicle_fire_player(&self) -> FxPlayer {
        self.baseline_player(true)
    }

    /// The structure rates with the vehicle effects: isolates the choice of effect from the higher
    /// rates (a structure that got the vehicle effect would give exactly this light).
    fn vehicle_effect_player(&self) -> FxPlayer {
        self.baseline_player(false)
    }

    fn baseline_player(&self, vehicle_rates: bool) -> FxPlayer {
        let mut text = EMBEDDED_DAMAGE
            .replace(
                "structure_smoke_effect: \"damage_smoke_structure\"",
                "structure_smoke_effect: \"damage_smoke\"",
            )
            .replace(
                "structure_fire_effect: \"damage_fire_structure\"",
                "structure_fire_effect: \"damage_fire\"",
            );
        if vehicle_rates {
            text = text
                .replace(
                    "structure_damaged: (smoke_per_s: 5.0",
                    "structure_damaged: (smoke_per_s: 4.0",
                )
                .replace(
                    "structure_heavy: (smoke_per_s: 10.0, fire_per_s: 10.0)",
                    "structure_heavy: (smoke_per_s: 8.0, fire_per_s: 7.0)",
                );
        }
        let table = Damage::parse(&text).expect("the baseline table");
        FxPlayer::with_damage(Effects::embedded(), &self.defs, table).expect("the baseline player")
    }

    /// The flame light in each of `windows`, summed over `frames` pictures `every` ticks apart (each
    /// against a plain picture of the same tick): one frame is a single phase of the flicker, so a
    /// comparison of two fires reads several.
    fn glow_over(
        &mut self,
        r: &mut Renderer,
        cam: &Camera,
        frames: u32,
        every: u32,
        windows: &[[u32; 4]],
    ) -> Vec<usize> {
        let mut sums = vec![0; windows.len()];
        for _ in 0..frames {
            let mut last = Vec::new();
            for _ in 0..every {
                last = self.tick(cam).1;
            }
            let plain = self.shoot(r, cam, &[]);
            let shot = self.shoot(r, cam, &last);
            for (sum, w) in sums.iter_mut().zip(windows) {
                *sum += glow_pixels(&shot, &plain, *w);
            }
        }
        sums
    }

    /// [`Self::glow_over`] with the baseline player, after `ticks` ticks so that every puff is the
    /// baseline's; the real player is put back afterwards.
    fn baseline_glow_over(
        &mut self,
        r: &mut Renderer,
        cam: &Camera,
        ticks: u32,
        frames: u32,
        every: u32,
        windows: &[[u32; 4]],
    ) -> Vec<usize> {
        let baseline = self.vehicle_fire_player();
        self.glow_with(baseline, r, cam, ticks, frames, every, windows)
    }

    /// [`Self::glow_over`] with `player`, after `ticks` ticks; the real player is put back afterwards.
    #[allow(clippy::too_many_arguments)]
    fn glow_with(
        &mut self,
        player: FxPlayer,
        r: &mut Renderer,
        cam: &Camera,
        ticks: u32,
        frames: u32,
        every: u32,
        windows: &[[u32; 4]],
    ) -> Vec<usize> {
        let real = std::mem::replace(&mut self.fx, player);
        for _ in 0..ticks {
            self.tick(cam);
        }
        let sums = self.glow_over(r, cam, frames, every, windows);
        self.fx = real;
        sums
    }

    fn kind(&self, role: &str) -> Kind {
        Kind(self.defs.kind_of(role).unwrap())
    }

    fn base_of(&self, owner: u8) -> Cell {
        let anchor = self.kind("construction_center");
        self.world
            .snapshot()
            .iter()
            .find(|v| v.kind == anchor && v.owner == PlayerId(owner))
            .and_then(|v| self.world.cell_of(v.id))
            .expect("the sandbox gives every side an anchor")
    }

    fn send(&mut self, owner: u8, command: Command) {
        let tick = self.world.tick();
        self.world.schedule(tick, PlayerId(owner), command).unwrap();
    }

    /// A complete power plant of `owner` on the cell nearest to its base that the building rules allow.
    fn place_plant(&mut self, owner: u8) -> EntityId {
        let kind = self.kind("power_plant");
        let near = self.base_of(owner);
        let mut cells: Vec<Cell> = (near.y.saturating_sub(14)..=(near.y + 14).min(CELLS - 1))
            .flat_map(|y| {
                (near.x.saturating_sub(14)..=(near.x + 14).min(CELLS - 1))
                    .map(move |x| Cell::new(x, y))
            })
            .collect();
        cells.sort_by_key(|c| (c.x.abs_diff(near.x).max(c.y.abs_diff(near.y)), c.y, c.x));
        let cell = cells
            .into_iter()
            .find(|&c| self.world.check_placement(kind, c, PlayerId(owner)).is_ok())
            .expect("a place near the base");
        self.send(
            owner,
            Command::PlaceStructure {
                kind,
                cell,
                owner: PlayerId(owner),
            },
        );
        self.step();
        self.world.occupant_at(cell).expect("it was placed")
    }

    /// Three tanks of `owner` three cells east of `target`, ordered to attack it.
    fn attackers(&mut self, owner: u8, target: EntityId) -> Vec<EntityId> {
        let tank = self.kind("light_tank");
        let class = self
            .world
            .unit_table()
            .get(tank)
            .and_then(|s| s.movement_class)
            .expect("a tank has a movement class");
        // A structure has a cell of its footprint; a mobile target (the tank) falls back to the cell
        // under its position.
        let at = self.world.cell_of(target).unwrap_or_else(|| {
            let (x, y) = self
                .world
                .get(target)
                .expect("the target stands")
                .pos
                .cell();
            Cell::new(x as u32, y as u32)
        });
        // Three free, passable cells five to eight cells from the plant, two apart.
        let mut cells: Vec<Cell> = Vec::new();
        'search: for d in 5..=8u32 {
            for dy in -3..=3i32 {
                for sx in [1i32, -1] {
                    let (x, y) = (at.x as i32 + sx * d as i32, at.y as i32 + dy);
                    if x < 0 || y < 0 || x >= CELLS as i32 || y >= CELLS as i32 {
                        continue;
                    }
                    let cell = Cell::new(x as u32, y as u32);
                    if self.world.passable(class, cell)
                        && !self.world.is_occupied(cell)
                        && cells
                            .iter()
                            .all(|c| c.x.abs_diff(cell.x).max(c.y.abs_diff(cell.y)) >= 2)
                    {
                        cells.push(cell);
                        if cells.len() == 3 {
                            break 'search;
                        }
                    }
                }
            }
        }
        assert_eq!(cells.len(), 3, "room for three tanks near the plant");
        for cell in cells {
            let pos = Vec2::from_ints(cell.x as i32, cell.y as i32)
                + Vec2::new(sf_math::Fx::HALF, sf_math::Fx::HALF);
            self.send(
                owner,
                Command::SpawnUnit {
                    kind: tank,
                    pos,
                    owner: PlayerId(owner),
                },
            );
        }
        self.step();
        let ids: Vec<EntityId> = self
            .world
            .snapshot()
            .iter()
            .filter(|v| v.kind == tank && v.owner == PlayerId(owner))
            .map(|v| v.id)
            .collect();
        assert!(ids.len() >= 3, "the tanks were spawned");
        self.order(owner, &ids, Order::Attack(target));
        ids
    }

    fn order(&mut self, owner: u8, ids: &[EntityId], order: Order) {
        self.send(
            owner,
            Command::Order {
                ids: ids.to_vec(),
                order,
                queued: false,
            },
        );
    }

    /// One tick as the game lives it: the world steps, its events are recorded for the effects, the
    /// instancer takes the snapshot through the game's own function.
    fn step(&mut self) -> SimSnapshot {
        self.world.step();
        record(&self.world, &mut self.events);
        let snap = SimSnapshot::capture(&self.world);
        self.instancer
            .update_tick(runner::motions_of(&self.looks, &snap));
        snap
    }

    fn stage_of(&self, snap: &SimSnapshot, id: EntityId) -> Stage {
        snap.get(id)
            .map_or(Stage::Intact, |v| self.looks.damage_stage(snap, &v))
    }

    fn camera(&self, zoom: f64, focus: [f32; 2]) -> Camera {
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            ..CameraConfig::default()
        };
        let mut c = Camera::new(cfg, W, H);
        c.set_ground(self.ground.clone());
        c.set_zoom(zoom);
        c.set_focus(DVec2::new(f64::from(focus[0]), f64::from(focus[1])));
        c
    }

    /// What a frame of the game knows of this camera (as `Runner::build_units` takes it).
    fn zoom_of(&self, cam: &Camera) -> (Blend, FxFrame) {
        let vp = cam.view_proj();
        let eye = EyeView::from_view_proj(vp, H as f32);
        let icons = *self.instancer.icon_config();
        let distance = cam.distance() as f32;
        let blend = sf_render::CameraSettings::embedded()
            .zoom
            .blend(cam.zoom() as f32);
        let reference_px = icons.reference_px(eye.focal_px, distance);
        let frame = FxFrame {
            view_proj: vp,
            focal_px: eye.focal_px,
            viewport: [W as f32, H as f32],
            model_weight: 1.0 - blend.icon(),
            reference_px,
            icon_px: self.instancer.icon_params().size_px,
            dt: 0.05,
            alpha: 1.0,
        };
        (blend, frame)
    }

    /// The effects of the tick just stepped: the recorded events go in, the frame is made with the
    /// instancer's anchors, as `Runner::build_effects` does. Returns the frame's instances.
    fn effects(&mut self, snap: &SimSnapshot, frame: &FxFrame) -> Vec<EffectInstance> {
        self.fx.push_events(&self.events);
        self.events.clear();
        let anchors = DrawnAnchors {
            instancer: &self.instancer,
            ground: &*self.ground,
            first_wreck_slot: sf_game::looks::first_wreck_slot(snap),
        };
        self.fx
            .frame_with(snap, &*self.ground, &anchors, frame)
            .to_vec()
    }

    /// One tick: step, then the effects of that tick at the camera.
    fn tick(&mut self, cam: &Camera) -> (SimSnapshot, Vec<EffectInstance>) {
        let snap = self.step();
        let (_, frame) = self.zoom_of(cam);
        let fx = self.effects(&snap, &frame);
        (snap, fx)
    }

    fn shoot(&mut self, r: &mut Renderer, cam: &Camera, fx: &[EffectInstance]) -> Rgba8 {
        let vp = cam.view_proj();
        r.set_view_proj(vp);
        let (blend, _) = self.zoom_of(cam);
        let frustum = Frustum::from_view_proj(vp);
        let eye = EyeView::from_view_proj(vp, H as f32);
        let ground = &self.ground;
        self.instancer
            .build_frame(&FrameView::new(&frustum, 1.0, eye, blend, 1.0), |x, z| {
                ground.height(f64::from(x), f64::from(z)) as f32
            });
        r.upload_units(&self.instancer);
        r.set_effects(fx);
        r.render_to_image().expect("render")
    }

    /// The screen box of the structure and the air above it, from its footprint corners on the ground
    /// and a point `up` metres above its middle.
    fn crop(&self, cam: &Camera, id: EntityId, up: f32) -> [u32; 4] {
        let v = self.world.get(id).unwrap();
        let fp = self.world.footprint_of(id).unwrap();
        let [cx, cz] = sf_math::render_bridge::vec2_cells_to_metres(v.pos);
        let (hw, hh) = (f32::from(fp.width) * 2.0, f32::from(fp.height) * 2.0);
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        for (x, z, up) in [
            (cx - hw, cz - hh, 0.0),
            (cx + hw, cz - hh, 0.0),
            (cx - hw, cz + hh, 0.0),
            (cx + hw, cz + hh, 0.0),
            (cx, cz, up),
        ] {
            let y = self.ground.height(f64::from(x), f64::from(z)) as f32 + up;
            let p = project_px(&cam.view_proj(), [x, y, z].into(), [W as f32, H as f32])
                .expect("in front of the camera")
                .0;
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        [
            min[0].max(0.0) as u32,
            min[1].max(0.0) as u32,
            (max[0] as u32).min(W - 1),
            (max[1] as u32).min(H - 1),
        ]
    }

    /// Where the drawn model's `prefix` anchor is on the screen.
    fn anchor_px(&self, cam: &Camera, id: EntityId, prefix: &str) -> Option<[f32; 2]> {
        let ground = &self.ground;
        let p = self
            .instancer
            .anchor_world(id.index(), prefix, 0, 1.0, |x, z| {
                ground.height(f64::from(x), f64::from(z)) as f32
            })?;
        project_px(&cam.view_proj(), p.into(), [W as f32, H as f32]).map(|p| p.0)
    }
}

/// Pixels that differ visibly between the two pictures inside `rect`.
fn changed(a: &Rgba8, b: &Rgba8, rect: [u32; 4]) -> usize {
    let mut n = 0;
    for y in rect[1]..=rect[3] {
        for x in rect[0]..=rect[2] {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            let d: i32 = (0..3)
                .map(|i| (i32::from(p[i]) - i32::from(q[i])).abs())
                .sum();
            n += usize::from(d > 24);
        }
    }
    n
}

/// Pixels inside `rect` that show light from fire: `with` is clearly brighter than `without` (additive glow; over
/// a blue roof it is pink, over a red one orange, so the hue is not tested there), or `with` shows the warm
/// orange of flames where `without` does not. The second way was added in WP6.7: a flame drawn over the cream
/// half of a roof is darker than the roof and gains nothing, and where the particles wander to depends on the
/// effects of everything shot before (the sandbox's neutral gun shoots at the tanks since WP6.7), so the gain
/// alone found no fire in a picture that had some. Smoke is dark and grey (red below 200) and the roofs are red
/// (green below 80) or cream (green above 200): neither is orange.
fn glow_pixels(with: &Rgba8, without: &Rgba8, rect: [u32; 4]) -> usize {
    let orange = |p: [u8; 4]| p[0] > 200 && (80..200).contains(&p[1]) && p[2] < 130;
    let mut n = 0;
    for y in rect[1]..=rect[3] {
        for x in rect[0]..=rect[2] {
            let (p, q) = (with.pixel(x, y), without.pixel(x, y));
            let gain: i32 = (0..3).map(|i| i32::from(p[i]) - i32::from(q[i])).sum();
            n += usize::from(gain > 120 || (orange(p) && !orange(q)));
        }
    }
    n
}

fn around(p: [f32; 2], half: f32) -> [u32; 4] {
    [
        (p[0] - half).max(0.0) as u32,
        (p[1] - half).max(0.0) as u32,
        ((p[0] + half) as u32).min(W - 1),
        ((p[1] + half) as u32).min(H - 1),
    ]
}

/// Steps until `stage` is reached by `id` (or it is gone). Returns the snapshot.
fn run_to_stage(scene: &mut Scene, cam: &Camera, id: EntityId, stage: Stage) -> SimSnapshot {
    for _ in 0..4000 {
        let (snap, _) = scene.tick(cam);
        if scene.stage_of(&snap, id) >= stage || !snap.is_alive(id) {
            return snap;
        }
    }
    panic!("the plant never reached {stage:?}");
}

/// The same plant at the zoom the game starts at (`CameraConfig::default().start_zoom`, middle band):
/// the camera ticks on long enough that every puff made for the close camera has died, the stage holds,
/// and the picture is saved. Returns the pixels the effects change around the plant, the light added
/// near the fire anchor and the light the same scene gives with the vehicle fire (WP6.8 as shipped).
fn at_start_zoom(
    scene: &mut Scene,
    r: &mut Renderer,
    plant: EntityId,
    stage: Stage,
    name: &str,
) -> (usize, usize, usize, usize) {
    let v = scene.world.get(plant).unwrap();
    let focus = sf_math::render_bridge::vec2_cells_to_metres(v.pos);
    let cam = scene.camera(CameraConfig::default().start_zoom, focus);
    let (blend, frame) = scene.zoom_of(&cam);
    assert!(
        blend.model() >= 1.0 && frame.reference_px < 60.0,
        "the start zoom is the middle band, models drawn ({})",
        frame.reference_px
    );
    let mut last = Vec::new();
    // 80 ticks of 0.05 s: longer than the longest damage puff lives (3 s).
    for _ in 0..80 {
        let (snap, fx) = scene.tick(&cam);
        assert_eq!(
            scene.stage_of(&snap, plant),
            stage,
            "{name}: the stage holds"
        );
        last = fx;
    }
    let tick = scene.world.tick().0;
    let plain = scene.shoot(r, &cam, &[]);
    let shot = scene.shoot(r, &cam, &last);
    save(&format!("{name}_start_zoom_tick{tick}.png"), &shot);
    let effects = changed(&plain, &shot, scene.crop(&cam, plant, 20.0));
    let fire_at = scene
        .anchor_px(&cam, plant, "fx_fire")
        .expect("the model has fx_fire_0");
    // Summed over six frames: one frame is a single phase of the flicker (WP6.8b, 09-11-2026).
    let near = around(fire_at, 40.0);
    let glow = scene.glow_over(r, &cam, 6, 7, &[near])[0];
    let old_glow = scene.baseline_glow_over(r, &cam, 80, 6, 7, &[near])[0];
    let effect_only = scene.vehicle_effect_player();
    let rates_glow = scene.glow_with(effect_only, r, &cam, 80, 6, 7, &[near])[0];
    println!(
        "{name} at start zoom: effects {effects} px, light near the fire anchor {glow} px (vehicle fire: {old_glow} px, structure rates with the vehicle effect: {rates_glow} px)"
    );
    (effects, glow, old_glow, rates_glow)
}

#[test]
fn a_structure_shot_up_shows_its_damaged_models_smoke_and_fire() {
    let mut scene = Scene::new();
    let mut r = renderer(&scene.map);
    for (owner, enemy, faction) in [(MERIDIAN, VEYRAN, "meridian"), (VEYRAN, MERIDIAN, "veyran")] {
        let plant = scene.place_plant(owner);
        let max = scene.world.hp_of(plant).unwrap();
        assert_eq!(max, 600, "the power plant has 600 hit points");
        let v = scene.world.get(plant).unwrap();
        let [fx_m, fz_m] = sf_math::render_bridge::vec2_cells_to_metres(v.pos);
        // 0.13: the same eye distance as 0.16 before the farthest zoom grew by the margin.
        let cam = scene.camera(0.13, [fx_m, fz_m]);
        let rect = scene.crop(&cam, plant, 20.0);
        let body = scene.crop(&cam, plant, 6.0);
        let (blend, frame) = scene.zoom_of(&cam);
        assert!(
            blend.model() >= 1.0 && frame.reference_px >= 60.0,
            "close zoom"
        );

        // Intact: no smoke, no fire, the finished model.
        let (snap, fx) = scene.tick(&cam);
        assert_eq!(scene.stage_of(&snap, plant), Stage::Intact);
        assert!(fx.is_empty(), "an intact structure gives off nothing");
        let tick = scene.world.tick().0;
        let intact = scene.shoot(&mut r, &cam, &fx);
        save(
            &format!("{faction}_power_plant_intact_tick{tick}.png"),
            &intact,
        );

        // Shot to damaged, then the tanks pulled back so that it stays there while the smoke builds.
        let tanks = scene.attackers(enemy, plant);
        let snap = run_to_stage(&mut scene, &cam, plant, Stage::Damaged);
        let hp = snap.get(plant).unwrap().hp;
        assert_eq!(
            scene.stage_of(&snap, plant),
            Stage::Damaged,
            "hp {hp} of 600"
        );
        // The thresholds of damage.ron as literals: 660 thousandths of 600 is 396, 330 thousandths 198.
        assert!(
            (199..=396).contains(&hp),
            "damaged means 199..=396 of 600, hp {hp}"
        );
        let away = Order::Move(Vec2::new(
            sf_math::Fx::from_int(CELLS as i32 - 4),
            sf_math::Fx::from_int(CELLS as i32 - 4),
        ));
        scene.order(enemy, &tanks, away);
        let mut last = Vec::new();
        for _ in 0..50 {
            let (snap, fx) = scene.tick(&cam);
            assert_eq!(
                scene.stage_of(&snap, plant),
                Stage::Damaged,
                "it holds at damaged"
            );
            last = fx;
        }
        let tick = scene.world.tick().0;
        let damaged_plain = scene.shoot(&mut r, &cam, &[]);
        let damaged = scene.shoot(&mut r, &cam, &last);
        save(
            &format!("{faction}_power_plant_damaged_tick{tick}.png"),
            &damaged,
        );
        // The damaged model is a different picture of the structure, and smoke is on top of it.
        let model = changed(&intact, &damaged_plain, body);
        let smoke = changed(&damaged_plain, &damaged, rect);
        println!("{faction} damaged: model changed {model} px, smoke {smoke} px");
        assert!(
            model > 200,
            "{faction}: the damaged model differs ({model})"
        );
        assert!(smoke > 100, "{faction}: smoke is drawn ({smoke})");
        let c = scene.fx.counters();
        assert!(c.damage_puffs > 0 && c.damage_sources >= 1);
        // Set v4 structures have the anchors (a hurt tank of the sandbox smokes by the rule, so the two
        // kinds of puff are not told apart here; the pictures below are).
        assert!(
            c.damage_puffs_at_anchor > 0,
            "{faction}: puffs at the anchor"
        );
        // Smoke only: no light added to the picture.
        let glow_damaged = glow_pixels(&damaged, &damaged_plain, rect);
        // The smoke is near the anchor of the drawn damaged model.
        let at = scene
            .anchor_px(&cam, plant, "fx_smoke")
            .expect("the model has fx_smoke_0");
        assert!(changed(&damaged_plain, &damaged, around(at, 120.0)) > 50);
        // Where the player looks: the start zoom of the game.
        let (smoke, glow, _, _) = at_start_zoom(
            &mut scene,
            &mut r,
            plant,
            Stage::Damaged,
            &format!("{faction}_power_plant_damaged"),
        );
        assert!(smoke > 1000, "{faction}: smoke at the start zoom ({smoke})");
        assert!(
            glow < 20,
            "{faction}: no fire when damaged at the start zoom ({glow})"
        );

        // Shot on to heavily damaged.
        let tanks = scene.attackers(enemy, plant);
        let snap = run_to_stage(&mut scene, &cam, plant, Stage::Heavy);
        let hp = snap.get(plant).unwrap().hp;
        assert_eq!(scene.stage_of(&snap, plant), Stage::Heavy, "hp {hp} of 600");
        assert!(
            (1..=198).contains(&hp),
            "heavily damaged means 1..=198 of 600, hp {hp}"
        );
        scene.order(enemy, &tanks, away);
        let before = scene.fx.counters().damage_puffs;
        for _ in 0..50 {
            let (snap, fx) = scene.tick(&cam);
            assert_eq!(
                scene.stage_of(&snap, plant),
                Stage::Heavy,
                "it holds at heavy"
            );
            last = fx;
        }
        assert!(scene.fx.counters().damage_puffs > before);
        let tick = scene.world.tick().0;
        let heavy_plain = scene.shoot(&mut r, &cam, &[]);
        let heavy = scene.shoot(&mut r, &cam, &last);
        save(
            &format!("{faction}_power_plant_heavy_tick{tick}.png"),
            &heavy,
        );
        let model = changed(&damaged_plain, &heavy_plain, body);
        let smoke = changed(&heavy_plain, &heavy, rect);
        let fire_at = scene
            .anchor_px(&cam, plant, "fx_fire")
            .expect("the model has fx_fire_0");
        let glow = glow_pixels(&heavy, &heavy_plain, around(fire_at, 90.0));
        println!(
            "{faction} heavy: model changed {model} px, smoke and fire {smoke} px, flame px near the fire anchor {glow} (damaged: {glow_damaged})"
        );
        assert!(model > 200, "{faction}: the heavy model differs ({model})");
        assert!(smoke > 150, "{faction}: smoke and fire are drawn ({smoke})");
        assert!(glow > 100, "{faction}: fire at the fire anchor ({glow})");
        // Bigger than the vehicle fire the structure had before WP6.8b (same scene, same camera).
        // A tall window: the new flame is taller and broader than the 90 px square of the check above.
        // Only 100 px to each side: the tanks stand beside the plant, and at 200 px the fire of a burning one
        // was counted on both sides of the comparison (WP12.9-1: Veyran 39653 against 35473, without the strip
        // right of the plant 26869 against 19409). The plant's own flame stays within 60 px of the anchor
        // (Meridian, no neighbour there: the same count at every half-width from 60 to 200).
        // Summed over six frames: a single frame is one phase of the flicker (WP6.8b, 09-11-2026).
        let [_, top, _, bottom] = around(fire_at, 200.0);
        let [left, _, right, _] = around(fire_at, 100.0);
        let wide = [left, top, right, bottom];
        let glow = scene.glow_over(&mut r, &cam, 6, 7, &[wide])[0];
        let old_glow = scene.baseline_glow_over(&mut r, &cam, 80, 6, 7, &[wide])[0];
        println!(
            "{faction} heavy, close: flame light {glow} px, with the vehicle fire {old_glow} px"
        );
        // At least 1.2 times the light: the Veyran roof is bright and the additive glow saturates on it, and a
        // vehicle flame already fills much of the close picture (measured over six frames: 1.9 times Meridian,
        // 1.4 Veyran).
        assert!(
            glow * 10 > old_glow * 12,
            "{faction}: the structure fire is clearly bigger at the close camera ({glow} against {old_glow})"
        );
        assert!(
            glow_damaged < 50,
            "{faction}: damaged is smoke, no light ({glow_damaged})"
        );

        let (smoke, glow, old_glow, rates_glow) = at_start_zoom(
            &mut scene,
            &mut r,
            plant,
            Stage::Heavy,
            &format!("{faction}_power_plant_heavy"),
        );
        assert!(
            smoke > 2000,
            "{faction}: smoke and fire at the start zoom ({smoke})"
        );
        assert!(glow > 200, "{faction}: fire at the start zoom ({glow})");
        // The effect itself, not only its rates: the same rates with the vehicle effect give less light
        // (measured: 1.5 times Meridian, 1.8 Veyran; with the effects swapped 1.18).
        assert!(
            glow * 10 > rates_glow * 13,
            "{faction}: the structure effect, not only its rates, makes the fire bigger ({glow} against {rates_glow})"
        );
        assert!(
            glow * 10 > old_glow * 14,
            "{faction}: the structure fire is clearly bigger at the start zoom ({glow} against {old_glow})"
        );

        // Destroyed: the damage effect stops (the entity is gone from the snapshot) and the wreck's
        // smoke takes over.
        let tanks = scene.attackers(enemy, plant);
        let mut gone = false;
        for _ in 0..4000 {
            let (snap, _) = scene.tick(&cam);
            if !snap.is_alive(plant) {
                gone = true;
                break;
            }
        }
        assert!(gone, "it was destroyed");
        // After its death no puff may start at the plant's anchors, while the tanks may go on smoking
        // by the rule. WP11.12p round 4: counted for the plant alone (`FxPlayer::anchor_puffs_of`), as
        // another structure can be hurt too and smoke at its own anchors (measured in round 3: the Veyran
        // defence tower beside the Veyran plant, 10 puffs in these 40 ticks).
        let at_anchor = scene.fx.anchor_puffs_of(plant);
        assert!(
            at_anchor > 0,
            "{faction}: the plant smoked at its anchors while it stood"
        );
        let spawned = scene.fx.pool_stats().spawned;
        scene.order(enemy, &tanks, away);
        for _ in 0..40 {
            let (snap, _) = scene.tick(&cam);
            assert!(snap.get(plant).is_none(), "the plant stays gone");
        }
        assert_eq!(
            scene.fx.anchor_puffs_of(plant),
            at_anchor,
            "{faction}: no damage puff at the dead plant's anchors"
        );
        assert!(
            !scene.world.snapshot().wrecks().next().is_none(),
            "it left rubble"
        );
        assert!(scene.fx.pool_stats().spawned > spawned, "the rubble smokes");
        let tick = scene.world.tick().0;
        let (_, frame) = scene.zoom_of(&cam);
        let snap = SimSnapshot::capture(&scene.world);
        let fx = scene.effects(&snap, &frame);
        let rubble = scene.shoot(&mut r, &cam, &fx);
        save(
            &format!("{faction}_power_plant_destroyed_tick{tick}.png"),
            &rubble,
        );
    }
}

/// A heavily damaged tank beside a heavily damaged building at the game's start zoom (WP6.8b): the
/// building's fire is the bigger one. The tank is shot first (three enemy tanks), then the plant.
#[test]
fn a_burning_tank_burns_smaller_than_the_burning_building_beside_it() {
    let mut scene = Scene::new();
    let mut r = renderer(&scene.map);
    let (owner, enemy) = (MERIDIAN, VEYRAN);
    let plant = scene.place_plant(owner);
    // A tank of the plant's owner a few cells from it.
    let tank_kind = scene.kind("light_tank");
    let at = scene.world.cell_of(plant).unwrap();
    let class = scene
        .world
        .unit_table()
        .get(tank_kind)
        .and_then(|s| s.movement_class)
        .unwrap();
    let cell = (4..=8u32)
        .flat_map(|d| {
            [
                Cell::new(at.x + d, at.y),
                Cell::new(at.x.saturating_sub(d), at.y),
            ]
        })
        .find(|&c| scene.world.passable(class, c) && !scene.world.is_occupied(c))
        .expect("a free cell beside the plant");
    let pos = Vec2::from_ints(cell.x as i32, cell.y as i32)
        + Vec2::new(sf_math::Fx::HALF, sf_math::Fx::HALF);
    scene.send(
        owner,
        Command::SpawnUnit {
            kind: tank_kind,
            pos,
            owner: PlayerId(owner),
        },
    );
    scene.step();
    let tank = scene
        .world
        .snapshot()
        .iter()
        .find(|v| {
            v.kind == tank_kind
                && v.owner == PlayerId(owner)
                && v.pos.cell() == (cell.x as i32, cell.y as i32)
        })
        .map(|v| v.id)
        .expect("the tank was spawned");
    // It stays where it is whatever happens around it, so that it is in the picture.
    scene.order(owner, &[tank], Order::HoldPosition);
    let v = scene.world.get(plant).unwrap();
    let focus = sf_math::render_bridge::vec2_cells_to_metres(v.pos);
    let cam = scene.camera(CameraConfig::default().start_zoom, focus);
    let away = Order::Move(Vec2::new(
        sf_math::Fx::from_int(CELLS as i32 - 4),
        sf_math::Fx::from_int(CELLS as i32 - 4),
    ));
    for target in [tank, plant] {
        let attackers = scene.attackers(enemy, target);
        let snap = run_to_stage(&mut scene, &cam, target, Stage::Heavy);
        assert_eq!(scene.stage_of(&snap, target), Stage::Heavy, "{target:?}");
        scene.order(enemy, &attackers, away);
    }
    // Hold both at heavy while the old puffs die.
    let mut last = Vec::new();
    for _ in 0..80 {
        let (snap, fx) = scene.tick(&cam);
        assert_eq!(scene.stage_of(&snap, tank), Stage::Heavy, "the tank holds");
        assert_eq!(
            scene.stage_of(&snap, plant),
            Stage::Heavy,
            "the plant holds"
        );
        last = fx;
    }
    let tick = scene.world.tick().0;
    let shot = scene.shoot(&mut r, &cam, &last);
    save(
        &format!("meridian_tank_beside_power_plant_both_burning_start_zoom_tick{tick}.png"),
        &shot,
    );
    let fire_at = scene
        .anchor_px(&cam, plant, "fx_fire")
        .expect("the model has fx_fire_0");
    let tank_world = scene.world.get(tank).unwrap();
    let [tx, tz] = sf_math::render_bridge::vec2_cells_to_metres(tank_world.pos);
    let ty = scene.ground.height(f64::from(tx), f64::from(tz)) as f32 + 1.5;
    let tank_at = project_px(&cam.view_proj(), [tx, ty, tz].into(), [W as f32, H as f32])
        .expect("in front of the camera")
        .0;
    // Summed over six frames: one frame is a single phase of the flicker, and a small flame can be
    // between puffs in it (WP6.8b, 09-11-2026).
    let sums = scene.glow_over(
        &mut r,
        &cam,
        6,
        7,
        &[around(fire_at, 40.0), around(tank_at, 40.0)],
    );
    let (building, vehicle) = (sums[0], sums[1]);
    println!(
        "start zoom: flame light at the building {building} px, at the tank {vehicle} px; fire anchor {fire_at:?}, tank {tank_at:?}"
    );
    assert!(vehicle > 50, "the tank burns too ({vehicle})");
    assert!(
        building * 10 > vehicle * 14,
        "the building's fire is clearly bigger ({building} against {vehicle})"
    );
}

/// WP11.11t (improvement plan I5, the game test the engine stack's first round left): a damaged structure at the
/// top of the screen, through the game's own path (`Instancer`, `upload_units`, the damage stage model, the
/// effects with the instancer's anchors), is hazed like the ground round it (the fixed test look of the haze, WP11.18b, with a
/// pale colour of the test's own, the focus at the camera's distance as the game sets it), and its damage smoke still starts at its
/// `fx_smoke` anchor and is drawn over it.
#[test]
fn a_damaged_structure_at_the_top_of_the_screen_is_hazed_and_smokes_at_its_anchor() {
    let mut scene = Scene::new();
    let mut r = renderer(&scene.map);
    let (owner, enemy) = (MERIDIAN, VEYRAN);
    let plant = scene.place_plant(owner);
    let v = scene.world.get(plant).unwrap();
    let [px, pz] = sf_math::render_bridge::vec2_cells_to_metres(v.pos);
    let zoom = CameraConfig::default().start_zoom;
    // The focus moved towards the camera until the plant's middle is in the top fifth of the screen.
    let ground = scene.ground.clone();
    let top = |cam: &Camera| {
        let y = ground.height(f64::from(px), f64::from(pz)) as f32;
        project_px(&cam.view_proj(), [px, y, pz].into(), [W as f32, H as f32]).map(|p| p.0[1])
    };
    let cam = (0..60)
        .map(|k| scene.camera(zoom, [px, pz + k as f32 * 2.0]))
        .find(|c| top(c).is_some_and(|y| y < H as f32 * 0.2))
        .expect("a focus that puts the plant at the top of the screen");
    let tanks = scene.attackers(enemy, plant);
    run_to_stage(&mut scene, &cam, plant, Stage::Damaged);
    scene.order(
        enemy,
        &tanks,
        Order::Move(Vec2::new(
            sf_math::Fx::from_int(CELLS as i32 - 4),
            sf_math::Fx::from_int(CELLS as i32 - 4),
        )),
    );
    let mut last = Vec::new();
    for _ in 0..50 {
        let (snap, fx) = scene.tick(&cam);
        assert_eq!(scene.stage_of(&snap, plant), Stage::Damaged, "it holds");
        last = fx;
    }
    let tick = scene.world.tick().0;
    r.set_focus_distance(Some(cam.distance() as f32));
    // A pale haze of the test's own, not the shipped day colour: what is asked here is whether the haze reaches the
    // structure, and a dark haze changes too little to count (WP11.11k3a).
    r.set_haze_light(sf_data::light_look::HazeColours {
        colour: [0.30, 0.34, 0.40],
        sun_tint: [0.38, 0.35, 0.30],
    });
    let off = scene.shoot(&mut r, &cam, &[]);
    r.set_haze(Some(sf_data::haze_look::HazeLook::test_look()))
        .expect("the haze is taken");
    let on = scene.shoot(&mut r, &cam, &[]);
    let on_fx = scene.shoot(&mut r, &cam, &last);
    save(&format!("haze_power_plant_top_off_tick{tick}.png"), &off);
    save(&format!("haze_power_plant_top_on_tick{tick}.png"), &on_fx);
    let body = scene.crop(&cam, plant, 6.0);
    let area = ((body[2] - body[0] + 1) * (body[3] - body[1] + 1)) as usize;
    let hazed = changed(&off, &on, body);
    let at = scene
        .anchor_px(&cam, plant, "fx_smoke")
        .expect("the damaged model has fx_smoke_0");
    let smoke = changed(&on, &on_fx, around(at, 120.0));
    println!(
        "plant at y {:.0} of {H}: {hazed} of {area} px of its box hazed, smoke near fx_smoke {smoke} px",
        top(&cam).unwrap()
    );
    // The box is the structure and the ground round it. Measured: 8901 of 11700 (0.76; the darkest pixels change by
    // less than the 24 levels `changed` counts); with the structure drawn with the units' clear (the mutation
    // `slot.hazed = 0`) its own pixels stay as they were: see docs/rules/haze_look.md.
    assert!(
        hazed as f32 > 0.65 * area as f32,
        "the structure is not hazed: {hazed} of {area}"
    );
    assert!(smoke > 50, "the smoke at the anchor is drawn: {smoke}");
}
