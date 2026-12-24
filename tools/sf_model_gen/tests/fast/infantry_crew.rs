//! WP11.13b-2: the files with two men and a gun, and what every man carries (`docs/rules/infantry_v6.md`). The second man
//! has a skeleton of his own in the same skin, so he is asked what `infantry_rig` asks the first one: that the written
//! file plays the solved pose, that his limbs reach and his boots do not slide. Beside that: the two never move as one,
//! the gun stays standing, its wheels roll with the ground and its barrel goes back only after the flash; and nothing
//! anybody carries goes through his thigh. CPU only.

use sf_model_gen::kit::{Lod, P};
use sf_model_gen::v6::infantry::clips::{Clips, FPS, LIMBS, Man, NAMES, Solved, frames};
use sf_model_gen::v6::infantry::config::{Config, Figure};
use sf_model_gen::v6::infantry::rig::{BONES, bone, names};
use sf_model_gen::v6::infantry::{all, crew, loft};
use sf_render::glam::Vec3;
use sf_render::glb::{AxisConvention, load_glb};

use crate::infantry::{MADE, everyone, men};

const IDLE: usize = 0;
const WALK: usize = 1;
const FIRE: usize = 2;
const DIE: usize = 3;

type V = [f64; 3];

fn far(a: V, b: V) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// Every file with its men, in the order of [`men`].
fn crews() -> Vec<(Figure, Vec<Config>, Vec<Man>)> {
    let (c, clips) = (Config::shipped(), Clips::shipped());
    men()
        .into_iter()
        .map(|(f, _)| {
            let own = c.crew(&f).expect("checked");
            let moves = crew(&c, &clips, &f).expect("holds");
            (f, own, moves)
        })
        .collect()
}

/// The files of two.
fn pairs() -> Vec<(Figure, Vec<Config>, Vec<Man>)> {
    let two: Vec<_> = crews().into_iter().filter(|c| c.1.len() == 2).collect();
    let stems: Vec<&str> = two.iter().map(|c| c.0.stem.as_str()).collect();
    assert_eq!(stems, ["veyran_demolition_team", "veyran_heavy_gun_team"]);
    two
}

fn poses(man: &Man, clip: usize, last: i32) -> Vec<Solved> {
    (0..=last).map(|i| man.at(clip, i)).collect()
}

/// The bake of the written file moves every bone of every man, and of the gun, to where his pose has it: the joints of the
/// second man come after those of the first, late by what the file says.
#[test]
fn every_man_of_a_file_plays_his_own_clips() {
    for ((name, bytes), (f, own, moves)) in MADE.iter().zip(crews()) {
        let m = load_glb(bytes, &AxisConvention::ENGINE).expect("loads");
        let part = m.levels[0].parts.iter().find(|p| !p.mesh.skin.is_empty());
        let b = part.expect("a skin").mesh.animation.as_deref();
        let b = b.expect("clips");
        let mut worst = 0.0f64;
        for c in &b.clips {
            let clip = NAMES.iter().position(|n| *n == c.name).expect("a clip");
            assert_eq!(c.frames as i32, frames(&moves, clip).unwrap(), "{name}");
            let mut first = 0;
            for (own, man) in own.iter().zip(&moves) {
                let joints = names(own).len();
                for (i, pose) in poses(man, clip, c.frames as i32).iter().enumerate() {
                    for j in 0..joints {
                        // A point beside the bone, so a wrong turn shows too.
                        let p: P = [0, 1, 2].map(|k| man.skeleton.at[j][k] + [100, 50, 30][k]);
                        let want = pose.carry(&man.skeleton, j, p.map(f64::from));
                        let got = b
                            .joint_matrix(c.start + i as u32, (first + j) as u32)
                            .transform_point3(Vec3::from(p.map(|v| v as f32 / 1000.0)));
                        let got = got.to_array().map(|v| f64::from(v) * 1000.0);
                        worst = worst.max(far(got, want));
                    }
                }
                first += joints;
            }
            assert_eq!(first, b.joints as usize, "{name}");
        }
        println!("{}: the bake is {worst:.4} mm off the poses", f.stem);
        assert!(worst < 0.1, "{name}: {worst}");
    }
}

/// The limits of `infantry_rig` for the second men, whose clips no test there sees.
#[test]
fn no_second_man_is_stretched_or_flips() {
    for (f, _, moves) in pairs() {
        let man = &moves[1];
        for (clip, name) in NAMES.iter().enumerate() {
            let most = match (f.stem.as_str(), clip) {
                (_, 0) => 5.0,
                (_, WALK) => 45.0,
                // The loader reaches with the round; the gunner of `infantry_rig` has the same limit.
                ("veyran_heavy_gun_team", FIRE) => 23.0,
                (_, FIRE) => 15.0,
                _ => 60.0,
            };
            let poses = poses(man, clip, frames(&moves, clip).unwrap());
            for (i, p) in poses.iter().enumerate() {
                for (limb, miss) in LIMBS.iter().zip(p.miss) {
                    let (stem, hand) = (&f.stem, limb[2]);
                    assert!(miss < 0.1, "{stem} {name} {i}: {hand} by {miss:.1} mm");
                }
            }
            for (i, two) in poses.windows(2).enumerate() {
                for (b, name_of) in BONES.iter().enumerate() {
                    let (a, z) = (two[0].turn[b], two[1].turn[b]);
                    let same: f64 = (0..4).map(|k| a[k] * z[k]).sum();
                    let turn = 2.0 * same.abs().min(1.0).acos().to_degrees();
                    let stem = &f.stem;
                    assert!(turn < most, "{stem} {name} {i}: {name_of} {turn:.1}");
                }
            }
        }
    }
}

/// While a boot of any man is on the ground its tip goes back at the speed of his walk, so it stays on its spot: two men
/// in a file walk out of step, and neither skates.
#[test]
fn no_boot_of_any_man_slides() {
    for (f, _, moves) in crews() {
        for (n, man) in moves.iter().enumerate() {
            let w = &man.moves.walk;
            let last = man.moves.frames(WALK);
            let step = w.speed() * 1000.0 / f64::from(FPS);
            let poses = poses(man, WALK, last);
            for ankle in ["ankle_l", "ankle_r"] {
                let at = man.skeleton.at[bone(ankle)];
                let tip = [at[0] + w.toe_mm, 0, at[2]].map(f64::from);
                let way: Vec<V> = poses
                    .iter()
                    .map(|p| p.carry(&man.skeleton, bone(ankle), tip))
                    .collect();
                let mut down = 0;
                for two in way.windows(2) {
                    if two[0][1] < 1.0 && two[1][1] < 1.0 {
                        let off = (two[0][0] - two[1][0] - step).abs();
                        assert!(off < 1.0, "{} man {n} {ankle}: {off:.2} mm", f.stem);
                        down += 1;
                    }
                }
                let want = last * w.stance / 1000 - 1;
                assert!(down >= want, "{} man {n} {ankle}: {down}", f.stem);
            }
        }
    }
}

/// Two men stand apart and the file is round its origin, where the ring, the click and the turn of the unit are.
#[test]
fn the_pair_has_both_figures_round_the_origin() {
    let made = all(&Config::shipped());
    for (f, _, moves) in pairs() {
        let [a, b] = [0, 1].map(|i| moves[i].skeleton.origin.map(f64::from));
        assert!(far(a, b) >= 700.0, "{}: {a:?} {b:?}", f.stem);
        let model = made.iter().find(|m| m.stem == f.stem).expect("made");
        for (lod, root) in model.lods.iter().enumerate() {
            for node in ["torso", "torso_2", "head_2", "leg_l_2", "leg_r_2"] {
                assert!(root.find(node).is_some(), "{} L{lod}: {node}", f.stem);
            }
        }
        let tris = model.lods[0].world_tris();
        for k in [0, 2] {
            let v = || tris.iter().flat_map(|t| t.v).map(|p| p[k]);
            let middle = (v().min().unwrap() + v().max().unwrap()) / 2;
            println!("{}: middle {middle} along {k}", f.stem);
            assert!(middle.abs() <= 100, "{}: {middle} along {k}", f.stem);
        }
    }
}

/// They are two men and not one twice: they walk out of step, and one is down well before the other.
#[test]
fn the_men_of_a_pair_never_move_as_one() {
    for (f, _, moves) in pairs() {
        let last = frames(&moves, WALK).unwrap();
        let step = |man: &Man, i: i32| {
            let p = man.at(WALK, i).at[bone("ankle_r")];
            [0, 1, 2].map(|k| p[k] - f64::from(man.skeleton.origin[k]))
        };
        let apart = (0..last)
            .map(|i| far(step(&moves[0], i), step(&moves[1], i)))
            .fold(0.0, f64::max);
        assert!(apart > 100.0, "{}: in step, {apart:.0} mm", f.stem);
        // The frame his head goes under a metre.
        let falls = frames(&moves, DIE).unwrap();
        let [one, two] = [0, 1].map(|n: usize| {
            (0..=falls)
                .find(|i| moves[n].at(DIE, *i).at[bone("head")][1] < 1000.0)
                .expect("he falls")
        });
        println!("{}: down at {one} and {two} of {falls}", f.stem);
        assert!(two - one >= FPS / 5, "{}: {one} and {two}", f.stem);
    }
}

/// They do not fall in one pile: where they lie their chests are a metre apart, and the gunner lies beside his gun and
/// not over its wheel.
#[test]
fn the_men_of_a_pair_lie_apart() {
    for (f, own, moves) in pairs() {
        let last = frames(&moves, DIE).unwrap();
        let [a, b] = [0, 1].map(|n: usize| moves[n].at(DIE, last).at[bone("chest")]);
        println!("{}: chests {:.0} mm apart", f.stem, far(a, b));
        assert!(far(a, b) >= 900.0, "{}: {a:?} {b:?}", f.stem);
        if !moves[0].moves.stands {
            continue;
        }
        let wheel = own[0].parts.iter().find(|p| p.name == "wheel_l").unwrap();
        let back = loft(&own[0], wheel, Lod(0)).tris;
        let back = back.iter().flat_map(|t| t.v).map(|p| p[0]).min().unwrap();
        let end = moves[0].at(DIE, last);
        // His hands lie before his head.
        for b in ["head", "hand_l", "hand_r"] {
            let x = end.at[bone(b)][0];
            println!("  {b} at {x:.0}, the wheel from {back}");
            assert!(x < f64::from(back), "{b}: {x} {back}");
        }
    }
}

fn gun() -> (Config, Man) {
    let (_, mut own, mut moves) = pairs().pop().expect("the gun team");
    (own.swap_remove(0), moves.swap_remove(0))
}

/// The gun stands on the ground: it does not sway with the gunner, does not leave the ground in the walk (the unit takes it
/// along) and is still there when he has fallen. The shot pushes it back a little and it comes home.
#[test]
fn the_gun_stands_while_the_crew_moves_and_falls() {
    let (c, man) = gun();
    let (s, on) = (&man.skeleton, bone("rifle"));
    let mouth = c.muzzle_at().expect("armed").map(f64::from);
    for (clip, name) in NAMES.iter().enumerate() {
        let off: Vec<f64> = poses(&man, clip, man.moves.frames(clip))
            .iter()
            .map(|p| far(p.carry(s, on, mouth), mouth))
            .collect();
        let most = off.iter().fold(0.0f64, |a, b| a.max(*b));
        if clip == FIRE {
            assert!((10.0..60.0).contains(&most), "{name}: {most}");
            assert!(off[off.len() - 1] < 0.01);
        } else {
            assert!(most < 0.01, "{name}: the gun moves {most} mm");
        }
    }
    // The fall starts with his hands on the bar, where every other clip has them.
    for hand in ["hand_l", "hand_r"] {
        let [idle, die] = [IDLE, DIE].map(|clip| man.at(clip, 0).at[bone(hand)]);
        assert!(far(idle, die) < 1.0, "{hand}: {idle:?} {die:?}");
    }
}

/// The barrel goes back along itself by a quarter of a metre, after the flash is over, and comes home.
#[test]
fn the_barrel_goes_back_only_after_the_flash() {
    let (c, man) = gun();
    let (s, barrel) = (&man.skeleton, BONES.len());
    assert_eq!(names(&c)[barrel], "barrel");
    let mouth = c.muzzle_at().expect("armed").map(f64::from);
    let poses = poses(&man, FIRE, man.moves.frames(FIRE));
    let at: Vec<V> = poses.iter().map(|p| p.carry(s, barrel, mouth)).collect();
    // The flash shows for 0.08 s (`effects.ron`), 2.4 frames.
    for p in &at[..=3] {
        assert!(far(*p, mouth) < 1.0, "{p:?}");
    }
    let back = at.iter().map(|p| mouth[0] - p[0]).fold(0.0, f64::max);
    assert!((230.0..320.0).contains(&back), "{back}");
    assert!(at.iter().all(|p| (p[1] - mouth[1]).abs() < 5.0));
    assert!(far(at[at.len() - 1], mouth) < 0.01);
    // Slid along the cradle, not moved with the whole gun.
    let slid = poses
        .iter()
        .map(|p| far(p.carry(s, barrel, mouth), p.carry(s, bone("rifle"), mouth)))
        .fold(0.0, f64::max);
    assert!((200.0..260.0).contains(&slid), "{slid}");
}

/// The rim of a wheel goes round as fast as the ground goes by, forwards, and at the end of the walk loop the wheel looks as
/// at its start: every corner of it has another one in its place.
#[test]
fn the_wheels_roll_with_the_ground() {
    let (c, man) = gun();
    let (s, wheels) = (&man.skeleton, BONES.len() + 1);
    assert_eq!(names(&c)[wheels], "wheels");
    let axle = s.at[wheels].map(f64::from);
    let last = man.moves.frames(WALK);
    let poses = poses(&man, WALK, last);
    let ground = man.moves.walk.speed() * 1000.0 / f64::from(FPS);
    let foot = [axle[0], 0.0, axle[2]];
    let way: Vec<V> = poses.iter().map(|p| p.carry(s, wheels, foot)).collect();
    // From the ground it goes back under the gun first.
    assert!(way[1][0] < way[0][0] - 50.0, "{:?}", way[1]);
    let round: f64 = way
        .windows(2)
        .map(|w| 2.0 * axle[1] * (far(w[0], w[1]) / 2.0 / axle[1]).asin())
        .sum();
    let ground = ground * f64::from(last);
    println!("the rim goes {round:.0} mm, the ground {ground:.0} mm");
    assert!((round - ground).abs() < 0.01 * ground, "{round} {ground}");
    for name in ["wheel_l", "wheel_r"] {
        let p = c.parts.iter().find(|p| p.name == name).expect(name);
        for lod in 0..2u8 {
            let corners: Vec<V> = loft(&c, p, Lod(lod))
                .tris
                .iter()
                .flat_map(|t| t.v)
                .map(|v| v.map(f64::from))
                .collect();
            for v in &corners {
                let end = poses[last as usize].carry(s, wheels, *v);
                let near = corners
                    .iter()
                    .map(|o| far(*o, end))
                    .fold(f64::MAX, f64::min);
                assert!(near < 2.0, "{name} L{lod}: {v:?} ends {near:.1} mm off");
            }
        }
    }
}

/// Two men whose loops are not equally long would drift apart: refused.
#[test]
fn men_with_loops_of_two_lengths_are_refused() {
    let crews = crews();
    let of = |role: &str| {
        let c = crews.iter().find(|c| c.0.role == role).expect(role);
        c.2[0].clone()
    };
    let e = frames(&[of("scout"), of("rifleman")], WALK).expect_err("500 and 600 ms");
    assert!(e.contains("walk: the two men"), "{e}");
}

/// How far, mm, something a man carries may go into his thigh, by role; not named: not at all. Each is what he measures in
/// the fall, a little over. WP11.13b-2 brought the engineer's case from 98 to 25 and the scout's satchel from 92 to none.
fn through(role: &str) -> f64 {
    match role {
        "rifleman" => 22.0,
        "rocket_trooper" => 78.0,
        "engineer" => 26.0,
        // The bag, in the fall, by the thickness of its cloth.
        "medic" => 3.0,
        // The round passes over his thigh on its way down.
        "heavy_gun_loader" => 1.0,
        _ => 0.0,
    }
}

/// What a man carries does not go through his thighs, in any frame of any clip: the case and the satchel, the rifle, the
/// charge, the round. A thigh is a cone from hip to knee, 112 to 90 mm thick as the leg is lofted.
#[test]
fn nothing_he_carries_goes_through_a_thigh() {
    let men: Vec<Man> = crews().into_iter().flat_map(|c| c.2).collect();
    let mut bad = Vec::new();
    for ((f, c), man) in everyone().into_iter().zip(men) {
        // The gun stands beside him; `the_gun_stands_while_the_crew_moves_and_falls`.
        if man.moves.stands {
            continue;
        }
        let s = &man.skeleton;
        // The corners and the middles of the sides and faces of what he carries, with the bone it is rigid on.
        let mut points: Vec<(String, usize, V)> = Vec::new();
        for p in &c.parts {
            let bag = ["satchel", "aid_bag"].contains(&p.name.as_str());
            if !(bag || p.bones == ["rifle"]) || p.name.contains("handle") {
                continue;
            }
            let on = bone(&p.bones[0]);
            for t in loft(&c, p, Lod(0)).tris {
                let v = t.v.map(|v| v.map(f64::from));
                let mix =
                    |w: V| -> V { [0, 1, 2].map(|k| (0..3).map(|i| w[i] * v[i][k]).sum::<f64>()) };
                for w in [
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [0.5, 0.5, 0.0],
                    [0.5, 0.0, 0.5],
                    [0.0, 0.5, 0.5],
                    [1.0 / 3.0; 3],
                ] {
                    points.push((p.name.clone(), on, mix(w)));
                }
            }
        }
        for (clip, name) in NAMES.iter().enumerate() {
            let mut worst = (f64::MAX, String::new());
            for (i, pose) in poses(&man, clip, man.moves.frames(clip)).iter().enumerate() {
                for (part, on, p) in &points {
                    let at = pose.carry(s, *on, *p);
                    for [hip, knee] in [["hip_l", "knee_l"], ["hip_r", "knee_r"]] {
                        let (a, b) = (pose.at[bone(hip)], pose.at[bone(knee)]);
                        let d: V = [0, 1, 2].map(|k| b[k] - a[k]);
                        let len = d.iter().map(|v| v * v).sum::<f64>();
                        let t = (0..3).map(|k| (at[k] - a[k]) * d[k]).sum::<f64>() / len;
                        let t = t.clamp(0.0, 1.0);
                        let free = far(at, [0, 1, 2].map(|k| a[k] + d[k] * t)) - (112.0 - 22.0 * t);
                        if free < worst.0 {
                            worst = (free, format!("{part} at frame {i}"));
                        }
                    }
                }
            }
            println!("{} {name}: {:.0} mm free, {}", f.stem, worst.0, worst.1);
            if worst.0 < -through(&f.role) {
                bad.push(format!("{} {name}: {:.0} mm, {}", f.stem, worst.0, worst.1));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
