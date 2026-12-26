//! Pictures of a structure whole, damaged and heavily damaged (WP11.14l-4), two sets of files beside each other, in the
//! ground, the light and the shadows of the game. `#[ignore]`d: it writes PNGs only.
//!
//! `SF_SAVE_SHOTS=<dir> SF_BEFORE=<folder of glbs> SF_AFTER=<folder of glbs> [SF_STEMS=a,b] cargo test -p sf_render
//! --test gpu structure_state_pictures -- --ignored`

use std::path::{Path, PathBuf};

use sf_render::GpuOptions;
use sf_render::image::{Rgba8, write_png};

use super::rubble_pictures::{Stage, blit, out_dir};

const STATES: [&str; 3] = ["", "_damaged", "_heavily_damaged"];

/// One picture per structure, zoom: above the files of `SF_BEFORE`, below those of `SF_AFTER`, from left to right the
/// three states. `turn_<stem>.png`: the two damaged states of `SF_AFTER` close, from two sides.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_states_before_and_after() {
    let dir = out_dir();
    let folder = |v: &str| PathBuf::from(std::env::var_os(v).unwrap_or_else(|| panic!("set {v}")));
    let (before, after) = (folder("SF_BEFORE"), folder("SF_AFTER"));
    let stems = std::env::var("SF_STEMS")
        .unwrap_or_else(|_| "meridian_barracks,meridian_construction_center".into());
    for stem in stems.split(',') {
        let of = |d: &Path| STATES.map(|s| d.join(format!("{stem}{s}.glb")));
        let files = [of(&before), of(&after)].concat();
        let (w, h) = (640, 540);
        let mut s = Stage::with(&files, w, h, &GpuOptions::software())
            .or_else(|| Stage::with(&files, w, h, &GpuOptions::test_hardware()))
            .expect("NO GPU ADAPTER AVAILABLE");
        s.light("clear_day");
        for zoom in [0.12, 0.30] {
            let mut sheet = Rgba8::new(w * 3, h * 2, vec![0; (w * h * 6 * 4) as usize]);
            for i in 0..6u32 {
                let img = s.shot(&[(i as usize, 0.0, 0.0, 0)], zoom, 0.0);
                blit(&mut sheet, &img, i % 3 * w, i / 3 * h);
            }
            let name = format!("{stem}_{:03}.png", (zoom * 100.0_f64).round() as u32);
            write_png(&dir.join(name), &sheet).unwrap();
        }
        let mut sheet = Rgba8::new(w * 2, h * 2, vec![0; (w * h * 4 * 4) as usize]);
        for i in 0..4u32 {
            let puts = [(4 + (i / 2) as usize, 0.0, 0.0, (i % 2 * 128 + 16) as u8)];
            let img = s.shot(&puts, 0.0, 24.0);
            blit(&mut sheet, &img, i % 2 * w, i / 2 * h);
        }
        write_png(&dir.join(format!("turn_{stem}.png")), &sheet).unwrap();
    }
}

/// One sheet: every structure of `SF_STEMS` heavily damaged, from the files of `SF_AFTER`, at zoom 0.30.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_heavy_states_together() {
    let dir = out_dir();
    let after = PathBuf::from(std::env::var_os("SF_AFTER").expect("set SF_AFTER"));
    let stems = std::env::var("SF_STEMS").expect("set SF_STEMS");
    let files: Vec<PathBuf> = stems
        .split(',')
        .map(|s| after.join(format!("{s}_heavily_damaged.glb")))
        .collect();
    let (w, h) = (480, 405);
    let mut s = Stage::with(&files, w, h, &GpuOptions::software())
        .or_else(|| Stage::with(&files, w, h, &GpuOptions::test_hardware()))
        .expect("NO GPU ADAPTER AVAILABLE");
    s.light("clear_day");
    let rows = (files.len() as u32).div_ceil(4);
    let mut sheet = Rgba8::new(w * 4, h * rows, vec![0; (w * h * 4 * rows * 4) as usize]);
    for i in 0..files.len() as u32 {
        let img = s.shot(&[(i as usize, 0.0, 0.0, 0)], 0.30, 0.0);
        blit(&mut sheet, &img, i % 4 * w, i / 4 * h);
    }
    write_png(&dir.join("all_heavy_030.png"), &sheet).unwrap();
}

/// The cold ruin (WP11.14l-5): per zoom the heavily damaged model of the set, the neutral heap `SF_HEAP` that stands for
/// a ruin now and the ruin of `SF_AFTER` side by side (`ruin_<stem>_<zoom>.png`), and the ruin close from two sides
/// (`ruin_<stem>_turn.png`).
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_ruin_beside_the_heap() {
    let dir = out_dir();
    let after = PathBuf::from(std::env::var_os("SF_AFTER").expect("set SF_AFTER"));
    let stem = std::env::var("SF_STEMS").expect("set SF_STEMS");
    let heap = std::env::var("SF_HEAP").expect("set SF_HEAP");
    let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v6");
    let files = [
        set.join(format!("{stem}_heavily_damaged.glb")),
        set.join(format!("{heap}.glb")),
        after.join(format!("{stem}_ruin.glb")),
    ];
    let (w, h) = (640, 540);
    let mut s = Stage::with(&files, w, h, &GpuOptions::software())
        .or_else(|| Stage::with(&files, w, h, &GpuOptions::test_hardware()))
        .expect("NO GPU ADAPTER AVAILABLE");
    s.light("clear_day");
    for zoom in [0.12, 0.30] {
        let mut sheet = Rgba8::new(w * 3, h, vec![0; (w * h * 3 * 4) as usize]);
        for i in 0..3u32 {
            let img = s.shot(&[(i as usize, 0.0, 0.0, 0)], zoom, 0.0);
            blit(&mut sheet, &img, i * w, 0);
        }
        let name = format!("ruin_{stem}_{:03}.png", (zoom * 100.0_f64).round() as u32);
        write_png(&dir.join(name), &sheet).unwrap();
    }
    let mut sheet = Rgba8::new(w * 2, h, vec![0; (w * h * 2 * 4) as usize]);
    for i in 0..2u32 {
        let img = s.shot(&[(2, 0.0, 0.0, (i * 128 + 16) as u8)], 0.0, 24.0);
        blit(&mut sheet, &img, i * w, 0);
    }
    write_png(&dir.join(format!("ruin_{stem}_turn.png")), &sheet).unwrap();
}
