use std::mem::{offset_of, size_of};

use super::*;

fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The text from `head` to the first `tail` after it.
fn part<'a>(wgsl: &'a str, head: &str, tail: &str) -> &'a str {
    let at = wgsl.find(head).unwrap_or_else(|| panic!("{head}"));
    &wgsl[at..at + wgsl[at..].find(tail).expect(tail)]
}

fn shaders() -> (String, String) {
    let terrain = include_str!("../../../../assets/shaders/terrain.wgsl");
    (plain(WATER_SHADER), plain(terrain))
}

/// What the water has from the terrain is the terrain's, word for word: the structs, the shadow, the noises and the
/// deck, and the tear of the shore, whose line both read from the one map.
#[test]
fn the_copies_in_the_water_shader_are_the_ones_of_the_terrain() {
    let (water, terrain) = shaders();
    for (head, tail) in [
        ("struct Globals {", "\n};"),
        ("struct TerrainParams {", "\n};"),
        ("struct Deck {", "\n};"),
        ("const FAR_OFF", "const DECK_ALONG_X: u32 = 4u;"),
        ("    if (params.fog_on != 0u) {", "\n    }\n"),
    ] {
        assert_eq!(
            part(&water, head, tail),
            part(&terrain, head, tail),
            "{head}"
        );
    }
    for name in [
        "sun_visibility",
        "ground_visibility",
        "cell_at",
        "hash_cell",
        "value_noise",
        "sun_specular",
        "no_deck",
        "is_deck",
        "deck_at",
        "shore_tear",
    ] {
        let head = format!("fn {name}(");
        assert_eq!(
            part(&water, &head, "\n}"),
            part(&terrain, &head, "\n}"),
            "{name}"
        );
    }
}

#[test]
fn the_params_have_the_layout_of_the_shader() {
    let (water, _) = shaders();
    let body = part(&water, "struct WaterParams {", "\n};");
    let names: Vec<&str> = body
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| !l.starts_with("//"))
        .map(|l| l.strip_suffix(": vec4<f32>,").expect(l))
        .collect();
    let frame = offset_of!(WaterParams, frame);
    let want = [
        ("deep", offset_of!(WaterParams, deep)),
        ("shallow", offset_of!(WaterParams, shallow)),
        ("body", offset_of!(WaterParams, body)),
        ("waves", offset_of!(WaterParams, waves)),
        ("sky", offset_of!(WaterParams, sky)),
        ("glint", offset_of!(WaterParams, glint)),
        ("foam", offset_of!(WaterParams, foam)),
        ("fronts", offset_of!(WaterParams, fronts)),
        ("flow", frame + offset_of!(WaterFrame, flow)),
        ("jump", frame + offset_of!(WaterFrame, jump)),
        ("drift", frame + offset_of!(WaterFrame, drift)),
        ("edge", offset_of!(WaterParams, edge)),
        ("wet", offset_of!(WaterParams, wet)),
    ];
    assert_eq!(names, want.map(|w| w.0));
    for (i, (name, offset)) in want.into_iter().enumerate() {
        assert_eq!(offset, i * 16, "{name}");
    }
    assert_eq!(size_of::<WaterParams>(), want.len() * 16);
}

#[test]
fn the_numbers_both_sides_know_are_the_same() {
    let (water, terrain) = shaders();
    for (name, value) in [
        ("LAND_M", crate::water_map::LAND_M),
        ("FAR_M", crate::water_map::FAR_M),
        ("SOFT_PX_M", crate::water::SOFT_PX_M),
        ("WATER_F0", crate::water::WATER_F0),
    ] {
        let head = format!("const {name}: f32 = ");
        let text = part(&water, &head, ";").strip_prefix(&head).unwrap();
        assert_eq!(text.parse::<f32>().unwrap(), value, "{name}");
        // How soft the edge of the water is concerns the water alone.
        if name.ends_with("_M") && name != "SOFT_PX_M" {
            assert_eq!(part(&water, &head, ";"), part(&terrain, &head, ";"));
        }
    }
}

/// The shadow of the sun lies on the light of the water and on the sun in it.
#[test]
fn the_shadow_dims_the_light_and_the_sun_in_the_water() {
    let (water, _) = shaders();
    for line in [
        "globals.light_color.rgb * (facing * sun_vis);",
        "sun_max * fine * sun_vis * (1.0 - foam));",
    ] {
        assert_eq!(water.matches(line).count(), 1, "{line}");
    }
}
