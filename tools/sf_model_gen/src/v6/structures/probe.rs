//! The harness's own test structure (WP11.12l-0): a small plaster house with a tile roof on the barracks footprint,
//! made of kit pieces only. It is not part of the set and has no look to keep; it exists so the state rules, the
//! shared image and the team rules are tested on a real recipe before 11.12l-2 brings the first concept structure.
//! Positions are recipe (numbers here, like the kit demo's test house).

use crate::kit::{Mesh, P, PLAIN};
use crate::v6::kit::architecture::{
    Covering, Hole, Opening, OpeningKind, RoofSpec, WallSpec, chimney, pitched_roof, wall,
};
use crate::v6::props::geo::block;

use super::{Built, Ctx, Faction, Structure};

/// The probe on the barracks record.
pub const PROBE: Structure = Structure {
    faction: Faction::Meridian,
    record: "barracks",
    build,
};

/// The house: length along x, depth along z, set back towards -z so the yard (+z) has room for debris.
const L: i32 = 6600;
const D: i32 = 5200;
const WALL_H: i32 = 3600;
const BACK: i32 = -2600;

/// The roof holes of each wear (none at 0).
fn holes(wear: u8) -> Vec<Hole> {
    let h = |side, x0, x1, r0, r1| Hole {
        side,
        x0,
        x1,
        r0,
        r1,
    };
    match wear {
        0 => Vec::new(),
        1 => vec![h(1, -2200, -600, 0, 4), h(-1, 900, 2300, 3, 7)],
        _ => vec![
            h(1, -3400, -300, 0, 9),
            h(1, 800, 3400, 2, 8),
            h(-1, -3400, 3400, 0, 9),
        ],
    }
}

/// The centre of a hole on the roof (model space) and its radius.
fn scar(roof: &RoofSpec, h: &Hole, rows: i32) -> (P, i32) {
    let t = (h.r0 + h.r1) * 1000 / (2 * rows);
    let (z, y) = roof.at(t);
    let r = ((h.x1 - h.x0) / 2).max((h.r1 - h.r0) * roof.half() / rows / 2);
    ([(h.x0 + h.x1) / 2, WALL_H + y, BACK + h.side * z], r)
}

fn put(m: Mesh, quarters: u8, at: P) -> Mesh {
    m.turned_y(quarters).moved(at)
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let t = k.d("wall.thick");
    let win = |x: i32| Opening {
        kind: OpeningKind::Window,
        x,
        w: k.d("window.w"),
        y: k.d("window.sill"),
        h: k.d("window.h"),
        // The shutters are not hung yet on a scaffolding and blown off by any wear.
        shutters: !cx.bare && cx.wear == 0,
    };
    let side = |len: i32, door: bool| {
        let mut openings: Vec<Opening> = if door {
            vec![win(-2000), win(2000)]
        } else if len > 6000 {
            vec![win(-1600), win(1600)]
        } else {
            vec![win(0)]
        };
        if door {
            openings.push(Opening {
                kind: OpeningKind::Door,
                x: 0,
                w: k.d("door.w"),
                y: 0,
                h: k.d("door.h"),
                shutters: false,
            });
        }
        WallSpec {
            len,
            h: WALL_H,
            thick: t,
            finish: "arch_plaster",
            openings,
        }
    };
    let mut body = Mesh::new();
    body.add(wall(k, lod, &side(L, true)).moved([0, 0, BACK + D / 2 - t / 2]));
    body.add(put(
        wall(k, lod, &side(L, false)),
        2,
        [0, 0, BACK - D / 2 + t / 2],
    ));
    body.add(put(
        wall(k, lod, &side(D - t, false)),
        1,
        [L / 2 - t / 2, 0, BACK],
    ));
    body.add(put(
        wall(k, lod, &side(D - t, false)),
        3,
        [-L / 2 + t / 2, 0, BACK],
    ));
    let mut roof = RoofSpec::reference(k, Covering::Tile);
    roof.len = L + 400;
    roof.span = D;
    roof.holes = holes(cx.wear);
    body.add(pitched_roof(k, lod, &roof).moved([0, WALL_H, BACK]));
    if cx.wear < 2 && !cx.bare {
        body.add(
            chimney(k, lod, k.d("chimney.w"), k.d("chimney.d"), k.d("chimney.h")).moved([
                -1800,
                WALL_H + roof.ridge() - 500,
                BACK,
            ]),
        );
    }
    // Team: boards along the yard (flat, 300 wide, under the panel cap), one by one from the door outwards.
    let team = cx.pal.team();
    let mut cands = Vec::new();
    for (i, z) in [1300, 2500, 3700, 4900].into_iter().enumerate() {
        for (x0, x1) in [(-3400, -200), (200, 3400)] {
            let lift = 10 * i as i32;
            cands.push(block([x0, 0, z], [x1, 30 + lift, z + 300], team, PLAIN));
        }
    }
    let scars = roof
        .holes
        .iter()
        .map(|h| scar(&roof, h, k.d("roof.rows")))
        .collect();
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors: vec![
            // The damage prefix on purpose: the probe is no shipped model and stands for a damaged state's smoke;
            // the shipped chimneys are `fx_chimney_*` (WP11.12l-6).
            (
                "fx_smoke_0".into(),
                [-1800, WALL_H + roof.ridge() + 1500, BACK],
            ),
            ("light_door".into(), [0, 2500, BACK + D / 2 + 200]),
        ],
        scars,
        hearts: Vec::new(),
        roof_level: None,
        volumes: Vec::new(),
        ground: 0,
        standing: Mesh::new(),
        rubble: Vec::new(),
        frames: Vec::new(),
        mount: None,
    }
}
