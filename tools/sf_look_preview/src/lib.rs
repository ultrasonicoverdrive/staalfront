//! Grade preview (WP11.11a-0): applies each preset of `assets/config/grade_look.ron` to committed
//! screenshots, writes the graded pictures and one contact sheet per source, and measures the
//! saturation. Everything is deterministic: same files in, same bytes out.

use sf_data::grade_look::GradeLook;
use sf_render::grade::{grade_image, rgb_to_hsv};
use sf_render::image::{self, Rgba8};
use std::fs;
use std::io::BufWriter;
use std::path::Path;

/// Where the pictures go, relative to the repository root.
pub const OUT_DIR: &str = "docs/screenshots/wp11.11a-0";

/// The committed screenshots the grades are tried on (relative to the repository root).
pub const SOURCES: [&str; 5] = [
    "docs/screenshots/wp11.6e/after_m1_zoom_0.3.png",
    "docs/screenshots/wp11.6e/after_m1_zoom_0.12.png",
    "docs/screenshots/wp11.8-0/game_zoom0.15_tick222.png",
    "docs/screenshots/wp11.8-0/game_default_zoom0.30_tick358.png",
    "docs/screenshots/wp11.6r/after_m1_base_zoom_0.12_tick56.png",
];

/// The grain of every picture uses this frame seed (a fixed number, never a clock).
pub const FRAME_SEED: u32 = 1;

/// The name of the preset shown as the first column, the picture as it is.
pub const NOW: &str = "NOW";

const STRIP: u32 = 29;
const GAP: u32 = 4;
const BACKGROUND: [u8; 3] = [24, 24, 28];
const TEXT: [u8; 3] = [235, 235, 235];

/// Mean HSV saturation of a graded picture, per preset and source.
#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub source: String,
    pub preset: String,
    /// Mean saturation of every pixel (the HUD included), `0..=1`.
    pub mean_saturation: f64,
    /// Mean saturation of the grass pixels (those of the source with hue 50 to 170 degrees,
    /// saturation of 0.25 or more and value of 0.15 or more), `0..=1`.
    pub grass_saturation: f64,
    /// How many pixels were counted as grass.
    pub grass_pixels: usize,
}

fn hsv8(px: &[u8]) -> (f32, f32, f32) {
    rgb_to_hsv([px[0], px[1], px[2]].map(|b| f32::from(b) / 255.0))
}

/// The grass pixels of a source: a mask, one flag per pixel.
pub fn grass_mask(source: &Rgba8) -> Vec<bool> {
    source
        .pixels
        .chunks_exact(4)
        .map(|px| {
            let (h, s, v) = hsv8(px);
            (50.0..=170.0).contains(&h) && s >= 0.25 && v >= 0.15
        })
        .collect()
}

/// Mean saturation of all pixels and of the masked ones, and the number of masked ones.
pub fn saturation_stats(image: &Rgba8, mask: &[bool]) -> (f64, f64, usize) {
    let (mut all, mut grass, mut n) = (0.0f64, 0.0f64, 0usize);
    for (px, &g) in image.pixels.chunks_exact(4).zip(mask) {
        let s = f64::from(hsv8(px).1);
        all += s;
        if g {
            grass += s;
            n += 1;
        }
    }
    let total = (image.pixels.len() / 4).max(1) as f64;
    (all / total, if n == 0 { 0.0 } else { grass / n as f64 }, n)
}

fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        _ => return None,
    })
}

/// Whether every letter of `text` has a glyph.
pub fn can_draw(text: &str) -> bool {
    text.chars().all(|c| c == ' ' || glyph(c).is_some())
}

/// An RGB canvas, row-major.
struct Canvas {
    w: u32,
    h: u32,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Canvas {
        let rgb = BACKGROUND.repeat(w as usize * h as usize);
        Canvas { w, h, rgb }
    }

    fn put(&mut self, x: u32, y: u32, c: [u8; 3]) {
        if x < self.w && y < self.h {
            let i = (y as usize * self.w as usize + x as usize) * 3;
            self.rgb[i..i + 3].copy_from_slice(&c);
        }
    }

    /// Text in 5 by 7 letters at 3 times the size (an unknown letter is a filled box).
    fn text(&mut self, x0: u32, y0: u32, text: &str) {
        let mut x = x0;
        for ch in text.chars() {
            let rows = glyph(ch).unwrap_or(if ch == ' ' { [0; 7] } else { [0x1f; 7] });
            for (ry, row) in rows.iter().enumerate() {
                for rx in 0..5u32 {
                    if row >> (4 - rx) & 1 == 1 {
                        for dy in 0..3 {
                            for dx in 0..3 {
                                self.put(x + rx * 3 + dx, y0 + ry as u32 * 3 + dy, TEXT);
                            }
                        }
                    }
                }
            }
            x += 6 * 3;
        }
    }

    /// Copies `image` at half size (the mean of each 2 by 2 block of encoded bytes).
    fn blit_half(&mut self, x0: u32, y0: u32, image: &Rgba8) {
        for y in 0..image.height / 2 {
            for x in 0..image.width / 2 {
                let mut c = [0u32; 3];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = image.pixel(x * 2 + dx, y * 2 + dy);
                    for k in 0..3 {
                        c[k] += u32::from(p[k]);
                    }
                }
                self.put(x0 + x, y0 + y, c.map(|v| ((v + 2) / 4) as u8));
            }
        }
    }
}

/// The contact sheet: the pictures side by side at half size, each under a name strip.
pub fn contact_sheet(columns: &[(String, &Rgba8)]) -> (u32, u32, Vec<u8>) {
    let cw = columns[0].1.width / 2;
    let ch = columns[0].1.height / 2;
    let n = columns.len() as u32;
    let mut canvas = Canvas::new(n * cw + (n - 1) * GAP, STRIP + ch);
    for (i, (name, img)) in columns.iter().enumerate() {
        let x0 = i as u32 * (cw + GAP);
        canvas.text(x0 + 6, 4, name);
        canvas.blit_half(x0, STRIP, img);
    }
    (canvas.w, canvas.h, canvas.rgb)
}

/// Writes an 8-bit RGB PNG (best compression, so the repository stays small).
pub fn write_rgb_png(path: &Path, w: u32, h: u32, rgb: &[u8]) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::High);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgb).map_err(|e| e.to_string())
}

fn rgb_of(image: &Rgba8) -> Vec<u8> {
    image
        .pixels
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect()
}

/// The text of the statistics table, one line per source and preset.
pub fn stats_table(stats: &[Stat]) -> String {
    let mut s = String::from("source preset mean_saturation grass_saturation grass_pixels\n");
    for st in stats {
        s.push_str(&format!(
            "{} {} {:.3} {:.3} {}\n",
            st.source, st.preset, st.mean_saturation, st.grass_saturation, st.grass_pixels
        ));
    }
    s
}

/// Does the whole job: reads the presets of the shipped file, grades every source with every
/// preset except `neutral`, writes `<stem>_<preset>.png`, `<stem>_sheet.png` and `stats.txt` into
/// `out`, and returns the statistics (the picture as it is counts as preset `now`).
pub fn run(root: &Path, out: &Path) -> Result<Vec<Stat>, String> {
    run_sources(root, out, &SOURCES)
}

/// [`run`] for a chosen list of sources (the tests use one, since unoptimised grading is slow).
pub fn run_sources(root: &Path, out: &Path, sources: &[&str]) -> Result<Vec<Stat>, String> {
    let look = GradeLook::embedded();
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut stats = Vec::new();
    for rel in sources {
        let path = root.join(rel);
        let source = image::read_png(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let stem = Path::new(rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("bad source name")?;
        let mask = grass_mask(&source);
        let mut graded: Vec<(String, Rgba8)> = Vec::new();
        for p in look.presets.iter().filter(|p| p.name != "neutral") {
            let img = grade_image(&p.look, &source, FRAME_SEED);
            let file = out.join(format!("{stem}_{}.png", p.name));
            write_rgb_png(&file, img.width, img.height, &rgb_of(&img))?;
            graded.push((p.name.to_uppercase(), img));
        }
        let mut columns: Vec<(String, &Rgba8)> = vec![(NOW.to_string(), &source)];
        columns.extend(graded.iter().map(|(n, i)| (n.clone(), i)));
        let (w, h, rgb) = contact_sheet(&columns);
        write_rgb_png(&out.join(format!("{stem}_sheet.png")), w, h, &rgb)?;
        for (name, img) in &columns {
            let (m, g, n) = saturation_stats(img, &mask);
            stats.push(Stat {
                source: stem.to_string(),
                preset: name.to_lowercase(),
                mean_saturation: m,
                grass_saturation: g,
                grass_pixels: n,
            });
        }
    }
    fs::write(out.join("stats.txt"), stats_table(&stats)).map_err(|e| e.to_string())?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sf_look_preview_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn repo_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn every_source_exists_and_the_shipped_names_can_be_drawn() {
        for s in SOURCES {
            assert!(repo_root().join(s).is_file(), "{s}");
        }
        assert!(can_draw(NOW));
        for p in GradeLook::embedded().presets {
            assert!(can_draw(&p.name.to_uppercase()), "{}", p.name);
        }
    }

    #[test]
    fn two_runs_write_the_same_bytes_and_the_sheets_have_a_column_per_preset() {
        // Every shipped preset but `neutral` is graded; the sheet has the picture as it is in front of them.
        let graded = GradeLook::embedded()
            .presets
            .iter()
            .filter(|p| p.name != "neutral")
            .count();
        assert!(graded > 0);
        let columns = graded + 1;
        let (a, b) = (tmp("a"), tmp("b"));
        let one = &SOURCES[..1];
        let stats = run_sources(&repo_root(), &a, one).unwrap();
        run_sources(&repo_root(), &b, one).unwrap();
        let mut names: Vec<_> = fs::read_dir(&a)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        // The graded pictures and 1 sheet, plus stats.txt.
        assert_eq!(names.len(), graded + 1 + 1);
        for n in &names {
            assert_eq!(
                fs::read(a.join(n)).unwrap(),
                fs::read(b.join(n)).unwrap(),
                "{n:?}"
            );
        }
        assert_eq!(stats.len(), columns);
        let first = image::read_png(&a.join("after_m1_zoom_0.3_sheet.png")).unwrap();
        assert_eq!(first.width, columns as u32 * 640 + graded as u32 * GAP);
        assert_eq!(first.height, STRIP + 360);
        let _ = fs::remove_dir_all(&a);
        let _ = fs::remove_dir_all(&b);
    }

    #[test]
    fn saturation_drops_in_every_graded_picture() {
        let out = tmp("sat");
        let stats = run_sources(&repo_root(), &out, &SOURCES[1..2]).unwrap();
        for src in &SOURCES[1..2] {
            let stem = Path::new(src).file_stem().unwrap().to_str().unwrap();
            let rows: Vec<&Stat> = stats.iter().filter(|s| s.source == stem).collect();
            let now = rows.iter().find(|s| s.preset == "now").unwrap();
            assert!(
                now.grass_pixels > 1000,
                "{stem}: grass pixels {}",
                now.grass_pixels
            );
            for r in rows.iter().filter(|s| s.preset != "now") {
                assert!(
                    // WP11.11b: the readability limits forced a milder grade (global saturation
                    // 0.9): bleach 0.848 of the plain grass saturation (CI), was under 0.8.
                    r.grass_saturation < now.grass_saturation * 0.9,
                    "{stem} {}: grass {} -> {}",
                    r.preset,
                    now.grass_saturation,
                    r.grass_saturation
                );
            }
        }
        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn the_grass_mask_picks_green_and_not_grey() {
        let img = Rgba8::new(
            3,
            1,
            vec![60, 160, 50, 255, 128, 128, 128, 255, 200, 40, 40, 255],
        );
        assert_eq!(grass_mask(&img), [true, false, false]);
        let (m, g, n) = saturation_stats(&img, &[true, false, false]);
        assert_eq!(n, 1);
        assert!(g > 0.6 && m < g);
    }
}
