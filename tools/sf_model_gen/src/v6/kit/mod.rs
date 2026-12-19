//! The vehicle kit of set v6 (WP11.12h): pieces a vehicle recipe is made of, in three families. Every piece is
//! one function of the [`VehicleConfig`] (the numbers of `assets/design/model_paint_vehicle.ron`) and a [`Lod`],
//! returns a [`Mesh`] in its own frame, and is built in the levels its row of the table says
//! ([`PieceRule::last_level`]); a level that does not have it gets an empty mesh.
//!
//! * [`running_gear`]: road wheel, sprocket, idler, return roller, track run with shoes, tyre tread.
//! * [`plates`]: armour plates with bevels, cut and sloped plates, skirt panels, the cast turret and mantlet, the
//!   muzzle brake, headlights, the engine grille.
//! * [`stowage`]: crates, jerrycans, drums, bedrolls, tarps, spare links, tools, the pintle machine gun, antennas,
//!   the dish, smoke dischargers, exhausts, the commander's cupola.
//!
//! Rivets, weld beads and track links are not geometry: the painter lays them on (`paint::config::VehicleLayers`).

pub mod arch_config;
pub mod arch_demo;
pub mod arch_paint;
pub mod architecture;
pub mod config;
pub mod plates;
pub mod props;
pub mod running_gear;
pub mod stowage;

pub use config::{PieceRule, VehicleConfig};

use crate::kit::{Lod, Mat, Mesh, P, chamfer_rect, loft};

/// A plain box of 12 triangles whatever its size and level (the kit's `closed_box` bevels a big box at
/// level 0 and costs four times as many triangles).
pub fn plain_box(lo: P, hi: P, mat: Mat) -> Mesh {
    let r = chamfer_rect((hi[0] - lo[0]) / 2, (hi[2] - lo[2]) / 2, 0);
    loft(
        &[(r.clone(), lo[1]), (r, hi[1])],
        &[mat],
        Some(mat),
        Some(mat),
    )
    .moved([lo[0] + (hi[0] - lo[0]) / 2, 0, lo[2] + (hi[2] - lo[2]) / 2])
}

/// One row of the level table of [`table`]: a piece's name and its triangles at level 0, 1 and 2.
pub type TableRow = (&'static str, [usize; 3]);

/// A piece built at the level being built (one row of [`table`]).
type Builder<'a> = Box<dyn Fn() -> Mesh + 'a>;

/// Every piece of the kit built once with its reference parameters, in the order of the file's table:
/// the triangles at each level. The test pins it; a piece that grows shows here first.
pub fn table(k: &VehicleConfig) -> Vec<TableRow> {
    use crate::kit::at_level;
    let rows: Vec<(&'static str, Builder)> = vec![
        (
            "road_wheel",
            Box::new(|| running_gear::road_wheel(k, building())),
        ),
        (
            "sprocket",
            Box::new(|| running_gear::sprocket(k, building())),
        ),
        ("idler", Box::new(|| running_gear::idler(k, building()))),
        (
            "return_roller",
            Box::new(|| running_gear::return_roller(k, building())),
        ),
        (
            "track_run",
            Box::new(|| {
                running_gear::track_run(k, building(), &running_gear::TrackLayout::reference(k))
            }),
        ),
        (
            "track_shoe",
            Box::new(|| {
                running_gear::track_shoes(k, building(), &running_gear::TrackLayout::reference(k))
            }),
        ),
        (
            "tyre_tread",
            Box::new(|| running_gear::tyre_tread(k, building(), 400, 200)),
        ),
        (
            "armour_plate",
            Box::new(|| {
                plates::armour_plate(
                    k,
                    building(),
                    [0, 0, 0],
                    [1200, 80, 800],
                    crate::palette::slot::PAINT,
                )
            }),
        ),
        (
            "cut_plate",
            Box::new(|| {
                plates::cut_plate(
                    k,
                    building(),
                    [0, 0, 0],
                    [1200, 60, 800],
                    200,
                    crate::palette::slot::PAINT2,
                )
            }),
        ),
        (
            "sloped_plate",
            Box::new(|| {
                plates::sloped_plate(
                    k,
                    building(),
                    [0, 0, 0],
                    [900, 300, 1400],
                    crate::palette::slot::PAINT,
                )
            }),
        ),
        (
            "skirt_panel",
            Box::new(|| {
                plates::skirt_panel(
                    k,
                    building(),
                    [0, 0, 0],
                    [650, 540, 50],
                    crate::palette::slot::PAINT2,
                )
            }),
        ),
        (
            "cast_turret",
            Box::new(|| plates::cast_turret(k, building(), crate::units::Style::Round)),
        ),
        (
            "mantlet",
            Box::new(|| plates::mantlet(k, building(), crate::units::Style::Round)),
        ),
        (
            "muzzle_brake",
            Box::new(|| plates::muzzle_brake(k, building(), 160, 300)),
        ),
        (
            "headlight",
            Box::new(|| plates::headlight(k, building(), [0, 0, 0])),
        ),
        (
            "grille",
            Box::new(|| plates::grille(k, building(), [0, 0, 0], (1100, 700), 5)),
        ),
        (
            "crate",
            Box::new(|| stowage::crate_box(k, building(), [0, 0, 0])),
        ),
        (
            "jerrycan",
            Box::new(|| stowage::jerrycan(k, building(), [0, 0, 0])),
        ),
        (
            "bedroll",
            Box::new(|| stowage::bedroll(k, building(), [0, 0, 0])),
        ),
        ("drum", Box::new(|| stowage::drum(k, building(), [0, 0, 0]))),
        (
            "tarp",
            Box::new(|| stowage::tarp(k, building(), [0, 0, 0], (900, 500))),
        ),
        (
            "spare_links",
            Box::new(|| stowage::spare_links(k, building(), [0, 0, 0], 4)),
        ),
        ("tool", Box::new(|| stowage::tool(k, building(), [0, 0, 0]))),
        (
            "pintle_mg",
            Box::new(|| stowage::pintle_mg(k, building(), [0, 0, 0])),
        ),
        (
            "antenna",
            Box::new(|| stowage::antenna(k, building(), [0, 0, 0], 600)),
        ),
        ("dish", Box::new(|| stowage::dish(k, building(), [0, 0, 0]))),
        (
            "smoke_discharger",
            Box::new(|| stowage::smoke_dischargers(k, building(), [0, 0, 0], 3)),
        ),
        (
            "exhaust",
            Box::new(|| stowage::exhaust(k, building(), [0, 0, 0], 500)),
        ),
        (
            "cupola",
            Box::new(|| stowage::cupola(k, building(), [0, 0, 0])),
        ),
    ];
    rows.into_iter()
        .map(|(name, f)| {
            let mut n = [0usize; 3];
            for lod in Lod::ALL {
                n[usize::from(lod.0)] = at_level(lod, &f).len();
            }
            (name, n)
        })
        .collect()
}

/// The level being built right now (a table row builds each level through [`crate::kit::at_level`]).
fn building() -> Lod {
    crate::kit::building_lod()
}
