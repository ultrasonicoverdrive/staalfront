//! The whole HUD in one draw call from one atlas (WP11.17g), through the game's own frame
//! (`Hud::frame_from`, the body of `Hud::frame`) and `Hud::draw_to_image` on a software adapter:
//! the top bar, the sidebar with the build pictures, a build line, the minimap with its dots and
//! field of view, a production readout, rings and bars in the world layer, a cursor, and then the
//! pause menu over all of it. Before WP11.17g such a frame was several draws (one per texture run
//! and one per list); now it is pinned at exactly 1, and 200 more frames with fog updates neither
//! grow the 1024 x 1024 atlas nor drop a glyph. Set `SF_SAVE_SHOTS=<dir>` to write the frame and
//! the atlas (`docs/screenshots/wp11.17g/`).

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
use sf_ui::{Color, FOG, Rect, UiInput, VISIBLE};

const W: u32 = 1280;
const H: u32 = 720;
const P0: PlayerId = PlayerId(0);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn renderer(map: &sf_data::map::Map) -> Renderer {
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

/// The atlas as a picture: colour where a texel is opaque, its alpha as grey elsewhere.
fn atlas_picture(atlas: &sf_ui::Atlas) -> Rgba8 {
    let px = atlas.pixels();
    let mut out = Vec::with_capacity(px.len());
    for t in px.chunks_exact(4) {
        if t[3] == 255 {
            out.extend_from_slice(&[t[0], t[1], t[2], 255]);
        } else {
            out.extend_from_slice(&[t[3], t[3], t[3], 255]);
        }
    }
    Rgba8::new(atlas.width(), atlas.height(), out)
}

#[test]
fn the_whole_hud_with_the_menu_over_it_is_one_draw_call() {
    let map = generate(128, 128, 1);
    let mut r = renderer(&map);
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
    let stats = || HudStats {
        selected: 1,
        build_line: Some("Power plant: choose a place".to_owned()),
        production: vec![sf_game::production_view::Line::new(
            sf_game::production_view::Part::Status,
            "Rifleman 40 %",
            sf_game::production_view::Tone::Plain,
        )],
        sidebar: Some(sidebar::model(
            &catalog,
            &sit,
            Tab::Structures,
            None,
            None,
            &look,
        )),
        mission_lines: vec!["Hold the bridge".to_owned()],
        clock: Some("12:47".to_owned()),
        units: Some(34),
        alert: Some("Base under attack".to_owned()),
        groups: Some(sf_game::hud_mounts::GroupCells::default()),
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

    // One frame as the game makes it, `with_menu` or not; returns the picture.
    let mut frame = |hud: &mut Hud, r: &mut Renderer, step: u32, with_menu: bool| {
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
            stats(),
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
        hud.set_minimap_fog(Some(&states));
        hud.draw_to_image(r).expect("render")
    };

    let plain = frame(&mut hud, &mut r, 0, false);
    save("hud_frame_t00100.png", &plain);
    println!(
        "a HUD frame: {} UI draw calls, {} texels uploaded",
        hud.ui_draw_calls(),
        hud.ui_uploaded_texels()
    );
    assert_eq!(hud.ui_draw_calls(), 1, "the whole HUD in one draw call");
    let img = frame(&mut hud, &mut r, 1, true);
    save("hud_with_pause_menu_t00100.png", &img);
    println!(
        "the HUD with the pause menu over it: {} UI draw calls, {} texels uploaded (the fog's slot and the menu's new glyphs)",
        hud.ui_draw_calls(),
        hud.ui_uploaded_texels()
    );
    assert_eq!(
        hud.ui_draw_calls(),
        1,
        "the HUD and the menu in one draw call"
    );
    // The menu's words were new glyphs, so this frame uploaded them too; from now on a frame
    // uploads only what the fog changed: the minimap's slot.
    // The menu dims the frame: the picture differs from the plain one.
    assert_ne!(img.pixel(640, 360), plain.pixel(640, 360));

    let atlas = hud.ui_atlas();
    let size = (atlas.width(), atlas.height());
    assert_eq!(size, (1024, 1024));
    // The map stands a pixel inside its well.
    let map_side = hud.layout().unwrap().minimap.unwrap().map.w as u64 - 2;
    for step in 2..202 {
        let _ = frame(&mut hud, &mut r, step, step % 2 == 0);
        assert_eq!(hud.ui_draw_calls(), 1, "frame {step}");
        assert_eq!(
            hud.ui_uploaded_texels(),
            (map_side + 2) * (map_side + 2),
            "frame {step}: only the minimap's picture"
        );
    }
    let atlas = hud.ui_atlas();
    assert_eq!(
        (atlas.width(), atlas.height()),
        size,
        "the atlas never grew"
    );
    assert_eq!(hud.ui_dropped_glyphs(), 0);
    save("atlas_1024.png", &atlas_picture(atlas));
}
