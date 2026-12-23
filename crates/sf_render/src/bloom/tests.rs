use super::*;

#[test]
fn the_levels_are_a_quarter_of_the_screen_then_halves() {
    assert_eq!(level_size((1920, 1080), 0), (480, 270));
    assert_eq!(level_size((1920, 1080), 1), (240, 135));
    assert_eq!(level_size((1920, 1080), 2), (120, 67));
    assert_eq!(level_size((1920, 1080), 3), (60, 33));
    // Rounded up at the quarter, never below one pixel.
    assert_eq!(level_size((1601, 901), 0), (401, 226));
    assert_eq!(level_size((3, 3), 5), (1, 1));
}

#[test]
fn the_video_memory_is_about_two_and_three_quarter_megabytes_at_1080p() {
    let b = vram_bytes((1920, 1080), 4);
    // Four down levels and three up levels, 8 bytes a pixel.
    let level = |l| {
        let s = level_size((1920, 1080), l);
        u64::from(s.0) * u64::from(s.1) * 8
    };
    assert_eq!(b, level(0) * 2 + level(1) * 2 + level(2) * 2 + level(3));
    assert!((2_700_000..2_900_000).contains(&b), "{b}");
}

#[test]
fn fewer_than_two_levels_is_refused_not_a_panic() {
    assert!(check_levels(0).is_err());
    assert!(check_levels(1).is_err());
    assert!(check_levels(2).is_ok());
    // vram_bytes does not underflow for a refused count.
    assert_eq!(vram_bytes((64, 64), 0), 0);
}

#[test]
fn the_uniforms_are_the_size_the_shaders_read() {
    assert_eq!(std::mem::size_of::<EmissiveParams>(), 16);
    assert_eq!(std::mem::size_of::<StepParams>(), 32);
}

#[test]
fn a_source_has_its_slot_and_its_share() {
    let look = BloomLook::embedded();
    for (i, s) in SOURCES.iter().enumerate() {
        assert_eq!(s.slot(), i);
    }
    assert_eq!(Source::Particles.share(&look), 1.0);
    assert_eq!(Source::Tracers.share(&look), 0.5);
    assert_eq!(Source::Flames.share(&look), 1.0);
    assert_eq!(Source::Lamps.share(&look), 1.0);
    assert_eq!(Source::Cones.share(&look), 0.5);
}

#[test]
fn the_emissive_parameters_are_gain_least_side_and_share() {
    let look = BloomLook::embedded();
    let light = BloomLight {
        strength: 0.6,
        gain: 2.0,
        scene: sf_data::light_look::SceneBloom::OFF,
    };
    // min_px 3.0 bloom pixels are 12 full pixels; the share is the source's.
    assert_eq!(
        emissive_params(&look, &light, Source::Particles).gain,
        [2.0, 12.0, 1.0, 0.0]
    );
    assert_eq!(
        emissive_params(&look, &light, Source::Tracers).gain,
        [2.0, 12.0, 0.5, 0.0]
    );
}

#[test]
fn only_the_glow_class_enters_the_emissive_draw_in_the_shader_text() {
    // The scene's effect shader drops every instance with blend alpha above 0 (smoke) in `vs_emissive`.
    let text = crate::renderer::EFFECT_SHADER.replace("\r\n", "\n");
    let vs = text.split("fn vs_emissive").nth(1).unwrap();
    let body = vs.split("@fragment").next().unwrap();
    assert!(body.contains("in.color.a > 0.0"), "{body}");
}

#[test]
fn the_renderers_default_light_is_the_neutral_presets_bloom() {
    let n = sf_data::light_look::LightLook::embedded()
        .preset("neutral")
        .unwrap()
        .bloom;
    assert_eq!(crate::renderer::DEFAULT_BLOOM_LIGHT, n);
}

/// `fs_emissive` stands each target pixel for a `DOWNSCALE` x `DOWNSCALE` block of the screen: its base pixel is
/// `* DOWNSCALE` and its four depth taps are the middles of the block's quarters (`DOWNSCALE / 4 + DOWNSCALE / 2 * i`).
#[test]
fn the_emissive_shader_uses_the_same_downscale() {
    let text = include_str!("../../../../assets/shaders/effect.wgsl").replace("\r\n", "\n");
    assert!(
        text.contains(&format!("floor(in.clip.xy)) * {DOWNSCALE};")),
        "the base pixel is * {DOWNSCALE}"
    );
    let (q, h) = (DOWNSCALE / 4, DOWNSCALE / 2);
    assert!(
        text.contains(&format!(
            "vec2<i32>({q} + {h} * (i & 1), {q} + {h} * (i >> 1))"
        )),
        "the taps are the middles of the quarters"
    );
}

/// WP11.18a: the scene's light over the threshold, with a soft start of one knee on both sides of it.
#[test]
fn only_light_over_the_threshold_blooms_and_it_starts_softly() {
    let s = SceneBloom {
        threshold: 1.6,
        knee: 0.5,
        share: 0.25,
    };
    let at = |v: f32| bright(&s, [v, v * 0.5, 0.0]);
    for v in [0.0, 0.5, 1.0, 1.1] {
        assert_eq!(at(v), [0.0; 3], "{v} lies under the knee");
    }
    assert!((at(1.6)[0] - 0.25 * 0.125).abs() < 1e-3, "{:?}", at(1.6));
    assert!((at(3.0)[0] - 0.25 * 1.4).abs() < 1e-4, "{:?}", at(3.0));
    assert!((at(3.0)[1] - 0.5 * at(3.0)[0]).abs() < 1e-6, "its own hue");
    let mut last = 0.0;
    for i in 0..400 {
        let v = at(i as f32 * 0.01)[0];
        assert!(v >= last && v - last < 0.003, "{i}: {last} to {v}");
        last = v;
    }
    assert_eq!(bright(&SceneBloom::OFF, [9.0; 3]), [0.0; 3]);
}
