//! The effect sprites (WP11.11q1b), CPU side: the layouts the shader reads, what a sheet is refused for, the frame of an
//! age, the colour, the order, the glow and the load of the benchmark. The pixels are in `tests/gpu/sprite_gpu.rs`.

use super::*;
use crate::camera::{Camera, CameraConfig, DVec2};

fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The text from `head` to the first `end` after it, `end` with it.
fn part<'a>(wgsl: &'a str, head: &str, end: &str) -> &'a str {
    let at = wgsl.find(head).unwrap_or_else(|| panic!("{head}"));
    let to = wgsl[at..].find(end).unwrap();
    &wgsl[at..at + to + end.len()]
}

/// The names and types of the members of a struct.
fn members(wgsl: &str, name: &str) -> Vec<String> {
    part(wgsl, &format!("struct {name} {{"), "};")
        .lines()
        .map(str::trim)
        .filter(|l| l.contains(':') && !l.starts_with("//"))
        .map(String::from)
        .collect()
}

fn entry(name: &str) -> SpriteEntry {
    SpriteEntry {
        name: name.into(),
        cell: (0, 0),
        span: (1, 1),
        columns: 4,
        frames: 4,
        frame_ms: 100,
        loops: false,
        world_m: [2.0, 1.0],
        pivot: [0.5, 0.5],
        turn: Turn::Free,
        lit: false,
    }
}

/// Four cells of 16 px in a row; the pictures hold `texel`.
fn sheet(texel: [u8; 4]) -> SpriteSheet {
    let mut rgba = vec![0u8; 64 * 16 * 4];
    for (i, t) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 16, i / 64);
        if (4..12).contains(&x) && (4..12).contains(&y) {
            t.copy_from_slice(&texel);
        }
    }
    SpriteSheet {
        size: (64, 16),
        cell_px: 16,
        gutter: 4,
        entries: vec![entry("plain")],
        rgba,
    }
}

fn view() -> (Mat4, (u32, u32)) {
    let mut c = Camera::new(
        CameraConfig {
            map_size: DVec2::new(256.0, 256.0),
            ..CameraConfig::default()
        },
        1920,
        1080,
    );
    c.set_zoom(0.30);
    c.set_focus(DVec2::new(128.0, 128.0));
    (c.view_proj(), (1920, 1080))
}

#[test]
fn the_layouts_are_the_ones_the_shader_reads() {
    let text = plain(SPRITE_SHADER);
    let vec4s = |n: &str| members(&text, n).len();
    // The vertex index is not in the buffer.
    assert_eq!(std::mem::size_of::<SpriteInstance>(), 64);
    assert_eq!(vec4s("SpriteIn"), 1 + 4);
    assert_eq!(std::mem::size_of::<FxLight>(), 32);
    assert_eq!(vec4s("Light"), 2);
    assert!(text.contains(&format!("lights: array<Light, {LIGHT_CAPACITY}>")));
    assert_eq!(std::mem::size_of::<TableEntry>(), 64);
    assert_eq!(vec4s("Entry"), 4);
    assert_eq!(std::mem::size_of::<FxParams>(), 5 * 16 + TABLE_SIZE * 64);
    assert_eq!(vec4s("FxParams"), 6);
    assert!(text.contains(&format!("table: array<Entry, {TABLE_SIZE}>")));
    assert_eq!(std::mem::offset_of!(SpriteInstance, axis_mode), 16);
    assert_eq!(std::mem::offset_of!(SpriteInstance, colour), 32);
    assert_eq!(std::mem::offset_of!(SpriteInstance, anim), 48);
    assert_eq!(std::mem::offset_of!(FxParams, table), 80);
}

#[test]
fn a_table_entry_holds_the_picture_inside_its_gutter() {
    let mut s = sheet([255; 4]);
    s.entries[0] = SpriteEntry {
        cell: (1, 0),
        columns: 3,
        frames: 3,
        loops: true,
        pivot: [0.25, 0.75],
        ..entry("a")
    };
    let t = TableEntry::of(&s, &s.entries[0]);
    assert_eq!(t.rect, [20.0 / 64.0, 0.25, 0.125, 0.5]);
    assert_eq!(t.grid, [0.25, 1.0, 3.0, 3.0]);
    assert_eq!(t.size, [2.0, 1.0, 0.25, 0.75]);
    assert_eq!(t.play, [1.0, 1.0, 0.0, 0.0]);
    s.entries[0].lit = true;
    assert_eq!(TableEntry::of(&s, &s.entries[0]).play[2], 1.0);
}

#[test]
fn the_copies_in_the_shader_are_the_ones_of_the_smoke() {
    let ours = &plain(SPRITE_SHADER);
    let smoke = &plain(crate::smoke::SMOKE_SHADER);
    for name in ["Globals", "HazeParams"] {
        assert_eq!(members(ours, name), members(smoke, name), "{name}");
    }
    for name in ["haze_amount", "fog_explored", "haze_colour"] {
        let head = format!("fn {name}(");
        assert_eq!(part(ours, &head, "\n}"), part(smoke, &head, "\n}"));
    }
}

#[test]
fn a_sheet_that_does_not_fit_its_picture_is_refused() {
    assert_eq!(sheet([255; 4]).check(), Ok(()));
    let refused = |why: &str, change: &dyn Fn(&mut SpriteSheet)| {
        let mut s = sheet([255; 4]);
        change(&mut s);
        let e = s.check().expect_err(why);
        assert!(e.contains(why), "{e}, not {why}");
    };
    refused("not a picture", &|s| s.size = (64, 32));
    refused("not a picture", &|s| s.size = (0, 0));
    refused("whole cells", &|s| s.cell_px = 0);
    refused("whole cells", &|s| s.cell_px = 24);
    refused("gutter", &|s| s.gutter = 3);
    refused("gutter", &|s| s.gutter = 5);
    refused("entries", &|s| s.entries.clear());
    refused("entries", &|s| s.entries = vec![entry("a"); 17]);
    let entry = |why: &str, change: &dyn Fn(&mut SpriteEntry)| {
        refused(why, &|s| change(&mut s.entries[0]));
    };
    entry("no columns", &|e| e.columns = 0);
    entry("no columns", &|e| e.frames = 0);
    entry("no columns", &|e| e.span = (0, 1));
    entry("outside the picture", &|e| e.cell = (1, 0));
    entry("outside the picture", &|e| e.cell = (u32::MAX, 0));
    entry("outside the picture", &|e| e.frames = 5);
    entry("outside the picture", &|e| e.span = (2, 1));
    entry("no time a frame", &|e| {
        e.frame_ms = 0;
        e.loops = true;
    });
    entry("one frame", &|e| e.frames = 1);
    entry("no size", &|e| e.world_m[1] = 0.0);
    entry("no size", &|e| e.world_m[0] = f32::NAN);
    entry("pivot", &|e| e.pivot[0] = 1.2);
}

#[test]
fn a_book_stops_at_its_last_frame_or_comes_round() {
    let mut e = entry("a");
    let at = |e: &SpriteEntry, s: f32| (e.frame_at(s) * 100.0).round() / 100.0;
    assert_eq!(
        [0.0, 0.15, 9.0, -1.0].map(|s| at(&e, s)),
        [0.0, 1.5, 3.0, 0.0]
    );
    e.loops = true;
    assert_eq!([0.35, 0.45].map(|s| at(&e, s)), [3.5, 0.5]);
    e.frame_ms = 0;
    assert_eq!(at(&e, 5.0), 0.0);
}

#[test]
fn the_light_of_the_scene_falls_on_the_lit_ones_only() {
    let mut e = entry("a");
    let (tint, light) = ([1.0, 0.5, 0.2], [2.0, 1.0, 0.5]);
    assert_eq!(e.colour(tint, 0.5, light), [0.5, 0.25, 0.1, 0.5]);
    e.lit = true;
    assert_eq!(e.colour(tint, 0.5, light), [1.0, 0.25, 0.05, 0.5]);
}

#[test]
fn the_farthest_is_drawn_first_and_what_is_nowhere_is_not() {
    let (vp, _) = view();
    let forward = camera_axes(vp).2;
    let at = |d: f32| Vec3::new(128.0, 0.0, 128.0) + forward * d;
    let s = |e: usize, d: f32| SpriteInstance::free(e, at(d), 1.0, 0.0);
    let given = [s(0, -3.0), s(1, 5.0), s(9, 0.0), s(0, f32::NAN), s(1, 0.0)];
    let (mut keys, mut out) = (Vec::new(), Vec::new());
    sort_into(&given, 2, vp, &mut keys, &mut out);
    assert_eq!(out, [given[1], given[4], given[0]]);
}

#[test]
fn a_glow_holds_as_much_light_as_the_sprite_and_matter_has_none() {
    let (vp, size) = view();
    let v = GlowView::new(vp, size);
    let at = Vec3::new(128.0, 0.0, 128.0);
    // 188 in the picture is 0.5 of light.
    let fire = sheet([188, 188, 188, 0]);
    let e = &fire.entries[0];
    let glows = &fire.glows()[0];
    assert_eq!(glows.len(), 4);
    let s = SpriteInstance::free(0, at, 1.0, 0.0);
    let g = glow_of(&s, e, glows, &v).unwrap();
    let light = g.color[0] * g.size_px * g.size_px * SPOT_FILL;
    let want = 0.5 * s.fill_px(e, vp, size);
    assert!((light / want - 1.0).abs() < 0.02, "{light}, not {want}");
    // The same light as matter: nothing, unless the colour makes it add.
    let matter = sheet([188, 188, 188, 128]);
    let glows = &matter.glows()[0];
    let e = &matter.entries[0];
    assert!(glow_of(&s, e, glows, &v).is_none());
    assert!(glow_of(&s.colour([1.0, 1.0, 1.0, 0.0]), e, glows, &v).is_some());
    // A lit entry never glows.
    let mut lit = fire.clone();
    lit.entries[0].lit = true;
    assert!(lit.glows()[0].is_empty());
}

#[test]
fn the_glow_of_a_standing_flame_is_where_the_flame_is_seen() {
    let (vp, size) = view();
    let v = GlowView::new(vp, size);
    let fire = sheet([188, 188, 188, 0]);
    let mut e = fire.entries[0].clone();
    e.pivot = [0.5, 1.0];
    let at = Vec3::new(128.0, 0.0, 128.0);
    let s = SpriteInstance::upright(0, at, 4.0, false, 0.0);
    let g = glow_of(&s, &e, &fire.glows()[0], &v).unwrap();
    let y = |p: Vec3| vp.project_point3(p).y * 540.0;
    // Half of the 4 m picture over its foot, on the screen, whatever the pitch; a few per cent more because the top is a
    // little nearer to the eye.
    let up = y(Vec3::from_array(g.position)) - y(at);
    let metre = (s.fill_px(&e, vp, size) / 32.0).sqrt();
    assert!((up / (2.0 * metre) - 1.0).abs() < 0.1, "{up} of {metre}");
}

#[test]
fn a_stretched_sprite_is_longer_along_its_way_and_no_thicker() {
    let (vp, size) = view();
    let e = entry("a");
    let s = SpriteInstance::along(0, Vec3::new(128.0, 0.0, 128.0), 1.5, Vec3::Z, false);
    let long = s.stretched(4.0);
    assert_eq!(long.axis_mode, [0.0, 0.0, 4.0, 0.0]);
    assert_eq!((long.pos_scale, long.anim), (s.pos_scale, s.anim));
    let ratio = long.fill_px(&e, vp, size) / s.fill_px(&e, vp, size);
    assert!((ratio - 4.0).abs() < 1e-4, "{ratio}");
}

#[test]
fn a_full_load_covers_what_is_asked_and_its_lights_half_a_screen() {
    let (vp, size) = view();
    let screen = (size.0 * size.1) as f32;
    let mut all = sheet([255; 4]);
    all.entries = vec![entry("wisp"), entry("dust")];
    let (sprites, lights) = full_load(&all, vp, size, 0.0, 0.5, 0.5);
    let filled: f32 = sprites
        .iter()
        .map(|s| s.fill_px(&all.entries[s.entry()], vp, size))
        .sum();
    assert!(
        (0.5..0.55).contains(&(filled / screen)),
        "{}",
        filled / screen
    );
    let areas: Vec<f32> = lights.iter().map(|l| l.fill_px(vp, size)).collect();
    // The last one may stick out.
    let whole: f32 = areas[..areas.len() - 1].iter().sum();
    assert!(areas.len() > 1 && whole <= 0.5 * screen, "{areas:?}");
    assert!(whole + areas[areas.len() - 1] > 0.4 * screen, "{areas:?}");
    assert_eq!(full_load(&all, vp, size, 0.0, 0.5, 0.5).0, sprites);
    // A light behind the eye costs nothing, one round the eye no more than the screen.
    let (_, _, forward) = camera_axes(vp);
    let eye = crate::surface::eye_from_view_proj(vp);
    let l = |d: f32| FxLight::new(eye + forward * d, 5.0, [1.0; 3]).fill_px(vp, size);
    assert_eq!((l(-20.0), l(0.0)), (0.0, screen));
}

/// A camera at (0, 0, 10) that looks along -z, 45 degrees high, 16:9.
fn level() -> (Mat4, (u32, u32)) {
    use glam::camera::rh;
    let vp =
        rh::proj::directx::perspective(std::f32::consts::FRAC_PI_4, 1920.0 / 1080.0, 0.5, 500.0)
            * rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
    (vp, (1920, 1080))
}

#[test]
fn a_light_counts_the_pixels_of_the_box_the_shader_draws() {
    let (vp, size) = level();
    let screens = |x: f32, depth: f32, r: f32| {
        let l = FxLight::new(Vec3::new(x, 0.0, 10.0 - depth), r, [1.0; 3]);
        l.fill_px(vp, size) / (1920.0 * 1080.0)
    };
    // Worked out by hand: r / (w - r) x 2.414 up and / (16 / 9) across, cut at the edges of the screen.
    for (x, depth, r, want) in [
        (0.0, 8.0, 7.0, 1.0),
        (0.0, 10.0, 3.0, 0.5820),
        (0.0, 20.0, 7.0, 0.7312),
        (0.0, 25.0, 7.0, 0.4958),
        (0.0, 40.0, 7.0, 0.1475),
        (0.0, 120.0, 7.0, 0.01258),
        // Half off the right edge.
        (29.0, 40.0, 7.0, 0.09329),
        // Off it, and behind the eye.
        (60.0, 40.0, 7.0, 0.0),
        (0.0, -8.0, 7.0, 0.0),
    ] {
        let got = screens(x, depth, r);
        assert!(
            (got - want).abs() <= 0.002 * want,
            "{x}, {depth} m, {r} m: {got}, not {want}"
        );
    }
    // The box of the shader is made by the same lines.
    let span = plain(part(&plain(SPRITE_SHADER), "fn span(", "\n}"));
    for line in [
        "let near = max(w - r, 0.05);",
        "let far = w + r;",
        "let lo = min((c - r) / near, (c - r) / far);",
        "let hi = max((c + r) / near, (c + r) / far);",
        "clamp(vec2<f32>(lo, hi) / metres, vec2<f32>(-1.0), vec2<f32>(1.0))",
    ] {
        assert!(span.contains(line), "{line}");
    }
    assert_eq!(NEAREST, 0.05);
}

#[test]
fn the_weakest_lights_go_first_and_none_is_switched_by_the_camera() {
    let at = |x: f32| Vec3::new(128.0 + x, 1.0, 128.0);
    // Strengths of 14, 9, 9 (the second given later), 6 and 2.
    let given = [
        FxLight::new(at(-9.0), 2.0, [1.0, 0.5, 0.2]),
        FxLight::new(at(4.0), 3.0, [3.0, 1.0, 1.0]),
        FxLight::new(at(0.0), 7.0, [2.0, 1.0, 0.5]),
        FxLight::new(at(9.0), 3.0, [1.0, 3.0, 1.0]),
        FxLight::new(at(-5.0), 4.0, [1.5, 1.5, 0.0]),
    ];
    let mut order = Vec::new();
    strongest_first(&given, &mut order);
    assert_eq!(order, [2, 1, 3, 4, 0].map(|i| given[i]));
    let look = |x: f64, screens: f32| {
        let mut c = Camera::new(
            CameraConfig {
                map_size: DVec2::new(256.0, 256.0),
                ..CameraConfig::default()
            },
            1920,
            1080,
        );
        c.set_zoom(0.30);
        c.set_focus(DVec2::new(x, 128.0));
        lights_in_budget(&given, c.view_proj(), (1920, 1080), screens)
    };
    // Room for all: they come whole. Room for none: the strongest comes whole all the same, alone.
    assert_eq!(look(128.0, 4.0), order);
    assert_eq!(look(128.0, 0.001), order[..1]);
    // The camera moves by 10 cm: every light gets a little more or less, and none jumps, in or out.
    // Room for seven tenths of them all: the strongest and a part of the rest.
    let (vp, size) = view();
    let all: f32 = given.iter().map(|l| l.fill_px(vp, size)).sum();
    let room = 0.7 * all / (1920.0 * 1080.0);
    let shares = |x: f64| {
        let kept = look(x, room);
        order.clone().into_iter().map(move |l| {
            let k = kept.iter().find(|k| k.pos_radius == l.pos_radius);
            k.map_or(0.0, |k| k.light[0] / l.light[0])
        })
    };
    let mut dimmed = 0;
    for step in 0..100 {
        let x = 123.0 + 0.1 * f64::from(step);
        let (a, b): (Vec<f32>, Vec<f32>) = (shares(x).collect(), shares(x + 0.1).collect());
        assert!(
            a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 0.1),
            "{x}: {a:?} {b:?}"
        );
        assert!(a.windows(2).all(|w| w[0] >= w[1]), "{x}: {a:?}");
        dimmed += a.iter().filter(|s| (0.01..0.99).contains(*s)).count();
    }
    assert!(dimmed > 0, "the budget never cut a light");
}

#[test]
fn what_holds_no_number_is_left_out() {
    let (vp, _) = view();
    let at = Vec3::new(128.0, 0.0, 128.0);
    let good = SpriteInstance::free(0, at, 1.0, 0.0);
    let light = FxLight::new(at, 5.0, [1.0; 3]);
    let (mut keys, mut out, mut lights) = (Vec::new(), Vec::new(), Vec::new());
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30] {
        for field in 0..16 {
            let mut s = good;
            bytemuck::cast_slice_mut::<_, f32>(std::slice::from_mut(&mut s))[field] = bad;
            sort_into(&[s, good], 1, vp, &mut keys, &mut out);
            assert_eq!(out, [good], "{bad} in field {field}");
        }
        for field in 0..8 {
            let mut l = light;
            bytemuck::cast_slice_mut::<_, f32>(std::slice::from_mut(&mut l))[field] = bad;
            strongest_first(&[l, light], &mut lights);
            assert_eq!(lights, [light], "{bad} in field {field}");
        }
    }
    let no_ball = FxLight::new(at, 0.0, [1.0; 3]);
    let dark = FxLight::new(at, 5.0, [1.0, -0.1, 1.0]);
    strongest_first(&[no_ball, dark], &mut lights);
    assert!(lights.is_empty());
}

#[test]
fn a_glow_lies_where_the_frame_is_brightest() {
    // Of the 8 columns seven are dim and the last is bright: 0.1 and 1 of light.
    let mut s = sheet([89, 89, 89, 0]);
    for y in 4..12 {
        let i = (y * 64 + 11) * 4;
        s.rgba[i..i + 3].copy_from_slice(&[255; 3]);
    }
    let light: Vec<f32> = (0..=255u8).map(to_linear).collect();
    let g = FrameGlow::of(&s, s.frame_rect(&s.entries[0], 0), &light);
    // Weighed by the square of the light: 0.904. By the light itself it would be 0.732.
    assert!((g.at[0] - 0.904).abs() < 0.01, "{:?}", g.at);
    assert!((g.at[1] - 0.5).abs() < 1e-3, "{:?}", g.at);
}

/// Mutations: a puff that costs its whole picture; the part not in the shader; a tracer cut as well.
#[test]
fn a_puff_costs_only_the_part_of_its_picture_it_shows() {
    let mut c = Camera::new(CameraConfig::default(), 1920, 1080);
    c.set_focus(DVec2::new(100.0, 100.0));
    let (vp, size) = (c.view_proj(), (1920, 1080));
    let e = entry("wisp");
    let whole = SpriteInstance::along(0, Vec3::new(100.0, 1.0, 100.0), 2.0, Vec3::X, true);
    for turn in [0.0, 1.0, 4.0] {
        for mirrored in [false, true] {
            let puff = whole.puff(vp, turn, mirrored, 0.6, 0.5);
            let share = puff.fill_px(&e, vp, size) / whole.fill_px(&e, vp, size);
            assert!((share - 0.3).abs() < 1e-4, "{share}");
            assert_eq!(puff.anim[2] < 0.0, mirrored);
        }
    }
    let shader = plain(include_str!("../../../../assets/shaders/sprite.wgsl"));
    assert!(shader.contains("share.y = 0.5 + (share.y - 0.5) * abs(in.anim.z);"));
}
