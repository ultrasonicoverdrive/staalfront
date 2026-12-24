//! Pictures of the whole HUD (WP11.17i) over a real match: the deck, the minimap block, the selection
//! slot and the resources plate at 1280 x 720 and 1920 x 1080 in four states (nothing selected, a
//! factory selected, units selected, a full build queue). The world is the headless scenario `match`
//! at the tick its base stands, on the shipped map with the shipped models, terrain, light, grade,
//! haze, bloom, occlusion and sun shadow, as the runner hands them to the renderer (models,
//! light and ground textures only when the pictures are saved).
//!
//! The asserts check what the pictures must show: the open middle is the world's, and the whole HUD is
//! one draw call. With `SF_SAVE_SHOTS=<dir>` the pictures are saved, and four more are made: a tooltip
//! on a waiting tile, 1366 x 768 and 2560 x 1440 at their own scale, UI scale 2, a 3440 x 1440 window and a tab with
//! more items than the deck shows (`docs/screenshots/wp11.17m-1/`).

use std::path::PathBuf;
use std::sync::Arc;

use sf_data::map::Map;
use sf_data::sidebar_look::SidebarLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::fog_view::GhostBook;
use sf_game::hud::{Hud, HudStats};
use sf_game::hud_mounts::{self, GroupCell};
use sf_game::light_state::LightState;
use sf_game::looks::Looks;
use sf_game::population::Population;
use sf_game::production_view;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::sidebar::{self, Catalog, PowerReading, Situation, Tab, Waiting};
use sf_game::sidebar_layout;
use sf_game::sim_snapshot::SimSnapshot;
use sf_headless::scenario::Scenario;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::{
    Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, IconAtlas, Instancer, ModelSet,
    Renderer, Style, TerrainGround,
};
use sf_sim::{Cell, EntityId, FactoryStatus, FactoryView, Kind, PlayerId, QueueItem, World};
use sf_ui::{Sign, UiInput};

const P0: PlayerId = PlayerId(0);
/// The tick the player's base, its harvester and its first units stand (`match_screenshot`).
const TICK: u64 = 2300;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// Whether this run makes the pictures that are kept.
fn saving() -> bool {
    std::env::var_os("SF_SAVE_SHOTS").is_some()
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

/// What the player has selected and what the deck shows.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum State {
    Nothing,
    Factory,
    /// A group of the player's mobile units of at least two kinds.
    Units,
    /// One unit.
    OneUnit,
    /// The barracks with nothing queued.
    IdleFactory,
    /// An enemy's rifleman, inspected.
    Enemy,
    FullQueue,
    /// [`State::FullQueue`] with the pointer on a tile that waits for credits.
    Tooltip,
    /// More items than the deck shows, one row scrolled.
    LongTab,
}

/// The vehicle factory's full queue of the pictures, waiting for credits.
fn full_queue_view(scene: &Scene) -> Option<FactoryView> {
    let kind = |id: &str| Kind(scene.defs.kind_of(id).unwrap());
    let queue = [
        "light_tank",
        "light_tank",
        "light_tank",
        "harvester",
        "light_tank",
    ];
    Some(FactoryView {
        queue: queue
            .map(|id| QueueItem {
                kind: kind(id),
                free: false,
            })
            .to_vec(),
        front_permille: 400,
        front_ticks: 80,
        status: FactoryStatus::WaitingForMoney,
        rally: Some(Cell::new(34, 60)),
        repeat: false,
        front_paid: 320,
    })
}

struct Scene {
    map: Map,
    ground: Arc<TerrainGround>,
    world: World,
    instancer: Instancer,
    icons: IconAtlas,
    light: LightState,
    defs: UnitDefs,
    catalog: Catalog,
    look: SidebarLook,
    /// The side whose build list, pictures and frame the HUD shows.
    side: Faction,
}

/// The build list of `side`.
fn catalog_of(defs: &UnitDefs, side: Faction, look: &SidebarLook) -> Catalog {
    Catalog::build(defs, side, look, sf_game::playfield::shipped_build_speed())
}

/// Control groups as a player in the middle of a match has them.
fn some_groups() -> hud_mounts::GroupCells {
    let of = |count, sign| GroupCell {
        count,
        sign: Some(sign),
    };
    let mut cells = hud_mounts::GroupCells::default();
    cells[0] = of(12, Sign::Soldier);
    cells[1] = of(5, Sign::Vehicle);
    cells[2] = of(2, Sign::Vehicle);
    cells[4] = of(3, Sign::Vessel);
    cells[8] = of(1, Sign::Structure);
    cells
}

impl Scene {
    fn new(side: Faction) -> Scene {
        if saving() {
            // The material as it is on disk, so that a tuned number needs no build.
            let text = std::fs::read_to_string(assets().join("config/hud_material.ron")).unwrap();
            sf_game::hud_material::reload(&text).expect("hud_material.ron");
        }
        let scenario = Scenario::load(&assets().join("scenarios/match.ron")).unwrap();
        let mut world = scenario.build_world().unwrap();
        while world.tick().0 < TICK {
            world.step();
        }
        let map = Map::load(&assets().join("maps/m1")).unwrap();
        let ground = Arc::new(TerrainGround::new(&map));
        let defs = UnitDefs::embedded();
        let icons = IconAtlas::load(&assets().join("icons"));
        // The glTF models only for the pictures that are kept: reading and uploading them is half a
        // minute per window on a software adapter.
        let models_ron = match saving() {
            true => std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap(),
            false => String::new(),
        };
        let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
        let roster = Roster::build(&defs, &base, &icons, &assets(), &models_ron, saving()).unwrap();
        let placeholders = roster.style(&base);
        let size = (map.width() as f32, map.height() as f32);
        let mut instancer = Instancer::new(placeholders.clone(), size);
        if let Some(pack) = roster.pack() {
            let style = pack.style_after(&placeholders).unwrap();
            let set = ModelSet::from_style(&placeholders)
                .concat(&pack.set)
                .unwrap();
            instancer.set_style_and_models(style, set);
        }
        instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
        let looks = Looks::Roster {
            roster: Box::new(roster),
            crowd: Population::new(None),
        };
        let snap = SimSnapshot::capture(&world);
        let motions: Vec<_> = sf_game::runner::motions_of(&looks, &snap).collect();
        instancer.update_tick(motions);
        let look = SidebarLook::embedded();
        let catalog = catalog_of(&defs, side, &look);
        Scene {
            map,
            ground,
            world,
            instancer,
            icons,
            light: LightState::embedded(None).unwrap(),
            defs,
            catalog,
            look,
            side,
        }
    }

    /// A renderer; for pictures that are kept with everything the runner gives it for a match
    /// (`Runner::on_start`). The asserts do not need that light, and on a software adapter it is most
    /// of the test's time, so a run that saves nothing goes without.
    fn renderer(&self, w: u32, h: u32) -> Renderer {
        let mut r = Renderer::headless(w, h, &GpuOptions::software())
            .or_else(|software_err| {
                if std::env::var_os("CI").is_some() {
                    return Err(software_err);
                }
                Renderer::headless(w, h, &GpuOptions::test_hardware())
            })
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        println!("adapter: {}", r.adapter_summary());
        r.set_scene(&[]);
        r.set_icon_atlas(&self.icons);
        if !saving() {
            r.set_terrain(&self.map);
            return r;
        }
        let looks = sf_render::terrain_look::TerrainLooks::embedded();
        if let Some(splat) = looks.splat().filter(|s| s.enabled) {
            let set = sf_render::terrain_splat::SplatSet::load(&assets(), &splat.manifest);
            r.set_terrain_splat(Some(set.expect("the splat tiles")));
            if let Some(tufts) = looks.tufts().filter(|t| t.enabled) {
                let set = sf_render::tufts::TuftSet::load(&assets(), &tufts.manifest);
                r.set_terrain_tufts(Some(set.expect("the tufts")));
            }
        }
        r.set_terrain(&self.map);
        let mut grade = sf_game::grade_state::GradeState::embedded();
        grade.choose(self.light.grade_name());
        r.set_grade(*grade.params());
        r.set_lighting(self.light.lighting());
        r.set_haze_light(self.light.haze_colours());
        r.set_bloom_light(self.light.bloom_light());
        r.set_sun_shadow(Some(self.light.sun_shadow()));
        r.set_ao(Some(sf_data::ao_look::AoLook::embedded()))
            .expect("the occlusion");
        r.set_haze(Some(sf_data::haze_look::HazeLook::embedded()))
            .expect("the haze");
        r.set_bloom(Some(sf_data::bloom_look::BloomLook::embedded()))
            .expect("the bloom");
        r
    }

    /// The player's mobile units, ascending by id.
    fn own_units(&self, snap: &SimSnapshot) -> Vec<EntityId> {
        snap.views()
            .iter()
            .filter(|v| v.owner == P0)
            .filter(|v| {
                sf_game::selection::facts(snap, v.id)
                    .is_some_and(|f| f.class == sf_sim::UnitClass::Mobile)
            })
            .map(|v| v.id)
            .collect()
    }

    /// The selection panel the game builds for `ids` ([`sf_game::selection_panel::build`]).
    fn panel(
        &self,
        snap: &SimSnapshot,
        ids: &[EntityId],
    ) -> Option<sf_game::selection_panel::Panel> {
        let mut selection = sf_game::selection::Selection::new(P0);
        for (i, &id) in ids.iter().enumerate() {
            selection.click(snap, Some(id), i > 0);
        }
        let words = &sf_game::hud_layout::shipped_look().words;
        let livery = |owner| self.livery(owner);
        let name = |k| self.catalog.name_of(k);
        sf_game::selection_panel::build(snap, &selection, words, &name, &livery)
    }

    /// The faction of `owner` and its colour as the light of the scene mutes it, as the game gives them.
    fn livery(&self, owner: PlayerId) -> Option<sf_game::selection_panel::Livery> {
        let faction = match owner == P0 {
            true => self.side,
            false => sf_game::sandbox::faction_of_owner(owner.0)?,
        };
        let colour = self.instancer.style().srgb(owner.0);
        let tint = sf_game::sidebar_pictures::tint(colour, self.light.params());
        Some(sf_game::selection_panel::Livery { faction, tint })
    }

    /// The first own entity of the role `name`.
    fn own(&self, name: &str) -> EntityId {
        let kind = Kind(self.defs.kind_of(name).unwrap());
        self.world
            .snapshot()
            .iter()
            .find(|v| v.owner == P0 && v.kind == kind)
            .unwrap_or_else(|| panic!("a {name} stands at tick {TICK}"))
            .id
    }

    fn stats(&self, snap: &SimSnapshot, state: State) -> HudStats {
        let barracks = self.own("barracks");
        let units = self.own_units(snap);
        let selected: &[EntityId] = match state {
            State::Factory | State::IdleFactory | State::FullQueue | State::Tooltip => &[barracks],
            _ => &[],
        };
        let mut sit = Situation::read(snap, P0, &self.catalog, selected);
        if state != State::Nothing {
            // The whole tech tree stands, so the tab is full.
            sit.standing = self.catalog.entries().iter().map(|e| e.kind).collect();
            sit.standing
                .push(Kind(self.defs.kind_of("construction_center").unwrap()));
            sit.standing.sort();
        }
        let power = (state != State::Nothing)
            .then(|| sidebar::power_reading(snap, P0))
            .flatten()
            .or((state == State::Units).then_some(PowerReading {
                made: 200,
                used: 140,
            }));
        let mut model = sidebar::model(
            &self.catalog,
            &sit,
            Tab::Structures,
            None,
            power,
            &self.look,
        )
        .with_tools(None);
        if matches!(state, State::FullQueue | State::Tooltip) {
            for (i, item) in model.items.iter_mut().enumerate().take(6) {
                item.progress = Some(150 * (i as u16 + 1));
                item.count = 1 + (i as u8 % 3);
            }
            model.items[1].repeating = true;
            model.items[2].waiting = Some(Waiting::Credits);
            model.waiting_words[2] = Some(self.look.words.waiting_credits.clone());
            model.items[4].low_power = true;
            model.waiting_words[4] = Some(self.look.words.low_power.clone());
            model.items[7].affordable = false;
        }
        if state == State::LongTab {
            let (items, words) = (model.items.clone(), model.waiting_words.clone());
            model.items.extend(items);
            model.waiting_words.extend(words);
            assert!(model.items.len() > 16, "{}", model.items.len());
        }
        let name = |k: Kind| self.catalog.name_of(k);
        let production = match state {
            State::Factory => production_view::panel_lines(
                "barracks",
                snap.factory_of(barracks),
                Some(("rifleman", 100, 60)),
                &name,
            ),
            State::IdleFactory => {
                production_view::panel_lines("barracks", None, Some(("rifleman", 100, 60)), &name)
            }
            State::FullQueue | State::Tooltip => {
                // A full queue of the vehicle factory, waiting for credits.
                let view = full_queue_view(self);
                let next = Some(("harvester", 1400, 300));
                production_view::panel_lines("vehicle factory", view.as_ref(), next, &name)
            }
            _ => Vec::new(),
        };
        let panel = match state {
            State::Factory => self.panel(snap, &[barracks]),
            State::Units => self.panel(snap, &units),
            State::OneUnit => self.panel(snap, &units[..1]),
            State::Enemy => {
                // No enemy is in sight at this tick, so the player's rifleman is given the other side's
                // livery and tag; that the game gives them is pinned in `trigger_tests`.
                let mut panel = self.panel(snap, &units[..1]);
                if let Some(sf_game::selection_panel::Panel::One(one)) = &mut panel {
                    one.livery = self.livery(PlayerId(1));
                    one.state = None;
                    one.other = Some(sf_game::selection_panel::Other {
                        word: sf_game::hud_layout::shipped_look().words.enemy.clone(),
                        hostile: true,
                    });
                }
                panel
            }
            State::IdleFactory => {
                let mut panel = self.panel(snap, &[barracks]);
                if let Some(sf_game::selection_panel::Panel::One(one)) = &mut panel {
                    one.queue = Some(sf_game::selection_panel::Queue::idle());
                }
                panel
            }
            State::FullQueue | State::Tooltip => {
                // The vehicle factory of the full queue is made up: the panel takes the queue from the same
                // function the game uses for a snapshot's factory.
                let kind = |id: &str| Kind(self.defs.kind_of(id).unwrap());
                let mut panel = self.panel(snap, &[barracks]);
                if let (Some(sf_game::selection_panel::Panel::One(one)), Some(view)) =
                    (&mut panel, full_queue_view(self))
                {
                    one.kind = kind("vehicle_factory");
                    one.name = name(one.kind);
                    one.health = Some((1500, 1800));
                    one.queue = Some(sf_game::selection_panel::queue_of(&view, &name));
                }
                panel
            }
            _ => None,
        };
        HudStats {
            panel,
            selected: match state {
                State::Nothing | State::LongTab | State::Enemy => 0,
                State::Units => units.len() as u32,
                _ => 1,
            },
            inspecting: state == State::Enemy,
            build_line: (state == State::FullQueue)
                .then(|| "Power plant: choose a place".to_owned()),
            production,
            sidebar: Some(model),
            mission_lines: vec!["Destroy the construction centre in the north-east".to_owned()],
            clock: Some(sf_game::match_view::clock(snap.tick().0)),
            units: Some(hud_mounts::unit_count(snap, P0)),
            alert: (state == State::FullQueue).then(|| {
                let words = &sf_game::hud_layout::shipped_look().words;
                words.alerts.harvester_attacked.clone()
            }),
            groups: Some(match state {
                State::Nothing => hud_mounts::GroupCells::default(),
                _ => some_groups(),
            }),
            ..HudStats::default()
        }
    }
}

/// One window: its renderer, its HUD and its camera.
struct Window {
    size: (u32, u32),
    scale: f64,
    r: Renderer,
    hud: Hud,
    camera: Camera,
    /// The match without a HUD over it.
    world: Rgba8,
}

impl Window {
    fn new(scene: &mut Scene, size: (u32, u32), scale: f64) -> Window {
        let mut r = scene.renderer(size.0, size.1);
        let mut hud = Hud::new(&assets());
        hud.attach(&r, &scene.map);
        let tint = sf_game::sidebar_pictures::tint(
            scene.instancer.style().srgb(P0.0),
            scene.light.params(),
        );
        assert_eq!(
            hud.set_sidebar_pictures_from(assets, scene.side, tint),
            None
        );
        let map_size = DVec2::new(f64::from(scene.map.width()), f64::from(scene.map.height()));
        let mut camera = Camera::new(
            CameraConfig {
                map_size,
                ..CameraConfig::default()
            },
            size.0,
            size.1,
        );
        camera.set_ground(scene.ground.clone());
        camera.set_zoom(0.32);
        // The player's base in the middle of the play rectangle, as a mission's camera move puts it.
        let base = DVec2::new(22.0 * 4.0, 66.0 * 4.0);
        hud.centre_camera(&mut camera, base, size, scale, true);
        let vp = camera.view_proj();
        r.set_view_proj(vp);
        r.set_focus_distance(Some(camera.distance() as f32));
        let blend = sf_render::CameraSettings::embedded()
            .zoom
            .blend(camera.zoom() as f32);
        let eye = EyeView::from_view_proj(vp, size.1 as f32);
        let ground = scene.ground.clone();
        scene.instancer.build_frame(
            &FrameView::new(&Frustum::from_view_proj(vp), 0.0, eye, blend, 1.0),
            |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
        );
        r.upload_units(&scene.instancer);
        let world = r.render_to_image().expect("render");
        Window {
            size,
            scale,
            r,
            hud,
            camera,
            world,
        }
    }

    /// The HUD of `side` over the same match.
    fn wear(&mut self, scene: &mut Scene, side: Faction) {
        scene.side = side;
        scene.catalog = catalog_of(&scene.defs, side, &scene.look);
        let colour = scene.instancer.style().srgb(P0.0);
        let tint = sf_game::sidebar_pictures::tint(colour, scene.light.params());
        assert_eq!(self.hud.set_sidebar_pictures_from(assets, side, tint), None);
    }

    /// The same frame as [`Window::shoot`] with `--no-hud` on: the picture is the world's, pixel for pixel,
    /// and the HUD has drawn nothing.
    fn shoot_hidden(&mut self, scene: &Scene, state: State, name: &str) {
        let snap = SimSnapshot::capture(&scene.world);
        let stats = scene.stats(&snap, state);
        self.hud.set_hidden(true);
        let pointer = UiInput {
            cursor: Some((self.size.0 as f32 * 0.4, self.size.1 as f32 * 0.4)),
            ..UiInput::default()
        };
        self.hud.frame_from(
            pointer,
            self.size,
            self.scale,
            &mut self.camera,
            &snap,
            &GhostBook::new(),
            stats,
            None,
        );
        let img = self.hud.draw_to_image(&mut self.r).expect("render");
        self.hud.set_hidden(false);
        save(
            &format!("hud_{name}_{}x{}.png", self.size.0, self.size.1),
            &img,
        );
        for (x, y) in [
            (10, 10),
            (self.size.0 - 10, 10),
            (100, self.size.1 - 100),
            (self.size.0 - 100, self.size.1 - 100),
        ] {
            assert_eq!(img.pixel(x, y), self.world.pixel(x, y), "{name}: {x},{y}");
        }
        assert_eq!(img, self.world, "{name}: no HUD, the world as it is");
    }

    /// The HUD in `state` over the match, checked and saved under `name`.
    fn shoot(&mut self, scene: &Scene, state: State, name: &str) -> Rgba8 {
        let snap = SimSnapshot::capture(&scene.world);
        let stats = scene.stats(&snap, state);
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let screen = sf_ui::Rect::new(0.0, 0.0, w, h);
        let deck = sidebar_layout::layout(screen, self.scale as f32, 4.0, true);
        let mut pointer = UiInput {
            cursor: Some(match state {
                State::Tooltip => deck.slot(2).center(),
                _ => (w * 0.4, h * 0.4),
            }),
            ..UiInput::default()
        };
        if state == State::LongTab {
            (pointer.cursor, pointer.wheel) = (Some(deck.slot(7).center()), -1.0);
        }
        self.hud.frame_from(
            pointer,
            self.size,
            self.scale,
            &mut self.camera,
            &snap,
            &GhostBook::new(),
            stats,
            None,
        );
        if state == State::LongTab {
            // The wheel took the pointer to the deck; the picture is made without a tooltip.
            let away = UiInput {
                cursor: Some((w * 0.4, h * 0.4)),
                ..UiInput::default()
            };
            let stats = scene.stats(&snap, state);
            let ghosts = GhostBook::new();
            let camera = &mut self.camera;
            self.hud.frame_from(
                away, self.size, self.scale, camera, &snap, &ghosts, stats, None,
            );
            assert_eq!(self.hud.sidebar_state().scroll, 1);
        }
        let img = self.hud.draw_to_image(&mut self.r).expect("render");
        save(
            &format!("hud_{name}_{}x{}.png", self.size.0, self.size.1),
            &img,
        );
        assert_eq!(self.hud.ui_draw_calls(), 1, "{name}: one draw call");
        assert_eq!(self.hud.ui_dropped_glyphs(), 0, "{name}");
        let l = self.hud.layout().expect("a frame was built").clone();
        let set = self.hud.sidebar_pictures().expect("the pictures").set;
        assert_eq!(set.len(), 47, "{name}: both factions");
        // The open middle of the lower edge is the world's, pixel for pixel; the deck is not.
        let slot = l.selection_slot.expect("a slot");
        let y = l.deck.center().1 as u32;
        // Beyond the soft shadow that the blocks throw on the field.
        for x in slot.right() as u32 + 40..l.deck.x as u32 - 40 {
            assert_eq!(img.pixel(x, y), self.world.pixel(x, y), "{name}: {x}");
        }
        let covered = (l.deck.x as u32..l.deck.right() as u32)
            .filter(|&x| img.pixel(x, y) != self.world.pixel(x, y))
            .count();
        assert!(covered as f32 > l.deck.w * 0.9, "{name}: {covered}");
        img
    }
}

#[test]
fn the_hud_in_four_states_at_two_sizes() {
    let scene = &mut Scene::new(Faction::Meridian);
    let four = [
        (State::Nothing, "nothing_selected"),
        (State::Factory, "factory_selected"),
        (State::OneUnit, "one_unit"),
        (State::Units, "mixed_group"),
        (State::FullQueue, "full_queue"),
    ];
    for size in [(1280, 720), (1920, 1080)] {
        let mut win = Window::new(scene, size, 1.0);
        for (state, name) in four {
            win.shoot(scene, state, name);
        }
        if saving() {
            win.shoot(scene, State::IdleFactory, "idle_factory");
            win.shoot(scene, State::Enemy, "enemy_inspected");
            win.shoot(scene, State::Tooltip, "tooltip_waiting");
            win.shoot(scene, State::LongTab, "long_tab");
        }
    }
    if saving() {
        // `--no-hud`: the same match and selection without a HUD.
        let mut win = Window::new(scene, (1920, 1080), 1.0);
        win.shoot_hidden(scene, State::Units, "no_hud");
        // The state the HUD plan was drawn in, at the sizes between and above.
        for size in [(1366, 768), (2560, 1440)] {
            drop(win);
            win = Window::new(scene, size, 1.0);
            for (state, name) in four {
                win.shoot(scene, state, name);
            }
        }
        // One renderer at a time: a second live one on the software adapter stalls the next picture.
        drop(win);
        Window::new(scene, (1280, 720), 2.0).shoot(scene, State::FullQueue, "ui_scale_2");
        Window::new(scene, (1280, 720), 2.0).shoot(scene, State::Units, "ui_scale_2_group");
        Window::new(scene, (2560, 1440), 2.0).shoot(scene, State::Tooltip, "ui_scale_2");
        Window::new(scene, (3440, 1440), 1.0).shoot(scene, State::FullQueue, "wide_window");
    }
}

/// WP11.17m-2: the HUD of each side at 1920 x 1080 and in a small window: the frame wears the side's colour.
/// The match under it is the first player's, whichever side the HUD is of, so it is drawn once per window.
#[test]
fn the_hud_wears_the_colour_of_each_side() {
    let scene = &mut Scene::new(Faction::Meridian);
    let mut win = Window::new(scene, (1920, 1080), 1.0);
    let mut rims = Vec::new();
    for (side, name) in [
        (Faction::Meridian, "steel_meridian"),
        (Faction::Veyran, "steel_veyran"),
    ] {
        win.wear(scene, side);
        let img = win.shoot(scene, State::FullQueue, name);
        win.shoot(scene, State::Units, &format!("{name}_group"));
        // The mean of the paint on the flat of the deck's upper rim, between a strap and the credits.
        let deck = win.hud.layout().expect("a frame was built").deck;
        let (x0, y0) = (deck.x as u32 + 200, deck.y as u32 + 2);
        let mut sum = [0u32; 3];
        for (x, y) in (x0..x0 + 200).flat_map(|x| (y0..y0 + 3).map(move |y| (x, y))) {
            let p = img.pixel(x, y);
            (0..3).for_each(|k| sum[k] += u32::from(p[k]));
        }
        rims.push(sum.map(|v| (v / 600) as i32));
    }
    println!("rims: {rims:?}");
    for (rim, paint) in rims.iter().zip([[0x70, 0x28, 0x20], [0x2C, 0x4A, 0x63]]) {
        for k in 0..3 {
            assert!((rim[k] - paint[k]).abs() <= 9, "{rims:?} against {paint:?}");
        }
    }
    drop(win);
    let mut win = Window::new(scene, (1366, 768), 1.0);
    win.wear(scene, Faction::Meridian);
    win.shoot(scene, State::FullQueue, "steel_meridian");
    win.shoot(scene, State::Units, "steel_meridian_group");
}
