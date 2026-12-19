//! The reference build of the architecture and prop kit (WP11.12i): [`table`] builds every piece once with the
//! reference size of `model_paint_arch.ron` and counts its triangles per level (pinned by `tests/arch_kit.rs`),
//! [`test_house`] assembles a farmhouse out of pieces, and [`files`] paints three sheets of pieces and the house into
//! GLBs for the render tool (`cargo run -p sf_model_gen -- --kit-demo <dir>`). The demo files are a development aid:
//! they are not part of any set and are not committed. Where a piece sits in the house is recipe, kept as numbers here
//! like the recipes of the vehicle kit; what a piece looks like is the RON file's.

use crate::kit::{Lod, Material, Mesh, Model, Node, at_level};
use crate::v6::props::paint::{self, PaintCfg};

use super::arch_config::ArchConfig;
use super::architecture::{
    Covering, Hole, Opening, OpeningKind, RoofSpec, WallSpec, barn_doors, chimney, door, dormer,
    pitched_roof, timber_frame, wall, window,
};
use super::props::{
    barrel_pile, camo_net, crate_pile, floodlight_pole, lattice_mast, pallet_stack, sandbag_run,
    tarp, telegraph_pole, tent, wire_posts,
};

/// One row of [`table`]: the piece and its triangles at level 0, 1, 2.
pub type TableRow = (&'static str, [usize; 3]);

/// Every piece with its reference holes (a few missing tiles, so the damage path is in the count).
pub fn reference_holes() -> Vec<Hole> {
    vec![
        Hole {
            side: 1,
            x0: 200,
            x1: 1600,
            r0: 2,
            r1: 4,
        },
        Hole {
            side: 1,
            x0: -4000,
            x1: -3100,
            r0: 5,
            r1: 7,
        },
        Hole {
            side: -1,
            x0: 1000,
            x1: 2400,
            r0: 1,
            r1: 3,
        },
    ]
}

/// The reference wall: three windows with shutters, a door.
pub fn reference_wall(k: &ArchConfig) -> WallSpec {
    let (ww, wh) = (k.d("window.w"), k.d("window.h"));
    let win = |x: i32, y: i32, shutters: bool| Opening {
        kind: OpeningKind::Window,
        x,
        w: ww,
        y,
        h: wh,
        shutters,
    };
    WallSpec {
        len: k.d("wall.len"),
        h: k.d("wall.h"),
        thick: k.d("wall.thick"),
        finish: "arch_plaster",
        openings: vec![
            win(-3000, k.d("window.sill"), true),
            Opening {
                kind: OpeningKind::Door,
                x: -500,
                w: k.d("door.w"),
                y: 0,
                h: k.d("door.h"),
                shutters: false,
            },
            win(1800, k.d("window.sill"), true),
            win(-3000, k.d("window.sill") + 1900, true),
            win(1800, k.d("window.sill") + 1900, false),
            win(3400, k.d("window.sill") + 1900, true),
        ],
    }
}

/// One builder per row of the file's `pieces`, at the level being built.
/// A piece's builder.
type Build<'a> = Box<dyn Fn(Lod) -> Mesh + 'a>;

fn pieces(k: &ArchConfig) -> Vec<(&'static str, Build<'_>)> {
    vec![
        (
            "roof_tile",
            Box::new(move |l| {
                let mut s = RoofSpec::reference(k, Covering::Tile);
                s.holes = reference_holes();
                pitched_roof(k, l, &s)
            }),
        ),
        (
            "roof_corrugated",
            Box::new(move |l| {
                let mut s = RoofSpec::reference(k, Covering::Corrugated);
                s.holes = reference_holes();
                pitched_roof(k, l, &s)
            }),
        ),
        (
            "chimney",
            Box::new(move |l| chimney(k, l, k.d("chimney.w"), k.d("chimney.d"), k.d("chimney.h"))),
        ),
        (
            "dormer",
            Box::new(move |l| dormer(k, l, k.d("dormer.w"), k.d("dormer.h"), k.d("dormer.depth"))),
        ),
        (
            "window",
            Box::new(move |l| window(k, l, k.d("window.w"), k.d("window.h"), true)),
        ),
        (
            "door",
            Box::new(move |l| door(k, l, k.d("door.w"), k.d("door.h"))),
        ),
        ("wall", Box::new(move |l| wall(k, l, &reference_wall(k)))),
        (
            "barn_doors",
            Box::new(move |l| barn_doors(k, l, k.d("barn.w"), k.d("barn.h"))),
        ),
        (
            "timber_frame",
            Box::new(move |l| {
                timber_frame(k, l, k.d("frame.len"), k.d("frame.h"), k.d("frame.bays"))
            }),
        ),
        (
            "sandbag_run",
            Box::new(move |l| sandbag_run(k, l, k.d("sandbag.run"), k.d("sandbag.courses"))),
        ),
        (
            "camo_net",
            Box::new(move |l| camo_net(k, l, k.d("net.w"), k.d("net.d"), k.d("net.h"))),
        ),
        (
            "tent",
            Box::new(move |l| tent(k, l, k.d("tent.len"), k.d("tent.w"), k.d("tent.h"))),
        ),
        (
            "tarp",
            Box::new(move |l| {
                tarp(
                    k,
                    l,
                    k.d("tarp.w"),
                    k.d("tarp.d"),
                    k.d("tarp.hi"),
                    k.d("tarp.lo"),
                )
            }),
        ),
        (
            "wire_posts",
            Box::new(move |l| wire_posts(k, l, k.d("wire.posts"), k.d("wire.span"), k.d("wire.h"))),
        ),
        ("crate_pile", Box::new(move |l| crate_pile(k, l))),
        ("pallet_stack", Box::new(move |l| pallet_stack(k, l))),
        ("barrel_pile", Box::new(move |l| barrel_pile(k, l))),
        (
            "floodlight_pole",
            Box::new(move |l| floodlight_pole(k, l, k.d("flood.h"))),
        ),
        (
            "lattice_mast",
            Box::new(move |l| lattice_mast(k, l, k.d("mast.h"))),
        ),
        (
            "telegraph_pole",
            Box::new(move |l| telegraph_pole(k, l, k.d("pole.h"))),
        ),
    ]
}

/// The name of every piece, in the order of the table.
pub fn piece_names(k: &ArchConfig) -> Vec<&'static str> {
    pieces(k).into_iter().map(|(n, _)| n).collect()
}

/// A piece by name at a level.
///
/// # Panics
/// When the kit has no piece of that name.
pub fn piece(k: &ArchConfig, name: &str, lod: Lod) -> Mesh {
    let (_, f) = pieces(k)
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no piece `{name}`"));
    at_level(lod, || f(lod))
}

/// Every piece built once with its reference size, and the assembled test house: the triangles per level.
pub fn table(k: &ArchConfig) -> Vec<TableRow> {
    let mut rows: Vec<TableRow> = pieces(k)
        .into_iter()
        .map(|(name, f)| {
            let mut n = [0usize; 3];
            for lod in Lod::ALL {
                n[usize::from(lod.0)] = at_level(lod, || f(lod)).len();
            }
            (name, n)
        })
        .collect();
    let mut h = [0usize; 3];
    for lod in Lod::ALL {
        h[usize::from(lod.0)] = test_house(k, lod).len();
    }
    rows.push(("test_house", h));
    rows
}

/// A mesh turned `quarters` quarter turns about y, then moved.
fn put(m: Mesh, quarters: u8, at: [i32; 3]) -> Mesh {
    m.turned_y(quarters).moved(at)
}

/// A farmhouse of kit pieces: four plaster walls with windows, shutters and a door, a tile roof with holes, a chimney,
/// two dormers, a tarp awning on the right with crates, pallets and drums under it, a sandbag run before the door, wire
/// posts, a floodlight pole and a telegraph pole.
pub fn test_house(k: &ArchConfig, lod: Lod) -> Mesh {
    let mut m = Mesh::new();
    let (l, d) = (9000, 6000);
    let (wall_h, t) = (4400, k.d("wall.thick"));
    let front = {
        let mut s = reference_wall(k);
        s.h = wall_h;
        s.len = l;
        s
    };
    let back = WallSpec {
        openings: front
            .openings
            .iter()
            .filter(|o| o.kind == OpeningKind::Window)
            .map(|o| Opening {
                shutters: false,
                ..*o
            })
            .collect(),
        ..front.clone()
    };
    let end = WallSpec {
        len: d - t,
        h: wall_h,
        thick: t,
        finish: "arch_plaster",
        openings: vec![Opening {
            kind: OpeningKind::Window,
            x: 0,
            w: k.d("window.w"),
            y: k.d("window.sill") + 1900,
            h: k.d("window.h"),
            shutters: true,
        }],
    };
    m.add(wall(k, lod, &front).moved([0, 0, d / 2 - t / 2]));
    m.add(put(wall(k, lod, &back), 2, [0, 0, -d / 2 + t / 2]));
    m.add(put(wall(k, lod, &end), 1, [l / 2 - t / 2, 0, 0]));
    m.add(put(wall(k, lod, &end), 3, [-l / 2 + t / 2, 0, 0]));
    // The roof, its plate at the top of the walls.
    let mut roof = RoofSpec::reference(k, Covering::Tile);
    roof.len = l + 400;
    roof.span = d;
    roof.holes = reference_holes();
    m.add(pitched_roof(k, lod, &roof).moved([0, wall_h, 0]));
    // A chimney through the ridge, two dormers on the front slope.
    m.add(
        chimney(k, lod, k.d("chimney.w"), k.d("chimney.d"), k.d("chimney.h")).moved([
            -2600,
            wall_h + roof.ridge() - 500,
            0,
        ]),
    );
    let (zs, ys) = roof.at(560);
    for x in [-2400, 1600] {
        m.add(
            dormer(
                k,
                lod,
                k.d("dormer.w"),
                k.d("dormer.h"),
                k.d("dormer.depth"),
            )
            .moved([x, wall_h + ys - 120, zs]),
        );
    }
    // The yard.
    m.add(
        tarp(
            k,
            lod,
            k.d("tarp.w"),
            k.d("tarp.d"),
            k.d("tarp.hi"),
            k.d("tarp.lo"),
        )
        .moved([l / 2 + 3000, 0, 400]),
    );
    // Small things (crates, pallets, drums, wire) are left out of the far level.
    if lod.0 <= 1 {
        m.add(crate_pile(k, lod).moved([l / 2 + 3000, 0, -200]));
        m.add(put(pallet_stack(k, lod), 0, [l / 2 + 4400, 0, 900]));
        m.add(barrel_pile(k, lod).moved([l / 2 + 1700, 0, 1200]));
    }
    m.add(
        sandbag_run(k, lod, k.d("sandbag.run"), k.d("sandbag.courses")).moved([
            -500,
            0,
            d / 2 + 1600,
        ]),
    );
    if lod.0 <= 1 {
        m.add(put(
            wire_posts(k, lod, k.d("wire.posts"), k.d("wire.span"), k.d("wire.h")),
            0,
            [-3200, 0, d / 2 + 3600],
        ));
    }
    m.add(floodlight_pole(k, lod, k.d("flood.h")).moved([-l / 2 - 1800, 0, d / 2 + 1000]));
    m.add(telegraph_pole(k, lod, k.d("pole.h")).moved([-l / 2 - 3200, 0, -1500]));
    m
}

/// Lay pieces out in rows along x with a gap between them: `(name, mesh)` to nodes. The pieces are turned a quarter so
/// their fronts (`+z`) face `+x`, the way the render tool's camera looks at a model.
fn layout(parts: Vec<(&str, Mesh)>, row_len: i32, gap: i32) -> Vec<Node> {
    let mut nodes = Vec::new();
    // Turned pieces run along z: advance along z, start a new row (stepped along x) when the row is full.
    let (mut z, mut x, mut row_w) = (0, 0, 0);
    for (name, mesh) in parts {
        let bound = |axis: usize| {
            let lo = mesh
                .tris
                .iter()
                .flat_map(|t| t.v.iter().map(|v| v[axis]))
                .min()
                .unwrap_or(0);
            let hi = mesh
                .tris
                .iter()
                .flat_map(|t| t.v.iter().map(|v| v[axis]))
                .max()
                .unwrap_or(0);
            (lo, hi)
        };
        let (x0, x1) = bound(0);
        let (z0, z1) = bound(2);
        if z > 0 && z + (z1 - z0) > row_len {
            z = 0;
            x += row_w + gap;
            row_w = 0;
        }
        nodes.push(Node::part(name, [x - x0, 0, z - z0], mesh));
        z += z1 - z0 + gap;
        row_w = row_w.max(x1 - x0);
    }
    nodes
}

fn materials(k: &ArchConfig) -> Vec<Material> {
    k.materials
        .iter()
        .map(|m| Material {
            name: m.name.clone(),
            srgb: m.srgb,
        })
        .collect()
}

/// A model of a set of pieces, laid out in rows.
fn sheet(k: &ArchConfig, stem: &str, names: &[&str], row_len: i32) -> Model {
    Model::new(stem, materials(k), |lod| {
        layout(
            names
                .iter()
                .map(|n| (*n, piece(k, n, lod).turned_y(1)))
                .collect(),
            row_len,
            1200,
        )
    })
}

/// The demo models, unpainted: three sheets of pieces and the test house.
pub fn demo_models(k: &ArchConfig) -> Vec<Model> {
    vec![
        sheet(
            k,
            "kit_sheet_roofs",
            &["roof_tile", "roof_corrugated", "chimney", "dormer"],
            24000,
        ),
        sheet(
            k,
            "kit_sheet_walls",
            &["wall", "timber_frame", "barn_doors", "window", "door"],
            24000,
        ),
        sheet(
            k,
            "kit_sheet_props",
            &[
                "sandbag_run",
                "camo_net",
                "tent",
                "tarp",
                "wire_posts",
                "crate_pile",
                "pallet_stack",
                "barrel_pile",
            ],
            20000,
        ),
        sheet(
            k,
            "kit_sheet_poles",
            &["floodlight_pole", "lattice_mast", "telegraph_pole"],
            12000,
        ),
        Model::new("kit_test_house", materials(k), |lod| {
            vec![Node::part(
                "body",
                [0, 0, 0],
                test_house(k, lod).turned_y(1),
            )]
        }),
    ]
}

/// The demo files `(name, GLB bytes)`, painted with the props painter and the kit's layers.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let k = ArchConfig::shipped();
    let mut cfg = PaintCfg::shipped();
    cfg.sides.side = k.d("demo.side") as u32;
    cfg.sides.rows.clear();
    demo_models(&k)
        .iter()
        .map(|m| (format!("{}.glb", m.stem), paint::paint(m, &cfg).glb))
        .collect()
}
