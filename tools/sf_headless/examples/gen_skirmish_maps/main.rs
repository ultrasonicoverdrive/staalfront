//! The skirmish maps `m3`, `m4` and `m5` (WP15.1b-1, docs/rules/maps.md).
//!
//! `cargo run -p sf_headless --example gen_skirmish_maps -- <name> <map_dir>` writes one map, for example
//! `-- m3 assets/maps/m3`. The shared drawing is in `draw.rs`, each map in its own module with its layout as
//! data (`layout`) and its drawing (`paint`). Everything is integer arithmetic, so the files are the same on
//! every machine. The tests include this file and draw each map again.

mod draw;
mod m3;
mod m4;
mod m5;

use std::path::PathBuf;

use sf_data::map::Map;

// The tests include this file and use what is re-exported here.
#[allow(unused_imports)]
pub use draw::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

/// The maps of this generator, by name.
pub const MAPS: [&str; 3] = ["m3", "m4", "m5"];

type Paint = fn(&mut Canvas, &Layout);

fn entry(name: &str) -> (Layout, Paint) {
    match name {
        "m3" => (m3::layout(), m3::paint),
        "m4" => (m4::layout(), m4::paint),
        "m5" => (m5::layout(), m5::paint),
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
    let (layout, paint) = entry(name);
    let mut canvas = Canvas::new(layout.w, layout.h, layout.symmetry);
    paint(&mut canvas, &layout);
    canvas.into_map()
}

#[allow(dead_code)]
fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(name), Some(dir)) = (args.next(), args.next().map(PathBuf::from)) else {
        eprintln!("usage: gen_skirmish_maps <name> <map_dir>, name one of {MAPS:?}");
        std::process::exit(2);
    };
    if !MAPS.contains(&name.as_str()) {
        eprintln!("no map named {name}; the maps are {MAPS:?}");
        std::process::exit(2);
    }
    let map = draw(&name);
    map.save(&dir).expect("write the map");
    let (w, h) = map.size_in_cells();
    println!("wrote the {w}x{h} cell map {name} to {}", dir.display());
}
