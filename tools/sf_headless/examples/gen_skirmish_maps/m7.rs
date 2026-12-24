use super::draw::{hash, lab, noise, wander};
use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 224;
const H: u32 = 224;
pub const SEED: u32 = 1;
/// The river, first and last row.
const RIVER: (u32, u32) = (102, 121);
/// Half axes of an island and of the water round it.
const ISLAND: (i64, i64) = (13, 9);
const ISLAND_WATER: (i64, i64) = (24, 23);

fn disc(x: i64, y: i64, r: u32) -> Disc {
    Disc::new(x as u32, y as u32, r)
}

/// The column of the middle of the western island (its half turn is the eastern one).
fn island_x() -> i64 {
    lab("IX", 72)
}

pub fn layout() -> Layout {
    let symmetry = Symmetry::Rot;
    let (bx, by) = (lab("BX", 56), lab("BY", 160));
    let centre_a = (bx as u32, by as u32);
    let r = lab("RAD", 4) as u32;
    let own = vec![
        disc(bx + lab("O1X", 20), by + lab("O1Y", 4), r),
        disc(bx + lab("O2X", 4), by + lab("O2Y", -22), r),
    ];
    let ix = island_x();
    let side = [
        disc(bx + 34, by + 26, r),
        disc(bx - 36, by + 34, r),
        disc(bx + 40, by - 24, r),
        disc(24, 18, r),
        disc(78, 16, r),
        disc(46, 48, r),
        disc(160, 12, r),
        disc(10, 146, r),
        disc(112, 40, r),
        disc(ix + 8, 111, 3),
        disc(206, 148, r),
    ];
    let mut contested = Vec::new();
    for d in side {
        contested.push(d);
        contested.push(d.image(symmetry, W, H));
    }
    let west = Rect::new(20, 98, 27, 125);
    let isle = Rect::new(ix as u32 - 4, 82, ix as u32 + 3, 141);
    Layout {
        name: "m7",
        w: W,
        h: H,
        symmetry,
        base_a: Rect::new(centre_a.0 - 13, centre_a.1 - 13, centre_a.0 + 16, centre_a.1 + 16),
        centre_a,
        centre_b: Layout::centre_image(symmetry, W, H, centre_a),
        own_ore: own,
        contested_ore: contested,
        crossings: vec![
            Crossing { name: "west", rect: west },
            Crossing { name: "west island", rect: isle },
            Crossing { name: "east island", rect: isle.image(symmetry, W, H) },
            Crossing { name: "east", rect: west.image(symmetry, W, H) },
        ],
    }
}

/// The cells of the ellipse with half axes `(a, b)` round (cx, the middle row), its edge roughened.
fn ellipse(canvas: &mut Canvas, cx: i64, (a, b): (i64, i64), terrain: u8, seed: u32, rough: i64) {
    for y in 0..H {
        for x in 0..W {
            let dx = 2 * i64::from(x) - 2 * cx;
            let dy = 2 * i64::from(y) - i64::from(H - 1);
            let lobe = (noise(seed, i64::from(x), i64::from(y), 5) - 500) * rough / 250;
            let grain = match hash(seed ^ 9, i64::from(x), i64::from(y)) {
                0..80 if rough > 0 => 1,
                920.. if rough > 0 => -1,
                _ => 0,
            };
            let far = lobe.clamp(-rough, rough) + grain;
            let (a, b) = (a + far, b + far);
            if dx * dx * (2 * b) * (2 * b) + dy * dy * (2 * a) * (2 * a)
                <= (4 * a * b) * (4 * a * b)
            {
                canvas.put(x, y, terrain);
            }
        }
    }
}

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let (water, grass, rock) = (canvas.water, canvas.grass, canvas.rock);
    let (bx, by) = (layout.centre_a.0, layout.centre_a.1);
    // The north bank of the river; the half turn gives the south bank.
    for x in 0..W {
        let bank = i64::from(RIVER.0) - wander(seed, x, 13, 3);
        for y in bank as u32..=111 {
            canvas.put(x, y, water);
        }
    }
    // The arm of the river to each base: the ships' way to its shipyard.
    for y in RIVER.1..=by + 24 {
        let west = i64::from(bx) - 25 + wander(seed ^ 2, y, 9, 2);
        let east = i64::from(bx) - 13 + wander(seed ^ 3, y, 7, 1).min(0);
        for x in west..east {
            canvas.put(x as u32, y, water);
        }
    }
    // The foot of each arm, under the base: the water its shipyard builds on.
    for x in (bx - 25)..=(bx + 10) {
        let top = i64::from(by) + 17 + wander(seed ^ 4, x, 7, 1).max(0);
        let bottom = i64::from(by) + 27 + wander(seed ^ 5, x, 9, 2);
        let tip = i64::from((bx + 10 - x).min(3));
        for y in top..=bottom - (3 - tip) {
            canvas.put(x, y as u32, water);
        }
    }
    let ix = island_x();
    ellipse(canvas, ix, ISLAND_WATER, water, seed ^ 6, 2);
    ellipse(canvas, ix, ISLAND, grass, seed ^ 7, 1);
    // The core of the island is solid, so the road over it meets no hole.
    ellipse(canvas, ix, (ISLAND.0 - 3, ISLAND.1 - 1), grass, 0, 0);
    for c in &layout.crossings[..2] {
        let r = c.rect;
        // Only the bridge road itself, straight across.
        canvas.road(r);
    }
    let rocks: [(i64, i64, usize); 10] = [
        (20, 60, 50),
        (64, 46, 34),
        (108, 74, 40),
        (170, 76, 22),
        (40, 82, 24),
        (160, 30, 30),
        (16, 208, 30),
        (100, 206, 24),
        (196, 188, 40),
        (130, 160, 36),
    ];
    for (n, (x, y, cells)) in rocks.into_iter().enumerate() {
        let near = |r: Rect| {
            let r = Rect::new(r.x0 - 6, r.y0 - 6, r.x1 + 6, r.y1 + 6);
            r.contains(x as u32, y as u32)
        };
        if near(layout.base_a) || near(layout.base_a.image(layout.symmetry, W, H)) {
            continue;
        }
        canvas.patch((2 * x, 2 * y), cells, rock, seed ^ (40 + n as u32), 220);
    }
    for (n, d) in layout
        .own_ore
        .iter()
        .chain(layout.contested_ore.iter().step_by(2))
        .enumerate()
    {
        canvas.ore_patch(*d, 1000, 80, seed ^ (30 + n as u32));
    }
    canvas.fill_slivers();
}
