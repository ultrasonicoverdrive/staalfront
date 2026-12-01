//! The `--terrain-photo` switch at the level of the runner (WP11.10-0): the default game hands the
//! renderer no photo tiles, the switch hands it a set with grass and road, and a new scene (a
//! restart, `attach_scene`) makes the same decision again.

use super::save_tests::runner;
use super::*;

fn terrains(r: &Runner) -> Option<Vec<String>> {
    r.terrain_photo
        .as_ref()
        .map(|set| set.tiles.iter().map(|t| t.terrain.clone()).collect())
}

fn asset_root() -> PathBuf {
    sf_engine::AssetRoot::resolve().root().to_path_buf()
}

fn has_grass_and_road(names: &[String]) {
    for want in ["grass", "road"] {
        assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
    }
}

#[test]
fn the_default_game_hands_no_photo_tiles() {
    let mut r = runner("--sandbox");
    assert!(terrain_photo_set(&r.options, &asset_root()).is_none());
    r.attach_scene();
    assert_eq!(terrains(&r), None);
}

#[test]
fn the_switch_hands_a_set_with_grass_and_road() {
    let r = runner("--sandbox --terrain-photo");
    let set = terrain_photo_set(&r.options, &asset_root()).expect("the photo set loads");
    let names: Vec<String> = set.tiles.iter().map(|t| t.terrain.clone()).collect();
    has_grass_and_road(&names);
}

#[test]
fn a_new_scene_hands_the_set_again() {
    let line = "--sandbox --terrain-photo";
    let mut r = runner(line);
    let fresh = runner(line);
    let options = r.options.clone();
    r.replace_scene(fresh, options);
    r.attach_scene();
    has_grass_and_road(&terrains(&r).expect("a set after the new scene"));

    let mut d = runner("--sandbox");
    let fresh = runner("--sandbox");
    let options = d.options.clone();
    d.replace_scene(fresh, options);
    d.attach_scene();
    assert_eq!(terrains(&d), None);
}
