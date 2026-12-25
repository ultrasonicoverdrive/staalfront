//! The clips of the painted riflemen (WP11.13c) as strips: a moving thing is judged on a row of moments, not on a still.
//! For both factions and each of the four clips a picture of three strips: from the side, close up, and from the game's own
//! camera at zoom 0.12 (level of detail 0 both) and at its start zoom of 0.30 (level 1), through the shipped look of the role, the book of the run (`new_book`) and the
//! real renderer. The walker walks at the speed the simulation gives him and the picture goes with him, so the marks on
//! the ground (every half metre) go back under him: a boot that is down stays on its mark.
//!
//! A second picture is a selected squad as a match draws it at the start zoom: the formation the game makes, some of the
//! men on their way, with their rings and bars, and one who has fallen beside them.
//!
//! Ignored: it writes pictures and checks only that the clip moves and which level it is seen at.
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu -- infantry_clips:: --ignored` (`docs/screenshots/wp11.13c/`).

use std::path::PathBuf;

use sf_data::shadow_look::ShadowLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::anim_book::{AnimBook, DeathNote, new_book};
use sf_game::fx_events::{FxEvent, FxKind};
use sf_game::roster::{MODELS_FILE, Roster};
use sf_math::render_bridge::{cells_to_metres, metres_to_cells};
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glam::{self, Mat4, Vec3};
use sf_render::image::{self, Rgba8};
use sf_render::{
    Blend, Camera, CameraConfig, EyeView, FrameView, Frustum, GpuOptions, Instancer, ModelSet,
    Motion, Renderer, Style, UnitId,
};
use sf_sim::Kind;

const TICK: f64 = 0.05;
/// The tick of the shot and of the death; the ticks before it bring the man into his state.
const EVENT: u32 = 8;
/// Where he starts, metres.
const START: (f32, f32) = (20.0, 20.0);

/// A clip and the seconds after the tick [`EVENT`] its strip shows.
#[derive(Clone, Copy, PartialEq)]
enum Clip {
    Idle,
    Walk,
    Fire,
    Die,
}

/// Where a strip is seen from.
#[derive(Clone, Copy, PartialEq)]
enum From {
    Side,
    /// As on a build card, but whole and large: turned this many degrees from his front, 32 degrees down.
    Card(f32, f32),
    /// The game's camera on 1280 x 720 at this zoom, and how many times a pixel is enlarged.
    Game(f64, u32),
}

/// The rows of a picture and the level of detail each is drawn at.
const VIEWS: [(From, u8); 3] = [
    (From::Side, 0),
    (From::Game(0.12, 2), 0),
    (From::Game(0.30, 4), 1),
];

/// The window every view is drawn in; a moment is cut from the middle.
const WINDOW: (u32, u32) = (1280, 720);

/// The side of the picture of one moment, pixels, and that of a man seen as on a card.
const CELL: u32 = 200;
const CARD: u32 = 480;

const CLIPS: [(Clip, &str, &[f64]); 4] = [
    (
        Clip::Idle,
        "idle",
        &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5],
    ),
    // Eighths of the cycle.
    (
        Clip::Walk,
        "walk",
        &[0.0, 0.075, 0.15, 0.225, 0.3, 0.375, 0.45, 0.525],
    ),
    // Frames 0, 1, 2, 4, 8 and 12 of the clip.
    (
        Clip::Fire,
        "fire",
        &[0.0, 1.0 / 30.0, 2.0 / 30.0, 4.0 / 30.0, 8.0 / 30.0, 0.399],
    ),
    (
        Clip::Die,
        "die",
        &[0.0, 0.13, 0.3, 0.48, 0.7, 0.85, 1.0, 1.2],
    ),
];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The scene of the shipped game with one rifleman. There is one for all the pictures: a software adapter takes most of
/// a minute to make a renderer.
struct Scene {
    inst: Instancer,
    /// Kept between the moments: it holds the meshes and images of the whole roster.
    renderer: Renderer,
    roster: Roster,
    book: AnimBook,
    kind: Kind,
    /// The rifleman of the faction the strip shows.
    shape: u16,
    /// Metres he walks in a tick.
    step: f32,
}

fn scene() -> Scene {
    let defs = UnitDefs::embedded();
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(&defs, &base, &atlas, &assets(), &models_ron, true).expect("builds");
    let placeholders = roster.style(&base);
    let pack = roster.pack().expect("the roles use glTF models");
    let style = pack.style_after(&placeholders).unwrap();
    let set = ModelSet::from_style(&placeholders)
        .concat(&pack.set)
        .unwrap();
    let kind = defs.kind_of("rifleman").unwrap();
    let mut inst = Instancer::new(placeholders, (256.0, 256.0));
    inst.set_style_and_models(style, set);
    inst.set_height_range(0.0, 30.0);
    let mut shadows = ShadowLook::embedded();
    shadows.enabled = false;
    inst.set_shadow_look(shadows);
    let sim = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
    Scene {
        inst,
        renderer: renderer(WINDOW.0, WINDOW.1),
        book: new_book(Some(&roster), TICK),
        roster,
        kind: Kind(kind),
        shape: 0,
        step: cells_to_metres(sim.speed_per_tick),
    }
}

/// Where he is at a tick, metres along x.
fn x_at(clip: Clip, step: f32, tick: f32) -> f32 {
    START.0 + if clip == Clip::Walk { step * tick } else { 0.0 }
}

/// Play the ticks up to the moment `after` seconds past the event and give the fraction of the last tick that is shown.
/// Fed as the runner feeds: the motion of a tick goes from the place before it to the place after it.
fn play(s: &mut Scene, clip: Clip, after: f64) -> (u32, f32) {
    // A moment `at` ticks after the start lies in tick `ceil(at)`.
    let at = f64::from(EVENT) + after / TICK;
    let last = (at.floor() as u32) + 1;
    let alpha = (at - at.floor()) as f32;
    let dead = |tick: u32| clip == Clip::Die && tick > EVENT;
    for tick in 1..=last {
        let place = |t: u32| {
            Vec2::new(
                metres_to_cells(x_at(clip, s.step, t as f32)),
                metres_to_cells(START.1),
            )
        };
        let man = Motion::from_fixed(
            s.shape,
            0,
            place(tick - 1),
            place(tick),
            Facing::new(0),
            Facing::new(0),
        )
        .with_id(UnitId::from_parts(1, 0));
        let gone = DeathNote {
            index: 1,
            generation: 0,
            wreck: false,
            structure: false,
        };
        let notes = if clip == Clip::Die && tick == EVENT + 1 {
            vec![gone]
        } else {
            Vec::new()
        };
        let clock = s.book.clock_at(u64::from(tick), 0.0);
        let list = if dead(tick) { Vec::new() } else { vec![man] };
        s.book.feed(&mut s.inst, list, &notes, clock);
        if clip == Clip::Fire && tick == EVENT + 1 {
            let shot = FxEvent {
                tick: 0,
                kind: FxKind::Fire { slot: 0 },
                shooter: 1,
                pos: [START.0, START.1],
                ..FxEvent::default()
            };
            s.book.on_fire(&[shot], clock);
        }
    }
    (last, alpha)
}

fn renderer(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([86, 92, 62]);
    r
}

/// The marks on the ground that lie in the picture: a dark tick every half metre, 0.25 m deep, beside the man.
fn mark(img: &mut Rgba8, vp: Mat4, near: f32) {
    let (w, h) = (img.width as f32, img.height as f32);
    let first = ((near - 2.0) * 2.0).floor() as i32;
    for k in first..first + 9 {
        for along in 0..60 {
            let p = Vec3::new(k as f32 * 0.5, 0.0, START.1 + 0.25 + along as f32 / 240.0);
            let c = vp.project_point3(p);
            let (x, y) = ((c.x + 1.0) * 0.5 * w, (1.0 - c.y) * 0.5 * h);
            if (0.0..w).contains(&x) && (0.0..h).contains(&y) {
                let at = (y as usize * img.width as usize + x as usize) * 4;
                img.pixels[at..at + 3].copy_from_slice(&[30, 30, 24]);
            }
        }
    }
}

/// One moment of a clip, [`CELL`] pixels square round the man, and the level of detail the instancer drew him at.
fn moment(s: &mut Scene, clip: Clip, after: f64, from: From) -> (Rgba8, u8) {
    // A new run every time: nothing of the moment before is left.
    s.book = new_book(Some(&s.roster), TICK);
    let (last, alpha) = play(s, clip, after);
    let x = x_at(clip, s.step, last as f32 - 1.0 + alpha);
    let (size, scale) = (WINDOW, if let From::Game(_, n) = from { n } else { 1 });
    let near = match from {
        // From his right side, a little from above, 80 pixels a metre.
        From::Side => Some((80.0, Vec3::new(0.0, 12.0, 60.0))),
        From::Card(yaw, px) => {
            let (y, p) = (yaw.to_radians(), 32.0_f32.to_radians());
            Some((
                px,
                Vec3::new(p.cos() * y.cos(), p.sin(), p.cos() * y.sin()) * 60.0,
            ))
        }
        From::Game(..) => None,
    };
    let cell = if matches!(from, From::Card(..)) {
        CARD
    } else {
        CELL
    };
    let (vp, eye) = if let Some((px, way)) = near {
        let to = Vec3::new(x, 0.95, START.1);
        let from = to + way;
        let (hw, hh) = (size.0 as f32 / px / 2.0, size.1 as f32 / px / 2.0);
        let view = glam::camera::rh::view::look_at_mat4(from, to, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::orthographic(-hw, hw, -hh, hh, 0.1, 200.0);
        let eye = EyeView {
            eye: from,
            focal_px: px * from.distance(to),
        };
        (proj * view, eye)
    } else {
        let mut cam = Camera::new(CameraConfig::default(), size.0, size.1);
        if let From::Game(zoom, _) = from {
            cam.set_zoom(zoom);
        }
        cam.set_focus(DVec2::new(f64::from(x), f64::from(START.1)));
        let vp = cam.view_proj();
        let eye = EyeView::from_view_proj(vp, size.1 as f32);
        (vp, eye)
    };
    let clock = s.book.clock_at(u64::from(last), alpha);
    let frustum = Frustum::from_view_proj(vp);
    let view =
        FrameView::new(&frustum, alpha, eye, Blend::MODELS, 1.0).with_anim_clock(&s.book, clock);
    let stats = s.inst.build_frame(&view, |_, _| 0.0);
    let level = stats.per_lod.iter().position(|n| *n > 0).expect("drawn") as u8;
    s.renderer.set_view_proj(vp);
    s.renderer.upload_units(&s.inst);
    let mut img = s.renderer.render_to_image().expect("renders");
    if !matches!(from, From::Card(..)) {
        mark(&mut img, vp, x);
    }
    // The middle of the picture, enlarged; from the game's camera the man stands on the middle, so a little higher.
    let (w, h) = (cell / scale, cell / scale);
    let (x0, y0) = (
        (size.0 - w) / 2,
        (size.1 - h) / 2 - if scale > 1 { h / 8 } else { 0 },
    );
    let mut px = Vec::with_capacity((w * h * scale * scale * 4) as usize);
    for y in 0..h * scale {
        for x in 0..w * scale {
            px.extend_from_slice(&img.pixel(x0 + x / scale, y0 + y / scale));
        }
    }
    (Rgba8::new(w * scale, h * scale, px), level)
}

/// The moments side by side, two pixels apart.
fn strip(frames: &[Rgba8]) -> Rgba8 {
    let (w, h) = (frames[0].width, frames[0].height);
    let total = (w + 2) * frames.len() as u32 - 2;
    let mut px = Vec::with_capacity((total * h * 4) as usize);
    for y in 0..h {
        for (i, f) in frames.iter().enumerate() {
            if i > 0 {
                px.extend_from_slice(&[0, 0, 0, 255, 0, 0, 0, 255]);
            }
            for x in 0..w {
                px.extend_from_slice(&f.pixel(x, y));
            }
        }
    }
    Rgba8::new(total, h, px)
}

#[test]
#[ignore = "writes the strips of docs/screenshots/wp11.13c, run by hand"]
fn the_clips_of_both_riflemen_as_strips() {
    let mut s = scene();
    for (faction, who) in [(Faction::Meridian, "meridian"), (Faction::Veyran, "veyran")] {
        s.shape = s.roster.shape_for(s.kind, Some(faction)).unwrap();
        for (clip, name, moments) in CLIPS {
            let mut rows = Vec::new();
            for (from, want) in VIEWS {
                let shots: Vec<(Rgba8, u8)> = moments
                    .iter()
                    .map(|t| moment(&mut s, clip, *t, from))
                    .collect();
                for (_, level) in &shots {
                    assert_eq!(*level, want, "{who} {name}");
                }
                let frames: Vec<Rgba8> = shots.into_iter().map(|s| s.0).collect();
                for (i, pair) in frames.windows(2).enumerate() {
                    assert!(
                        pair[0].pixels != pair[1].pixels,
                        "{who} {name}: moments {i} and {} are the same picture",
                        i + 1
                    );
                }
                rows.push(strip(&frames));
            }
            if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).expect("shot directory");
                let (w, h) = (rows[0].width, rows.iter().map(|r| r.height).sum());
                let px = rows.into_iter().flat_map(|r| r.pixels).collect();
                image::write_png(
                    &dir.join(format!("{who}_{name}.png")),
                    &Rgba8::new(w, h, px),
                )
                .expect("save shot");
            }
        }
    }
}

/// The soldiers of a side and those of no side, as [`the_roles_large_and_moving`] shows them (WP11.13b-1 and b-2). `None`:
/// the neutral ones.
const SIDES: [(Option<Faction>, &str, &[&str]); 3] = [
    (
        Some(Faction::Meridian),
        "meridian",
        &["rifleman", "rocket_trooper", "engineer", "scout", "sniper"],
    ),
    (
        Some(Faction::Veyran),
        "veyran",
        &[
            "rifleman",
            "rocket_trooper",
            "engineer",
            "scout",
            "medic",
            "combat_engineer",
            "demolition_team",
            "heavy_gun_team",
        ],
    ),
    (None, "neutral", &["civilian", "technician"]),
];

/// The moments of a `fire` that lasts longer than the rifle's, as eighths of the clip.
fn fire_times(role: &str) -> Vec<f64> {
    match role {
        // 1.8 s: the shot, the barrel back and home, the next round in.
        "heavy_gun_team" => vec![0.0, 0.1, 0.2, 0.45, 0.7, 0.9, 1.05, 1.4],
        // 0.7 s.
        "sniper" | "demolition_team" => vec![0.0, 0.07, 0.14, 0.2, 0.3, 0.4, 0.5, 0.69],
        _ => CLIPS[2].2.to_vec(),
    }
}

/// Rows of pictures under each other.
fn save(name: &str, rows: Vec<Rgba8>) {
    let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("shot directory");
    let (w, h) = (rows[0].width, rows.iter().map(|r| r.height).sum());
    let px = rows.into_iter().flat_map(|r| r.pixels).collect();
    image::write_png(&dir.join(format!("{name}.png")), &Rgba8::new(w, h, px)).expect("save shot");
}

/// Per faction the roles side by side, large, from the front and from behind; per role and faction the moments of every
/// clip from the side, at zoom 0.12 and at zoom 0.30. `SF_ROLE_MOVES=0` leaves the moments out, `SF_ROLES=sniper,medic`
/// takes only these.
#[test]
#[ignore = "writes the pictures of docs/screenshots/wp11.13b-1 and b-2, run by hand"]
fn the_roles_large_and_moving() {
    let mut s = scene();
    let defs = UnitDefs::embedded();
    let moves = std::env::var("SF_ROLE_MOVES").map_or(true, |v| v != "0");
    let only = std::env::var("SF_ROLES").ok();
    let wanted = |role: &str| {
        only.as_ref()
            .is_none_or(|o| o.split(',').any(|r| r == role))
    };
    for (faction, who, roles) in SIDES {
        let mut large = [Vec::new(), Vec::new()];
        for role in roles.iter().filter(|r| wanted(r)) {
            let kind = defs.kind_of(role).unwrap();
            let sim = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
            s.kind = Kind(kind);
            s.step = cells_to_metres(sim.speed_per_tick);
            s.shape = s.roster.shape_for(s.kind, faction).unwrap();
            // Two men take more room than one.
            let px = if role.ends_with("_team") {
                165.0
            } else {
                225.0
            };
            for (row, yaw) in large.iter_mut().zip([-40.0, 140.0]) {
                row.push(moment(&mut s, Clip::Idle, 0.0, From::Card(yaw, px)).0);
            }
            if !moves {
                continue;
            }
            for (from, name) in [
                (From::Side, "side"),
                (From::Game(0.12, 2), "zoom_012"),
                (From::Game(0.30, 4), "zoom_030"),
            ] {
                let rows = CLIPS
                    .iter()
                    .map(|(clip, _, times)| {
                        let fire = fire_times(role);
                        let times = if *clip == Clip::Fire {
                            &fire[..]
                        } else {
                            *times
                        };
                        let shots: Vec<Rgba8> = (0..8)
                            .map(|i| times[i.min(times.len() - 1)])
                            .map(|t| moment(&mut s, *clip, t, from).0)
                            .collect();
                        strip(&shots)
                    })
                    .collect();
                save(&format!("{who}_{role}_{name}"), rows);
            }
        }
        if large[0].is_empty() {
            continue;
        }
        save(
            &format!("{who}_large"),
            large.iter().map(|r| strip(r)).collect(),
        );
    }
}

/// A flat field of grass of 48 cells.
fn meadow() -> sf_data::map::Map {
    use sf_data::terrain::{TerrainLayer, TerrainTypes};
    let (cells, side) = (48_u32, 48 * 4_u32);
    sf_data::map::Map::from_parts(
        side,
        side,
        64.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(cells, cells, vec![0; (cells * cells) as usize]).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

/// The scene of a match by day on `map`: its ground, light, shadows and grade.
fn by_day(s: &mut Scene, map: &sf_data::map::Map) -> std::sync::Arc<sf_render::TerrainGround> {
    s.inst.set_shadow_look(ShadowLook::embedded());
    let ground = std::sync::Arc::new(sf_render::TerrainGround::new(map));
    // The look of a match by day.
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let splat = looks.splat().expect("splat");
    let tiles = sf_render::terrain_splat::SplatSet::load(&assets(), &splat.manifest);
    s.renderer
        .set_terrain_splat(Some(tiles.expect("the splat tiles")));
    s.renderer.set_terrain(map);
    let light = sf_game::light_state::LightState::embedded(None).unwrap();
    let mut grade = sf_game::grade_state::GradeState::embedded();
    grade.choose(light.grade_name());
    s.renderer.set_grade(*grade.params());
    s.renderer.set_lighting(light.lighting());
    s.renderer.set_sun_shadow(Some(light.sun_shadow()));
    s.renderer
        .set_ao(Some(sf_data::ao_look::AoLook::embedded()))
        .expect("the occlusion");
    ground
}

/// The roles of [`the_roles_on_the_field`]: eight columns a picture, each its own two men.
const FIELDS: [(&str, [(Faction, &str); 8]); 2] = {
    use Faction::{Meridian as M, Veyran as V};
    [
        (
            "field",
            [
                (M, "rifleman"),
                (M, "rocket_trooper"),
                (M, "engineer"),
                (M, "scout"),
                (V, "rifleman"),
                (V, "rocket_trooper"),
                (V, "engineer"),
                (V, "scout"),
            ],
        ),
        // WP11.13b-2. A civilian and a technician are the same model whoever asks.
        (
            "field_new",
            [
                (M, "sniper"),
                (M, "rifleman"),
                (M, "civilian"),
                (M, "technician"),
                (V, "medic"),
                (V, "combat_engineer"),
                (V, "demolition_team"),
                (V, "heavy_gun_team"),
            ],
        ),
    ]
};

/// The roles of both factions beside each other on the grass by day, seen from the game's camera: a row that
/// stands, one that jogs, one that fires and one that falls, each man at another moment. 1280 x 720, zoom 0.30 and 0.12.
#[test]
#[ignore = "writes field_* of docs/screenshots/wp11.13b-1 and b-2, run by hand"]
fn the_roles_on_the_field() {
    for (name, columns) in FIELDS {
        field(name, &columns);
    }
}

fn field(name: &str, columns: &[(Faction, &str); 8]) {
    use sf_render::Ground;
    let mut s = scene();
    let defs = UnitDefs::embedded();
    let map = meadow();
    let ground = by_day(&mut s, &map);
    let shapes: Vec<(u8, u16, f32)> = columns
        .iter()
        .map(|&(f, r)| {
            let owner = u8::from(f == Faction::Veyran);
            let kind = defs.kind_of(r).unwrap();
            let sim = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
            let shape = s.roster.shape_for(Kind(kind), Some(f)).unwrap();
            (owner, shape, cells_to_metres(sim.speed_per_tick))
        })
        .collect();
    // Two men of every role, so a role is not judged on one tone or one moment.
    let (last, middle) = (40_u32, (96.0_f32, 96.0_f32));
    let men: Vec<(u32, usize, usize, usize)> = (0..4 * 16)
        .map(|i| (i as u32, i / 16, i % 16 / 2, i % 2))
        .collect();
    let falls = |col: usize, twin: usize| last - 3 - (col as u32 * 3 + twin as u32 * 11) % 22;
    let fires = |col: usize, twin: usize| last - (col as u32 + twin as u32 * 3) % 7;
    for tick in 1..=last {
        let mut list = Vec::new();
        let mut notes = Vec::new();
        for &(i, row, col, twin) in &men {
            let (owner, shape, step) = shapes[col];
            let x = |t: u32| {
                let gone = if row == 1 {
                    t as f32 - last as f32
                } else {
                    0.0
                };
                middle.0 + (col as f32 - 3.5) * 3.4 + twin as f32 * 1.5 - 0.7 + gone * step
            };
            let z = middle.1 + (row as f32 - 1.5) * 2.8 + twin as f32 * 0.6;
            let at = |t: u32| Vec2::new(metres_to_cells(x(t)), metres_to_cells(z));
            if row == 3 && tick == falls(col, twin) {
                notes.push(DeathNote {
                    index: i,
                    generation: 0,
                    wreck: false,
                    structure: false,
                });
            }
            if row < 3 || tick < falls(col, twin) {
                let face = Facing::new(0);
                list.push(
                    Motion::from_fixed(shape, owner, at(tick - 1), at(tick), face, face)
                        .with_shadow_class(sf_render::shadow::ShadowClass::Infantry)
                        .with_id(UnitId::from_parts(i, 0)),
                );
            }
        }
        let clock = s.book.clock_at(u64::from(tick), 0.0);
        s.book.feed(&mut s.inst, list, &notes, clock);
        let shots: Vec<FxEvent> = men
            .iter()
            .filter(|(_, row, col, twin)| *row == 2 && tick == fires(*col, *twin))
            .map(|&(i, _, col, twin)| FxEvent {
                tick: 0,
                kind: FxKind::Fire { slot: 0 },
                shooter: i,
                player: shapes[col].0,
                pos: [
                    middle.0 + (col as f32 - 3.5) * 3.4 + twin as f32 * 1.5 - 0.7,
                    middle.1 + 1.4 + twin as f32 * 0.6,
                ],
                ..FxEvent::default()
            })
            .collect();
        s.book.on_fire(&shots, clock);
    }
    let cfg = CameraConfig {
        map_size: DVec2::new(192.0, 192.0),
        ..CameraConfig::default()
    };
    for zoom in [0.30, 0.12] {
        for (side, x) in [("both", 0.0_f64), ("meridian", -6.8), ("veyran", 6.8)] {
            if (zoom > 0.2) != (side == "both") {
                continue;
            }
            let mut cam = Camera::new(cfg, WINDOW.0, WINDOW.1);
            cam.set_ground(ground.clone());
            cam.set_zoom(zoom);
            cam.set_focus(DVec2::new(f64::from(middle.0) + x, f64::from(middle.1)));
            let vp = cam.view_proj();
            let eye = EyeView::from_view_proj(vp, WINDOW.1 as f32);
            let clock = s.book.clock_at(u64::from(last), 0.5);
            let frustum = Frustum::from_view_proj(vp);
            let view = FrameView::new(&frustum, 0.5, eye, Blend::MODELS, 1.0)
                .with_anim_clock(&s.book, clock);
            s.inst.build_frame(&view, |x, z| {
                ground.height(f64::from(x), f64::from(z)) as f32
            });
            s.renderer.set_view_proj(vp);
            s.renderer.upload_units(&s.inst);
            let img = s.renderer.render_to_image().expect("renders");
            save(&format!("{name}_{side}_{zoom:.2}"), vec![img]);
        }
    }
}

/// Twelve riflemen walk to a point together, so they stand in the formation of the game; then four of them go on. All
/// twelve are selected. A thirteenth, not selected, falls beside them. By day, 1280 x 720, zoom 0.30.
#[test]
#[ignore = "writes squad_selected of docs/screenshots/wp11.13c, run by hand"]
fn a_selected_squad_at_the_start_zoom() {
    use sf_game::commands::LOCAL_PLAYER;
    use sf_game::selection::Selection;
    use sf_game::selection_view::{FrameGeometry, SelectionView};
    use sf_game::sim_snapshot::SimSnapshot;
    use sf_render::Ground;
    use sf_sim::{Command, EntityId, Order, World, WorldConfig};
    let defs = UnitDefs::embedded();
    let mut s = scene();
    s.shape = s
        .roster
        .shape_for(s.kind, Some(Faction::Meridian))
        .expect("a shape");
    let map = meadow();
    let ground = by_day(&mut s, &map);

    // The world as the game builds it: with the crowd, the arrival slots and the formations of `sim.ron`.
    let world = sf_game::playfield::make_world(WorldConfig::new(1).with_map_size(48, 48), &map)
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let mut world = sf_game::playfield::with_movement(world, &defs);
    let give = |world: &mut World, command: Command| {
        let tick = world.tick();
        world.schedule(tick, LOCAL_PLAYER, command).unwrap();
    };
    for i in 0..13 {
        let pos = if i < 12 {
            Vec2::from_ints(18 + i % 4, 22 + i / 4)
        } else {
            Vec2::from_ints(26, 22)
        };
        give(
            &mut world,
            Command::SpawnUnit {
                kind: s.kind,
                pos,
                owner: LOCAL_PLAYER,
            },
        );
    }
    world.step();
    let men: Vec<EntityId> = world.snapshot().iter().map(|v| v.id).collect();
    assert_eq!(men.len(), 13);
    let go = |ids: &[EntityId], x: i32, y: i32| Command::Order {
        ids: ids.to_vec(),
        order: Order::Move(Vec2::from_ints(x, y)),
        queued: false,
    };
    // Arrived long before tick 300; the four go on at 300, the picture is of tick 316. The thirteenth falls at 292.
    let (on, last, falls) = (300_u32, 316_u32, 292_u32);
    give(&mut world, go(&men[..12], 24, 24));
    for tick in 1..=last {
        if tick == on {
            // The four in front, so nobody has to step aside for them.
            let mut front = men[..12].to_vec();
            front.sort_by_key(|id| std::cmp::Reverse(world.get(*id).expect("alive").pos.x));
            give(&mut world, go(&front[..4], 34, 24));
        }
        world.step();
        let list: Vec<Motion> = world
            .snapshot()
            .iter()
            .filter(|v| v.id != men[12] || tick < falls)
            .map(|v| {
                let shape = s.shape;
                Motion::from_fixed(shape, v.owner.0, v.prev_pos, v.pos, v.prev_facing, v.facing)
                    .with_shadow_class(sf_render::shadow::ShadowClass::Infantry)
                    .with_id(UnitId::from_parts(v.id.index(), v.id.generation()))
            })
            .collect();
        let gone = DeathNote {
            index: men[12].index(),
            generation: men[12].generation(),
            wreck: false,
            structure: false,
        };
        let notes = if tick == falls { vec![gone] } else { vec![] };
        let clock = s.book.clock_at(u64::from(tick), 0.0);
        s.book.feed(&mut s.inst, list, &notes, clock);
    }
    let near = |a: &EntityId| {
        let at = |id: &EntityId| {
            sf_math::render_bridge::vec2_cells_to_metres(world.get(*id).expect("alive").pos)
        };
        let [x, z] = at(a);
        let others = men[..12].iter().filter(|b| *b != a).map(at);
        others
            .map(|[u, v]| (u - x).hypot(v - z))
            .fold(f32::MAX, f32::min)
    };
    let gaps: Vec<f32> = men[..12].iter().map(near).collect();
    println!("metres from each man to the nearest: {gaps:.2?}");
    let walking = |id: &EntityId| {
        let v = world.get(*id).expect("alive");
        v.pos != v.prev_pos
    };
    assert_eq!(men.iter().filter(|m| walking(m)).count(), 4, "four jog");

    let mut selection = Selection::new(LOCAL_PLAYER);
    let snap = SimSnapshot::capture(&world);
    selection.drag(&snap, &men[..12], false);
    assert_eq!(selection.ids().len(), 12);
    let cfg = CameraConfig {
        map_size: DVec2::new(192.0, 192.0),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, WINDOW.0, WINDOW.1);
    cam.set_ground(ground.clone());
    cam.set_zoom(0.30);
    cam.set_focus(DVec2::new(100.0, 95.0));
    let vp = cam.view_proj();
    let eye = EyeView::from_view_proj(vp, WINDOW.1 as f32);
    let frustum = Frustum::from_view_proj(vp);
    let clock = s.book.clock_at(u64::from(last), 0.5);
    let view =
        FrameView::new(&frustum, 0.5, eye, Blend::MODELS, 1.0).with_anim_clock(&s.book, clock);
    s.inst.build_frame(&view, |x, z| {
        ground.height(f64::from(x), f64::from(z)) as f32
    });
    s.renderer.set_view_proj(vp);
    let mut ui = sf_ui::Ui::new(sf_ui::UiConfig::default());
    ui.set_rings(&sf_game::selection_view::ring_look());
    ui.begin_frame(sf_ui::UiInput::default(), WINDOW, 1.0);
    ui.end_frame();
    let frame = FrameGeometry {
        view_proj: vp,
        viewport: [WINDOW.0 as f32, WINDOW.1 as f32],
        ui_scale: 1.0,
        blend: Blend::MODELS,
        icon_px: s.inst.icon_params().size_px,
    };
    let mut layer = ui.world_layer();
    // Nobody is hurt, so the one the pointer is on is the only one with a bar.
    let mut marks = SelectionView::default();
    marks.point_at(Some(men[6]));
    marks.mark(&mut s.inst, &selection, &snap, &frame, &mut layer);
    assert_eq!(layer.quad_count(), 12 * 4 + 3);
    s.renderer.upload_units(&s.inst);
    let mut draw = sf_ui::UiRenderer::new(&s.renderer.gpu().device, s.renderer.color_format());
    let img = s
        .renderer
        .render_to_image_with(|t| draw.render(t, &mut ui))
        .expect("renders");
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join("squad_selected.png"), &img).expect("save shot");
    }
}
