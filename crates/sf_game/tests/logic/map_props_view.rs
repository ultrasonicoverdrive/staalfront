//! WP11.14g: the first picture of a match has props in it. For every match a player starts and every start position,
//! the camera as the game opens (the middle of the construction centre, zoom 0.30) has props on the screen that the
//! player at that position sees on the first tick. The duels have none, which is the control.

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::{matchplay, playfield};
use sf_render::camera::DVec2;
use sf_render::glam::Vec3;
use sf_render::{Camera, CameraConfig, pick};
use sf_sim::{Cell, PlayerId, Visibility, World, WorldConfig};

const W: u32 = 1280;
const H: u32 = 720;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

type Centres = Vec<(PlayerId, (f64, f64))>;

/// The match after its first tick, the size of its map in metres and the middle of every player's centre in cells.
fn started(name: &str) -> (World, (f64, f64), Centres) {
    let assets = assets();
    let def = matchplay::load(&matchplay::file_path(Some(Path::new(name)), &assets)).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    let defs = UnitDefs::embedded();
    let world = playfield::make_world(
        WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
        &map,
    )
    .unwrap();
    let world = matchplay::configure(world, &def, &defs).unwrap();
    let mut world = matchplay::with_props(world, &def, &defs, &assets).unwrap();
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    let starts = def
        .players
        .iter()
        .map(|p| {
            let centre = p
                .objects
                .iter()
                .find(|o| o.role == "construction_center")
                .unwrap();
            // 4 x 4 cells.
            let middle = (
                f64::from(centre.cell.0) + 2.0,
                f64::from(centre.cell.1) + 2.0,
            );
            (PlayerId(p.id), middle)
        })
        .collect();
    let size = (f64::from(map.width()), f64::from(map.height()));
    (world, size, starts)
}

/// The props on the screen whose cell the player sees.
fn in_view(world: &World, size: (f64, f64), player: PlayerId, focus: (f64, f64)) -> usize {
    let config = CameraConfig {
        map_size: DVec2::new(size.0, size.1),
        ..CameraConfig::default()
    };
    let mut camera = Camera::new(config, W, H);
    camera.set_zoom(0.30);
    camera.set_focus(DVec2::new(focus.0 * 4.0, focus.1 * 4.0));
    let view = camera.view_proj();
    (0..world.prop_count() as u32)
        .filter_map(|i| world.prop(i))
        .filter(|p| world.visibility(player, p.cell) == Visibility::Visible)
        .filter(|p| {
            let Cell { x, y } = p.cell;
            let at = Vec3::new(x as f32 * 4.0 + 2.0, 0.0, y as f32 * 4.0 + 2.0);
            pick::project_px(&view, at, [W as f32, H as f32]).is_some_and(|([px, py], _)| {
                (0.0..W as f32).contains(&px) && (0.0..H as f32).contains(&py)
            })
        })
        .count()
}

#[test]
fn every_start_position_has_props_in_its_first_view() {
    for name in ["m1", "m1_ai", "m2_ai"] {
        let (world, size, starts) = started(name);
        for (player, focus) in starts {
            let seen = in_view(&world, size, player, focus);
            println!("{name}: player {} sees {seen} props at zoom 0.30", player.0);
            assert!(seen >= 5, "{name}: player {}: {seen}", player.0);
        }
    }
    let (world, size, starts) = started("m1_duel");
    assert_eq!(in_view(&world, size, starts[0].0, starts[0].1), 0);
}
