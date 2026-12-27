use super::*;
use crate::grade_look::GradeLook;
use crate::mission::{EMBEDDED_M1, MissionDef};

#[test]
fn the_preset_names_their_order_and_the_active_one_are_pinned() {
    let look = LightLook::embedded();
    let names: Vec<&str> = look.presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "neutral",
            "day",
            "overcast",
            "dusk",
            "clear_day",
            "low_dusk",
            "grey_day"
        ]
    );
    assert_eq!(look.active, "clear_day");
    // The grade each light goes with.
    let grades: Vec<&str> = look.presets.iter().map(|p| p.grade.as_str()).collect();
    assert_eq!(
        grades,
        [
            "neutral",
            "bleach",
            "overcast",
            "dusk",
            "clear_day",
            "low_dusk",
            "grey_day"
        ]
    );
}

#[test]
fn every_light_names_a_grade_that_exists_and_a_missing_one_is_refused() {
    let look = LightLook::embedded();
    look.check_grades(&GradeLook::embedded()).unwrap();
    let bad =
        LightLook::parse(&EMBEDDED_LIGHT_LOOK.replacen("grade: \"dusk\"", "grade: \"dawn\"", 1))
            .unwrap();
    let e = bad.check_grades(&GradeLook::embedded()).unwrap_err();
    assert!(e.contains("dusk") && e.contains("dawn"), "{e}");
}

#[test]
fn neutral_is_the_renderer_default_light() {
    let look = LightLook::embedded();
    let n = &look.preset("neutral").unwrap().light;
    assert_eq!(*n, LightParams::DEFAULT);
    // The numbers themselves, as the renderer's `Lighting::default` has had them since WP1.4.
    assert_eq!(n.sun_direction, [0.5, -0.8, 0.4]);
    assert_eq!(n.sun_color, [0.85, 0.82, 0.75]);
    assert_eq!(n.sky, [0.22, 0.25, 0.30]);
    // The hemisphere of the default is flat: the same colour up and down.
    assert_eq!(n.sky, n.ground);
    assert_eq!((n.team_saturation, n.team_value), (1.0, 1.0));
}

// Literals of the shipped file, so a changed number is a deliberate act.
#[test]
fn the_shipped_lights_are_pinned() {
    let look = LightLook::embedded();
    let p = |n: &str| look.preset(n).unwrap().light;
    let day = p("day");
    assert_eq!(day.sun_direction, [0.5, -0.8, 0.4]);
    assert_eq!(day.sun_color, [1.0, 0.95, 0.87]);
    assert_eq!(day.sky, [0.22, 0.25, 0.30]);
    assert_eq!(day.ground, [0.12, 0.11, 0.10]);
    assert_eq!((day.team_saturation, day.team_value), (0.9, 0.95));
    let overcast = p("overcast");
    assert_eq!(overcast.sun_direction, [0.3, -0.9, 0.3]);
    assert_eq!(overcast.sun_color, [0.78, 0.81, 0.83]);
    assert_eq!(overcast.sky, [0.30, 0.33, 0.38]);
    assert_eq!(overcast.ground, [0.16, 0.16, 0.15]);
    assert_eq!((overcast.team_saturation, overcast.team_value), (0.9, 0.95));
    let dusk = p("dusk");
    assert_eq!(dusk.sun_direction, [0.8, -0.9, 0.3]);
    assert_eq!(dusk.sun_color, [1.9, 1.5, 1.1]);
    assert_eq!(dusk.sky, [0.16, 0.19, 0.28]);
    assert_eq!(dusk.ground, [0.10, 0.09, 0.09]);
    assert_eq!((dusk.team_saturation, dusk.team_value), (0.9, 0.95));
    // The looks of WP11.18a.
    let clear = p("clear_day");
    assert_eq!(clear.sun_direction, [0.62, -0.62, 0.48]);
    assert_eq!(clear.sun_color, [1.42, 1.30, 1.10]);
    assert_eq!(clear.sky, [0.20, 0.24, 0.32]);
    assert_eq!(clear.ground, [0.11, 0.10, 0.09]);
    let low = p("low_dusk");
    assert_eq!(low.sun_direction, [0.80, -0.36, 0.48]);
    assert_eq!(low.sun_color, [2.7, 1.85, 1.15]);
    assert_eq!(low.sky, [0.13, 0.17, 0.31]);
    assert_eq!(low.ground, [0.10, 0.07, 0.06]);
    let grey = p("grey_day");
    assert_eq!(grey.sun_direction, [0.35, -0.85, 0.40]);
    assert_eq!(grey.sun_color, [0.70, 0.72, 0.74]);
    assert_eq!(grey.sky, [0.42, 0.46, 0.52]);
    assert_eq!(grey.ground, [0.15, 0.15, 0.14]);
    for l in [clear, low, grey] {
        assert_eq!((l.team_saturation, l.team_value), (0.9, 0.95));
    }
}

#[test]
fn every_acting_number_is_range_checked_with_a_clear_message() {
    let good = EMBEDDED_LIGHT_LOOK;
    let cases = [
        // (text to replace, replacement, words the message must have)
        (
            "team_saturation: 0.9,",
            "team_saturation: 1.5,",
            "team_saturation must be 0 to 1",
        ),
        (
            "team_value: 0.95,",
            "team_value: 0.1,",
            "team_value must be 0.3 to 1",
        ),
        (
            "ground: (0.12, 0.11, 0.10),",
            "ground: (0.12, -0.1, 0.10),",
            "ground[1]",
        ),
        (
            "sky: (0.30, 0.33, 0.38),",
            "sky: (0.30, 1.33, 0.38),",
            "sky[1]",
        ),
        (
            "sun_color: (1.0, 0.95, 0.87),",
            "sun_color: (4.5, 0.95, 0.87),",
            "sun_color[0]",
        ),
        (
            "sun_direction: (0.3, -0.9, 0.3),",
            "sun_direction: (0.3, 0.9, 0.3),",
            "sun_direction[1]",
        ),
        (
            "sun_direction: (0.8, -0.9, 0.3),",
            "sun_direction: (2.0, -0.9, 0.3),",
            "sun_direction[0]",
        ),
    ];
    for (from, to, words) in cases {
        assert!(
            good.contains(from),
            "the test text {from:?} is not in the file"
        );
        let e = LightLook::parse(&good.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains("preset \"") && e.contains(words), "{from}: {e}");
    }
    assert!(LightLook::parse(&good.replacen("sky:", "skies:", 1)).is_err());
    let e = LightLook::parse(&good.replacen("name: \"dusk\"", "name: \"day\"", 1)).unwrap_err();
    assert!(e.contains("twice"), "{e}");
    let e =
        LightLook::parse(&good.replacen("name: \"neutral\"", "name: \"plain\"", 1)).unwrap_err();
    assert!(e.contains("neutral"), "{e}");
    let e = LightLook::parse(&good.replacen("active: \"clear_day\"", "active: \"noon\"", 1))
        .unwrap_err();
    assert!(e.contains("noon"), "{e}");
    assert!(
        LightLook::parse(&good.replacen("team_value: 0.95,", "team_value: 0.0 / 0.0,", 1)).is_err()
    );
}

#[test]
fn a_mission_names_its_light_and_without_one_the_active_preset_is_used() {
    let look = LightLook::embedded();
    assert_eq!(look.for_mission(None).unwrap().name, "clear_day");
    assert_eq!(look.for_mission(Some("dusk")).unwrap().name, "dusk");
    assert_eq!(look.for_mission(Some("neutral")).unwrap().grade, "neutral");
    let e = look.for_mission(Some("midnight")).unwrap_err();
    assert!(
        e.contains("midnight") && e.contains("light_look.ron"),
        "{e}"
    );

    // The field of the mission file: left out is None (every shipped and frozen match file), named it is
    // read and then finds its preset.
    let plain = MissionDef::from_ron(EMBEDDED_M1).unwrap();
    assert_eq!(plain.light, None);
    let with = EMBEDDED_M1.replacen(
        "    name: \"m1\",",
        "    name: \"m1\",\n    light: Some(\"dusk\"),",
        1,
    );
    assert!(with.contains("light: Some(\"dusk\")"));
    let def = MissionDef::from_ron(&with).unwrap();
    assert_eq!(def.light.as_deref(), Some("dusk"));
    assert_eq!(look.for_mission(def.light.as_deref()).unwrap().name, "dusk");
    // A name that is not a plain name is refused by the mission file itself.
    let bad = EMBEDDED_M1.replacen(
        "    name: \"m1\",",
        "    name: \"m1\",\n    light: Some(\"Dusk!\"),",
        1,
    );
    assert!(MissionDef::from_ron(&bad).unwrap_err().0.contains("light"));
    // A well-formed name that is not a preset of light_look.ron is refused when the file is read
    // (sweep fix of WP11.11b).
    let unknown = EMBEDDED_M1.replacen(
        "    name: \"m1\",",
        "    name: \"m1\",\n    light: Some(\"midnight\"),",
        1,
    );
    let e = MissionDef::from_ron(&unknown).unwrap_err().0;
    assert!(
        e.contains("midnight") && e.contains("light_look.ron"),
        "{e}"
    );
}

#[test]
fn the_cycle_visits_every_preset_and_comes_back() {
    let look = LightLook::embedded();
    let mut name = "day";
    let mut seen = vec![name];
    for _ in 0..7 {
        name = look.next_name(name);
        seen.push(name);
    }
    assert_eq!(
        seen,
        [
            "day",
            "overcast",
            "dusk",
            "clear_day",
            "low_dusk",
            "grey_day",
            "neutral",
            "day"
        ]
    );
    assert_eq!(look.next_name("nowhere"), "neutral");
}

// WP11.11c: the sun shadow numbers of the shipped file, as literals.
#[test]
fn the_shipped_sun_shadows_are_pinned() {
    let look = LightLook::embedded();
    let m = look.shadow_map;
    assert_eq!(m.size, 2048);
    assert_eq!(m.depth_bias, 2);
    assert_eq!(m.slope_bias, 2.0);
    assert_eq!(m.normal_offset, 1.5);
    assert_eq!(m.caster_height, 40.0);
    assert_eq!(m.extent_step, 16.0);
    assert_eq!(m.blob_factor, 0.5);
    let s = |n: &str| {
        let p = look.preset(n).unwrap().shadow;
        (p.strength, p.softness)
    };
    assert_eq!(s("neutral"), (0.6, 1.0));
    assert_eq!(s("day"), (0.6, 1.0));
    assert_eq!(s("overcast"), (0.35, 3.0));
    assert_eq!(s("dusk"), (0.6, 1.5));
    // Overcast is the weak, soft one; day the crisp one.
    assert!(s("overcast").0 < s("day").0 && s("overcast").1 > s("day").1);
    // WP11.18a: the new looks give the ground a darker, softer shadow of its own; the old ones do not.
    assert_eq!(s("clear_day"), (0.66, 1.0));
    assert_eq!(s("low_dusk"), (0.52, 1.5));
    assert_eq!(s("grey_day"), (0.40, 2.5));
    let g = |n: &str| {
        let g = look.preset(n).unwrap().shadow.ground;
        g.map(|g| (g.strength, g.softness))
    };
    for old in ["neutral", "day", "overcast", "dusk"] {
        assert_eq!(g(old), None, "{old}");
    }
    assert_eq!(g("clear_day"), Some((0.72, 6.0)));
    assert_eq!(g("low_dusk"), Some((0.56, 9.0)));
    assert_eq!(g("grey_day"), Some((0.50, 14.0)));
}

#[test]
fn sun_shadow_numbers_out_of_range_are_refused() {
    let bad = |from: &str, to: &str| {
        let text = EMBEDDED_LIGHT_LOOK.replacen(from, to, 1);
        assert_ne!(text, EMBEDDED_LIGHT_LOOK, "{from}");
        LightLook::parse(&text).unwrap_err()
    };
    assert!(bad("size: 2048", "size: 2000").contains("size"));
    assert!(bad("depth_bias: 2,", "depth_bias: -1,").contains("depth_bias"));
    assert!(bad("slope_bias: 2.0", "slope_bias: 9.0").contains("slope_bias"));
    assert!(bad("normal_offset: 1.5", "normal_offset: 5.0").contains("normal_offset"));
    assert!(bad("caster_height: 40.0", "caster_height: 0.5").contains("caster_height"));
    assert!(bad("extent_step: 16.0", "extent_step: 65.0").contains("extent_step"));
    assert!(bad("blob_factor: 0.5", "blob_factor: 1.5").contains("blob_factor"));
    let e = bad("strength: 0.35", "strength: 1.25");
    assert!(e.contains("overcast") && e.contains("strength"), "{e}");
    let e = bad("softness: 3.0", "softness: 0.25");
    assert!(e.contains("overcast") && e.contains("softness"), "{e}");
    // The ground's own numbers (WP11.18a) have their own ranges.
    let e = bad(
        "(strength: 0.72, softness: 6.0)",
        "(strength: 1.1, softness: 6.0)",
    );
    assert!(
        e.contains("clear_day") && e.contains("shadow.ground.strength"),
        "{e}"
    );
    let e = bad(
        "(strength: 0.72, softness: 6.0)",
        "(strength: 0.72, softness: 17.0)",
    );
    assert!(
        e.contains("clear_day") && e.contains("shadow.ground.softness"),
        "{e}"
    );
    let e = bad(
        "(strength: 0.66, softness: 1.0, ground",
        "(strength: 0.0, softness: 1.0, ground",
    );
    assert!(e.contains("shadow.ground needs"), "{e}");
}

#[test]
fn the_shipped_haze_colours_are_pinned_and_range_checked() {
    let look = LightLook::embedded();
    let h = |n: &str| look.preset(n).unwrap().haze;
    assert_eq!(
        h("neutral"),
        HazeColours {
            colour: [0.28, 0.31, 0.36],
            sun_tint: [0.36, 0.33, 0.28]
        }
    );
    assert_eq!(
        h("day"),
        HazeColours {
            colour: [0.14, 0.15, 0.18],
            sun_tint: [0.38, 0.35, 0.30]
        }
    );
    assert_eq!(
        h("overcast"),
        HazeColours {
            colour: [0.14, 0.145, 0.155],
            sun_tint: [0.32, 0.32, 0.32]
        }
    );
    assert_eq!(
        h("dusk"),
        HazeColours {
            colour: [0.32, 0.24, 0.20],
            sun_tint: [0.40, 0.24, 0.14]
        }
    );
    // The looks of WP11.18a take the haze of the look they follow.
    assert_eq!(h("clear_day"), h("day"));
    assert_eq!(h("low_dusk"), h("dusk"));
    assert_eq!(h("grey_day"), h("overcast"));
    let good = EMBEDDED_LIGHT_LOOK;
    for (from, to, words) in [
        (
            "haze: (colour: (0.14, 0.15, 0.18), sun_tint: (0.38",
            "haze: (colour: (0.14, 2.5, 0.18), sun_tint: (0.38",
            "haze.colour[1]",
        ),
        (
            "sun_tint: (0.40, 0.24, 0.14)",
            "sun_tint: (0.40, 0.24, -0.2)",
            "haze.sun_tint[2]",
        ),
    ] {
        assert!(good.contains(from), "{from}");
        let e = LightLook::parse(&good.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains("preset \"") && e.contains(words), "{e}");
    }
    // A preset without the haze is refused (the field is not optional).
    assert!(
        LightLook::parse(&good.replacen("haze: (colour: (0.28", "hazy: (colour: (0.28", 1))
            .is_err()
    );
}

#[test]
fn the_shipped_bloom_of_every_light_is_pinned_and_range_checked() {
    let look = LightLook::embedded();
    let b = |n: &str| look.preset(n).unwrap().bloom;
    assert_eq!(
        b("neutral"),
        BloomLight {
            strength: 0.8,
            gain: 2.5,
            scene: SceneBloom::OFF,
        }
    );
    assert_eq!(
        b("day"),
        BloomLight {
            strength: 0.8,
            gain: 2.5,
            scene: SceneBloom::OFF,
        }
    );
    assert_eq!(
        b("overcast"),
        BloomLight {
            strength: 0.6,
            gain: 2.5,
            scene: SceneBloom::OFF,
        }
    );
    assert_eq!(
        b("dusk"),
        BloomLight {
            strength: 1.0,
            gain: 3.0,
            scene: SceneBloom::OFF,
        }
    );
    // The looks of WP11.18a glow as the look they follow.
    for (new, old) in [
        ("clear_day", "day"),
        ("low_dusk", "dusk"),
        ("grey_day", "overcast"),
    ] {
        // Their own light does not bloom (docs/rules/bloom_look.md: no visible gain, and a cost in every frame).
        assert_eq!(b(new), b(old), "{new}");
    }
    let good = EMBEDDED_LIGHT_LOOK;
    for (from, to, words) in [
        (
            "bloom: (strength: 1.0, gain: 3.0)",
            "bloom: (strength: 2.5, gain: 3.0)",
            "bloom.strength",
        ),
        (
            "bloom: (strength: 1.0, gain: 3.0)",
            "bloom: (strength: 1.0, gain: 9.0)",
            "bloom.gain",
        ),
        (
            "bloom: (strength: 1.0, gain: 3.0)",
            "bloom: (strength: -0.1, gain: 3.0)",
            "bloom.strength",
        ),
    ] {
        assert!(good.contains(from), "{from}");
        let e = LightLook::parse(&good.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains("preset \"dusk\"") && e.contains(words), "{e}");
    }
    // A preset without the bloom is refused (the field is not optional).
    assert!(
        LightLook::parse(&good.replacen("bloom: (strength: 1.0", "bloomy: (strength: 1.0", 1))
            .is_err()
    );
}

#[test]
fn a_flash_shows_little_by_day_and_more_at_dusk() {
    let look = LightLook::embedded();
    let f = |n: &str| look.preset(n).unwrap().flash;
    assert_eq!(
        [
            "neutral",
            "day",
            "overcast",
            "dusk",
            "clear_day",
            "low_dusk",
            "grey_day"
        ]
        .map(f),
        [0.3, 0.3, 0.4, 1.0, 0.18, 1.5, 0.3]
    );
    for bad in ["flash: 4.1", "flash: -0.1", "flash: NaN", "flush: 1.0"] {
        let text = EMBEDDED_LIGHT_LOOK.replacen("flash: 1.5", bad, 1);
        assert!(LightLook::parse(&text).is_err(), "{bad}");
    }
}

#[test]
fn only_the_dusk_presets_light_the_windows() {
    let look = LightLook::embedded();
    let window = |glow| WindowGlow {
        glow,
        share: 0.65,
        bar: 0.03,
        falloff: 0.7,
        opening: 0.17,
        upright: 0.33,
        transom: 0.68,
    };
    for p in &look.presets {
        let want = match p.name.as_str() {
            "dusk" => Some(window([0.72, 0.38, 0.10])),
            "low_dusk" => Some(window([0.90, 0.47, 0.12])),
            _ => None,
        };
        assert_eq!(p.light.windows, want, "{}", p.name);
    }
    let ok = window([1.0, 1.0, 1.0]);
    let mut bad = look.presets[0].light;
    type Spoil = fn(&mut WindowGlow);
    let cases: [(Spoil, &str); 7] = [
        (|w| w.glow[0] = 5.0, "windows.glow[0]"),
        (|w| w.share = 1.5, "windows.share"),
        (|w| w.bar = 0.3, "windows.bar"),
        (|w| w.falloff = 1.5, "windows.falloff"),
        (|w| w.opening = 1.5, "windows.opening"),
        (|w| w.upright = 0.6, "windows.upright"),
        (|w| w.transom = 1.5, "windows.transom"),
    ];
    for (spoil, name) in cases {
        let mut w = ok;
        spoil(&mut w);
        bad.windows = Some(w);
        assert!(bad.check().unwrap_err().contains(name), "{name}");
    }
}

/// The staged light of the start menu (WP11.17d): pinned, and no game resolves it.
#[test]
fn the_menu_light_is_staged_and_pinned() {
    let look = LightLook::embedded();
    assert_eq!(look.staged.len(), 1);
    let p = look.staged_preset("menu_dusk").unwrap();
    assert_eq!(p.grade, "low_dusk");
    assert_eq!(p.light.sun_direction, [0.80, -0.36, 0.48]);
    assert_eq!(p.light.sun_color, [1.3, 0.98, 0.78]);
    assert_eq!(p.light.sky, [0.11, 0.15, 0.28]);
    assert_eq!(p.light.ground, [0.06, 0.047, 0.045]);
    assert_eq!((p.light.team_saturation, p.light.team_value), (0.9, 0.95));
    assert_eq!(
        p.light.windows,
        Some(WindowGlow {
            glow: [0.90, 0.47, 0.12],
            share: 0.65,
            bar: 0.03,
            falloff: 0.7,
            opening: 0.17,
            upright: 0.33,
            transom: 0.68,
        })
    );
    assert_eq!((p.shadow.strength, p.shadow.softness), (0.52, 1.5));
    let ground = p.shadow.ground.unwrap();
    assert_eq!((ground.strength, ground.softness), (0.56, 9.0));
    assert_eq!(p.haze.colour, [0.16, 0.16, 0.20]);
    assert_eq!(p.haze.sun_tint, [0.24, 0.15, 0.10]);
    assert_eq!((p.bloom.strength, p.bloom.gain, p.flash), (1.2, 3.0, 3.0));

    assert!(look.preset("menu_dusk").is_none());
    assert!(look.for_mission(Some("menu_dusk")).is_err());
    assert!(
        look.presets
            .iter()
            .all(|q| look.next_name(&q.name) != "menu_dusk")
    );
    // Its numbers and its grade are checked like any preset's.
    let bad = EMBEDDED_LIGHT_LOOK.replacen("flash: 3.0", "flash: 4.1", 1);
    let e = LightLook::parse(&bad).unwrap_err();
    assert!(e.contains("menu_dusk"), "{e}");
    let mut lost = look.clone();
    lost.staged[0].grade = "fog".to_string();
    let e = lost
        .check_grades(&crate::grade_look::GradeLook::embedded())
        .unwrap_err();
    assert!(e.contains("menu_dusk"), "{e}");
}
