//! The skirmish maps `m3` to `m7` (WP15.1b-1, WP15.1d, docs/rules/maps.md).
//!
//! `cargo run -p sf_headless --example gen_skirmish_maps -- <name> <map_dir>` writes one map, for example
//! `-- m3 assets/maps/m3`; a number after it draws the outlines from another noise seed, to try them. The shared drawing is in `draw.rs`, each map in its own module with its layout as
//! data (`layout`) and its drawing (`paint`). Everything is integer arithmetic, so the files are the same on
//! every machine. The tests include this file and draw each map again.

mod draw;
mod m3;
mod m4;
mod m5;
mod m6;
mod m7;

use std::path::PathBuf;

use sf_data::map::Map;

// The tests include this file and use what is re-exported here.
#[allow(unused_imports)]
pub use draw::{Canvas, Crossing, Disc, Layout, Rect, Rough, Symmetry};

/// The maps of this generator, by name.
pub const MAPS: [&str; 5] = ["m3", "m4", "m5", "m6", "m7"];

type Paint = fn(&mut Canvas, &Layout, u32);

/// The layout of a map, its drawing and the noise seed of the committed files.
fn entry(name: &str) -> (Layout, Paint, u32) {
    match name {
        "m3" => (m3::layout(), m3::paint, m3::SEED),
        "m4" => (m4::layout(), m4::paint, m4::SEED),
        "m5" => (m5::layout(), m5::paint, m5::SEED),
        "m6" => (m6::layout(), m6::paint, m6::SEED),
        "m7" => (m7::layout(), m7::paint, m7::SEED),
        _ => panic!("no map named {name}; the maps are {MAPS:?}"),
    }
}

/// The layout of the map `name` (one of [`MAPS`]).
#[allow(dead_code)]
pub fn layout(name: &str) -> Layout {
    entry(name).0
}

/// The map `name` (one of [`MAPS`]) as it is drawn.
pub fn draw(name: &str) -> Map {
    draw_seeded(name, None)
}

/// The map `name` drawn with another noise seed than its own (for trying outlines).
pub fn draw_seeded(name: &str, seed: Option<u32>) -> Map {
    let (layout, paint, own) = entry(name);
    let mut canvas = Canvas::new(layout.w, layout.h, layout.symmetry);
    paint(&mut canvas, &layout, seed.unwrap_or(own));
    canvas.into_map()
}

#[allow(dead_code)]
fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(name), Some(dir)) = (args.next(), args.next().map(PathBuf::from)) else {
        eprintln!("usage: gen_skirmish_maps <name> <map_dir> [seed], name one of {MAPS:?}");
        std::process::exit(2);
    };
    if !MAPS.contains(&name.as_str()) {
        eprintln!("no map named {name}; the maps are {MAPS:?}");
        std::process::exit(2);
    }
    let seed = args.next().map(|s| s.parse().expect("a number as seed"));
    let map = draw_seeded(&name, seed);
    map.save(&dir).expect("write the map");
    let (w, h) = map.size_in_cells();
    println!("wrote the {w}x{h} cell map {name} to {}", dir.display());
}
