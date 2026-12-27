//! The ground decals (WP11.11e), CPU side: the layouts the shader reads, the ring buffers (overflow,
//! fade), the rules that make a mark, a track piece and an apron, the atlas and its loader. The pixels,
//! the one draw call and the sample count are in `tests/decal_gpu.rs`; the game's use in
//! `sf_game::decal_feed`.

use std::sync::atomic::{AtomicU32, Ordering};

use super::atlas::{DecalAtlas, DecalKind};
use super::*;
use crate::ground::FlatGround;
use sf_data::decal_look::DecalLook;

fn look() -> DecalLook {
    DecalLook::embedded()
}

/// The shipped look with `from` replaced by `to` once.
fn look_with(from: &str, to: &str) -> DecalLook {
    let text = sf_data::decal_look::EMBEDDED_DECAL_LOOK;
    assert!(text.contains(from), "{from}");
    DecalLook::parse(&text.replacen(from, to, 1)).unwrap()
}

fn book_of(look: &DecalLook) -> DecalBook {
    DecalBook::new(look, &DecalAtlas::placeholder(&look.placeholder))
}

fn book() -> DecalBook {
    book_of(&look())
}

const FLAT: FlatGround = FlatGround { y: 0.0 };

#[test]
fn an_instance_is_six_vec4_and_the_shader_reads_the_same_lattice() {
    assert_eq!(std::mem::size_of::<DecalInstance>(), 96);
    // The index list: 8 triangles over 9 lattice points, 2 x 2 cells, every point used.
    assert_eq!(
        INDICES,
        [
            0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4, 3, 4, 7, 3, 7, 6, 4, 5, 8, 4, 8, 7
        ]
    );
    assert!((0..9u16).all(|v| INDICES.contains(&v)));
    // The lattice order of the heights: along fastest, across slower; the shader turns the vertex number
    // into the same point (`a = vertex % 3`, `b = vertex / 3`, local = (a - 1, b - 1)).
    for (i, p) in LATTICE.iter().enumerate() {
        assert_eq!(*p, [(i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0], "{i}");
    }
    let wgsl = DECAL_SHADER;
    assert!(wgsl.contains("let a = in.vertex % 3u;") && wgsl.contains("let b = in.vertex / 3u;"));
    assert!(wgsl.contains("let local = vec2<f32>(f32(a) - 1.0, f32(b) - 1.0);"));
    assert!(wgsl.contains("let y = in.centre.y + h[b * 3u + a];"));
}

/// The text of a WGSL `struct name { ... };` item.
fn struct_text<'a>(wgsl: &'a str, name: &str) -> &'a str {
    let at = wgsl
        .find(&format!("struct {name} {{"))
        .unwrap_or_else(|| panic!("struct {name}"));
    let end = wgsl[at..].find("};").unwrap();
    &wgsl[at..at + end + 2]
}

/// The shader texts with the line ends of a Windows checkout made plain.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The text of a WGSL `fn name(...) ... { ... }` at the top level (it ends at the first `\n}`).
fn fn_text<'a>(wgsl: &'a str, name: &str) -> &'a str {
    let at = wgsl
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("fn {name}"));
    let end = wgsl[at..].find("\n}").unwrap();
    &wgsl[at..at + end + 2]
}

#[test]
fn the_copies_in_the_decal_shader_are_the_ones_of_the_terrain_and_the_scene() {
    let terrain = &plain(include_str!("../../../../assets/shaders/terrain.wgsl"));
    let scene = &plain(include_str!("../../../../assets/shaders/scene.wgsl"));
    let decal = &plain(DECAL_SHADER);
    assert_eq!(
        struct_text(decal, "TerrainParams"),
        struct_text(terrain, "TerrainParams")
    );
    assert_eq!(
        struct_text(decal, "Globals"),
        struct_text(terrain, "Globals")
    );
    // The scene's copy has more comments: the members are what must agree.
    let members = |text: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        members(struct_text(decal, "Globals")),
        members(struct_text(scene, "Globals"))
    );
    // The same sun visibility, so a decal is shadowed exactly where the terrain under it is.
    assert_eq!(
        fn_text(decal, "sun_visibility"),
        fn_text(terrain, "sun_visibility")
    );
    // The craters read the same cells.
    assert_eq!(fn_text(decal, "cell_at"), fn_text(terrain, "cell_at"));
    // The fog bindings are the terrain's (group 1, bindings 3 to 5).
    for line in [
        "@group(1) @binding(3) var<uniform> params: TerrainParams;",
        "@group(1) @binding(4) var fog_map: texture_2d<f32>;",
        "@group(1) @binding(5) var fog_sampler: sampler;",
    ] {
        assert!(decal.contains(line), "{line}");
        assert!(terrain.contains(line), "{line}");
    }
}

#[test]
fn a_ring_overwrites_the_oldest_when_it_is_full() {
    let mut ring = Ring::new(3);
    assert!(ring.is_empty());
    for n in 1..=3 {
        assert!(!ring.push(n), "room for {n}");
    }
    assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [1, 2, 3]);
    assert!(ring.push(4), "full: the oldest goes");
    assert!(ring.push(5));
    assert_eq!(ring.len(), 3, "the capacity is fixed");
    assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [3, 4, 5]);
    for n in 6..=9 {
        ring.push(n);
    }
    assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [7, 8, 9]);
    assert_eq!(ring.capacity(), 3);
    ring.clear();
    assert!(ring.is_empty());
    assert!(!ring.push(1) && ring.iter().copied().eq([1]));
}

#[test]
fn the_fade_holds_then_falls_to_nothing_at_the_end_of_the_life() {
    // lifetime 45 s, fade over the last 20 s: full until 25 s.
    assert_eq!(fade(0.0, 45.0, 20.0), 1.0);
    assert_eq!(fade(25.0, 45.0, 20.0), 1.0);
    assert!((fade(35.0, 45.0, 20.0) - 0.5).abs() < 1e-6);
    assert!((fade(40.0, 45.0, 20.0) - 0.25).abs() < 1e-6);
    assert_eq!(fade(45.0, 45.0, 20.0), 0.0);
    assert_eq!(fade(100.0, 45.0, 20.0), 0.0);
    // No fade at all: a hard cut.
    assert_eq!(fade(44.9, 45.0, 0.0), 1.0);
    assert_eq!(fade(45.0, 45.0, 0.0), 0.0);
    // The whole life is the fade.
    assert!((fade(10.0, 40.0, 40.0) - 0.75).abs() < 1e-6);
    // A clock that went back is a new entry.
    assert_eq!(fade(-3.0, 45.0, 20.0), 1.0);
}

#[test]
fn the_size_rules_are_the_ones_of_the_file() {
    let l = look();
    // Scorch: body 1.5 m or more, times 1.3, between 2 and 7 m.
    assert_eq!(scorch_size(&l, 1.0), None);
    assert_eq!(scorch_size(&l, f32::NAN), None);
    assert_eq!(
        scorch_size(&l, 1.5),
        Some(2.0),
        "1.95 is lifted to the least"
    );
    assert!((scorch_size(&l, 3.0).unwrap() - 3.9).abs() < 1e-5);
    assert_eq!(scorch_size(&l, 30.0), Some(7.0));
    // Under a vehicle wreck the factor is 1.7 (WP11.12n-7): 3 m of body make 5.1 m, not 3.9.
    assert_eq!(wreck_scorch_size(&l, 1.0), None);
    assert!((wreck_scorch_size(&l, 3.0).unwrap() - 5.1).abs() < 1e-5);
    assert_eq!(wreck_scorch_size(&l, 30.0), Some(7.0));
    // Crater: splash 2 m or more, times 0.9, between 1.8 and 6 m.
    assert_eq!(crater_size(&l, 0.0), None);
    assert_eq!(crater_size(&l, 1.9), None);
    assert_eq!(crater_size(&l, 2.0), Some(1.8));
    assert!((crater_size(&l, 6.0).unwrap() - 5.4).abs() < 1e-5);
    assert_eq!(crater_size(&l, 9.0), Some(6.0));
}

#[test]
fn a_full_track_ring_keeps_the_newest_pieces_and_counts_the_rest() {
    // A segment of 1 m, so that steps of 1 m are exact in f32.
    let l = DecalLook::parse(
        &sf_data::decal_look::EMBEDDED_DECAL_LOOK
            .replacen("capacity: 3072", "capacity: 8", 1)
            .replacen("segment_m: 1.2", "segment_m: 1.0", 1),
    )
    .unwrap();
    let mut b = book_of(&l);
    assert_eq!(b.tracks().capacity(), 8);
    // A vehicle drives 25 m along x in steps of 1 m: 25 pieces into a ring of 8.
    b.follow(7, [0.0, 0.0], 0.0, &FLAT);
    for k in 1..=25 {
        b.follow(7, [k as f32, 0.0], k as f64, &FLAT);
    }
    let s = b.stats();
    assert_eq!(s.segments, 8, "fixed capacity");
    assert_eq!(s.segments_overwritten, 17, "25 made, 8 kept");
    let xs: Vec<f32> = b.tracks().iter().map(|s| s.pos[0]).collect();
    // The kept pieces are the last 8, oldest first: piece n is centred at n - 0.5.
    let want: Vec<f32> = (18..=25).map(|n| n as f32 - 0.5).collect();
    assert_eq!(xs, want);
    let born: Vec<f64> = b.tracks().iter().map(|s| s.born).collect();
    assert!(
        born.windows(2).all(|w| w[0] < w[1]),
        "oldest first: {born:?}"
    );
}

#[test]
fn a_piece_fades_over_the_end_of_its_life_and_is_not_drawn_after_it() {
    let l = look();
    let mut b = book();
    b.follow(1, [0.0, 0.0], 100.0, &FLAT);
    b.follow(1, [1.3, 0.0], 100.0, &FLAT);
    assert_eq!(b.stats().segments, 1);
    let t = l.tracks;
    let opacity = |b: &mut DecalBook, now: f64| b.build(now, None).first().map(|i| i.centre[3]);
    assert_eq!(opacity(&mut b, 100.0), Some(t.opacity));
    assert_eq!(
        opacity(&mut b, 100.0 + f64::from(t.lifetime_s - t.fade_s)),
        Some(t.opacity)
    );
    let half = 100.0 + f64::from(t.lifetime_s - t.fade_s / 2.0);
    assert!((opacity(&mut b, half).unwrap() - t.opacity * 0.5).abs() < 1e-5);
    assert_eq!(opacity(&mut b, 100.0 + f64::from(t.lifetime_s)), None);
    assert_eq!(opacity(&mut b, 1.0e6), None, "long gone");
}

#[test]
fn marks_live_by_their_own_numbers_and_the_newest_lies_on_top() {
    let l = look();
    let mut b = book();
    b.add_scorch([10.0, 10.0], 3.0, 0.0, &FLAT);
    b.add_crater([20.0, 10.0], 4.0, 1.0, &FLAT);
    let at = |b: &mut DecalBook, now: f64| -> Vec<f32> {
        b.build(now, None).iter().map(|i| i.centre[3]).collect()
    };
    assert_eq!(at(&mut b, 2.0), vec![l.scorch.opacity, l.crater.opacity]);
    let s_half = f64::from(l.scorch.lifetime_s - l.scorch.fade_s / 2.0);
    let v = at(&mut b, s_half);
    assert!((v[0] - l.scorch.opacity * 0.5).abs() < 1e-5, "{v:?}");
    assert_eq!(
        v[1], l.crater.opacity,
        "a crater lives longer than a scorch mark"
    );
    let v = at(&mut b, f64::from(l.scorch.lifetime_s) + 1.0);
    assert_eq!(
        v,
        vec![l.crater.opacity],
        "the scorch mark is gone, the crater stays"
    );
    assert!(at(&mut b, f64::from(l.crater.lifetime_s) + 2.0).is_empty());
}

#[test]
fn the_mark_ring_is_capped_too() {
    let l = look_with("capacity: 256", "capacity: 4");
    let mut b = book_of(&l);
    for k in 0..10 {
        b.add_crater([k as f32 * 5.0, 0.0], 3.0, f64::from(k), &FLAT);
    }
    let s = b.stats();
    assert_eq!((s.marks, s.marks_overwritten), (4, 6));
    let xs: Vec<f32> = b.marks().iter().map(|m| m.pos[0]).collect();
    assert_eq!(xs, [30.0, 35.0, 40.0, 45.0]);
}

#[test]
fn a_vehicle_lays_a_piece_for_every_segment_it_drives_and_a_jump_starts_a_new_line() {
    let l = look();
    let seg = l.tracks.segment_m;
    let mut b = book();
    // First sight: nothing yet.
    b.follow(3, [10.0, 20.0], 0.0, &FLAT);
    assert_eq!(b.stats().segments, 0);
    // Less than a segment: still nothing.
    b.follow(3, [10.0 + seg * 0.9, 20.0], 0.1, &FLAT);
    assert_eq!(b.stats().segments, 0);
    // 5.5 m from the start along x: floor(5.5 / 1.2) = 4 pieces, turned along +x.
    b.follow(3, [15.5, 20.0], 0.2, &FLAT);
    assert_eq!(b.stats().segments, 4);
    let pieces: Vec<Segment> = b.tracks().iter().copied().collect();
    for (k, p) in pieces.iter().enumerate() {
        assert!((p.pos[0] - (10.0 + (k as f32 + 0.5) * seg)).abs() < 1e-3);
        assert!((p.pos[1] - 20.0).abs() < 1e-4);
        assert!(p.angle.abs() < 1e-6);
    }
    // The line goes on where the last piece ended (14.8), not where the vehicle is (15.5): driving 2 m
    // along +z from there is a piece turned the other way.
    b.follow(3, [15.5, 22.0], 0.3, &FLAT);
    let last = *b.tracks().iter().last().unwrap();
    assert!(last.angle > 0.9, "turned towards +z: {}", last.angle);
    // A jump of more than max_gap_m (6 m) is a teleport: no pieces, a new line.
    let before = b.stats().segments;
    b.follow(3, [200.0, 200.0], 0.4, &FLAT);
    assert_eq!(b.stats().segments, before);
    b.follow(3, [200.0 + 2.5 * seg, 200.0], 0.5, &FLAT);
    assert_eq!(
        b.stats().segments,
        before + 2,
        "the new line starts at the landing"
    );
    // Forgotten: the next sight is a first sight again.
    let before = b.stats().segments;
    b.forget(3);
    b.follow(3, [0.0, 0.0], 0.6, &FLAT);
    assert_eq!(b.stats().segments, before);
    // Not finite: ignored.
    b.follow(3, [f32::NAN, 0.0], 0.7, &FLAT);
    assert_eq!(b.stats().segments, before);
}

#[test]
fn the_strip_continues_from_one_piece_to_the_next() {
    let mut b = book();
    let seg = b.look().tracks.segment_m;
    let tile = b.tile_len();
    // The placeholder strip is 3.2 x 6.4 m on the ground, drawn 1.7 m wide: a repeat is 3.4 m long.
    assert!((tile - 3.4).abs() < 1e-5, "{tile}");
    b.follow(0, [0.0, 0.0], 0.0, &FLAT);
    b.follow(0, [seg * 3.0, 0.0], 0.0, &FLAT);
    b.follow(0, [seg * 6.0, 0.0], 0.0, &FLAT);
    let inst = b.build(0.0, None).to_vec();
    assert_eq!(inst.len(), 6);
    for (k, i) in inst.iter().enumerate() {
        let want = (k as f32 * seg / tile).fract();
        assert!(
            (i.ground[2][1] - want).abs() < 1e-5,
            "{k}: {} vs {want}",
            i.ground[2][1]
        );
        assert!(
            (i.shape[3] - seg / tile).abs() < 1e-6,
            "repeats over a piece"
        );
        assert_eq!((i.shape[0], i.shape[1]), (seg * 0.5, 1.7 * 0.5));
    }
}

/// A ground that counts how often it is asked.
#[derive(Debug)]
struct Counting(AtomicU32);

impl Ground for Counting {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        self.0.fetch_add(1, Ordering::Relaxed);
        0.0
    }
    fn raycast(&self, _o: glam::DVec3, _d: glam::DVec3) -> Option<f64> {
        None
    }
    fn max_height(&self) -> f64 {
        0.0
    }
}

#[test]
fn an_apron_is_kept_while_given_and_dropped_when_not() {
    let mut b = book();
    let g = Counting(AtomicU32::new(0));
    let round = |b: &mut DecalBook, keys: &[u64], g: &Counting| {
        b.begin_aprons();
        for &k in keys {
            b.apron(k, [k as f32 * 30.0, 10.0], [7.0, 6.0], g);
        }
        b.end_aprons();
        b.stats().aprons
    };
    assert_eq!(round(&mut b, &[1, 2, 3], &g), 3);
    let sampled = g.0.load(Ordering::Relaxed);
    assert_eq!(sampled, 3 * 9, "the 3 x 3 lattice of each, once");
    assert_eq!(round(&mut b, &[1, 2, 3], &g), 3);
    assert_eq!(
        g.0.load(Ordering::Relaxed),
        sampled,
        "a pad given again unchanged is not sampled again"
    );
    assert_eq!(round(&mut b, &[2], &g), 1, "the others are gone");
    // A moved structure (a new footprint under the same key) is made again.
    b.begin_aprons();
    b.apron(2, [99.0, 99.0], [7.0, 6.0], &g);
    b.end_aprons();
    assert_eq!(g.0.load(Ordering::Relaxed), sampled + 9);
    assert_eq!(b.build(0.0, None).len(), 1);
    assert_eq!(b.build(0.0, None)[0].centre[0], 99.0);
}

#[test]
fn an_apron_is_opaque_and_never_fades() {
    let l = look();
    let mut b = book();
    b.begin_aprons();
    b.apron(1, [0.0, 0.0], [6.0, 6.0], &FLAT);
    b.end_aprons();
    for now in [0.0, 1.0e4] {
        let i = b.build(now, None)[0];
        assert_eq!(i.centre[3], l.apron.opacity);
        assert_eq!(i.shape[3], 0.0, "stretched, not repeated");
        // Flat ground at 0: the lift, and the extra for a pad of 12 m across.
        let want = l.lift + l.lift_per_m * 12.0;
        assert!((i.centre[1] - want).abs() < 1e-6, "{}", i.centre[1]);
    }
}

/// A plane rising 0.5 m for every metre along x.
#[derive(Debug)]
struct Slope;

impl Ground for Slope {
    fn height(&self, x: f64, _z: f64) -> f64 {
        0.5 * x
    }
    fn raycast(&self, _o: glam::DVec3, _d: glam::DVec3) -> Option<f64> {
        None
    }
    fn max_height(&self) -> f64 {
        100.0
    }
}

#[test]
fn the_lattice_follows_the_ground_and_a_cliff_is_clamped() {
    // Centre at x = 10 on the slope (height 5), half 4 along x, 2 across, not turned.
    let (base, rel) = sample_lattice(&Slope, [10.0, 0.0], [4.0, 2.0], 0.0);
    assert_eq!(base, 5.0);
    for (i, p) in LATTICE.iter().enumerate() {
        assert!((rel[i] - 0.5 * p[0] * 4.0).abs() < 1e-5, "{i}: {}", rel[i]);
    }
    // Turned a quarter: along is +z now, across is -x: the height changes across the decal.
    let (_, rel) = sample_lattice(&Slope, [10.0, 0.0], [4.0, 2.0], std::f32::consts::FRAC_PI_2);
    assert!((rel[1] - 1.0).abs() < 1e-4, "across -1 is +x: {}", rel[1]);
    assert!((rel[7] + 1.0).abs() < 1e-4 && rel[3].abs() < 1e-4 && rel[5].abs() < 1e-4);
    // A wall of 100 m: no point is more than the slope limit above or below its distance.
    #[derive(Debug)]
    struct Wall;
    impl Ground for Wall {
        fn height(&self, x: f64, _z: f64) -> f64 {
            if x > 10.0 { 100.0 } else { 0.0 }
        }
        fn raycast(&self, _o: glam::DVec3, _d: glam::DVec3) -> Option<f64> {
            None
        }
        fn max_height(&self) -> f64 {
            100.0
        }
    }
    let half = [4.0, 2.0];
    let (_, rel) = sample_lattice(&Wall, [10.0, 0.0], half, 0.0);
    for (i, p) in LATTICE.iter().enumerate() {
        let reach = (p[0] * half[0]).hypot(p[1] * half[1]) * crate::shadow::MAX_SLOPE;
        assert!(rel[i].abs() <= reach + 1e-4, "{i}: {} > {reach}", rel[i]);
    }
    assert!(
        rel[2] > 3.0,
        "the far side is lifted up to the limit: {}",
        rel[2]
    );
    // A ground that answers NaN is flat.
    #[derive(Debug)]
    struct Broken;
    impl Ground for Broken {
        fn height(&self, _x: f64, _z: f64) -> f64 {
            f64::NAN
        }
        fn raycast(&self, _o: glam::DVec3, _d: glam::DVec3) -> Option<f64> {
            None
        }
        fn max_height(&self) -> f64 {
            0.0
        }
    }
    let (base, rel) = sample_lattice(&Broken, [0.0, 0.0], half, 0.0);
    assert_eq!((base, rel), (0.0, [0.0; 9]));
}

#[test]
fn off_makes_nothing() {
    let l = look_with("enabled: true", "enabled: false");
    let mut b = book_of(&l);
    b.add_scorch([1.0, 1.0], 3.0, 0.0, &FLAT);
    b.add_crater([1.0, 1.0], 3.0, 0.0, &FLAT);
    b.follow(1, [0.0, 0.0], 0.0, &FLAT);
    b.follow(1, [5.0, 0.0], 0.0, &FLAT);
    b.begin_aprons();
    b.apron(1, [0.0, 0.0], [5.0, 5.0], &FLAT);
    b.end_aprons();
    let s = b.stats();
    assert_eq!((s.marks, s.segments, s.aprons), (0, 0, 0));
    assert!(b.build(0.0, None).is_empty());
}

#[test]
fn a_decal_outside_the_view_is_left_out() {
    let mut b = book();
    b.add_scorch([0.0, 0.0], 3.0, 0.0, &FLAT);
    b.add_scorch([500.0, 500.0], 3.0, 0.0, &FLAT);
    let eye = glam::Vec3::new(0.0, 30.0, 20.0);
    let view = glam::camera::rh::view::look_at_mat4(eye, glam::Vec3::ZERO, glam::Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(1.0, 1.0, 1.0, 200.0);
    let f = Frustum::from_view_proj(proj * view);
    assert_eq!(b.build(0.0, None).len(), 2);
    let kept = b.build(0.0, Some(&f)).to_vec();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].centre[0], 0.0);
}

#[test]
fn the_variant_and_the_turn_are_not_random() {
    let run = || {
        let mut b = book();
        for k in 0..20 {
            b.add_crater([k as f32 * 3.0, 1.0], 3.0, 0.0, &FLAT);
        }
        b.build(0.0, None).to_vec()
    };
    assert_eq!(run(), run());
    // Both craters of the placeholder atlas are used.
    let uv: std::collections::BTreeSet<[u32; 4]> =
        run().iter().map(|i| i.uv.map(f32::to_bits)).collect();
    assert_eq!(uv.len(), 2);
}

#[test]
fn the_placeholder_atlas_has_every_kind_and_is_the_same_everywhere() {
    let a = DecalAtlas::placeholder(&look().placeholder);
    a.check().unwrap();
    for kind in DecalKind::ALL {
        assert!(a.of_kind(kind).count() >= 1, "{kind:?}");
    }
    assert_eq!(a.of_kind(DecalKind::Scorch).count(), 2);
    assert_eq!(a.of_kind(DecalKind::Crater).count(), 2);
    assert_eq!((a.width, a.height, a.rgba.len()), (512, 256, 512 * 256 * 4));
    // FNV-1a of the bytes: the picture is drawn with integer hashes and `sqrt` only, so it is the same
    // on every machine. A change of the drawing changes this number.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in &a.rgba {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    assert_eq!(
        h, PLACEHOLDER_HASH,
        "the placeholder atlas changed: {h:#018x}"
    );
}

/// Measured with the shipped colours (`the_placeholder_atlas_has_every_kind_and_is_the_same_everywhere`).
const PLACEHOLDER_HASH: u64 = 0x9e63_32fa_4539_6449;

#[test]
fn the_placeholder_strip_wraps_and_its_padding_keeps_a_colour() {
    let a = DecalAtlas::placeholder(&look().placeholder);
    let strip = a
        .entries
        .iter()
        .find(|e| e.kind == DecalKind::Track)
        .unwrap();
    assert!(strip.tile_y);
    let [x, y, w, h] = strip.rect;
    let at = |tx: u32, ty: u32| {
        let i = (ty * a.width + tx) as usize * 4;
        [a.rgba[i], a.rgba[i + 1], a.rgba[i + 2], a.rgba[i + 3]]
    };
    for tx in x..x + w {
        // The row above the strip is its last row, the row below is its first.
        assert_eq!(at(tx, y - 1), at(tx, y + h - 1), "above, column {tx}");
        assert_eq!(at(tx, y + h), at(tx, y), "below, column {tx}");
    }
    // Transparent texels keep the colour of their kind: nothing blends toward black in a mip or a filter.
    let c = look().placeholder;
    for e in &a.entries {
        let [x, y, _, _] = e.rect;
        let corner = at(x - 2, y.saturating_sub(2).max(1));
        assert_eq!(corner[3], 0, "{}: the padding is clear", e.name);
        let want = match e.kind {
            DecalKind::Apron => c.apron,
            DecalKind::Scorch => c.scorch,
            DecalKind::Crater => c.crater_floor,
            DecalKind::Track => c.track,
        };
        assert_eq!((corner[0], corner[1], corner[2]), want, "{}", e.name);
    }
}

/// The manifest as `tools/sf_fx_gen` writes it (WP11.12f), shortened to two entries per kind and with
/// its flipbooks left in: the loader must read this text.
const FX_GEN_MANIFEST: &str = r#"// Written by `cargo run -p sf_fx_gen` from assets/config/fx_gen.ron: do not edit.
(
    decal_atlas: (
        file: "ground_decals.png",
        size: (64, 32),
        padding: 4,
        entries: [
            (name: "apron_a", kind: Apron, rect: (x: 0, y: 0, w: 16, h: 16), world_mm: (12000, 12000), tile_y: false),
            (name: "scorch_a", kind: Scorch, rect: (x: 16, y: 0, w: 8, h: 8), world_mm: (3600, 3600), tile_y: false),
            (name: "crater_small_a", kind: Crater, rect: (x: 24, y: 0, w: 8, h: 8), world_mm: (2400, 2400), tile_y: false),
            (name: "track_strip", kind: Track, rect: (x: 32, y: 0, w: 8, h: 16), world_mm: (3200, 6400), tile_y: true),
        ],
    ),
    flipbooks: [
        (name: "smoke_puff", kind: Smoke, file: "smoke_puff.png", size: (1024, 1024), frame_px: 128, grid: (8, 8), frames: 64, frame_ms: 100, world_mm: (4000, 4000)),
    ],
)
"#;

fn fx_gen_png() -> Vec<u8> {
    let mut px = vec![0u8; 64 * 32 * 4];
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[(i % 251) as u8, 90, 60, 255]);
    }
    crate::texture::encode_png(64, 32, &px)
}

#[test]
fn the_manifest_of_the_effect_generator_is_read() {
    let a = DecalAtlas::from_parts(&fx_gen_png(), FX_GEN_MANIFEST).unwrap();
    assert_eq!((a.width, a.height), (64, 32));
    assert_eq!(a.entries.len(), 4);
    let strip = &a.entries[3];
    assert_eq!(strip.name, "track_strip");
    assert_eq!(strip.kind, DecalKind::Track);
    assert_eq!(
        (strip.rect, strip.world_mm, strip.tile_y),
        ([32, 0, 8, 16], [3200, 6400], true)
    );
    assert_eq!(a.uv_rect(3), [0.5, 0.0, 0.625, 0.5]);
    // The book takes it: the strip's aspect is the manifest's.
    let mut l = look();
    l.atlas = None;
    let b = DecalBook::new(&l, &a);
    assert!((b.tile_len() - l.tracks.width_m * 2.0).abs() < 1e-5);
}

#[test]
fn a_manifest_that_does_not_fit_the_picture_is_refused_with_the_reason() {
    let png = fx_gen_png();
    let err = |manifest: &str| DecalAtlas::from_parts(&png, manifest).unwrap_err();
    assert!(
        err(&FX_GEN_MANIFEST.replace("size: (64, 32)", "size: (64, 64)"))
            .contains("manifest says 64 x 64")
    );
    assert!(
        err(&FX_GEN_MANIFEST.replace("x: 32, y: 0, w: 8", "x: 60, y: 0, w: 8")).contains("outside")
    );
    assert!(err(&FX_GEN_MANIFEST.replace("w: 16, h: 16", "w: 0, h: 16")).contains("zero"));
    assert!(err(&FX_GEN_MANIFEST.replace("kind: Crater", "kind: Scorch")).contains("Crater"));
    assert!(err("(").contains("manifest"));
    assert!(
        DecalAtlas::from_parts(b"not a png", FX_GEN_MANIFEST)
            .unwrap_err()
            .contains("png")
    );
}

#[test]
fn load_falls_back_to_the_placeholder_and_says_why() {
    let dir = std::env::temp_dir().join(format!("sf_decal_atlas_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("fx")).unwrap();
    let l = look();
    // Nothing there: the placeholder, with the reason.
    let (a, why) = DecalAtlas::load(&l, &dir);
    assert_eq!(a.entries.len(), 6);
    let why = why.unwrap();
    assert!(why.contains("ground_decals.png") && why.ends_with("drawing the placeholder atlas"));
    // The files there, but no relief for the craters: the atlas of the files with flat craters, and the reason.
    std::fs::write(dir.join("fx/ground_decals.png"), fx_gen_png()).unwrap();
    std::fs::write(dir.join("fx/fx_manifest.ron"), FX_GEN_MANIFEST).unwrap();
    let (a, why) = DecalAtlas::load(&l, &dir);
    assert!(a.entries.len() == 4 && a.craters.is_none());
    let why = why.unwrap();
    assert!(why.contains("crater_atlas") && why.ends_with("the craters are drawn flat"));
    assert!(!why.contains("placeholder"), "{why}");
    // Relief switched off: no reason to give.
    let mut flat = l.clone();
    flat.relief.enabled = false;
    let (a, why) = DecalAtlas::load(&flat, &dir);
    assert_eq!((a.entries.len(), why), (4, None));
    // Files that do not agree: the placeholder, with the reason.
    std::fs::write(dir.join("fx/fx_manifest.ron"), "(oops)").unwrap();
    let (a, why) = DecalAtlas::load(&l, &dir);
    assert_eq!(a.entries.len(), 6);
    assert!(why.unwrap().contains("manifest"));
    // No atlas named: the placeholder, and nothing to explain.
    let mut none = l;
    none.atlas = None;
    let (a, why) = DecalAtlas::load(&none, &dir);
    assert_eq!((a.entries.len(), why), (6, None));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_bigger_decal_floats_higher() {
    let l = look();
    let mut b = book();
    b.add_crater([0.0, 0.0], 2.0, 0.0, &FLAT);
    b.add_crater([20.0, 0.0], 6.0, 0.0, &FLAT);
    b.follow(1, [40.0, 0.0], 0.0, &FLAT);
    b.follow(1, [42.0, 0.0], 0.0, &FLAT);
    let y: Vec<f32> = b.build(0.0, None).iter().map(|i| i.centre[1]).collect();
    // Aprons, then tracks, then marks: the piece (1.7 m across), the craters of 2 and 6 m.
    assert_eq!(y.len(), 3);
    let want = |size: f32| l.lift + l.lift_per_m * size;
    assert!((y[0] - want(1.7)).abs() < 1e-6, "{y:?}");
    assert!((y[1] - want(2.0)).abs() < 1e-6, "{y:?}");
    assert!((y[2] - want(6.0)).abs() < 1e-6, "{y:?}");
    assert!(y[2] > y[1] && y[1] > y[0], "{y:?}");
}

/// A book with an apron, a track of 4 pieces and a scorch mark and a crater, as `look` gives them.
fn cut_scene(look: &DecalLook) -> DecalBook {
    let mut b = book_of(look);
    b.begin_aprons();
    b.apron(7, [0.0, 0.0], [6.0, 6.0], &FLAT);
    for i in 0..5 {
        b.follow(1, [i as f32 * 1.3, 20.0], 1.0, &FLAT);
    }
    b.add_scorch([10.0, 10.0], 3.0, 1.0, &FLAT);
    b.add_crater([20.0, 10.0], 4.0, 1.0, &FLAT);
    b
}

/// WP11.11t (P3): past `tracks.far_at` no track piece is drawn and past `marks.far_at` no mark; the apron stays at
/// every zoom. Before `far_at - fade_band` nothing changes.
#[test]
fn past_far_at_no_track_or_mark_is_drawn_and_the_apron_stays() {
    let l = look();
    let (t, m) = (l.tracks, l.marks);
    assert!(
        t.far_at < 1.0 && m.far_at < 1.0 && t.far_at < m.far_at,
        "{t:?} {m:?}"
    );
    let mut b = cut_scene(&l);
    let near = b.build(2.0, None).to_vec();
    assert_eq!(near.len(), 1 + 4 + 2);
    let count = |b: &mut DecalBook, zoom: f32| {
        b.set_zoom(zoom);
        b.build(2.0, None).len()
    };
    assert_eq!(
        count(&mut b, t.far_at - t.fade_band),
        7,
        "all at the band's start"
    );
    assert_eq!(
        count(&mut b, t.far_at + 0.001),
        1 + 2,
        "no track past far_at"
    );
    assert_eq!(
        count(&mut b, m.far_at + 0.001),
        1,
        "only the apron past both"
    );
    assert_eq!(count(&mut b, 1.0), 1);
    b.set_zoom(1.0);
    assert_eq!(
        b.build(2.0, None)[0].centre[3],
        l.apron.opacity,
        "the apron keeps its opacity"
    );
}

/// In the band before `far_at` the opacity of a track piece and of a mark falls with the zoom, never rising, from
/// the full one to nothing.
#[test]
fn in_the_fade_band_the_opacity_falls_with_the_zoom() {
    let l = look();
    let mut b = cut_scene(&l);
    let mut last = (f32::MAX, f32::MAX);
    for step in 0..=40 {
        let zoom = step as f32 / 40.0;
        b.set_zoom(zoom);
        let inst = b.build(2.0, None).to_vec();
        // The apron first, then the tracks, then the marks.
        let track = inst
            .get(1)
            .filter(|_| inst.len() > 3)
            .map_or(0.0, |i| i.centre[3]);
        let mark = inst
            .last()
            .filter(|_| inst.len() > 1)
            .map_or(0.0, |i| i.centre[3]);
        assert!(
            track <= last.0 && mark <= last.1,
            "zoom {zoom}: {track} {mark} after {last:?}"
        );
        last = (track, mark);
        if zoom <= l.tracks.far_at - l.tracks.fade_band {
            assert_eq!(track, l.tracks.opacity, "zoom {zoom}");
        }
    }
    assert_eq!(last, (0.0, 0.0));
    let mid = l.tracks.far_at - l.tracks.fade_band / 2.0;
    assert!((zoom_fade(l.tracks.far_at, l.tracks.fade_band, mid) - 0.5).abs() < 1e-5);
}

/// `far_at: 1` is the instance list of before bit for bit at every zoom.
#[test]
fn far_at_one_is_the_old_list_bit_for_bit() {
    let l = look_with(
        "far_at: 0.6, fade_band: 0.15",
        "far_at: 1.0, fade_band: 0.15",
    );
    let l = DecalLook {
        marks: sf_data::decal_look::Marks {
            far_at: 1.0,
            ..l.marks
        },
        ..l
    };
    let mut b = cut_scene(&l);
    let old = b.build(2.0, None).to_vec();
    for zoom in [0.0, 0.3, 0.7, 0.95, 1.0] {
        b.set_zoom(zoom);
        let now = b.build(2.0, None).to_vec();
        assert_eq!(
            bytemuck::cast_slice::<DecalInstance, u8>(&now),
            bytemuck::cast_slice::<DecalInstance, u8>(&old),
            "zoom {zoom}"
        );
    }
}

/// The shipped atlas, relief and all.
fn shipped() -> DecalAtlas {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let (atlas, why) = DecalAtlas::load(&look(), &assets);
    assert_eq!(why, None);
    atlas
}

#[test]
fn relief_craters_vary_by_place_and_are_sized_by_the_shell() {
    let atlas = shipped();
    let craters = atlas.craters.as_ref().unwrap();
    let spread = craters.spread;
    let mut seen = std::collections::BTreeSet::new();
    let mut angles = std::collections::BTreeSet::new();
    let run = || {
        let mut b = DecalBook::new(&look(), &atlas);
        for i in 0..90 {
            let size = [2.0, 5.4, 6.0][i % 3];
            b.add_crater([i as f32 * 30.0, 7.0], size, 0.0, &FLAT);
        }
        b
    };
    let b = run();
    for (i, m) in b.marks().iter().enumerate() {
        assert!(m.relief);
        let size = [2.0f32, 5.4, 6.0][i % 3];
        let class = [CraterClass::Small, CraterClass::Medium, CraterClass::Large][i % 3];
        assert_eq!(craters.entries[m.entry as usize / 2].0, class, "{i}");
        let share = m.size / spread / (size * look().relief.rim_share);
        assert!((0.77..=1.23).contains(&share), "{i}: {share}");
        seen.insert(m.entry);
        angles.insert(m.angle.to_bits());
    }
    // Every picture and its mirror image, each turned its own way, and the same the next time.
    assert_eq!(seen.len(), 2 * craters.entries.len());
    assert_eq!(angles.len(), 90);
    let again = run();
    assert!(b.marks().iter().eq(again.marks().iter()));
}

#[test]
fn a_shell_in_an_older_crater_deepens_it_and_one_beside_it_does_not() {
    let atlas = shipped();
    let l = look();
    let mut b = DecalBook::new(&l, &atlas);
    b.add_crater([10.0, 10.0], 5.4, 0.0, &FLAT);
    let first = *b.marks().iter().next().unwrap();
    let radius = 0.5 * first.size / atlas.craters.as_ref().unwrap().spread;
    b.add_crater([10.0 + 0.7 * radius, 10.0], 5.4, 50.0, &FLAT);
    assert_eq!(b.marks().len(), 1);
    let m = b.marks().iter().next().unwrap();
    assert!(m.size >= first.size * 1.079 && m.born == 50.0 && m.pos == first.pos);
    b.add_crater([10.0 + 3.0 * radius, 10.0], 5.4, 50.0, &FLAT);
    assert_eq!(b.marks().len(), 2);
    // It stops growing.
    for _ in 0..50 {
        b.add_crater([10.0, 10.0], 5.4, 60.0, &FLAT);
    }
    let last = b.marks().iter().last().unwrap();
    assert_eq!(last.pos, first.pos, "the renewed one is the newest");
    let rim = last.size / atlas.craters.as_ref().unwrap().spread;
    assert!((rim - l.relief.max_rim_m).abs() < 1e-4, "{rim}");
    // One that is gone is not deepened.
    b.add_crater(
        [10.0, 10.0],
        5.4,
        60.0 + f64::from(l.crater.lifetime_s),
        &FLAT,
    );
    assert_eq!(b.marks().len(), 3);
}

#[test]
fn a_renewed_crater_is_the_last_to_drop_out_of_a_full_ring() {
    let mut l = look();
    l.marks.capacity = 3;
    let mut b = DecalBook::new(&l, &shipped());
    let mut dig = |x: f32, now: f64| {
        b.add_crater([x, 0.0], 5.4, now, &FLAT);
        b.marks().iter().map(|m| m.pos[0]).collect::<Vec<_>>()
    };
    // The ring has come round once: its oldest entry is not the first in memory.
    for (k, x) in [0.0, 30.0, 60.0, 90.0].into_iter().enumerate() {
        dig(x, k as f64);
    }
    assert_eq!(dig(30.0, 10.0), [60.0, 90.0, 30.0], "renewed");
    assert_eq!(dig(120.0, 11.0), [90.0, 30.0, 120.0]);
    assert_eq!(dig(150.0, 12.0), [30.0, 120.0, 150.0]);
    assert_eq!(dig(180.0, 13.0), [120.0, 150.0, 180.0]);
    assert_eq!(b.stats().marks_overwritten, 4);
}

/// Water at x under 10, a bridge from 40, flat land between.
#[derive(Debug)]
struct Banks;

impl Ground for Banks {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        0.0
    }
    fn raycast(&self, _o: glam::DVec3, _d: glam::DVec3) -> Option<f64> {
        None
    }
    fn max_height(&self) -> f64 {
        0.0
    }
    fn can_dig(&self, x: f64, _z: f64) -> bool {
        (10.0..40.0).contains(&x)
    }
}

#[test]
fn a_shell_on_water_or_a_bridge_is_not_in_the_book() {
    let atlas = shipped();
    let mut b = DecalBook::new(&look(), &atlas);
    b.add_crater([9.8, 0.0], 5.4, 0.0, &Banks);
    b.add_crater([40.2, 0.0], 5.4, 0.0, &Banks);
    b.build(0.0, None);
    assert_eq!((b.marks().len(), b.bare_discs().count()), (0, 0));
    // One on the bank is dug, as if the two had never fallen; one in the water beside it does not deepen it.
    b.add_crater([10.2, 0.0], 5.4, 1.0, &Banks);
    let mut alone = DecalBook::new(&look(), &atlas);
    alone.add_crater([10.2, 0.0], 5.4, 1.0, &Banks);
    b.add_crater([9.8, 0.0], 5.4, 2.0, &Banks);
    assert_eq!(b.marks().len(), 1);
    assert!(b.marks().iter().eq(alone.marks().iter()));
}

#[test]
fn relief_craters_fade_as_the_flat_ones_lie_over_scorch_and_bare_the_ground() {
    let atlas = shipped();
    let l = look();
    let mut b = DecalBook::new(&l, &atlas);
    b.add_crater([10.0, 10.0], 5.4, 0.0, &FLAT);
    b.add_scorch([11.0, 10.0], 4.0, 0.0, &FLAT);
    let d = b.build(0.0, None);
    assert_eq!((d[0].shape[3], d[1].shape[3]), (0.0, RELIEF_MARK));
    let life = f64::from(l.crater.lifetime_s);
    let half = b.build(life - f64::from(l.crater.fade_s) * 0.5, None);
    assert!((half[0].centre[3] - l.crater.opacity * 0.5).abs() < 0.01);
    let discs: Vec<_> = b.bare_discs().collect();
    let m = b.marks().iter().next().unwrap();
    let rim = 0.5 * m.size / atlas.craters.as_ref().unwrap().spread;
    assert_eq!(discs.len(), 1);
    assert!(discs[0].0 == [10.0, 10.0] && (discs[0].1 - rim * l.relief.bare).abs() < 1e-4);
    assert!(b.build(life, None).is_empty());
    assert_eq!(b.bare_discs().count(), 0);
}

#[test]
fn with_relief_off_the_craters_are_the_flat_ones_bit_for_bit() {
    let mut off = look();
    off.relief.enabled = false;
    let atlas = shipped();
    let mut plain = atlas.clone();
    plain.craters = None;
    let run = |look: &DecalLook, atlas: &DecalAtlas| {
        let mut b = DecalBook::new(look, atlas);
        b.add_crater([10.0, 10.0], 5.4, 0.0, &FLAT);
        b.add_scorch([11.0, 10.0], 4.0, 0.0, &FLAT);
        b.add_crater([10.4, 10.0], 5.4, 0.0, &FLAT);
        assert_eq!(b.bare_discs().count(), 0);
        b.build(1.0, None).to_vec()
    };
    let flat = run(&off, &atlas);
    assert_eq!(flat, run(&look(), &plain));
    // In the order they were made, each from the flat atlas.
    assert_eq!(flat.len(), 3);
    assert!(flat.iter().all(|d| d.shape[3] == 0.0));
}

#[test]
fn a_crater_file_that_does_not_fit_is_refused() {
    let fx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fx");
    let png = std::fs::read(fx.join("ground_craters.png")).unwrap();
    let text = plain(&std::fs::read_to_string(fx.join("fx_manifest.ron")).unwrap());
    let (head, tail) = text.split_at(text.find("crater_atlas").unwrap());
    let read = |from: &str, to: &str| {
        assert!(tail.contains(from), "{from}");
        let text = format!("{head}{}", tail.replace(from, to));
        CraterRelief::from_parts(&png, &text, &look().relief)
    };
    assert!(read("class: Large", "class: Large").is_ok());
    let err = |from, to| read(from, to).unwrap_err();
    assert!(err("class: Large", "class: Small").contains("Large"));
    assert!(err("size: (1024, 512)", "size: (1024, 1024)").contains("size"));
    assert!(err("x: 8,", "x: 1000,").contains("outside"));
    assert!(err("w: 240, h: 240", "w: 240, h: 200").contains("one size"));
    assert!(CraterRelief::from_parts(b"no", &text, &look().relief).is_err());
}

#[test]
fn a_crater_picture_is_cut_off_where_its_earth_ends_and_keeps_its_scale() {
    let fx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fx");
    let png = std::fs::read(fx.join("ground_craters.png")).unwrap();
    let text = std::fs::read_to_string(fx.join("fx_manifest.ron")).unwrap();
    let read = |end: f32| {
        let mut l = look().relief;
        l.fringe.1 = end;
        CraterRelief::from_parts(&png, &text, &l).unwrap()
    };
    let (whole, cut) = (read(4.0), read(look().relief.fringe.1));
    assert_eq!(whole.spread, 2.15);
    assert_eq!(whole.entries[0].1, [8, 8, 240, 240]);
    // Within a texel of the end, about the same middle.
    assert!((cut.spread - 2.0).abs() < 0.02, "{}", cut.spread);
    for (a, b) in whole.entries.iter().zip(&cut.entries) {
        let mid = |r: [u32; 4]| [2 * r[0] + r[2], 2 * r[1] + r[3]];
        assert_eq!(mid(a.1), mid(b.1));
        assert!((b.1[2] as f32 / a.1[2] as f32 - cut.spread / whole.spread).abs() < 1e-5);
    }
    // A height is the same number of metres.
    assert!((whole.low * whole.spread - cut.low * cut.spread).abs() < 1e-5);
    assert!((whole.high * whole.spread - cut.high * cut.spread).abs() < 1e-5);
}

#[test]
fn the_eight_sides_of_a_crater_lie_round_its_circle() {
    let shader = include_str!("../../../../assets/shaders/decal.wgsl");
    let line = "select(1.0, select(1.083, 0.765, a != 1u && b != 1u), in.shape.w < 0.0)";
    assert!(shader.contains(line));
    // The nearest a side comes to the middle: the pictures reach to 1.
    let (p, q) = ([1.083f32, 0.0], [0.765f32, 0.765]);
    let cross = p[0] * q[1] - p[1] * q[0];
    let near = cross / (q[0] - p[0]).hypot(q[1] - p[1]);
    assert!((1.0..1.01).contains(&near), "{near}");
}
