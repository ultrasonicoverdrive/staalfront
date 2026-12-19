//! The haze mask (WP11.11k-2), CPU side: the island's shape, the blends, the constants the shader gets, the memory.
//! The pixels are in `tests/haze_gpu.rs`.

use super::*;

fn look() -> HazeLook {
    HazeLook::embedded()
}

/// The island of a vehicle-sized shadow: flat out to `1.25 * half + 1`, nothing past `2.5 * half + 2`, falling
/// in between; the shipped numbers as literals.
#[test]
fn the_island_is_flat_inside_and_fades_to_nothing_at_the_outer_edge() {
    let l = look();
    let half = [2.0, 1.2];
    // Flat edge: 3.5 along, 2.5 across. Outer edge: 7.0 along, 5.0 across.
    for at in [[0.0, 0.0], [3.49, 0.0], [0.0, 2.49], [2.4, 1.7]] {
        assert_eq!(island_value(&l, half, at), 1.0, "{at:?}");
    }
    for at in [[7.0, 0.0], [0.0, 5.0], [8.0, 6.0], [-7.5, 0.0]] {
        assert_eq!(island_value(&l, half, at), 0.0, "{at:?}");
    }
    let mut last = 1.0;
    for i in 0..=40 {
        let x = 3.5 + 3.5 * i as f32 / 40.0;
        let v = island_value(&l, half, [x, 0.0]);
        assert!(v <= last && (0.0..=1.0).contains(&v), "{x}: {v}");
        last = v;
    }
    // Half way along the fade: the smoothstep's middle.
    assert!((island_value(&l, half, [5.25, 0.0]) - 0.5).abs() < 1e-5);
}

#[test]
fn the_shader_gets_the_five_island_numbers_as_its_constants() {
    let c = island_constants(&look());
    assert_eq!(
        c,
        [
            ("FLAT_RADII", 1.25),
            ("FLAT_PLUS_M", 1.0),
            ("OUTER_RADII", 2.5),
            ("OUTER_PLUS_M", 2.0),
            ("STRENGTH", 1.0),
        ]
    );
    for (name, _) in c {
        assert!(
            ISLAND_SHADER.contains(&format!("override {name}: f32;")),
            "{name}"
        );
    }
}

#[test]
fn the_blends_of_the_mask_are_these() {
    // Units: the shader's 1 times the blend constant, replacing what is there.
    assert_eq!(UNIT_BLEND.color.src_factor, wgpu::BlendFactor::Constant);
    assert_eq!(UNIT_BLEND.color.dst_factor, wgpu::BlendFactor::Zero);
    // Islands: the larger of the two.
    assert_eq!(ISLAND_BLEND.color.operation, wgpu::BlendOperation::Max);
    assert_eq!(
        untouched_target().unwrap().write_mask,
        wgpu::ColorWrites::empty()
    );
    assert_eq!(STATIC_CLEAR, 0.0);
    assert_eq!(unit_clear(Some(&look())), 1.0);
    assert_eq!(unit_clear(None), 1.0);
    assert_eq!(MASK_FORMAT, wgpu::TextureFormat::R8Unorm);
}

/// The mask costs one byte a sample and the resolve: 1920 x 1080 at MSAA 4 is 10.4 MB, at 1 sample 2.1 MB.
#[test]
fn the_mask_costs_one_byte_a_sample_and_the_resolve() {
    assert_eq!(vram_bytes((1920, 1080), 4), 10_368_000);
    assert_eq!(vram_bytes((1920, 1080), 1), 2_073_600);
    assert_eq!(vram_bytes((2560, 1080), 4), 13_824_000);
}
