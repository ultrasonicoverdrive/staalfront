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
/// deck. The line of the shore is the one line below that is laid out anew; its parts are compared one by one.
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
        "without_deck",
    ] {
        let head = format!("fn {name}(");
        assert_eq!(
            part(&water, &head, "\n}"),
            part(&terrain, &head, "\n}"),
            "{name}"
        );
    }
}

/// The line of the shore: every formula that places it stands in both shaders.
#[test]
fn the_water_ends_on_the_line_of_the_terrain() {
    let (water, terrain) = shaders();
    for formula in [
        "let near = 1.0 - smoothstep(0.1, 0.4, footprint);",
        "f + (n - vec2<f32>(0.5, 0.5)) * 2.0 * params.wobble * near * window,",
        "let r = clamp(max(params.ramp, 0.5 * footprint), 0.001, 0.5);",
        "smoothstep(vec2<f32>(0.5 - r, 0.5 - r), vec2<f32>(0.5 + r, 0.5 + r), f);",
        "let along = 0.5 - sin(asin(clamp(1.0 - 2.0 * liquid, -1.0, 1.0)) / 3.0);",
        "let askew = vec2<f32>(dot(p, vec2<f32>(0.848, 0.530)), dot(p, vec2<f32>(-0.530, 0.848)));",
        "let near = 1.0 - smoothstep(0.4, 1.4, px);",
        "let tear = (0.65 * value_noise(askew * 0.9 + vec2<f32>(3.0, 61.0)) + 0.35 * value_noise(askew * 3.1) - 0.5) * near;",
        "let out_m = (along * 2.0 - 1.0) * reach;",
        "let room = 1.0 - (out_m / reach) * (out_m / reach);",
        "out_m + 2.0 * params.shore_foam.w * tear * room",
    ] {
        assert!(terrain.contains(formula), "terrain: {formula}");
        assert!(water.contains(formula), "water: {formula}");
    }
    // The edge of the water is softer than the one of the bed (look round 2), on purpose.
    assert!(terrain.contains("smoothstep(-0.08 - px, 0.08 + px, "));
    assert!(water.contains("let covers = smoothstep(-soft, soft, out_m);"));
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
    let (water, _) = shaders();
    for (name, value) in [
        ("LAND_M", crate::water_map::LAND_M),
        ("FAR_M", crate::water_map::FAR_M),
        ("WATER_F0", crate::water::WATER_F0),
    ] {
        let head = format!("const {name}: f32 = ");
        let text = part(&water, &head, ";").strip_prefix(&head).unwrap();
        assert_eq!(text.parse::<f32>().unwrap(), value, "{name}");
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
