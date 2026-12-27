use super::*;
use sf_data::light_look::EMBEDDED_LIGHT_LOOK;
use sf_render::glam::Vec3;

fn embedded(mission: Option<&str>) -> LightState {
    LightState::embedded(mission).unwrap()
}

#[test]
fn the_shipped_game_starts_on_the_clear_day_with_its_grade() {
    let l = embedded(None);
    assert_eq!(l.name(), "clear_day");
    assert_eq!(l.grade_name(), "clear_day");
    assert_eq!(l.params().ground, [0.11, 0.10, 0.09]);
    l.check_grades(&sf_data::grade_look::GradeLook::embedded())
        .unwrap();
}

#[test]
fn a_mission_that_names_a_light_gets_it_and_one_that_does_not_gets_the_active_one() {
    assert_eq!(embedded(Some("dusk")).name(), "dusk");
    assert_eq!(embedded(Some("dusk")).grade_name(), "dusk");
    assert_eq!(embedded(None).name(), "clear_day");
    let e = LightState::embedded(Some("midnight")).err().unwrap();
    assert!(e.contains("midnight"), "{e}");
}

#[test]
fn the_lighting_handed_to_the_renderer_is_the_preset() {
    let l = embedded(Some("overcast"));
    let lighting = l.lighting();
    assert_eq!(lighting.ambient, Vec3::new(0.30, 0.33, 0.38));
    assert_eq!(lighting.ambient_ground, Vec3::new(0.16, 0.16, 0.15));
    assert_eq!(lighting.color, Vec3::new(0.78, 0.81, 0.83));
    assert_eq!(lighting.team_saturation, 0.9);
    // The neutral preset is the renderer's own default.
    assert_eq!(embedded(Some("neutral")).lighting(), Lighting::default());
}

#[test]
fn the_cycle_visits_every_preset_and_comes_back() {
    let mut l = embedded(None);
    let mut seen = vec![l.name().to_owned()];
    for _ in 0..7 {
        l.cycle();
        seen.push(l.name().to_owned());
    }
    assert_eq!(
        seen,
        [
            "clear_day",
            "low_dusk",
            "grey_day",
            "neutral",
            "day",
            "overcast",
            "dusk",
            "clear_day"
        ]
    );
}

#[test]
fn a_reloaded_file_keeps_the_chosen_preset_and_a_bad_one_keeps_the_old_presets() {
    let grades = sf_data::grade_look::GradeLook::embedded();
    let mut l = embedded(Some("overcast"));
    let edited = EMBEDDED_LIGHT_LOOK.replacen("team_saturation: 0.9,", "team_saturation: 0.5,", 3);
    l.reload(&edited, &grades).unwrap();
    assert_eq!(l.name(), "overcast");
    assert_eq!(l.params().team_saturation, 0.5);
    // A number out of range, and a grade the grade file lacks: refused, the old presets stay.
    let broken = EMBEDDED_LIGHT_LOOK.replacen("team_value: 0.95,", "team_value: 9.0,", 1);
    assert!(l.reload(&broken, &grades).is_err());
    let lost = EMBEDDED_LIGHT_LOOK.replacen("grade: \"overcast\"", "grade: \"fog\"", 1);
    let e = l.reload(&lost, &grades).unwrap_err();
    assert!(e.contains("fog"), "{e}");
    assert_eq!(l.params().team_saturation, 0.5);
    // The chosen preset is gone from the new file: the file's own choice is used.
    let renamed = EMBEDDED_LIGHT_LOOK.replacen("name: \"overcast\"", "name: \"grey\"", 1);
    l.reload(&renamed, &grades).unwrap();
    assert_eq!(l.name(), "clear_day");
}

#[test]
fn a_staged_light_stays_over_a_reload_and_the_cycle_leaves_it() {
    let grades = sf_data::grade_look::GradeLook::embedded();
    assert!(LightState::embedded(Some("menu_dusk")).is_err());
    let mut l = LightState::staged("menu_dusk").unwrap();
    l.reload(EMBEDDED_LIGHT_LOOK, &grades).unwrap();
    assert_eq!((l.name(), l.grade_name()), ("menu_dusk", "low_dusk"));
    l.cycle();
    assert_eq!(l.name(), "neutral");
    assert!(LightState::staged("dusk").is_err());
}
