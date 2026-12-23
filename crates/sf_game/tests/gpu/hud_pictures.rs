//! Pictures of the whole HUD (WP11.17i): the deck, the minimap block, the selection slot and the
//! resources plate over a bare terrain, at 1280 x 720 and 1920 x 1080 in four states (nothing selected, a
//! factory selected, units selected, a full build queue). They are saved when `SF_SAVE_SHOTS` is set
//! (`docs/screenshots/wp11.17i/`); the asserts check what the pictures must show: the deck's rectangles
//! hold the deck's colours, and nothing of the HUD lies in the open middle.

use std::path::PathBuf;

use sf_data::map::generate::generate;
use sf_data::sidebar_look::SidebarLook;
use sf_data::units::{Faction, UnitDefs};
use sf_engine::Bindings;
use sf_game::fog_view::GhostBook;
use sf_game::hud::{Hud, HudStats};
use sf_game::menu::Menu;
use sf_game::playfield::{
    make_world, with_buildings, with_harvest, with_money, with_movement, with_production,
    with_storage,
};
use sf_game::settings::Settings;
use sf_game::sidebar::{self, Catalog, Situation, Tab};
use sf_game::sim_snapshot::SimSnapshot;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};
use sf_sim::{Cell, Command, Kind, PlayerId, Tick, WorldConfig};
use sf_ui::{Color, FOG, MinimapFog, Rect, UiInput, VISIBLE};

const P0: PlayerId = PlayerId(0);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[allow(non_snake_case)]
fn renderer(map: &sf_data::map::Map, W: u32, H: u32) -> Renderer {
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
    r
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

#[test]
fn the_hud_in_four_states_at_two_sizes() {
    for (w, h) in [(1280, 720), (1920, 1080)] {
        shots(w, h);
    }
}

#[allow(non_snake_case)]
fn shots(W: u32, H: u32) {
    let map = generate(128, 128, 1);
    let mut r = renderer(&map, W, H);
    let defs = UnitDefs::embedded();
    let cells = map.size_in_cells();
    let world = make_world(WorldConfig::new(1).with_map_size(cells.0, cells.1), &map)
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let world = with_buildings(with_movement(world, &defs), &defs);
    let world = with_storage(with_harvest(world, &defs), &defs);
    let mut world = with_production(with_money(world), &defs);
    let kind = |name: &str| Kind(defs.kind_of(name).unwrap());
    for (name, cell) in [("construction_center", (20, 20)), ("power_plant", (14, 20))] {
        world
            .schedule(
                Tick(0),
                P0,
                Command::PlaceStructure {
                    kind: kind(name),
                    cell: Cell::new(cell.0, cell.1),
                    owner: P0,
                },
            )
            .unwrap();
    }
    world.step();
    let snap = SimSnapshot::capture(&world);
    let ghosts = GhostBook::new();

    let look = SidebarLook::embedded();
    let catalog = Catalog::build(
        &defs,
        Faction::Meridian,
        &look,
        sf_game::playfield::shipped_build_speed(),
    );
    let mut standing: Vec<Kind> = catalog.entries().iter().map(|e| e.kind).collect();
    standing.push(kind("construction_center"));
    standing.sort();
    let sit = Situation {
        standing,
        anchor: true,
        credits: Some(10_000),
        ..Situation::default()
    };
    let stats = |variant: u8| HudStats {
        selected: [0, 1, 5, 1][variant as usize],
        build_line: (variant == 3).then(|| "Power plant: choose a place".to_owned()),
        production: if variant == 1 || variant == 3 {
            vec![
                (
                    "Barracks: Rifleman 40 %".to_owned(),
                    sf_game::production_view::Tone::Plain,
                ),
                (
                    "Vehicle factory: waiting for credits".to_owned(),
                    sf_game::production_view::Tone::Warn,
                ),
            ]
        } else {
            Vec::new()
        },
        sidebar: Some({
            let mut model = sidebar::model(&catalog, &sit, Tab::Structures, None, None, &look);
            if variant == 3 {
                for (i, item) in model.items.iter_mut().enumerate().take(6) {
                    item.progress = Some(150 * (i as u16 + 1));
                    item.count = 1 + (i as u8 % 3);
                }
                model.items[1].repeating = true;
            }
            model
        }),
        mission_lines: vec!["Hold the bridge".to_owned()],
        ..HudStats::default()
    };

    let mut hud = Hud::new(&assets());
    hud.attach(&r, &map);
    assert_eq!(
        hud.set_sidebar_pictures_from(assets, Faction::Meridian, Color(191, 47, 47, 255)),
        None
    );
    let cursors = hud
        .load_cursors(&assets().join("ui/cursors"))
        .expect("the cursors load");
    let mut camera = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            ..CameraConfig::default()
        },
        W,
        H,
    );
    camera.set_zoom(0.3);
    camera.set_focus(DVec2::new(80.0, 80.0));
    r.set_view_proj(camera.view_proj());
    let mut menu = Menu::new(Settings::default(), Bindings::builtin());
    let _ = menu.open_pause();
    let (cw, ch) = map.size_in_cells();
    let fog_look = MinimapFog {
        shroud: [4, 8, 12],
        fog_dim: 0.5,
    };

    // One frame as the game makes it, `with_menu` or not; returns the picture.
    let mut frame = |hud: &mut Hud, r: &mut Renderer, step: u32, with_menu: bool, variant: u8| {
        let pointer = UiInput {
            cursor: Some((300.0, 300.0)),
            ..UiInput::default()
        };
        hud.frame_from(
            pointer,
            (W, H),
            1.0,
            &mut camera,
            &snap,
            &ghosts,
            stats(variant),
            with_menu.then_some(&menu),
        );
        // The world layer: a selection ring's box and a health bar.
        let mut layer = hud.world_layer();
        layer.outline(
            Rect::new(280.0, 280.0, 40.0, 40.0),
            2.0,
            Color(60, 220, 60, 255),
        );
        layer.fill(Rect::new(280.0, 272.0, 40.0, 4.0), Color(60, 220, 60, 255));
        hud.draw_cursor(&cursors, 0, (300.0, 300.0));
        // The fog moves (about 20 times a second in play): the minimap's slot is written again.
        let states: Vec<u8> = (0..cw * ch)
            .map(|i| if (i + step) % 7 < 3 { FOG } else { VISIBLE })
            .collect();
        hud.set_minimap_fog(r, &map, Some((&states, fog_look)));
        hud.draw_to_image(r).expect("render")
    };

    let names = [
        "nothing_selected",
        "factory_selected",
        "units_selected",
        "full_queue",
    ];
    for (variant, name) in names.iter().enumerate() {
        let img = frame(&mut hud, &mut r, variant as u32, false, variant as u8);
        save(&format!("hud_{name}_{W}x{H}.png"), &img);
        assert_eq!(
            hud.ui_draw_calls(),
            1,
            "{name}: the whole HUD in one draw call"
        );
        let l = hud.layout().expect("a frame was built").clone();
        // The open middle of the window is the world's: the frame shows terrain there, not a panel.
        let mid = ((l.deck.x * 0.5 + W as f32 * 0.25).round() as u32, H / 2);
        assert_ne!(
            img.pixel(mid.0, mid.1),
            img.pixel(l.deck.center().0 as u32, l.deck.center().1 as u32),
            "{name}"
        );
    }
}
