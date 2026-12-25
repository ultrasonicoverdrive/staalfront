//! WP11.11j2, WP11.11j2b: the grass tufts on the GPU, on a flat 64 x 48 m grass map with solid ground layers.
//!
//! * Off is the picture of before, bit for bit; without the splat there are no tufts.
//! * A tuft is ground: gone in the shroud, dimmed in the fog, hazed like the ground and clear on a unit's
//!   island; it is gone on worn ground, in a structure's rectangle and past the fade.
//! * A tuft writes no depth: the occlusion does not see it, a model always covers it, a contact shadow
//!   darkens it; the card turns to the eye and leans back; the colour is pulled to the ground's.
//! * Goldens `tests/golden/tufts_msaa1_256.png` and `tufts_msaa4_256.png`.
//!
//! The tests that run at the same time share one device ([`device`]); each picture sets every setting it
//! depends on. Regenerate the goldens on the software adapter (no `SF_TEST_GPU=hardware`) with
//! `SF_UPDATE_GOLDEN=1`.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};

use glam::{Mat4, Vec2, Vec3};
use sf_data::ao_look::AoLook;
use sf_data::foliage_look::FoliageLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_render::detail::DetailTexture;
use sf_render::foliage::WindFrame;
use sf_render::haze;
use sf_render::image::{Rgba8, Tolerance, compare, read_png, write_png};
use sf_render::scene::{Lighting, MeshKind, SceneObject};
use sf_render::shadow::ShadowInstance;
use sf_render::terrain_look::{TerrainLooks, TuftLook};
use sf_render::terrain_splat::{LAYER_NAMES, SPLAT_LAYERS, SplatLayer, SplatSet, srgb_to_linear};
use sf_render::texture::BaseTexture;
use sf_render::tufts::{TuftBlocker, TuftField, TuftKind, TuftSet, card_axes, tone};
use sf_render::{FogShading, GpuOptions, Renderer};

const SIZE: u32 = 256;
/// The map, metres. Not square: a swapped `(x, z)` shows.
const MAP: (u32, u32) = (64, 48);
/// What the camera looks at, and from how far.
const FOCUS: Vec3 = Vec3::new(32.0, 0.0, 24.0);
const NEAR_M: f32 = 10.0;

const TOLERANCE: Tolerance = Tolerance {
    channel: 16,
    max_ratio: 0.03,
};

const FOG: FogShading = FogShading {
    dim: 0.5,
    tint: [0.1, 0.1, 0.12],
    shroud: [0.02, 0.02, 0.03],
};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The tuft atlas the game ships.
static TUFTS: LazyLock<TuftSet> = LazyLock::new(|| {
    let assets = crate_dir().join("../../assets");
    TuftSet::load(&assets, "terrain/tufts/tufts_manifest.ron").expect("the shipped atlas")
});

/// Five ground layers of one colour each (the `far_mean` of the shipped ones).
static GROUND: LazyLock<SplatSet> = LazyLock::new(|| {
    let shipped = [
        [75, 91, 25],
        [104, 96, 47],
        [116, 93, 63],
        [61, 51, 38],
        [119, 115, 105],
    ];
    let layers: [SplatLayer; SPLAT_LAYERS] = std::array::from_fn(|i| {
        let [r, g, b] = shipped[i];
        SplatLayer {
            name: LAYER_NAMES[i].to_owned(),
            albedo: Arc::new(BaseTexture::from_rgba(8, 8, [r, g, b, 128].repeat(64)).unwrap()),
            nr: Arc::new(DetailTexture::from_rgba(8, 8, [128, 128, 240, 0].repeat(64)).unwrap()),
            far_mean_srgb: shipped[i],
            height_mean: 128,
        }
    });
    let far = shipped.map(|[r, g, b]| {
        [
            srgb_to_linear(r),
            srgb_to_linear(g),
            srgb_to_linear(b),
            128.0 / 255.0,
        ]
    });
    SplatSet::from_textures(8, 4.0, layers, far).unwrap()
});

fn map() -> Map {
    let (w, h) = MAP;
    Map::from_parts(
        w,
        h,
        64.0,
        vec!["grass".into(), "sand".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![0; (w * h) as usize],
    )
    .unwrap()
    .with_terrain(
        TerrainLayer::new(w / 4, h / 4, vec![0; (w * h / 16) as usize]).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap()
}

/// Green in the west, green and dry in the middle, dry in the east; mud in the north, stone in the south.
fn weights() -> WeightMask {
    let (w, h) = MAP;
    let texel = |x: u32, z: u32| match (x, z) {
        (_, ..21) => [0, 0, 220, 0],
        (_, 25..) => [0, 0, 0, 220],
        (..31, _) => [0, 0, 0, 0],
        (31..33, _) => [60, 0, 0, 0],
        _ => [220, 0, 0, 0],
    };
    let raw = (0..h).flat_map(|z| (0..w).flat_map(move |x| texel(x, z)));
    WeightMask::from_raw(w, h, raw.collect())
}

/// One picture: every setting that can differ between two of them.
#[derive(Clone)]
struct Shot {
    tufts: bool,
    splat: bool,
    msaa: u32,
    dist: f32,
    fog: Option<Fog>,
    haze: bool,
    /// A unit's contact shadow (and so its island in the haze) at the focus.
    unit: bool,
    wear: Option<Rect>,
    blockers: Vec<TuftBlocker>,
    wind: WindFrame,
    look: Option<TuftLook>,
    /// The picture moved sideways, pixels.
    shift_px: f32,
    /// Degrees of the camera above the horizon.
    pitch: f32,
    /// Models of the scene.
    objects: Vec<SceneObject>,
    /// The occlusion, drawn alone as grey.
    ao: bool,
}

/// The fog of war over the map.
#[derive(Clone, Copy, PartialEq)]
enum Fog {
    Shroud,
    /// Explored, not visible.
    Explored,
    /// The shroud in the east with its soft edge through the picture, and no other fog.
    Edge,
}

/// `x0, z0, x1, z1`, metres.
type Rect = [u32; 4];

const WHOLE: Rect = [0, 0, MAP.0, MAP.1];

/// The shot with tufts, nothing else on.
fn on() -> Shot {
    Shot {
        tufts: true,
        splat: true,
        msaa: 1,
        dist: NEAR_M,
        fog: None,
        haze: false,
        unit: false,
        wear: None,
        blockers: Vec::new(),
        wind: WindFrame::CALM,
        look: None,
        shift_px: 0.0,
        pitch: 50.0,
        objects: Vec::new(),
        ao: false,
    }
}

/// The same shot without tufts.
fn without(shot: &Shot) -> Shot {
    Shot {
        tufts: false,
        ..shot.clone()
    }
}

/// What a shot gives: the picture, the draw calls and instances of the tufts, their GPU bytes.
struct Taken {
    image: Rgba8,
    draws: u32,
    instances: u32,
    bytes: u64,
}

/// The device of the tests that run now. Every test holds it from its first line, so they share one, and the last
/// one drops it: a headless renderer keeps the one slot of the process (`HeadlessSlot`), so a renderer that lives
/// in a `static` makes every other test of this program wait for ever.
fn device() -> Arc<Mutex<Renderer>> {
    static SHARED: Mutex<Weak<Mutex<Renderer>>> = Mutex::new(Weak::new());
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    shared.upgrade().unwrap_or_else(|| {
        let made = Arc::new(Mutex::new(new_renderer()));
        *shared = Arc::downgrade(&made);
        made
    })
}

fn new_renderer() -> Renderer {
    if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        return Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware()).expect("hardware GPU");
    }
    Renderer::headless(SIZE, SIZE, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn view(dist: f32) -> Mat4 {
    view_at(dist, 50.0)
}

fn view_at(dist: f32, pitch_deg: f32) -> Mat4 {
    let pitch = pitch_deg.to_radians();
    let eye = FOCUS + Vec3::new(0.0, pitch.sin(), pitch.cos()) * dist;
    let proj = glam::camera::rh::proj::directx::perspective(45f32.to_radians(), 1.0, 0.5, 600.0);
    proj * glam::camera::rh::view::look_at_mat4(eye, FOCUS, Vec3::Y)
}

fn unit_shadow() -> ShadowInstance {
    use sf_render::shadow::{ShadowClass, ShadowSpec, make};
    make(
        &sf_data::shadow_look::ShadowLook::embedded(),
        &ShadowSpec {
            class: ShadowClass::Vehicle,
            centre: FOCUS.to_array(),
            steps: 0.0,
            footprint: [2.0, 1.4],
            corners: [0.0; 4],
            weight: 1.0,
        },
    )
    .expect("shadows are on")
}

fn take(shot: &Shot) -> Taken {
    let device = device();
    let mut guard = device.lock().unwrap_or_else(PoisonError::into_inner);
    let r = &mut *guard;
    let scope = r
        .gpu()
        .device
        .push_error_scope(sf_render::wgpu::ErrorFilter::Validation);
    assert_eq!(r.set_msaa(shot.msaa), shot.msaa);
    r.set_scene(&shot.objects);
    r.set_ao(shot.ao.then(AoLook::embedded))
        .expect("the occlusion");
    r.set_ao_debug(shot.ao);
    r.set_lighting(Lighting::default());
    r.set_wind(shot.wind);
    r.set_terrain_splat(shot.splat.then(|| GROUND.clone()));
    r.set_terrain_splat_weights(Some(weights()));
    r.set_terrain_tufts(shot.tufts.then(|| TUFTS.clone()));
    r.set_terrain_tuft_look(shot.look.clone());
    r.set_terrain(&map());
    r.set_tuft_blockers(&shot.blockers);
    if let Some([x0, z0, x1, z1]) = shot.wear {
        let worn = vec![255; ((x1 - x0) * (z1 - z0)) as usize];
        r.write_terrain_wear_rect(x0, z0, x1 - x0, z1 - z0, &worn);
    }
    if let Some(fog) = shot.fog {
        let (w, h) = r.fog_size().unwrap();
        let words = |on: &dyn Fn(u32) -> bool| {
            let mut words = vec![0u64; (w * h).div_ceil(64) as usize];
            for i in (0..w * h).filter(|i| on(i % w)) {
                words[i as usize / 64] |= 1 << (i % 64);
            }
            words
        };
        let explored = words(&|x| match fog {
            Fog::Shroud => false,
            Fog::Explored => true,
            Fog::Edge => x < 8,
        });
        let visible = words(&|_| fog == Fog::Edge);
        let texels = sf_render::fog::texels(w, h, &visible, &explored, 1);
        assert!(r.set_fog((w, h), &texels, FOG));
    }
    let shift = Vec3::new(shot.shift_px * 2.0 / SIZE as f32, 0.0, 0.0);
    r.set_view_proj(Mat4::from_translation(shift) * view_at(shot.dist, shot.pitch));
    let units = if shot.unit {
        vec![unit_shadow()]
    } else {
        Vec::new()
    };
    r.set_shadows(&units);
    // The focus given short, so that all of the picture is in a clear haze.
    r.set_focus_distance(Some(shot.dist * 0.5));
    r.set_haze_light(LightLook::embedded().preset("day").unwrap().haze);
    r.set_haze(shot.haze.then(HazeLook::test_look)).unwrap();
    let image = r.render_to_image().expect("render");
    if let Some(e) = pollster::block_on(scope.pop()) {
        panic!("wgpu validation error: {e}");
    }
    let stats = r.draw_stats();
    Taken {
        image,
        draws: stats.tuft_draw_calls,
        instances: stats.tuft_instances,
        bytes: r.terrain_tuft_bytes(),
    }
}

/// The plain shot, and the same without tufts: most tests compare with them.
static ON: LazyLock<Taken> = LazyLock::new(|| take(&on()));
static OFF: LazyLock<Taken> = LazyLock::new(|| take(&without(&on())));

/// Per pixel: whether the two pictures differ.
fn differs(a: &Rgba8, b: &Rgba8) -> Vec<bool> {
    let pairs = a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4));
    pairs.map(|(p, q)| p != q).collect()
}

fn count(of: &[bool]) -> usize {
    of.iter().filter(|&&d| d).count()
}

/// The point of the ground at pixel `i` of a picture from [`view`].
fn ground_at(dist: f32, i: usize) -> Vec3 {
    let inv = view(dist).inverse();
    let (x, y) = (i as u32 % SIZE, i as u32 / SIZE);
    let ndc = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / SIZE as f32 * 2.0 - Vec2::ONE;
    let at = |z: f32| inv.project_point3(Vec3::new(ndc.x, -ndc.y, z));
    let (a, b) = (at(0.0), at(1.0));
    a + (b - a) * (-a.y / (b.y - a.y))
}

fn linear(img: &Rgba8, i: usize) -> Vec3 {
    let p = &img.pixels[i * 4..i * 4 + 3];
    Vec3::new(
        srgb_to_linear(p[0]),
        srgb_to_linear(p[1]),
        srgb_to_linear(p[2]),
    )
}

/// The largest channel difference between pixel `i` and a linear colour, in 1/255 of sRGB.
fn off_by(img: &Rgba8, i: usize, want: Vec3) -> f32 {
    let srgb = |l: f32| {
        255.0
            * if l <= 0.003_130_8 {
                12.92 * l
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            }
    };
    (0..3)
        .map(|c| (srgb(want[c]) - f32::from(img.pixels[i * 4 + c])).abs())
        .fold(0.0, f32::max)
}

#[test]
fn tufts_off_is_bit_identical() {
    let _device = device();
    let off = &*OFF;
    assert_eq!((off.draws, off.instances, off.bytes), (0, 0, 0));
    let with = &*ON;
    assert!(with.draws > 0 && with.instances > 100);
    assert!(with.bytes > 2_796_192, "the atlas and the instances");
    assert!(take(&without(&on())).image.pixels == off.image.pixels);
    // Without the splat there is no weight mask, and so no tuft.
    let bare = Shot {
        splat: false,
        ..on()
    };
    let plain = take(&bare);
    assert_eq!((plain.draws, plain.bytes), (0, 0));
    assert!(plain.image.pixels == take(&without(&bare)).image.pixels);
}

#[test]
fn every_ground_but_mud_shows_its_tufts() {
    let _device = device();
    // The stone clusters are few and a hand wide: all the density there is, so that some are in view.
    let mut look = TerrainLooks::embedded().tufts().unwrap().clone();
    look.per_m2 = 4.0;
    look.density.stones_on_stone = 1.0;
    let shot = Shot {
        look: Some(look),
        ..on()
    };
    let changed = differs(&take(&shot).image, &take(&without(&shot)).image);
    let shown = |on: &dyn Fn(Vec3) -> bool| {
        let here = |i: &usize| changed[*i] && on(ground_at(NEAR_M, *i));
        (0..changed.len()).filter(here).count()
    };
    let green = shown(&|p| p.x < 31.0 && (21.5..24.5).contains(&p.z));
    let dry = shown(&|p| p.x > 33.0 && (21.5..24.5).contains(&p.z));
    let stone = shown(&|p| p.z > 25.5);
    println!("tuft pixels: {green} on green, {dry} on dry, {stone} on stone");
    assert!(
        green > 1000 && dry > 1000 && stone > 60,
        "{green} {dry} {stone}"
    );
    // Away from the edge, which a tuft may lean over.
    assert_eq!(shown(&|p| p.z < 20.0), 0, "on mud");
}

#[test]
fn tufts_goldens_match_on_the_software_adapter() {
    let _device = device();
    if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        println!("the goldens belong to the software adapter: skipped on hardware");
        return;
    }
    for msaa in [1, 4] {
        let got = take(&Shot { msaa, ..on() }).image;
        let path = crate_dir().join(format!("tests/golden/tufts_msaa{msaa}_256.png"));
        if std::env::var_os("SF_UPDATE_GOLDEN").is_some() {
            write_png(&path, &got).expect("save golden");
            continue;
        }
        let want = read_png(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let diff = compare(&got, &want, TOLERANCE.channel).expect("size match");
        assert!(
            diff.within(TOLERANCE),
            "msaa {msaa}: max channel {}, ratio {:.4}",
            diff.max_channel,
            diff.ratio()
        );
    }
}

#[test]
fn no_tuft_is_visible_in_the_shroud() {
    let _device = device();
    for msaa in [1, 4] {
        let shot = Shot {
            fog: Some(Fog::Shroud),
            msaa,
            ..on()
        };
        let with = take(&shot);
        assert!(with.instances > 100);
        let off = take(&without(&shot));
        let n = count(&differs(&with.image, &off.image));
        assert_eq!(n, 0, "msaa {msaa}: pixels with a tuft in the shroud");
    }
}

#[test]
fn fogged_tufts_are_dimmed_like_the_ground() {
    let _device = device();
    let seen = &ON.image;
    let bare = &OFF.image;
    let fogged = take(&Shot {
        fog: Some(Fog::Explored),
        ..on()
    })
    .image;
    let mut worst = 0.0f32;
    for (i, _) in differs(seen, bare).iter().enumerate().filter(|d| *d.1) {
        let want = linear(seen, i).lerp(Vec3::from_array(FOG.tint), FOG.dim);
        worst = worst.max(off_by(&fogged, i, want));
    }
    assert!(worst <= 2.0, "{worst}/255 from the fog's own mix");
}

/// Along the edge of the shroud a tuft goes dark by the same share as the ground round it.
#[test]
fn tufts_at_the_edge_of_the_shroud_darken_with_the_ground() {
    let _device = device();
    for msaa in [1, 4] {
        let clear = Shot { msaa, ..on() };
        let edge = Shot {
            fog: Some(Fog::Edge),
            ..clear.clone()
        };
        let (seen, bare) = (take(&clear).image, take(&without(&clear)).image);
        let (with, ground) = (take(&edge).image, take(&without(&edge)).image);
        let shroud = Vec3::from_array(FOG.shroud);
        let (mut worst, mut half) = (0.0f32, 0);
        for (i, _) in differs(&seen, &bare).iter().enumerate().filter(|d| *d.1) {
            // The share that is explored, from the ground's green channel.
            let share = (linear(&ground, i).y - shroud.y) / (linear(&bare, i).y - shroud.y);
            worst = worst.max(off_by(&with, i, shroud.lerp(linear(&seen, i), share)));
            half += usize::from((0.2..0.8).contains(&share));
        }
        println!("msaa {msaa}: {half} tuft pixels in the edge, worst {worst:.1}/255");
        assert!(half > 100, "{half} tuft pixels in the edge");
        // A blade leans a little past the ground it hides, where the edge is a little further on.
        assert!(worst <= 6.0, "msaa {msaa}: {worst}/255");
    }
}

#[test]
fn a_tuft_on_an_island_is_as_clear_as_the_ground() {
    let _device = device();
    let shot = Shot { unit: true, ..on() };
    let clear = take(&shot).image;
    let tufted = differs(&clear, &take(&without(&shot)).image);
    let hazed = take(&Shot { haze: true, ..shot }).image;
    let changed = differs(&clear, &hazed);
    let half = unit_shadow().shape;
    let (mut tufts, mut outside) = (0, 0);
    for i in 0..changed.len() {
        let p = ground_at(NEAR_M, i);
        // A quarter further out than the pixel is: well inside the flat part of the island.
        let at = [(p.x - FOCUS.x) * 1.25, (p.z - FOCUS.z) * 1.25];
        let look = HazeLook::test_look();
        if sf_render::haze_mask::island_value(&look, [half[0], half[1]], at) >= 1.0 {
            assert!(!changed[i], "hazed on the island at {p}");
            tufts += usize::from(tufted[i]);
        } else {
            outside += usize::from(changed[i]);
        }
    }
    assert!(tufts > 300, "{tufts} tuft pixels on the island");
    assert!(outside > 10_000, "{outside} hazed pixels round it");
}

#[test]
fn a_tuft_outside_an_island_is_hazed_like_the_ground() {
    let _device = device();
    let clear = &ON.image;
    let tufted = differs(clear, &OFF.image);
    let hazed = take(&Shot { haze: true, ..on() }).image;
    let look = HazeLook::test_look();
    let colours = LightLook::embedded().preset("day").unwrap().haze;
    let sun = haze::sun_horizontal(Lighting::default().direction);
    let eye = sf_render::surface::eye_from_view_proj(view(NEAR_M));
    let (mut worst, mut least) = (0.0f32, 1.0f32);
    for (i, _) in tufted.iter().enumerate().filter(|t| *t.1) {
        let p = ground_at(NEAR_M, i);
        let amount = haze::amount(&look, p.distance(eye), NEAR_M * 0.5, 0.0);
        let along = (Vec2::new(p.x, p.z) - Vec2::new(eye.x, eye.z)).normalize();
        let colour = haze::colour(&look, &colours, along, sun, amount);
        let want = haze::blend(linear(clear, i), colour, amount);
        worst = worst.max(off_by(&hazed, i, want));
        least = least.min(amount);
    }
    // A blade is up to 0.6 m above the ground behind it, so a little nearer.
    assert!(worst <= 4.0, "{worst}/255 from the ground's haze");
    assert!(least > 0.1, "the haze must show: {least}");
}

/// Inside `rect` (1 m from its edges, for the blades that lean over them) `cleared` is the picture
/// without tufts, and elsewhere it has them still.
fn assert_cleared([x0, z0, x1, z1]: Rect, cleared: &Rgba8, off: &Rgba8, all: &Rgba8) {
    let (left, before) = (differs(cleared, off), differs(all, off));
    let (mut gone, mut kept) = (0, 0);
    for i in 0..left.len() {
        let p = ground_at(NEAR_M, i);
        let inside = |m: f32| {
            (x0 as f32 + m..=x1 as f32 - m).contains(&p.x)
                && (z0 as f32 + m..=z1 as f32 - m).contains(&p.z)
        };
        if inside(1.0) {
            assert!(!left[i], "a tuft at {p}");
            gone += usize::from(before[i]);
        } else if !inside(-1.0) {
            assert_eq!(left[i], before[i], "only the rectangle changes: {p}");
            kept += usize::from(left[i]);
        }
    }
    assert!(gone > 150 && kept > 200, "{gone} gone, {kept} kept");
}

#[test]
fn worn_ground_shows_no_tufts() {
    let _device = device();
    let whole = Shot {
        wear: Some(WHOLE),
        ..on()
    };
    let worn = take(&whole);
    assert!(worn.instances > 100, "drawn, but as points");
    assert!(worn.image.pixels == take(&without(&whole)).image.pixels);
    // A worn rectangle clears its own tufts, not those at the same place with x and z swapped.
    let rect = [31, 22, 35, 26];
    let some = Shot {
        wear: Some(rect),
        ..on()
    };
    let (with, bare) = (take(&some).image, take(&without(&some)).image);
    let (all, off) = (&ON.image, &OFF.image);
    // The wear changes the ground too, so compare each with its own ground.
    let (left, before) = (differs(&with, &bare), differs(all, off));
    let (mut gone, mut kept) = (0, 0);
    for i in 0..left.len() {
        let p = ground_at(NEAR_M, i);
        if (32.0..34.0).contains(&p.x) && (23.0..25.0).contains(&p.z) {
            assert!(!left[i], "a tuft on worn ground at {p}");
            gone += usize::from(before[i]);
        } else {
            kept += usize::from(left[i]);
        }
    }
    assert!(gone > 150 && kept > 200, "{gone} gone, {kept} kept");
}

#[test]
fn a_blocker_clears_its_rectangle() {
    let _device = device();
    let rect = [29, 21, 34, 26];
    let blocked = Shot {
        blockers: vec![TuftBlocker {
            min: [29.0, 21.0],
            max: [34.0, 26.0],
            round: false,
        }],
        ..on()
    };
    let (all, off) = (&ON.image, &OFF.image);
    assert_cleared(rect, &take(&blocked).image, off, all);
}

#[test]
fn past_the_fade_nothing_is_drawn() {
    let _device = device();
    let far = Shot {
        dist: 190.0,
        ..on()
    };
    let with = take(&far);
    assert_eq!((with.draws, with.instances), (0, 0));
    assert!(with.bytes > 0, "the tufts are there");
    assert!(with.image.pixels == take(&without(&far)).image.pixels);
}

#[test]
fn the_drawn_cap_holds() {
    let _device = device();
    let mut look = TerrainLooks::embedded().tufts().unwrap().clone();
    look.chunk_m = 8;
    look.max_drawn = 400;
    for dist in [20.0, 40.0, 60.0] {
        let all = take(&Shot { dist, ..on() }).instances;
        let capped = take(&Shot {
            dist,
            look: Some(look.clone()),
            ..on()
        });
        let n = capped.instances;
        assert!(
            all > 400 && (200..=400).contains(&n),
            "{dist} m: {n} of {all}"
        );
    }
}

#[test]
fn tufts_take_the_wind() {
    let _device = device();
    let blown = |time_s: f64| {
        take(&Shot {
            wind: WindFrame::new(&FoliageLook::embedded(), time_s, 0.0),
            ..on()
        })
        .image
    };
    let calm = &ON.image;
    assert!(calm.pixels == take(&on()).image.pixels);
    let (a, b) = (blown(0.4), blown(1.3));
    assert!(count(&differs(&a, &b)) > 1000);
    assert!(count(&differs(&a, calm)) > 1000);
}

/// A box on the ground at the focus, `w` wide, `h` high, `d` deep.
fn boxed(w: f32, h: f32, d: f32) -> SceneObject {
    boxed_at(FOCUS.x, FOCUS.z, w, h, d)
}

/// A box on the ground at `(x, z)`.
fn boxed_at(x: f32, z: f32, w: f32, h: f32, d: f32) -> SceneObject {
    SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_scale(Vec3::new(w, h, d)),
        color: [0.5, 0.45, 0.4],
    }
}

/// A look with the shipped numbers and `change` applied.
fn look_with(change: impl FnOnce(&mut TuftLook)) -> Option<TuftLook> {
    let mut look = TerrainLooks::embedded().tufts().unwrap().clone();
    change(&mut look);
    Some(look)
}

/// WP11.11j2b: the occlusion reads the depth of the scene pass, and a tuft writes none: with it on or off
/// the occlusion picture is the same bytes, here beside a box that darkens it.
#[test]
fn the_occlusion_does_not_see_the_tufts() {
    let _device = device();
    for msaa in [1, 4] {
        let shot = Shot {
            msaa,
            ao: true,
            objects: vec![boxed(2.0, 1.5, 2.0)],
            ..on()
        };
        let with = take(&shot);
        assert!(with.instances > 100);
        let off = take(&without(&shot));
        let dark = off
            .image
            .pixels
            .chunks_exact(4)
            .filter(|p| p[0] < 250)
            .count();
        assert!(
            dark > 200,
            "msaa {msaa}: the box must darken the picture: {dark}"
        );
        let n = count(&differs(&with.image, &off.image));
        assert_eq!(n, 0, "msaa {msaa}: occlusion pixels that see a tuft");
    }
}

/// A model stands in the grass: it is drawn after the tufts and tested against the ground, so no tuft covers
/// any pixel of it.
#[test]
fn no_tuft_covers_a_model() {
    let _device = device();
    for msaa in [1, 4] {
        let shot = Shot {
            msaa,
            // On the green: a metre of grass in front of its face (the focus has stones there), dense and
            // tall so that much of it stands before the box on the screen.
            look: look_with(|l| (l.per_m2, l.scale_min, l.scale_max) = (4.0, 1.8, 2.0)),
            objects: vec![boxed_at(29.5, 22.8, 2.5, 1.5, 2.0)],
            ..on()
        };
        let with = take(&shot).image;
        let off = take(&without(&shot)).image;
        let empty = take(&Shot {
            objects: Vec::new(),
            ..without(&shot)
        })
        .image;
        // The model's pixels without its edge, where the resolve of 4 samples mixes it with the grass.
        let edge = differs(&off, &empty);
        let size = SIZE as usize;
        let model: Vec<bool> = (0..edge.len())
            .map(|i| {
                let (x, y) = (i % size, i / size);
                x > 0
                    && y > 0
                    && x + 1 < size
                    && y + 1 < size
                    && [i - 1, i + 1, i - size, i + size].iter().all(|&n| edge[n])
                    && edge[i]
            })
            .collect();
        // The grass that would show where the model stands: the same ground with and without tufts, no box.
        let grass = take(&Shot {
            objects: Vec::new(),
            ..shot.clone()
        })
        .image;
        let in_grass = differs(&grass, &empty);
        // Of the tufts before the model only its lower part can tell: a tuft behind it is hidden either way.
        let (mut covered, mut seen, mut before) = (0, 0, 0);
        for i in (0..model.len()).filter(|&i| model[i]) {
            seen += 1;
            // The ground at this pixel is behind the front face, so a tuft here is rooted before the face
            // when the pixel is within a tuft's height of the face's foot (z 23.8).
            before += usize::from(in_grass[i] && ground_at(NEAR_M, i).z > 23.0);
            covered += usize::from(with.pixels[i * 4..i * 4 + 4] != off.pixels[i * 4..i * 4 + 4]);
        }
        println!("msaa {msaa}: {seen} model pixels, {before} of them low before the grass");
        assert!(seen > 1500, "msaa {msaa}: the box: {seen} pixels");
        assert!(before > 150, "msaa {msaa}: grass before the box: {before}");
        assert_eq!(
            covered, 0,
            "msaa {msaa}: {covered} model pixels under a tuft"
        );
    }
}

/// A contact shadow lies over the tufts in it (they no longer hide the shadow with their depth).
#[test]
fn a_contact_shadow_darkens_the_tufts_in_it() {
    let _device = device();
    let shot = Shot { unit: true, ..on() };
    let (shadowed, ground) = (take(&shot).image, take(&without(&shot)).image);
    let in_shadow = differs(&ground, &OFF.image);
    let tufted = differs(&shadowed, &ground);
    let (mut tufts, mut darker) = (0, 0);
    for i in (0..in_shadow.len()).filter(|&i| in_shadow[i] && tufted[i]) {
        let sum = |img: &Rgba8| {
            img.pixels[i * 4..i * 4 + 3]
                .iter()
                .map(|&c| u32::from(c))
                .sum::<u32>()
        };
        tufts += 1;
        darker += usize::from(sum(&shadowed) < sum(&ON.image));
    }
    println!("{darker} of {tufts} tuft pixels in the shadow are darker");
    assert!(tufts > 100, "{tufts} tuft pixels in the shadow");
    assert!(darker * 10 >= tufts * 9, "{darker} of {tufts}");
}

/// From steep above a card that stands upright is edge-on; leaned back and turned to the eye it shows its face.
#[test]
fn tufts_show_their_face_from_above() {
    let _device = device();
    let pixels = |lean: f32| {
        let shot = Shot {
            pitch: 80.0,
            look: look_with(|l| l.lean = lean),
            ..on()
        };
        let ground = take(&Shot {
            pitch: 80.0,
            ..without(&shot)
        });
        count(&differs(&take(&shot).image, &ground.image))
    };
    let (upright, leaned) = (pixels(0.0), pixels(0.5));
    println!("tuft pixels at pitch 80: {upright} upright, {leaned} leaned");
    assert!(upright > 100, "{upright}");
    assert!(leaned * 10 >= upright * 18, "{leaned} against {upright}");
}

/// The foot line of a card is level on the screen wherever the tuft stands: tufts near the sides, without their own
/// yaw and the pull of the foot, each a patch of changed pixels.
#[test]
fn the_foot_line_is_level_near_the_side_of_the_screen() {
    let _device = device();
    let img = take(&Shot {
        look: look_with(|l| {
            (l.per_m2, l.scale_min, l.scale_max) = (0.6, 1.4, 1.4);
            (l.yaw_jitter_deg, l.foot_blend) = (0.0, 0.0);
        }),
        ..on()
    })
    .image;
    let mut left = differs(&img, &OFF.image);
    let size = SIZE as usize;
    let (mut measured, mut sides) = (0, [0, 0]);
    for start in 0..left.len() {
        if !left[start] {
            continue;
        }
        // The patch of pixels joined to `start`.
        let mut patch = vec![start];
        left[start] = false;
        let mut at = 0;
        while at < patch.len() {
            let (x, y) = (patch[at] % size, patch[at] / size);
            at += 1;
            for ny in y.saturating_sub(1)..=(y + 1).min(size - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(size - 1) {
                    if std::mem::take(&mut left[ny * size + nx]) {
                        patch.push(ny * size + nx);
                    }
                }
            }
        }
        let (x0, x1) = (
            patch.iter().map(|i| i % size).min().unwrap(),
            patch.iter().map(|i| i % size).max().unwrap(),
        );
        let middle = ((x0 + x1) as f32 / 2.0 / size as f32 - 0.5).abs() * 2.0;
        // One whole tuft (not two joined, not cut by the picture's edge), over half way to the side.
        if x0 == 0 || x1 == size - 1 || !(8..=26).contains(&(x1 - x0)) || middle < 0.5 {
            continue;
        }
        let z = ground_at(NEAR_M, *patch.iter().max().unwrap()).z;
        if !(21.0..25.0).contains(&z) {
            continue;
        }
        let foot = |from: usize, to: usize| {
            let there = patch.iter().filter(|&&i| (from..to).contains(&(i % size)));
            there.map(|i| i / size).max().unwrap_or(0) as i32
        };
        // The left and the right half of the foot.
        let (mid, bottom) = ((x0 + x1) / 2, patch.iter().max().unwrap() / size);
        let off = (foot(x0, mid) - foot(mid, x1 + 1)).abs();
        println!("tuft at x {x0}..{x1}, foot at {bottom}: {off} px between its halves");
        assert!(
            off <= 1,
            "x {x0}..{x1}, y {bottom}: the foot line slopes by {off} px"
        );
        measured += 1;
        sides[usize::from(x0 > size / 2)] += 1;
    }
    assert!(measured >= 4 && sides.iter().all(|&n| n > 0), "{sides:?}");
}

/// The shader turns every card as `tufts::card_axes` does, here with the largest yaw there is: the lowest pixel of a
/// tuft a fifth of its width to the left and to the right of its root is on the foot line of the CPU copy.
#[test]
fn the_cards_stand_where_the_cpu_copy_puts_them() {
    let _device = device();
    let dist = 5.0;
    let (mut right_place, mut all) = (0, 0);
    for seed in 1..=4 {
        let look = look_with(|l| {
            (l.per_m2, l.scale_min, l.scale_max) = (0.4, 2.0, 2.0);
            l.seed = seed;
            (l.yaw_jitter_deg, l.foot_blend) = (30.0, 0.0);
        });
        let shot = Shot {
            look: look.clone(),
            dist,
            ..on()
        };
        let drawn = differs(&take(&shot).image, &take(&without(&shot)).image);
        let look = look.unwrap();
        let grass = ["grass".to_owned()];
        let types = TerrainTypes::embedded();
        let field = TuftField::scatter(&map(), &types, &grass, &weights(), &look, &TUFTS);
        for t in field.instances() {
            let cell = &TUFTS.cells[t.cell() as usize];
            if cell.kind == TuftKind::Stones {
                continue;
            }
            let (right, _) = card_axes(view(dist), &look, t.packed);
            let foot = |side: f32| {
                let p = Vec3::from_array(t.root) + right * (cell.size_m[0] * 2.0 * side);
                let c = view(dist).project_point3(p);
                Vec2::new(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) * SIZE as f32
            };
            let ends = [foot(-0.2), foot(0.2)];
            let room = 12.0..SIZE as f32 - 12.0;
            if !ends
                .iter()
                .all(|p| room.contains(&p.x) && room.contains(&p.y))
            {
                continue;
            }
            // Only a card at a slope can tell.
            if (ends[0].y - ends[1].y).abs() <= 5.0 {
                continue;
            }
            for p in ends {
                // The lowest pixel of the tuft in this column and its neighbours, up to 10 pixels off.
                let low = (0..20)
                    .rev()
                    .map(|k| p.y as usize - 10 + k)
                    .find(|y| (0..3).any(|dx| drawn[y * SIZE as usize + p.x as usize - 1 + dx]));
                all += 1;
                right_place +=
                    usize::from(low.is_some_and(|y| (y as f32 + 0.5 - p.y).abs() <= 2.0));
            }
        }
    }
    println!("{right_place} of {all} sloping feet on the line of the CPU copy");
    assert!(all >= 20, "{all} feet");
    // Where two tufts overlap the lower one is measured.
    assert!(right_place * 10 >= all * 8, "{right_place} of {all}");
}

/// The shimmer of `mip_bias`, from stills: the picture moved by quarters of a pixel, and how much the tuft pixels
/// change. At the shipped bias at most 1.2 times as much as at bias 0.
#[test]
fn the_mip_bias_does_not_shimmer() {
    let _device = device();
    let spread = |bias: f32| {
        let images: Vec<Rgba8> = (0..4)
            .map(|k| {
                take(&Shot {
                    msaa: 4,
                    shift_px: k as f32 / 4.0,
                    look: look_with(|l| l.mip_bias = bias),
                    ..on()
                })
                .image
            })
            .collect();
        let bare = take(&Shot {
            msaa: 4,
            ..without(&on())
        })
        .image;
        let tufted = differs(&images[0], &bare);
        let (mut sum, mut n) = (0.0f32, 0);
        for i in (0..tufted.len()).filter(|&i| tufted[i]) {
            let v: Vec<f32> = images
                .iter()
                .map(|m| f32::from(m.pixels[i * 4 + 1]))
                .collect();
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            sum += (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
            n += 1;
        }
        assert!(n > 1000, "{n}");
        sum / n as f32
    };
    let shipped = TerrainLooks::embedded().tufts().unwrap().mip_bias;
    let (none, now) = (spread(0.0), spread(shipped));
    println!("spread over the shifts: {none:.3} at bias 0, {now:.3} at {shipped}");
    assert!(now <= none * 1.2, "{now} against {none}");
}

/// The colour of single tufts with `look` against the same tufts with no tone at all, at `at` of the card's height
/// over the root: the packed bits of the tuft and the ratio of the linear red and green. The tufts stand apart
/// (one a square metre), keep their picture's colour (`ground_blend` 0) and are found by their CPU copies.
fn tones(at: f32, change: impl Fn(&mut TuftLook)) -> (TuftLook, Vec<(u32, [f32; 2])>) {
    let look = |tone: bool| {
        look_with(|l| {
            l.per_m2 = 1.0;
            (l.ground_blend, l.foot_blend) = (0.0, 0.0);
            (l.vary_light, l.vary_hue, l.height_light) = (0.0, 0.0, 0.0);
            if tone {
                change(l);
            }
        })
    };
    let shot = |look| Shot { look, ..on() };
    let toned = look(true).unwrap();
    let with = take(&shot(look(true))).image;
    let plain = take(&shot(look(false))).image;
    let grass = ["grass".to_owned()];
    let types = TerrainTypes::embedded();
    let field = TuftField::scatter(&map(), &types, &grass, &weights(), &toned, &TUFTS);
    let mut out = Vec::new();
    for t in field.instances() {
        // Stones do not reach this high in their cards.
        let cell = &TUFTS.cells[t.cell() as usize];
        if cell.kind == TuftKind::Stones {
            continue;
        }
        let root = Vec3::from_array(t.root);
        let (_, up) = card_axes(view(NEAR_M), &toned, t.packed);
        let size = ((t.packed >> 11) & 255) as f32 / 255.0;
        let scale = toned.scale_min + (toned.scale_max - toned.scale_min) * size;
        let p = view(NEAR_M).project_point3(root + up * (cell.size_m[1] * scale * at));
        if p.x.abs() >= 0.99 || p.y.abs() >= 0.99 {
            continue;
        }
        let x = ((p.x * 0.5 + 0.5) * SIZE as f32) as usize;
        let y = ((0.5 - p.y * 0.5) * SIZE as f32) as usize;
        let i = y * SIZE as usize + x;
        // Between two blades the pixel is the ground.
        if plain.pixels[i * 4..i * 4 + 4] == OFF.image.pixels[i * 4..i * 4 + 4] {
            continue;
        }
        let (a, b) = (linear(&with, i), linear(&plain, i));
        out.push((t.packed, [a.x / b.x, a.y / b.y]));
    }
    assert!(out.len() >= 15, "{} tufts", out.len());
    (toned, out)
}

/// Every tuft has the tone that `tufts::tone` gives its bits (nine in ten here: where two overlap the other one
/// may show), and they differ: some lighter and some darker, some yellower and some bluer.
#[test]
fn every_tuft_has_its_own_tone() {
    let _device = device();
    let (look, seen) = tones(0.2, |l| (l.vary_light, l.vary_hue) = (0.3, 0.3));
    let near = seen
        .iter()
        .filter(|(packed, [r, g])| {
            let want = tone(&look, *packed);
            (r / want[0] - 1.0).abs() < 0.06 && (g / want[1] - 1.0).abs() < 0.06
        })
        .count();
    println!(
        "{near} of {} tufts have the tone of the CPU copy",
        seen.len()
    );
    assert!(near * 10 >= seen.len() * 9, "{near} of {}", seen.len());
    let share = |on: &dyn Fn(&[f32; 2]) -> bool| {
        seen.iter().filter(|(_, c)| on(c)).count() as f32 / seen.len() as f32
    };
    assert!(share(&|c| c[1] > 1.1) > 0.15, "lighter");
    assert!(share(&|c| c[1] < 0.9) > 0.15, "darker");
    assert!(share(&|c| c[0] / c[1] > 1.1) > 0.15, "yellower");
    assert!(share(&|c| c[0] / c[1] < 0.9) > 0.15, "bluer");
}

/// `height_light` darkens the foot of a tuft and less so higher up, by `1 + height_light * (2 h - 1)`. (Over half
/// the height too few pixels are all blade to measure one tuft.)
#[test]
fn a_tuft_is_darkest_at_its_foot() {
    let _device = device();
    let median = |at: f32| {
        let (_, seen) = tones(at, |l| l.height_light = 0.6);
        let mut green: Vec<f32> = seen.iter().map(|(_, c)| c[1]).collect();
        green.sort_unstable_by(f32::total_cmp);
        green[green.len() / 2]
    };
    let (foot, upper) = (median(0.1), median(0.4));
    println!("against no height light: {foot:.2} at 0.1 of the height, {upper:.2} at 0.4");
    assert!((foot - 0.52).abs() < 0.06, "{foot}");
    assert!((upper - 0.88).abs() < 0.06, "{upper}");
}

/// `mip_bias` under 0 keeps the blades of a small card: more contrast between neighbouring pixels of the tufts.
#[test]
fn the_mip_bias_keeps_the_blades() {
    let _device = device();
    let contrast = |bias: f32| {
        let img = take(&Shot {
            look: look_with(|l| l.mip_bias = bias),
            ..on()
        })
        .image;
        let tufted = differs(&img, &OFF.image);
        let (mut sum, mut n) = (0.0f32, 0);
        for i in (0..tufted.len() - 1).filter(|i| (i + 1) % SIZE as usize != 0) {
            if tufted[i] && tufted[i + 1] {
                sum += (linear(&img, i).y / linear(&img, i + 1).y).ln().abs();
                n += 1;
            }
        }
        assert!(n > 1000, "{n}");
        sum / n as f32
    };
    // -1 is a test value, sharper than the -0.4 the game ships: the difference shows clearly.
    let (none, sharper) = (contrast(0.0), contrast(-1.0));
    println!("contrast of neighbours: {none:.4} at bias 0, {sharper:.4} at -1");
    assert!(sharper > none * 1.15, "{sharper} against {none}");
}

/// `ground_blend` pulls the colour of a tuft to the ground it stands on: the tuft pixels of a full pull are
/// near the ground's own picture, those of no pull are not.
#[test]
fn the_ground_blend_pulls_the_colour() {
    let _device = device();
    let off = &OFF.image;
    let mean_off_by = |blend: f32, foot: f32| {
        let shot = Shot {
            look: look_with(|l| (l.ground_blend, l.foot_blend, l.foot_until) = (blend, foot, 1.0)),
            ..on()
        };
        let img = take(&shot).image;
        let tufted: Vec<usize> = differs(&img, off)
            .iter()
            .enumerate()
            .filter(|d| *d.1)
            .map(|d| d.0)
            .collect();
        assert!(tufted.len() > 1000, "{}", tufted.len());
        let total: f32 = tufted
            .iter()
            .map(|&i| off_by(&img, i, linear(off, i)))
            .sum();
        total / tufted.len() as f32
    };
    let (none, full) = (mean_off_by(0.0, 0.0), mean_off_by(1.0, 1.0));
    println!("mean distance to the ground: {none:.2} at blend 0, {full:.2} at blend 1");
    // The ground has its own value noise and detail on top of its mean: a full pull gets near, not equal.
    let ratio = full / none;
    assert!(
        (ratio - 0.597).abs() <= 0.03,
        "ratio {ratio:.3}: {full} at 1, {none} at 0"
    );
    // `foot_blend` alone, falling off over the whole height, brings the tuft nearer too.
    let foot = mean_off_by(0.0, 1.0);
    println!("{foot:.2} with the foot pulled");
    assert!(foot < none * 0.85, "{foot}");
}
