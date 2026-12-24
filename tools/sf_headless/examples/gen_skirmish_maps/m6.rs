use super::draw::{hash, lab, noise, wander};
use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 224;
const H: u32 = 224;
pub const SEED: u32 = 1;

fn disc(x: i64, y: i64, r: u32) -> Disc {
    Disc::new(x as u32, y as u32, r)
}

pub fn layout() -> Layout {
    let symmetry = Symmetry::Rot;
    let (bx, by) = (lab("BX", 48), lab("BY", 172));
    let centre_a = (bx as u32, by as u32);
    let r = lab("RAD", 4) as u32;
    let r1 = lab("R1", i64::from(r)) as u32;
    let own = vec![
        disc(bx + lab("O1X", -16), by + lab("O1Y", 10), r1),
        disc(bx + lab("O2X", 4), by + lab("O2Y", 20), r1),
    ];
    let side = [
        disc(bx + 30, by + 24, r),
        disc(bx - 28, by + 8, r),
        disc(bx + 12, by - 40, r),
        disc(24, 24, r),
        disc(60, 96, r),
        disc(104, 111, r),
        disc(96, 16, r),
        disc(212, 12, r),
        disc(116, 40, r),
        disc(16, 116, r),
        disc(136, 166, r),
    ];
    let mut contested = Vec::new();
    for d in side {
        contested.push(d);
        contested.push(d.image(symmetry, W, H));
    }
    let centre = Rect::new(96, 96, 127, 127);
    let corner = Rect::new(0, 0, 46, 46);
    Layout {
        name: "m6",
        w: W,
        h: H,
        symmetry,
        base_a: Rect::new(centre_a.0 - 13, centre_a.1 - 13, centre_a.0 + 16, centre_a.1 + 16),
        centre_a,
        centre_b: Layout::centre_image(symmetry, W, H, centre_a),
        own_ore: own,
        contested_ore: contested,
        crossings: vec![
            Crossing { name: "centre", rect: centre },
            Crossing { name: "north-west", rect: corner },
            Crossing { name: "south-east", rect: corner.image(symmetry, W, H) },
        ],
    }
}

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let (rock, road) = (canvas.rock, canvas.road);
    let _ = road;
    // The two ridges on the diagonal from north-west to south-east; the half turn gives the second.
    let (gap, end, thick) = (lab("GAP", 14), lab("END", 70), lab("THICK", 4));
    for y in 0..H {
        for x in 0..W {
            // Twice the place along the diagonal from the middle, and the distance off it.
            let s = i64::from(x + y) - i64::from(W - 1);
            let d = i64::from(y) - i64::from(x);
            if s > 0 {
                continue;
            }
            let along = (-s) / 2;
            if along < gap || along > end {
                continue;
            }
            let t = along as u32;
            let off = wander(seed, t, 17, 6);
            let tip = (along - gap).min(end - along);
            let half = (thick + wander(seed ^ 1, t, 9, 2)).min(1 + tip / 2);
            let grain = if hash(seed ^ 2, i64::from(x), i64::from(y)) < 250 { 1 } else { 0 };
            if (d - off).abs() <= half + grain {
                canvas.put(x, y, rock);
            }
        }
    }
    let _ = noise;
    // Spurs of hills that stand out into each half: (from, to), thickest in the middle.
    let spurs: [((i64, i64), (i64, i64)); 2] = [((8, 92), (34, 100)), ((112, 190), (122, 164))];
    for (n, ((ax, ay), (bx, by))) in spurs.into_iter().enumerate() {
        let len = (bx - ax).abs().max((by - ay).abs());
        for i in 0..=len {
            let off = wander(seed ^ (70 + n as u32), i as u32, 9, 2);
            let (mut x, mut y) = (ax + (bx - ax) * i / len, ay + (by - ay) * i / len);
            if (bx - ax).abs() > (by - ay).abs() {
                y += off;
            } else {
                x += off;
            }
            let half = 3.min(1 + i.min(len - i) / 3);
            for dy in -half..=half {
                for dx in -half..=half {
                    if dx * dx + dy * dy <= half * half {
                        canvas.put((x + dx) as u32, (y + dy) as u32, rock);
                    }
                }
            }
        }
    }
    // Spurs of hills in each half and loose rocks: (x, y, cells).
    let rocks: [(i64, i64, usize); 14] = [
        (22, 108, 60),
        (48, 72, 40),
        (84, 138, 46),
        (94, 178, 60),
        (138, 196, 34),
        (18, 140, 30),
        (90, 112, 24),
        (70, 50, 22),
        (30, 214, 14),
        (122, 150, 36),
        (10, 64, 24),
        (164, 208, 20),
        (84, 206, 16),
        (62, 118, 30),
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
    // Roads towards the two outer routes.
    let (bx, by) = (layout.centre_a.0, layout.centre_a.1);
    canvas.bent_road(false, (34, by - 4), bx - 14, 3, 3, 4, seed ^ 60);
    canvas.bent_road(true, (bx + 8, 190), by + 14, 3, 3, 4, seed ^ 61);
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
