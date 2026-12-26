//! Where things are broken on each burnt-out tank (WP11.12n-2, WP11.12n-5): the numbers of [`super::wreck`], one
//! [`Plan`] per kind of tank. The pieces of the living tank come from its own recipe; everything here is a hole, a bent
//! plate, or something that lies beside the hull. Lengths in millimetres; the left side is `-Z`. Each plan has its own
//! damage, so a small wreck is no small copy of the big one.

use super::kit::VehicleConfig;
use super::{heavy_tank, tracked};
use crate::kit::P;

/// A half-angle tangent `(p, q)`, see [`crate::kit::Mesh::turned`].
pub type Turn = (i32, i32);
/// The round hole of a hatch, its middle `(x, z)` and radius, and how far its lid is thrown.
pub type Hatch = ([i32; 2], i32, Turn);

/// A piece of plate bent out of its place: the edge it still hangs on, the torn edge (going back) and where its outer face
/// looks.
pub type Bent = ([P; 4], [i64; 3]);

/// A skirt panel that hangs from one bolt: which one, the bolt in `(x, y)`, its turn in the side view, its lean and where
/// the bolt is now.
#[derive(Clone, Copy)]
pub struct Hang {
    pub panel: i32,
    pub bolt: [i32; 2],
    pub turn: Turn,
    pub lean: Turn,
    pub at: P,
}

/// The running gear and the skirts of one side of the living tank.
#[derive(Clone, Copy)]
pub struct Side {
    /// The size of the wheels, per mille of the kit's.
    pub gear_permille: i32,
    pub sprocket_x: i32,
    pub idler_x: i32,
    pub wheel_x0: i32,
    pub wheel_step: i32,
    pub wheels: i32,
    pub band: (i32, i32),
    pub skirt_x: (i32, i32),
    pub skirt_y: (i32, i32),
    pub skirt_z: i32,
    /// The skirts still on, right and left, and the one a side that hangs.
    pub right_skirts: &'static [i32],
    pub left_skirts: &'static [i32],
    pub right_hang: Option<Hang>,
    pub left_hang: Option<Hang>,
    /// The left wheel that is off.
    pub lost_wheel: i32,
    /// Blocks of links on the slack track behind the fender: their `x`, and the height they fill.
    pub links_x: [i32; 2],
    pub links_y: (i32, i32),
    /// The arms behind the left wheels: height and the inner `z`.
    pub arms: (i32, i32, i32),
}

pub struct Plan {
    pub role: &'static str,
    pub deck: i32,
    pub turret_at: P,
    pub gun_at: P,
    /// How far the soot reaches, per mille of `soot_reach` in `wreck_v6.ron`.
    pub soot_permille: i32,
    /// `Config::hide_inner_z_mm` and `hide_inner_top_mm`.
    pub hide: (i32, i32),
    pub side: Side,

    /// The turret ring: its radius, how far down the floor under it is and how far the dark goes up into the turret.
    pub ring_r: i32,
    pub ring_depth: i32,
    pub ring_up: i32,

    /// The blown engine deck: the hole, its floor, the fire over it, the block, the cover, and the sagged louvres.
    pub engine: P,
    pub smoke_y: i32,
    pub bay: [[i32; 2]; 5],
    pub bay_floor: i32,
    pub block: (P, P),
    pub cover: Bent,
    pub louvres: ([i32; 3], i32),

    /// The tear in the left side seen from above: rear outside, front outside, then the inner points back to the rear.
    /// It goes through the deck's edge, the side and the fender down to `tear_floor`, which reaches out to `floor_z`.
    pub tear: [[i32; 2]; 5],
    pub tear_floor: i32,
    pub floor_z: i32,
    /// A rip at each end of it; the edge of each whose lining is seen.
    pub rips: [([[i32; 2]; 3], usize); 2],
    pub lip_top: i32,
    pub bent: &'static [Bent],
    /// The frames of the hull standing in the dark, `x`, and `z`; the stringer between them.
    pub frames: (&'static [i32], i32),
    pub stringer: (P, P),
    /// Where the tear is for the soot.
    pub tear_at: P,

    pub nose_plate: (P, P),
    pub drivers: [Hatch; 2],
    pub headlight: P,
    pub drum: (P, Turn),

    /// The path of the thrown track, `(x, z)` of its middle and the height it lies at; half its width.
    pub thrown: [[i32; 3]; 15],
    pub thrown_half: i32,
    pub wheel_at: P,
    /// Plate on the ground: where, half its size, how it is turned and tilted.
    pub scrap: [(P, (i32, i32), Turn, i32); 3],
    /// The one of them the far level keeps.
    pub far_scrap: [P; 4],

    // The turret, in its own frame.
    pub commander: Hatch,
    pub loader: Hatch,
    /// The rack behind the turret: from `x`, to `x`, half its width; how far its rail is bent.
    pub rack: (i32, i32, i32),
    pub rack_turn: Turn,
    pub rack_crate: bool,
    /// The stump of an aerial.
    pub aerial: (P, Turn),
}

impl Plan {
    /// The kit with the wheels of this tank.
    pub fn geared(&self, k: &VehicleConfig) -> VehicleConfig {
        tracked::geared(k, self.side.gear_permille)
    }
}

const H: i32 = heavy_tank::DECK;

pub static HEAVY: Plan = Plan {
    role: "heavy_tank",
    deck: H,
    turret_at: heavy_tank::TURRET_AT,
    gun_at: heavy_tank::GUN_AT,
    soot_permille: 1000,
    hide: (900, 960),
    side: Side {
        gear_permille: 1000,
        sprocket_x: heavy_tank::SPROCKET_X,
        idler_x: heavy_tank::IDLER_X,
        wheel_x0: heavy_tank::WHEEL_X0,
        wheel_step: heavy_tank::WHEEL_STEP,
        wheels: heavy_tank::WHEELS,
        band: heavy_tank::BAND_Z,
        skirt_x: heavy_tank::SKIRT_X,
        skirt_y: heavy_tank::SKIRT_Y,
        skirt_z: 1855,
        right_skirts: &[0, 2],
        left_skirts: &[0],
        right_hang: Some(Hang {
            panel: 3,
            bolt: [1430, 1330],
            turn: (-1, 9),
            lean: (1, 16),
            at: [1430, 1330, 1880],
        }),
        left_hang: Some(Hang {
            panel: 1,
            bolt: [-1415, 1330],
            turn: (-1, 7),
            lean: (1, 7),
            at: [-1415, 1270, 1870],
        }),
        lost_wheel: 3,
        links_x: [-1900, 2350],
        links_y: (850, 985),
        arms: (250, 520, 1300),
    },

    ring_r: 1000,
    ring_depth: 380,
    ring_up: 260,

    engine: [-2420, 1400, 0],
    smoke_y: 1750,
    bay: [
        [-2840, -560],
        [-2060, -720],
        [-1960, 120],
        [-2090, 690],
        [-2790, 640],
    ],
    bay_floor: 950,
    block: ([-2680, 950, -330], [-2180, 1340, 330]),
    cover: (
        [
            [-2790, H, 620],
            [-2100, H, 680],
            [-2040, H + 420, 960],
            [-2720, H + 340, 980],
        ],
        [0, 2, -1],
    ),
    louvres: ([-2690, -2430, -2200], 640),

    tear: [
        [-330, -2100],
        [1760, -2100],
        [1500, -1330],
        [900, -1010],
        [60, -1240],
    ],
    tear_floor: 700,
    floor_z: -1690,
    rips: [
        ([[1740, -2100], [2400, -2100], [1480, -1500]], 1),
        ([[-900, -2100], [-310, -2100], [50, -1420]], 2),
    ],
    lip_top: 1005,
    bent: &[
        // The deck, curled up at both ends of the tear.
        (
            [
                [1500, H, -1330],
                [1680, H, -1790],
                [2060, H + 330, -1960],
                [1880, H + 430, -1480],
            ],
            [-1, 2, 0],
        ),
        (
            [
                [60, H, -1300],
                [-180, H, -1790],
                [-560, H + 260, -1980],
                [-380, H + 390, -1420],
            ],
            [1, 2, 0],
        ),
        // The side, swung out like two doors.
        (
            [
                [1700, 1060, -1850],
                [1700, 1500, -1800],
                [2180, 1420, -2420],
                [1930, 1060, -2600],
            ],
            [1, 0, -1],
        ),
        (
            [
                [-280, 1060, -1850],
                [-270, 1500, -1800],
                [-700, 1400, -2380],
                [-480, 1010, -2560],
            ],
            [-1, 0, -1],
        ),
        // The sponson, burst into three strips that hang out over the thrown track.
        (
            [
                [-180, 840, -1700],
                [420, 850, -1700],
                [300, 560, -2720],
                [-60, 640, -2560],
            ],
            [0, 2, -1],
        ),
        (
            [
                [500, 850, -1700],
                [1060, 840, -1700],
                [1130, 700, -2860],
                [640, 520, -2740],
            ],
            [0, 2, -1],
        ),
        (
            [
                [1150, 840, -1700],
                [1660, 850, -1700],
                [1720, 610, -2500],
                [1330, 500, -2650],
            ],
            [0, 2, -1],
        ),
    ],
    frames: (&[420, 900, 1330], -1300),
    stringer: ([80, 1330, -1700], [1000, 1390, -1640]),
    tear_at: [750, 1300, -1300],

    nose_plate: ([2090, H, -640], [2330, H + 110, 640]),
    drivers: [([1830, 900], 210, (3, 2)), ([1830, -900], 210, (12, 5))],
    headlight: [3190, 1060, 1380],
    drum: ([-2800, H - 10, 1300], (1, 14)),

    thrown: [
        [-3050, -1980, 0],
        [-2700, -2230, 0],
        [-2270, -2330, 0],
        [-1820, -2310, 30],
        [-1370, -2370, 0],
        [-920, -2480, 0],
        [-470, -2530, 0],
        [-20, -2500, 60],
        [430, -2560, 110],
        [880, -2650, 50],
        [1330, -2640, 0],
        [1780, -2540, 0],
        [2210, -2380, 0],
        [2560, -2130, 90],
        [2740, -1790, 160],
    ],
    thrown_half: 165,
    wheel_at: [1250, 60, -3130],
    scrap: [
        ([-3420, 40, -900], (270, 190), (1, 4), 12),
        ([330, 50, -3050], (240, 330), (1, 7), 10),
        ([-650, 30, 2420], (330, 170), (-1, 5), 18),
    ],
    far_scrap: [
        [-980, 50, 2270],
        [-900, 50, 2620],
        [-430, 50, 2600],
        [-330, 50, 2230],
    ],

    commander: ([-250, 260], 260, (6, 5)),
    loader: ([-250, -400], 200, (4, 1)),
    rack: (-2230, -1350, 760),
    rack_turn: (1, 40),
    rack_crate: true,
    aerial: ([-1350, 700, -560], (1, 4)),
};

const L: i32 = tracked::L_DECK;

/// The light tank: hit further back, behind the turret, its engine cover thrown over the stern, the track run off
/// forwards and round the tail.
pub static LIGHT: Plan = Plan {
    role: "light_tank",
    deck: L,
    turret_at: tracked::L_TURRET_AT,
    gun_at: tracked::L_GUN_AT,
    soot_permille: 780,
    hide: (700, 540),
    side: Side {
        gear_permille: 800,
        sprocket_x: -2200,
        idler_x: 2200,
        wheel_x0: -1500,
        wheel_step: 750,
        wheels: 5,
        band: (1000, 1250),
        skirt_x: (-2300, 2300),
        skirt_y: (830, 1110),
        skirt_z: 1405,
        right_skirts: &[1, 3],
        left_skirts: &[3],
        right_hang: Some(Hang {
            panel: 0,
            bolt: [-1162, 1095],
            turn: (1, 8),
            lean: (1, 12),
            at: [-1162, 1095, 1425],
        }),
        left_hang: Some(Hang {
            panel: 2,
            bolt: [1146, 1095],
            turn: (1, 11),
            lean: (1, 6),
            at: [1146, 1060, 1425],
        }),
        lost_wheel: 1,
        links_x: [-1500, 1500],
        links_y: (690, 775),
        arms: (200, 420, 850),
    },

    ring_r: 800,
    ring_depth: 340,
    ring_up: 220,

    engine: [-1700, 1050, 0],
    smoke_y: 1350,
    bay: [
        [-2250, -520],
        [-1330, -560],
        [-1080, 60],
        [-1200, 540],
        [-2180, 580],
    ],
    bay_floor: 640,
    block: ([-2030, 640, -250], [-1430, 970, 290]),
    cover: (
        [
            [-2230, L, -500],
            [-2170, L, 560],
            [-2660, L + 250, 700],
            [-2720, L + 360, -380],
        ],
        [1, 2, 0],
    ),
    louvres: ([-2060, -1720, -1330], 480),

    tear: [
        [-1750, -1650],
        [-150, -1650],
        [-230, -1060],
        [-900, -800],
        [-1560, -930],
    ],
    tear_floor: 560,
    floor_z: -1240,
    rips: [
        ([[-170, -1650], [420, -1650], [-225, -1150]], 1),
        ([[-2250, -1650], [-1730, -1650], [-1580, -1040]], 2),
    ],
    lip_top: 795,
    bent: &[
        (
            [
                [-230, L, -1080],
                [-165, L, -1330],
                [190, L + 230, -1520],
                [100, L + 330, -1180],
            ],
            [-1, 2, 0],
        ),
        (
            [
                [-1560, L, -930],
                [-1700, L, -1330],
                [-2060, L + 200, -1500],
                [-1930, L + 310, -1020],
            ],
            [1, 2, 0],
        ),
        (
            [
                [-1720, 860, -1400],
                [-1710, 1110, -1350],
                [-2120, 1040, -1860],
                [-1930, 800, -1990],
            ],
            [-1, 0, -1],
        ),
        (
            [
                [-1640, 700, -1370],
                [-1180, 700, -1370],
                [-1120, 430, -2120],
                [-1480, 520, -2010],
            ],
            [0, 2, -1],
        ),
        (
            [
                [-1090, 700, -1370],
                [-560, 710, -1370],
                [-660, 560, -2300],
                [-1010, 400, -2180],
            ],
            [0, 2, -1],
        ),
        (
            [
                [-470, 700, -1370],
                [-200, 700, -1370],
                [-60, 480, -1960],
                [-390, 380, -2050],
            ],
            [0, 2, -1],
        ),
    ],
    frames: (&[-1270, -640], -1050),
    stringer: ([-1520, 960, -1300], [-450, 1010, -1250]),
    tear_at: [-950, 950, -950],

    nose_plate: ([1650, L, -850], [2100, L + 150, 850]),
    drivers: [([1400, 760], 165, (1, 1)), ([1400, -760], 190, (5, 2))],
    headlight: [2380, 860, 1230],
    drum: ([-2380, L - 10, 960], (-1, 11)),

    thrown: [
        [2430, -1200, 150],
        [2380, -1560, 70],
        [2080, -1800, 0],
        [1680, -1880, 0],
        [1270, -1850, 0],
        [860, -1900, 0],
        [450, -1990, 0],
        [40, -2080, 30],
        [-370, -2190, 80],
        [-780, -2260, 110],
        [-1190, -2260, 40],
        [-1600, -2190, 0],
        [-2000, -2080, 0],
        [-2380, -1900, 0],
        [-2640, -1580, 0],
    ],
    thrown_half: 135,
    wheel_at: [-1750, 50, -2680],
    scrap: [
        ([2950, 40, 500], (210, 160), (1, 3), 11),
        ([700, 50, -2330], (190, 260), (-1, 5), 9),
        ([-1500, 30, 1900], (300, 150), (1, 6), 16),
    ],
    far_scrap: [
        [-1800, 50, 1770],
        [-1740, 50, 2060],
        [-1290, 50, 2040],
        [-1220, 50, 1720],
    ],

    commander: ([-250, 250], 230, (7, 4)),
    loader: ([-300, -330], 165, (3, 2)),
    rack: (-1750, -1080, 560),
    rack_turn: (-1, 26),
    rack_crate: false,
    aerial: ([-1000, 520, 430], (1, 3)),
};

/// The siege artillery (WP11.12n-5b): torn open at the front, casemate and all, the engine deck behind the gun mount
/// blown, the left track thrown. Its "turret" is the gun mount; the ring fields are not used.
pub static SIEGE: Plan = Plan {
    role: "siege_artillery",
    deck: S,
    turret_at: [-1000, S, 0],
    gun_at: [300, tracked::S_AXIS, 0],
    soot_permille: 850,
    hide: (700, 540),
    side: Side {
        gear_permille: 700,
        sprocket_x: -2600,
        idler_x: 2600,
        wheel_x0: -1650,
        wheel_step: 660,
        wheels: 6,
        band: (1100, 1350),
        skirt_x: (-2450, 2450),
        skirt_y: (880, 1180),
        skirt_z: 1475,
        right_skirts: &[1],
        left_skirts: &[],
        right_hang: Some(Hang {
            panel: 2,
            bolt: [500, 1165],
            turn: (1, 8),
            lean: (1, 9),
            at: [500, 1165, 1500],
        }),
        left_hang: Some(Hang {
            panel: 2,
            bolt: [-700, 1165],
            turn: (-1, 8),
            lean: (1, 7),
            at: [-700, 1120, 1500],
        }),
        lost_wheel: 4,
        links_x: [-1700, 1800],
        links_y: (720, 810),
        arms: (220, 430, 900),
    },
    ring_r: 800,
    ring_depth: 340,
    ring_up: 220,
    engine: [-2350, 1050, 0],
    smoke_y: 1400,
    bay: [
        [-2780, -620],
        [-2060, -700],
        [-1950, 100],
        [-2080, 680],
        [-2740, 620],
    ],
    bay_floor: 620,
    block: ([-2620, 620, -320], [-2180, 1020, 320]),
    cover: (
        [
            [-2760, S, -520],
            [-2740, S, 560],
            [-3150, S + 280, 650],
            [-3220, S + 380, -400],
        ],
        [1, 2, 0],
    ),
    louvres: ([-2620, -2390, -2160], 560),
    tear: [
        [950, -1700],
        [2400, -1700],
        [2250, -900],
        [1650, -450],
        [1100, -850],
    ],
    tear_floor: 520,
    floor_z: -1130,
    rips: [
        ([[2390, -1700], [2850, -1700], [2150, -1150]], 1),
        ([[500, -1700], [970, -1700], [1120, -1000]], 2),
    ],
    lip_top: 850,
    bent: &[
        (
            [
                [2300, S, -1100],
                [2420, S, -1420],
                [2760, S + 260, -1650],
                [2650, S + 340, -1200],
            ],
            [-1, 2, 0],
        ),
        (
            [
                [1100, S, -900],
                [950, S, -1400],
                [520, S + 220, -1620],
                [700, S + 330, -1020],
            ],
            [1, 2, 0],
        ),
        (
            [
                [2350, 900, -1480],
                [2360, 1180, -1420],
                [2800, 1080, -1950],
                [2620, 800, -2120],
            ],
            [1, 0, -1],
        ),
        (
            [
                [1050, 800, -1450],
                [1550, 800, -1450],
                [1500, 520, -2240],
                [1150, 600, -2100],
            ],
            [0, 2, -1],
        ),
        (
            [
                [1620, 800, -1450],
                [2150, 800, -1450],
                [2200, 640, -2380],
                [1750, 450, -2260],
            ],
            [0, 2, -1],
        ),
    ],
    frames: (&[1350, 1850], -1000),
    stringer: ([1050, 940, -1280], [2100, 1000, -1220]),
    tear_at: [1650, 1300, -1000],
    nose_plate: ([2350, S, -600], [2750, S + 90, 600]),
    drivers: [([1950, -480], 230, (5, 3)), ([1950, 480], 200, (2, 1))],
    headlight: [2700, 920, 1330],
    drum: ([-2300, S - 10, -1050], (1, 12)),
    thrown: [
        [-3050, -1650, 0],
        [-2700, -1830, 0],
        [-2270, -1900, 0],
        [-1820, -1880, 30],
        [-1370, -1920, 0],
        [-920, -1990, 0],
        [-470, -2030, 0],
        [-20, -2010, 60],
        [430, -2080, 0],
        [880, -2200, 0],
        [1330, -2330, 0],
        [1780, -2420, 0],
        [2210, -2380, 0],
        [2600, -2200, 90],
        [2850, -1900, 160],
    ],
    thrown_half: 135,
    wheel_at: [300, 50, -2650],
    scrap: [
        ([-3150, 40, -900], (270, 190), (1, 4), 12),
        ([-700, 50, -2500], (200, 280), (1, 7), 10),
        ([-650, 30, 2050], (330, 170), (-1, 5), 18),
    ],
    far_scrap: [
        [-980, 50, 1900],
        [-900, 50, 2250],
        [-430, 50, 2230],
        [-330, 50, 1860],
    ],
    commander: ([1950, -480], 230, (5, 3)),
    loader: ([1950, 480], 200, (2, 1)),
    rack: (0, 0, 0),
    rack_turn: (0, 1),
    rack_crate: false,
    aerial: ([0, 0, 0], (0, 1)),
};

const S: i32 = tracked::S_DECK;

const B: i32 = tracked::H_BONNET_TOP;

/// The harvester (WP11.12n-5b). `deck` is the bonnet's top: the engine under it is blown out. The tear is in the bin's
/// left wall (`v6/wreck/other.rs`); it has no turret.
const HARVESTER: Plan = Plan {
    role: "harvester",
    deck: B,
    turret_at: [0, B, 0],
    gun_at: [0, 0, 0],
    soot_permille: 600,
    hide: (900, 540),
    side: Side {
        gear_permille: 600,
        sprocket_x: -2300,
        idler_x: 2300,
        wheel_x0: -1250,
        wheel_step: 830,
        wheels: 4,
        band: (1200, 1450),
        skirt_x: (0, 0),
        skirt_y: (800, 1000),
        skirt_z: 1475,
        right_skirts: &[],
        left_skirts: &[],
        right_hang: None,
        left_hang: None,
        lost_wheel: 2,
        links_x: [-1400, 1100],
        links_y: (600, 700),
        arms: (200, 400, 950),
    },
    ring_r: 800,
    ring_depth: 340,
    ring_up: 220,
    engine: [2280, B - 100, 0],
    smoke_y: 1800,
    bay: [
        [1880, -520],
        [2580, -600],
        [2650, 80],
        [2520, 560],
        [1920, 500],
    ],
    bay_floor: 960,
    block: ([2020, 960, -300], [2450, 1360, 300]),
    cover: (
        [
            [1900, B, 580],
            [2560, B, 620],
            [2620, B + 380, 1000],
            [1960, B + 300, 1030],
        ],
        [0, 2, -1],
    ),
    louvres: ([2030, 2250, 2470], 480),
    tear: [[0, 0]; 5],
    tear_floor: 700,
    floor_z: 0,
    rips: [([[0, 0]; 3], 0), ([[0, 0]; 3], 0)],
    lip_top: 850,
    bent: &[
        // The bin's left wall, burst outwards in three pieces.
        (
            [
                [-1150, 1800, -1330],
                [-650, 1800, -1330],
                [-600, 1500, -2150],
                [-1100, 1620, -2000],
            ],
            [0, 1, -1],
        ),
        (
            [
                [-1150, 1850, -1340],
                [-1150, 2600, -1500],
                [-1650, 2500, -2050],
                [-1500, 1900, -2150],
            ],
            [-1, 0, -1],
        ),
        (
            [
                [-150, 1850, -1340],
                [-150, 2600, -1500],
                [380, 2350, -2020],
                [250, 1800, -2100],
            ],
            [1, 0, -1],
        ),
    ],
    frames: (&[], 0),
    stringer: ([0, 0, 0], [0, 0, 0]),
    tear_at: [-650, 2200, -1400],
    nose_plate: ([0, 0, 0], [0, 0, 0]),
    drivers: [([0, 0], 0, (0, 1)), ([0, 0], 0, (0, 1))],
    headlight: [0, 0, 0],
    drum: ([-2900, 890, 1350], (1, 12)),
    thrown: [
        [-2950, -1750, 0],
        [-2600, -1980, 0],
        [-2200, -2030, 0],
        [-1800, -2010, 30],
        [-1400, -2060, 0],
        [-1000, -2150, 0],
        [-600, -2200, 0],
        [-200, -2170, 60],
        [200, -2230, 0],
        [600, -2320, 0],
        [1000, -2300, 0],
        [1400, -2220, 0],
        [1800, -2150, 0],
        [2200, -2000, 90],
        [2500, -1750, 160],
    ],
    thrown_half: 135,
    wheel_at: [1300, 50, -2800],
    scrap: [
        ([-3200, 40, -500], (270, 190), (1, 4), 12),
        ([-500, 50, -2650], (300, 320), (1, 7), 10),
        ([600, 30, 2100], (330, 170), (-1, 5), 18),
    ],
    far_scrap: [
        [270, 50, 1950],
        [350, 50, 2300],
        [820, 50, 2280],
        [920, 50, 1910],
    ],
    commander: ([0, 0], 230, (5, 3)),
    loader: ([0, 0], 200, (2, 1)),
    rack: (0, 0, 0),
    rack_turn: (0, 1),
    rack_crate: false,
    aerial: ([0, 0, 0], (0, 1)),
};

/// Veyran's harvester is tracked all along.
pub static HARVESTER_ANGULAR: Plan = HARVESTER;

/// Meridian's is a half-track: short tracks under the bin, a front axle.
pub static HARVESTER_ROUND: Plan = Plan {
    side: Side {
        sprocket_x: -2400,
        idler_x: -100,
        wheel_x0: -1700,
        wheel_step: 600,
        wheels: 3,
        lost_wheel: 1,
        links_x: [-1800, -700],
        ..HARVESTER.side
    },
    thrown: [
        [-3150, -1650, 0],
        [-2950, -1920, 0],
        [-2650, -2030, 0],
        [-2350, -2040, 30],
        [-2050, -2060, 0],
        [-1750, -2130, 0],
        [-1450, -2180, 0],
        [-1150, -2160, 60],
        [-850, -2220, 0],
        [-550, -2300, 0],
        [-250, -2290, 0],
        [50, -2220, 0],
        [350, -2120, 0],
        [620, -1960, 90],
        [800, -1700, 160],
    ],
    ..HARVESTER
};
