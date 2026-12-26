//! The maps of the campaign missions with the props that stand on them (WP12.8-1, docs/rules/mission_f1_m01.md).
//!
//! `cargo run -p sf_headless --example gen_campaign_maps -- f1_m01 assets/maps/f1_m01` (or `f1_m02`) writes the map files and
//! `props.ron`. A map is a module with its layout as data; the outlines come from fixed noise (`shape.rs`), in
//! integers, so the files are the same on every machine. The tests include this file and draw the map again.

mod f1_m01;
pub mod f1_m02;
mod shape;

use std::path::PathBuf;

use sf_data::map::Map;

// The tests include this file and use what is re-exported here.
#[allow(unused_imports)]
pub use f1_m01::GAPS;

/// The maps of this generator, by name.
pub const MAPS: [&str; 2] = ["f1_m01", "f1_m02"];

/// The map `name` (one of [`MAPS`]) as it is drawn, and the text of its props file.
pub fn draw(name: &str) -> (Map, String) {
    match name {
        "f1_m01" => {
            let ids = f1_m01::terrain();
            let props = f1_m01::props(&ids);
            (f1_m01::map(ids), f1_m01::render(&props))
        }
        "f1_m02" => {
            let ids = f1_m02::terrain();
            let props = f1_m02::props(&ids);
            (f1_m02::map(ids), f1_m02::render(&props))
        }
        _ => panic!("no map named {name}; the maps are {MAPS:?}"),
    }
}

#[allow(dead_code)]
fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(name), Some(dir)) = (args.next(), args.next().map(PathBuf::from)) else {
        eprintln!("usage: gen_campaign_maps <name> <map_dir>, name one of {MAPS:?}");
        std::process::exit(2);
    };
    if !MAPS.contains(&name.as_str()) {
        eprintln!("no map named {name}; the maps are {MAPS:?}");
        std::process::exit(2);
    }
    let (map, props) = draw(&name);
    map.save(&dir).expect("write the map");
    std::fs::write(dir.join("props.ron"), props).expect("write the props");
    let (w, h) = map.size_in_cells();
    println!("wrote the {w}x{h} cell map {name} to {}", dir.display());
}
