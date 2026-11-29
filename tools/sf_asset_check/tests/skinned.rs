//! Skinned models (WP11.7e-1) in the checker: a skinned infantry figure with three levels, one
//! skeleton under `_LOD0` and one clip passes, its joints and baked texture are reported, and the
//! baked texture counts in the texture budget.

use sf_asset_check::{Checker, SkinFacts, Status};
use sf_render::glb::skinned_writer::{
    self, ChannelSpec, ClipSpec, JointNode, SkinnedSpec, push_cuboid,
};

/// A figure on the six infantry joints (all at the origin, so every inverse bind matrix is the
/// identity): a cloth torso on `torso` and a team cap on `head` covering 30 % of the view from
/// above, like the rigid infantry fixture. `seconds` of a `walk` clip that sways the torso.
fn figure(seconds: f32) -> SkinnedSpec {
    let names = ["torso", "head", "arm_l", "arm_r", "leg_l", "leg_r"];
    let mut spec = SkinnedSpec {
        name: "meridian_rifleman".into(),
        color: [0.3, 0.35, 0.25],
        lods: 3,
        joints: names
            .iter()
            .enumerate()
            .map(|(i, n)| JointNode {
                name: (*n).into(),
                parent: (i > 0).then_some(0),
                ..JointNode::default()
            })
            .collect(),
        inverse_bind: Some(vec![skinned_writer::translation([0.0; 3]); 6]),
        ..SkinnedSpec::default()
    };
    push_cuboid(&mut spec, [-0.3, 0.0, -0.2], [0.3, 1.7, 0.2], 0);
    spec.team_from = Some(spec.indices.len());
    push_cuboid(&mut spec, [-0.3, 1.7, -0.2], [-0.12, 1.75, 0.2], 1);
    let s = (0.05_f32).sin();
    spec.clips = vec![ClipSpec {
        name: "walk".into(),
        channels: vec![ChannelSpec {
            joint: 0,
            path: "rotation".into(),
            interpolation: "LINEAR".into(),
            times: vec![0.0, seconds * 0.5, seconds],
            values: vec![
                0.0,
                0.0,
                0.0,
                1.0,
                s,
                0.0,
                0.0,
                (1.0 - s * s).sqrt(),
                0.0,
                0.0,
                0.0,
                1.0,
            ],
        }],
    }];
    spec
}

#[test]
fn a_skinned_figure_passes_and_reports_its_skin() {
    let bytes = skinned_writer::write(&figure(1.0));
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &bytes);
    assert_eq!(r.status(), Status::Pass, "{:#?}", r.findings);
    // 6 joints x 3 texels; the rest pose + 31 rows of a 1 s clip at 30 fps (30 frames + the end).
    assert_eq!(
        r.facts.skin,
        Some(SkinFacts {
            joints: 6,
            clips: 1,
            width: 18,
            height: 32,
            bytes: 18 * 32 * 16,
        })
    );
    assert_eq!((r.facts.textures, r.facts.texture_side), (1, 32));
    let text = sf_asset_check::report::text(std::slice::from_ref(&r), false);
    assert!(
        text.contains("joints 6 clips 1 baked 18x32 (9216 B)"),
        "{text}"
    );
}

#[test]
fn the_baked_texture_counts_in_the_texture_budget() {
    // 40 s of clip: 1202 rows, above the infantry side budget of 1024.
    let r = Checker::embedded().check_bytes(
        "meridian_rifleman.glb",
        &skinned_writer::write(&figure(40.0)),
    );
    assert!(r.failed("textures"), "{:#?}", r.findings);
    let m: Vec<&str> = r.findings.iter().map(|f| f.message.as_str()).collect();
    assert!(
        m.iter().any(|m| m
            .contains("the baked animation is 18x1202 texels; the infantry budget is 1024x1024")),
        "{m:?}"
    );
}
