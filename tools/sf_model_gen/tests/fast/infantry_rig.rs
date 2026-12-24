//! WP11.13c: the skeleton, the weights and the clips of the soldiers of set v6 (`src/v6/infantry/{rig,clips}.rs`,
//! `assets/design/infantry_clips_v6.ron`, `docs/rules/infantry_v6.md`). What the engine plays is judged on what the engine
//! makes of the files: the written bytes go through its loader, which bakes the clips, and the tests move the vertices
//! with its own `skin_point`. The rest pose and the image are those of the figure without a skeleton. CPU only.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use sf_model_gen::kit::{Lod, Mat, P, PLAIN, Tri};
use sf_model_gen::paint::charts::{Atlas, FlatLevel};
use sf_model_gen::paint::out::{Skin, glb_bytes_skinned};
use sf_model_gen::v6::infantry::clips::{CLIPS_RON, Clips, FPS, LIMBS, Moves, NAMES};
use sf_model_gen::v6::infantry::config::{Config, Does, Figure, INFANTRY_RON};
use sf_model_gen::v6::infantry::rig::{
    BONES, Skeleton, bone, corners, hang, influence, names, skeleton,
};
use sf_model_gen::v6::infantry::{loft, model, paint_static, ring_corners};
use sf_render::glam::Vec3;
use sf_render::glb::{AxisConvention, LoadedModel, bounds_of, load_glb};
use sf_render::mesh::MeshData;
use sf_render::skin::{AnimInstance, BAKE_FPS, BakedAnimation, BakedClip, SkinVertex, skin_point};

use crate::infantry::{MADE, everyone, men, nearest};

const IDLE: usize = 0;
const WALK: usize = 1;
const FIRE: usize = 2;
const DIE: usize = 3;

/// The files as the engine loads them, in the order of [`men`].
static LOADED: LazyLock<Vec<LoadedModel>> = LazyLock::new(|| {
    MADE.iter()
        .map(|(name, bytes)| load_glb(bytes, &AxisConvention::ENGINE).expect(name))
        .collect()
});

/// The skinned mesh of a level.
fn skin(m: &LoadedModel, lod: usize) -> &MeshData {
    let mut parts = m.levels[lod]
        .parts
        .iter()
        .filter(|p| !p.mesh.vertices.is_empty());
    let one = parts.next().expect("a mesh");
    assert!(parts.next().is_none(), "{} L{lod}: a second mesh", m.name);
    assert_eq!(one.mesh.skin.len(), one.mesh.vertices.len());
    &one.mesh
}

fn baked(m: &LoadedModel) -> &BakedAnimation {
    skin(m, 0).animation.as_deref().expect("clips")
}

/// The clips a man has, as numbers of [`NAMES`]: all of them, but one without a weapon does not fire.
fn clips_of(b: &BakedAnimation) -> Vec<usize> {
    let has = |n: &str| b.clips.iter().any(|c| c.name == n);
    (0..NAMES.len()).filter(|i| has(NAMES[*i])).collect()
}

/// A clip of [`NAMES`] in the bake.
fn clip_at(b: &BakedAnimation, clip: usize) -> &BakedClip {
    let mut found = b.clips.iter().filter(|c| c.name == NAMES[clip]);
    found.next().expect(NAMES[clip])
}

/// A man, the file as his role needs it, his skeleton and clips, and what the engine loaded of him.
struct Man {
    f: Figure,
    c: Config,
    s: Skeleton,
    moves: Moves,
    m: &'static LoadedModel,
}

fn squad() -> Vec<Man> {
    let clips = Clips::shipped();
    let own = |((f, c), m): ((Figure, Config), &'static LoadedModel)| Man {
        s: skeleton(&c),
        moves: clips.of(&c.roles[&f.role].hold).expect("a hold"),
        f,
        c,
        m,
    };
    men().into_iter().zip(LOADED.iter()).map(own).collect()
}

/// The limits of the fall and the shot. The start values are those of WP11.13c; a man who needs a wider one is named, and
/// it is a little over what he measures (the tests print it). `fire_turn`, `lowest` and `right` are wider because of what
/// he holds. `open` is wider for all eight, the riflemen too, because WP11.13b-1 changed the shape of the men: the
/// riflemen went from 0.32 (Meridian) and 0.40 (Veyran) per mille to 1.16 and 1.73. Accepted: the worst single view shows
/// 43 square centimetres, under two pixels at the start zoom, for a moment in the fall.
struct Room {
    /// The most a bone turns from one frame of `fire` to the next, degrees.
    fire_turn: f64,
    /// The lowest point of the fall, metres.
    lowest: f32,
    /// How high the middle of what he held lies at the end, metres.
    held: f32,
    /// The share of open ends in the fall at level 0, per mille.
    open: f64,
    /// How far the box of all poses goes to his right, metres.
    right: f32,
    /// And to his left, ahead of him and behind him.
    left: f32,
    ahead: f32,
    behind: f32,
    /// The diagonal of the box of the stance, metres.
    stance: f32,
    /// How high he lies, metres, and the least share of him under 0.3 m, per cent.
    lies: (f32, usize),
}

fn room(stem: &str) -> Room {
    let mut r = Room {
        fire_turn: 15.0,
        lowest: -0.035,
        held: 0.12,
        open: 1.0,
        right: 0.8,
        left: 0.8,
        ahead: 1.1,
        behind: 1.1,
        stance: 2.6,
        lies: (0.6, 75),
    };
    match stem {
        // Measured (the tests print it); each a little over.
        "meridian_rocket_trooper" => {
            (r.fire_turn, r.lowest, r.open, r.right) = (23.0, -0.042, 1.3, 0.85)
        }
        "veyran_rocket_trooper" => (r.fire_turn, r.open, r.right) = (23.0, 1.8, 0.9),
        // The cable drum on the back of an engineer stands up when he lies.
        "meridian_engineer" => (r.open, r.lies) = (1.3, (0.78, 65)),
        "veyran_engineer" => (r.open, r.lies) = (1.8, (0.78, 65)),
        "meridian_rifleman" => r.open = 1.3,
        "veyran_rifleman" => r.open = 1.8,
        "meridian_scout" => (r.fire_turn, r.open) = (24.0, 1.3),
        "veyran_scout" => (r.fire_turn, r.open) = (24.0, 1.8),
        // WP11.13b-2, from a copy of the solver in another language; `open` is MEASURE(phase 2).
        // His rifle lies 1.30 m ahead of him.
        "meridian_sniper" => (r.open, r.ahead) = (1.3, 1.33),
        // The box on his back stands up when he lies.
        "veyran_medic" => (r.open, r.lies) = (1.8, (0.72, 70)),
        // So do the spade and the reel.
        "veyran_combat_engineer" => {
            (r.open, r.fire_turn, r.lies) = (1.8, 18.0, (0.86, 71));
        }
        // The case and the box stand beside him.
        "neutral_civilian" => (r.held, r.right) = (0.39, 0.92),
        "neutral_technician" => (r.held, r.right, r.lies) = (0.26, 0.87, (0.75, 75)),
        // Two men, 0.8 m apart; the charge lies on its side.
        "veyran_demolition_team" => {
            (r.open, r.held, r.lies) = (1.8, 0.23, (0.75, 75));
            (r.left, r.right, r.stance) = (0.95, 1.61, 2.8);
        }
        // Two men and the gun they stand behind.
        "veyran_heavy_gun_team" => {
            (r.open, r.fire_turn) = (1.8, 23.0);
            (r.left, r.right, r.behind, r.stance) = (0.96, 0.98, 1.45, 2.95);
        }
        _ => {}
    }
    r
}

/// Every man with every clip he has.
fn each_clip(squad: &[Man]) -> impl Iterator<Item = (&Man, usize)> {
    squad.iter().flat_map(|man| {
        clips_of(baked(man.m))
            .into_iter()
            .map(move |clip| (man, clip))
    })
}

/// The baked frame `i` of a clip.
fn row(b: &BakedAnimation, clip: usize, i: u32) -> AnimInstance {
    let c = clip_at(b, clip);
    assert!(i <= c.frames);
    AnimInstance {
        start: c.start,
        frames: c.frames,
        pos: i as f32,
        tone: 0.0,
    }
}

/// Where a point of the stance fixed to a bone is in a frame, metres.
fn carried(b: &BakedAnimation, clip: usize, i: u32, on: &str, p: P) -> Vec3 {
    carried_on(b, clip, i, bone(on), p)
}

/// The same by the number of the joint: what is no bone of [`BONES`] has no name of its own.
fn carried_on(b: &BakedAnimation, clip: usize, i: u32, joint: usize, p: P) -> Vec3 {
    let at = clip_at(b, clip).start + i;
    b.joint_matrix(at, joint as u32)
        .transform_point3(Vec3::from(p.map(|v| v as f32 / 1000.0)))
}

fn posed(mesh: &MeshData, at: AnimInstance) -> Vec<Vec3> {
    let b = mesh.animation.as_deref().expect("clips");
    mesh.vertices
        .iter()
        .zip(&mesh.skin)
        .map(|(v, s)| skin_point(b, s, v.position, at))
        .collect()
}

fn shipped() -> (Config, Skeleton) {
    let c = Config::shipped();
    let s = skeleton(&c);
    (c, s)
}

#[test]
fn the_skeleton_is_these_joints() {
    let (c, s) = shipped();
    let found: Vec<(&str, &str, &str)> = c
        .bones
        .iter()
        .map(|b| (b.name.as_str(), b.at.as_str(), b.on.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("root", "pelvis", ""),
            ("pelvis", "pelvis", "root"),
            ("chest", "waist", "pelvis"),
            ("head", "neck", "chest"),
            ("shoulder_l", "shoulder_l", "chest"),
            ("elbow_l", "elbow_l", "shoulder_l"),
            ("hand_l", "hand_l", "elbow_l"),
            ("shoulder_r", "shoulder_r", "chest"),
            ("elbow_r", "elbow_r", "shoulder_r"),
            ("hand_r", "hand_r", "elbow_r"),
            ("hip_l", "hip_l", "pelvis"),
            ("knee_l", "knee_l", "hip_l"),
            ("ankle_l", "ankle_l", "knee_l"),
            ("hip_r", "hip_r", "pelvis"),
            ("knee_r", "knee_r", "hip_r"),
            ("ankle_r", "ankle_r", "knee_r"),
            ("rifle", "grip", "root"),
        ]
    );
    assert_eq!(s.at[bone("root")][1], 0, "the root is on the ground");
    // In the file the bones are called `j_<bone>`: the mesh nodes have a `head` too.
    for (name, bytes) in MADE.iter() {
        let text = String::from_utf8_lossy(bytes);
        for b in BONES {
            let node = format!("\"name\":\"j_{b}\"");
            assert_eq!(text.matches(&node).count(), 1, "{name}: {b}");
        }
    }
}

#[test]
fn every_vertex_has_at_most_two_joints_and_weights_that_sum_to_one() {
    let men = everyone();
    let mut shared = 0;
    for (c, p) in men
        .iter()
        .flat_map(|(_, c)| c.parts.iter().map(move |p| (c, p)))
    {
        for lod in 0..3 {
            for (at, (_, weights)) in corners(c, p, Lod(lod)).expect("checked") {
                let sum: f32 = weights.iter().sum();
                assert!((sum - 1.0).abs() < 1e-6, "{} {at:?}: {sum}", p.name);
                shared += usize::from(weights.iter().filter(|w| **w > 0.0).count() == 2);
            }
        }
    }
    assert!(shared > 0, "nothing bends");
    // What the engine reads from the files, at every level. (That the weights sum to 255 is the loader's own rule.)
    for m in LOADED.iter() {
        for lod in 0..3 {
            for s in &skin(m, lod).skin {
                assert!(s.weights.iter().filter(|w| **w > 0).count() <= 2);
            }
        }
    }
}

/// More than the joints of any file: two men and the gear of a gun are 36.
const MOST_JOINTS: usize = 40;

/// Every vertex of the written files hangs on what the rig says for its place: the file goes through the engine's loader,
/// each vertex is looked up by its place among the corners of the parts the figure wears, and joint for joint the
/// weights agree within a step of the byte they are stored in. Two parts may have a corner in one place; the vertex must
/// then agree with one of them.
#[test]
fn every_vertex_of_the_files_hangs_on_what_the_rig_says() {
    let per_joint = |pairs: &mut dyn Iterator<Item = (u8, f32)>| {
        let mut out = [0.0f32; MOST_JOINTS];
        for (j, w) in pairs {
            out[usize::from(j)] += w;
        }
        out
    };
    let shipped = Config::shipped();
    for Man { f, m, .. } in squad() {
        let crew = shipped.crew(&f).expect("checked");
        for lod in 0..3u8 {
            let mut want = std::collections::BTreeMap::<P, Vec<[f32; MOST_JOINTS]>>::new();
            // The joints of the second man come after those of the first.
            let mut first = 0u8;
            for c in &crew {
                for p in &c.parts {
                    for (at, (j, w)) in corners(c, p, Lod(lod)).expect("checked") {
                        let one = per_joint(&mut j.map(|j| j + first).into_iter().zip(w));
                        want.entry(at).or_default().push(one);
                    }
                }
                first += names(c).len() as u8;
            }
            let mesh = skin(m, usize::from(lod));
            for (v, s) in mesh.vertices.iter().zip(&mesh.skin) {
                let at: P = v.position.map(|x| (x * 1000.0).round() as i32);
                let has = per_joint(
                    &mut s
                        .joints
                        .into_iter()
                        .zip(s.weights.map(|w| f32::from(w) / 255.0)),
                );
                let rig = want
                    .get(&at)
                    .unwrap_or_else(|| panic!("{} L{lod}: {at:?} is on no ring", m.name));
                assert!(
                    rig.iter()
                        .any(|r| r.iter().zip(&has).all(|(a, b)| (a - b).abs() < 1.1 / 255.0)),
                    "{} L{lod} {at:?}: {has:?}, the rig says {rig:?}",
                    m.name
                );
            }
        }
    }
}

/// A corner is found by its place. A mesh with a corner no ring has is refused, and so is a file in which two rings of a
/// part share one (the wrong weights would go unseen).
#[test]
fn a_corner_that_cannot_be_told_is_refused() {
    let (c, _) = shipped();
    let part = |name: &str| c.parts.iter().find(|p| p.name == name).expect(name);
    let of = corners(&c, part("leg_l"), Lod(1)).expect("checked");
    assert!(hang(&of, &loft(&c, part("leg_l"), Lod(1))).is_ok());
    let e = hang(&of, &loft(&c, part("arm_l"), Lod(1))).expect_err("another part");
    assert!(e.contains("is on no ring"), "{e}");
    // A square tube that turns a right angle as far from its end as it is thick inside: the inner corner of the bend is
    // the corner of the end. A millimetre longer and it is not.
    let text = INFANTRY_RON.replace("\r\n", "\n");
    let from = text.find("(name: \"canteen\"").expect("the canteen");
    let until = from + text[from..].find("        ]),\n").expect("its end") + "        ]),\n".len();
    let bent = |up: i32| {
        let ring = |x: i32, y: i32| {
            format!("(j: \"waist\", d: ({x}, {y}, 0), r: (50, 50), lod: 0, mat: \"leather\"),")
        };
        let part = format!(
            "(name: \"canteen\", node: \"torso\", group: \"webbing\", bones: [\"pelvis\"], sides: (4, 0, 0), up: (0, 0, 1), rings: [{}{}{}]),\n",
            ring(0, 0),
            ring(0, up),
            ring(200, up)
        );
        Config::parse(&format!("{}{part}{}", &text[..from], &text[until..]))
    };
    let e = bent(50).expect_err("two rings share a corner");
    assert!(
        e.starts_with("parts.canteen.rings: kept ring 1 has a corner on one of a ring before it"),
        "{e}"
    );
    assert!(bent(52).is_ok());
}

/// A reader ignores the node of a skinned mesh, so a node off the origin would move the skin unseen: the writer refuses it.
#[test]
#[should_panic(expected = "the node `torso` of a skinned mesh stands at [0, 10, 0]")]
fn a_skinned_mesh_on_a_node_off_the_origin_is_refused() {
    let c = Config::shipped();
    let figure = model(&c, &c.figures[0]);
    let mut levels: Vec<FlatLevel> = figure.lods.iter().map(FlatLevel::new).collect();
    let atlas = Atlas::build(&levels, &sf_model_gen::paint::Config::shipped());
    let torso = levels[0].nodes.iter_mut().find(|n| n.name == "torso");
    torso.expect("the torso").origin = [0, 10, 0];
    let skin = Skin {
        joints: Vec::new(),
        influence: &|_, _, _| [([0; 4], [1.0, 0.0, 0.0, 0.0]); 3],
        clips: Vec::new(),
    };
    glb_bytes_skinned("off", &levels, &atlas, &[], 0.5, &skin);
}

/// No open end shows in a clip either: a limb that swings or a man who lies turns ends to the camera that the stance
/// hides. The posed triangles of every third frame, at the three levels, from the pitch of the game and eight headings;
/// the share of cells whose nearest surface is a back face (the measure of
/// `infantry::no_open_end_shows_to_the_game_camera`). Standing, jogging and firing the limit is 1 per mille at level 0 (in the fall that of
/// [`room`]), 2 at level 1 (the hip tops), 3 at level 2.
/// The dead man shows the neck skirt of the Veyran helmet from inside at level 1 (6.5 per mille), and at level 2 the open
/// foot of the jacket, the pack and the legs (63): there is no triangle left to close them, and a man is under 12 pixels
/// tall there.
#[test]
fn no_open_end_shows_in_any_clip() {
    let mut bad = Vec::new();
    for m in LOADED.iter() {
        for lod in 0..3 {
            let mesh = skin(m, lod);
            for clip in clips_of(baked(m)) {
                let name = NAMES[clip];
                let mut worst = (0.0f64, 0);
                for i in
                    (0..=clip_at(baked(m), clip).frames).step_by(if clip == IDLE { 15 } else { 3 })
                {
                    let at = posed(mesh, row(baked(m), clip, i));
                    let tris: Vec<Tri> = mesh
                        .indices
                        .chunks_exact(3)
                        .map(|t| Tri {
                            v: [t[0], t[1], t[2]]
                                .map(|k| (at[k as usize] * 1000.0).round().as_ivec3().to_array()),
                            mat: Mat(0),
                            tone: PLAIN,
                            lathed: false,
                        })
                        .collect();
                    let parts = [(0, tris)];
                    let (mut all, mut back) = (0usize, 0usize);
                    for heading in 0..8 {
                        let near = nearest(&parts, 52.6, f64::from(heading) * 45.0 + 20.0);
                        all += near.len();
                        back += near.values().filter(|c| !c.1).count();
                    }
                    let share = back as f64 * 1000.0 / all as f64;
                    if share > worst.0 {
                        worst = (share, i);
                    }
                }
                println!(
                    "{} L{lod} {name}: {:.2} per mille at frame {}",
                    m.name, worst.0, worst.1
                );
                let most = match (lod, clip == DIE) {
                    (0, false) => 1.0,
                    (0, true) => room(&m.name).open,
                    (1, false) => 2.0,
                    (1, true) => 8.0,
                    (_, false) => 3.0,
                    (_, true) => 70.0,
                };
                if worst.0 > most {
                    bad.push(format!("{} L{lod} {name}: {worst:?}", m.name));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn a_ring_at_a_joint_is_shared_and_one_inside_a_bone_is_rigid() {
    let (c, s) = shipped();
    let part = |name: &str| c.parts.iter().find(|p| p.name == name).expect(name);
    let leg = part("leg_l");
    let (hip, knee) = (s.at[bone("hip_l")], s.at[bone("knee_l")]);
    let (h, k) = (bone("hip_l") as u8, bone("knee_l") as u8);
    assert_eq!(
        influence(&c, &leg.bones, knee),
        ([h, k, 0, 0], [0.5, 0.5, 0.0, 0.0])
    );
    let middle: P = [0, 1, 2].map(|q| (hip[q] + knee[q]) / 2);
    assert_eq!(
        influence(&c, &leg.bones, middle),
        ([h, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
    );
    // Half the blend down the shin: three quarters of the knee.
    let ankle = s.at[bone("ankle_l")];
    let shin = [0, 1, 2].map(|q| f64::from(ankle[q] - knee[q]));
    let len = shin.iter().map(|v| v * v).sum::<f64>().sqrt();
    let down: P =
        [0, 1, 2].map(|q| knee[q] + (shin[q] / len * f64::from(c.blend_mm) / 2.0).round() as i32);
    let (joints, w) = influence(&c, &leg.bones, down);
    assert_eq!(joints, [h, k, 0, 0]);
    assert!((w[1] - 0.75).abs() < 0.02, "{w:?}");
    // A part on one bone rides on that bone wherever a ring is.
    let head = bone("head") as u8;
    assert_eq!(
        influence(&c, &part("nose").bones, knee),
        ([head, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
    );
    // All corners of a ring hang on the same.
    for ring in ring_corners(&c, leg, Lod(0)) {
        let of = corners(&c, leg, Lod(0)).expect("checked");
        assert!(ring.iter().all(|p| of[p] == of[&ring[0]]));
    }
}

/// The skeleton adds nothing to what stands there: the same vertices with the same place in the same image as the figure
/// written without one, and the rest row of the bake leaves them where they are.
#[test]
fn the_rest_pose_and_the_image_are_those_of_the_static_figure() {
    let c = Config::shipped();
    let mut figures: Vec<&Figure> = c.figures.iter().collect();
    figures.sort_by(|a, b| a.stem.cmp(&b.stem));
    for (m, f) in LOADED.iter().zip(figures) {
        let still = load_glb(&paint_static(&c, f), &AxisConvention::ENGINE).expect("loads");
        for lod in 0..3 {
            // Tenths of a millimetre, and 1/4096 of the image.
            let key = |p: Vec3, uv: [f32; 2]| {
                (
                    (p * 10_000.0).round().as_ivec3().to_array(),
                    uv.map(|v| (v * 4096.0).round() as i32),
                )
            };
            let mesh = skin(m, lod);
            let mut a: Vec<_> = posed(mesh, AnimInstance::REST)
                .into_iter()
                .zip(&mesh.uvs)
                .map(|(p, uv)| key(p, *uv))
                .collect();
            let mut b = Vec::new();
            for p in &still.levels[lod].parts {
                assert!(p.parent.is_none(), "the parts stand side by side");
                for (v, uv) in p.mesh.vertices.iter().zip(&p.mesh.uvs) {
                    b.push(key(p.rest.transform_point3(Vec3::from(v.position)), *uv));
                }
            }
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a.len(), b.len(), "{} L{lod}", m.name);
            assert!(a == b, "{} L{lod}: a vertex moved", m.name);
            let image = still.levels[lod]
                .parts
                .iter()
                .find_map(|p| p.mesh.texture.clone())
                .expect("an image");
            assert!(mesh.texture.as_ref() == Some(&image), "{} L{lod}", m.name);
        }
    }
}

/// The jog fits the ground: the numbers of the clip, of the look file and of the unit are one speed, and the tip of a boot
/// that is on the ground stays on its spot there while the man goes on.
#[test]
fn the_walk_is_planted_at_the_units_speed() {
    let defs = sf_data::units::UnitDefs::embedded();
    let units = defs.sim_units();
    let look = sf_data::anim_look::AnimLook::embedded();
    for Man { f, s, moves, m, .. } in squad() {
        let kind = defs.kind_of(&f.role).expect("the role");
        let unit = units.iter().find(|u| u.kind == kind).expect("the unit");
        // Cells a tick in 16.16 fixed point; a cell is 4 m and a tick 50 ms.
        let speed = unit.speed_per_tick.raw() as f64 / 65_536.0 * 4.0 * 20.0;
        let (want, planted) = match f.role.as_str() {
            "scout" => (5.2, 5),
            "heavy_gun_team" | "civilian" | "technician" => (2.4, 9),
            _ => (2.8, 9),
        };
        assert!((speed - want).abs() < 0.01, "{}: {speed}", f.stem);
        let walk = &moves.walk;
        assert!((walk.speed() - speed).abs() < 0.01, "{}: {speed}", f.stem);
        let own = f64::from(look.stride_speed_of(&format!("set_v6/{}.glb", f.stem)));
        assert!((walk.speed() - own).abs() < 1e-3, "{}: {own}", f.stem);
        let frames = moves.frames(WALK) as u32;
        let b = baked(m);
        // The left foot lands half a cycle later: in a cycle of an odd number of frames between two of them, so it is on
        // the ground from the first frame after that. Both are followed in quarters of a frame, mixed as the shader does.
        for (ankle, lands) in [("ankle_r", 0.0), ("ankle_l", f64::from(frames) / 2.0)] {
            let at = s.at[bone(ankle)];
            let tip = [at[0] + walk.toe_mm, 0, at[2]];
            let mut first: Option<Vec3> = None;
            let mut on_ground = 0;
            let boot = SkinVertex {
                joints: [bone(ankle) as u8, 0, 0, 0],
                weights: [255, 0, 0, 0],
            };
            let from = lands.ceil();
            // A cycle and the phase in it at which the boot leaves the ground, in frames.
            let until = lands + f64::from(frames) * f64::from(walk.stance) / 1000.0;
            let (mut most, mut quarter) = (0.0f32, 0u32);
            // The last whole frame on the ground; a hair of room, because the phase is a division.
            while from + f64::from(quarter) / 4.0 <= (until + 1e-6).floor() {
                let pos = from + f64::from(quarter) / 4.0;
                let mut at = row(b, WALK, 0);
                at.pos = (pos % f64::from(frames)) as f32;
                let p = skin_point(b, &boot, tip.map(|v| v as f32 / 1000.0), at)
                    + Vec3::X * walk.speed() as f32 * (pos / f64::from(FPS)) as f32;
                let slide = p.distance(*first.get_or_insert(p));
                assert!(slide < 0.001, "{} {ankle} at {pos}: {slide}", m.name);
                assert!(p.y.abs() < 0.001, "{} {ankle} at {pos}: {p}", m.name);
                most = most.max(slide);
                on_ground += u32::from(quarter.is_multiple_of(4));
                quarter += 1;
            }
            println!("{} {ankle}: slides {most:.5} m at most", m.name);
            assert_eq!(on_ground, planted, "{} {ankle}: on the ground", f.stem);
            // And in the air it is lifted.
            let top = (0..frames)
                .map(|i| carried(b, WALK, i, ankle, at).y)
                .fold(0.0, f32::max);
            assert!(top > 0.25, "{} {ankle}: {top}", m.name);
        }
    }
}

#[test]
fn the_loops_close() {
    for Man {
        c: own,
        s,
        moves,
        m,
        ..
    } in squad()
    {
        let b = baked(m);
        for clip in [IDLE, WALK] {
            let c = clip_at(b, clip);
            for j in 0..b.joints {
                // A wheel ends a round of the walk a number of eighths further, which looks the same
                // (`infantry_crew::the_wheels_roll_with_the_ground`).
                let gear = (j as usize).checked_sub(BONES.len());
                if gear.and_then(|g| own.gear.get(g)).map(|g| g.does) == Some(Does::Rolls) {
                    continue;
                }
                let (first, last) = (
                    b.joint_matrix(c.start, j),
                    b.joint_matrix(c.start + c.frames, j),
                );
                assert!(
                    first.abs_diff_eq(last, 1e-5),
                    "{} {}: joint {j}",
                    m.name,
                    c.name
                );
            }
        }
        // They move: the idle man too, by more than a pixel of the start zoom at the barrel.
        // A gun that stands does not: the head of its gunner.
        let (on, tip) = if moves.stands {
            ("head", s.at[bone("head")])
        } else {
            ("rifle", own.tip())
        };
        for clip in [IDLE, WALK] {
            let far = (0..=clip_at(b, clip).frames)
                .map(|i| carried(b, clip, i, on, tip).distance(carried(b, clip, 0, on, tip)))
                .fold(0.0, f32::max);
            assert!(far > 0.05, "{} {}: {far}", m.name, NAMES[clip]);
        }
    }
}

#[test]
fn no_leg_or_arm_is_stretched_in_any_frame() {
    // The second men too: `infantry_crew::no_second_man_is_stretched_or_flips`.
    let squad = squad();
    for (Man { f, c, s, moves, .. }, clip) in each_clip(&squad) {
        let name = NAMES[clip];
        for i in 0..=moves.frames(clip) {
            let p = moves.solve(s, c.tip(), clip, i);
            for (limb, miss) in LIMBS.iter().zip(p.miss) {
                // A gunner who falls is torn off the bar of his gun: his arms trail behind his hands' way for a moment.
                let most = if moves.stands && clip == DIE && limb[2].starts_with("hand") {
                    145.0
                } else {
                    0.1
                };
                assert!(
                    miss < most,
                    "{} {name} frame {i}: {} misses by {miss:.1} mm",
                    f.stem,
                    limb[2]
                );
            }
        }
    }
}

#[test]
fn nothing_goes_under_the_ground_and_the_dead_man_lies_on_it() {
    for Man { c, moves, m, .. } in squad() {
        let mesh = skin(m, 0);
        let b = baked(m);
        let mut lowest = [f32::MAX; 4];
        for clip in clips_of(b) {
            let low = &mut lowest[clip];
            for i in 0..=clip_at(b, clip).frames {
                for p in posed(mesh, row(b, clip, i)) {
                    *low = low.min(p.y);
                }
            }
        }
        println!("{}: lowest point per clip {lowest:?}", m.name);
        // Under a pixel of the start zoom (50 mm), in the fall only; the man who stands does not sink.
        let room = room(&m.name);
        assert!(lowest[DIE] > room.lowest, "{}: {lowest:?}", m.name);
        for clip in [IDLE, WALK, FIRE] {
            assert!(lowest[clip] > -0.012, "{}: {lowest:?}", NAMES[clip]);
        }
        // The men; a gun stays standing where it is.
        let stands = moves.stands;
        let on_gun =
            |s: &SkinVertex| (bone("rifle")..names(&c).len()).contains(&usize::from(s.joints[0]));
        let end: Vec<Vec3> = posed(mesh, row(b, DIE, clip_at(b, DIE).frames))
            .into_iter()
            .zip(&mesh.skin)
            .filter(|(_, s)| !(stands && on_gun(s)))
            .map(|(p, _)| p)
            .collect();
        let top = end.iter().map(|p| p.y).fold(0.0, f32::max);
        let flat = end.iter().filter(|p| p.y < 0.3).count() * 100 / end.len();
        let touching = end.iter().filter(|p| p.y.abs() < 0.03).count();
        println!("{}: lies {top:.2} m high, {flat} % under 0.3 m", m.name);
        let (most, least) = room.lies;
        assert!(top < most && flat >= least, "{}: {top}, {flat} %", m.name);
        assert!(touching > 50, "{touching} vertices on the ground");
        // The rifle lies too.
        let rifle = carried(b, DIE, clip_at(b, DIE).frames, "rifle", c.tip());
        println!("{}: what he held lies at {rifle}", m.name);
        assert!(stands || rifle.y < room.held, "{}: {rifle}", m.name);
    }
}

/// The engine does not move an anchor with a bone, so the flash is drawn at the `muzzle` of the stance. It shows for
/// 0.08 s (`flash_bullet` of `effects.ron`), 2.4 frames of the bake: the tip is followed that long in tenths of a frame,
/// between the frames as the shader mixes them. A pixel at the start zoom is about 50 mm.
#[test]
fn the_barrel_tip_is_at_the_muzzle_while_the_flash_shows() {
    for Man { c, m, .. } in squad() {
        let b = baked(m);
        // An engineer has no weapon: no flash, and no clip to play with it.
        let Some(tip) = c.muzzle_at() else {
            assert_eq!(clips_of(b), [IDLE, WALK, DIE], "{}", m.name);
            continue;
        };
        let muzzle = Vec3::from(tip.map(|v| v as f32 / 1000.0));
        // The barrel of a gun is a bone of its own, the first after those of the man.
        let on = if c.gear.is_empty() {
            bone("rifle")
        } else {
            assert_eq!(c.gear[0].does, Does::Slides, "{}", m.name);
            BONES.len()
        };
        let off: Vec<f32> = (0..=clip_at(b, FIRE).frames)
            .map(|i| carried_on(b, FIRE, i, on, tip).distance(muzzle))
            .collect();
        println!("{}: tip off the muzzle {off:.3?}", m.name);
        // The rifle is rigid on its bone, so a vertex of the bone alone stands for it at the tip.
        let rifle = SkinVertex {
            joints: [on as u8, 0, 0, 0],
            weights: [255, 0, 0, 0],
        };
        for tenth in 0..=(0.08 * FPS as f32 * 10.0).round() as u32 {
            let mut at = row(b, FIRE, 0);
            at.pos = tenth as f32 / 10.0;
            let d = skin_point(b, &rifle, muzzle.to_array(), at).distance(muzzle);
            assert!(d < 0.05, "{} at frame {:.1}: {d:.3} m", m.name, at.pos);
        }
        // It is a shot, and it ends on the stance.
        assert!(
            off.iter().any(|d| *d > 0.1),
            "{}: no recoil: {off:?}",
            m.name
        );
        assert!(off[off.len() - 1] < 1e-3, "{off:?}");
    }
}

#[test]
fn the_hands_stay_on_the_rifle() {
    for Man { f, s, moves, m, .. } in squad() {
        let b = baked(m);
        // A case and a pistol are held in one hand; the left one goes free. The bone of a medic, who holds nothing, goes
        // with his right hand.
        let one = matches!(
            f.role.as_str(),
            "engineer" | "scout" | "medic" | "civilian" | "technician"
        );
        assert_eq!(moves.loose_l, one, "{}", f.stem);
        let hands: &[&str] = if one {
            &["hand_r"]
        } else {
            &["hand_l", "hand_r"]
        };
        for clip in clips_of(b).into_iter().filter(|c| *c != DIE) {
            for i in 0..=clip_at(b, clip).frames {
                for hand in hands {
                    let p = s.at[bone(hand)];
                    let off =
                        carried(b, clip, i, hand, p).distance(carried(b, clip, i, "rifle", p));
                    assert!(
                        off < 0.002,
                        "{} {} frame {i}: {hand} {off}",
                        m.name,
                        NAMES[clip]
                    );
                }
            }
        }
    }
}

#[test]
fn the_clips_fit_the_engine_and_checker_limits() {
    assert_eq!(FPS, BAKE_FPS as i32);
    assert_eq!(NAMES, sf_render::anim::CLIP_NAMES);
    for Man { f, m, .. } in squad() {
        let b = baked(m);
        // Two men, and a barrel and a pair of wheels.
        let joints = match f.role.as_str() {
            "demolition_team" => 34,
            "heavy_gun_team" => 36,
            _ => 17,
        };
        assert_eq!(b.joints, joints, "{}", f.stem);
        let clips: Vec<(&str, u32)> = b
            .clips
            .iter()
            .map(|c| (c.name.as_str(), c.frames))
            .collect();
        // The scout runs at a pace of his own; an engineer has no weapon to fire. The rows are the rest pose and one more
        // than frames per clip.
        let (want, rows, bytes) = match f.role.as_str() {
            "engineer" | "medic" | "civilian" | "technician" => {
                (vec![("idle", 120), ("walk", 18), ("die", 36)], 178, 145_248)
            }
            "sniper" => (
                vec![("idle", 120), ("walk", 18), ("fire", 21), ("die", 36)],
                200,
                163_200,
            ),
            // The second man falls 0.3 s after the first, the loader 0.4 s after the gunner.
            "demolition_team" => (
                vec![("idle", 120), ("walk", 18), ("fire", 21), ("die", 45)],
                209,
                341_088,
            ),
            "heavy_gun_team" => (
                vec![("idle", 120), ("walk", 18), ("fire", 54), ("die", 48)],
                245,
                423_360,
            ),
            "scout" => (
                vec![("idle", 120), ("walk", 15), ("fire", 12), ("die", 36)],
                188,
                153_408,
            ),
            _ => (
                vec![("idle", 120), ("walk", 18), ("fire", 12), ("die", 36)],
                191,
                155_856,
            ),
        };
        assert_eq!(clips, want, "{}", f.stem);
        assert_eq!((b.width(), b.height()), (3 * joints, rows));
        assert_eq!(b.gpu_bytes(), bytes);
        // All levels play the same bake.
        for lod in 1..3 {
            assert!(skin(m, lod).animation.as_deref() == Some(b));
        }
    }
}

/// No clip has a place or a turn that is no number (the arc between two opposite directions is none), and nothing whips
/// round: from one frame to the next no bone turns more than its clip allows. The limits are the measured turns with some room;
/// 90 degrees in 33 ms is a limb that flips.
#[test]
fn every_clip_is_finite_and_no_bone_flips() {
    let squad = squad();
    for (Man { f, c, s, moves, .. }, clip) in each_clip(&squad) {
        let most = [5.0, 45.0, room(&f.stem).fire_turn, 60.0][clip];
        let mut worst = (0.0f64, String::new());
        let mut before: Option<Vec<[f64; 4]>> = None;
        for i in 0..=moves.frames(clip) {
            let p = moves.solve(s, c.tip(), clip, i);
            for (b, name) in BONES.iter().enumerate() {
                assert!(
                    p.at[b].iter().chain(&p.turn[b]).all(|v| v.is_finite()),
                    "{} frame {i}: {name} {:?} {:?}",
                    NAMES[clip],
                    p.at[b],
                    p.turn[b]
                );
                if let Some(old) = &before {
                    let same: f64 = (0..4).map(|k| old[b][k] * p.turn[b][k]).sum();
                    let turn = 2.0 * same.abs().min(1.0).acos().to_degrees();
                    if turn > worst.0 {
                        worst = (turn, format!("{name} into frame {i}"));
                    }
                }
            }
            before = Some(p.turn);
        }
        let name = format!("{} {}", f.stem, NAMES[clip]);
        println!("{name}: {:.1} degrees, {}", worst.0, worst.1);
        assert!(worst.0 < most, "{name}: {worst:?}");
    }
}

/// The box of all poses is what a click, the culling and the contact shadow go by; the level of detail goes by the box
/// of the stance alone. The dead man lies over his own origin, so the wide box stays within a metre or so of it.
#[test]
fn the_box_of_all_poses_stays_near_the_man_and_the_level_goes_by_the_stance() {
    for m in LOADED.iter() {
        let mesh = skin(m, 0);
        let at: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
        let (lo, hi) = baked(m).pose_bounds(&at, &mesh.skin).expect("a box");
        println!("{}: box {lo} to {hi}, {:.3} m", m.name, lo.distance(hi));
        let bounds = bounds_of(m);
        assert!((bounds.diameter() - lo.distance(hi)).abs() < 1e-4);
        let rest = posed(mesh, AnimInstance::REST);
        let (a, b) = rest
            .iter()
            .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        println!("{}: the stance alone {:.3} m", m.name, a.distance(b));
        assert!((bounds.rest_min - a).length() < 1e-4 && (bounds.rest_max - b).length() < 1e-4);
        let room = room(&m.name);
        assert!(
            bounds.rest_diameter() < room.stance,
            "{}: {}",
            m.name,
            bounds.rest_diameter()
        );
        assert!(
            lo.x > -room.behind && hi.x < room.ahead && lo.z > -room.left && hi.z < room.right,
            "{}: {lo} to {hi}",
            m.name
        );
        // And it holds what it should: every vertex of every frame.
        for clip in clips_of(baked(m)) {
            for i in 0..=clip_at(baked(m), clip).frames {
                for p in posed(mesh, row(baked(m), clip, i)) {
                    assert!(p.cmpge(lo - 1e-3).all() && p.cmple(hi + 1e-3).all(), "{p}");
                }
            }
        }
    }
}

#[test]
fn a_bad_clip_file_is_refused_with_the_field_named() {
    let rows = [
        ("stance: 450", "stance: 0", "walk.stance: 0"),
        ("travel_mm: 756", "travel_mm: 0", "walk.travel_mm: 0"),
        (
            "swing_peak: 300",
            "swing_peak: 1000",
            "walk.swing_peak: 1000",
        ),
        ("heel_from: 550", "heel_from: 1000", "walk.heel_from: 1000"),
        ("lift_mm: 170", "lift_mm: 1700", "walk.lift_mm: 1700"),
        ("ms: 600", "ms: 610", "walk.ms: 610"),
        ("ms: 4000", "ms: 80000", "idle.ms: 80000"),
        (
            "rifle: (-60, -40, -20)",
            "rifle: (-6000, -40, -20)",
            "holds.rifle.carry.rifle: [",
        ),
        ("ms: 1200", "ms: 1300", "].at: 1200 must be the end, 1300"),
        ("lift_mm: 170, ", "", "lift_mm"),
        ("lift_mm: 170", "lift: 1, lift_mm: 170", "lift"),
        (
            "at: 130",
            "at: 0",
            "die.keys[1].at: 0 does not come after 0",
        ),
        ("dropped: 1000", "dropped: 1001", "dropped: 1001"),
        // How a role holds what it carries (WP11.13b).
        (
            "rifle_aim: (0, 46, 0), bob_mm: 8",
            "rifle_aim: (0, 46, 0), bob_mm: 800",
            "holds.launcher.carry.bob_mm: 800",
        ),
        (
            "swing_l: (190, 70, 40)",
            "swing_l: (2190, 70, 40)",
            "holds.case.carry.swing_l: [",
        ),
        (
            "lie: (at: (30, -20, 40)",
            "lie: (at: (30, -2020, 40)",
            "holds.pistol.lie.at: [",
        ),
        (
            "ms: 500, stance: 300",
            "ms: 500, stance: 30",
            "holds.pistol.walk.stance: 30",
        ),
        ("loose_l: true", "loose: true", "loose"),
        // What stands on the ground (WP11.13b-2).
        ("roll: 750", "roll: 760", "holds.gun.carry.roll: 760"),
        (
            "slide: (-250, 0, 0)",
            "slide: (-2500, 0, 0)",
            "holds.gun.fire.keys[2].pose.slide: [",
        ),
        ("stands: true", "stood: true", "stood"),
    ];
    let mut names = BTreeSet::new();
    for (from, to, says) in rows {
        assert!(CLIPS_RON.contains(from), "{from}");
        let e = Clips::parse(&CLIPS_RON.replacen(from, to, 1)).expect_err(from);
        assert!(e.contains(says), "{from}: {e}");
        names.insert(says);
    }
    assert_eq!(names.len(), rows.len(), "a row twice");
    // A loop that does not end where it starts, a clip that starts late, one of a single pose, a pose out of range.
    let idle = |keys: &str| {
        let a = CLIPS_RON.find("    idle: (").expect("idle");
        // The two lines of comment and the clip after it stay.
        let b = CLIPS_RON.find("    // A jog at the speed").expect("walk");
        Clips::parse(&format!(
            "{}    idle: (ms: 1000, keys: [{keys}]),\n{}",
            &CLIPS_RON[..a],
            &CLIPS_RON[b..]
        ))
    };
    assert!(idle("(at: 0, pose: ()), (at: 1000, pose: ())").is_ok());
    for (keys, says) in [
        (
            "(at: 0, pose: ()), (at: 1000, pose: (pelvis: (0, 1, 0)))",
            "idle.keys[1].pose: a loop ends on the pose it starts with",
        ),
        (
            "(at: 10, pose: ()), (at: 1000, pose: ())",
            "idle.keys[0].at: 10 must be 0",
        ),
        ("(at: 0, pose: ())", "idle.keys: 1"),
        (
            "(at: 0, pose: ()), (at: 500, pose: (pelvis: (0, 2001, 0))), (at: 1000, pose: ())",
            "idle.keys[1].pose.pelvis",
        ),
        (
            "(at: 0, pose: ()), (at: 500, pose: (head_turn: (0, 20001, 0))), (at: 1000, pose: ())",
            "idle.keys[1].pose.head_turn",
        ),
        (
            "(at: 0, pose: ()), (at: 500, pose: (hat: (0, 0, 0))), (at: 1000, pose: ())",
            "hat",
        ),
    ] {
        let e = idle(keys).expect_err(keys);
        assert!(e.contains(says), "{keys}: {e}");
    }
}
