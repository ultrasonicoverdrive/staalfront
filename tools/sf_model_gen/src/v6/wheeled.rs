//! The wheeled vehicles of set v6 (WP11.12k), built from the vehicle kit (`v6/kit`) after the concept art: the
//! Meridian light transport (a six-wheeled armoured open-top carrier), the amphibious transport (a boat hull on six
//! wheels), both repair trucks (a crane on the bed), the Veyran transport truck (an armoured box on six wheels) and
//! the neutral supply truck (a stake-body lorry). Meridian is a sand with light blotches under rounded plates,
//! Veyran a light steel under flat facets, the neutral truck keeps its grey cab and brown boards.
//!
//! Like the tanks of WP11.12j every one has tinted glass windows, tyres with the kit's tread ribs, the brown of the
//! stowage, thin worn team stripes (no panel over 1.2 m, G-C1) and the node tree of its set v5 twin (`hull` >
//! `turret` > `barrel`, both empty joints). The recipes say where a piece sits; the tyres, the axles, the layout
//! numbers and the stripes are in `assets/design/model_paint_vehicle.ron` (`hulls`, by stem). Written from
//! `assets/design/sheets/<stem>.ron`, read off the concept images; `tests/design_sheets.rs` holds each model to its
//! sheet.

use super::kit::config::HullLook;
use super::kit::running_gear as gear;
use super::kit::{VehicleConfig, plain_box, plates, stowage};
use super::tracked::{self, front_grille, lod_stripes, window_z};
use crate::kit::{
    Lod, Mat, Mesh, Model, Node, P, RECESS, chamfer_rect, extrude_z1, frame, hatch, lathe, lathe_x,
    lathe_z, loft, railing, shifted,
};
use crate::models::{both_sides, team_strip};
use crate::palette::{Palette, slot::*};
use crate::units::{Style, ring};

/// The tone of burnt-out glass: dark enough that the wreck's paint draws it as a hole (`burnt.hole_tone`).
const BURNT_OUT: u16 = 90;

/// The five kinds this module builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    LightTransport,
    AmphibiousTransport,
    RepairTruck,
    TransportTruck,
    SupplyTruck,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::LightTransport,
        Kind::AmphibiousTransport,
        Kind::RepairTruck,
        Kind::TransportTruck,
        Kind::SupplyTruck,
    ];

    /// The role in the file stem (`<faction>_<role>`).
    pub fn role(self) -> &'static str {
        match self {
            Kind::LightTransport => "light_transport",
            Kind::AmphibiousTransport => "amphibious_transport",
            Kind::RepairTruck => "repair_truck",
            Kind::TransportTruck => "transport_truck",
            Kind::SupplyTruck => "supply_truck",
        }
    }
}

/// The six stems.
pub const STEMS: [&str; 6] = [
    "meridian_light_transport",
    "meridian_amphibious_transport",
    "meridian_repair_truck",
    "veyran_repair_truck",
    "veyran_transport_truck",
    "neutral_supply_truck",
];

/// The kind, the faction and the style of a stem of [`STEMS`], `None` for any other model. The neutral truck is
/// rounded; it has no player colour.
pub fn parts_of(stem: &str) -> Option<(Kind, &'static str, Style)> {
    if !STEMS.contains(&stem) {
        return None;
    }
    let (faction, role) = stem.split_once('_')?;
    let (faction, style) = match faction {
        "meridian" => ("meridian", Style::Round),
        "veyran" => ("veyran", Style::Angular),
        "neutral" => ("neutral", Style::Round),
        _ => return None,
    };
    Kind::ALL
        .into_iter()
        .find(|k| k.role() == role)
        .map(|k| (k, faction, style))
}

/// The model of a stem of [`STEMS`].
///
/// # Panics
/// For any other stem.
pub fn model(stem: &str) -> Model {
    let (kind, faction, style) = parts_of(stem).unwrap_or_else(|| panic!("{stem} is not wheeled"));
    let k = VehicleConfig::shipped();
    let pal = Palette::shipped();
    let look = k.hull(stem).clone();
    // The neutral truck has no seventh material: its wood is the accent (a brown), see `wood`.
    let mats = if faction == "neutral" {
        pal.materials(faction)
    } else {
        pal.materials_with_stowage(faction)
    };
    Model::new(stem, mats, |lod| {
        let mut b = Builder {
            k: &k,
            look: &look,
            style,
            neutral: faction == "neutral",
            lod,
            dead: false,
        };
        let hull = match kind {
            Kind::LightTransport => b.light_transport(),
            Kind::AmphibiousTransport => b.amphibious_transport(),
            Kind::RepairTruck => b.repair_truck(),
            Kind::TransportTruck => b.transport_truck(),
            Kind::SupplyTruck => b.supply_truck(),
        };
        let deck = match kind {
            Kind::AmphibiousTransport => 1580,
            _ => 1000,
        };
        let turret = Node::empty("turret", [0, deck, 0]).child(Node::empty("barrel", [0, 0, 0]));
        vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
    })
}

/// The painted vehicle: the model painted with the shipped painter config and the kit's vehicle layers.
pub fn vehicle(stem: &str) -> crate::Vehicle {
    let kit = VehicleConfig::shipped();
    let model = model(stem);
    let cfg = crate::paint::Config::shipped()
        .for_model(&model.stem)
        .with_vehicle_look(&model.stem, kit.paint);
    let painted = crate::paint::paint_named(&model, &cfg, &model.stem);
    crate::Vehicle { model, painted }
}

/// One model being built at one level.
pub(super) struct Builder<'a> {
    pub k: &'a VehicleConfig,
    pub look: &'a HullLook,
    pub style: Style,
    /// The neutral truck: wood is the accent slot, glass a dark paint.
    pub neutral: bool,
    pub lod: Lod,
    /// The wreck of the vehicle (`v6/wreck/wheeled.rs`): no tyres, black windows, no loose gear, the crane fallen.
    pub dead: bool,
}

type Rings = Vec<(Vec<[i32; 2]>, i32)>;

impl Builder<'_> {
    pub(super) fn c(&self, v: i32) -> i32 {
        self.lod.bevel(v)
    }

    /// A loft of the rings given: in the far level only the first and the last ring and one material.
    pub(super) fn lofted(&self, rings: Rings, bands: &[Mat], top: Option<Mat>) -> Mesh {
        if self.lod.has(1) {
            loft(&rings, bands, top, None)
        } else {
            let last = rings.len() - 1;
            loft(
                &[rings[0].clone(), rings[last].clone()],
                &[bands[0]],
                top,
                None,
            )
        }
    }

    /// A ring of the style: a rounded rectangle for Meridian and the neutral truck, a wedge for Veyran, from `-back`
    /// to `front` along `X`.
    pub(super) fn ring(&self, back: i32, front: i32, hz: i32, c: i32) -> Vec<[i32; 2]> {
        ring(self.style, back, front, hz, self.c(c))
    }

    /// A crowned truck hood from the cab's front to `front`: the lower body out to `hz` over the wheels, then a crown
    /// that rounds in over the last 140 mm to `top_hz` at `top` (Meridian and the neutral truck rounded, Veyran in
    /// facets), its nose pulled back as it rises. The far level keeps the foot and the top.
    pub(super) fn crowned_hood(
        &self,
        cab_front: i32,
        front: i32,
        hz: i32,
        top_hz: i32,
        top: i32,
    ) -> Mesh {
        let deck = 1000;
        if self.style == Style::Round {
            // Rounded: the body up to the fenders' line, then a half-round crown along the hood whose front is a
            // rounded nose.
            let shoulder = top - top_hz / 2;
            let rings: Rings = vec![
                (self.ring(-cab_front, front - 60, hz - 80, 220), 800),
                (self.ring(-cab_front, front, hz, 240), deck + 100),
                (self.ring(-cab_front, front - 40, hz - 40, 280), shoulder),
            ];
            let mut m = self.lofted(rings, &[PAINT, PAINT], Some(PAINT));
            let r = top_hz;
            m.add(
                lathe_x(
                    &[(r, 0), (r, front - 140 - cab_front)],
                    self.lod.segs(16),
                    &[PAINT],
                    Some(PAINT),
                    None,
                )
                .moved([cab_front, top - r, 0]),
            );
            return m;
        }
        let rings: Rings = vec![
            (self.ring(-cab_front, front - 60, hz - 80, 220), 800),
            (self.ring(-cab_front, front, hz, 240), deck + 100),
            (
                self.ring(-cab_front, front - 110, (hz + top_hz) / 2 + 40, 300),
                top - 140,
            ),
            (self.ring(-cab_front, front - 260, top_hz, 360), top),
        ];
        self.lofted(rings, &[PAINT, PAINT, PAINT], Some(PAINT))
    }

    /// A glass slab of the style (`pts` in the `XY` plane across `z0..z1`).
    pub(super) fn glass(&self, pts: &[[i32; 2]], z0: i32, z1: i32) -> Mesh {
        let style = if self.neutral {
            Style::Angular
        } else {
            self.style
        };
        let m = extrude_z1(
            pts,
            z0,
            z1,
            if style == Style::Round { ACCENT } else { PAINT },
        );
        if self.dead {
            m.toned(BURNT_OUT)
        } else if style == Style::Round {
            m
        } else {
            m.toned(520)
        }
    }

    /// A sloped pane in a front that leans back: between heights `y0` and `y1` it follows the line from `(xa, ya)` to
    /// `(xb, yb)`, 22 mm thick, across `z0..z1`. Levels 0 and 1; level 0 adds its frame.
    pub(super) fn slope_pane(
        &self,
        line: ((i32, i32), (i32, i32)),
        y: (i32, i32),
        z: (i32, i32),
    ) -> Mesh {
        let ((xa, ya), (xb, yb)) = line;
        let at = |y: i32| xa + (xb - xa) * (y - ya) / (yb - ya);
        let mut m = Mesh::new();
        if !self.lod.has(1) {
            return m;
        }
        m.add(self.glass(
            &[
                [at(y.0) + 6, y.0],
                [at(y.0) + 24, y.0],
                [at(y.1) + 24, y.1],
                [at(y.1) + 6, y.1],
            ],
            z.0,
            z.1,
        ));
        if self.lod.has(0) {
            m.add(extrude_z1(
                &[
                    [at(y.0 - 40), y.0 - 40],
                    [at(y.0 - 40) + 10, y.0 - 40],
                    [at(y.1 + 40) + 10, y.1 + 40],
                    [at(y.1 + 40), y.1 + 40],
                ],
                z.0 - 40,
                z.1 + 40,
                METAL,
            ));
        }
        m
    }

    /// A window across a side wall at `z` (the right wall; mirror it): the style's glass in its frame.
    pub(super) fn side_window(&self, z: i32, x: (i32, i32), y: (i32, i32)) -> Mesh {
        let m = window_z(
            if self.neutral {
                Style::Angular
            } else {
                self.style
            },
            self.lod,
            z,
            x,
            y,
        );
        if self.dead { m.toned(BURNT_OUT) } else { m }
    }

    /// The tyres on the right side (mirror them): the kit's tread on a rubber tyre with a flat metal face and a hub
    /// boss. Level 0: sixteen corners and the tread; level 1: eight corners; level 2: four.
    pub(super) fn tyres(&self, xs: &[i32]) -> Mesh {
        let (r, w) = self.look.tyre;
        let z_in = self.look.z_out - w;
        let lod = self.lod;
        let mut m = Mesh::new();
        if self.dead {
            return m;
        }
        for &x in xs {
            let mut t = if lod.has(0) {
                lathe_z(
                    &[(r, 0), (r, w), (r * 3 / 4, w)],
                    16,
                    &[RUBBER, RUBBER],
                    Some(METAL),
                    None,
                )
            } else {
                lathe_z(
                    &[(r, 0), (r, w)],
                    lod.segs(16),
                    &[RUBBER],
                    Some(METAL),
                    None,
                )
            };
            if lod.has(0) {
                t.add(gear::tyre_tread(self.k, lod, r, w));
                t.add(
                    lathe_z(&[(r / 3, 0), (r / 3, 36)], 8, &[METAL], Some(METAL), None)
                        .toned(RECESS)
                        .moved([0, 0, w]),
                );
            }
            m.add(t.moved([x, r, z_in]));
        }
        m
    }

    /// The whip antenna of the kit, and in the far level (where the kit drops it) a thin box of the same height, so the
    /// bounds of level 2 stay near those of level 0 (the checker's `lod-size` rule).
    pub(super) fn whip(&self, at: [i32; 3], height: i32) -> Mesh {
        if self.dead {
            return Mesh::new();
        }
        if self.lod.has(1) {
            return stowage::antenna(self.k, self.lod, at, height);
        }
        let r = self.k.stowage.antenna_mm.max(30);
        plain_box(
            [at[0] - r, at[1], at[2] - r],
            [at[0] + r, at[1] + height, at[2] + r],
            METAL,
        )
    }

    /// Mud flaps and fenders over the tyres of the right side: a plate over each, `lift` above the tyre top.
    pub(super) fn fenders(&self, xs: &[i32], lift: i32) -> Mesh {
        let (r, w) = self.look.tyre;
        let z_out = self.look.z_out;
        let mut m = Mesh::new();
        if !self.lod.has(1) {
            // The far level has no fenders: the tyres' cylinders and the body tell the shape.
            return m;
        }
        for &x in xs {
            m.add(plain_box(
                [x - r - 90, 2 * r + lift, z_out - w - 30],
                [x + r + 90, 2 * r + lift + 50, z_out + 70],
                PAINT,
            ));
            if self.lod.has(1) {
                // The lip down the outer edge.
                m.add(plain_box(
                    [x - r - 90, 2 * r + lift - 90, z_out + 20],
                    [x + r + 90, 2 * r + lift, z_out + 70],
                    PAINT,
                ));
            }
        }
        m
    }

    /// A front bumper bar of `half` half width with two tow rings, in metal, at `x`.
    pub(super) fn bumper(&self, x: i32, y: i32, half: i32) -> Mesh {
        let mut m = plain_box([x, y, -half], [x + 140, y + 200, half], METAL);
        if self.lod.has(0) {
            m.add(plain_box(
                [x + 140, y + 30, -half],
                [x + 156, y + 170, half],
                PAINT2,
            ));
            for z in [-half * 2 / 3, half * 2 / 3] {
                m.add(plain_box(
                    [x - 20, y + 40, z - 40],
                    [x + 20, y + 140, z + 40],
                    METAL,
                ));
            }
        }
        m
    }

    /// A mirror: a stalk with a small box.
    pub(super) fn mirror(&self, x: i32, y: i32, z: i32) -> Mesh {
        let mut m = Mesh::new();
        if !self.lod.has(0) || self.dead {
            return m;
        }
        m.add(plain_box([x - 20, y, z], [x + 20, y + 300, z + 20], METAL));
        m.add(plain_box(
            [x - 40, y + 300, z - 20],
            [x + 20, y + 500, z + 40],
            METAL,
        ));
        m
    }

    /// An amber warning lamp on a roof.
    pub(super) fn lamp(&self, at: P) -> Mesh {
        let mut m = Mesh::new();
        if self.lod.has(0) && !self.dead {
            m.add(lathe(&[(60, 0), (60, 90)], 8, &[ACCENT], Some(ACCENT), None).moved(at));
        }
        m
    }

    /// Rear lights and a tow hook on a tail at `x` (facing back).
    pub(super) fn tail(&self, x: i32, y: i32, hz: i32) -> Mesh {
        let mut m = Mesh::new();
        if !self.lod.has(0) {
            return m;
        }
        for z in [-hz, hz - 100] {
            m.add(plain_box([x - 20, y, z], [x, y + 120, z + 100], ACCENT));
        }
        m.add(plain_box([x - 60, y - 80, -50], [x, y + 40, 50], METAL));
        m
    }

    /// Team stripes across a flat top: `(x0, x1)` bands at height `y` across `half` (the stripes of the look).
    pub(super) fn bands(&self, stripes: &[(i32, i32)], y: i32, half: i32) -> Mesh {
        let mut m = Mesh::new();
        for (x0, x1) in lod_stripes(stripes, self.lod) {
            m.add(team_strip([x0, y, -half], [x1, y + 16, half], self.lod));
        }
        m
    }

    /// A diagonal band on a side wall (the right one, mirror it): `(x0, width, slant)` between `y.0` and `y.1`,
    /// on the plane `z`, 12 mm proud. Levels 0 and 1.
    pub(super) fn side_band(&self, band: (i32, i32, i32), y: (i32, i32), z: i32) -> Mesh {
        tracked::side_band(self.lod, band, y, z)
    }

    /// A wooden crate (the neutral truck's cargo) or an ammunition crate (the kit's) at `at`.
    pub(super) fn crate_box(&self, at: P) -> Mesh {
        if self.dead {
            Mesh::new()
        } else if self.neutral {
            let (x, y, z) = self.k.stowage.crate_box;
            let mut m = plain_box(at, [at[0] + x, at[1] + y, at[2] + z], ACCENT);
            if self.lod.has(0) {
                // Slats on the lid and a cross brace on the front.
                for i in 0..4 {
                    let zz = at[2] + 60 + i * (z - 120) / 4;
                    m.add(plain_box(
                        [at[0] + 20, at[1] + y, zz],
                        [at[0] + x - 20, at[1] + y + 14, zz + 40],
                        PAINT2,
                    ));
                }
            }
            m
        } else {
            stowage::crate_box(self.k, self.lod, at)
        }
    }

    /// A tarp of the model's wood/stowage colour (the kit's tarp is stowage brown; the neutral truck's is accent).
    pub(super) fn tarp(&self, at: P, size: (i32, i32)) -> Mesh {
        if self.dead {
            return Mesh::new();
        }
        let m = stowage::tarp(self.k, self.lod, at, size);
        if self.neutral {
            m.recoloured(STOWAGE, ACCENT)
        } else {
            m
        }
    }

    /// A bedroll of the model's colour.
    pub(super) fn bedroll(&self, at: P) -> Mesh {
        if self.dead {
            return Mesh::new();
        }
        let m = stowage::bedroll(self.k, self.lod, at);
        if self.neutral {
            m.recoloured(STOWAGE, ACCENT)
        } else {
            m
        }
    }

    // ---- Meridian light transport ---------------------------------------------------------

    /// A six-wheeled armoured personnel carrier after its concept: one welded hull of sloped plates all round (the lower
    /// plates lean out to a vertical belt over the wheels, the upper ones lean in to the roof), a short sloped nose with
    /// a grille guard and caged headlights, a hood that rises to two armoured windscreen panes under visor flaps, vision
    /// slits and a door in the belt, an open troop bay behind the cab with benches and a roll cage, a ring-mounted
    /// machine gun with a shield over the cab and stowage on the flanks. The layout numbers are the `dims` of the file.
    pub(super) fn light_transport(&mut self) -> Mesh {
        let (k, lod) = (self.k, self.lod);
        let l = self.look;
        let d = |n: &str| l.dim(n);
        let (deck, roof) = (d("deck"), d("cab_roof"));
        let (back, nose) = (d("back"), d("nose"));
        let (belt_lo, belt_hi) = (d("belt_low"), d("belt_high"));
        let (hood_front, screen_base, screen_top) =
            (d("hood_front"), d("screen_base"), d("screen_top"));
        let (low_half, belt_half, roof_half) = (d("low_half"), d("belt_half"), d("roof_half"));
        let cab_back = d("cab_back");
        // A plate ring from `x0` to `x1`, `hz` half wide (eight corners; four in the far level).
        let plate = |x0: i32, x1: i32, hz: i32, c: i32| -> Vec<[i32; 2]> {
            shifted(
                &chamfer_rect((x1 - x0) / 2, hz, self.c(c)),
                (x0 + x1) / 2,
                0,
            )
        };
        let mut hull = both_sides(self.tyres(&l.axles));
        // The frame between the wheels.
        hull.add(plain_box(
            [back + 100, 560, -760],
            [nose - 100, 820, 760],
            PAINT2,
        ));
        // The hull: the lower plates out to the belt, the belt, the nose plate and the hood, the windscreen plate and
        // the inward-leaning upper sides, open on top (the cab roof is the rim, below).
        let rings: Rings = vec![
            (plate(back + 80, nose - 120, low_half, 160), 650),
            (plate(back, nose, belt_half, 200), belt_lo),
            (plate(back, hood_front, belt_half, 200), belt_lo + 200),
            (plate(back, screen_base, belt_half, 200), belt_hi),
            (plate(back + 60, screen_top, roof_half, 180), roof),
        ];
        let bands = vec![PAINT; rings.len() - 1];
        if lod.has(1) {
            hull.add(loft(&rings, &bands, None, Some(PAINT2)));
        } else {
            let far = vec![
                rings[0].clone(),
                rings[1].clone(),
                rings[3].clone(),
                rings[4].clone(),
            ];
            hull.add(loft(&far, &[PAINT, PAINT, PAINT], None, Some(PAINT2)));
        }
        // The roof of the cab and the rim of the troop bay: a frame from the hull's top ring in to the bay's mouth.
        let mouth = plate(back + 130, cab_back, roof_half - 110, 120);
        hull.add(frame(&rings[4].0, &mouth, roof - 40, roof, PAINT));
        // The troop bay: inner walls, a floor, two benches with backs along the walls.
        if lod.has(1) {
            let inner: Rings = vec![
                (plate(back + 150, cab_back, belt_half - 160, 120), deck),
                (mouth.clone(), roof - 40),
            ];
            hull.add(tracked::flipped(loft(&inner, &[PAINT2], None, None)));
            let mut floor = Mesh::new();
            let pts: Vec<[i32; 3]> = inner[0].0.iter().map(|p| [p[0], deck, p[1]]).collect();
            floor.face(&pts, PAINT2, [0, 1, 0]);
            hull.add(floor);
            for (x0, x1) in lod_stripes(l.stripes("floor"), lod) {
                hull.add(team_strip([x0, deck, -560], [x1, deck + 16, 560], lod));
            }
            for s in [-1, 1] {
                let z = |a: i32, b: i32| if s > 0 { (a, b) } else { (-b, -a) };
                let (z0, z1) = z(600, 840);
                hull.add(plain_box(
                    [back + 300, deck, z0],
                    [cab_back - 120, deck + 260, z1],
                    STOWAGE,
                ));
                let (b0, b1) = z(790, 840);
                hull.add(plain_box(
                    [back + 300, deck + 260, b0],
                    [cab_back - 120, deck + 620, b1],
                    STOWAGE,
                ));
            }
        }
        // The nose: a grille guard of bars over the nose plate, caged headlights at its corners, a bumper with tow
        // rings, mirrors on stalks.
        hull.add(front_grille(lod, nose, (760, belt_lo - 20), 620, 6));
        if lod.has(0) {
            // The guard: three bars up the sloped nose plate.
            for z in [-560, 0, 560] {
                hull.add(plain_box(
                    [hood_front + 20, belt_lo + 210, z - 25],
                    [nose + 30, belt_lo + 240, z + 25],
                    METAL,
                ));
            }
        }
        hull.add(both_sides(plates::headlight(
            k,
            lod,
            [nose - 60, belt_lo - 150, 860],
        )));
        hull.add(self.bumper(nose + 20, 560, 1130));
        hull.add(both_sides(self.mirror(hood_front - 200, belt_hi, 1080)));
        // The windscreen: two armoured panes in the sloped plate, each under a visor flap held open.
        let slope = ((screen_base, belt_hi), (screen_top, roof));
        let (ya, yb) = (belt_hi + 70, roof - 90);
        hull.add(self.slope_pane(slope, (ya, yb), (-roof_half + 140, -70)));
        hull.add(self.slope_pane(slope, (ya, yb), (70, roof_half - 140)));
        if lod.has(1) {
            for (z0, z1) in [(-roof_half + 110, -40), (40, roof_half - 110)] {
                hull.add(plain_box(
                    [screen_top - 20, roof - 10, z0],
                    [screen_top + 200, roof + 30, z1],
                    PAINT,
                ));
            }
        }
        // The belt: a door with a small window and a hinge line, vision slits along the bay, a step.
        let side_z = belt_half;
        hull.add(both_sides(self.side_window(
            side_z,
            (cab_back + 500, cab_back + 800),
            (belt_lo + 200, belt_hi - 60),
        )));
        if lod.has(0) {
            for x in [cab_back + 380, cab_back + 920] {
                hull.add(both_sides(plain_box(
                    [x, belt_lo + 20, side_z],
                    [x + 30, belt_hi - 20, side_z + 12],
                    METAL,
                )));
            }
            hull.add(both_sides(plain_box(
                [cab_back + 400, 760, side_z - 300],
                [cab_back + 900, 800, side_z],
                METAL,
            )));
            for x in [back + 500, back + 1300] {
                hull.add(both_sides(plain_box(
                    [x, belt_hi - 160, side_z],
                    [x + 360, belt_hi - 100, side_z + 12],
                    METAL,
                )));
            }
        }
        // The roof: a ring mount with the machine gun behind a shield, a hatch, the whip antennas.
        let ring_x = d("ring_x");
        hull.add(stowage::cupola(k, lod, [ring_x, roof, 0]));
        let gun_y = roof + k.stowage.cupola_mm.1;
        if !self.dead {
            hull.add(stowage::pintle_mg(k, lod, [ring_x + 60, gun_y + 20, 0]));
        }
        if lod.has(1) && !self.dead {
            hull.add(plain_box(
                [ring_x + 330, gun_y - 40, -300],
                [ring_x + 360, gun_y + 260, 300],
                PAINT,
            ));
        }
        hull.add(self.whip([cab_back + 150, roof, 700], 1000));
        hull.add(self.whip([cab_back + 150, roof, -700], 600));
        if lod.has(0) {
            hull.add(hatch([ring_x - 450, roof, -380], 200, 8, PAINT2));
        }
        // The roll cage over the bay.
        hull.add(self.hoop(back + 350, cab_back - 250, roof, roof_half - 80, 520));
        // Stowage on the flanks: a bedroll and a shovel on the right, jerrycans on the left; tail lights.
        hull.add(self.bedroll([back + 1100, belt_hi + 160, belt_half - 20]));
        hull.add(stowage::tool(
            k,
            lod,
            [back + 400, belt_lo + 180, belt_half + 4],
        ));
        for i in 0..2 {
            hull.add(stowage::jerrycan(
                k,
                lod,
                [back + 500 + i * 220, belt_lo, -belt_half - 160],
            ));
        }
        hull.add(self.tail(back - 10, 900, 900));
        // Team: thin worn bands across the hood (following its slope) and the cab roof, and upright bands down the
        // belt where the cab meets the bay.
        {
            // The hood's line: the nose plate's top to the windscreen's foot (the far level has no nose plate ring:
            // its hood runs from the nose at the belt).
            let ((xa, ya), (xb, yb)) = if lod.has(1) {
                ((hood_front, belt_lo + 200), (screen_base, belt_hi))
            } else {
                ((nose, belt_lo), (screen_base, belt_hi))
            };
            for (x0, x1) in lod_stripes(l.stripes("bonnet"), lod) {
                let y = |x: i32| ya + (xa - x) * (yb - ya) / (xa - xb) + 8;
                let h = belt_half - 60;
                hull.add(extrude_z1(
                    &[[x0, y(x0)], [x1, y(x1)], [x1, y(x1) + 14], [x0, y(x0) + 14]],
                    -h,
                    h,
                    TEAM,
                ));
            }
        }
        hull.add(self.bands(l.stripes("roof"), roof + 2, roof_half - 120));
        for key in ["side", "cab_side"] {
            for &(a, b) in l.stripes(key) {
                hull.add(both_sides(self.side_band(
                    (a, b - a, 60),
                    (belt_lo + 20, belt_hi - 20),
                    side_z,
                )));
            }
        }
        hull
    }

    /// A roll hoop over an open compartment: tubes `h` above the rim at `x0` and `x1` on both walls (`z = half`),
    /// a rail along each side at the top and one across the back.
    pub(super) fn hoop(&self, x0: i32, x1: i32, y: i32, half: i32, h: i32) -> Mesh {
        let mut m = Mesh::new();
        let top = y + h;
        let t = 30;
        for x in [x0, x1] {
            for z in [-half, half] {
                m.add(plain_box(
                    [x - t, y - 40, z - t],
                    [x + t, top, z + t],
                    METAL,
                ));
            }
        }
        for z in [-half, half] {
            m.add(plain_box(
                [x0 - t, top - 2 * t, z - t],
                [x1 + t, top, z + t],
                METAL,
            ));
        }
        m.add(plain_box(
            [x0 - t, top - 2 * t, -half],
            [x0 + t, top, half],
            METAL,
        ));
        if self.lod.has(0) {
            // A brace down each side.
            for z in [-half, half] {
                m.add(plain_box(
                    [x0 + (x1 - x0) / 2 - t, y + h / 2, z - 20],
                    [x0 + (x1 - x0) / 2 + t, top - 2 * t, z + 20],
                    METAL,
                ));
            }
        }
        m
    }

    // ---- Meridian amphibious transport -------------------------------------------------------

    /// A boat hull on six wheels after its concept: a sloped bow with a splash board, a faceted cab with tinted windows
    /// and a roof with a dish and a hatch, an open hold behind it with rails, drums, a stern with propeller guards.
    pub(super) fn amphibious_transport(&mut self) -> Mesh {
        let (k, lod) = (self.k, self.lod);
        let l = self.look;
        let (stern, bow) = (l.dim("stern"), l.dim("bow"));
        let (rim, hz) = (l.dim("rim"), l.dim("hull_half_z"));
        let (cab_back, cab_front) = (l.dim("cab_back"), l.dim("cab_front"));
        let cab_roof = l.dim("cab_roof");
        let mut hull = both_sides(self.tyres(&l.axles));
        // The hull: a boat's, narrow at the chine and flaring to the rim, with a sloped bow (the lower rings stop short).
        let hull_ring = |x0: i32, x1: i32, half: i32, cc: i32| {
            shifted(
                &chamfer_rect((x1 - x0) / 2, half, self.c(cc)),
                (x0 + x1) / 2,
                0,
            )
        };
        let rings: Rings = vec![
            (hull_ring(stern + 100, bow - 750, hz - 330, 380), 620),
            (hull_ring(stern + 20, bow - 250, hz - 60, 300), 1050),
            (hull_ring(stern, bow, hz, 260), rim),
        ];
        hull.add(self.lofted(rings, &[PAINT, PAINT], None));
        // The foredeck covers the hull from the cab forwards; a coaming runs round the open hold.
        hull.add(plain_box(
            [cab_back - 100, rim, -hz - 50],
            [bow, rim + 60, hz + 50],
            PAINT2,
        ));
        hull.add(plain_box(
            [stern, rim, -hz - 50],
            [stern + 140, rim + 60, hz + 50],
            PAINT2,
        ));
        for s in [-1, 1] {
            let (z0, z1) = if s > 0 {
                (hz - 90, hz + 50)
            } else {
                (-hz - 50, -hz + 90)
            };
            hull.add(plain_box(
                [stern, rim, z0],
                [cab_back - 100, rim + 60, z1],
                PAINT2,
            ));
        }
        if lod.has(1) {
            let board = [
                [bow - 100, rim + 60],
                [bow + 30, rim + 60],
                [bow - 100, rim + 460],
            ];
            hull.add(extrude_z1(&board, -hz + 150, hz - 150, PAINT));
            hull.add(both_sides(plain_box(
                [bow - 700, 1050, hz],
                [bow - 80, 1090, hz + 14],
                PAINT2,
            )));
        }
        // Wheel arches: the hull's flank is cut away round each tyre with a plate over it.
        hull.add(both_sides(self.fenders(&l.axles, 40)));
        // The cab: a faceted block, sloped front and sides, roof with a hatch.
        let cab = |inset: i32| -> Rings {
            vec![
                (
                    self.ring(-cab_back, cab_front, hz - 60 - inset, 260),
                    rim + 60,
                ),
                (
                    self.ring(-cab_back - 40, cab_front - 90, hz - 150 - inset, 280),
                    2060,
                ),
                (
                    self.ring(-cab_back - 260, cab_front - 560, hz - 480 - inset, 300),
                    cab_roof,
                ),
            ]
        };
        hull.add(self.lofted(cab(0), &[PAINT, PAINT], Some(PAINT)));
        // The cab windows on its front slope and sides, tinted.
        let slope = ((cab_front - 90, 2060), (cab_front - 560, cab_roof));
        let low = ((cab_front, rim + 60), (cab_front - 90, 2060));
        for (a, b) in [(-1000, -80), (80, 1000)] {
            hull.add(self.slope_pane(slope, (2110, cab_roof - 90), (a * 2 / 3, b * 2 / 3)));
        }
        let _ = low;
        hull.add(both_sides(self.side_window(
            hz - 150,
            (cab_back + 400, cab_front - 900),
            (1900, 2250),
        )));
        // A side door with a porthole, and its hinges.
        if lod.has(0) {
            hull.add(both_sides(plain_box(
                [cab_back + 560, rim + 110, hz - 60],
                [cab_back + 1180, 2000, hz - 40],
                METAL,
            )));
            hull.add(both_sides(
                lathe_z(&[(90, 0), (90, 30)], 8, &[METAL], Some(ACCENT), None).moved([
                    cab_back + 870,
                    1900,
                    hz - 70,
                ]),
            ));
        }
        // The hold behind the cab: open, with walls, a floor, two benches, rails along the rim.
        let hold = |inset: i32| -> Vec<[i32; 2]> {
            shifted(
                &chamfer_rect(
                    (stern - cab_back - 40).abs() / 2 - inset,
                    hz - 70 - inset,
                    self.c(120),
                ),
                (stern + cab_back + 40) / 2,
                0,
            )
        };
        if lod.has(1) {
            let inner: Rings = [rim - 700, rim].iter().map(|&y| (hold(90), y)).collect();
            hull.add(tracked::flipped(loft(&inner, &[PAINT2], None, None)));
            for s in [-1, 1] {
                let (z0, z1) = if s > 0 { (600, 860) } else { (-860, -600) };
                hull.add(plain_box(
                    [stern + 350, rim - 620, z0],
                    [cab_back - 500, rim - 360, z1],
                    STOWAGE,
                ));
            }
        }
        let mut floor = Mesh::new();
        let pts: Vec<[i32; 3]> = hold(90).iter().map(|p| [p[0], rim - 700, p[1]]).collect();
        floor.face(&pts, PAINT2, [0, 1, 0]);
        hull.add(floor);
        for (x0, x1) in lod_stripes(l.stripes("hold"), lod) {
            hull.add(team_strip(
                [x0, rim - 700, -hz + 330],
                [x1, rim - 684, hz - 330],
                lod,
            ));
        }
        if lod.has(0) {
            for s in [-1, 1] {
                hull.add(railing(
                    [stern + 80, rim + 60, s * (hz - 60)],
                    [cab_back - 120, rim + 60, s * (hz - 60)],
                    460,
                    7,
                    METAL,
                ));
            }
            hull.add(railing(
                [stern + 80, rim + 60, -hz + 60],
                [stern + 80, rim + 60, hz - 60],
                460,
                5,
                METAL,
            ));
        }
        // Stowage in the hold and on the rim: drums at the stern corners (the concept's tanks), crates, a tarp.
        let (dr, dl) = k.stowage.drum;
        for s in [-1, 1] {
            hull.add(stowage::drum(
                k,
                lod,
                [stern + 200, rim + 60 + dr, s * (hz - 340)],
            ));
            hull.add(stowage::drum(
                k,
                lod,
                [stern + 700, rim + 60 + dr, s * (hz - 340)],
            ));
        }
        let _ = dl;
        hull.add(stowage::crate_box(
            k,
            lod,
            [cab_back - 1250, rim - 700, -260],
        ));
        hull.add(stowage::tarp(
            k,
            lod,
            [cab_back - 1250, rim - 700 + k.stowage.crate_box.1, -260],
            (k.stowage.crate_box.0, k.stowage.crate_box.2),
        ));
        hull.add(stowage::jerrycan(k, lod, [bow - 1000, rim + 60, hz - 520]));
        hull.add(stowage::jerrycan(k, lod, [bow - 1000, rim + 60, -hz + 180]));
        // The roof: a dish, a whip antenna, a round hatch, a spotlight; lamps on the bow.
        if !self.dead {
            hull.add(stowage::dish(k, lod, [cab_back - 40, cab_roof, 0]));
        }
        hull.add(self.whip([cab_back - 500, cab_roof, 600], 1300));
        if lod.has(0) {
            hull.add(hatch([cab_front - 900, cab_roof, 0], 330, 16, PAINT2));
            hull.add(hatch([cab_front - 1500, cab_roof, 0], 200, 8, PAINT2));
        }
        for s in [-1, 1] {
            hull.add(plates::headlight(
                k,
                lod,
                [bow - 400, 1150, s * (hz - 400) - 80],
            ));
            hull.add(self.mirror(bow - 1250, rim + 60, s * (hz - 120)));
        }
        // Propeller guards and a rudder at the stern.
        if lod.has(1) {
            for s in [-1, 1] {
                hull.add(
                    lathe_x(
                        &[(250, 0), (250, 260)],
                        lod.segs(8),
                        &[METAL],
                        Some(RUBBER),
                        None,
                    )
                    .moved([stern - 260, 740, s * 520]),
                );
            }
        }
        // Team: bands across the bow deck, down the cab (diagonal) and the hull flank.
        hull.add(self.bands(l.stripes("bow"), rim + 60 + 2, hz - 150));
        let (a, b) = l.stripes("cab_side")[0];
        hull.add(both_sides(self.side_band(
            (a, b - a, 420),
            (rim + 100, 2000),
            hz - 58,
        )));
        let (a, b) = l.stripes("hull_side")[0];
        hull.add(both_sides(self.side_band(
            (a, b - a, 500),
            (700, rim - 20),
            hz + 2,
        )));
        for (x0, x1) in lod_stripes(l.stripes("roof"), lod) {
            hull.add(team_strip(
                [x0, cab_roof, -l.dim("roof_half_z")],
                [x1, cab_roof + 14, l.dim("roof_half_z")],
                lod,
            ));
        }
        hull
    }

    // ---- The repair trucks ---------------------------------------------------------------------

    /// A six-wheeled repair truck after its concept: a long bonnet with a grille and a bumper, a cab with a sloped
    /// windscreen, a flat bed with locker boxes, a crane on a pedestal with a boom and a hook, crates behind the cab,
    /// a spare tyre, a stabiliser jack, a fuel tank between the axles.
    pub(super) fn repair_truck(&mut self) -> Mesh {
        let (k, lod) = (self.k, self.lod);
        let l = self.look;
        let round = self.style == Style::Round;
        let (back, front) = (l.dim("back"), l.dim("front"));
        let (cab_back, cab_front) = (l.dim("cab_back"), l.dim("cab_front"));
        let (deck, roof) = (l.dim("deck"), l.dim("cab_roof"));
        let hood_top = l.dim("hood_top");
        let bed_front = cab_back - 160;
        let mut hull = both_sides(self.tyres(&l.axles));
        hull.add(plain_box(
            [back, 560, -720],
            [front - 100, 900, 720],
            PAINT2,
        ));
        hull.add(both_sides(self.fenders(&l.axles[2..], 60)));
        hull.add(both_sides(self.fenders(&l.axles[..2], 40)));
        // The cab: Meridian rounded and tall, Veyran a wedge with a sloped front.
        let cab: Rings = vec![
            (self.ring(-cab_back, cab_front, 1000, 300), deck),
            (self.ring(-cab_back, cab_front, 1000, 300), roof - 560),
            (self.ring(-cab_back - 50, cab_front - 200, 880, 300), roof),
        ];
        hull.add(self.lofted(cab, &[PAINT, PAINT], Some(PAINT)));
        // The bonnet, crowned (rounded on Meridian, in facets on Veyran).
        let hood_hz = if round { 640 } else { 600 };
        hull.add(self.crowned_hood(cab_front, front, 960, hood_hz, hood_top));
        hull.add(front_grille(
            lod,
            front - 4,
            (860, hood_top - 20),
            if round { 640 } else { 600 },
            8,
        ));
        // The windscreen leans back; side windows and a door.
        let slope = ((cab_front, roof - 560), (cab_front - 200, roof));
        hull.add(self.slope_pane(slope, (roof - 500, roof - 110), (-900, -60)));
        hull.add(self.slope_pane(slope, (roof - 500, roof - 110), (60, 900)));
        hull.add(both_sides(self.side_window(
            1000,
            (cab_back + 250, cab_front - 400),
            (roof - 500, roof - 120),
        )));
        if lod.has(0) {
            hull.add(both_sides(plain_box(
                [cab_back + 120, deck + 80, 1000],
                [cab_front - 160, deck + 110, 1012],
                METAL,
            )));
            hull.add(both_sides(plain_box(
                [cab_back + 120, deck + 80, 1000],
                [cab_back + 150, roof - 560, 1012],
                METAL,
            )));
            // The side vents on the cab, a step under the door.
            for i in 0..6 {
                hull.add(both_sides(plain_box(
                    [cab_front - 380 + i * 55, deck + 180, 1000],
                    [cab_front - 350 + i * 55, deck + 360, 1014],
                    METAL,
                )));
            }
            hull.add(both_sides(plain_box(
                [cab_back + 200, 700, 960],
                [cab_front - 300, 740, 1220],
                METAL,
            )));
        }
        hull.add(both_sides(plates::headlight(
            k,
            lod,
            [front - 120, 1060, 640],
        )));
        hull.add(self.bumper(front + 20, 600, 1100));
        hull.add(both_sides(self.mirror(cab_front - 250, roof - 560, 940)));
        hull.add(self.lamp([cab_back + 400, roof, 600]));
        hull.add(self.lamp([cab_back + 400, roof, -600]));
        hull.add(self.whip([cab_back + 200, roof, 450], 1300));
        // The fuel tank between the axles and an exhaust stack beside the cab.
        if lod.has(1) {
            hull.add(
                lathe_x(
                    &[(300, 0), (300, 1400)],
                    lod.segs(8),
                    &[METAL],
                    Some(PAINT2),
                    Some(PAINT2),
                )
                .moved([l.axles[1] + 450, 620, 920]),
            );
        }
        hull.add(stowage::exhaust(
            k,
            lod,
            [cab_back - 120, deck, -1000],
            1500,
        ));
        // The bed: a plate, a locker box down each side, tool boxes with lids.
        let bed_back = back + 60;
        hull.add(plain_box(
            [bed_back, deck, -1050],
            [bed_front, deck + 90, 1050],
            PAINT2,
        ));
        for s in [-1, 1] {
            let (z0, z1) = if s > 0 { (680, 1050) } else { (-1050, -680) };
            hull.add(plain_box(
                [bed_back + 700, deck + 90, z0],
                [bed_front - 900, deck + 600, z1],
                PAINT,
            ));
            if lod.has(0) {
                for i in 0..3 {
                    let x = bed_back + 800 + i * 330;
                    let zf = if s > 0 { z1 } else { z0 - 12 };
                    hull.add(plain_box(
                        [x, deck + 150, zf],
                        [x + 300, deck + 520, zf + 12],
                        METAL,
                    ));
                }
            }
        }
        // The crane: a pedestal, a turntable, a boom that rises forwards and a hook on a cable.
        let cx = bed_back + 1700;
        hull.add(
            lathe(
                &[(330, 0), (330, 380), (260, 440)],
                lod.segs(8),
                &[PAINT2],
                Some(METAL),
                None,
            )
            .moved([cx, deck + 90, 0]),
        );
        // The column up from the turntable, then an arm that rises forwards over the cab; the hook hangs from its tip.
        let pivot = deck + 1300;
        let tip = roof + 250;
        hull.add(plain_box(
            [cx - 170, deck + 440, -170],
            [cx + 170, pivot + 200, 170],
            PAINT,
        ));
        let mut crane = Mesh::new();
        let boom = [
            [cx - 120, pivot - 100],
            [cx + 150, pivot + 160],
            [cx + 1900, tip + 140],
            [cx + 1900, tip - 120],
        ];
        crane.add(extrude_z1(&boom, -140, 140, PAINT));
        if lod.has(1) {
            // The jib's head and the cable with its hook.
            crane.add(plain_box(
                [cx + 1760, tip - 220, -190],
                [cx + 2040, tip + 220, 190],
                PAINT2,
            ));
            crane.add(
                lathe(&[(30, 0), (30, 1000)], 4, &[METAL], None, None).moved([
                    cx + 1900,
                    tip - 1240,
                    0,
                ]),
            );
            crane.add(plain_box(
                [cx + 1840, tip - 1380, -70],
                [cx + 1960, tip - 1240, 70],
                METAL,
            ));
        }
        if lod.has(0) {
            // A hydraulic ram under the boom, and its hose.
            crane.add(
                lathe_x(&[(70, 0), (70, 1300)], 8, &[METAL], Some(METAL), None).moved([
                    cx + 100,
                    deck + 900,
                    -230,
                ]),
            );
            crane.add(plain_box(
                [cx - 260, deck + 480, -230],
                [cx - 200, deck + 1200, -170],
                RUBBER,
            ));
        }
        if self.dead {
            // The arm has fallen to the side and lies lower.
            crane = crane
                .moved([-cx, -pivot, 0])
                .turned(2, -1, 9)
                .turned(1, 1, 3)
                .moved([cx, pivot, 0]);
        }
        hull.add(crane);
        // On the bed: a spare tyre lying flat, tool boxes, crates behind the cab, a stabiliser jack at the back.
        if lod.has(1) {
            hull.add(
                lathe(
                    &[(420, 0), (420, 230)],
                    lod.segs(16),
                    &[RUBBER],
                    Some(METAL),
                    None,
                )
                .moved([bed_back + 500, deck + 90, -420]),
            );
        }
        let (cx3, cy3, cz3) = k.stowage.crate_box;
        for (i, z) in [-cz3 - 20, 20].into_iter().enumerate() {
            let _ = i;
            hull.add(stowage::crate_box(
                k,
                lod,
                [bed_front - cx3 - 40, deck + 90, z],
            ));
        }
        hull.add(stowage::crate_box(
            k,
            lod,
            [bed_front - cx3 - 40, deck + 90 + cy3, -cz3 / 2],
        ));
        hull.add(stowage::tarp(
            k,
            lod,
            [bed_front - cx3 - 40 - 150, deck + 90, 480],
            (cx3 + 200, 450),
        ));
        hull.add(stowage::jerrycan(k, lod, [bed_back + 120, deck + 90, 460]));
        hull.add(stowage::jerrycan(k, lod, [bed_back + 120, deck + 90, 760]));
        for s in [-1, 1] {
            hull.add(plain_box(
                [bed_back - 60, deck + 90, s * 980 - 60],
                [bed_back + 60, deck + 900, s * 980 + 60],
                METAL,
            ));
            hull.add(plain_box(
                [bed_back - 100, deck - 80, s * 980 - 120],
                [bed_back + 100, deck + 90, s * 980 + 120],
                PAINT2,
            ));
        }
        hull.add(self.tail(back - 20, 760, 900));
        // Team: stripes across the bonnet and the cab roof, a band along the cab side, a stripe on the boom.
        hull.add(self.bands(l.stripes("hood"), hood_top + 2, hood_hz - 100));
        hull.add(self.bands(l.stripes("roof"), roof + 2, 760));
        let (a, b) = l.stripes("cab_side")[0];
        hull.add(both_sides(self.side_band(
            (a, b - a, 160),
            (deck + 400, roof - 560),
            1002,
        )));
        // Boom stripes lie on the arm's sides between its lower and upper edge.
        let lerp =
            |a: (i32, i32), b: (i32, i32), x: i32| a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        let boom_stripes: &[(i32, i32)] = if self.dead { &[] } else { l.stripes("boom") };
        for (x0, x1) in lod_stripes(boom_stripes, lod) {
            let lo = |x: i32| {
                lerp(
                    (cx + 150, pivot + 160 - 260),
                    (cx + 1900, tip - 120),
                    cx + x,
                )
            };
            let hi = |x: i32| lerp((cx + 150, pivot + 160), (cx + 1900, tip + 140), cx + x);
            hull.add(both_sides(extrude_z1(
                &[
                    [cx + x0, lo(x0)],
                    [cx + x1, lo(x1)],
                    [cx + x1, hi(x1)],
                    [cx + x0, hi(x0)],
                ],
                140,
                154,
                TEAM,
            )));
        }
        hull.add(both_sides(self.bands_side(
            l.stripes("bed"),
            deck + 600,
            1050,
        )));
        hull
    }

    /// Stripes along the top of a locker box on the right side (mirror them).
    pub(super) fn bands_side(&self, stripes: &[(i32, i32)], y: i32, z: i32) -> Mesh {
        let mut m = Mesh::new();
        for (x0, x1) in lod_stripes(stripes, self.lod) {
            m.add(team_strip([x0, y, z - 330], [x1, y + 14, z - 30], self.lod));
        }
        m
    }

    // ---- Veyran transport truck ----------------------------------------------------------------

    /// An armoured six-wheeler after its concept: a faceted hood with a grille and a bumper, a cab with armoured
    /// window flaps and a roof ring, a big box body with a sloped back, roof hatches and rails, vision slits, a spare
    /// tyre at the rear, a diagonal team band across the side and a red band at the tail corner.
    pub(super) fn transport_truck(&mut self) -> Mesh {
        let (k, lod) = (self.k, self.lod);
        let l = self.look;
        let (back, front) = (l.dim("back"), l.dim("front"));
        let (cab_back, cab_front) = (l.dim("cab_back"), l.dim("cab_front"));
        let (deck, roof) = (l.dim("deck"), l.dim("cab_roof"));
        let (box_top, hood_top) = (l.dim("box_top"), l.dim("hood_top"));
        let mut hull = both_sides(self.tyres(&l.axles));
        hull.add(plain_box(
            [back, 560, -720],
            [front - 100, 900, 720],
            PAINT2,
        ));
        hull.add(both_sides(self.fenders(&l.axles[2..], 60)));
        hull.add(both_sides(self.fenders(&l.axles[..2], 40)));
        // The hood, in facets that fold in to a narrow top.
        hull.add(self.crowned_hood(cab_front, front, 980, 600, hood_top));
        hull.add(front_grille(lod, front - 4, (860, hood_top - 40), 560, 8));
        // The cab, with a front that leans back and a roof.
        let cab: Rings = vec![
            (self.ring(-cab_back, cab_front, 1050, 300), deck),
            (self.ring(-cab_back, cab_front, 1050, 300), roof - 620),
            (self.ring(-cab_back - 40, cab_front - 280, 900, 300), roof),
        ];
        hull.add(self.lofted(cab, &[PAINT, PAINT], Some(PAINT)));
        let slope = ((cab_front, roof - 620), (cab_front - 280, roof));
        hull.add(self.slope_pane(slope, (roof - 560, roof - 140), (-880, -60)));
        hull.add(self.slope_pane(slope, (roof - 560, roof - 140), (60, 880)));
        // Armoured flaps over the windscreen panes.
        if lod.has(1) {
            for (a, b) in [(-900, -40), (40, 900)] {
                hull.add(plain_box(
                    [cab_front - 330, roof - 90, a],
                    [cab_front - 110, roof - 60, b],
                    PAINT,
                ));
            }
        }
        hull.add(both_sides(self.side_window(
            1050,
            (cab_back + 250, cab_front - 460),
            (roof - 560, roof - 150),
        )));
        if lod.has(0) {
            hull.add(both_sides(plain_box(
                [cab_back + 140, deck + 80, 1050],
                [cab_front - 200, deck + 110, 1062],
                METAL,
            )));
            hull.add(both_sides(plain_box(
                [cab_back + 140, deck + 80, 1050],
                [cab_back + 170, roof - 620, 1062],
                METAL,
            )));
            hull.add(both_sides(plain_box(
                [cab_back + 300, 700, 1000],
                [cab_front - 400, 740, 1260],
                METAL,
            )));
        }
        hull.add(both_sides(plates::headlight(
            k,
            lod,
            [front - 120, 1080, 700],
        )));
        hull.add(self.bumper(front + 20, 600, 1100));
        hull.add(both_sides(self.mirror(cab_front - 250, roof - 620, 980)));
        hull.add(self.whip([back + 400, box_top, -500], 1100));
        hull.add(stowage::cupola(k, lod, [cab_back + 500, roof, 0]));
        hull.add(self.lamp([cab_back + 1000, roof, 700]));
        hull.add(self.lamp([cab_back + 1000, roof, -700]));
        // The box body: tall walls, a sloped back, a flat roof with hatch plates and rails.
        let bx = |inset: i32, y: i32| -> Vec<[i32; 2]> {
            let t = (y - 900) * 1000 / (box_top - 900);
            let hz = 1120 - 200 * t / 1000 - inset;
            let hx = (cab_back - 140 - back) / 2 - inset - 60 * t / 1000;
            shifted(
                &chamfer_rect(hx, hz, self.c(if inset == 0 { 180 } else { 80 })),
                (back + cab_back - 140) / 2 - 60 * t / 2000,
                0,
            )
        };
        let ys: Vec<i32> = if lod.has(1) {
            vec![900, box_top - 700, box_top]
        } else {
            vec![900, box_top]
        };
        let rings: Rings = ys.iter().map(|&y| (bx(0, y), y)).collect();
        hull.add(loft(
            &rings,
            &vec![PAINT; rings.len() - 1],
            Some(PAINT),
            None,
        ));
        // Roof hatch plates, rails round the roof, vision slits and a firing port on each wall.
        let hatch_plate = |x: i32, z: i32| {
            plates::armour_plate(
                k,
                lod,
                [x, box_top, z],
                [x + 620, box_top + 50, z + 560],
                PAINT2,
            )
        };
        for (i, x) in [back + 650, back + 1500, back + 2350]
            .into_iter()
            .enumerate()
        {
            let _ = i;
            hull.add(hatch_plate(x, -640));
            hull.add(hatch_plate(x, 80));
        }
        if lod.has(0) {
            for s in [-1, 1] {
                hull.add(railing(
                    [back + 360, box_top, s * 800],
                    [cab_back - 400, box_top, s * 800],
                    230,
                    6,
                    METAL,
                ));
            }
            for i in 0..4 {
                let x = back + 650 + i * 520;
                hull.add(both_sides(self.slit(x, 1840, 1030)));
            }
        }
        // The spare tyre on the back and the tail lights; stowage along the side steps.
        if lod.has(1) {
            hull.add(
                lathe_z(
                    &[(450, 0), (450, 220)],
                    lod.segs(16),
                    &[RUBBER],
                    Some(RUBBER),
                    None,
                )
                .moved([back + 200, 1450, 940])
                .recoloured(RUBBER, RUBBER),
            );
        }
        hull.add(stowage::jerrycan(k, lod, [cab_back - 1750, 900, 1010]));
        hull.add(stowage::jerrycan(k, lod, [cab_back - 1540, 900, 1010]));
        let (cx3, _, cz3) = k.stowage.crate_box;
        hull.add(stowage::crate_box(k, lod, [cab_back - 1500, 1020, 1010]));
        hull.add(stowage::tarp(
            k,
            lod,
            [cab_back - 1500, 1020 + k.stowage.crate_box.1, 1010],
            (cx3, cz3),
        ));
        hull.add(self.tail(back - 40, 820, 900));
        // The red marking on the tail corner (the accent), a diagonal team band across the side, stripes on the roof.
        if lod.has(1) {
            hull.add(both_sides(plain_box(
                [back - 30, 1600, 560],
                [back + 40, 2300, 1040],
                ACCENT,
            )));
        }
        let (a, b) = l.stripes("side")[0];
        hull.add(both_sides(self.side_band(
            (a, b - a, 600),
            (1000, box_top - 120),
            1116 - 200 * 120 / 1000,
        )));
        hull.add(self.bands(l.stripes("hood"), hood_top + 2, 450));
        hull.add(self.bands(l.stripes("box"), box_top + 52, 760));
        let (a, b) = l.stripes("cab_side")[0];
        hull.add(both_sides(self.side_band(
            (a, b - a, 200),
            (deck + 400, roof - 620),
            1052,
        )));
        hull
    }

    /// A narrow vision slit in a flat wall at `z` (the right wall), at `x`, around `y`.
    pub(super) fn slit(&self, x: i32, y: i32, z: i32) -> Mesh {
        let hz = z - 200 * (y - 900) / 1000 / 2;
        let mut m = plain_box([x, y - 80, hz], [x + 360, y + 80, hz + 14], PAINT).toned(520);
        m.add(plain_box(
            [x - 20, y - 100, hz - 4],
            [x + 380, y + 100, hz + 4],
            METAL,
        ));
        m
    }

    // ---- Neutral supply truck ------------------------------------------------------------------

    /// A stake-body lorry after its concept: a rounded bonnet with a vertical grille, headlights on the fenders, a
    /// cab with a windscreen in two panes, a wooden bed with slatted sides and its load (a crate, a tarp, drums).
    pub(super) fn supply_truck(&mut self) -> Mesh {
        let (k, lod) = (self.k, self.lod);
        let l = self.look;
        let (back, front) = (l.dim("back"), l.dim("front"));
        let (cab_back, cab_front) = (l.dim("cab_back"), l.dim("cab_front"));
        let (deck, roof) = (l.dim("deck"), l.dim("cab_roof"));
        let hood_top = l.dim("hood_top");
        let board_top = l.dim("board_top");
        let hz = l.dim("bed_half_z");
        let mut hull = both_sides(self.tyres(&l.axles));
        hull.add(plain_box(
            [back, 560, -700],
            [front - 100, 880, 700],
            PAINT2,
        ));
        hull.add(both_sides(self.fenders(&l.axles[..1], 60)));
        // The rear fenders are low half-covers behind the wheel.
        hull.add(both_sides(self.fenders(&l.axles[1..], 40)));
        // The hood, rounded with big fenders.
        hull.add(self.crowned_hood(cab_front, front, 860, 560, hood_top));
        hull.add(front_grille(lod, front - 6, (820, hood_top - 40), 380, 9));
        // The cab.
        let cab: Rings = vec![
            (self.ring(-cab_back, cab_front, 1000, 340), deck),
            (self.ring(-cab_back, cab_front, 1000, 340), roof - 480),
            (self.ring(-cab_back - 30, cab_front - 220, 880, 340), roof),
        ];
        hull.add(self.lofted(cab, &[PAINT, PAINT], Some(PAINT)));
        let slope = ((cab_front, roof - 480), (cab_front - 220, roof));
        hull.add(self.slope_pane(slope, (roof - 430, roof - 90), (-860, -40)));
        hull.add(self.slope_pane(slope, (roof - 430, roof - 90), (40, 860)));
        hull.add(both_sides(self.side_window(
            1000,
            (cab_back + 240, cab_front - 420),
            (roof - 440, roof - 110),
        )));
        if lod.has(0) {
            hull.add(both_sides(plain_box(
                [cab_back + 110, deck + 80, 1000],
                [cab_front - 200, deck + 110, 1012],
                METAL,
            )));
            hull.add(both_sides(plain_box(
                [cab_back + 110, deck + 80, 1000],
                [cab_back + 140, roof - 480, 1012],
                METAL,
            )));
            for i in 0..5 {
                hull.add(both_sides(plain_box(
                    [cab_front - 400 + i * 60, deck + 120, 960],
                    [cab_front - 370 + i * 60, deck + 300, 974],
                    METAL,
                )));
            }
            hull.add(both_sides(plain_box(
                [cab_back + 200, 700, 960],
                [cab_front - 350, 740, 1200],
                METAL,
            )));
        }
        hull.add(both_sides(plates::headlight(
            k,
            lod,
            [front - 100, 1140, 740],
        )));
        hull.add(self.bumper(front + 20, 620, 1050));
        hull.add(both_sides(self.mirror(cab_front - 250, roof - 480, 950)));
        // The wooden bed: floor, headboard, three planks a side on posts, a tail board; a fuel tank under it.
        let bed_front = cab_back - 90;
        hull.add(plain_box(
            [back, deck, -hz],
            [bed_front, deck + 80, hz],
            ACCENT,
        ));
        if lod.has(1) {
            hull.add(
                lathe_x(
                    &[(280, 0), (280, 1100)],
                    lod.segs(8),
                    &[METAL],
                    Some(PAINT2),
                    Some(PAINT2),
                )
                .moved([l.axles[0] + 1100, 680, hz - 80]),
            );
        }
        let rows = if lod.has(1) { 3 } else { 1 };
        for s in [-1, 1] {
            let (z0, z1) = if s > 0 {
                (hz - 40, hz + 20)
            } else {
                (-hz - 20, -hz + 40)
            };
            for r in 0..rows {
                let (y0, y1) = if lod.has(1) {
                    (deck + 120 + r * 250, deck + 120 + r * 250 + 200)
                } else {
                    (deck + 80, board_top)
                };
                hull.add(plain_box([back, y0, z0], [bed_front, y1, z1], ACCENT));
            }
            if lod.has(0) {
                for i in 0..5 {
                    let x = back + 80 + i * ((bed_front - back - 160) / 4) - 40;
                    hull.add(plain_box(
                        [x, deck, z0 - 20],
                        [x + 80, board_top, z1 + 20],
                        PAINT2,
                    ));
                }
            }
        }
        hull.add(plain_box(
            [bed_front - 80, deck + 80, -hz],
            [bed_front, board_top, hz],
            ACCENT,
        ));
        hull.add(plain_box(
            [back, deck + 80, -hz],
            [back + 60, deck + 700, hz],
            ACCENT,
        ));
        // The load: a crate, a tarp over bundles, two drums, sacks.
        let (cx, cy, cz) = k.stowage.crate_box;
        hull.add(self.crate_box([bed_front - 1000, deck + 80, -hz + 120]));
        hull.add(self.crate_box([bed_front - 1000, deck + 80 + cy, -hz + 140]));
        let _ = (cx, cz);
        hull.add(self.tarp([back + 600, deck + 80 + 360, -500], (1500, 900)));
        hull.add(
            plain_box(
                [back + 600, deck + 80, -460],
                [back + 2000, deck + 80 + 360, 360],
                PAINT3,
            )
            .toned(900),
        );
        let (dr, _) = k.stowage.drum;
        hull.add(stowage::drum(
            k,
            lod,
            [back + 400, deck + 80 + dr, hz - 400],
        ));
        hull.add(stowage::drum(
            k,
            lod,
            [back + 1000, deck + 80 + dr, hz - 400],
        ));
        hull.add(self.bedroll([bed_front - 1900, deck + 80 + 170, hz - 300]));
        hull.add(self.tail(back - 20, 760, 800));
        hull
    }
}
