//! `scene_frames <scene.ron> --out DIR [--fps N] [--size WxH] [--assets DIR]` (WP12.7-0)
//!
//! Plays a scene offscreen with the real renderer (the software adapter, no window) and writes
//! one PNG per frame, `frame_00000.png` and on, plus `sounds.tsv`: one line per sound that starts
//! (`<ms>\t<voice|sfx>\t<asset path>`), the list a video muxer needs to put the voices under the
//! pictures. Used to make preview videos for the people who judge a briefing; the game never calls
//! it. Frame `i` shows the scene at `i * 1000 / fps` milliseconds (integer), so the same scene
//! always gives the same frames. The last frame is at or after the end of the scene.
//!
//! Exit status: 0 = written, 1 = the scene is invalid or no adapter could be opened, 2 = bad usage.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sf_cutscene::render::CutsceneRenderer;
use sf_cutscene::{EventKind, Scene, load_file};
use sf_render::image;
use sf_render::{GpuOptions, Renderer};

const USAGE: &str = "usage: scene_frames <scene.ron> --out DIR [--fps N] [--size WxH] [--assets DIR]\n\
  --out DIR      folder for frame_00000.png ... and sounds.tsv (created)\n\
  --fps N        frames per second (default 25)\n\
  --size WxH     picture size (default 1280x720)\n\
  --assets DIR   asset root (default ./assets)";

/// The frame times in milliseconds: `i * 1000 / fps`, from 0 up to and including the first
/// one at or after `duration_ms`.
pub fn frame_times(duration_ms: i32, fps: u32) -> Vec<i32> {
    let mut v = Vec::new();
    let mut i = 0i64;
    loop {
        let t = (i * 1000 / fps as i64) as i32;
        v.push(t);
        if t >= duration_ms {
            return v;
        }
        i += 1;
    }
}

/// `<ms>\t<kind>\t<path>` for every voice and sound effect of the scene that has a file, in order.
pub fn sound_list(scene: &Scene) -> String {
    let mut out = String::new();
    for e in scene.events_in_order() {
        match e.kind {
            EventKind::Dialogue {
                voice: Some(path), ..
            } => {
                let _ = writeln!(out, "{}\tvoice\t{}", e.at, path);
            }
            EventKind::Sfx {
                sound: Some(path), ..
            } => {
                let _ = writeln!(out, "{}\tsfx\t{}", e.at, path);
            }
            _ => {}
        }
    }
    out
}

struct Args {
    scene: PathBuf,
    out: PathBuf,
    fps: u32,
    size: (u32, u32),
    assets: PathBuf,
}

fn parse() -> Result<Args, String> {
    let mut scene = None;
    let mut out = None;
    let mut fps = 25u32;
    let mut size = (1280u32, 720u32);
    let mut assets = PathBuf::from("assets");
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a folder")?)),
            "--assets" => assets = PathBuf::from(it.next().ok_or("--assets needs a folder")?),
            "--fps" => {
                fps = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v| (1..=120).contains(v))
                    .ok_or("--fps needs a number from 1 to 120")?
            }
            "--size" => {
                let v = it.next().ok_or("--size needs WxH")?;
                let (w, h) = v.split_once('x').ok_or("--size needs WxH")?;
                size = (
                    w.parse().map_err(|_| "--size needs WxH")?,
                    h.parse().map_err(|_| "--size needs WxH")?,
                );
                if size.0 < 16 || size.1 < 16 || size.0 > 4096 || size.1 > 4096 {
                    return Err("--size must be between 16x16 and 4096x4096".into());
                }
            }
            _ if a.starts_with("--") || scene.is_some() => {
                return Err(format!("unexpected argument {a}"));
            }
            _ => scene = Some(PathBuf::from(a)),
        }
    }
    Ok(Args {
        scene: scene.ok_or("no scene file")?,
        out: out.ok_or("--out is required")?,
        fps,
        size,
        assets,
    })
}

fn open_renderer(w: u32, h: u32) -> Result<Renderer, String> {
    Renderer::headless(w, h, &GpuOptions::software_only())
        .or_else(|_| Renderer::headless(w, h, &GpuOptions::test_hardware()))
        .map_err(|e| format!("no graphics adapter: {e}"))
}

fn run(a: &Args) -> Result<usize, String> {
    let loaded = load_file(&a.scene, Some(&a.assets)).map_err(|e| e.to_string())?;
    let scene = loaded.scene;
    std::fs::create_dir_all(&a.out).map_err(|e| format!("{}: {e}", a.out.display()))?;
    std::fs::write(a.out.join("sounds.tsv"), sound_list(&scene)).map_err(|e| e.to_string())?;
    let mut r = open_renderer(a.size.0, a.size.1)?;
    let (device, queue) = {
        let gpu = r.gpu();
        (gpu.device.clone(), gpu.queue.clone())
    };
    let mut cs = CutsceneRenderer::new(&device, &queue, r.color_format(), a.assets.clone());
    let times = frame_times(scene.duration_ms(), a.fps);
    for (i, t) in times.iter().enumerate() {
        let state = scene.sample(*t);
        let img = r
            .render_to_image_with(|target| cs.render(target, &scene, &state, None))
            .map_err(|e| format!("render: {e}"))?;
        let path: &Path = &a.out.join(format!("frame_{i:05}.png"));
        image::write_png(path, &img).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(times.len())
}

fn main() -> ExitCode {
    let a = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("scene_frames: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&a) {
        Ok(n) => {
            println!(
                "{n} frames of {}x{} at {} fps in {}",
                a.size.0,
                a.size.1,
                a.fps,
                a.out.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("scene_frames: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    /// WP0.11: `SF_TEST_GPU` steers tests only; this tool asks for the
    /// software adapter without that switch.
    #[test]
    fn the_frame_writer_does_not_follow_sf_test_gpu() {
        let src = include_str!("scene_frames.rs");
        assert!(!src.contains(concat!("GpuOptions::", "software()")));
        assert!(src.contains(concat!("GpuOptions::", "software_only()")));
    }
}
