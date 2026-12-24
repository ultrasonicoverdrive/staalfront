//! The props of the maps (WP11.14g) through the real renderer on a software adapter: the first view of both start
//! positions of m1 and m2, and a wood, a farm, a field with hedges and a road with hedges close up. Each picture is
//! compared with the same picture without the props. Set `SF_SAVE_SHOTS=<dir>` to write the images
//! (`docs/screenshots/wp11.14g/`). The scene and the adapter rules are those of `props_screenshot.rs`, whose `renderer` opens
//! `Renderer::headless` with `GpuOptions::software` (hardware only through `GpuOptions::test_hardware`).

use super::props_screenshot::{H, Scene, W, changed_in, renderer, save};

/// The start of the match as the player at its first position sees it (the fog is that of player 0), and the other
/// position on the bare map with everything in sight.
#[test]
fn the_start_positions_have_props_in_view() {
    // The middles of the construction centres.
    for (name, first, second) in [
        ("m1", (14.0, 70.0), (74.0, 16.0)),
        ("m2_ai", (14.0, 12.0), (98.0, 100.0)),
    ] {
        let map = &name[..2];
        let mut scene = Scene::of_match(name);
        let mut r = renderer(&scene.map);
        for (zoom, tag) in [(0.30, "z030"), (0.55, "z055")] {
            let cam = scene.camera(zoom, first);
            let (with, _) = scene.shoot(&mut r, &cam, true);
            let (without, _) = scene.shoot(&mut r, &cam, false);
            save(&format!("{map}_start_0_{tag}.png"), &with);
            let drawn = changed_in(&with, &without, [0, 0, W, H]);
            println!("{name}: {drawn} pixels of props at zoom {zoom}");
            assert!(drawn > 500, "{name}: {drawn} pixels at zoom {zoom}");
        }
        let mut scene = Scene::of_map(name);
        let cam = scene.camera(0.30, second);
        let (with, _) = scene.shoot(&mut r, &cam, true);
        let (without, _) = scene.shoot(&mut r, &cam, false);
        save(&format!("{map}_start_1_bare_map_z030.png"), &with);
        let drawn = changed_in(&with, &without, [0, 0, W, H]);
        assert!(drawn > 500, "{name}, the second position: {drawn} pixels");
    }
}

/// One of every group, and both maps as a whole.
#[test]
fn the_groups_are_drawn() {
    for (name, shots) in [
        (
            "m1",
            vec![
                ("m1_pine_wood", 0.36, (73.0, 40.0)),
                ("m1_broadleaf_wood", 0.36, (43.0, 28.0)),
                ("m1_farm", 0.30, (83.0, 51.0)),
                ("m1_field", 0.36, (77.5, 72.5)),
                ("m1_whole", 0.82, (48.0, 48.0)),
            ],
        ),
        (
            "m2_ai",
            vec![
                ("m2_road_with_hedges", 0.36, (72.0, 30.0)),
                ("m2_rocks", 0.36, (24.0, 47.0)),
                ("m2_whole", 0.82, (56.0, 56.0)),
            ],
        ),
    ] {
        let mut scene = Scene::of_map(name);
        let mut r = renderer(&scene.map);
        for (tag, zoom, focus) in shots {
            let cam = scene.camera(zoom, focus);
            let (with, _) = scene.shoot(&mut r, &cam, true);
            let (without, _) = scene.shoot(&mut r, &cam, false);
            save(&format!("{tag}.png"), &with);
            let drawn = changed_in(&with, &without, [0, 0, W, H]);
            println!("{tag}: {drawn} pixels of props");
            assert!(drawn > 500, "{tag}: {drawn} pixels");
        }
    }
}
