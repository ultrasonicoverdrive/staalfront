//! The `--terrain-photo` switch at the level of the runner (WP11.10-0): the default game hands the
//! renderer no photo tiles, the switch hands it the shipped set (WP11.10a: grass, road, rock, bridge
//! and the four ore fill levels), and a new scene (a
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

/// The eight tiles of the shipped set: one per land type but water and ore, and four for ore.
fn has_the_shipped_tiles(names: &[String]) {
    assert_eq!(names.len(), 8, "{names:?}");
    for want in ["grass", "road", "rock", "bridge"] {
        assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
    }
    assert_eq!(names.iter().filter(|n| *n == "ore").count(), 4, "{names:?}");
}

#[test]
fn the_default_game_hands_no_photo_tiles() {
    let mut r = runner("--sandbox");
    assert!(terrain_photo_set(&r.options, &asset_root()).is_none());
    r.attach_scene();
    assert_eq!(terrains(&r), None);
}

#[test]
fn the_switch_hands_the_shipped_set() {
    let r = runner("--sandbox --terrain-photo");
    let set = terrain_photo_set(&r.options, &asset_root()).expect("the photo set loads");
    let names: Vec<String> = set.tiles.iter().map(|t| t.terrain.clone()).collect();
    has_the_shipped_tiles(&names);
}

#[test]
fn a_new_scene_hands_the_set_again() {
    let line = "--sandbox --terrain-photo";
    let mut r = runner(line);
    let fresh = runner(line);
    let options = r.options.clone();
    r.replace_scene(fresh, options);
    r.attach_scene();
    has_the_shipped_tiles(&terrains(&r).expect("a set after the new scene"));

    let mut d = runner("--sandbox");
    let fresh = runner("--sandbox");
    let options = d.options.clone();
    d.replace_scene(fresh, options);
    d.attach_scene();
    assert_eq!(terrains(&d), None);
}

#[test]
fn splat_is_on_by_default_off_when_requested_and_disabled_by_photo() {
    let d = runner("--sandbox");
    assert!(terrain_splat_set(&d.options, &asset_root()).is_some());
    let off = runner("--sandbox --splat off");
    assert!(terrain_splat_set(&off.options, &asset_root()).is_none());
    let photo = runner("--sandbox --terrain-photo");
    assert!(terrain_splat_set(&photo.options, &asset_root()).is_none());
    let both = runner("--sandbox --terrain-photo --splat on");
    assert!(terrain_splat_set(&both.options, &asset_root()).is_none());
}

/// WP11.11j2: a scene hands tufts over exactly when it hands the splat over and nobody turned them off.
/// WP11.11j2b: the decision is `terrain_sets`, called on parsed options without a runner.
#[test]
fn tufts_follow_the_splat_decision() {
    let handed = |line: &str| {
        let options = Options::parse(
            crate::args::Preset::Game,
            line.split_whitespace().map(str::to_owned),
        );
        let (photo, splat, tufts) = terrain_sets(&options, &asset_root());
        (photo.is_some(), splat.is_some(), tufts.is_some())
    };
    assert_eq!(handed("--sandbox"), (false, true, true));
    assert_eq!(handed("--sandbox --tufts off"), (false, true, false));
    assert_eq!(handed("--sandbox --splat off"), (false, false, false));
    assert_eq!(handed("--sandbox --terrain-photo"), (true, false, false));
}
