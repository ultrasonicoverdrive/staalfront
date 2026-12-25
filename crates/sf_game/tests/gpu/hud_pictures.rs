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
use sf_game::command_bar::{self, Aim};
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
        front_permille: scene.front.0,
        front_ticks: u32::from(scene.front.0) / 5,
        status: scene.front.1,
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
    looks: Looks,
    /// How far the front of the full queue is, permille, and what its factory says.
    front: (u16, FactoryStatus),
    /// The cell the pictures look at.
    home: (f64, f64),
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
        in_use: false,
    };
    let mut cells = hud_mounts::GroupCells::default();
    cells[0] = of(12, Sign::Soldier);
    cells[0].in_use = true;
    cells[1] = of(5, Sign::Vehicle);
    cells[2] = of(2, Sign::Vehicle);
    cells[4] = of(3, Sign::Vessel);
    cells[8] = of(1, Sign::Structure);
    cells
}

impl Scene {
    fn new(side: Faction) -> Scene {
        let light = LightState::embedded(None).unwrap();
        Scene::of(side, "match", "m1", TICK, light, (22.0, 66.0))
    }

    /// The scenario `file` on the map `map` at `tick`, seen at the cell `home`.
    fn of(
        side: Faction,
        file: &str,
        map: &str,
        tick: u64,
        light: LightState,
        home: (f64, f64),
    ) -> Scene {
        if saving() {
            // The material as it is on disk, so that a tuned number needs no build.
            let text = std::fs::read_to_string(assets().join("config/hud_material.ron")).unwrap();
            sf_game::hud_material::reload(&text).expect("hud_material.ron");
            let text = std::fs::read_to_string(assets().join("config/radar_look.ron")).unwrap();
            sf_game::radar_look::reload(&text).expect("radar_look.ron");
        }
        let file = assets().join(format!("scenarios/{file}.ron"));
        let scenario = Scenario::load(&file).unwrap();
        let mut world = scenario.build_world().unwrap();
        while world.tick().0 < tick {
            world.step();
        }
        let map = Map::load(&assets().join("maps").join(map)).unwrap();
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
            light,
            defs,
            catalog,
            look,
            side,
            looks,
            front: (400, FactoryStatus::WaitingForMoney),
            home,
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

    fn select(snap: &SimSnapshot, ids: &[EntityId]) -> sf_game::selection::Selection {
        let mut selection = sf_game::selection::Selection::new(P0);
        for (i, &id) in ids.iter().enumerate() {
            selection.click(snap, Some(id), i > 0);
        }
        selection
    }

    /// The command buttons of `ids`, of a factory with several kinds to build.
    fn commands(
        &self,
        snap: &SimSnapshot,
        ids: &[EntityId],
        aim: Option<Aim>,
    ) -> Option<command_bar::CommandBar> {
        let bindings = sf_engine::Bindings::builtin();
        command_bar::build(snap, &Self::select(snap, ids), 3, aim, &bindings)
    }

    /// The selection panel the game builds for `ids` ([`sf_game::selection_panel::build`]).
    fn panel(
        &self,
        snap: &SimSnapshot,
        ids: &[EntityId],
    ) -> Option<sf_game::selection_panel::Panel> {
        let selection = Self::select(snap, ids);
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
            // One that waits its turn, a locked one, a stopped one, and the structure chosen to be placed.
            model.items[6].count = 2;
            let needs = Waiting::Needs(model.items[0].kind);
            for (i, why, words) in [
                (3, needs, "needs power plant"),
                (5, Waiting::Stopped, "stopped"),
            ] {
                model.items[i].waiting = Some(why);
                model.waiting_words[i] = Some(words.to_owned());
            }
            model.chosen = Some(model.items[8].kind);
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
        let commands = match state {
            State::Nothing | State::LongTab | State::Enemy => None,
            State::Units => self.commands(snap, &units, None),
            State::OneUnit => self.commands(snap, &units[..1], None),
            _ => self.commands(snap, &[barracks], None),
        };
        HudStats {
            panel,
            commands,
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
        let base = DVec2::new(scene.home.0 * 4.0, scene.home.1 * 4.0);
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

    /// One frame of `stats` with the pointer at `cursor`, saved under `name`.
    fn shoot_stats(
        &mut self,
        snap: &SimSnapshot,
        stats: HudStats,
        cursor: Option<(f32, f32)>,
        name: &str,
    ) {
        let pointer = UiInput {
            cursor,
            ..UiInput::default()
        };
        let ghosts = GhostBook::new();
        let (size, camera) = (self.size, &mut self.camera);
        self.hud.frame_from(
            pointer, size, self.scale, camera, snap, &ghosts, stats, None,
        );
        let img = self.hud.draw_to_image(&mut self.r).expect("render");
        assert_eq!(self.hud.ui_draw_calls(), 1, "{name}: one draw call");
        assert_eq!(self.hud.ui_dropped_glyphs(), 0, "{name}");
        save(&format!("cmd_{name}_{}x{}.png", size.0, size.1), &img);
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

/// WP11.17m-5: the signs of the HUD on one sheet, stamped by the game's own painter: large, at the sizes they have at
/// UI scale 2 and at scale 1 in both layouts, each as it can be used and off. Every one has ink in every cell.
#[test]
fn the_sheet_of_signs() {
    use sf_game::hud_material;
    use sf_ui::{Color, Cut, Rect, Ui, UiConfig, UiRenderer};
    let hud = sf_game::hud_layout::shipped_look();
    let signs = [
        Sign::Structure,
        Sign::Soldier,
        Sign::Vehicle,
        Sign::Vessel,
        Sign::Spanner,
        Sign::Tag,
        Sign::Loop,
        Sign::Attack,
        Sign::Stop,
        Sign::Hold,
        Sign::Guard,
        Sign::Scatter,
        Sign::Fire,
        Sign::Rally,
        Sign::Add,
        Sign::Next,
        Sign::Cancel,
        Sign::Open,
        Sign::Done,
        Sign::Unfold,
        Sign::Fold,
    ];
    let mut real = Vec::new();
    for m in [&hud.full, &hud.compact] {
        for px in [
            m.deck.rail_sign_px,
            m.deck.tab_sign_px,
            m.panel.commands.sign_px,
        ] {
            real.push(f32::from(px));
        }
    }
    let twice = real.iter().map(|px| px * 2.0);
    let sizes: Vec<f32> = [72.0]
        .into_iter()
        .chain(twice)
        .chain(real.clone())
        .collect();
    let (half, gap) = (56.0_f32, 6.0_f32);
    let rows: Vec<f32> = sizes.iter().map(|s| s + 14.0).collect();
    let size = (
        (signs.len() as f32 * (2.0 * half + gap) + gap) as u32,
        (rows.iter().sum::<f32>() + (rows.len() as f32 + 1.0) * gap) as u32,
    );
    let mut r = Renderer::headless(size.0, size.1, &GpuOptions::software())
        .or_else(|e| match std::env::var_os("CI") {
            Some(_) => Err(e),
            None => Renderer::headless(size.0, size.1, &GpuOptions::test_hardware()),
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    let mut ui = Ui::new(UiConfig::default());
    let m = hud_material::shipped();
    assert!(ui.set_grain(&m.grain));
    ui.begin_frame(UiInput::default(), size, 1.0);
    let mut live = Vec::new();
    for (column, &sign) in signs.iter().enumerate() {
        let x = gap + column as f32 * (2.0 * half + gap);
        let mut y = gap;
        for (&side, &h) in sizes.iter().zip(&rows) {
            let on = (&m.button, m.ink.bone);
            let off = (&m.button_dead, m.ink.off);
            // The large one has the whole width to itself.
            let halves: Vec<(&sf_ui::BoxLook, Color)> = match side > half {
                true => vec![on],
                false => vec![on, off],
            };
            let w = 2.0 * half / halves.len() as f32;
            for (i, (look, ink)) in halves.into_iter().enumerate() {
                let rect = Rect::new(x + i as f32 * w, y, w, h);
                ui.painted(rect, look, Cut::None);
                let left = (rect.x + (w - side) * 0.5).round();
                let at = Rect::new(left, y + 7.0, side, side);
                hud_material::stamp(&mut ui, sign, at, ink);
                if i == 0 {
                    live.push((sign, at));
                }
            }
            y += h + gap;
        }
    }
    ui.end_frame();
    let mut painter = UiRenderer::new(&r.gpu().device, r.color_format());
    let img = r
        .render_to_image_with(|t| painter.render(t, &mut ui))
        .expect("render");
    save("signs.png", &img);
    for (sign, at) in live {
        let light = (0..(at.w * at.h) as u32)
            .map(|i| (i % at.w as u32, i / at.w as u32))
            .filter(|&(x, y)| img.pixel(at.x as u32 + x, at.y as u32 + y)[1] > 150)
            .count();
        let share = light as f32 / (at.w * at.h);
        assert!(
            (0.08..0.9).contains(&share),
            "{sign:?} at {}: {share}",
            at.w
        );
    }
}

/// WP11.17m-5: the command buttons of a squad, tanks, a harvester, a mixed group and a factory, one with its aim
/// on, one with the pointer on a button (the tooltip) and one that is off. Each window is one draw call and
/// drops no glyph; the pictures are for the eye.
#[test]
fn the_command_buttons_of_each_selection() {
    use sf_sim::Command;
    let scene = &mut Scene::new(Faction::Meridian);
    let mut squads = Vec::new();
    for (role, n) in [("rifleman", 5), ("light_tank", 3), ("harvester", 1)] {
        let old: Vec<EntityId> = scene.world.snapshot().iter().map(|v| v.id).collect();
        for i in 0..n {
            let command = Command::SpawnUnit {
                kind: Kind(scene.defs.kind_of(role).unwrap()),
                pos: sf_math::Vec2::from_ints(24 + 2 * i, 60 + 2 * squads.len() as i32),
                owner: P0,
            };
            let tick = scene.world.tick();
            scene.world.schedule(tick, P0, command).expect("a spawn");
        }
        scene.world.step();
        let new = scene.world.snapshot().iter().map(|v| v.id);
        squads.push(new.filter(|id| !old.contains(id)).collect::<Vec<_>>());
    }
    let snap = SimSnapshot::capture(&scene.world);
    let motions: Vec<_> = sf_game::runner::motions_of(&scene.looks, &snap).collect();
    scene.instancer.update_tick(motions);
    let mixed = squads.concat();
    let hint = &sf_game::hud_layout::shipped_look().words.commands;
    let stats = |scene: &Scene, ids: &[EntityId], aim: Option<Aim>| HudStats {
        panel: scene.panel(&snap, ids),
        commands: scene.commands(&snap, ids, aim),
        selected: ids.len() as u32,
        build_line: aim.map(|_| hint.attack.hint.clone()),
        ..scene.stats(&snap, State::Nothing)
    };
    let mut sizes = vec![((1366, 768), 1.0)];
    if saving() {
        sizes.extend([((1920, 1080), 1.0), ((2560, 1440), 2.0)]);
    }
    for (size, scale) in sizes {
        let mut win = Window::new(scene, size, scale);
        for side in [Faction::Meridian, Faction::Veyran] {
            win.wear(scene, side);
            let own = match side {
                Faction::Meridian => "meridian",
                _ => "veyran",
            };
            for (name, ids) in [
                ("soldier", &squads[0][..1]),
                ("squad", &squads[0]),
                ("tank", &squads[1][..1]),
                ("tanks", &squads[1]),
                ("harvester", &squads[2]),
                ("mixed", &mixed),
            ] {
                let s = stats(scene, ids, None);
                win.shoot_stats(&snap, s, None, &format!("{own}_{name}"));
            }
            // The same group hurt: a pip for each unit, the colour and the size of the bed by its health.
            let mut s = stats(scene, &mixed, None);
            if let Some(sf_game::selection_panel::Panel::Group(g)) = &mut s.panel {
                for e in &mut g.entries {
                    let n = e.units.len() as u16;
                    for (i, u) in e.units.iter_mut().enumerate() {
                        *u = 1000 - 900 * i as u16 / n.max(1);
                    }
                }
            }
            win.shoot_stats(&snap, s, None, &format!("{own}_hurt"));
            let s = stats(scene, &mixed, Some(Aim::Attack));
            win.shoot_stats(&snap, s, None, &format!("{own}_aim"));
            // The pointer over the third button of the first row, and over the first of the harvester's (off).
            let slot = win.hud.layout().unwrap().selection_slot.unwrap();
            for (name, ids) in [("tip", &mixed[..]), ("tip_off", &squads[2])] {
                let looks = sf_game::hud_material::shipped();
                let look = match name {
                    "tip" => &looks.button,
                    _ => &looks.button_dead,
                };
                win.shoot_stats(
                    &snap,
                    stats(scene, ids, None),
                    None,
                    &format!("{own}_{name}_away"),
                );
                let inside = |r: &sf_ui::Rect| slot.contains(r.center().0, r.center().1);
                let at = win.hud.boxes_of(look).into_iter().find(inside);
                let at = at.expect("a button").center();
                let s = stats(scene, ids, None);
                win.shoot_stats(&snap, s, Some(at), &format!("{own}_{name}"));
            }
            // A factory with units: its queue and their buttons.
            let mut s = scene.stats(&snap, State::FullQueue);
            if let Some(sf_game::selection_panel::Panel::One(one)) = &mut s.panel {
                one.tag = Some("first of 4 selected".to_owned());
            }
            s.commands = scene.commands(&snap, &squads[1], None);
            win.shoot_stats(&snap, s, None, &format!("{own}_factory_and_units"));
            for state in [State::Factory, State::FullQueue] {
                let s = scene.stats(&snap, state);
                win.shoot_stats(&snap, s, None, &format!("{own}_{state:?}"));
            }
        }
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
        // The mean of each of the first rows along the deck's top, between the straps' old places and the
        // credits: one of them is the line of the player's side.
        let deck = win.hud.layout().expect("a frame was built").deck;
        let x0 = deck.x as u32 + 200;
        let rows: Vec<[i32; 3]> = (0..8)
            .map(|dy| {
                let mut sum = [0u32; 3];
                for x in x0..x0 + 200 {
                    let p = img.pixel(x, deck.y as u32 + dy);
                    (0..3).for_each(|k| sum[k] += u32::from(p[k]));
                }
                sum.map(|v| (v / 200) as i32)
            })
            .collect();
        rims.push(rows);
    }
    println!("rows along the top: {rims:?}");
    let sides = &sf_game::hud_material::shipped().sides;
    for (rows, side) in rims.iter().zip([Faction::Meridian, Faction::Veyran]) {
        let c = sides.of(side);
        let paint = [i32::from(c.0), i32::from(c.1), i32::from(c.2)];
        let near = |row: &[i32; 3]| (0..3).all(|k| (row[k] - paint[k]).abs() <= 24);
        assert!(rows.iter().any(near), "{rows:?} against {paint:?}");
    }
    drop(win);
    let mut win = Window::new(scene, (1366, 768), 1.0);
    win.wear(scene, Faction::Meridian);
    win.shoot(scene, State::FullQueue, "steel_meridian");
    win.shoot(scene, State::Units, "steel_meridian_group");
    if saving() {
        win.wear(scene, Faction::Veyran);
        win.shoot(scene, State::FullQueue, "steel_veyran");
        win.shoot(scene, State::Units, "steel_veyran_group");
        // The percent of a front item that is nearly done stands on a part of the picture without a veil.
        for (status, name) in [
            (FactoryStatus::WaitingForMoney, "front_80_waits"),
            (FactoryStatus::Building, "front_80"),
        ] {
            scene.front = (800, status);
            win.shoot(scene, State::FullQueue, name);
        }
        scene.front = (400, FactoryStatus::WaitingForMoney);
        drop(win);
        let mut win = Window::new(scene, (1920, 1080), 2.0);
        for (side, name) in [
            (Faction::Meridian, "x2_meridian"),
            (Faction::Veyran, "x2_veyran"),
        ] {
            win.wear(scene, side);
            win.shoot(scene, State::FullQueue, name);
        }
    }
}

/// WP11.17m-2: the marks of a selection over the match: men on ore, on dry earth and on grass, a tank and
/// a structure, one man with the pointer on him. The ring's light line stands off from the ground under it on
/// each of the three. (Nobody can stand on the concrete of a structure's lot.)
#[test]
fn the_marks_stand_off_from_ore_earth_and_grass() {
    use sf_game::selection::Selection;
    use sf_game::selection_view::{
        FrameGeometry, SelectionView, entity_of, ground_loop, mark_shape,
    };
    use sf_math::Vec2;
    use sf_sim::Command;
    let metres = |world: &World, id: EntityId| {
        sf_math::render_bridge::vec2_cells_to_metres(world.get(id).expect("it stands").pos)
    };
    let scene = &mut Scene::new(Faction::Meridian);
    let barracks = scene.own("barracks");
    let before = SimSnapshot::capture(&scene.world);
    let [x, y] = metres(&scene.world, barracks);
    let (bx, by) = ((x / 4.0) as i32, (y / 4.0) as i32);
    let far = |c: &(u32, u32, u16)| (c.0 as i32 - bx).pow(2) + (c.1 as i32 - by).pow(2);
    let ore = *before
        .ore_cells()
        .iter()
        .min_by_key(|c| far(c))
        .expect("ore");
    let (ox, oy) = (ore.0 as i32, ore.1 as i32);
    println!("barracks {bx},{by}; ore {ox},{oy}");
    let mut squads = Vec::new();
    for (role, x, y, n) in [
        ("rifleman", ox, oy, 5),
        ("rifleman", bx - 5, by - 3, 4),
        ("rifleman", (bx + ox) / 2, (by + oy) / 2, 4),
        ("light_tank", (bx + ox) / 2 + 3, (by + oy) / 2 + 1, 1),
    ] {
        let old: Vec<EntityId> = scene.world.snapshot().iter().map(|v| v.id).collect();
        for i in 0..n {
            let command = Command::SpawnUnit {
                kind: Kind(scene.defs.kind_of(role).unwrap()),
                pos: Vec2::from_ints(x + i % 3, y + i / 3),
                owner: P0,
            };
            let tick = scene.world.tick();
            scene.world.schedule(tick, P0, command).expect("a spawn");
        }
        scene.world.step();
        let new = scene.world.snapshot().iter().map(|v| v.id);
        squads.push(new.filter(|id| !old.contains(id)).collect::<Vec<_>>());
    }
    let snap = SimSnapshot::capture(&scene.world);
    let motions: Vec<_> = sf_game::runner::motions_of(&scene.looks, &snap).collect();
    scene.instancer.update_tick(motions);
    let size = (1920, 1080);
    let mut win = Window::new(scene, size, 1.0);
    let middle = DVec2::new(
        f64::from(bx + ox) * 2.0 - 9.0,
        f64::from(by + oy) * 2.0 + 3.0,
    );
    win.camera.set_zoom(0.22);
    win.camera.set_focus(middle);
    let vp = win.camera.view_proj();
    win.r.set_view_proj(vp);
    win.r.set_focus_distance(Some(win.camera.distance() as f32));
    let blend = sf_render::Blend::MODELS;
    let eye = EyeView::from_view_proj(vp, size.1 as f32);
    let ground = scene.ground.clone();
    scene.instancer.build_frame(
        &FrameView::new(&Frustum::from_view_proj(vp), 0.0, eye, blend, 1.0),
        |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
    );
    win.r.upload_units(&scene.instancer);
    let plain = win.r.render_to_image().expect("render");
    for scale in [1.0_f32, 2.0] {
        win.hud.frame_from(
            UiInput::default(),
            size,
            1.0,
            &mut win.camera,
            &snap,
            &GhostBook::new(),
            HudStats::default(),
            None,
        );
        let frame = FrameGeometry {
            view_proj: vp,
            viewport: [size.0 as f32, size.1 as f32],
            ui_scale: scale,
            blend,
            icon_px: scene.instancer.icon_params().size_px,
        };
        let mut layer = win.hud.world_layer();
        let mut marks = SelectionView::default();
        marks.point_at(Some(squads[0][1]));
        for ids in squads.iter().chain([&vec![barracks]]) {
            let mut selection = Selection::new(P0);
            for (i, &id) in ids.iter().enumerate() {
                selection.click(&snap, Some(id), i > 0);
            }
            assert_eq!(selection.len(), ids.len());
            marks.mark(&mut scene.instancer, &selection, &snap, &frame, &mut layer);
        }
        let img = win.hud.draw_to_image(&mut win.r).expect("render");
        save(&format!("marks_x{scale}.png"), &img);
        // Along the line of each man's own ring: how much lighter it is than the ground it lies on. Nothing else
        // that is light and stands near him counts (a health bar, another man's ring).
        let mut circles = Vec::new();
        scene.instancer.mark_selected(
            |_| true,
            |unit| {
                let shape = mark_shape(Some(sf_data::units::Category::Infantry), unit.size);
                let centre = sf_render::glam::Vec3::from(unit.centre);
                let mut axes = Vec::new();
                let view = [size.0 as f32, size.1 as f32];
                if ground_loop(&vp, view, centre, 0.0, shape, &mut axes) && axes.len() == 4 {
                    circles.push((unit.id, axes));
                }
            },
        );
        for (ids, ground) in squads.iter().zip(["ore", "earth", "grass"]) {
            let light =
                |p: [u8; 4]| sf_ui::theme::luminance_srgb(sf_ui::Color(p[0], p[1], p[2], 255));
            let mut best = Vec::new();
            for &id in ids {
                let axes = &circles
                    .iter()
                    .find(|c| entity_of(c.0) == id)
                    .expect("he is drawn")
                    .1;
                // The circle in perspective, through its four points.
                let middle = [0, 1].map(|k| (axes[0][k] + axes[2][k]) * 0.5);
                let mut line: Vec<f32> = (0..64)
                    .map(|i| {
                        let (sin, cos) = (i as f32 * std::f32::consts::TAU / 64.0).sin_cos();
                        let (a, b) = (
                            axes[if cos < 0.0 { 2 } else { 0 }],
                            axes[if sin < 0.0 { 3 } else { 1 }],
                        );
                        let at = [0, 1].map(|k| {
                            middle[k]
                                + (a[k] - middle[k]) * cos.abs()
                                + (b[k] - middle[k]) * sin.abs()
                        });
                        // The line is a pixel and a half wide: its lightest pixel within one of the circle.
                        (0..9)
                            .map(|n| {
                                let (px, py) = (at[0] as u32 + n % 3 - 1, at[1] as u32 + n / 3 - 1);
                                (light(img.pixel(px, py)) + 0.05)
                                    / (light(plain.pixel(px, py)) + 0.05)
                            })
                            .fold(0.0, f32::max)
                    })
                    .collect();
                line.sort_by(f32::total_cmp);
                // Over half of the round, and over three quarters of it.
                best.push((line[32], line[16]));
            }
            assert_eq!(best.len(), ids.len());
            println!("{ground} at x{scale}: the ring against its ground {best:.2?}");
            assert!(
                ids.len() >= 4 && best.iter().all(|b| b.0 > 3.0 && b.1 > 2.5),
                "{ground}: {best:?}"
            );
        }
    }
}

/// What the HUD costs the GPU (a measurement, not a test that can fail): the median time of a frame with a
/// full HUD less that of the same frame without one, on a hardware adapter with timestamp queries:
/// `cargo test --release -p sf_game --test gpu what_the_hud_costs -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_hud_costs_the_gpu() {
    let scene = &mut Scene::new(Faction::Meridian);
    let (size, scale) = ((1920, 1080), 1.0);
    let Ok(mut r) = Renderer::headless(size.0, size.1, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    println!("adapter: {}", r.adapter_summary());
    if !r.enable_gpu_timing() {
        println!("no timestamp queries: nothing measured");
        return;
    }
    r.set_scene(&[]);
    r.set_terrain(&scene.map);
    let mut hud = Hud::new(&assets());
    hud.attach(&r, &scene.map);
    let tint = sf_ui::Color(191, 47, 47, 255);
    assert_eq!(
        hud.set_sidebar_pictures_from(assets, scene.side, tint),
        None
    );
    let mut camera = Camera::new(CameraConfig::default(), size.0, size.1);
    r.set_view_proj(camera.view_proj());
    let snap = SimSnapshot::capture(&scene.world);
    let mut tag = 0_u64;
    let mut median = |r: &mut Renderer, hud: &mut Hud, camera: &mut Camera, hidden: bool| {
        hud.set_hidden(hidden);
        let (first, mut times) = (tag + 40, Vec::new());
        while times.len() < 400 && tag < first + 8000 {
            r.set_gpu_frame_tag(tag);
            tag += 1;
            let (stats, ghosts) = (scene.stats(&snap, State::FullQueue), GhostBook::new());
            let input = UiInput::default();
            hud.frame_from(input, size, scale, camera, &snap, &ghosts, stats, None);
            hud.draw(r).expect("render");
            let wait = sf_render::wgpu::PollType::wait_indefinitely();
            r.gpu().device.poll(wait).unwrap();
            let got = r.take_gpu_pass_times().into_iter();
            times.extend(got.filter(|t| t.0 >= first).map(|(_, t)| t.frame_ms));
        }
        times.sort_by(f64::total_cmp);
        times.get(times.len() / 2).copied().unwrap_or(f64::NAN)
    };
    for round in 0..4 {
        let off = median(&mut r, &mut hud, &mut camera, true);
        let on = median(&mut r, &mut hud, &mut camera, false);
        println!(
            "round {round}: frame {off:.3} ms without, {on:.3} ms with the HUD, HUD {:.3} ms",
            on - off
        );
    }
}

/// The match of the radar pictures: far enough that the player's men fight at the other side's base, with
/// what was seen on the way there under fog, and some of every sort of mark near the player's own base.
const FIGHT_TICK: u64 = 5000;

/// WP11.17m-3: the radar map in the HUD over a fight, with fog, ghosts and the camera's frame.
#[test]
fn the_radar_map_over_a_fight() {
    use sf_math::Vec2;
    use sf_sim::Command;
    let scene = &mut Scene::new(Faction::Meridian);
    let mut ghosts = GhostBook::new();
    let spawn = [
        ("light_tank", 40, 62, P0),
        ("light_tank", 42, 64, P0),
        ("heavy_tank", 40, 66, P0),
        ("light_tank", 45, 61, PlayerId(1)),
        ("light_tank", 46, 63, PlayerId(1)),
        ("rifleman", 44, 66, PlayerId(1)),
        ("rifleman", 45, 68, PlayerId(1)),
        ("rifleman", 43, 69, PlayerId(1)),
        ("gunboat", 50, 48, P0),
        ("gunboat", 46, 49, PlayerId(1)),
    ];
    while scene.world.tick().0 < FIGHT_TICK {
        if scene.world.tick().0 == FIGHT_TICK - 4 {
            for (role, x, y, owner) in spawn {
                let command = Command::SpawnUnit {
                    kind: Kind(scene.defs.kind_of(role).unwrap()),
                    pos: Vec2::from_ints(x, y),
                    owner,
                };
                let tick = scene.world.tick();
                scene.world.schedule(tick, owner, command).expect("a spawn");
            }
            let command = Command::PlaceStructure {
                kind: Kind(scene.defs.kind_of("defence_tower").unwrap()),
                cell: Cell::new(42, 60),
                owner: PlayerId(1),
            };
            let tick = scene.world.tick();
            scene
                .world
                .schedule(tick, PlayerId(1), command)
                .expect("a tower");
        }
        scene.world.step();
        if scene.world.tick().0.is_multiple_of(20) || scene.world.tick().0 > FIGHT_TICK - 4 {
            ghosts.update(&SimSnapshot::capture(&scene.world), &scene.looks);
        }
    }
    let snap = SimSnapshot::capture(&scene.world);
    // A power plant the men passed on their way and no longer see.
    let mut known: Vec<_> = ghosts.records().cloned().collect();
    known.push(sf_game::fog_view::Ghost {
        id: EntityId::new(9000, 0),
        kind: Kind(scene.defs.kind_of("power_plant").unwrap()),
        owner: PlayerId(1),
        anchor: Cell::new(60, 37),
        width: 2,
        height: 3,
        pos: Vec2::from_ints(61, 38),
        facing: Default::default(),
        stage: sf_data::damage::Stage::Intact,
        shape: 0,
    });
    let ghosts = GhostBook::restored(known);
    let shown = (0..snap.views().len()).filter(|&i| snap.view_shown(i));
    let foes = shown.filter(|&i| snap.views()[i].owner != P0).count();
    println!(
        "{} views, {foes} foes seen, {} ghosts",
        snap.views().len(),
        ghosts.drawn(&snap).count()
    );
    let tower = (0..snap.views().len())
        .find(|&i| {
            snap.footprint_at(i)
                .is_some_and(|f| f.0 == Cell::new(42, 60))
        })
        .expect("the tower stands");
    assert!(
        snap.view_shown(tower),
        "a tank stands near enough to see it"
    );
    let motions: Vec<_> = sf_game::runner::motions_of(&scene.looks, &snap).collect();
    scene.instancer.update_tick(motions);
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let mut ore = sf_game::ore_view::OreView::new(&looks);
    let ore = {
        let cells = ore.changes(&snap);
        ore.shares(&cells)
    };
    let (cw, ch) = snap.map_size();
    let (visible, explored) = snap.fog_words();
    let states = sf_ui::fog_states(cw, ch, visible, explored);
    for size in [(1920, 1080), (1366, 768)] {
        let mut win = Window::new(scene, size, 1.0);
        win.hud.set_minimap_ore(&ore);
        for (side, name) in [(Faction::Meridian, "meridian"), (Faction::Veyran, "veyran")] {
            win.wear(scene, side);
            for (fog, blind) in [(true, false), (true, true), (false, false)] {
                win.hud.set_minimap_fog(fog.then_some(&states[..]));
                let choice = match blind {
                    true => sf_game::settings::PaletteChoice::ColourBlind,
                    false => sf_game::settings::PaletteChoice::Standard,
                };
                win.hud
                    .set_owner_dots(sf_game::palette::minimap_dots(choice));
                let mut stats = scene.stats(&snap, State::FullQueue);
                stats.motion_ms = Some(700);
                // In the picture without fog the pointer is on the toggle, for its tooltip.
                let toggle = win.hud.layout().and_then(|l| l.minimap);
                let toggle = toggle.map(|m| m.toggle.center());
                let pointer = UiInput {
                    cursor: toggle.filter(|_| !fog),
                    ..UiInput::default()
                };
                win.hud.frame_from(
                    pointer,
                    size,
                    1.0,
                    &mut win.camera,
                    &snap,
                    &ghosts,
                    stats,
                    None,
                );
                let img = win.hud.draw_to_image(&mut win.r).expect("render");
                assert_eq!(win.hud.ui_draw_calls(), 1);
                let blind = match (fog, blind) {
                    (false, _) => "_clear",
                    (_, true) => "_blind",
                    _ => "",
                };
                save(
                    &format!("radar_{name}{blind}_{}x{}.png", size.0, size.1),
                    &img,
                );
            }
        }
    }
    // The second map, which has a river, a road and bridges.
    let map = Map::load(&assets().join("maps/m2")).unwrap();
    let look = sf_game::radar_look::shipped();
    for side in [200.0, 148.0] {
        let mut minimap = sf_ui::Minimap::new(&map, look);
        minimap.fit(look, (side, side), 1.0);
        let m = minimap.image();
        let img = Rgba8::new(m.width, m.height, m.rgba.clone());
        save(&format!("radar_m2_{side}.png"), &img);
    }
}

/// WP12.8-8: the first campaign mission as its pinned script plays it: its objectives in the upper right corner and
/// the build deck with its roster. The start, the moment the base stands (A done, B new), a while later, folded, and
/// the end. Every picture is one draw call.
#[test]
fn the_objectives_of_the_first_mission() {
    use sf_game::mission_notes::{MissionHost, MissionView};
    use sf_game::objectives::State;
    let text = std::fs::read_to_string(assets().join("missions/f1_m01.ron")).unwrap();
    let def = sf_data::mission::MissionDef::from_ron(&text).unwrap();
    let mission = MissionView::new(MissionHost::of(&def));
    let said = sf_bridge::mission_messages(&def);
    let line = |start: &str| said.iter().find(|m| m.starts_with(start)).unwrap().clone();
    let bindings = sf_engine::Bindings::builtin();
    // Tick, name, how A and B stand, the messages.
    let shots: [(u64, &str, [State; 2], Vec<String>); 5] = [
        (
            60,
            "start",
            [State::Open, State::Hidden],
            vec![
                line("MIRA: Scouts"),
                line("CAPTAIN ELIAN: Then we"),
                line("Objective: Establish"),
            ],
        ),
        (
            480,
            "b_new",
            [State::Done, State::Open],
            vec![line("MIRA: Base is up"), line("Objective: Secure")],
        ),
        (2500, "a_done", [State::Done, State::Open], Vec::new()),
        (
            12_600,
            "all_done",
            [State::Done, State::Done],
            vec![line("MIRA: Junction clear")],
        ),
        // The game of the player who builds nothing, a little after the loss: what was open has failed.
        (11_800, "failed", [State::Failed, State::Hidden], Vec::new()),
    ];
    let only: &[usize] = if saving() { &[0, 1, 2, 3, 4] } else { &[1] };
    for &i in only {
        let (tick, name, states, lines) = &shots[i];
        let light = LightState::embedded(def.light.as_deref()).unwrap();
        let game = if *name == "failed" {
            "f1_m01_idle"
        } else {
            "f1_m01_win"
        };
        let mut scene = Scene::of(
            Faction::Meridian,
            game,
            "f1_m01",
            *tick,
            light,
            (11.0, 53.0),
        );
        let mut build = sf_game::build_mode::BuildMode::for_faction(&scene.defs, Faction::Meridian);
        sf_game::mission_roster::restrict(&def, &scene.defs, &mut build, &mut scene.catalog);
        let snap = SimSnapshot::capture(&scene.world);
        let now = mission.objectives(&snap, P0).unwrap().with_key(&bindings);
        let got: Vec<State> = now.rows.iter().map(|r| r.1).collect();
        assert_eq!(got, *states, "{name}");
        let sit = Situation::read(&snap, P0, &scene.catalog, &[]);
        let power = sidebar::power_reading(&snap, P0);
        let (catalog, look) = (scene.catalog.clone(), SidebarLook::embedded());
        let model = |tab| sidebar::model(&catalog, &sit, tab, None, power, &look);
        let stats = |tab, objectives, ms| HudStats {
            sidebar: Some(model(tab).with_tools(None)),
            mission_lines: lines.clone(),
            clock: Some(sf_game::match_view::clock(snap.tick().0)),
            units: Some(hud_mounts::unit_count(&snap, P0)),
            groups: Some(hud_mounts::GroupCells::default()),
            objectives: Some(objectives),
            motion_ms: Some(ms),
            ..HudStats::default()
        };
        // The frame before: nothing of it had happened yet.
        let mut before = now.clone();
        match *name {
            "start" => before.rows[0].1 = State::Hidden,
            "b_new" => (before.rows[0].1, before.rows[1].1) = (State::Open, State::Hidden),
            "all_done" => before.rows[1].1 = State::Open,
            "failed" => before.rows[0].1 = State::Open,
            _ => {}
        }
        let mut win = Window::new(&mut scene, (1920, 1080), 1.0);
        let tab = Tab::Structures;
        win.shoot_stats(&snap, stats(tab, before, 1000), None, "objectives_before");
        win.shoot_stats(
            &snap,
            stats(tab, now.clone(), 1040),
            None,
            "objectives_first",
        );
        let at = format!("objectives_{name}");
        win.shoot_stats(&snap, stats(tab, now.clone(), 1500), None, &at);
        if *name == "a_done" || !saving() {
            // Folded by a click on the head.
            let head = win.hud.objectives().head.center();
            for (pressed, released, ms) in [(true, false, 5000), (false, true, 5050)] {
                let mut click = UiInput {
                    cursor: Some(head),
                    ..UiInput::default()
                };
                click.down[0] = pressed;
                click.pressed[0] = pressed;
                click.released[0] = released;
                win.hud.frame_from(
                    click,
                    win.size,
                    win.scale,
                    &mut win.camera,
                    &snap,
                    &GhostBook::new(),
                    stats(tab, now.clone(), ms),
                    None,
                );
            }
            win.shoot_stats(
                &snap,
                stats(tab, now.clone(), 5100),
                None,
                "objectives_folding",
            );
            // The list goes, then the head narrows.
            win.shoot_stats(
                &snap,
                stats(tab, now.clone(), 6000),
                None,
                "objectives_folded",
            );
            win.shoot_stats(
                &snap,
                stats(tab, now.clone(), 6500),
                None,
                "objectives_folded",
            );
            assert!(win.hud.objectives().at.unwrap().h < 40.0);
            win.hud.show_sidebar_tab(Tab::Vehicles);
            let vehicles = stats(Tab::Vehicles, now.clone(), 7000);
            win.shoot_stats(&snap, vehicles, None, "objectives_roster_vehicles");
        }
        if *name == "b_new" && saving() {
            for size in [(1280, 720), (2560, 1440)] {
                drop(win);
                win = Window::new(&mut scene, size, 1.0);
                win.shoot_stats(&snap, stats(tab, now.clone(), 1000), None, &at);
            }
        }
    }
}
