//! The motion-comic trial of the mission 1 briefing (WP12.7-0): `assets/scenes/f1_m01_motion_comic.ron`.
//!
//! What is pinned: the spoken text is the Fountain briefing's, word for word; every voice file exists
//! and each line lasts as long as its recording (the Ogg is measured, not assumed); the panels are
//! 1920 x 1080 pictures (the sets RGB, the figures and foreground RGBA) with real transparency where
//! they need it; outside the figures the set is the Canva original up to the colour quantisation of the image budget; the map pins sit where
//! they were checked against the junction picture; the camera
//! never pans past the edge of a picture (the rule written at the top of the scene); the scene is
//! between 40 and 70 seconds and `scene_check` finds nothing to say; and the offscreen frame tool
//! (`scene_frames`) writes the frames and the sound list that the preview video is made from.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sf_cutscene::fountain::{ImportOptions, convert};
use sf_cutscene::{EventKind, Scene, load_file};
use sf_render::image;

const SCENE: &str = "assets/scenes/f1_m01_motion_comic.ron";
const BRIEFING: &str = "content/briefings/F1-M01.fountain";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn assets() -> PathBuf {
    repo().join("assets")
}

fn scene() -> Scene {
    load_file(&repo().join(SCENE), Some(&assets()))
        .unwrap_or_else(|e| panic!("{e}"))
        .scene
}

/// `(at, duration, speaker, text, voice, delivery)` of every line in order.
type Line = (i32, i32, String, String, Option<String>, String);

fn lines(s: &Scene) -> Vec<Line> {
    s.events_in_order()
        .into_iter()
        .filter_map(|e| match e.kind {
            EventKind::Dialogue {
                speaker,
                text,
                duration_ms,
                voice,
                delivery,
                ..
            } => Some((
                e.at,
                *duration_ms,
                speaker.clone(),
                text.clone(),
                voice.clone(),
                format!("{delivery:?}"),
            )),
            _ => None,
        })
        .collect()
}

/// Length in milliseconds of an Ogg Vorbis file: the granule position of its last page over the
/// sample rate in the identification header. No decoder needed.
fn ogg_ms(path: &Path) -> i64 {
    let b = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&b[..4], b"OggS", "{} is not an Ogg file", path.display());
    let id = b
        .windows(7)
        .position(|w| w == b"\x01vorbis")
        .expect("vorbis identification header");
    let rate = u32::from_le_bytes(b[id + 12..id + 16].try_into().unwrap()) as i64;
    let last = b
        .windows(4)
        .rposition(|w| w == b"OggS")
        .expect("a last page");
    let granule = i64::from_le_bytes(b[last + 6..last + 14].try_into().unwrap());
    granule * 1000 / rate
}

#[test]
fn the_scene_loads_checks_clean_and_has_a_trial_length() {
    let loaded = load_file(&repo().join(SCENE), Some(&assets())).unwrap_or_else(|e| panic!("{e}"));
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert!(
        loaded.missing_assets.is_empty(),
        "{:?}",
        loaded.missing_assets
    );
    let d = loaded.scene.duration_ms();
    assert!(
        (40_000..=70_000).contains(&d),
        "a trial briefing of 40 to 70 s, this one is {d} ms"
    );
    let out = Command::new(env!("CARGO_BIN_EXE_scene_check"))
        .arg(repo().join(SCENE))
        .arg("--assets")
        .arg(assets())
        .output()
        .expect("run scene_check");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains(", 0 warnings, 0 missing assets"),
        "{stdout}"
    );
}

#[test]
fn the_words_are_the_fountain_briefings_word_for_word() {
    let text = fs::read_to_string(repo().join(BRIEFING)).unwrap();
    let fresh = convert(
        &text,
        &ImportOptions {
            name: "x".into(),
            source: None,
        },
    );
    let fresh = sf_cutscene::load_str(&fresh.ron, None)
        .unwrap_or_else(|e| panic!("{e}"))
        .scene;
    let want: Vec<(String, String)> = lines(&fresh).into_iter().map(|l| (l.2, l.3)).collect();
    let got: Vec<(String, String)> = lines(&scene()).into_iter().map(|l| (l.2, l.3)).collect();
    assert_eq!(want.len(), 8);
    assert_eq!(got, want);
}

#[test]
fn every_line_is_as_long_as_its_recording_and_the_voices_differ_per_speaker() {
    let mut files = Vec::new();
    for (at, dur, speaker, _text, voice, _) in lines(&scene()) {
        let voice = voice.unwrap_or_else(|| panic!("the line at {at} ms has no voice"));
        let who = if speaker == "captain_elian" {
            "elian"
        } else {
            "mira"
        };
        assert!(
            voice.starts_with("audio/voice/briefing/f1m01_")
                && voice.ends_with(&format!("_{who}.ogg")),
            "{voice} is not {speaker}'s file"
        );
        let len = ogg_ms(&assets().join(&voice));
        assert!(
            (dur as i64) >= len && (dur as i64) <= len + 400,
            "{voice}: the recording is {len} ms, the line {dur} ms (it must cover the recording \
             and end within 0.4 s of it)"
        );
        files.push(voice);
    }
    // Files are numbered 01 to 08 in speaking order.
    let numbers: Vec<String> = files.iter().map(|f| f[27..29].to_string()).collect();
    assert_eq!(numbers, ["01", "02", "03", "04", "05", "06", "07", "08"]);
}

#[test]
fn the_panels_are_1080p_pictures_with_transparency_where_they_should_have_it() {
    let dir = assets().join("art/motion_comic/f1_m01");
    for panel in ["p1_table", "p2_radio", "p3_junction"] {
        for (layer, transparent) in [("bg", false), ("chars", true), ("fg", true)] {
            let path = dir.join(format!("{panel}_{layer}.png"));
            let img = image::read_png(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!((img.width, img.height), (1920, 1080), "{}", path.display());
            let total = (img.width * img.height) as usize;
            let clear = img.pixels.chunks_exact(4).filter(|p| p[3] < 16).count();
            let solid = img.pixels.chunks_exact(4).filter(|p| p[3] > 240).count();
            if transparent {
                assert!(
                    clear * 100 > total * 20,
                    "{}: a cut-out layer must be mostly clear ({clear} of {total})",
                    path.display()
                );
                // the figures show solid pixels; the fg is a generated soft vignette (no solid
                // shapes), so it only has to show something
                let seen = img.pixels.chunks_exact(4).filter(|p| p[3] > 40).count();
                if layer == "chars" {
                    assert!(solid > 5_000, "{}: and show something", path.display());
                } else {
                    assert!(seen > 5_000, "{}: and show something", path.display());
                }
            } else {
                assert!(
                    solid * 100 > total * 99,
                    "{}: the set is opaque ({solid} of {total})",
                    path.display()
                );
            }
        }
    }
}

/// The image budget of one briefing (decision 12-12-2026): all files under
/// `assets/art/motion_comic/<briefing>/` together, in bytes.
const BRIEFING_BUDGET: u64 = 6 * 1024 * 1024;

/// Bytes of every file under `dir`, subfolders included.
fn tree_bytes(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|f| {
            let f = f.unwrap();
            let m = f.metadata().unwrap();
            if m.is_dir() {
                tree_bytes(&f.path())
            } else {
                m.len()
            }
        })
        .sum()
}

#[test]
fn every_briefing_stays_within_the_image_budget() {
    let root = assets().join("art/motion_comic");
    let mut seen = 0;
    for entry in fs::read_dir(&root).unwrap_or_else(|e| panic!("{}: {e}", root.display())) {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // a loose file next to the briefing folders belongs to no briefing and escapes the budget
        assert!(
            path.is_dir(),
            "{name}: a loose file in assets/art/motion_comic/; put it in a briefing folder"
        );
        let bytes = tree_bytes(&path);
        assert!(
            bytes <= BRIEFING_BUDGET,
            "briefing {name}: its images (subfolders included) are {bytes} bytes ({:.2} MiB), the budget is {BRIEFING_BUDGET} (6 MiB); \
             quantise the sets (tools/motion_comic/README.md, \"Image budget\")",
            bytes as f64 / (1024.0 * 1024.0)
        );
        seen += 1;
    }
    assert!(seen >= 1, "no briefing under {}", root.display());
}

#[test]
fn the_camera_never_pans_past_the_edge_of_a_picture() {
    // A layer is one 1920 x 1080 picture; on screen it sits at -centre * parallax * zoom and is
    // 1920 * zoom wide, so the picture covers the frame while |centre| * parallax <= 960 * (1 - 1/zoom).
    let s = scene();
    let end = s.duration_ms();
    let mut t = 0;
    while t <= end {
        let st = s.sample(t);
        let (z, c) = (st.camera.zoom, st.camera.center);
        for l in &s.layers {
            let room_x = 960.0 * (1.0 - 1.0 / z);
            let room_y = 540.0 * (1.0 - 1.0 / z);
            assert!(
                c.x.abs() * l.parallax <= room_x + 0.5 && c.y.abs() * l.parallax <= room_y + 0.5,
                "at {t} ms layer {} shows its edge: centre ({}, {}) zoom {z}",
                l.name,
                c.x,
                c.y
            );
            // The set is inpainted under the figures only (tools/motion_comic/cut_layers.py), so
            // no layer may slide more than 4 px against the figures of its panel:
            // |centre| (vector length) * zoom * |parallax - figures' parallax| <= 4.
            let people = s
                .layers
                .iter()
                .find(|p| p.name.ends_with("_people") && p.shots == l.shots)
                .unwrap_or_else(|| panic!("{} has no figure layer", l.name));
            // the figures found must be of the same panel (the names start with the panel)
            assert_eq!(
                l.name.split('_').next(),
                people.name.split('_').next(),
                "layer {} was matched with the figures {} of another panel",
                l.name,
                people.name
            );
            let slide = (c.x * c.x + c.y * c.y).sqrt() * z * (l.parallax - people.parallax).abs();
            assert!(
                slide <= 4.0,
                "at {t} ms layer {} slides {slide} px against its figures {} (limit 4)",
                l.name,
                people.name
            );
        }
        t += 50;
    }
}

#[test]
fn the_panels_move_in_depth_and_the_map_pins_stay_on_a_still_camera() {
    let s = scene();
    // three depths per panel
    for prefix in ["table_", "radio_", "junction_"] {
        let mut p: Vec<f32> = s
            .layers
            .iter()
            .filter(|l| l.name.starts_with(prefix))
            .map(|l| l.parallax)
            .collect();
        p.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(p, [0.95, 1.0, 1.05], "{prefix}");
    }
    // the map overlay is glued to the frame: the camera must not move while it is up
    let (at, dur) = s
        .events_in_order()
        .into_iter()
        .find_map(|e| match e.kind {
            EventKind::MapOverlay { duration_ms, .. } => Some((e.at, *duration_ms)),
            _ => None,
        })
        .expect("a map overlay");
    let first = s.sample(at + 400).camera;
    let last = s.sample(at + dur - 50).camera;
    assert_eq!(
        (first.center, first.zoom),
        (last.center, last.zoom),
        "the camera moved under the pins"
    );
}

fn run_frames(out: &Path, fps: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_scene_frames"))
        .arg(repo().join(SCENE))
        .args(["--out"])
        .arg(out)
        .args(["--fps", fps, "--size", "320x180", "--assets"])
        .arg(assets())
        .output()
        .expect("run scene_frames")
}

#[test]
fn scene_frames_writes_the_frames_and_the_sound_list() {
    let out = std::env::temp_dir().join(format!("sf_motion_comic_{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    let res = run_frames(&out, "1");
    assert_eq!(
        res.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&res.stderr)
    );
    let s = scene();
    let frames = (s.duration_ms() + 999) / 1000 + 1;
    let count = fs::read_dir(&out)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("frame_")
        })
        .count() as i32;
    assert_eq!(count, frames, "one frame per second up to the end");
    // the sound list: eight voices at the times of their lines, then the radio click has no file
    let tsv = fs::read_to_string(out.join("sounds.tsv")).unwrap();
    let want: Vec<String> = lines(&s)
        .iter()
        .map(|l| format!("{}\tvoice\t{}", l.0, l.4.as_ref().unwrap()))
        .collect();
    assert_eq!(tsv.lines().map(String::from).collect::<Vec<_>>(), want);
    // frames are real pictures of the right size and the three panels differ
    let shot = |sec: usize| {
        image::read_png(&out.join(format!("frame_{sec:05}.png"))).unwrap_or_else(|e| panic!("{e}"))
    };
    let (table, junction, radio) = (shot(5), shot(18), shot(44));
    for f in [&table, &junction, &radio] {
        assert_eq!((f.width, f.height), (320, 180));
        let lum: u64 = f.pixels.chunks_exact(4).map(|p| p[1] as u64).sum();
        assert!(lum > 320 * 180 * 20, "the frame is not black");
    }
    let differ = |a: &image::Rgba8, b: &image::Rgba8| {
        a.pixels
            .chunks_exact(4)
            .zip(b.pixels.chunks_exact(4))
            .filter(|(p, q)| (p[1] as i32 - q[1] as i32).abs() > 24)
            .count()
    };
    assert!(differ(&table, &junction) > 8_000);
    assert!(differ(&table, &radio) > 8_000);
    assert!(differ(&junction, &radio) > 8_000);
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn scene_frames_reports_bad_usage() {
    let out = Command::new(env!("CARGO_BIN_EXE_scene_frames"))
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(env!("CARGO_BIN_EXE_scene_frames"))
        .args(["x.ron", "--out", "/tmp/sf_none", "--fps", "0"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2));
}

/// `mask` grown by `r` pixels in x and y (a square), as a new mask.
fn dilate(mask: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let mut row = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
            row[y * w + x] = (a..=b).any(|i| mask[y * w + i]);
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        let (a, b) = (y.saturating_sub(r), (y + r).min(h - 1));
        for x in 0..w {
            out[y * w + x] = (a..=b).any(|j| row[j * w + x]);
        }
    }
    out
}

#[test]
fn outside_the_figures_the_set_is_the_canva_original_up_to_the_quantisation() {
    // The inpaint fill is blended in inside the figure (alpha > 20) plus about 5 px (2 px dilation,
    // sigma 1 feather), and the sets are colour-quantised to stay under the image budget
    // (`tools/motion_comic/cut_layers.py`, BG_PNGQUANT): so outside r = 6 px of any pixel with
    // alpha > 8 the set may differ from the original only by that quantisation.
    // Two checks: all of that area (mean, largest difference, share over 32), and a band right
    // outside the margin (6 to 14 px), where a blend that reaches too far shows first. Measured on
    // the shipped files (largest channel difference), area: mean 3.3 to 3.9, largest 63, at most
    // 0.07 % over 32; band: over 24 at most 93 pixels, over 32 at most 22, largest 42. With a mask
    // of 13 x 13 instead of 5 x 5 the band has 156 over 24 / 62 over 32 / largest 80 (panel p2),
    // with 21 x 21 up to 2,492 over 24 and largest 222.
    // What still passes: a local repaint within the quantisation noise, for example a 40 x 40 px
    // patch at +20 (review of #206), so this does not prove "untouched outside the figures".
    for panel in ["p1_table", "p2_radio", "p3_junction"] {
        let src =
            image::read_png(&assets().join(format!("source/motion_comic/f1_m01/{panel}.png")))
                .expect("original");
        let dir = assets().join("art/motion_comic/f1_m01");
        let bg = image::read_png(&dir.join(format!("{panel}_bg.png"))).expect("bg");
        let ch = image::read_png(&dir.join(format!("{panel}_chars.png"))).expect("chars");
        let (w, h) = (src.width as usize, src.height as usize);
        let r = 6usize;
        let fig: Vec<bool> = ch.pixels.chunks_exact(4).map(|p| p[3] > 8).collect();
        let near = dilate(&fig, w, h, r);
        let wide = dilate(&fig, w, h, r + 8);
        let diff = |i: usize| {
            (0..3)
                .map(|c| src.pixels[i * 4 + c].abs_diff(bg.pixels[i * 4 + c]))
                .max()
                .unwrap()
        };
        let (mut checked, mut sum, mut over_32, mut worst) = (0usize, 0u64, 0usize, 0u8);
        let (mut band, mut band_24, mut band_32, mut band_worst) = (0usize, 0usize, 0usize, 0u8);
        for i in 0..w * h {
            if near[i] {
                continue;
            }
            let d = diff(i);
            checked += 1;
            sum += u64::from(d);
            over_32 += usize::from(d > 32);
            worst = worst.max(d);
            if wide[i] {
                band += 1;
                band_24 += usize::from(d > 24);
                band_32 += usize::from(d > 32);
                band_worst = band_worst.max(d);
            }
        }
        assert!(
            checked > w * h / 3,
            "{panel}: too little set to check ({checked})"
        );
        assert!(band > 10_000, "{panel}: too little band to check ({band})");
        let mean = sum as f64 / checked as f64;
        assert!(
            mean <= 4.5,
            "{panel}: mean set difference {mean:.2} away from the figures (limit 4.5)"
        );
        assert!(
            worst <= 80,
            "{panel}: a set pixel away from the figures differs by {worst} (limit 80)"
        );
        assert!(
            over_32 * 1000 <= checked,
            "{panel}: {over_32} of {checked} set pixels away from the figures differ by more than 32 (limit 0.1 %)"
        );
        assert!(
            band_24 <= 120 && band_32 <= 30 && band_worst <= 60,
            "{panel}: in the band 6 to 14 px outside the figures {band_24} of {band} pixels differ by more than 24 (limit 120), {band_32} by more than 32 (limit 30), the largest is {band_worst} (limit 60): the inpaint blend reaches too far"
        );
    }
}

#[test]
fn the_map_pins_sit_where_they_were_checked_on_the_junction_picture() {
    // Checked by eye on 11-12-2026 against p3_junction (picture pixel = 960 + x, 540 + y):
    // the crossroads, the road running down-left, the road east towards the hills.
    let s = scene();
    let markers = s
        .events_in_order()
        .into_iter()
        .find_map(|e| match &e.kind {
            EventKind::MapOverlay { markers, .. } => Some(markers.clone()),
            _ => None,
        })
        .expect("a map overlay");
    type Pin = (String, (f32, f32), Option<(f32, f32)>);
    let got: Vec<Pin> = markers
        .iter()
        .map(|m| (m.label.clone(), (m.at.x, m.at.y), m.to.map(|t| (t.x, t.y))))
        .collect();
    assert_eq!(
        got,
        vec![
            ("JUNCTION".to_string(), (190.0, 50.0), None),
            ("SOUTH-WEST START".to_string(), (-180.0, 200.0), None),
            (
                "EAST ROAD".to_string(),
                (380.0, -20.0),
                Some((640.0, -180.0))
            ),
        ]
    );
}
