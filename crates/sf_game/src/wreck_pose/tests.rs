//! The four ways as poses of the real models. The turret is put where the pose says by `pose_parts`, the function the
//! drawing uses, and not by the code under test.

use sf_render::glam::Mat4;
use sf_render::glb::{self, AxisConvention};
use sf_render::model::{MAX_PARTS, PartAngles, pose_parts};

use super::*;
use crate::wreck_looks::{EMBEDDED_WRECK_LOOKS, WreckLooks};

/// The tank wrecks, whose turrets can be thrown off (the light tanks since WP11.12n-5).
const STEMS: [&str; 4] = [
    "meridian_wreck_heavy_tank",
    "veyran_wreck_heavy_tank",
    "meridian_wreck_light_tank",
    "veyran_wreck_light_tank",
];

/// The siege artillery's wrecks (WP11.12n-5b): their gun mount turns, but is never thrown off.
const SIEGE: [&str; 2] = [
    "meridian_wreck_siege_artillery",
    "veyran_wreck_siege_artillery",
];

fn model(file: &str) -> LoadedModel {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    glb::load_glb_file(&assets.join(file), &AxisConvention::ENGINE).unwrap()
}

fn tank(stem: &str) -> LoadedModel {
    model(&format!("set_v6/{stem}.glb"))
}

fn poses(m: &LoadedModel) -> WayPoses {
    WayPoses::of(m, &WreckLooks::shipped().poses)
}

/// The vertices of the hull and of the turret with its guns, posed, in the unit's frame.
fn posed(m: &LoadedModel, level: usize, pose: WreckPose) -> (Vec<Vec3>, Vec<Vec3>) {
    let set = glb::model_set(std::slice::from_ref(m), &glb::DEFAULT_SWITCH_PX).unwrap();
    let mut world = [Mat4::IDENTITY; MAX_PARTS];
    let angles = PartAngles {
        wreck: Some(pose),
        ..PartAngles::default()
    };
    let parts = set.model(0).parts(level as u8);
    pose_parts(Mat4::IDENTITY, parts, angles, &mut world);
    let (mut hull, mut turret) = (Vec::new(), Vec::new());
    for (i, p) in m.levels[level].parts.iter().enumerate() {
        let to = if p.joint == Joint::Fixed {
            &mut hull
        } else {
            &mut turret
        };
        let points = p.mesh.vertices.iter().map(|v| Vec3::from(v.position));
        to.extend(points.map(|v| world[i].transform_point3(v)));
    }
    (hull, turret)
}

/// The tilt of a pose and the yaw it had before it was tipped, degrees.
fn tilt_and_yaw(pose: WreckPose) -> (f32, f32) {
    let up = pose.turn * Vec3::Y;
    let front = Quat::from_rotation_arc(up, Vec3::Y) * (pose.turn * Vec3::X);
    (
        up.y.clamp(-1.0, 1.0).acos().to_degrees(),
        front.z.atan2(front.x).to_degrees(),
    )
}

fn within(what: &str, got: impl Iterator<Item = f32>, (from, to): Range) {
    let got: Vec<f32> = got.collect();
    let (lo, hi) = got
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let (from, to) = (from as f32, to as f32);
    assert!(
        (lo - from).abs() < 0.1 && (hi - to).abs() < 0.1,
        "{what}: {lo} to {hi}, want {from} to {to}"
    );
}

/// The turned turret goes over the whole of its ranges, to both sides, and stays on its ring with level guns.
/// Caught: degrees taken for radians, one side only, a range whose end is never reached, the tilt lost.
#[test]
fn a_twisted_turret_is_turned_and_tilted_over_the_whole_range() {
    let p = poses(&tank(STEMS[0]));
    let all: Vec<WreckPose> = (0..VARIANTS)
        .map(|v| p.get(WreckWay::TurretTwisted, v))
        .collect();
    within(
        "yaw",
        all.iter().map(|p| tilt_and_yaw(*p).1.abs()),
        (20, 160),
    );
    within("tilt", all.iter().map(|p| tilt_and_yaw(*p).0), (3, 6));
    let right = all.iter().filter(|p| tilt_and_yaw(**p).1 > 0.0).count();
    assert_eq!(right, 8, "half to each side");
    for p in all {
        assert_eq!(
            (p.shift, p.barrel_pitch, p.grounded),
            (Vec3::ZERO, 0.0, false)
        );
    }
}

/// Caught: guns that rise in place of hang, a turret that moves off, the wrong range.
#[test]
fn drooping_guns_hang_over_the_whole_range() {
    let p = poses(&tank(STEMS[1]));
    let all: Vec<WreckPose> = (0..VARIANTS)
        .map(|v| p.get(WreckWay::BarrelDroop, v))
        .collect();
    within(
        "drop",
        all.iter().map(|p| -p.barrel_pitch.to_degrees()),
        (10, 13),
    );
    within("yaw", all.iter().map(|p| tilt_and_yaw(*p).1.abs()), (8, 24));
    for side in STEMS {
        let m = tank(side);
        let low = |pose| {
            let (_, turret) = posed(&m, 0, pose);
            // The muzzles: the guns of the light tank are shorter.
            let from = if side.contains("light") { 2.9 } else { 3.6 };
            let front = turret.iter().filter(|v| v.x > from);
            front.map(|v| v.y).fold(f32::MAX, f32::min)
        };
        for (v, pose) in all.iter().enumerate() {
            let by = low(WreckPose::REST) - low(*pose);
            assert!(
                (0.25..1.1).contains(&by),
                "{side} {v}: the muzzles sank {by}"
            );
        }
    }
}

/// A torn side changes nothing on the turret. Caught: another way's pose handed out for it.
#[test]
fn a_torn_side_leaves_the_turret_as_the_model_has_it() {
    let p = poses(&tank(STEMS[0]));
    for v in 0..VARIANTS {
        assert_eq!(p.get(WreckWay::SideTorn, v), WreckPose::REST);
    }
}

/// The turret that is off rests on the ground, at every level of detail, tipped within its range, on the right.
/// Caught: the height of the ring kept, the ground taken before the turn, the guns through the ground.
#[test]
fn a_turret_that_is_off_rests_on_the_ground() {
    for side in STEMS {
        let m = tank(side);
        let p = poses(&m);
        let all = || (0..VARIANTS).map(|v| p.get(WreckWay::TurretOff, v));
        within("lean", all().map(|p| tilt_and_yaw(p).0), (31, 39));
        for (v, pose) in all().enumerate() {
            assert!(pose.grounded);
            assert!(
                pose.shift.z > 0.0,
                "{side} {v}: the side without the thrown track"
            );
            for level in 0..m.levels.len() {
                // The pose is worked out from the finest level. The coarser shells have flatter corners that reach a
                // little lower, about half a pixel at the sizes they are drawn at (60 and 30 pixels a tank).
                let most = [0.05, 0.08, 0.15][level];
                let (_, turret) = posed(&m, level, pose);
                let low = turret.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                assert!(
                    low.abs() < most,
                    "{side} {v} level {level}: lowest at {low}"
                );
            }
        }
    }
}

/// It leans on the hull and is nowhere through it: seen from the turret, no point of the hull's faces is in the box of
/// the shell or of the guns, and some point of the hull is close under the box round the shell (the shell itself can be up to 43 cm away). Caught: a gap with the wrong sign, a bearing that puts it in the hull, a turret that hangs in the air metres away, edges not looked at.
#[test]
fn a_turret_that_is_off_leans_on_the_hull_and_not_through_it() {
    for side in STEMS {
        let m = tank(side);
        let p = poses(&m);
        let parts = &m.levels[0].parts;
        let of = |j: Joint| parts.iter().find(|p| p.joint == j).unwrap();
        let (shell, guns) = (of(Joint::Yaw), of(Joint::Pitch));
        // Points at most 7 cm apart, another grid than the pose is made with, all over the faces of the hull: its long sides are single triangles.
        let hull = &of(Joint::Fixed).mesh;
        let mut points = Vec::new();
        for t in hull.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(hull.vertices[t[k] as usize].position));
            let longest = (b - a).length().max((c - a).length()).max((c - b).length());
            let n = (longest / 0.07).ceil().max(1.0) as usize;
            for i in 0..=n {
                for j in 0..=(n - i) {
                    let (i, j) = (i as f32 / n as f32, j as f32 / n as f32);
                    points.push(a + (b - a) * i + (c - a) * j);
                }
            }
        }
        let around = |p: &sf_render::glb::LoadedPart, at: Mat4| {
            let v = p.mesh.vertices.iter();
            bounds(v.map(|v| at.transform_point3(Vec3::from(v.position))))
        };
        for v in 0..VARIANTS {
            let pose = p.get(WreckWay::TurretOff, v);
            let back =
                (shell.rest * Mat4::from_rotation_translation(pose.turn, pose.shift)).inverse();
            let pitched = guns.rest * Mat4::from_rotation_z(pose.barrel_pitch);
            let boxes = [around(shell, Mat4::IDENTITY), around(guns, pitched)];
            let mut near = f32::MAX;
            for h in &points {
                let q = back.transform_point3(*h);
                for (lo, hi) in boxes {
                    let inside = q.cmpgt(lo).all() && q.cmplt(hi).all();
                    assert!(!inside, "{side} {v}: the hull at {h} is in the turret");
                    near = near.min((q - q.clamp(lo, hi)).length());
                }
            }
            assert!(near < 0.12, "{side} {v}: {near} apart");
            let away = pose.shift.z;
            assert!((2.0..4.0).contains(&away), "{side} {v}: {away} m beside");
        }
    }
}

/// A model without a turret, or without guns, keeps only the ways that fit it, and never none. Caught: the filter
/// left out, or a model without a turret that makes the poses fail.
#[test]
fn a_model_without_a_turret_uses_only_the_ways_that_fit() {
    use WreckWay::{BarrelDroop, SideTorn, TurretOff, TurretTwisted};
    let every = [TurretOff, TurretTwisted, BarrelDroop, SideTorn];
    let left = |m: &LoadedModel, ways: &[WreckWay]| {
        let mut ways = ways.to_vec();
        keep_fitting(&mut ways, m);
        ways
    };
    let without = |joint: Joint| {
        let mut m = tank(STEMS[0]);
        for l in &mut m.levels {
            for p in l.parts.iter_mut().filter(|p| p.joint == joint) {
                p.joint = Joint::Fixed;
            }
        }
        m
    };
    assert_eq!(left(&tank(STEMS[1]), &every), every);
    let no_guns = without(Joint::Pitch);
    assert_eq!(left(&no_guns, &every), [TurretOff, TurretTwisted, SideTorn]);
    let no_turret = without(Joint::Yaw);
    assert_eq!(left(&no_turret, &every), [BarrelDroop, SideTorn]);
    assert_eq!(left(&no_turret, &[TurretOff]), [SideTorn]);
    assert_eq!(poses(&no_turret).get(TurretOff, 3), WreckPose::REST);
}

/// Each number out of its bounds, or a range that runs down, is refused by name. Caught: a check left out.
#[test]
fn a_pose_out_of_bounds_is_refused_by_name() {
    let ok = EMBEDDED_WRECK_LOOKS;
    for (from, to, want) in [
        (
            "bearing: (72, 108)",
            "bearing: (108, 72)",
            "turret_off.bearing",
        ),
        ("lean: (31, 39)", "lean: (31, 46)", "turret_off.lean"),
        ("splay: (4, 26)", "splay: (4, 91)", "turret_off.splay"),
        (
            "gun_drop: (0, 8)",
            "gun_drop: (-1, 8)",
            "turret_off.gun_drop",
        ),
        ("gap_mm: 30", "gap_mm: -1", "turret_off.gap_mm"),
        ("yaw: (20, 160)", "yaw: (20, 181)", "turret_twisted.yaw"),
        ("tilt: (3, 6)", "tilt: (3, 16)", "turret_twisted.tilt"),
        ("drop: (10, 13)", "drop: (13, 10)", "barrel_droop.drop"),
        ("yaw: (8, 24)", "yaw: (8, 91)", "barrel_droop.yaw"),
    ] {
        let text = ok.replacen(from, to, 1);
        assert_ne!(text, ok, "{from} is not in the file");
        let e = WreckLooks::from_ron(&text).expect_err(want);
        assert!(e.contains(&format!("poses.{want}")), "{want} in {e}");
    }
}

/// WP11.12n-5b: the gun mount of a siege wreck turns over the whole range, and drooped or turned its broken barrel
/// dips at most 18 cm into the casemate's roof. The harvester has no turret: every way leaves it at rest.
/// Caught: the barrel not a pitch part of the siege wreck, a turret node left on the harvester, the stub too long.
#[test]
fn the_siege_mount_turns_and_the_harvester_lies_as_modelled() {
    for side in SIEGE {
        let m = tank(side);
        let p = poses(&m);
        within(
            "yaw",
            (0..VARIANTS).map(|v| tilt_and_yaw(p.get(WreckWay::TurretTwisted, v)).1.abs()),
            (20, 160),
        );
        for way in [WreckWay::TurretTwisted, WreckWay::BarrelDroop] {
            for v in 0..VARIANTS {
                let pose = p.get(way, v);
                assert_ne!(pose, WreckPose::REST, "{side} {way:?} {v}");
                let (_, turret) = posed(&m, 0, pose);
                // Ahead of the mount's own ring of 0.9 m, where the casemate is.
                let low = turret
                    .iter()
                    .filter(|v| v.x > 0.1 && v.z.abs() < 1.0)
                    .map(|v| v.y)
                    .fold(f32::MAX, f32::min);
                assert!(low > 1.6, "{side} {way:?} {v}: {low}");
            }
        }
    }
    // The roster drops every way that needs a turret or guns.
    for side in ["meridian_wreck_harvester", "veyran_wreck_harvester"] {
        let mut ways = vec![
            WreckWay::TurretOff,
            WreckWay::TurretTwisted,
            WreckWay::BarrelDroop,
            WreckWay::SideTorn,
        ];
        keep_fitting(&mut ways, &tank(side));
        assert_eq!(ways, [WreckWay::SideTorn], "{side}");
    }
}
