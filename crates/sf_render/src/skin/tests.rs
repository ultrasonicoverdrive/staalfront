use super::*;

#[test]
fn quantised_weights_sum_to_255_and_keep_their_order() {
    for w in [
        [1.0, 0.0, 0.0, 0.0],
        [0.25; 4],
        [0.3, 0.3, 0.3, 0.1],
        [2.0, 1.0, 0.0, 0.0],
        [0.001, 0.0, 0.0, 0.0],
        [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0, 0.0],
    ] {
        let q = quantise_weights(w).unwrap();
        assert_eq!(
            q.iter().map(|&x| u32::from(x)).sum::<u32>(),
            255,
            "{w:?} -> {q:?}"
        );
        for i in 0..4 {
            for j in 0..4 {
                if w[i] > w[j] {
                    assert!(q[i] >= q[j], "{w:?} -> {q:?}");
                }
            }
        }
    }
    // Not normalised in the file: scaled to a whole vertex.
    assert_eq!(quantise_weights([2.0, 0.0, 0.0, 0.0]), Some([255, 0, 0, 0]));
    assert_eq!(
        quantise_weights([1.0, 1.0, 0.0, 0.0]),
        Some([128, 127, 0, 0])
    );
    assert_eq!(quantise_weights([0.0; 4]), None);
    assert_eq!(quantise_weights([1.0, -0.5, 0.0, 0.0]), None);
    assert_eq!(quantise_weights([f32::NAN, 1.0, 0.0, 0.0]), None);
}

#[test]
fn rows_of_wraps_inside_the_clip() {
    let a = |pos| AnimInstance {
        start: 5,
        frames: 3,
        pos,
        tone: 0.0,
    };
    assert_eq!(BakedAnimation::rows_of(a(0.0)), (5, 6, 0.0));
    assert_eq!(BakedAnimation::rows_of(a(1.25)), (6, 7, 0.25));
    assert_eq!(BakedAnimation::rows_of(a(2.5)), (7, 8, 0.5));
    // The last row (the last key) is held: a one-shot clip at its end.
    assert_eq!(BakedAnimation::rows_of(a(3.0)), (8, 8, 0.0));
    assert_eq!(BakedAnimation::rows_of(a(7.0)), (8, 8, 0.0));
    assert_eq!(BakedAnimation::rows_of(AnimInstance::REST), (0, 0, 0.0));
}

#[test]
fn the_instance_layout_is_16_bytes() {
    // `ANIM_LAYOUT` reads `start, frames` as Uint32x2 at 0 and `pos` as Float32 at 8.
    assert_eq!(std::mem::size_of::<AnimInstance>(), 16);
    assert_eq!(std::mem::size_of::<SkinVertex>(), 8);
    assert_eq!(std::mem::offset_of!(AnimInstance, pos), 8);
}

#[test]
fn the_limits_are_what_the_docs_say() {
    assert_eq!(
        (BAKE_FPS, MAX_JOINTS, MAX_CLIPS, MAX_BAKED_ROWS),
        (30, 64, 32, 2048)
    );
}

fn one_joint(clips: Vec<ClipSource>) -> SkeletonSource {
    SkeletonSource {
        parents: vec![None],
        rest: vec![Trs {
            t: Vec3::ZERO,
            r: Quat::IDENTITY,
            s: Vec3::ONE,
        }],
        joints: vec![0],
        inverse_bind: vec![Mat4::IDENTITY],
        clips,
    }
}

fn slide(seconds: f32) -> ClipSource {
    ClipSource {
        name: "slide".into(),
        channels: vec![Channel {
            node: 0,
            interp: Interp::Linear,
            times: vec![0.0, seconds],
            values: Values::Translation(vec![Vec3::ZERO, Vec3::X]),
        }],
    }
}

#[test]
fn the_bake_refuses_more_rows_than_the_texture_holds() {
    // 2046 frames (2047 rows with the end row) plus the rest pose fit; one more does not.
    let fits = bake(&one_joint(vec![slide(2046.0 / 30.0)]), Mat4::IDENTITY).unwrap();
    assert_eq!(fits.height() as usize, MAX_BAKED_ROWS);
    let e = bake(&one_joint(vec![slide(2047.0 / 30.0)]), Mat4::IDENTITY).unwrap_err();
    assert!(e.contains("more than 2048 baked frames"), "{e}");
    let e = bake(&one_joint(vec![slide(0.1); 33]), Mat4::IDENTITY).unwrap_err();
    assert!(e.contains("33 animation clips (at most 32)"), "{e}");
}

#[test]
fn the_axis_conversion_conjugates_the_joint_matrices() {
    // Source +X becomes engine +Z (a quarter turn about +Y): a slide along source +X slides the
    // engine vertex along +Z.
    let s = Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let baked = bake(&one_joint(vec![slide(1.0)]), s).unwrap();
    let skin = SkinVertex {
        joints: [0; 4],
        weights: [255, 0, 0, 0],
    };
    let at_end = AnimInstance {
        start: 1,
        frames: 30,
        pos: 29.0,
        tone: 0.0,
    };
    let p = skin_point(&baked, &skin, [0.0; 3], at_end);
    let expect = s.transform_vector3(Vec3::X) * (29.0 / 30.0);
    assert!((p - expect).length() < 1e-5, "{p:?} vs {expect:?}");
    // A vertex off the origin and off the turning axis: `S T S^-1 p = p + S t`. Without the
    // `S^-1` it would be `S (p + t)`.
    let p = skin_point(&baked, &skin, [1.0, 0.0, 0.0], at_end);
    let expect = Vec3::X + s.transform_vector3(Vec3::X) * (29.0 / 30.0);
    assert!((p - expect).length() < 1e-5, "{p:?} vs {expect:?}");
}
